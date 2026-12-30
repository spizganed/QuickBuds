//! Which rows the app shows, and which switch ids it asks in `0x010D`. A port of the phone's `RowRules.kt`:
//! both run `testdata/row_fixtures.json`. The buds' own answers decide:
//!  - the `0x810D` reply lists the feature ids the buds have. An id in the reply means "has the feature".
//!  - the `0x8100` bitmap lists the commands the firmware accepts.
//!  - `models.json` decides only what to ask. A flag never shows a row on its own, except the write-only rows.

use std::collections::{BTreeSet, HashMap};
use std::sync::OnceLock;

use serde_json::Value;

use crate::profile::Profile;
use crate::types::*;

// Home screen rows.
pub const WIND: &str = "wind";
pub const GAME: &str = "game";
pub const HIRES: &str = "hires";
pub const SPATIAL: &str = "spatial";
pub const GOLDEN: &str = "golden";
pub const EQ: &str = "eq";
pub const DUAL: &str = "dual";
pub const ANC: &str = "anc";
pub const EARBUDS: &str = "earbuds";
// Earbud settings rows.
pub const CONTROLS: &str = "controls";
pub const WEAR: &str = "wear";
pub const FIND: &str = "find";
pub const FIT: &str = "fit";
pub const ALERT_VOLUME: &str = "alertVolume";
pub const FIRMWARE: &str = "firmware";
pub const TAP_LEVEL: &str = "tapLevel";
pub const PERSONAL_ANC: &str = "personalAnc";
pub const GAME_SOUND_TYPE: &str = "gameSoundType";
pub const GAME_EQ: &str = "gameEq";
pub const HEAD_GESTURE_TYPE: &str = "headGestureType";
// Equalizer parts.
pub const EQ_PRESETS: &str = "eqPresets";
pub const EQ_CUSTOM: &str = "eqCustom";
pub const BASS_WAVE: &str = "bassWave";
pub const BASS_BANDS: &str = "bassBands";
// Dual connection parts.
pub const DUAL_PRIORITY: &str = "dualPriority";
pub const DUAL_DEVICES: &str = "dualDevices";
/// Connect and disconnect another device on the list.
pub const DUAL_MANAGE: &str = "dualManage";
/// Forget another device on the list.
pub const DUAL_FORGET: &str = "dualForget";

/// The `0x0403` switches that are a row of their own: (feature id, row key). Same keys as `RowRules.kt`.
pub const SWITCH_ROWS: [(u8, &str); 17] = [
    (0x04, WEAR), (0x09, "voiceBoost"), (0x27, "gameSound"), (0x1C, "autoVolume"), (0x30, "adaptiveVolume"),
    (0x31, "adaptiveEar"), (0x3A, "sleepPause"), (0x16, "lostReminder"), (0x32, "speechPerception"),
    (0x38, "hearingOptimize"), (0x35, "holdVolume"), (0x3B, "headGesture"), (0x37, "fastPair"), (0x17, "powerSaving"),
    (0x26, "findPhone"), (0x36, "virtualBass"), (FEATURE_GAME_EQ, GAME_EQ),
];

/// Rows outside the `0x0403` switches (`0x0407`; auto answer is never read back), so the model flag alone shows the row. (flag, row key).
pub const WRITE_ONLY_ROWS: [(&str, &str); 2] = [("volumeEnhancer", "volumeEnhancer"), ("autoAnswer", "autoAnswer")];

const GAME_IDS: [u8; 2] = [FEATURE_GAME_MODE, FEATURE_GAME_MODE_MAIN];
const BUDS_SPATIAL: u16 = 0xEF03;

/// The ids a model without `statusQuery` is asked. [`asks_wind`] adds the wind id on top.
pub const DEFAULT_IDS: [u8; 23] = [
    0x05, 0x04, 0x0B, 0x11, 0x13, 0x18, 0x06, 0x1B, 0x1C, 0x27, 0x28, 0x1D,
    0x09, 0x17, 0x30, 0x31, 0x3A, 0x32, 0x35, 0x37, 0x38, 0x3B, 0x0C,
];

