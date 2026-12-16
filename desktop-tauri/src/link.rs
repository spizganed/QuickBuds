//! The bridge between the link thread (`session`) and the web UI: the state goes out as JSON events,
//! the commands come in as one JSON command.

use crate::home_logic;
use crate::session::{self, Cmd, Snapshot, Status, Ui};
use crate::types::*;
use serde_json::{json, Value};
use std::sync::mpsc::Sender;
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager, State};

/// The buds' own auto play/pause switch (feature id).
const FEATURE_AUTO_PLAY_PAUSE: u8 = 0x04;

pub struct Link {
    tx: Mutex<Sender<Ui>>,
    /// The last state: for a window that opens later, and for the commands that need the model.
    last: Mutex<(Snapshot, Value)>,
}

fn initial_state() -> (Snapshot, Value) {
    let snapshot = Snapshot::default();
    let value = snapshot_json(&snapshot);
    (snapshot, value)
}

impl Link {
    pub fn send_cmd(&self, c: impl Into<Ui>) { let _ = self.tx.lock().unwrap().send(c.into()); }
    /// The last state.
    pub fn snapshot(&self) -> Snapshot { self.last.lock().unwrap().0.clone() }
}

/// Starts the link thread. Each new state goes to every window as the `snapshot` event.
pub fn start(app: &AppHandle) {
    // `QB_DEBUG=1` prints the packet log and every state change to the terminal.
    if std::env::var_os("QB_DEBUG").is_some() {
        std::thread::spawn(|| {
            let mut shown = 0;
            loop {
                {
                    let log = session::LOG.lock().unwrap();
                    for l in &log[shown.min(log.len())..] {
                        eprintln!("{} {:<4} {} {}", l.at, l.dir, crate::types::hex(&l.bytes), l.human.as_deref().unwrap_or(""));
                    }
                    shown = log.len();
                }
                std::thread::sleep(std::time::Duration::from_millis(300));
            }
        });
    }
    let h = app.clone();
    // `QB_FAKE=soundcore` shows a made-up connected Soundcore Space A40 that takes the commands (`fake_soundcore`).
    // `QB_FAKE=soundcore:a3949` shows another model of `soundcore::demo::FAKERS`.
    if let Some(model) = std::env::var("QB_FAKE").ok().and_then(|v| v.strip_prefix("soundcore").map(|m| m.trim_start_matches(':').to_string())) {
        let model = if model.is_empty() { "a3936".to_string() } else { model };
        app.manage(Link { tx: Mutex::new(fake_soundcore(h, model)), last: Mutex::new((Snapshot::default(), Value::Null)) });
        return;
    }
    // `QB_FAKE=1` shows a made-up connected Buds 4 and never connects: for tests on an invisible screen.
    if std::env::var_os("QB_FAKE").is_some() {
        let (tx, _rx) = std::sync::mpsc::channel();
        app.manage(Link { tx: Mutex::new(tx), last: Mutex::new(initial_state()) });
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_secs(3));
            let s = fake();
            let v = snapshot_json(&s);
            if let Some(l) = h.try_state::<Link>() { *l.last.lock().unwrap() = (s, v.clone()); }
            let _ = h.emit("snapshot", v);
        });
        return;
    }
    let tx = session::spawn(move |s, own| {
        if std::env::var_os("QB_DEBUG").is_some() { eprintln!("state: {:?} name={:?} battery={:?}", s.status as u8, s.name, s.battery); }
        crate::hearing::drain();
        crate::modeltest::apply(&s);
        crate::support::note_link(s.status == Status::On);
        show(&h, s, own);
    });
    app.manage(Link { tx: Mutex::new(tx), last: Mutex::new(initial_state()) });
}

/// Sends a new state to every window, and keeps it for the commands and for a window that opens later. `own`: the
/// driver's state on a link of another brand than OPPO (`BudsDriver::app_state`, with `brand`).
fn show(h: &AppHandle, s: Snapshot, own: Option<Value>) {
    let v = match own {
        Some(o) if o["brand"] == "soundcore" => soundcore_json(&s, o.get("sc").cloned().unwrap_or_else(|| json!({}))),
        _ => snapshot_json(&s),
    };
    if let Some(l) = h.try_state::<Link>() { *l.last.lock().unwrap() = (s, v.clone()); }
    let _ = h.emit("snapshot", v);
}

