//! Types, constants and model data both protocols share: command and feature ids, the model list, `Event` (what
//! either decoder produces), `Caps`, `AncModes`, equalizer and hearing helpers, and the packet log's text.
//! No decoding of typed messages here: that is `protocol.rs` (legacy) and `buds_core` (new). The packet bytes are built here.
// The ids stay listed in full, used or not.

use serde_json::Value;

pub const CMD_HANDSHAKE: u16 = 0x0100;

pub const CMD_QUERY_PRODUCT_ID: u16 = 0x0103;

pub const CMD_QUERY_BATTERY: u16 = 0x0106;

pub const CMD_QUERY_WEARING: u16 = 0x0109;

pub const CMD_QUERY_ANC: u16 = 0x010C;

pub const CMD_QUERY_STATUS: u16 = 0x010D;

/// Several queries in one frame (bitmap bit 56), answered by one or more `0x812F` (`OpoProtocol.CMD_BATCH`).
pub const CMD_BATCH: u16 = 0x012F;

pub const CMD_BATCH_REPLY: u16 = 0x812F;

pub const CMD_QUERY_BROADCAST: u16 = 0x0200;

/// Subscribe one event (`<id>`), for buds without `0x0205` in their bitmap `[VENDOR]`.
pub const CMD_REGISTER_ONE: u16 = 0x0201;

pub const CMD_REGISTER_NOTIFY: u16 = 0x0205;

pub const CMD_SET_FEATURE: u16 = 0x0403;

pub const CMD_SET_ANC: u16 = 0x0404;

/// `01` start / `00` stop, both buds (OPPO-PROTOCOL.md section 18 Find my earbuds).
pub const CMD_FIND_BUDS: u16 = 0x0400;

/// `<level>` 1..10, ack `8427 00 <level>`; read `0x0130` -> `00 <level>` (OPPO-PROTOCOL.md section 18).
pub const CMD_SET_ALERT_VOLUME: u16 = 0x0427;

pub const CMD_QUERY_ALERT_VOLUME: u16 = 0x0130;
pub const CMD_QUERY_VOLUME_ENHANCER: u16 = 0x0110;

/// `<level>` 1..5; read `0x0133` -> `00 <level> <default>` (OPPO-PROTOCOL.md section 18, unverified).
pub const CMD_SET_TAP_LEVEL: u16 = 0x042D;

pub const CMD_QUERY_TAP_LEVEL: u16 = 0x0133;

pub const CMD_FIT_TEST: u16 = 0x0405;

pub const CMD_GOLDEN_DETECT: u16 = 0x040D;

/// Personalized ANC (OPPO-PROTOCOL.md section 20, unverified): `<action>` 1 test / 2 use the stored result / 3 cancel, ack `8412 <status>`;
/// `0x011A` -> `00 <exist>`; the test's result is push `0B <r>` (0 applied, 1-5 a reason it failed).
pub const CMD_PERSONAL_NOISE: u16 = 0x0412;

pub const CMD_QUERY_PERSONAL_NOISE: u16 = 0x011A;

pub const FEATURE_PERSONAL_NOISE: u8 = 0x0C;

/// Game sound type `<type> 01`; read `0x012B` -> `00 <selected> <count> <types>` (OPPO-PROTOCOL.md section 18).
pub const CMD_GAME_SOUND: u16 = 0x0423;

pub const CMD_QUERY_GAME_SOUND: u16 = 0x012B;

/// Game equalizer (OPPO-PROTOCOL.md section 18): switch feature `21`, and `0x0420 01 <state>` tells the buds that a
/// game app is open. The state applies only while the switch is on.
pub const CMD_GAME_EQ_STATE: u16 = 0x0420;

pub const FEATURE_GAME_EQ: u8 = 0x21;

/// Head gesture mapping `<type>` (0 nod answers, 1 shake answers); read `0x0134`, the type comes as push `F5`.
pub const CMD_SET_HEAD_MOTION: u16 = 0x0431;

pub const CMD_QUERY_HEAD_MOTION: u16 = 0x0134;

pub const CMD_QUERY_FIRMWARE: u16 = 0x0105;

pub const CMD_QUERY_EQ: u16 = 0x010F;

pub const CMD_QUERY_EQ_ALL: u16 = 0x0122;

pub const CMD_QUERY_BASSWAVE: u16 = 0x0124;
/// realme dynamic sound: all band levels in one reply (bitmap bit 54).
pub const CMD_QUERY_BASS_BANDS: u16 = 0x012C;

pub const CMD_SET_EQ: u16 = 0x0406;

pub const CMD_SAVE_CUSTOM_EQ: u16 = 0x0418;

pub const CMD_SET_BASSWAVE: u16 = 0x041B;

pub const EVT_EQ_CHANGED: u16 = 0x0504;

/// Time request (OPPO-PROTOCOL.md section 11): answered `8500 <its seq> 00 <unix seconds u32 LE>`, as HeyMelody does.
pub const REQ_TIME: u16 = 0x0500;

pub const FEATURE_BASSWAVE: u8 = 0x1D;

pub const FEATURE_POWER_SAVING: u8 = 0x17;
/// Lost reminder (HeyMelody: earbud fall detection). On, the buds set wear bit 3 when a bud falls out.
pub const FEATURE_LOST_REMINDER: u8 = 0x16;

pub const FEATURE_HEARING_OPTIMIZE: u8 = 0x38;

pub const EVT_PUSH: u16 = 0x0204;
/// realme find phone (HeyMelody models: the camera shutter). Never answered.
pub const REQ_FIND_PHONE: u16 = 0x0502;

/// Dual connection (OPPO-PROTOCOL.md section 19): switch `0x11`; the device list `0x0112` -> `8112 00 <list>`, push `0204 06 <list>`.
/// Each toggle is followed by `0x0413 08 00 <00 after on | 01 after off>` (HeyMelody's, meaning unknown).
pub const FEATURE_DUAL: u8 = 0x11;

pub const CMD_QUERY_DEVICES: u16 = 0x0112;

pub const CMD_DUAL_FOLLOWUP: u16 = 0x0413;

/// Device manager (OPPO-PROTOCOL.md section 19, unverified): `01|02 <MAC>` connect / disconnect, `04 00` preferred device automatic,
/// `04 01 <MAC>`; read `0x0132 02` -> `00 02 <00 | 01 <MAC>>`. MACs in written order (the list's reversed).
pub const CMD_MULTI_CONNECT: u16 = 0x0429;

pub const CMD_QUERY_PREFERRED: u16 = 0x0132;

/// realme Link's device action (OPPO-PROTOCOL.md section 19): `01 <MAC> <00 disconnect | 01 connect | 02 forget>`.
/// The MAC is in list order. Bitmap bit 29 also covers `0x0112`, so the bit does not prove it: OnePlus Buds 4 list
/// it and do not answer. Only the models realme Link manages with it (`deviceAction`) get it.
pub const CMD_DEVICE_ACTION: u16 = 0x040B;

/// The command for one action on another device: HeyMelody's `0x0429` where the model lists the function
/// (`listed`) and the buds take it, else realme Link's `0x040B` on its models (`realme`). `None`: neither.
pub fn device_route(listed: bool, realme: bool, accepts: impl Fn(u16) -> bool) -> Option<u16> {
    if listed && accepts(CMD_MULTI_CONNECT) { Some(CMD_MULTI_CONNECT) }
    else if realme && accepts(CMD_DEVICE_ACTION) { Some(CMD_DEVICE_ACTION) }
    else { None }
}

/// Game mode's `0x0403` switch: `0x28` on buds with game sound (`0x0423`), `0x06` elsewhere (OPPO-PROTOCOL.md section 16).
pub const FEATURE_GAME_MODE: u8 = 0x06;

pub const FEATURE_GAME_MODE_MAIN: u8 = 0x28;

/// `0x0205`, count first; never shorter than `03 01 02 03` (OPPO-PROTOCOL.md section 8).
/// The events to subscribe to: ours, kept to those the buds offer in `0x8200` when they sent one, as
/// HeyMelody subscribes to the offered list only (OPPO-PROTOCOL.md section 8). Some firmwares never ack a list with others.
pub fn notify_ids(caps: &Caps, offered: Option<&[u8]>) -> Vec<u8> {
    let mut ids = vec![1, 2, 3];
    if caps.supports(CMD_FIT_TEST) { ids.push(0x04); }
    if caps.supports(CMD_GOLDEN_DETECT) { ids.push(0x08); }
    if caps.supports(CMD_PERSONAL_NOISE) { ids.push(0x0B); }
    if let Some(o) = offered { ids.retain(|i| o.contains(i)); }
    ids
}