/// What the rules read. `reply` None: nothing read yet, so no feature row; the command-only rows ([`command_rows`])
/// do not need it. `bitmap` None: not read yet, so a command-only row shows (every command allowed).
/// `product_anc`: the buds reported noise modes where `models.json` has none. `manual`: the person picked the model,
/// so its data passes where the bitmap would decide. `gestures`: None lets the model's `gestures` list decide.
#[derive(Default)]
pub struct Input<'a> {
    pub model: Option<&'a Value>,
    pub reply: Option<&'a HashMap<u8, u8>>,
    pub bitmap: Option<&'a [u16]>,
    pub product_anc: bool,
    pub phone_spatial_ok: bool,
    pub manual: bool,
    pub gestures: Option<bool>,
    /// The buds' firmware text. A model gate (`windFirmware`) hides its row until the firmware reaches it.
    pub firmware: Option<&'a str>,
    /// The buds answered the custom preset list read (`0x0122`), even with no preset.
    pub eq_custom_read: bool,
}

fn has_array(list: Option<&Vec<Value>>) -> bool { list.is_some_and(|a| !a.is_empty()) }
fn in_bitmap(bitmap: Option<&[u16]>, cmd: u16) -> bool { bitmap.is_some_and(|b| b.contains(&cmd)) }

/// True when `have` is `need` or newer, part by part ("1.1.0.100" > "1.1.0.65"). No gate passes. Unknown firmware
/// does not pass a gate: the row shows when the firmware read arrives.
pub fn firmware_at_least(have: Option<&str>, need: Option<&str>) -> bool {
    let Some(need) = need else { return true };
    let parse = |s: &str| s.split('.').map(|x| x.trim().parse::<u32>().ok()).collect::<Option<Vec<_>>>();
    let (Some(a), Some(b)) = (have.and_then(parse), parse(need)) else { return false };
    for i in 0..a.len().max(b.len()) {
        let (x, y) = (a.get(i).copied().unwrap_or(0), b.get(i).copied().unwrap_or(0));
        if x != y { return x > y; }
    }
    true
}

pub fn rows(i: &Input) -> BTreeSet<&'static str> {
    let mut out = BTreeSet::from([EARBUDS]);
    out.extend(command_rows(i));
    let Some(reply) = i.reply else { return out };
    let (m, b) = (i.model, i.bitmap);
    let p = Profile(m);
    let has = |id: u8| reply.contains_key(&id);
    let caps = |cmd: u16| in_bitmap(b, cmd);
    let accepts = |cmd: u16| caps(cmd) || i.manual;
    let mut add = |on: bool, key: &'static str| if on { out.insert(key); };

    add(has(FEATURE_WIND_NOISE) && firmware_at_least(i.firmware, p.wind_firmware()), WIND);
    add(GAME_IDS.iter().any(|&g| has(g)) && !p.no_game(), GAME);
    add(has(FEATURE_HIRES) || codec_picker(m, b), HIRES);
    add((has(FEATURE_SPATIAL) && (!phone_spatial(m, b) || i.phone_spatial_ok)) || spatial_by_type(m, b), SPATIAL);
    add(has(FEATURE_HEARING) && !p.no_hearing(), GOLDEN);
    add(eq_custom(b, i.eq_custom_read) || eq_presets(m, b), EQ);
    add(has(FEATURE_DUAL), DUAL);
    add(caps(CMD_SET_ANC) && (i.product_anc || has_array(p.anc_modes())), ANC);

    // The flag too: HeyMelody gates on it, and Buds 4 list 0x0C without having the feature.
    // No models.json entry counts as flag on: the buds' reply and bitmap decide.
    add((m.is_none() || p.personal_anc()) && has(FEATURE_PERSONAL_NOISE) && accepts(CMD_PERSONAL_NOISE), PERSONAL_ANC);
    for (id, key) in SWITCH_ROWS {
        add(has(id) && (id != FEATURE_GAME_EQ || caps(CMD_GAME_EQ_STATE)), key);
    }
    add(has(0x27) && accepts(CMD_GAME_SOUND), GAME_SOUND_TYPE);
    add(has(0x3B) && caps(CMD_SET_HEAD_MOTION), HEAD_GESTURE_TYPE);
    for (f, key) in WRITE_ONLY_ROWS { add(p.write_only(f), key); }

    add(eq_presets(m, b), EQ_PRESETS);
    add(eq_custom(b, i.eq_custom_read), EQ_CUSTOM);
    add(p.bass_engine() && caps(CMD_SET_BASSWAVE), BASS_WAVE);
    // realme dynamic sound: three sliders with a band byte.
    add(p.bass_bands() == 3, BASS_BANDS);
    add(has(FEATURE_DUAL), DUAL_DEVICES);
    let priority = p.dual_device("setPriorityDevice");
    add(has(FEATURE_DUAL) && priority && accepts(CMD_MULTI_CONNECT), DUAL_PRIORITY);
    add(has(FEATURE_DUAL) && device_route(p.dual_device("connectDisconnectDevice"), p.device_action(), accepts).is_some(), DUAL_MANAGE);
    add(has(FEATURE_DUAL) && device_route(p.dual_device("unpairDevice"), p.device_action(), accepts).is_some(), DUAL_FORGET);
    out
}