/// The state of a Soundcore link: the overview keys of [snapshot_json] that Soundcore buds have, and the Soundcore
/// driver's own state as `sc` (`state_json`, docs/SOUNDCORE-PROTOCOL.md section 8). The Soundcore pages read `sc`.
fn soundcore_json(s: &Snapshot, state: Value) -> Value {
    let on = s.status == Status::On;
    let has = |k: &str| state.get(k).is_some();
    let noise: Vec<u64> = state["modes"].as_array().into_iter().flatten().find(|m| m["key"] == "noise")
        .and_then(|m| m["values"].as_array()).into_iter().flatten().filter_map(Value::as_u64).collect();
    json!({
        "brand": "soundcore",
        "status": match s.status { Status::Off => "off", Status::Connecting => "connecting", Status::On => "on" },
        "name": s.name,
        "t": { "on": crate::tr("conn_on"), "off": crate::tr("conn_off"), "connect": crate::tr("conn_action_connect"), "disconnect": crate::tr("conn_action_disconnect"), "connecting": crate::tr("conn_connecting") },
        "model": state["name"].as_str(),
        "firmware": s.firmware,
        "battery": s.battery.map(|b| b.map(|(level, charging)| json!({ "level": level, "charging": charging }))),
        "wear": s.wear,
        // "Off", "Transparency" or "ANC": noise cancelling has no OPPO level.
        "anc": if on { s.anc.as_deref() } else { None },
        "ancPending": if on { s.anc_pending.as_deref() } else { None },
        "levels": [],
        "lowLatency": s.low_latency,
        "sw": { "hq": state["ldac"] == true, "dual": state["dual"] == true },
        "has": {
            "off": noise.contains(&2), "anc": noise.contains(&0), "adaptive": false, "transparency": noise.contains(&1),
            "hq": has("ldac"), "sp": false, "hp": false, "dual": has("dual"), "wear": false,
            "eq": has("eqPresets"), "game": has("gaming"), "controls": has("buttons"),
        },
        "sc": state,
    })
}

/// The commands on a Soundcore link, as the core's JSON commands (`soundcore::app_json::command`). The overview sends
/// its OPPO commands (`anc`, `ll`, `sw`); the Soundcore pages send `sc` (one setting: `key`, `value`), `sc_reset`
/// (the buttons) and `sc_device` (`action`, `mac`).
fn soundcore_commands(cmd: &Value) -> Vec<Ui> {
    let on = cmd["on"].as_bool().unwrap_or(false);
    let c = match cmd["t"].as_str() {
        Some("connect") => return vec![Ui::Connect],
        Some("disconnect") => return vec![Ui::Disconnect],
        Some("anc") => json!({ "c": "anc", "mode": cmd["mode"] }),
        Some("ll") => json!({ "c": "lowLatency", "on": on }),
        Some("sw") => match cmd["k"].as_str() {
            Some("hq") => json!({ "c": "hires", "on": on }),
            Some("dual") => json!({ "c": "dual", "on": on }),
            _ => return vec![],
        },
        Some("sc") => json!({ "c": "sc", "k": cmd["key"], "v": cmd["value"] }),
        Some("sc_reset") => json!({ "c": "scResetButtons" }),
        Some("sc_device") => json!({ "c": "scDevice", "a": cmd["action"], "mac": cmd["mac"] }),
        _ => return vec![],
    };
    vec![Ui::Json(c)]
}

/// A made-up Soundcore model (`QB_FAKE=soundcore[:id]`, Space A40 by default): the Soundcore driver on the recorded
/// state packet. The commands change the driver's copy; the writes go nowhere.
fn fake_soundcore(h: AppHandle, model: String) -> Sender<Ui> {
    let (tx, rx) = std::sync::mpsc::channel::<Ui>();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_secs(3));
        let (_, name, hex) = buds_core::soundcore::demo::FAKERS.iter().find(|f| f.0 == model).expect("no Soundcore faker with this id");
        let body: Vec<u8> = (0..hex.len() / 2).map(|i| u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).unwrap_or(0)).collect();
        let mut d = buds_core::driver::Brand::Soundcore.driver();
        d.connected(0, name.to_string());
        d.on_bytes(0, 0, &buds_core::soundcore::packet::encode_in([0x01, 0x01], &body));
        d.on_bytes(0, 0, &buds_core::soundcore::packet::encode_in([0x0B, 0x01], &[1, 0, 13, 1, 1, 2, 3, 4, 5, 6, b'P', b'h', b'o', b'n', b'e']));
        let mut snap = crate::session::common_snapshot(d.as_ref());
        snap.name = name.to_string();
        show(&h, snap, Some(d.app_state()));
        for c in rx {
            if let Ui::Json(c) = c {
                d.command(0, &c);
                show(&h, crate::session::common_snapshot(d.as_ref()), Some(d.app_state()));
            }
        }
    });
    tx
}