/// realme Link's wind noise switch; asked only for models with the `windMode` flag.
pub const FEATURE_WIND_NOISE: u8 = 0x1A;

/// High-quality audio (Hi-Res) and 3D audio: exclusive `0x0403` switches, OPPO-PROTOCOL.md section 18 Spatial sound and Hi-Res.
pub const FEATURE_HIRES: u8 = 0x18;

pub const FEATURE_SPATIAL: u8 = 0x1B;

/// Spatial type `<type>` (0 off, 1 fixed, 2 head tracking) on buds with `0x012A` instead of feature `1B`:
/// read `0x012A` -> `00 <type>`, pushed as `0x0510 <type>`. `[VENDOR]`
pub const CMD_SET_SPATIAL_TYPE: u16 = 0x0422;

pub const CMD_QUERY_SPATIAL_TYPE: u16 = 0x012A;

pub const EVT_SPATIAL_TYPE: u16 = 0x0510;

/// Who renders 3D audio: `00` the buds, `01` the phone. realme Link sends `00` on connect. `[VENDOR]`
pub const CMD_SPATIAL_SOURCE: u16 = 0x041E;

/// Codec picker (`hiRes` models): current codec `0x0114` -> `00 <codec>`, offered `0x0123` ->
/// `00 <u16 LE mask>`, write `0x041A` ([crate::cmd::codec]); the buds restart after a write. `[VENDOR]`
pub const CMD_QUERY_CODEC: u16 = 0x0114;

pub const CMD_QUERY_CODEC_LIST: u16 = 0x0123;

pub const CMD_SET_CODEC: u16 = 0x041A;

/// The codecs in a `0x8123` mask (bit k = codec k+1); LHDC (7) is dropped when LHDC V5 (8) is offered too.
pub fn codecs_of(mask: u16) -> Vec<u8> {
    let all: Vec<u8> = (1..=8).filter(|c| mask & (1 << (c - 1)) != 0).collect();
    if all.contains(&8) { all.into_iter().filter(|&c| c != 7).collect() } else { all }
}

pub fn codec_name(codec: u8) -> String {
    codec.checked_sub(1)
        .and_then(|i| ["SBC", "AAC", "LDAC", "aptX", "aptX HD", "aptX Adaptive", "LHDC", "LHDC"].get(i as usize))
        .map_or_else(|| format!("#{codec}"), |n| (*n).to_string())
}

/// `0x010D`: count, then the feature ids ([`crate::row_rules::ask_ids`], the phone's `RowRules.askQuery`).
pub fn status_query(model: Option<&serde_json::Value>) -> Vec<u8> {
    let ids = crate::row_rules::ask_ids(model);
    let mut q = vec![ids.len() as u8];
    q.extend(ids);
    q
}

/// What the buds said they accept. Before the handshake reply, everything is assumed (as the phone app does).
#[derive(Default, Clone)]
pub struct Caps(pub Option<Vec<u16>>);

impl Caps {
    /// The `0x8100` table is `buds_core::msg::Bitmap`'s.
    pub fn parse(payload: &[u8]) -> Option<Caps> {
        crate::msg::Bitmap::parse(payload).map(|b| Caps(b.commands().map(<[u16]>::to_vec)))
    }
    pub fn supports(&self, cmd: u16) -> bool { self.0.as_ref().map_or(true, |c| c.contains(&cmd)) }
    /// The packet log's text: the commands in hex.
    fn text(&self) -> String {
        self.0.as_ref().map_or("no list".into(), |c| c.iter().map(|x| format!("{x:04X}")).collect::<Vec<_>>().join(" "))
    }
    /// The buds answered the bitmap query.
    pub fn read(&self) -> bool { self.0.is_some() }
    pub fn game_mode_id(&self) -> u8 {
        if self.supports(CMD_GAME_SOUND) { FEATURE_GAME_MODE_MAIN } else { FEATURE_GAME_MODE }
    }
}

// --- Models and ANC modes (`ModelCatalog.kt`, `AncModes.kt`, OPPO-PROTOCOL.md sections 6 and 14) ---

pub const OFF: &str = "Off";

pub const TRANSPARENCY: &str = "Transparency";

pub const ADAPTIVE: &str = "Adaptive";

/// Low to high, then Smart (the firmware picks the level).
pub const LEVELS: [&str; 4] = ["ANC-Light", "ANC-Medium", "ANC-Deep", "ANC-Smart"];

const NC: &str = "ANC";

/// The phone app's own file, embedded at build time: one list for both apps.
static MODELS_JSON: &str = include_str!("../../../app/src/main/assets/models.json");

pub fn models() -> &'static [Value] {
    use std::sync::OnceLock;
    static LIST: OnceLock<Vec<Value>> = OnceLock::new();
    LIST.get_or_init(|| {
        let v: Value = serde_json::from_str(MODELS_JSON).expect("models json");
        v["whiteList"].as_array().cloned().unwrap_or_default()
    })
}

/// The Soundcore models of the same file (`soundcore`: id and name), for the model lists.
pub fn soundcore_models() -> &'static [Value] {
    use std::sync::OnceLock;
    static LIST: OnceLock<Vec<Value>> = OnceLock::new();
    LIST.get_or_init(|| {
        let v: Value = serde_json::from_str(MODELS_JSON).expect("models json");
        v["soundcore"].as_array().cloned().unwrap_or_default()
    })
}

/// `ModelCatalog.find`: the product id (unique in the list), else the device name (a renamed device has none), else the
/// one model whose name differs only in case, spaces and punctuation.
pub fn find_model(id: Option<&str>, name: Option<&str>) -> Option<&'static Value> {
    let m = models();
    let by_name = |x: &&Value| name.is_some() && x["name"].as_str() == name;
    let by_id = |x: &&Value| id.is_some_and(|id| x["id"].as_str().is_some_and(|i| i.eq_ignore_ascii_case(id)));
    // HeyMelody's order (OPPO-PROTOCOL.md section 6): name and id, then name, then id.
    m.iter().find(|x| by_name(x) && by_id(x)).or_else(|| m.iter().find(by_name)).or_else(|| m.iter().find(by_id)).or_else(|| {
        let name = squash(name?);
        let mut close = m.iter().filter(|x| x["name"].as_str().is_some_and(|n| squash(n) == name));
        close.next().filter(|_| !name.is_empty() && close.next().is_none())
    })
}

fn squash(s: &str) -> String { s.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect() }

pub fn is_known_name(name: &str) -> bool { models().iter().any(|m| m["name"].as_str() == Some(name)) }

#[derive(Default, Clone)]
pub struct AncModes {
    /// Mode name -> SET bit, in the model's order.
    set: Vec<(String, u8)>,
    /// Report bit -> mode name ([NC] where the report names no level).
    report: Vec<(u8, String)>,
}

fn mode_name(t: i64) -> Option<&'static str> {
    Some(match t {
        1 => OFF,
        2 => TRANSPARENCY,
        3 => "ANC-Light",
        8 => "ANC-Medium",
        4 => "ANC-Deep",
        5 => NC,
        10 => ADAPTIVE,
        7 => "ANC-Smart",
        6 => "Voice",
        _ => return None,
    })
}

fn mode_of(v: &Value) -> Option<(&'static str, u8)> {
    Some((mode_name(v["mode"].as_i64()?)?, v["slot"].as_u64()? as u8))
}

impl AncModes {
    /// A model without `ancModes` (or none detected) gets no modes: a wrong bit sets another mode silently.
    pub fn of(model: Option<&Value>) -> AncModes {
        crate::profile::Profile(model).anc_modes().map(|a| Self::parse(a)).unwrap_or_default()
    }

    fn parse(modes: &[Value]) -> AncModes {
        let mut m = AncModes::default();
        fn put(set: &mut Vec<(String, u8)>, n: &str, b: u8) {
            if !set.iter().any(|(x, _)| x == n) { set.push((n.into(), b)); }
        }
        for top in modes {
            let Some((name, bit)) = mode_of(top) else { continue };
            let shown = if name == "Voice" { TRANSPARENCY } else { name };
            if !top["decideByEarDevice"].as_bool().unwrap_or(false) { put(&mut m.set, name, bit); }
            m.report.push((bit, shown.into()));
            for child in top["variants"].as_array().into_iter().flatten() {
                let Some((cn, cb)) = mode_of(child) else { continue };
                // A child that repeats its parent (Off's bit 3) is a report value only.
                if cn != name { put(&mut m.set, cn, cb); }
                m.report.push((cb, if cn == "Voice" { shown } else { cn }.into()));
            }
        }
        // Plain noise cancelling with no levels is offered as the one level the UI has for it.
        if let Some(i) = m.set.iter().position(|(n, _)| n == NC) {
            let (_, b) = m.set.remove(i);
            if !LEVELS.iter().any(|l| m.supports(l)) { m.set.push(("ANC-Medium".into(), b)); }
        }
        m.set.retain(|(n, _)| n != "Voice");
        m
    }