/// The Earbud settings rows that send a command and read no `0x810D` switch: controls, find, fit, alert volume,
/// firmware and tap level. The bitmap alone decides. An unread bitmap allows every command.
fn command_rows(i: &Input) -> Vec<&'static str> {
    let p = Profile(i.model);
    let cmd = |c: u16| i.bitmap.is_none_or(|b| b.contains(&c));
    [
        (cmd(CMD_SET_KEY_FUNCTION) && i.gestures.unwrap_or_else(|| has_array(p.gestures())), CONTROLS),
        (cmd(CMD_FIND_BUDS) && !p.no_find(), FIND),
        (cmd(CMD_FIT_TEST), FIT),
        (cmd(CMD_SET_ALERT_VOLUME), ALERT_VOLUME),
        (cmd(CMD_QUERY_FIRMWARE), FIRMWARE),
        (p.tap_level() && (cmd(CMD_SET_TAP_LEVEL) || i.manual), TAP_LEVEL),
    ].into_iter().filter_map(|(on, key)| on.then_some(key)).collect()
}

/// Every command of the `0x8100` table: the bitmap of buds that have not answered yet.
pub fn every_command() -> &'static [u16] {
    static ALL: OnceLock<Vec<u16>> = OnceLock::new();
    ALL.get_or_init(|| crate::msg::Bitmap::parse(&[0; 1].iter().copied().chain([0xFF; 9]).collect::<Vec<u8>>())
        .and_then(|b| b.commands().map(<[u16]>::to_vec)).unwrap_or_default())
}

/// True when the default list adds the wind id: only a model with the `windMode` flag.
pub fn asks_wind(model: Option<&Value>) -> bool { Profile(model).wind_mode() }

/// The ids asked in `0x010D`, in order: the model's `statusQuery` plus the ids its flags name and both game ids
/// (only the model's `gameId` when it has one), sorted. A model with no list gets [`DEFAULT_IDS`] (plus wind), or, with `findPhone`, the default list plus its extras.
pub fn ask_ids(model: Option<&Value>) -> Vec<u8> {
    let p = Profile(model);
    let base: Vec<u8> = match p.status_query() {
        Some(s) => s.split(' ').filter_map(|h| u8::from_str_radix(h, 16).ok()).collect(),
        None if p.find_phone() => default_ids(model),
        None => return default_ids(model),
    };
    let mut ids: BTreeSet<u8> = base.into_iter().collect();
    // A model whose capture proves its game id asks that one only: the other id gets a stale answer from some buds.
    match p.game_id() { Some(g) => { ids.insert(g); } None => ids.extend(GAME_IDS) }
    for (f, id) in [("windMode", FEATURE_WIND_NOISE), ("voiceBoost", 0x09), ("gameSoundFx", 0x27), ("autoVolume", 0x1C),
        ("holdVolume", 0x35), ("fastPair", 0x37), ("personalAnc", FEATURE_PERSONAL_NOISE), ("findPhone", 0x26), ("virtualBass", 0x36)] {
        if p.asks(f) { ids.insert(id); }
    }
    // The switch of BassWave and of realme dynamic sound is `1D` (report 222).
    if p.bass_engine() || p.bass_bands() == 3 { ids.insert(FEATURE_BASSWAVE); }
    ids.into_iter().collect()
}