fn feat(s: &Snapshot, id: u8) -> bool { s.features.contains(&(id, 1)) }

/// A failed setting as the phone's toast says it: "Low latency: the earbuds did not answer". The engine sets only
/// low latency and Hi-Res on the desktop.
fn notice_text(s: &Snapshot, key: u8, kind: buds_core::feature_sync::ToastKind) -> String {
    let name = if key == home_logic::game_id(s) { crate::tr("row_game_title") }
        else if key == FEATURE_HIRES { crate::tr("row_hires_title") }
        else { format!("0x{key:02X}") };
    crate::tr(&format!("feature_{}", kind.name())).replace("%1$s", &name)
}

fn mac(m: &[u8; 6]) -> String { m.iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(":") }

fn snapshot_json(s: &Snapshot) -> Value {
    use crate::row_rules as r;
    let rows = r::of(s);
    let row = |k: &str| rows.contains(k);
    let levels = s.modes.levels();
    let builtins: Vec<Value> = if s.caps.supports(CMD_SET_EQ) {
        eq_builtins(s.model, s.firmware.as_deref()).into_iter().map(|(id, key)| json!({ "id": id, "name": crate::tr(key) })).collect()
    } else { vec![] };
    let custom: Vec<Value> = s.eq_custom.iter().map(|p| json!({ "id": p.id, "name": p.name, "gains": p.gains, "freqs": p.freqs })).collect();
    json!({
        "status": match s.status { Status::Off => "off", Status::Connecting => "connecting", Status::On => "on" },
        "name": s.name,
        "t": { "on": crate::tr("conn_on"), "off": crate::tr("conn_off"), "connect": crate::tr("conn_action_connect"), "disconnect": crate::tr("conn_action_disconnect"), "connecting": crate::tr("conn_connecting") },
        "model": s.model.and_then(|m| m["name"].as_str()),
        "firmware": s.firmware,
        // Left, right, case.
        "battery": s.battery.map(|b| b.map(|(level, charging)| json!({ "level": level, "charging": charging }))),
        "wear": s.wear,
        "anc": s.anc,
        // The mode the user picked and the buds have not settled: the UI shows it in place of `anc`.
        "ancPending": s.anc_pending,
        "levels": levels,
        "lowLatency": s.low_latency,
        // The engine is applying a tap (the switch holds the tapped value), and its last failure in words.
        "busy": { "ll": s.busy.contains(&home_logic::game_id(s)), "hq": s.busy.contains(&FEATURE_HIRES) },
        "notice": s.notice.map(|n| json!({ "seq": n.seq, "text": notice_text(s, n.key, n.kind) })),
        // The switches' state, and which of them the buds offer.
        "sw": {
            "hq": feat(s, FEATURE_HIRES),
            "sp": home_logic::spatial_on(s),
            "hp": feat(s, FEATURE_HEARING),
            "dual": feat(s, FEATURE_DUAL),
            "wear": feat(s, FEATURE_AUTO_PLAY_PAUSE),
            "bass": s.bass_on.unwrap_or(false),
        },
        "has": {
            "off": s.modes.supports(OFF),
            "anc": !levels.is_empty(),
            "adaptive": s.modes.supports(ADAPTIVE),
            "transparency": s.modes.supports(TRANSPARENCY),
            "hq": row(r::HIRES),
            "sp": row(r::SPATIAL),
            "hp": row(r::GOLDEN),
            "dual": row(r::DUAL),
            "wear": row(r::WEAR),
            "eq": row(r::EQ),
            "game": row(r::GAME),
            "controls": row(r::CONTROLS),
        },
        "eq": {
            "current": s.eq_current,
            "builtins": builtins,
            "custom": custom,
            "hasCustom": row(r::EQ_CUSTOM),
            "freqs": eq_model_freqs(s.model),
            "max": eq_max_custom(s.model),
            "bass": {
                "has": row(r::BASS_WAVE) || row(r::BASS_BANDS),
                "level": s.bass_level,
                "threeBands": row(r::BASS_BANDS),
                "bands": s.bass_bands,
            },
        },
        "gestures": crate::pages::gestures_json(s),
        "models": crate::pages::models_json(s),
        "dual": crate::pages::dual_json(s),
        "test": crate::modeltest::json_state(s),
        "hearing": { "on": feat(s, FEATURE_HEARING), "hasTest": s.caps.supports(CMD_GOLDEN_DETECT), "state": crate::hearing::json_state() },
        "earbudx": crate::pages::earbud_json(s),
        "earbud": {
            "hasAlert": row(r::ALERT_VOLUME) && s.alert_volume.is_some(),
            "alert": s.alert_volume,
            "hasTap": row(r::TAP_LEVEL) && (s.manual || s.tap_level.is_some()),
            "tap": s.tap_level.map(|(v, d)| json!({ "v": v, "default": d })),
            "devices": s.devices.iter().map(|d| json!({ "mac": mac(&d.mac), "name": d.name, "connected": d.connected, "this": d.this_device })).collect::<Vec<_>>(),
        },
    })
}