    pub fn supports(&self, mode: &str) -> bool { self.set.iter().any(|(n, _)| n == mode) }
    pub fn is_empty(&self) -> bool { self.set.is_empty() }
    /// The mode names, in the model's order.
    pub fn names(&self) -> Vec<String> { self.set.iter().map(|(n, _)| n.clone()).collect() }
    pub fn bit(&self, mode: &str) -> Option<u8> { self.set.iter().find(|(n, _)| n == mode).map(|x| x.1) }
    /// The mode name of a SET bit, for the packet log.
    pub fn name_of_bit(&self, bit: u8) -> Option<&str> { self.set.iter().find(|(_, b)| *b == bit).map(|x| x.0.as_str()) }
    pub fn levels(&self) -> Vec<&'static str> { LEVELS.into_iter().filter(|l| self.supports(l)).collect() }
    /// The level (not Smart) whose SET bit this is.
    pub fn level_for_bit(&self, bit: u8) -> Option<&'static str> { LEVELS[..3].iter().copied().find(|l| self.bit(l) == Some(bit)) }

    /// True when the value reports plain noise cancelling, which names no level.
    pub fn is_nc(&self, raw: u32) -> bool {
        raw != 0 && self.report.iter().any(|(b, m)| *b == raw.trailing_zeros() as u8 && m == NC)
    }

    /// The mode a `0x810C` / `0x0204` value reports. A plain "noise cancelling" bit names no level:
    /// `current_level` if these buds have it, else their first.
    pub fn mode_for_raw(&self, raw: u32, current_level: Option<&str>) -> Option<String> {
        if raw == 0 { return None; }
        let bit = raw.trailing_zeros() as u8;
        let mode = &self.report.iter().find(|(b, _)| *b == bit)?.1;
        if mode != NC { return Some(mode.clone()); }
        let levels = self.levels();
        current_level.filter(|l| levels.contains(l)).or(levels.first().copied()).map(Into::into)
    }
}

// --- Equalizer (OPPO-PROTOCOL.md section 17 Equalizer, `EqCodec`) ---

#[derive(Clone, PartialEq, Debug)]
pub struct Preset {
    pub id: u8,
    pub name: String,
    pub freqs: Vec<u16>,
    pub gains: Vec<i8>,
    pub selected: bool,
    /// Gain range as (min, max), `FA 06` = -6..+6; echoed back verbatim.
    pub tag: [u8; 2],
}

pub const EQ_CREATE: u8 = 0x01;

/// Select AND save in one frame (a band edit or a rename is the same).
pub const EQ_SAVE: u8 = 0x02;

pub const EQ_DELETE: u8 = 0x03;

pub const EQ_GAIN: i32 = 6;

/// The gain range of a new preset, [`Preset::tag`].
pub const EQ_RANGE: [u8; 2] = [(-EQ_GAIN) as i8 as u8, EQ_GAIN as u8];

/// HeyMelody's bands where the model gives none (`customEqBands`).
pub const EQ_DEFAULT_FREQS: [u16; 6] = [62, 250, 1000, 4000, 8000, 16000];

impl Preset {
    pub fn new(name: &str, freqs: Vec<u16>) -> Preset {
        let gains = vec![0; freqs.len()];
        Preset { id: 0, name: name.into(), freqs, gains, selected: false, tag: EQ_RANGE }
    }

    /// `0x0418` payload: `<action> <tag> <id> <nameLen> <name> <bandCount> [freq u16 LE, gain s8]...`
    pub fn encode(&self, action: u8) -> Vec<u8> {
        let mut out = vec![action, self.tag[0], self.tag[1], self.id, self.name.len() as u8];
        out.extend_from_slice(self.name.as_bytes());
        out.push(self.freqs.len() as u8);
        for (f, g) in self.freqs.iter().zip(&self.gains) {
            out.extend_from_slice(&f.to_le_bytes());
            out.push(*g as u8);
        }
        out
    }
}

/// `customEqMax`, else 3.
pub fn eq_max_custom(model: Option<&Value>) -> usize {
    crate::profile::Profile(model).custom_eq_limit()
}

pub fn eq_model_freqs(model: Option<&Value>) -> Vec<u16> {
    crate::profile::Profile(model).custom_eq_bands()
        .map(|a| a.iter().filter_map(|f| f.as_u64().map(|f| f as u16)).collect())
        .unwrap_or_else(|| EQ_DEFAULT_FREQS.to_vec())
}

/// The model's built-in presets as (`0x0406` id, `strings.xml` key), in HeyMelody's order (`EqActivity.builtInPresets`).
/// An unknown model has none, as on Android: another model's ids would be a guessed write.
pub fn eq_builtins(model: Option<&Value>, firmware: Option<&str>) -> Vec<(u8, &'static str)> {
    let modes: Vec<Value> = match model {
        Some(m) => {
            // The lower non-zero of the two buds' versions; unknown = 0.
            let nums: Vec<i64> = firmware.unwrap_or("").split('.').map(|p| p.parse().unwrap_or(0)).collect();
            let version = if nums.len() == 3 { nums[..2].iter().copied().filter(|&n| n != 0).min().unwrap_or(0) } else { nums.first().copied().unwrap_or(0) };
            let mut v: Vec<Value> = ["eqPresetsCompat", "eqPresetsByFirmware", "eqPresets"].iter()
                .flat_map(|k| m[*k].as_array().cloned().unwrap_or_default())
                .filter(|e| e["minFirmware"].as_i64().unwrap_or(0) <= version)
                .collect();
            v.sort_by_key(|e| e["order"].as_i64().unwrap_or(0));
            v
        }
        None => return vec![],
    };
    let p = crate::profile::Profile(model);
    let alt = p.eq_alt_names() || p.eq_kind() == 2;
    modes.iter().filter_map(|m| {
        let key = match m["mode"].as_i64()? {
            1 => if alt { "eq_nature_balance" } else { "eq_classic" },
            2 => if alt { "eq_bass_boost" } else { "eq_dynamic_bass" },
            3 | 14 | 32 => "eq_clear_vocals",
            4 => if p.eq_gentle4() { "eq_gentle" } else { "eq_clear" },
            5 | 35 => "eq_default",
            6 | 36 => "eq_dyn_simple",
            7 | 37 => "eq_dyn_warm",
            8 | 38 => "eq_dyn_punchy",
            9 | 39 => "eq_dyn_real",
            10 => "eq_hisaishi",
            11 | 17 => "eq_balanced",
            12 => "eq_bass",
            13 => "eq_bold",
            15 => "eq_gentle",
            16 => "eq_enco_x_classic",
            18 => "eq_reno_dawn",
            19 => "eq_hans_zimmer",
            20 => "eq_natural_inspiration",
            21 => "eq_reno_sunrise",
            22 => "eq_nature_balance",
            23 => "eq_punchy",
            24 => "eq_spacious",
            25 => "eq_reno_galaxy",
            26 => "eq_ultimate",
            27 => "eq_hd_clarity",
            28 => "eq_pure_vocals",
            29 => "eq_thundering_bass",
            30 => "eq_dyn_featured",
            31 => "eq_bass_boost",
            33 => "eq_galactic",
            34 => "eq_vibrant",
            40 => "eq_dyn_vocal",
            41 => "eq_clear_crisp",
            42 => "eq_dyn_original",
            43 => "eq_dyn_hires",
            46 => "eq_crisp_highs",
            // realme Link's four presets; HeyMelody has none, so the types are ours (OPPO-PROTOCOL.md section 17).
            101 => "eq_nature_balance",
            102 => "eq_bass_boost",
            103 => "eq_clear_vocals",
            104 => "eq_clear_bass",
            // realme Buds T01 (report 25): 0x0406 ids 0, 1, 2 are Bass Boost+, Balanced, Bright.
            105 => "eq_bass_boost_plus",
            106 => "eq_bright",
            _ => return None, // unnamed in HeyMelody too
        };
        Some((m["slot"].as_u64()? as u8, key))
    }).collect()
}

// --- Hearing profile (OPPO-PROTOCOL.md section 20 Golden Sound) ---