fn default_ids(model: Option<&Value>) -> Vec<u8> {
    let mut ids = DEFAULT_IDS.to_vec();
    if asks_wind(model) { ids.push(FEATURE_WIND_NOISE); }
    ids
}

/// A OnePlus or OPPO model whose bitmap lacks `0xEF03`: the phone makes the 3D effect (OPPO-PROTOCOL.md section 18).
pub fn phone_spatial(model: Option<&Value>, bitmap: Option<&[u16]>) -> bool {
    Profile(model).hey_melody() && !Profile(model).spatial_toggle()
        && bitmap.is_some_and(|b| !b.is_empty() && !b.contains(&BUDS_SPATIAL))
}

/// `0x012A` on the buds, or `spatialModes` with `2`: the 3D row takes a type through `0x0422`.
pub fn spatial_by_type(model: Option<&Value>, bitmap: Option<&[u16]>) -> bool {
    !Profile(model).spatial_toggle() && (in_bitmap(bitmap, CMD_QUERY_SPATIAL_TYPE) || spatial_head_tracking(model))
}

/// `spatialModes` holds the number 2.
pub fn spatial_head_tracking(model: Option<&Value>) -> bool {
    Profile(model).spatial_head_tracking()
}

/// `hiRes` model with the codec list command: the row picks a codec instead of a switch.
pub fn codec_picker(model: Option<&Value>, bitmap: Option<&[u16]>) -> bool {
    Profile(model).hi_res() && in_bitmap(bitmap, CMD_QUERY_CODEC_LIST)
}

pub fn eq_presets(model: Option<&Value>, bitmap: Option<&[u16]>) -> bool {
    (1..=4).contains(&Profile(model).eq_kind()) && in_bitmap(bitmap, CMD_SET_EQ)
}