/// The packet log from line `from` on, for the Dev tools page.
#[tauri::command]
pub fn get_log(from: usize) -> Value {
    let log = session::LOG.lock().unwrap();
    let lines: Vec<Value> = log.iter().skip(from).take(500)
        .map(|l| json!({ "at": l.at, "dir": l.dir, "hex": hex(&l.bytes), "human": l.human })).collect();
    json!({ "next": from + lines.len(), "lines": lines })
}

/// The log for Copy log, as a report sends it: no addresses, device data or computer name.
#[tauri::command]
pub fn copy_log(link: tauri::State<Link>) -> String { crate::report::log_text(&link.snapshot()) }

/// Every phone string in the chosen language.
#[tauri::command]
pub fn get_strings() -> Value { crate::pages::strings() }

#[tauri::command]
pub fn get_snapshot(link: State<Link>) -> Value { link.last.lock().unwrap().1.clone() }

/// One command from the UI, as `{ "t": "...", ... }`.
#[tauri::command]
pub fn send(link: State<Link>, cmd: Value) {
    let (snap, last) = link.last.lock().unwrap().clone();
    // A model pick: an OPPO, OnePlus or realme id goes to the OPPO driver; a Soundcore id is kept for the Soundcore
    // driver, which uses it only for buds whose state names no model. One pick at a time.
    if cmd["t"] == "model" {
        let id = cmd["id"].as_str().filter(|x| !x.is_empty());
        let sc = id.filter(|i| buds_core::oppo::types::soundcore_models().iter().any(|m| m["id"] == *i));
        crate::save_setting("model_manual", id.filter(|_| sc.is_none()).map_or(Value::Null, Into::into));
        crate::save_setting("model_manual_soundcore", sc.map_or(Value::Null, Into::into));
        let tx = link.tx.lock().unwrap();
        let _ = tx.send(Ui::Oppo(Cmd::ModelPicked));
        let _ = tx.send(Ui::Json(json!({ "c": "model", "id": sc })));
        return;
    }
    let cmds = if last["brand"] == "soundcore" { soundcore_commands(&cmd) } else { commands(&snap, &cmd).into_iter().map(Ui::from).collect() };
    let tx = link.tx.lock().unwrap();
    for c in cmds { let _ = tx.send(c); }
}