/// On / off; it applies the record stored on the buds.
pub const FEATURE_HEARING: u8 = 0x0B;

pub const CMD_HEARING_RECORD: u16 = 0x040E;

pub const CMD_HEARING_RESTORE: u16 = 0x0411;

pub const CMD_HEARING_SCAN_DATA: u16 = 0x0415;

pub const CMD_HEARING_FILTER: u16 = 0x0116;

pub const CMD_HEARING_SCAN_FILTER: u16 = 0x011F;

pub const CMD_HEARING_ACTIVE: u16 = 0x0115;

pub const CMD_HEARING_ACTIVE_SCAN: u16 = 0x011E;

/// The hearing test slider's 25 stops.
pub const HEARING_STOPS: [i8; 25] = [-120, -88, -55, -52, -49, -45, -41, -38, -35, -30, -25, -22, -19, -15, -11, -8, -5, -1, 3, 5, 7, 10, 13, 15, 17];

/// The values a result can hold; a stop is saved as the nearest one.
const HEARING_RESULTS: [i8; 12] = [-55, -49, -41, -35, -25, -19, -11, -5, 3, 7, 13, 17];

/// Where each tone starts (`-30`), and the stop from which HeyMelody warns about loudness (value 10).
pub const HEARING_START: usize = 9;

pub const HEARING_LOUD: usize = 21;

pub fn hearing_snap(v: i8) -> i8 { *HEARING_RESULTS.iter().min_by_key(|r| (**r as i32 - v as i32).abs()).unwrap() }

/// A frame to send: (command, payload).
pub type Frame = (u16, Vec<u8>);

pub type Curves = (u32, Vec<f32>, Vec<f32>);

#[derive(Clone, Debug)]
pub enum HearingEv {
    /// Push `08`: kind 2 test / 4 scan, status (1/3 audio playing, 5 a bud out, 7/10/255 failed).
    Status(u8, u8),
    /// `0x840D` / `0x840E`: the buds refused a start or a tone (non-zero status).
    Refused(u8),
    /// Push `0E`: the ear scan finished.
    EarScan(u32, Vec<u8>),
    /// `0x8116`: a result's enhance type, and its hearing filters.
    Filter(u32, u8, Option<Curves>),
    /// `0x811F`: a record's ear-scan filters.
    ScanCurves(u32, Curves),
    /// `0x8115`: the record on the buds.
    Active(u32, String, [i8; 12]),
    /// `0x811E`: its ear-scan data.
    ActiveScan(u32, Vec<u8>),
}

/// HeyMelody's radar axes (Hz), in its order (80 at the top, clockwise), and each one's scale in dB.
pub const HEARING_AXES: [u32; 6] = [80, 10000, 4800, 2400, 1200, 250];

const AXIS_SCALE: [f64; 6] = [7.5, 15.0, 15.0, 12.5, 12.5, 7.5];

/// The summed response of biquads (a0 a1 a2 b0 b1 b2 each) at `freq`, in dB.
fn response_db(c: &[f32], fs: u32, freq: u32) -> f64 {
    let w = 2.0 * std::f64::consts::PI * freq as f64 / fs as f64;
    let mag = |x: &[f32]| {
        let (x0, x1, x2) = (x[0] as f64, x[1] as f64, x[2] as f64);
        (x0 + x1 * w.cos() + x2 * (2.0 * w).cos()).hypot(-x1 * w.sin() - x2 * (2.0 * w).sin())
    };
    c.chunks_exact(6).map(|k| (mag(&k[..3]), mag(&k[3..]))).filter(|(d, n)| *d > 0.0 && *n > 0.0)
        .map(|(d, n)| 20.0 * (n / d).log10()).sum()
}

/// One ear's radar radii (0..10, 10 = no change, at least 2), from its hearing and ear-scan filters.
pub fn hearing_radar(hearing: &[f32], scan: Option<(&[f32], u32)>) -> [f32; 6] {
    std::array::from_fn(|i| {
        let db = response_db(hearing, 44100, HEARING_AXES[i]) + scan.map_or(0.0, |(c, fs)| response_db(c, fs, HEARING_AXES[i]));
        (-db.abs() * 10.0 / AXIS_SCALE[i] + 10.0).max(2.0) as f32
    })
}

// --- Gestures (OPPO-PROTOCOL.md sections 14 and 15) ---

/// The gesture table: read `0x0108` -> `<status> <count>` then `<dev> <btn> <act> <fn>` entries; write `0x0401`
/// `<count> <entries>`. A gesture change sends one entry in each frame (OPPO-PROTOCOL.md section 15).
pub const CMD_QUERY_KEY_FUNCTION: u16 = 0x0108;

pub const CMD_SET_KEY_FUNCTION: u16 = 0x0401;

/// The on-call group; its writes are one entry with `dev 04` (both buds).
pub const BUTTON_ON_CALL: u8 = 0x06;

/// realme both-buds hold (issue #8): `04 01 04 <fn>`, read back as its own `dev 04` entry.
pub const BUTTON_PRIMARY: u8 = 0x01;

/// The hold's noise cycle: one shared, or per bud on models with `holdMask`.
pub const HOLD_TYPE_SHARED: u8 = 1;

pub const HOLD_TYPE_LEFT: u8 = 3;

pub const HOLD_TYPE_RIGHT: u8 = 4;

/// One device on the buds' list.
#[derive(Clone, PartialEq, Debug)]
pub struct PairedDevice {
    /// In written order.
    pub mac: [u8; 6],
    pub name: String,
    pub connected: bool,
    /// Flags bit 0: the device reading the list.
    pub this_device: bool,
}

// --- Incoming packets ---

pub enum Event {
    Firmware(String),
    /// `0x8200`: the events the buds offer.
    Offered(Vec<u8>),
    EqCurrent(u8),
    EqCustom(Vec<Preset>),
    BassLevel(i8),
    /// `0x812C`: `(band 1-3, level)`.
    BassBands(Vec<(u8, i8)>),
    Caps(Caps),
    ProductId(String),
    /// (index 1 left / 2 right / 3 case, level, charging)
    Battery(Vec<(u8, u8, bool)>),
    /// (component 1 left / 2 right / 3 case, status), and the fall flag (status bit 3), OPPO-PROTOCOL.md section 13
    Wear(Vec<(u8, u8)>, bool),
    AncRaw(u32),
    /// The level Smart chose, as a SET bit mask: `0x810C` `00 04 01 <mask>`, push `03 04 01 <mask>`.
    SmartLevel(u32),
    /// Push `05 ...`, the whole payload: read it with [game_on].
    GameMode(Vec<u8>),
    /// `0x810D`: feature id -> value
    Features(Vec<(u8, u8)>),
    /// `0x0503`: switches the buds changed, after a `0x0403` write or a gesture.
    FeaturePush(Vec<(u8, u8)>),
    AlertVolume(u8),
    VolumeEnhancer(bool),
    /// (selected, offered types)
    GameSound(u8, Vec<u8>),
    HeadMotion(u8),
    /// `0x0204 F1`: a gesture fired: side, the reported gesture, the function.
    Button { side: u8, act: u8, func: u8 },
    SpatialType(u8),
    Codec(u8),
    Codecs(Vec<u8>),
    /// Fit test result, left and right status (OPPO-PROTOCOL.md section 20: 1 good, 0 average, 6 poor, else an error; 0xFF missing).
    FitResult(u8, u8),
    PncStored(bool),
    PncAck(u8),
    PncResult(u8),
    /// (level, the buds' default)
    TapLevel(u8, u8),
    /// The level alone, from a push; the default stays from the last read.
    TapPush(u8),
    Devices(Vec<PairedDevice>),
    Hearing(HearingEv),
    /// `0x8108`: the gesture table, `[dev, btn, act, fn]` each.
    KeyFunctions(Vec<[u8; 4]>),
    /// `0x810C 00 02 <type> <mask LE>`: the hold's noise cycle.
    HoldMask(u8, u32),
    /// None = automatic.
    Preferred(Option<[u8; 6]>),
}

/// These models put the game state at payload[3], not payload[1] (OPPO-PROTOCOL.md section 10 push `05`) `[VENDOR]`, unverified.
const GAME_STATE_AT_3: [&str; 4] = ["062410", "062810", "063010", "063410"];

/// Push `05 <state>`, or `05 .. .. <state>` on [GAME_STATE_AT_3]. Non-zero = on.
pub fn game_on(pl: &[u8], product: Option<&str>) -> Option<bool> {
    let at = if product.is_some_and(|p| GAME_STATE_AT_3.iter().any(|x| x.eq_ignore_ascii_case(p))) { 3 } else { 1 };
    pl.get(at).map(|&b| b != 0)
}