/// Custom presets show where the buds list `0x0418` and answered the preset list read: no answer, no section.
pub fn eq_custom(bitmap: Option<&[u16]>, read: bool) -> bool {
    read && in_bitmap(bitmap, CMD_SAVE_CUSTOM_EQ)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex16(s: &str) -> Vec<u16> { s.split_whitespace().map(|h| u16::from_str_radix(h, 16).unwrap()).collect() }

    /// The phone's `RowRulesTest.realLogsShowTheRowsTheBudsReport`, on the same file.
    #[test]
    fn real_logs_show_the_rows_the_buds_report() {
        let file: Value = serde_json::from_str(include_str!("../../../testdata/row_fixtures.json")).unwrap();
        let home = [WIND, GAME, HIRES, SPATIAL, GOLDEN, EQ, DUAL, ANC, EARBUDS];
        for f in file["fixtures"].as_array().unwrap() {
            let name = f["model"].as_str().unwrap();
            let m = models().iter().find(|x| x["name"] == name).unwrap_or_else(|| panic!("{name} not in models.json"));
            let bitmap = hex16(f["capabilities"].as_str().unwrap());
            let asked = ask_ids(Some(m));
            let reply: HashMap<u8, u8> = f["features"].as_str().unwrap().split_whitespace().filter_map(|e| {
                let (id, v) = e.split_once('=')?;
                Some((u8::from_str_radix(id, 16).ok()?, v.parse().ok()?))
            }).filter(|(id, _)| asked.contains(id)).collect();
            let got = rows(&Input { model: Some(m), reply: Some(&reply), bitmap: Some(&bitmap),
                eq_custom_read: bitmap.contains(&CMD_QUERY_EQ_ALL), ..Default::default() });
            let strs = |k: &str| f[k].as_array().unwrap().iter().map(|v| v.as_str().unwrap().to_string()).collect::<BTreeSet<_>>();
            let (expect, uncertain) = (strs("expect"), strs("uncertain"));
            for key in home.iter().filter(|k| !uncertain.contains(**k)) {
                assert_eq!(got.contains(key), expect.contains(*key), "{name} report {}: row {key}", f["report"]);
            }
        }
    }

    #[test]
    fn nothing_read_shows_earbuds_and_the_command_only_rows() {
        let m = find_model(Some("065414"), None);
        let got = rows(&Input { model: m, ..Default::default() });
        for key in [EARBUDS, FIND, FIT, ALERT_VOLUME, FIRMWARE] { assert!(got.contains(key), "{key}"); }
        for key in [WIND, GAME, ANC, EQ, WEAR, PERSONAL_ANC] { assert!(!got.contains(key), "{key}"); }
    }

    #[test]
    fn command_only_rows_follow_a_read_bitmap() {
        let reply = HashMap::new();
        let got = rows(&Input { reply: Some(&reply), bitmap: Some(&[CMD_FIT_TEST]), ..Default::default() });
        assert!(got.contains(FIT) && !got.contains(FIND) && !got.contains(FIRMWARE));
        let unread = rows(&Input { reply: Some(&reply), bitmap: None, ..Default::default() });
        assert!(unread.contains(FIND) && unread.contains(FIRMWARE));
    }

    #[test]
    fn manual_passes_the_bitmap_and_write_only_rows_show_by_flag() {
        let m = serde_json::json!({ "tapLevel": 1, "personalAnc": 1, "autoAnswer": 1 });
        let reply = HashMap::from([(FEATURE_PERSONAL_NOISE, 0)]);
        let base = Input { model: Some(&m), reply: Some(&reply), bitmap: Some(&[]), ..Default::default() };
        let auto = rows(&base);
        assert!(!auto.contains(TAP_LEVEL) && !auto.contains(PERSONAL_ANC) && auto.contains("autoAnswer"));
        let manual = rows(&Input { manual: true, ..base });
        assert!(manual.contains(TAP_LEVEL) && manual.contains(PERSONAL_ANC));
    }

    #[test]
    fn personal_anc_without_a_model_entry_counts_as_flag_on() {
        let reply = HashMap::from([(FEATURE_PERSONAL_NOISE, 0)]);
        let caps = [CMD_PERSONAL_NOISE];
        assert!(rows(&Input { reply: Some(&reply), bitmap: Some(&caps), ..Default::default() }).contains(PERSONAL_ANC));
        let known = serde_json::json!({ "id": "X" });
        assert!(!rows(&Input { model: Some(&known), reply: Some(&reply), bitmap: Some(&caps), ..Default::default() })
            .contains(PERSONAL_ANC));
    }

    #[test]
    fn device_rows_follow_the_route() {
        let reply = HashMap::from([(FEATURE_DUAL, 1)]);
        let row = |m: &Value, caps: &[u16]| rows(&Input { model: Some(m), reply: Some(&reply), bitmap: Some(caps), ..Default::default() });
        let plain = serde_json::json!({ "id": "X" });
        let none = row(&plain, &[]);
        assert!(none.contains(DUAL_DEVICES) && !none.contains(DUAL_MANAGE) && !none.contains(DUAL_FORGET));
        // realme Link's form: its models only. The bit is shared with 0x0112 (OnePlus Buds 4 ignore 0x040B).
        assert!(!row(&plain, &[CMD_DEVICE_ACTION]).contains(DUAL_MANAGE));
        let realme = serde_json::json!({ "id": "Z", "deviceAction": 1 });
        let tl = row(&realme, &[CMD_DEVICE_ACTION]);
        assert!(tl.contains(DUAL_MANAGE) && tl.contains(DUAL_FORGET));
        // HeyMelody's form needs the model's function and the command.
        let hm = serde_json::json!({ "id": "Y", "dualDevice": ["connectDisconnectDevice"] });
        let got = row(&hm, &[CMD_MULTI_CONNECT]);
        assert!(got.contains(DUAL_MANAGE) && !got.contains(DUAL_FORGET));
        let both = |c| c == CMD_MULTI_CONNECT || c == CMD_DEVICE_ACTION;
        assert_eq!(device_route(true, true, both), Some(CMD_MULTI_CONNECT));
        assert_eq!(device_route(false, true, both), Some(CMD_DEVICE_ACTION));
        assert_eq!(device_route(false, false, both), None);
        assert_eq!(device_route(true, true, |_| false), None);
    }

    #[test]
    fn custom_presets_need_the_command_and_the_answer() {
        let reply = HashMap::new();
        let row = |caps: &[u16], read| rows(&Input { reply: Some(&reply), bitmap: Some(caps), eq_custom_read: read, ..Default::default() });
        assert!(row(&[CMD_SAVE_CUSTOM_EQ], true).contains(EQ_CUSTOM) && row(&[CMD_SAVE_CUSTOM_EQ], true).contains(EQ));
        assert!(!row(&[CMD_SAVE_CUSTOM_EQ], false).contains(EQ_CUSTOM));
        assert!(!row(&[], true).contains(EQ_CUSTOM));
    }

    #[test]
    fn game_eq_needs_the_switch_and_the_command() {
        let reply = HashMap::from([(FEATURE_GAME_EQ, 1)]);
        let only_switch = rows(&Input { reply: Some(&reply), bitmap: Some(&[]), ..Default::default() });
        assert!(!only_switch.contains(GAME_EQ));
        let both = rows(&Input { reply: Some(&reply), bitmap: Some(&[CMD_GAME_EQ_STATE]), ..Default::default() });
        assert!(both.contains(GAME_EQ));
    }

    #[test]
    fn ask_ids_add_the_flag_ids() {
        let m = serde_json::json!({ "statusQuery": "05 04", "autoVolume": 1 });
        assert_eq!(ask_ids(Some(&m)), [0x04, 0x05, 0x06, 0x1C, 0x28]);
        assert_eq!(ask_ids(None), DEFAULT_IDS);
        let find = serde_json::json!({ "findPhone": 1 });
        assert!(ask_ids(Some(&find)).contains(&0x26));
        let dynamic = serde_json::json!({ "statusQuery": "05", "bassBands": 3 });
        assert!(ask_ids(Some(&dynamic)).contains(&FEATURE_BASSWAVE));
        let engine = serde_json::json!({ "statusQuery": "05", "bassEngine": 1 });
        assert!(ask_ids(Some(&engine)).contains(&FEATURE_BASSWAVE));
    }

    #[test]
    fn a_firmware_gate_hides_the_wind_row_on_old_firmware() {
        // Report 225: realme Buds Wireless 3 on 1.1.0.65 answers 1A=0; realme Link shows wind from 1.1.0.100.
        let m = serde_json::json!({"windMode": 1, "windFirmware": "1.1.0.100"});
        let reply = HashMap::from([(FEATURE_WIND_NOISE, 0)]);
        let at = |fw| rows(&Input { model: Some(&m), reply: Some(&reply), bitmap: Some(&[]), firmware: fw, ..Default::default() });
        assert!(!at(Some("1.1.0.65")).contains(WIND));
        assert!(!at(None).contains(WIND));
        assert!(at(Some("1.1.0.100")).contains(WIND));
        assert!(at(Some("1.2.0.1")).contains(WIND));
        let open = serde_json::json!({"windMode": 1});
        assert!(rows(&Input { model: Some(&open), reply: Some(&reply), bitmap: Some(&[]), ..Default::default() }).contains(WIND));
    }
}