fn commands(s: &Snapshot, cmd: &Value) -> Vec<Cmd> {
    if let Some(c) = crate::pages::commands(s, cmd).or_else(|| crate::hearing::command(s, cmd)).or_else(|| crate::modeltest::command(s, cmd)) { return c; }
    let on = cmd["on"].as_bool().unwrap_or(false);
    let id = cmd["id"].as_u64().unwrap_or(0) as u8;
    let preset = || s.eq_custom.iter().find(|p| p.id == id).cloned();
    match cmd["t"].as_str() {
        Some("anc") => cmd["mode"].as_str().map(|m| Cmd::Anc(m.to_string())).into_iter().collect(),
        Some("ll") => vec![Cmd::LowLatency(on)],
        Some("connect") => vec![Cmd::Connect],
        Some("disconnect") => vec![Cmd::Disconnect],
        Some("sw") => match cmd["k"].as_str() {
            Some("hq") => home_logic::feature_cmds(s, FEATURE_HIRES, on),
            Some("sp") => home_logic::feature_cmds(s, FEATURE_SPATIAL, on),
            Some("hp") => vec![Cmd::Features(vec![(FEATURE_HEARING, on)])],
            Some("dual") => vec![Cmd::Dual(on)],
            Some("wear") => vec![Cmd::Features(vec![(FEATURE_AUTO_PLAY_PAUSE, on)])],
            Some("bass") => vec![Cmd::BassWave(on)],
            _ => vec![],
        },
        Some("eq_builtin") => vec![Cmd::EqBuiltIn(id)],
        // Selecting a custom preset saves it as the selected one.
        Some("eq_select") => preset().map(Cmd::EqSave).into_iter().collect(),
        Some("eq_gains") => preset().map(|mut p| {
            for (g, v) in p.gains.iter_mut().zip(cmd["gains"].as_array().into_iter().flatten()) { *g = v.as_i64().unwrap_or(0) as i8; }
            Cmd::EqSave(p)
        }).into_iter().collect(),
        Some("eq_rename") => preset().zip(cmd["name"].as_str()).map(|(mut p, n)| { p.name = n.chars().take(20).collect(); Cmd::EqSave(p) }).into_iter().collect(),
        Some("eq_create") => {
            let freqs = s.eq_custom.first().map(|p| p.freqs.clone()).unwrap_or_else(|| eq_model_freqs(s.model));
            cmd["name"].as_str().map(|n| Cmd::EqCreate(Preset::new(n, freqs))).into_iter().collect()
        }
        Some("eq_delete") => {
            // The buds refuse to delete the preset in use: switch to a recommended one first.
            let mut v: Vec<Cmd> = eq_builtins(s.model, s.firmware.as_deref()).first().map(|(b, _)| Cmd::EqBuiltIn(*b)).into_iter().collect();
            v.extend(preset().map(Cmd::EqDelete));
            v
        }
        Some("bass") => vec![Cmd::BassLevel(cmd["level"].as_i64().unwrap_or(0) as i8, cmd["band"].as_u64().unwrap_or(0) as u8)],
        Some("alert") => vec![Cmd::AlertVolume(cmd["v"].as_u64().unwrap_or(5) as u8)],
        Some("tap") => vec![Cmd::TapLevel(cmd["v"].as_u64().unwrap_or(3) as u8)],
        Some("find") => vec![Cmd::Find(on)],
        Some("earbud_open") => vec![Cmd::EarbudReads],
        _ => vec![],
    }
}

/// A made-up connected OnePlus Buds 4 (`QB_FAKE`).
fn fake() -> Snapshot {
    let model = find_model(Some("065414"), None);
    Snapshot {
        status: Status::On, name: "OnePlus Buds 4".into(), battery: [Some((82, false)), Some((79, false)), Some((60, true))], wear: [Some(3), Some(3), Some(4)],
        model, detected: model,
        caps: Caps(Some(vec![CMD_SET_EQ, CMD_SET_ALERT_VOLUME, CMD_SET_KEY_FUNCTION, CMD_FIND_BUDS, CMD_FIT_TEST, CMD_QUERY_FIRMWARE, CMD_SET_TAP_LEVEL,
            CMD_GOLDEN_DETECT, CMD_PERSONAL_NOISE, CMD_SET_HEAD_MOTION, CMD_GAME_SOUND, CMD_MULTI_CONNECT, CMD_QUERY_SPATIAL_TYPE])),
        firmware: Some("1.1.0.67".into()), alert_volume: Some(5), tap_level: Some((3, 3)), game_sound: Some((3, vec![3])), head_motion: Some(0),
        features: vec![(0x04, 1), (0x18, 1), (0x1B, 0), (0x0B, 1), (0x11, 1), (0x27, 1), (0x0C, 0), (0x1A, 1), (0x06, 0), (0x30, 0), (0x3B, 1)],
        keyfn: Some(vec![[1, 1, 1, 1], [2, 1, 1, 1], [1, 1, 2, 5], [2, 1, 2, 5], [1, 1, 3, 6], [2, 1, 3, 6], [1, 1, 4, 8], [2, 1, 4, 8]]),
        hold_masks: vec![(1, 0x0807)],
        spatial_type: Some(1),
        devices: vec![PairedDevice { mac: [1, 2, 3, 4, 5, 6], name: "Phone".into(), connected: true, this_device: false }],
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn initial_snapshot_exposes_model_picker_without_a_device() {
        let (snapshot, value) = initial_state();

        assert!(snapshot.status == Status::Off);
        assert_eq!(value["status"], "off");
        assert!(value["models"]["sections"].as_array().is_some_and(|sections| !sections.is_empty()));
        assert!(value["models"]["detected"].as_str().is_some_and(|message| !message.is_empty()));
    }
}