/// The name of a `0x0403` / `0x810D` switch id in the packet log (OPPO-PROTOCOL.md section 16).
pub fn feature_name(id: u8) -> Option<&'static str> {
    Some(match id {
        0x04 => "Auto play/pause", 0x05 => "Id 05", 0x06 => "Low latency", 0x07 => "Party mode", 0x08 => "Auto-answer",
        0x09 => "Vocal enhancement", 0x0B => "Hearing profile", 0x0C => "Personalised ANC", 0x0F => "Zen mode",
        0x11 => "Dual connection", 0x13 => "Sound record", 0x16 => "Lost reminder", 0x17 => "Power saving",
        0x18 => "High-quality audio", 0x1A => "Wind noise reduction", 0x1B => "3D audio", 0x1C => "Smart volume",
        0x1D => "Bass boost", 0x1E => "Log collection", 0x21 => "Game equalizer", 0x26 => "Find phone",
        0x27 => "Game sound effects", 0x28 => "Low latency (main)", 0x30 => "Adaptive volume", 0x31 => "Adaptive ear",
        0x32 => "Conversation awareness", 0x35 => "Hold for volume", 0x36 => "Virtual bass", 0x37 => "Swift Pair",
        0x38 => "Hearing optimisation", 0x3A => "Pause when asleep", 0x3B => "Head gestures",
        _ => return None,
    })
}

/// `<name> on|off|<value>` for each switch; an id without a name keeps its hex id.
fn switches(f: &[(u8, u8)]) -> String {
    f.iter().map(|&(id, v)| {
        let name = feature_name(id).map_or(format!("{id:02X}"), String::from);
        match v { 0 => format!("{name} off"), 1 => format!("{name} on"), v => format!("{name}={v}") }
    }).collect::<Vec<_>>().join(", ")
}

/// A gesture table entry: `L hold = ANC cycle` (OPPO-PROTOCOL.md section 15).
fn gesture(e: &[u8; 4]) -> String {
    let dev = match e[0] { 1 => "L", 2 => "R", 4 => "Both", _ => "?" };
    let act = match e[2] { 1 => "tap", 2 => "double tap", 3 => "triple tap", 4 => "hold", 5 => "slide", 6 => "long hold", _ => return format!("{dev} act {:02X} = fn {:02X}", e[2], e[3]) };
    let call = if e[1] == 6 { " (call)" } else { "" };
    let f = match e[3] {
        0x00 => "none", 0x01 => "play/pause", 0x02 => "listening music", 0x03 => "voice assistant", 0x05 => "previous",
        0x06 => "next", 0x07 => "volume", 0x08 => "ANC cycle", 0x09 => "favourite music", 0x0A => "switch track",
        0x0B => "volume up", 0x0C => "volume down", 0x0D => "switch devices", 0x11 => "low latency", 0x12 => "zen mode",
        0x16 => "collect music", 0x19 => "AI summary", 0x1A | 0x1B => "AI translation", 0x1C => "decline call",
        0x1D => "answer/end call", 0x20 => "spy tap",
        f => return format!("{dev} {act}{call} = fn {f:02X}"),
    };
    format!("{dev} {act}{call} = {f}")
}

/// `5 "Custom1" (62:+6 250:-1 ...)`: a custom preset with its bands in Hz and dB.
fn preset_text(p: &Preset) -> String {
    let bands = p.freqs.iter().zip(&p.gains).map(|(f, g)| format!("{f}:{g:+}")).collect::<Vec<_>>().join(" ");
    format!("{} \"{}\" ({bands}){}", p.id, p.name, if p.selected { " selected" } else { "" })
}

/// A write's gesture entries. The empty ones are one word at the end.
fn gestures_text(p: &[u8]) -> String {
    let (none, set): (Vec<_>, Vec<_>) = p.as_chunks::<4>().0.iter().partition(|e| e[3] == 0);
    let mut out: Vec<String> = set.into_iter().map(gesture).collect();
    if let [one] = none[..] { out.push(gesture(one)) } else if !none.is_empty() { out.push(format!("{} others none", none.len())) }
    out.join(", ")
}

/// `<flags> 00 <values>`: the phone's state, one value per set flag (OPPO-PROTOCOL.md section 19).
fn phone_state_text(p: &[u8]) -> String {
    let [flags, _, values @ ..] = p else { return hex(p) };
    let names = ["protocol version", "screen on", "held", "auto switch", "music playing"];
    let on = (0..5).filter(|i| flags >> i & 1 == 1).map(|i| names[i]).zip(values).map(|(n, v)| format!("{n}={v}")).collect::<Vec<_>>();
    if on.is_empty() { "nothing".into() } else { on.join(", ") }
}

/// A device action's words (OPPO-PROTOCOL.md section 19), with no address: the log leaves the device.
fn device_act(cmd: u16, p: &[u8]) -> Option<&'static str> {
    Some(match (cmd, p) {
        (CMD_MULTI_CONNECT, [1, ..]) | (CMD_DEVICE_ACTION, [_, _, _, _, _, _, _, 1]) => "connect",
        (CMD_MULTI_CONNECT, [2, ..]) | (CMD_DEVICE_ACTION, [_, _, _, _, _, _, _, 0]) => "disconnect",
        (CMD_MULTI_CONNECT, [3, ..]) | (CMD_DEVICE_ACTION, [_, _, _, _, _, _, _, 2]) => "forget",
        (CMD_MULTI_CONNECT, [4, 0]) => "preferred device automatic",
        (CMD_MULTI_CONNECT, [4, 1, ..]) => "preferred device chosen",
        _ => return None,
    })
}

/// `L freq 3 = -30`: a hearing value (OPPO-PROTOCOL.md section 20).
fn hearing_values(p: &[u8]) -> String {
    p.as_chunks::<3>().0.iter().map(|[s, f, v]| format!("{}{f}={}", if *s == 1 { "L" } else { "R" }, *v as i8)).collect::<Vec<_>>().join(" ")
}

/// The packet log's Human line for a decoded packet.
pub fn describe(e: &Event) -> String {
    let side = |i: u8| ["?", "L", "R", "Case"][(i as usize).min(3)];
    match e {
        Event::Firmware(f) => format!("Firmware {f}"),
        Event::Offered(o) => format!("Notifications offered: {}", hex(o)),
        Event::EqCurrent(id) => format!("EQ preset {id}"),
        Event::EqCustom(v) if v.is_empty() => "Custom EQ: none".into(),
        Event::EqCustom(v) => format!("Custom EQ: {}", v.iter().map(preset_text).collect::<Vec<_>>().join(", ")),
        Event::BassLevel(l) => format!("Bass boost level {l}"),
        Event::BassBands(v) => format!("Bass bands {}", v.iter().map(|(b, l)| format!("{b}={l}")).collect::<Vec<_>>().join(" ")),
        Event::Caps(c) => format!("Supported commands: {}", c.text()),
        Event::ProductId(id) => format!("Product id {id}"),
        Event::Battery(v) => format!("Battery {}", v.iter().map(|(i, l, c)| format!("{}={l}%{}", side(*i), if *c { "+" } else { "" })).collect::<Vec<_>>().join(" ")),
        // OPPO-PROTOCOL.md section 13: 0 is in the case with the lid closed.
        Event::Wear(v, fallen) => format!("Wear {}{}", v.iter().map(|(i, st)| format!("{}={}", side(*i), match st {
            2 | 3 | 7 => "EAR", 4 => "CASE", 1 | 5 => "OUT", 0 => "CASE (lid closed)", _ => "?" })).collect::<Vec<_>>().join(" "),
            if *fallen { " FALLEN" } else { "" }),
        Event::AncRaw(raw) => format!("ANC mode bit {} (0x{raw:X})", raw.trailing_zeros()),
        Event::SmartLevel(m) => format!("Smart level mask 0x{m:X}"),
        Event::GameMode(pl) => format!("Low latency push {}", hex(pl)),
        Event::VolumeEnhancer(v) => format!("Volume enhancer {}", if *v { "on" } else { "off" }),
        Event::AlertVolume(l) => format!("Alert volume {l}"),
        Event::GameSound(t, all) => format!("Game sound type {t} (offered {all:?})"),
        Event::SpatialType(t) => format!("Spatial type {t}"),
        Event::Codec(c) => format!("Codec {}", codec_name(*c)),
        Event::Codecs(all) => format!("Codecs offered {:?}", all.iter().map(|&c| codec_name(c)).collect::<Vec<_>>()),
        Event::HeadMotion(t) => format!("Head gesture mapping {t}"),
        // The act and fn are the gesture table's pair (OPPO-PROTOCOL.md section 15).
        Event::Button { side, act, func } => format!("Gesture fired: {}", gesture(&[*side, 1, *act, *func])),
        Event::FitResult(l, r) => format!("Fit test L={l} R={r}"),
        Event::PncStored(e) => format!("Personalized ANC stored result: {e}"),
        Event::PncAck(st) => format!("Personalized ANC ack {st}"),
        Event::PncResult(r) => format!("Personalized ANC result {r}"),
        Event::TapLevel(l, d) => format!("Tap sensitivity {l} (default {d})"),
        Event::TapPush(l) => format!("Tap sensitivity {l} (push)"),
        Event::Devices(v) => format!("Devices: {}", v.iter().map(|d| format!("{} {}", d.name, if d.connected { "on" } else { "off" })).collect::<Vec<_>>().join(", ")),
        Event::Hearing(h) => match h {
            HearingEv::Status(k, st) => format!("Hearing {} status {st}", if *k == 4 { "scan" } else { "test" }),
            HearingEv::Refused(st) => format!("Hearing test: FAILED (status {st})"),
            HearingEv::EarScan(u, d) => format!("Ear scan {u:08X}, {} bytes", d.len()),
            HearingEv::Filter(u, t, c) => format!("Hearing filter {u:08X} type {t}{}", c.as_ref().map_or(String::new(), |c| format!(", {} floats", c.1.len() * 2))),
            HearingEv::ScanCurves(u, c) => format!("Ear scan filter {u:08X} {} Hz, {} floats", c.0, c.1.len() * 2),
            HearingEv::Active(u, n, v) => format!("Hearing profile {u:08X} \"{n}\" {v:?}"),
            HearingEv::ActiveScan(u, d) => format!("Hearing profile ear scan {u:08X}, {} bytes", d.len()),
        },
        Event::KeyFunctions(t) => format!("Gestures: {}", t.iter().map(gesture).collect::<Vec<_>>().join(", ")),
        Event::HoldMask(k, m) => format!("Hold cycle ({k}) 0x{m:04X}"),
        Event::Preferred(m) => format!("Preferred device {}", m.map_or("automatic".into(), |m| hex(&m))),
        Event::Features(f) => format!("Status: {}", switches(f)),
        Event::FeaturePush(f) => format!("Switch push: {}", switches(f)),
    }
}

/// The packet log's line for a frame we send: its name, with the value for the common writes.
pub fn describe_tx(cmd: u16, p: &[u8]) -> Option<String> {
    // Our answers to the buds' requests (OPPO-PROTOCOL.md section 11).
    match (cmd, p) {
        (0x8500, [_, t0, t1, t2, t3, ..]) => return Some(format!("Time answer {}", u32::from_le_bytes([*t0, *t1, *t2, *t3]))),
        (0x8500, _) => return Some("Time answer".into()),
        (0x850C, _) => return Some("App list answer".into()),
        (0x851C, _) => return Some("App capabilities answer".into()),
        (0x851D, _) => return Some("Phone spatial mode answer".into()),
        (0x8204, [st, t, ..]) => return Some(format!("Answer to push {t:02X}{}", if *st == 0 { "" } else { ", refused" })),
        _ => {}
    }
    let name = cmd_name(cmd)?;
    let on = |v: u8| if v == 1 { "on" } else { "off" };
    let start = |v: u8| if v == 1 { "start" } else { "stop" };
    Some(match (cmd, p) {
        (_, []) => name.into(),
        (CMD_SET_FEATURE, [id, v, ..]) => format!("{name}: {}", switches(&[(*id, *v)])),
        // `01 01 <bit>`: which mode bit; `02 <type> <mask>`: the hold's cycle.
        (CMD_SET_ANC, [1, 1, bits @ ..]) => format!("{name} bit {}", le(bits).trailing_zeros()),
        (CMD_SET_ANC, [2, t, mask @ ..]) => format!("Set hold cycle ({t}) 0x{:04X}", le(mask)),
        (CMD_QUERY_ANC, [1, 1]) => "Query ANC mode".into(),
        (CMD_QUERY_ANC, [2, t]) => format!("Query hold cycle ({t})"),
        (CMD_QUERY_ANC, [4, 1]) => "Query Smart level".into(),
        (CMD_QUERY_STATUS, [_, ids @ ..]) => format!("{name}: {}", ids.iter()
            .map(|&id| feature_name(id).map_or(format!("{id:02X}"), String::from)).collect::<Vec<_>>().join(", ")),
        (CMD_BATCH, [n, rest @ ..]) => {
            let (mut out, mut r) = (Vec::new(), rest);
            while let [c0, c1, l0, l1, tail @ ..] = r {
                let (c, len) = (u16::from_le_bytes([*c0, *c1]), u16::from_le_bytes([*l0, *l1]) as usize);
                let Some(body) = tail.get(..len) else { break };
                out.push(describe_tx(c, body).unwrap_or_else(|| format!("0x{c:04X}")));
                r = &tail[len..];
            }
            format!("{name}, {n} queries: {}", out.join("; "))
        }
        (CMD_SET_KEY_FUNCTION, [_, entries @ ..]) => format!("{name}: {}", gestures_text(entries)),
        // The preset is a list entry without its selected byte (section 17), so the list's decoder reads it.
        (CMD_SAVE_CUSTOM_EQ, [act, preset @ ..]) => {
            let act = match *act { EQ_CREATE => "Create", EQ_SAVE => "Save", EQ_DELETE => "Delete", _ => "Write" };
            match crate::oppo::protocol::decode(&build_packet(0x0506, 0, &[&[1, 0], preset].concat())) {
                Some(Event::EqCustom(v)) if v.len() == 1 => format!("{act} custom EQ: {}", preset_text(&v[0])),
                _ => format!("{act} custom EQ: {}", hex(preset)),
            }
        }
        (CMD_SET_BASSWAVE, [_, _, l]) => format!("{name} level {}", *l as i8),
        (CMD_SET_BASSWAVE, [_, _, l, b]) => format!("{name} band {b} level {}", *l as i8),
        (CMD_SET_CODEC, [c, hires, ..]) => format!("{name} {}{}", codec_name(*c), if *hires == 1 { ", high-quality" } else { "" }),
        (CMD_SPATIAL_SOURCE, [v]) => format!("3D audio made by the {}", if *v == 0 { "buds" } else { "phone" }),
        (CMD_GAME_EQ_STATE, [_, v]) => format!("{name}: {}", if *v == 1 { "in a game" } else { "no game" }),
        (CMD_DUAL_FOLLOWUP, _) => format!("{name}: {}", phone_state_text(p)),
        (CMD_MULTI_CONNECT | CMD_DEVICE_ACTION, _) => format!("{name}: {}", device_act(cmd, p).unwrap_or("unknown action")),
        (CMD_PERSONAL_NOISE, [a]) => format!("{name}: {}", match a { 1 => "test", 2 => "use the stored result", 3 => "cancel", _ => "unknown action" }),
        (CMD_GOLDEN_DETECT, [2, v]) => format!("Hearing test {}", start(*v)),
        (CMD_GOLDEN_DETECT, [4, v, ..]) => format!("Ear scan {}", start(*v)),
        (CMD_HEARING_RECORD, [4]) => "Hearing test tone stop".into(),
        (CMD_HEARING_RECORD, [3, 1, tone @ ..]) if tone.len() == 3 => format!("Hearing test tone {}", hearing_values(tone)),
        (CMD_HEARING_RECORD, [3, 0x0C, v @ ..]) if v.len() >= 36 => format!("Save hearing profile: {}", hearing_values(&v[..36])),
        (CMD_HEARING_RECORD, [2]) | (CMD_HEARING_RECORD, [1, ..]) => "Clear hearing profile".into(),
        (CMD_HEARING_SCAN_DATA, [2]) | (CMD_HEARING_SCAN_DATA, [1, ..]) => "Clear ear scan data".into(),
        (CMD_HEARING_SCAN_DATA, [3, l0, l1, ..]) => format!("Save ear scan data, {} bytes", u16::from_le_bytes([*l0, *l1])),
        (CMD_HEARING_FILTER, [_, v @ ..]) if v.len() >= 36 => format!("{name}: {}", hearing_values(&v[..36])),
        (CMD_HEARING_SCAN_FILTER, [l0, l1, ..]) => format!("{name}, {} bytes of scan", u16::from_le_bytes([*l0, *l1])),
        (CMD_REGISTER_NOTIFY, [_, ids @ ..]) => format!("{name} {}", hex(ids)),
        (CMD_REGISTER_ONE, [id]) => format!("{name} {id:02X}"),
        (0x0407, [v]) => format!("{name} {}", on(*v)),
        (CMD_FIND_BUDS | CMD_FIT_TEST, [v]) => format!("{name} {}", start(*v)),
        (_, [v]) => format!("{name} {v}"),
        // Never a name alone when there are bytes: the log says that it does not read them.
        _ => format!("{name}: {}", short_hex(p)),
    })
}

fn le(b: &[u8]) -> u32 { b.iter().rev().fold(0, |v, &b| v << 8 | b as u32) }

/// The bytes, at most 24 of them: the frame before the text has the rest.
fn short_hex(b: &[u8]) -> String { if b.len() > 24 { format!("{} ... {} bytes", hex(&b[..24]), b.len()) } else { hex(b) } }

/// The packet log's line for a packet [decode] does not turn into state: acks, the notification lists,
/// button presses, the time request.
pub fn describe_other(p: &[u8]) -> Option<String> {
    let cmd = cmd_of(p);
    let pl = payload_of(p);
    Some(match cmd {
        0x8400..=0x84FF => {
            let name = cmd_name(cmd & 0x7FFF).map_or(format!("0x{:04X}", cmd & 0x7FFF), String::from);
            match pl.first() { Some(0) if pl.len() > 1 => format!("{name}: ok, {}", short_hex(&pl[1..])), Some(0) => format!("{name}: ok"), Some(s) => format!("{name}: FAILED (status {s})"), None => format!("{name}: ack") }
        }
        // `01 <count>` then `<code> <status>` per code (OPPO-PROTOCOL.md section 8, a guess).
        0x8205 => match pl { [1, _, codes @ ..] => format!("Notifications registered {}", codes.as_chunks::<2>().0.iter()
            .map(|[c, st]| if *st == 0 { format!("{c:02X}") } else { format!("{c:02X} refused ({st})") }).collect::<Vec<_>>().join(" ")),
            _ => format!("Notifications registered, reply {}", hex(pl)) },
        // The count says more bytes than came.
        0x8200 | 0x810D if pl.first() == Some(&0) => format!("{}: cut short, {}", if cmd == 0x8200 { "Notifications offered" } else { "Status" }, hex(&pl[1..])),

        0x8201 => match pl { [0, ids @ ..] => format!("Notification registered {}", hex(ids)), [s, ..] => format!("Register notification: FAILED (status {s})"), [] => "Notification registered".into() },
        0x812F => "Batch reply".into(),
        // `03 02 <kind> <mask>`: a hold-cycle write raises the new cycle mask (OPPO-PROTOCOL.md section 14).
        EVT_PUSH if pl.starts_with(&[3, 2]) && pl.len() >= 4 => format!("Hold cycle push ({}) {}", pl[2], hex(&pl[3..])),
        EVT_PUSH if pl.first() == Some(&3) => format!("ANC push, cut short: {}", hex(&pl[1..])),
        // `FB 05 <level>` without the band byte: one bass level (OPPO-PROTOCOL.md section 17).
        0x0508 if pl.len() == 3 => format!("Bass level push {}", pl[2] as i8),
        // `<count> (<bud> <u32 LE>)...`. The vendor app reads no field of it (OPPO-PROTOCOL.md section 10).
        0x050E => format!("Push 050E, not read by the vendor app: {}", pl.get(1..).unwrap_or(&[]).chunks(5)
            .filter(|c| c.len() == 5).map(|c| format!("{}={}", ["?", "L", "R", "Case"][(c[0] as usize).min(3)],
                u32::from_le_bytes([c[1], c[2], c[3], c[4]]))).collect::<Vec<_>>().join(" ")),
        // `<flags>`: bits 0-1 both set = on; bits 4-5 a level (OPPO-PROTOCOL.md section 10).
        0x0517 => match pl.first() { Some(f) => format!("Smart link state {}, level {}", if f & 3 == 3 { "on" } else { "off" }, (f >> 4) & 3), None => "Smart link state".into() },
        // Hearing profile replies whose layout the decoder does not read (report 230: a 352-byte ear scan record).
        0x8115 | 0x811E | 0x8116 | 0x811F if pl.first() == Some(&0) && pl.len() > 2 =>
            format!("Hearing profile reply {:04X}, {} bytes, layout not read", cmd, pl.len()),
        // A query reply that the decoder does not read: a refusal or no data.
        0x8100..=0x81FF if pl.len() <= 2 || pl.first().is_some_and(|&st| st != 0) => {
            let name = cmd_name(cmd & 0x7FFF).map_or(format!("Reply 0x{cmd:04X}"), |n| format!("{n} reply"));
            match pl { [0] | [] => format!("{name}: no data"), [0, ..] => format!("{name}: {}", hex(&pl[1..])),
                [s, ..] => format!("{name}: FAILED (status {s})") }
        }
        REQ_TIME => "Time request".into(),
        0x8500 => "Time reply".into(),
        0x0501 => "Bud state (camera state in HeyMelody)".into(),
        // Requests from the buds (OPPO-PROTOCOL.md section 11); the driver answers them.
        0x050C => "App list request".into(),
        0x051C => "App capabilities request".into(),
        0x051D => "Phone spatial mode request".into(),
        REQ_FIND_PHONE => match pl.first() { Some(5) => "Find phone: ring".into(), Some(6) => "Find phone: stop".into(),
            _ => format!("Find phone / camera request {}", hex(pl)) },
        // Push types the app reads no field of, named by what the vendor app calls them (section 10).
        EVT_PUSH if pl.first().is_some_and(|t| PUSH_NAMES.iter().any(|n| n.0 == *t)) =>
            PUSH_NAMES.iter().find(|n| Some(&n.0) == pl.first()).map(|n| match pl {
                // The JSON's own name for the event; its other fields stay in the bytes.
                [0xF4, json @ ..] => serde_json::from_slice::<Value>(json).ok().and_then(|j| j["cmd"].as_str().map(|c| format!("Diagnostic: {c}")))
                    .or_else(|| String::from_utf8_lossy(json).split("\"cmd\":\"").nth(1).and_then(|c| c.split('"').next()).map(|c| format!("Diagnostic: {c}, JSON cut short")))
                    .unwrap_or_else(|| n.1.into()),
                // Addresses and names follow the count.
                [0xF2, count, ..] => format!("{}, {count} devices", n.1),
                [_, rest @ ..] if !rest.is_empty() => format!("{} {}", n.1, short_hex(rest)),
                _ => n.1.into(),
            })?,
        // A named reply whose payload the decoder does not read.
        0x8100..=0x81FF => format!("{} reply, not read: {}", cmd_name(cmd & 0x7FFF)?, short_hex(&pl[1..])),
        // Under the 5 bytes a gesture push needs.
        EVT_PUSH if pl.first() == Some(&0xF1) => format!("Gesture push, cut short: {}", hex(&pl[1..])),
        _ => return None,
    })
}

/// `0x0204` push types the app does not decode, by the vendor app's name.
const PUSH_NAMES: [(u8, &str); 7] = [
    (0xF2, "Connected-devices request"), (0xF4, "Diagnostic JSON request"), (0x0A, "Zen mode switch state"),
    (0x0D, "Related-device info"), (0xF6, "Head-motion try result"), (0xF7, "Voice-assistant control type"),
    (0xF8, "LE/BR link switch state"),
];

/// The packet log's name for a command we send.
pub fn cmd_name(cmd: u16) -> Option<&'static str> {
    Some(match cmd {
        CMD_HANDSHAKE => "Handshake",
        CMD_QUERY_PRODUCT_ID => "Query product id",
        CMD_BATCH => "Batch query",
        CMD_QUERY_BATTERY => "Query battery",
        CMD_QUERY_WEARING => "Query wearing",
        CMD_QUERY_ANC => "Query ANC",
        CMD_QUERY_STATUS => "Query status",
        CMD_QUERY_BROADCAST => "Query supported commands",
        CMD_REGISTER_NOTIFY => "Register notifications",
        CMD_REGISTER_ONE => "Register notification",
        0x0407 => "Set volume enhancer",
        CMD_SET_FEATURE => "Set feature",
        CMD_SET_ANC => "Set ANC",
        CMD_FIND_BUDS => "Find earbuds",
        CMD_SET_ALERT_VOLUME => "Set alert volume",
        CMD_GAME_SOUND => "Set game sound type",
        CMD_QUERY_GAME_SOUND => "Query game sound type",
        CMD_SET_HEAD_MOTION => "Set head gesture mapping",
        CMD_QUERY_HEAD_MOTION => "Query head gesture mapping",
        CMD_SET_SPATIAL_TYPE => "Set spatial type",
        CMD_QUERY_SPATIAL_TYPE => "Query spatial type",
        CMD_SPATIAL_SOURCE => "3D audio on the buds",
        CMD_QUERY_CODEC => "Query codec",
        CMD_QUERY_CODEC_LIST => "Query codec list",
        CMD_SET_CODEC => "Set codec",
        CMD_FIT_TEST => "Fit test",
        CMD_PERSONAL_NOISE => "Personalized ANC",
        CMD_QUERY_PERSONAL_NOISE => "Query personalized ANC",
        CMD_QUERY_ALERT_VOLUME => "Query alert volume",
        CMD_SET_TAP_LEVEL => "Set tap sensitivity",
        CMD_QUERY_TAP_LEVEL => "Query tap sensitivity",
        CMD_QUERY_FIRMWARE => "Query firmware",
        CMD_QUERY_EQ => "Query EQ",
        CMD_QUERY_EQ_ALL => "Query custom EQ",
        CMD_QUERY_BASSWAVE => "Query bass boost",
        CMD_QUERY_BASS_BANDS => "Query bass bands",
        CMD_SET_EQ => "Set EQ",
        CMD_SAVE_CUSTOM_EQ => "Save custom EQ",
        CMD_SET_BASSWAVE => "Set bass boost",
        CMD_QUERY_DEVICES => "Query devices",
        CMD_QUERY_KEY_FUNCTION => "Query gestures",
        CMD_SET_KEY_FUNCTION => "Set gestures",
        CMD_GOLDEN_DETECT => "Hearing test",
        CMD_HEARING_RECORD => "Hearing profile",
        CMD_HEARING_RESTORE => "Hearing profile id",
        CMD_HEARING_SCAN_DATA => "Ear scan data",
        CMD_HEARING_FILTER => "Query hearing filter",
        CMD_HEARING_SCAN_FILTER => "Query ear scan filter",
        CMD_HEARING_ACTIVE => "Query hearing profile",
        CMD_HEARING_ACTIVE_SCAN => "Query hearing profile ear scan",
        CMD_DUAL_FOLLOWUP => "Phone state for dual connection",
        CMD_MULTI_CONNECT => "Device manager",
        CMD_DEVICE_ACTION => "Device action",
        CMD_QUERY_PREFERRED => "Query preferred device",
        CMD_GAME_EQ_STATE => "Game equalizer state",
        // Commands of the vendor apps that QuickBuds does not send (OPPO-PROTOCOL.md sections 7, 9 and 22).
        0x0101 => "Remote MTU", 0x0102 => "Remote vendor id", 0x0104 => "Remote protocol version", 0x0107 => "Upgrade capability",
        0x010B => "Colour id", 0x0110 => "Query volume enhancer", 0x0117 => "Earphone identity", 0x0118 => "Ear-restore data",
        0x0119 => "Zen-mode file information", 0x011C => "Related-device info", 0x011D => "Free-dialog recovery time",
        0x0120 => "Unknown query 0120", 0x0121 => "Tone list", 0x0125 => "Account key", 0x0126 => "Spine-health history",
        0x0127 => "Screen-off broadcast delay", 0x0129 => "Spine-health calibration state", 0x012E => "AI summary type",
        0x0131 => "AI translation app status", 0x0135 => "Voice-assistant config", 0x0136 => "LE / BR link switch state",
        0x0402 => "Free-music request", 0x0408 => "Related-device list", 0x0409 => "Unused 0409", 0x040F => "Camera state",
        0x0410 => "Tone file check", 0x0414 => "Set free-dialog recovery time", 0x0416 => "Unused 0416", 0x0417 => "Tone file check",
        0x0419 => "Host capabilities", 0x041C => "Set account key", 0x041D => "Set screen-off broadcast delay", 0x041F => "Device build model",
        0x0421 => "Spine-health range", 0x0424 => "LE Audio action", 0x0425 => "Set AI summary type", 0x0426 => "AI prompt sound",
        0x0428 => "Set AI translation", 0x042B => "One-shot voice operation", 0x042C => "Sound record", 0x042E => "Multi-conversation switch",
        0x0430 => "Speech-assist dialog status", 0x0432 => "Voice-assistant control type", 0x0433 => "LE / BR link switch",
        0x0434 => "Earbud control sound channel", 0x0435 => "Start voice-assistant config",
        _ => return None,
    })
}

pub fn hex(b: &[u8]) -> String { b.iter().map(|x| format!("{x:02X}")).collect::<Vec<_>>().join(" ") }

pub fn build_packet(cmd: u16, seq: u8, payload: &[u8]) -> Vec<u8> {
    let mut p = vec![0xAA];
    let mut total = 7 + payload.len();
    loop {
        let b = (total & 0x7F) as u8;
        total >>= 7;
        p.push(if total != 0 { b | 0x80 } else { b });
        if total == 0 { break; }
    }
    let n = payload.len();
    p.extend_from_slice(&[0, 0, cmd as u8, (cmd >> 8) as u8, seq, n as u8, (n >> 8) as u8]);
    p.extend_from_slice(payload);
    p
}

/// (TotalLen, bytes it took), or None while incomplete.
pub fn leb128(b: &[u8]) -> Option<(usize, usize)> {
    let mut v = 0usize;
    for (i, &x) in b.iter().enumerate().take(3) {
        v |= ((x & 0x7F) as usize) << (7 * i);
        if x & 0x80 == 0 { return Some((v, i + 1)); }
    }
    None
}

pub fn header_len(p: &[u8]) -> usize { 1 + leb128(&p[1..]).map_or(1, |(_, n)| n) + 7 }

pub fn cmd_of(p: &[u8]) -> u16 {
    let h = header_len(p) - 7;
    u16::from_le_bytes([p[h + 2], p[h + 3]])
}

pub fn payload_of(p: &[u8]) -> &[u8] {
    if p.len() < 2 { return &[]; }
    let h = header_len(p);
    if p.len() < h { return &[]; }
    let n = u16::from_le_bytes([p[h - 2], p[h - 1]]) as usize;
    let rest = &p[h..];
    &rest[..n.min(rest.len())]
}

/// A `0x812F` frame as the normal replies it carries (`00 <count>`, then `<cmd LE> <len LE> <reply
/// payload>`, `cmd` being the query's), each a frame with the batch's seq; stops at one that runs past the end.
pub fn unbatch(p: &[u8]) -> Vec<Vec<u8>> {
    let (pl, seq) = (payload_of(p), seq_of(p));
    let mut out = Vec::new();
    let [0, n, rest @ ..] = pl else { return out };
    let mut r = rest;
    for _ in 0..*n {
        let [c0, c1, l0, l1, tail @ ..] = r else { break };
        let len = u16::from_le_bytes([*l0, *l1]) as usize;
        if tail.len() < len { break; }
        out.push(build_packet(u16::from_le_bytes([*c0, *c1]) | 0x8000, seq, &tail[..len]));
        r = &tail[len..];
    }
    out
}

pub fn seq_of(p: &[u8]) -> u8 { p[header_len(p) - 3] }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codec_name_handles_zero_and_unknown() {
        assert_eq!(codec_name(0), "#0");
        assert_eq!(codec_name(1), "SBC");
        assert_eq!(codec_name(8), "LHDC");
        assert_eq!(codec_name(9), "#9");
    }

    #[test]
    fn payload_of_clamps_to_paylen_and_handles_short_frames() {
        // Slice 0x08 frame with PayLen = 2 and a 2-byte trailer (0xDE, 0xAD).
        let frame = [0xAA, 0x0B, 0x08, 0x00, 0x04, 0x02, 0x42, 0x02, 0x00, 0x11, 0x22, 0xDE, 0xAD];
        assert_eq!(payload_of(&frame), &[0x11, 0x22]);
        // PayLen larger than remaining bytes clamps to available bytes.
        let truncated = [0xAA, 0x08, 0x00, 0x00, 0x04, 0x02, 0x42, 0x05, 0x00, 0x11];
        assert_eq!(payload_of(&truncated), &[0x11]);
        // Short/empty slices do not panic.
        assert_eq!(payload_of(&[]), &[] as &[u8]);
        assert_eq!(payload_of(&[0xAA, 0x07, 0x00]), &[] as &[u8]);
    }
}
