//! Test my earbuds: the phone's `ModelTest`, with the same feature keys and the same report text. Start clears the log
//! and reconnects; the automatic check notes which reads the buds answered; the automatic test (the phone's
//! `ModelTestAuto`) saves the settings, sets and reads back each feature it can and sets the saved settings back, with no
//! question to the person; the person can mark what they saw; Send posts one "Test" report, always with the log.

use crate::modeltest_sc as sc;
use crate::session::{Cmd, Snapshot, Status, Ui, LOG};
use crate::row_rules;
use crate::tr;
use crate::types::*;
use buds_core::feature_sync::ToastKind;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

/// (key in `models.json` `confirmed`, label, name in the report, the buds have it): the phone's `ModelTest.FEATURES`.
type Feature = (&'static str, &'static str, &'static str, fn(&Snapshot) -> bool);

const FEATURES: &[Feature] = &[
    ("battery", "problem_cat_battery", "Battery", |_| true),
    ("anc", "anc_section", "Noise control", |s| {
        let m = &s.modes;
        m.supports(OFF) || !m.levels().is_empty() || m.supports(ADAPTIVE) || m.supports(TRANSPARENCY)
    }),
    ("wind", "row_wind_noise_title", "Wind noise reduction", |s| row(s, row_rules::WIND)),
    ("game", "row_game_title", "Low latency", |s| row(s, row_rules::GAME)),
    // Not asked while the computer cannot play a high-quality codec: the switch is locked, not broken.
    ("hires", "row_hires_title", "High-quality audio", |s| row(s, row_rules::HIRES) && !crate::home_logic::hires_locked(s)),
    ("spatial", "row_spatial_title", "3D audio", |s| row(s, row_rules::SPATIAL)),
    ("golden", "row_golden_title", "Hearing profile", |s| row(s, row_rules::GOLDEN)),
    ("eq", "row_eq_title", "Equalizer", |s| row(s, row_rules::EQ)),
    ("dual", "dual_title", "Dual connection", |s| row(s, row_rules::DUAL)),
    ("gestures", "gesture_title", "Gestures", |s| row(s, row_rules::CONTROLS)),
    ("wear", "wear_firmware_title", "Wear detection", |s| row(s, row_rules::WEAR)),
    ("find", "row_find_title", "Find my earbuds", |s| row(s, row_rules::FIND)),
];

/// The automatic check: (key, label, name in the report).
const CHECKS: [(&str, &str, &str); 3] = [
    ("battery", "test_check_battery", "battery level"),
    ("features", "test_check_features", "feature list"),
    ("states", "test_check_states", "feature states"),
];

/// A mark, as the page's chips number them.
const WORKS: i32 = 1;
const BROKEN: i32 = 2;
const SKIP: i32 = 3;
/// The automatic test changed the setting and the buds confirmed it, but no person checked the effect: the phone's
/// `ModelTest.SETTING`. It does not confirm the feature.
const SETTING: i32 = 4;

/// The buds need a moment between the drop and the new connect.
const RECONNECT_GAP: Duration = Duration::from_millis(1500);
/// No connection by then: the test says so and Start works again.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(25);
/// After the connect, the handshake's reads (battery, `0x8100`, `0x810D`) arrive within this time.
const HANDSHAKE: Duration = Duration::from_secs(6);
/// The extra reads go out after the handshake's own.
const EXTRA_READS: Duration = Duration::from_millis(1500);

/// The row rule ([`row_rules`]) of one row key.
fn row(s: &Snapshot, key: &str) -> bool { row_rules::of(s).contains(key) }

/// The start of the machine-readable line. `scripts/import-model-test.py` finds the JSON after it.
const JSON_PREFIX: &str = "MODEL TEST JSON ";

/// The row key of a feature key, where the two differ (the phone's `ModelTest.ROW_KEY`). A feature without a row
/// (battery) is absent.
const ROW_KEY: &[(&str, &str)] = &[
    ("wind", "wind"), ("game", "game"), ("hires", "hires"), ("spatial", "spatial"), ("golden", "golden"),
    ("eq", "eq"), ("dual", "dual"), ("anc", "anc"), ("gestures", "controls"), ("wear", "wear"), ("find", "find"),
];

/// The rows this app shows for the features the test lists, and the Earbud settings row it always shows. The gates
/// are the ones the pages use ([FEATURES]), so the app has one rule set.
fn rows(s: &Snapshot) -> BTreeSet<&'static str> {
    let mut out = BTreeSet::from(["earbuds"]);
    out.extend(shown(&Buds::live(s)).iter().filter_map(|f| ROW_KEY.iter().find(|(k, _)| *k == f.0).map(|(_, row)| *row)));
    out
}

/// What the buds' answers do not match (the phone's `ModelTest.Diff`):
///  - `missing`: a switch the app asked for in `0x010D`, and the reply did not list;
///  - `extra`: a switch in the reply that the app did not ask for;
///  - `hidden`: a feature the person marked `works`, but the app shows no row for it. Then a row rule hides
///    something that works.
struct Diff {
    missing: Vec<u8>,
    extra: Vec<u8>,
    hidden: Vec<&'static str>,
}

impl Diff {
    fn empty(&self) -> bool { self.missing.is_empty() && self.extra.is_empty() && self.hidden.is_empty() }

    /// One line for the report's description, in English for the developer.
    fn text(&self) -> String {
        let ids = |v: &[u8]| v.iter().map(|id| format!("0x{id:02X}")).collect::<Vec<_>>().join(" ");
        let mut parts = vec![];
        if !self.missing.is_empty() { parts.push(format!("asked, no answer: {}", ids(&self.missing))); }
        if !self.extra.is_empty() { parts.push(format!("answered, not asked: {}", ids(&self.extra))); }
        if !self.hidden.is_empty() {
            let names: Vec<&str> = FEATURES.iter().filter(|f| self.hidden.contains(&f.0)).map(|f| f.2).collect();
            parts.push(format!("marked works, no row: {}", names.join(", ")));
        }
        parts.join("; ")
    }
}

/// The diagnosis from plain values, so a unit test can call it ([diff_state] passes the live state). `reply` is
/// None when nothing was read yet.
/// The two game-mode ids are alternatives (the phone's `ModelTest.otherGameId`): when the app asked both and the
/// reply holds one, the other is no missing answer. Both ids must be in the ask list for this to apply.
fn other_game_id(answered: &HashSet<u8>, asked: &[u8], id: u8) -> bool {
    let alt = match id { 0x06 => 0x28, 0x28 => 0x06, _ => return false };
    answered.contains(&alt) && asked.contains(&alt)
}

fn diff(asked: &[u8], reply: Option<&[(u8, u8)]>, rows: &BTreeSet<&'static str>,
        marks: &HashMap<&'static str, i32>) -> Diff {
    let missing = reply.map(|r| {
        let answered: HashSet<u8> = r.iter().map(|f| f.0).collect();
        let mut v: Vec<u8> = asked.iter().copied()
            .filter(|id| !answered.contains(id) && !other_game_id(&answered, asked, *id))
            .collect();
        v.sort_unstable();
        v.dedup();
        v
    }).unwrap_or_default();
    let extra = reply.map(|r| {
        let mut v: Vec<u8> = r.iter().map(|f| f.0).filter(|id| !asked.contains(id)).collect();
        v.sort_unstable();
        v.dedup();
        v
    }).unwrap_or_default();
    let hidden = FEATURES.iter()
        .filter(|f| marks.get(f.0) == Some(&WORKS))
        .filter(|f| ROW_KEY.iter().find(|(k, _)| *k == f.0).is_some_and(|(_, row)| !rows.contains(row)))
        .map(|f| f.0)
        .collect();
    Diff { missing, extra, hidden }
}

/// The word a mark has in the JSON and the report, as the phone writes it.
fn mark_name(mark: i32) -> Option<&'static str> {
    Some(match mark { WORKS => "works", BROKEN => "broken", SKIP => "skip", SETTING => "setting", _ => return None })
}

/// The one machine-readable line of this test, for the packet log: the model, the firmware, the two replies that
/// decide the rows, the rows the app showed and expected, the marks, and the commands the app did not decode. A
/// report then needs no heuristics: `scripts/import-model-test.py` reads this line and makes a row fixture from it.
/// Same keys and formats as the phone's `ModelTest.jsonLine`.
fn json_line_from(id: &str, name: &str, fw: &str, caps: Option<&[u16]>, status: &[(u8, u8)],
        shown: &[&'static str], expected: &BTreeSet<&'static str>, marks: &HashMap<&'static str, i32>,
        unknown_rx: &BTreeSet<u16>, auto: Option<Value>) -> String {
    let mut caps = caps.unwrap_or(&[]).to_vec();
    caps.sort_unstable();
    caps.dedup();
    let caps = caps.iter().map(|c| format!("{c:04X}")).collect::<Vec<_>>().join(" ");
    let status: serde_json::Map<String, serde_json::Value> =
        status.iter().map(|(id, v)| (format!("{id:02X}"), (*v).into())).collect();
    let marks: serde_json::Map<String, serde_json::Value> = shown.iter()
        .filter_map(|k| marks.get(k).and_then(|m| mark_name(*m)).map(|n| (k.to_string(), n.into())))
        .collect();
    let mut json = serde_json::json!({
        "id": id,
        "name": name,
        "fw": fw,
        "caps": caps,
        "status": status,
        "shown": shown,
        "expected": expected.iter().collect::<Vec<_>>(),
        "marks": marks,
        "unknownRx": unknown_rx.iter().map(|c| format!("0x{c:04X}")).collect::<Vec<_>>(),
    });
    // The automatic test, when it ran: old parsers read the other fields as before.
    if let Some(a) = auto { json["auto"] = a; }
    format!("{JSON_PREFIX}{json}")
}

const START: &str = "MODEL TEST: start";

/// The lines since the last test started: the log also holds what came before.
fn since_start(log: &[crate::session::Line]) -> &[crate::session::Line] {
    &log[log.iter().rposition(|l| l.human.as_ref().is_some_and(|h| h.starts_with(START))).unwrap_or(0)..]
}

/// The command ids of the RX frames the app did not decode: the phone's `UNATTR RX:` lines. A `0x0204` push stays
/// out, as on the phone: its sub-type is not a command.
fn unknown_rx() -> BTreeSet<u16> {
    since_start(&LOG.lock().unwrap()).iter()
        .filter(|l| l.dir == "RX" && l.human.is_none())
        .map(|l| cmd_of(&l.bytes))
        .filter(|c| *c != EVT_PUSH)
        .collect()
}


/// The state of the Soundcore buds on the link, and how many whole states they sent. None on an OPPO link.
fn soundcore() -> Option<(Value, u64)> { link(|l| l.soundcore()).flatten() }

/// The buds a test page or report is about: their state, and the Soundcore driver's state on such buds.
#[derive(Clone)]
struct Buds { s: Snapshot, sc: Option<Value> }

impl Buds {
    fn live(s: &Snapshot) -> Self { Buds { s: s.clone(), sc: soundcore().map(|x| x.0) } }

    /// The buds on the link, or with no link the tested ones as last seen: a restart or the case ends no test.
    fn of(s: &Snapshot) -> Self {
        let live = Buds::live(s);
        let on = s.status == Status::On && model(&live).is_some();
        test(|t| t.state.as_ref().filter(|_| !on).map(|st| st.buds.clone())).unwrap_or(live)
    }
}

fn shown(b: &Buds) -> Vec<&'static Feature> {
    match &b.sc {
        Some(x) => FEATURES.iter().filter(|f| sc::has(x, f.0)).collect(),
        None => FEATURES.iter().filter(|f| (f.3)(&b.s)).collect(),
    }
}

/// (id, name) of the buds' model.
fn model(b: &Buds) -> Option<(String, String)> {
    let of = |v: &Value, id: &str| Some((v[id].as_str()?.to_string(), v["name"].as_str()?.to_string()));
    match &b.sc { Some(x) => of(x, "model"), None => of(b.s.model?, "id") }
}

fn model_id(s: &Snapshot) -> Option<String> { model(&Buds::live(s)).map(|m| m.0) }

/// The test in progress for one model: kept while the person tries features on other pages.
struct State {
    model: String,
    /// The buds as last seen on the link.
    buds: Buds,
    checks: [bool; 3],
    marks: HashMap<&'static str, i32>,
    notes: HashMap<&'static str, String>,
    /// The automatic steps' results, the restore's result, and the keys the restore wrote.
    auto: Vec<Entry>,
    restore: Option<Res>,
    restored: Vec<String>,
}

#[derive(Clone, Copy, PartialEq)]
enum Phase { Idle, Dropping, Connecting, Reading }

struct Test {
    phase: Phase,
    /// Bumped by each Start: a timer from an earlier run does nothing.
    run: u32,
    state: Option<State>,
    busy: bool,
    status: String,
    /// The automatic test in progress, or the restore.
    live: Option<Live>,
    /// Set by Stop; the runner reads and clears it.
    stop: bool,
    /// The person's click in a step that asks: its button (true) or the second one. The runner reads and clears it.
    answer: Option<bool>,
    /// Settings wait to go back ([pending_restore]); kept here so a state change reads no file.
    pending: bool,
}

fn test<R>(f: impl FnOnce(&mut Test) -> R) -> R {
    static T: OnceLock<Mutex<Test>> = OnceLock::new();
    f(&mut T.get_or_init(|| Mutex::new(Test { phase: Phase::Idle, run: 0, state: None, busy: false, status: String::new(),
        live: None, stop: false, answer: None, pending: !undo().is_empty() }))
        .lock().unwrap())
}

static APP: OnceLock<tauri::AppHandle> = OnceLock::new();

pub fn init(app: &tauri::AppHandle) { let _ = APP.set(app.clone()); }

fn link<R>(f: impl FnOnce(&crate::link::Link) -> R) -> Option<R> {
    use tauri::Manager;
    APP.get().and_then(|a| a.try_state::<crate::link::Link>()).map(|l| f(&l))
}

fn snapshot() -> Snapshot { link(|l| l.snapshot()).unwrap_or_default() }

/// Sends the page its new state.
fn changed() {
    use tauri::Emitter;
    if let Some(a) = APP.get() { let _ = a.emit("test", json_state(&snapshot())); }
}

fn after(d: Duration, f: impl FnOnce() + Send + 'static) { std::thread::spawn(move || { std::thread::sleep(d); f(); }); }

/// Drops the link and connects again; [apply] follows the status from there.
fn start(s: &Snapshot) {
    if test(|t| t.phase != Phase::Idle || t.live.is_some()) { return; }
    let run = test(|t| { t.run += 1; t.run });
    let name = model(&Buds::of(s)).map_or("unknown model".into(), |m| m.1);
    crate::session::log("NOTE", Vec::new(), Some(format!("{START}, {name}")));
    test(|t| { t.state = None; t.busy = true; t.status = tr("test_reconnecting"); });
    if s.status == Status::Off {
        test(|t| t.phase = Phase::Connecting);
        link(|l| l.send_cmd(Cmd::Connect));
    } else {
        test(|t| t.phase = Phase::Dropping);
        link(|l| l.send_cmd(Cmd::Disconnect));
    }
    after(CONNECT_TIMEOUT, move || {
        if test(|t| t.run == run && matches!(t.phase, Phase::Dropping | Phase::Connecting)) { fail(); }
    });
}

fn fail() {
    test(|t| { t.phase = Phase::Idle; t.busy = false; t.status = tr("test_failed"); });
    changed();
}

/// Each new state from the session: drives Start.
pub fn apply(s: &Snapshot) {
    let on = s.status == Status::On;
    match test(|t| t.phase) {
        Phase::Dropping if s.status == Status::Off => {
            test(|t| t.phase = Phase::Connecting);
            after(RECONNECT_GAP, || { link(|l| l.send_cmd(Cmd::Connect)); });
        }
        Phase::Connecting if on => {
            test(|t| t.phase = Phase::Reading);
            let run = test(|t| t.run);
            // The reads the Earbud settings and Dual connection pages do: alert volume, tap level, device list.
            if soundcore().is_none() { after(EXTRA_READS, || { link(|l| { l.send_cmd(Cmd::EarbudReads); l.send_cmd(Cmd::DualReads(false)); }); }); }
            after(HANDSHAKE, move || { if test(|t| t.run == run && t.phase == Phase::Reading) { finish(); } });
        }
        // The link dropped before the test began: with no link every step would fail.
        Phase::Reading if s.status == Status::Off => fail(),
        _ => {}
    }
}

/// The link's init sequence is done ([`Effect::Ready`](crate::session)): settings a cut-off test left go back now.
pub fn link_ready() {
    let start = test(|t| {
        let go = t.phase == Phase::Idle && t.live.is_none() && t.pending;
        if go { t.live = Some(Live::restoring()); }
        go
    });
    if start { std::thread::spawn(resume_restore); }
}

/// The check from the fresh connection's state, then the feature rows.
fn finish() {
    let s = snapshot();
    test(|t| t.phase = Phase::Idle);
    let Some(model) = model_id(&s) else { return fail() };
    let sc = soundcore().is_some();
    let checks = [s.battery.iter().any(Option::is_some), sc || s.caps.read(), sc || !s.features.is_empty()];
    crate::session::log("NOTE", Vec::new(), Some(format!("MODEL TEST: check battery={} features={} states={}", checks[0], checks[1], checks[2])));
    test(|t| {
        t.state = Some(State { model, buds: Buds::live(&s), checks, marks: HashMap::new(), notes: HashMap::new(), auto: vec![], restore: None, restored: vec![] });
        t.busy = false;
        t.status.clear();
        t.live = Some(Live::restoring());
        t.stop = false;
    });
    changed();
    std::thread::spawn(run_auto);
}

/// Every feature shown has a mark, and every "does not work" has a note.
fn complete(b: &Buds, st: &State) -> bool {
    shown(b).iter().all(|f| match st.marks.get(f.0) {
        None | Some(0) => false,
        Some(&BROKEN) => st.notes.get(f.0).is_some_and(|n| !n.is_empty()),
        _ => true,
    })
}

/// Send needs the automatic test ended, every feature marked, and a log with frames from the buds.
fn ready(b: &Buds) -> bool {
    test(|t| t.live.is_none() && t.state.as_ref().is_some_and(|st| complete(b, st))) && since_start(&LOG.lock().unwrap()).iter().any(|l| l.dir == "RX")
}

/// [diff] from the state of the test in progress: the ids this app asks ([status_query]), the last status reply,
/// the rows shown, and the marks.
fn diff_state(b: &Buds, st: &State) -> Diff {
    // Soundcore buds have no ask list: nothing to compare.
    if b.sc.is_some() { return Diff { missing: vec![], extra: vec![], hidden: vec![] }; }
    let s = &b.s;
    let mut asked = status_query(s.model);
    // The count comes first.
    if !asked.is_empty() { asked.remove(0); }
    let reply = (!s.features.is_empty()).then_some(s.features.as_slice());
    let mut d = diff(&asked, reply, &rows(s), &st.marks);
    // The app asks some ids on every model: only an id the model lists is a missing answer.
    if let Some(q) = buds_core::profile::Profile(s.model).status_query() {
        d.missing.retain(|id| q.split_whitespace().any(|x| u8::from_str_radix(x, 16) == Ok(*id)));
    }
    d
}

fn json_line(b: &Buds, st: &State) -> String {
    let s = &b.s;
    let keys: Vec<&'static str> = shown(b).iter().map(|f| f.0).collect();
    let (model_id, name) = model(b).unwrap_or((String::new(), "unknown model".into()));
    // The product id is the one of the last OPPO buds.
    let id = if b.sc.is_some() { model_id } else { crate::load_settings()["product_id"].as_str().unwrap_or_default().to_string() };
    let auto = st.restore.as_ref().map(|r| auto_json(&st.auto.iter().map(|e| (e.key.clone(), e.res.clone())).collect::<Vec<_>>(), r, &st.restored));
    json_line_from(&id, &name, s.firmware.as_deref().unwrap_or(""), s.caps.0.as_deref(), &s.features, &keys, &rows(s), &st.marks, &unknown_rx(), auto)
}

/// The report's description, in English for the developer: the check, the diagnosis, then one line per feature.
fn description(b: &Buds, st: &State) -> String {
    let check: Vec<String> = CHECKS.iter().zip(st.checks)
        .map(|((_, _, name), ok)| format!("{name} {}", if ok { "answered" } else { "no answer" })).collect();
    let mut lines = vec![
        format!("Model test ({})", if cfg!(windows) { "Windows" } else if cfg!(target_os = "macos") { "macOS" } else { "Linux" }),
        format!("Automatic check: {}", check.join(", ")),
    ];
    if let Some(r) = &st.restore { lines.push(auto_line(&st.auto, r)); }
    let diagnosis = diff_state(b, st);
    if !diagnosis.empty() { lines.push(format!("Diagnosis: {}", diagnosis.text())); }
    for f in shown(b) {
        lines.push(match st.marks.get(f.0) {
            Some(&WORKS) => format!("{}: works", f.2),
            Some(&SETTING) => format!("{}: setting works, no person checked the effect", f.2),
            Some(&BROKEN) => format!("{}: does not work: {}", f.2, st.notes.get(f.0).map_or("", |n| n.as_str())),
            _ => format!("{}: skipped", f.2),
        });
    }
    lines.join("\n")
}

fn draft(s: &Snapshot) -> Option<crate::report::Draft> {
    let b = Buds::of(s);
    let model = model(&b)?.1;
    let description = test(|t| t.state.as_ref().map(|st| description(&b, st)))?;
    Some(crate::report::Draft { model, categories: vec!["Test"], description, log: Some(crate::report::log_text(&b.s)), crash: false })
}

/// The page: the automatic check, the feature rows with their marks, the diagnosis, and what blocks Send.
pub fn json_state(s: &Snapshot) -> Value {
    // The state follows the tested buds on the link. Other buds on the link drop it.
    if s.status == Status::On {
        let live = Buds::live(s);
        if let Some((id, _)) = model(&live) {
            test(|t| if t.state.as_ref().is_some_and(|st| st.model != id) { t.state = None; }
                else if let Some(st) = t.state.as_mut() { st.buds = live; });
        }
    }
    let b = Buds::of(s);
    let ready = ready(&b);
    test(|t| {
        let body = t.state.as_ref().map(|st| {
            let names: Vec<String> = st.restored.iter().map(|k| st.auto.iter().find(|e| &e.key == k).map_or(k.clone(), |e| e.label.clone())).collect();
            let restore = match &st.restore {
                None => String::new(),
                Some(r) if r.result != WORKS_S => tr("test_restore_failed").replace("%1$s", &why_text(&r.why)),
                Some(_) if names.is_empty() => tr("test_restore_none"),
                Some(_) => tr("test_restored").replace("%1$s", &names.join(", ")),
            };
            json!({
                "auto": st.auto.iter().map(|e| json!({ "title": e.label, "sub": format!("{} · {}", result_text(&e.res), clock(e.ms)) })).collect::<Vec<_>>(),
                "restore": restore,
                "checks": CHECKS.iter().zip(st.checks).map(|((_, label, _), ok)| json!({ "title": tr(label), "sub": tr(if ok { "test_answered" } else { "test_no_answer" }) })).collect::<Vec<_>>(),
                "rows": shown(&b).iter().map(|f| {
                    let mark = st.marks.get(f.0).copied().unwrap_or(0);
                    json!({ "title": tr(f.1), "mark": mark, "note": st.notes.get(f.0).map(|n| why_text(n)).unwrap_or_default(),
                        "sub": tr(match mark { WORKS => "test_works",
                            // The battery has no setting: its level came.
                            SETTING if f.0 == "battery" => "test_answered", SETTING => "test_setting_works", BROKEN => "test_broken", SKIP => "test_skipped", _ => "test_not_marked" }) })
                }).collect::<Vec<_>>(),
            })
        });
        let run = t.live.as_ref().map(Live::json);
        json!({ "started": body.is_some(), "busy": t.busy || t.live.is_some(), "status": t.status, "body": body, "run": run,
            "note": if body.is_some() && !t.busy && !ready { tr("test_mark_all") } else { String::new() } })
    })
}

/// The page's commands. None = not a test command.
pub fn command(s: &Snapshot, cmd: &Value) -> Option<Vec<Cmd>> {
    let feature = || shown(&Buds::of(s)).get(cmd["i"].as_u64().unwrap_or(u64::MAX) as usize).copied();
    match cmd["t"].as_str()? {
        "test_open" => {}
        "test_start" => start(s),
        "test_mark" => {
            let f = feature()?;
            if test(|t| t.live.is_some()) { return Some(vec![]); }
            let mark = cmd["mark"].as_i64()? as i32;
            test(|t| if let Some(st) = t.state.as_mut() { st.marks.insert(f.0, mark); });
        }
        "test_note" => {
            let f = feature()?;
            let text = cmd["text"].as_str().unwrap_or("").trim().to_string();
            test(|t| if let Some(st) = t.state.as_mut() { st.notes.insert(f.0, text); });
        }
        "test_send" => send(s),
        "test_stop" => test(|t| t.stop = true),
        "test_answer" => { let yes = cmd["yes"].as_bool()?; test(|t| t.answer = Some(yes)); }
        _ => return None,
    }
    changed();
    Some(vec![])
}

/// What would be sent.
pub fn preview(s: &Snapshot) -> Option<String> { draft(s).map(|d| crate::report::preview(&d)) }

fn send(s: &Snapshot) {
    let b = Buds::of(s);
    if !ready(&b) { return; }
    // The machine-readable line goes in first, so the log this report sends carries it.
    test(|t| if let Some(st) = t.state.as_ref() { crate::session::log("NOTE", Vec::new(), Some(json_line(&b, st))); });
    let Some(d) = draft(s) else { return };
    test(|t| { t.busy = true; t.status = tr("problem_sending"); });
    std::thread::spawn(move || {
        let (ok, refused) = crate::report::send(d);
        test(|t| {
            t.busy = false;
            if ok { t.state = None; t.status = tr("problem_sent"); }
            else { t.status = refused.unwrap_or_else(|| tr("problem_failed")); }
        });
        changed();
    });
    changed();
}

// ---- The automatic test: the phone's `ModelTestAuto`, with the same keys, rules and report format ----

const WORKS_S: &str = "works";
const BROKEN_S: &str = "broken";
const SKIPPED_S: &str = "skipped";

/// The time a write has to show its confirmed value. realme Buds Air7 Pro report a new noise mode after up to 8 s (report 392).
const CONFIRM: Duration = Duration::from_secs(10);
/// The time high-quality audio has: the buds restart, and the link comes back after one or more tries.
const RESTART_CONFIRM: Duration = Duration::from_secs(40);
/// How long the find tone plays: long enough to hear, short because it is loud.
const TONE: Duration = Duration::from_secs(3);
/// The person heard no find tone: the answer itself, so the page adds no reason.
const NOT_HEARD: &str = "the person heard no sound";
/// How often a step checks the buds' state.
const TICK: Duration = Duration::from_millis(100);
/// The time between two reads while Soundcore buds still report another value.
const SOUNDCORE_AGAIN: Duration = Duration::from_millis(1500);
/// The pause between two steps, and between a change and its restore: buds that still switch the noise mode refuse the
/// next one (report 445, 78 ms).
const STEP_GAP: Duration = Duration::from_millis(400);
/// How often the page gets the step's timer while a step waits.
const PAINT: Duration = Duration::from_millis(500);

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind { Read, Write, Person }

/// One step: its key in the report, its kind, and its name in the report.
#[derive(Clone, Debug)]
struct Spec { key: String, kind: Kind, english: &'static str }

/// The result of one step, as the report writes it.
#[derive(Clone, Debug, PartialEq)]
struct Res { result: &'static str, why: String }

impl Res {
    fn new(result: &'static str, why: &str) -> Self { Res { result, why: why.to_string() } }
}

/// How one write ended: confirmed, or the reason it did not.
#[derive(Clone, Debug, PartialEq)]
struct Outcome { ok: bool, why: String }

/// One step's result in the test's state: its key, its name in the report, its label on the page, and its time.
#[derive(Clone)]
struct Entry { key: String, english: &'static str, label: String, res: Res, ms: u128 }

/// The `0x0403` switches a write step can flip: (feature id, row key, name in the report, page title). The phone's
/// `ModelTestAuto.SWITCHES`. Not here: power saving (the buds restart), Personalized ANC (on starts a test), the
/// write-only rows (no read back), and high-quality audio and the hearing profile, which have steps of their own.
const SWITCHES: &[(u8, &str, &str, &str)] = &[
    (0x1A, "wind", "Wind noise reduction", "row_wind_noise_title"),
    (0x04, "wear", "Auto play/pause", "wear_firmware_title"),
    (0x09, "voiceBoost", "Voice boost", "row_vocal_title"),
    (0x27, "gameSound", "Game sound effects", "row_game_sound_title"),
    (0x21, "gameEq", "Game equalizer", "row_game_eq_title"),
    (0x36, "virtualBass", "Virtual bass", "row_virtual_bass_title"),
    (0x1C, "autoVolume", "Smart volume", "row_smart_volume_title"),
    (0x30, "adaptiveVolume", "Adaptive volume", "row_adaptive_volume_title"),
    (0x31, "adaptiveEar", "Adaptive ear", "row_adaptive_ear_title"),
    (0x3A, "sleepPause", "Sleep pause", "row_sleep_title"),
    (0x16, "lostReminder", "Lost reminder", "row_lost_title"),
    (0x32, "speechPerception", "Speech perception", "row_speech_title"),
    (0x38, "hearingOptimize", "Adaptive sound", "row_hearing_optimize_title"),
    (0x35, "holdVolume", "Hold for volume", "row_long_press_volume_title"),
    (0x3B, "headGesture", "Head gestures", "row_head_motion_title"),
    (0x37, "fastPair", "Swift pair", "row_swift_pair_title"),
    (0x26, "findPhone", "Find my phone", "row_find_phone_title"),
];

/// The report key of a switch: `sw_` and the id; wind noise has its feature key.
fn switch_key(id: u8) -> String { if id == 0x1A { "wind".into() } else { format!("sw_{id:02X}") } }

/// The step order. High-quality audio comes last of the automatic ones, because the buds restart. The steps with the person
/// follow: both buds in, one out, both out, one in the case. The hearing test is a step on the phone only.
const ORDER: &[&str] = &["battery", "firmware", "wearReport", "anc", "eq", "bass", "game", "wind", "spatial", "dual",
    "alert", "tap", "gameSoundType", "headMotionType", "gesture", "golden"];
const TAIL: &[&str] = &["hires", "wear_in", "wear_out", "find", "case"];
/// The steps with the person.
const PERSON: &[&str] = &["wear_in", "wear_out", "find", "case"];

/// The step kind behind a key: every gesture slot (`gesture_<side>_<action>`) is `gesture`.
fn base(key: &str) -> &str { if key.starts_with("gesture_") { "gesture" } else { key } }

/// [specs] in step order: the fixed ones, then the switches by key, then the tail.
fn plan(mut specs: Vec<Spec>) -> Vec<Spec> {
    let rank = |k: &str| { let k = base(k); ORDER.iter().position(|o| *o == k)
        .unwrap_or_else(|| TAIL.iter().position(|o| *o == k).map_or(500, |p| 1000 + p)) };
    let mut seen = HashSet::new();
    specs.retain(|s| seen.insert(s.key.clone()));
    specs.sort_by(|a, b| rank(&a.key).cmp(&rank(&b.key)).then_with(|| a.key.cmp(&b.key)));
    specs
}

/// The value a write step sets: the first option that differs from `current`. None when `current` is unknown
/// (nothing to set back) or no other option exists.
fn pick(options: &[Value], current: Option<&Value>) -> Option<Value> {
    let cur = current?;
    options.iter().find(|o| *o != cur).cloned()
}

fn show(v: &Value) -> String { v.as_str().map_or_else(|| v.to_string(), String::from) }

/// The outcome of a write. `last` is the value at the end, `before` the value before the write, `refused` true when
/// the buds refused it or the write ended with no change.
fn outcome(target: &Value, before: Option<&Value>, last: Option<&Value>, refused: bool) -> Outcome {
    let no = |why: String| Outcome { ok: false, why };
    match last {
        Some(l) if l == target => Outcome { ok: true, why: String::new() },
        _ if refused => no("refused".into()),
        Some(l) if Some(l) != before => no(format!("read back {}, wanted {}", show(l), show(target))),
        _ => no(format!("no confirmed reply in {} s", CONFIRM.as_secs())),
    }
}

/// A write step works when the change and the restore both confirm.
fn result(change: &Outcome, restore: Option<&Outcome>) -> Res {
    match restore {
        _ if !change.ok => Res::new(BROKEN_S, &format!("change: {}", change.why)),
        Some(r) if r.ok => Res::new(WORKS_S, ""),
        Some(r) => Res::new(BROKEN_S, &format!("restore: {}", r.why)),
        None => Res::new(BROKEN_S, "restore: not sent"),
    }
}

/// A read step works when a value arrived.
fn read_result(present: bool) -> Res { if present { Res::new(WORKS_S, "") } else { Res::new(BROKEN_S, "no value") } }

/// The order of the restore. High-quality audio and 3D audio exclude each other: the one that goes off comes before the one
/// that goes on. High-quality audio restarts the buds, so it is first or last.
fn restore_order(saved: &BTreeMap<String, Value>) -> Vec<String> {
    let mut keys: Vec<String> = saved.keys().cloned().collect();
    keys.sort_by_key(|k| if k != "hires" { 1 } else if saved[k] == 0 { 0 } else { 2 });
    keys
}

/// The automatic steps behind each feature key of [FEATURES].
const MARK_KEYS: &[(&str, &[&str])] = &[
    ("battery", &["battery"]), ("anc", &["anc"]), ("wind", &["wind"]), ("game", &["game"]), ("spatial", &["spatial"]),
    ("eq", &["eq"]), ("dual", &["dual"]), ("wear", &["sw_04", "sc_wearDetection", "wear_in", "wear_out", "case"]), ("hires", &["hires"]),
    ("golden", &["golden"]), ("gestures", &["gesture"]), ("find", &["find"]),
];

/// The mark an automatic result gives a feature, with the note of a broken one: [WORKS] when a step with the person worked,
/// else [SETTING], because no person checked the effect. None: no step tested it.
fn mark_from(feature: &str, results: &[(String, Res)]) -> Option<(i32, String)> {
    let keys = MARK_KEYS.iter().find(|(k, _)| *k == feature)?.1;
    let rs: Vec<&Res> = results.iter().filter(|(k, _)| keys.contains(&base(k))).map(|(_, r)| r)
        .filter(|r| r.result != SKIPPED_S).collect();
    if rs.is_empty() { return None; }
    let seen = results.iter().any(|(k, r)| keys.contains(&k.as_str()) && PERSON.contains(&k.as_str()) && r.result == WORKS_S);
    Some(match rs.iter().find(|r| r.result == BROKEN_S) { Some(b) => (BROKEN, b.why.clone()), None => (if seen { WORKS } else { SETTING }, String::new()) })
}

/// The `auto` object of the JSON line: one `{"result", "why"}` per step, and `restore` with the keys it wrote.
fn auto_json(results: &[(String, Res)], restore: &Res, restored: &[String]) -> Value {
    let mut o = serde_json::Map::new();
    for (k, r) in results { o.insert(k.clone(), json!({ "result": r.result, "why": r.why })); }
    o.insert("restore".into(), json!({ "result": restore.result, "why": restore.why, "restored": restored }));
    Value::Object(o)
}

/// The description line of the automatic part, in English for the developer.
fn auto_line(entries: &[Entry], restore: &Res) -> String {
    let with_why = |r: &Res| if r.why.is_empty() { String::new() } else { format!(" ({})", r.why) };
    let mut parts: Vec<String> = entries.iter().map(|e| format!("{} {}{}", e.english, e.res.result, with_why(&e.res))).collect();
    parts.push(format!("restore {}{}", restore.result, with_why(restore)));
    format!("Automatic test: {}", parts.join(", "))
}

/// A step time or the total as `m:ss`.
fn clock(ms: u128) -> String { let s = ms / 1000; format!("{}:{:02}", s / 60, s % 60) }

fn in_ear(w: Option<u8>) -> bool { matches!(w, Some(2 | 3 | 7)) }
fn in_case(w: Option<u8>) -> bool { matches!(w, Some(0 | 4)) }

/// A step that moves the buds is done when the wear report shows it.
fn moved(key: &str, wear: &[Option<u8>; 3]) -> bool {
    let (l, r) = (wear[0], wear[1]);
    match key {
        "wear_in" => in_ear(l) && in_ear(r),
        "wear_out" => (in_ear(l) && r.is_some() && !in_ear(r)) || (in_ear(r) && l.is_some() && !in_ear(l)),
        "case" => in_case(l) || in_case(r),
        _ => false,
    }
}

type Read = Box<dyn Fn(&Snapshot) -> Option<Value> + Send + Sync>;
type Write = Box<dyn Fn(&Snapshot, &Value) -> Vec<Ui> + Send + Sync>;

/// A write of OPPO commands.
fn oppo(f: impl Fn(&Snapshot, &Value) -> Vec<Cmd> + Send + Sync + 'static) -> Write {
    Box::new(move |s, v| f(s, v).into_iter().map(Ui::from).collect())
}

/// One step on these buds: how to read the value, set it, and the values the model offers. `busy`: the setting key
/// of the buds' refusal notice. `reads`: a write shows in `read` at once, so it is confirmed only when this count of the
/// buds' reports went up. `skip`: why the step does not run now. `refused_why`: a refusal that says nothing about the
/// feature, with its reason. `restarts`: the write restarts the buds.
struct Probe {
    spec: Spec, label: String, read: Read, write: Write, options: Vec<Value>, busy: Option<u8>,
    reads: Option<fn(&Snapshot) -> u32>, skip: Option<&'static str>, refused_why: fn(&Snapshot) -> Option<&'static str>, restarts: bool,
    /// Runs while this step has its setting off, because the two exclude each other (3D audio and high-quality audio).
    inner: Option<Box<Probe>>,
}

impl Probe {
    fn plain(key: &str, kind: Kind, english: &'static str, label: String, read: Read) -> Self {
        Probe { spec: Spec { key: key.into(), kind, english }, label, read, write: Box::new(|_, _| vec![]), options: vec![], busy: None,
            reads: None, skip: None, refused_why: |_| None, restarts: false, inner: None }
    }

    /// This step and the one inside it.
    fn each(&self) -> Vec<&Probe> { std::iter::once(self).chain(self.inner.as_deref()).collect() }

    fn skipped(key: &str, english: &'static str, label: String, why: &'static str) -> Self {
        Probe { skip: Some(why), ..Probe::plain(key, Kind::Write, english, label, Box::new(|_| None)) }
    }
}

/// Some buds take a noise mode only in an ear.
fn no_ear(s: &Snapshot) -> Option<&'static str> {
    ((s.wear[0].is_some() || s.wear[1].is_some()) && !in_ear(s.wear[0]) && !in_ear(s.wear[1])).then_some("refused with no earbud in an ear")
}

/// The function all of a gesture's slots on a bud have, or None when they differ or there is none.
fn gesture_function(s: &Snapshot, side: u8, act: u8) -> Option<u8> {
    let mut it = s.keyfn.as_ref()?.iter().filter(|e| e[0] == side && e[2] == act && e[1] != BUTTON_ON_CALL).map(|e| e[3]);
    let first = it.next()?;
    it.all(|f| f == first).then_some(first)
}

/// The gesture the test changes: (side, action, the functions the model offers for it). Not the hold (it has a noise
/// cycle too), and not a gesture on the voice assistant (the phone's rule).
fn gesture_slot(s: &Snapshot) -> Option<(u8, u8, Vec<u8>)> {
    const ASSISTANT: u8 = 0x03;
    let m = crate::gesture_logic::Model::of(s);
    // Triple, double, single tap: the first rows of `GESTURES`.
    for g in [2, 1, 0] {
        let act = crate::gesture_logic::GESTURES[g].1;
        let mut options: Vec<u8> = m.options(g).iter().map(|a| m.fn_byte(*a)).filter(|f| *f != ASSISTANT).collect();
        options.dedup();
        for side in [1, 2] {
            let Some(now) = gesture_function(s, side, act) else { continue };
            if now != ASSISTANT && options.iter().any(|f| *f != now) { return Some((side, act, options)); }
        }
    }
    None
}

fn int(v: &Value) -> u8 { v.as_u64().unwrap_or(0) as u8 }

/// The steps these buds support. A write step needs a row the pages show, a value the buds reported, and the model's
/// own option list (the phone's `ModelTestActivity.probes`). `restore`: the steps that set saved values back. What the buds
/// show now hides none of them: a test that turned the hearing profile off must still turn it on.
fn probes(s: &Snapshot, restore: bool) -> Vec<Probe> {
    use crate::row_rules as r;
    if let Some((x, _)) = soundcore() {
        let mut out = soundcore_probes(&x);
        if sc::has(&x, "wear") { out.extend(wear_probes(s)); }
        return out;
    }
    let rows = row_rules::of(s);
    let row = |k: &str| restore || rows.contains(k);
    let mut out = vec![];
    out.push(Probe::plain("battery", Kind::Read, "Battery", tr("problem_cat_battery"),
        Box::new(|s| s.battery.iter().any(Option::is_some).then_some(Value::Bool(true)))));
    if row(r::FIRMWARE) {
        out.push(Probe::plain("firmware", Kind::Read, "Firmware", tr("row_firmware_title"),
            Box::new(|s| s.firmware.clone().map(Value::from))));
    }
    if row(r::WEAR) {
        let seen = s.wear.iter().any(Option::is_some);
        out.push(Probe { skip: (!seen).then_some("these earbuds sent none"),
            ..Probe::plain("wearReport", Kind::Read, "Wear report", tr("row_wear_title"), Box::new(|_| Some(Value::Bool(true)))) });
    }
    let other_device = !restore && s.devices.iter().any(|d| d.connected && !d.this_device);
    if row(r::DUAL) && other_device { out.push(Probe::skipped("dual", "Dual connection", tr("dual_title"), "another device is connected")); }
    let mut write = |key: String, english: &'static str, label: String, read: Read, options: Vec<Value>, busy: Option<u8>, write: Write| {
        out.push(Probe { spec: Spec { key, kind: Kind::Write, english }, label, read, write, options, busy,
            reads: None, skip: None, refused_why: |_| None, restarts: false, inner: None });
    };
    let feat = |id: u8| -> Read { Box::new(move |s| s.features.iter().find(|f| f.0 == id).map(|f| Value::from(f.1))) };
    let ints = |r: std::ops::RangeInclusive<i64>| r.map(Value::from).collect::<Vec<_>>();

    let modes: Vec<Value> = s.modes.names().into_iter().map(Value::from).collect();
    if row(r::ANC) && modes.len() > 1 {
        write("anc".into(), "Noise control", tr("anc_section"), Box::new(|s| s.anc.clone().map(Value::from)), modes, None,
            oppo(|_, v| vec![Cmd::Anc(show(v))]));
    }
    let builtins: Vec<u8> = eq_builtins(s.model, s.firmware.as_deref()).into_iter().map(|(id, _)| id).collect();
    if row(r::EQ) && builtins.len() > 1 {
        let ids = builtins.clone();
        write("eq".into(), "Equalizer", tr("row_eq_title"), Box::new(|s| s.eq_current.map(Value::from)),
            builtins.into_iter().map(Value::from).collect(), None,
            // The person's own preset goes back as it is; a built-in one by its id.
            oppo(move |s, v| {
                let id = int(v);
                if ids.contains(&id) { return vec![Cmd::EqBuiltIn(id)]; }
                s.eq_custom.iter().find(|p| p.id == id).cloned().map(Cmd::EqSave).into_iter().collect()
            }));
    }
    if row(r::BASS_WAVE) && (restore || s.bass_on == Some(true)) {
        write("bass".into(), "Bass boost level", tr("eq_basswave"), Box::new(|s| s.bass_level.map(Value::from)), ints(-5..=5), None,
            oppo(|_, v| vec![Cmd::BassLevel(v.as_i64().unwrap_or(0) as i8, 0)]));
    }
    if row(r::GAME) {
        write("game".into(), "Low latency", tr("row_game_title"), Box::new(|s| s.low_latency.map(|b| Value::from(b as u8))),
            ints(0..=1), Some(home_logic_game_id(s)), oppo(|_, v| vec![Cmd::LowLatency(int(v) == 1)]));
    }
    // Dual connection off drops another connected device, and the restore does not bring it back.
    if row(r::DUAL) && !other_device {
        write("dual".into(), "Dual connection", tr("dual_title"), feat(FEATURE_DUAL), ints(0..=1), Some(FEATURE_DUAL),
            oppo(|_, v| vec![Cmd::Dual(int(v) == 1)]));
    }
    if row(r::ALERT_VOLUME) {
        write("alert".into(), "Alert sound volume", tr("row_alert_title"), Box::new(|s| s.alert_volume.map(Value::from)), ints(1..=10), None,
            oppo(|_, v| vec![Cmd::AlertVolume(int(v))]));
    }
    if row(r::TAP_LEVEL) {
        write("tap".into(), "Tap sensitivity", tr("tap_level_title"), Box::new(|s| s.tap_level.map(|t| Value::from(t.0))), ints(1..=5), None,
            oppo(|_, v| vec![Cmd::TapLevel(int(v))]));
    }
    if row(r::GAME_SOUND_TYPE) {
        // The types the Earbud settings page offers: Off and the named ones the buds list.
        let mut types: Vec<u8> = vec![0];
        for t in s.game_sound.as_ref().map(|g| g.1.clone()).unwrap_or_default() { if !types.contains(&t) { types.push(t); } }
        types.retain(|t| matches!(t, 0 | 1 | 3));
        write("gameSoundType".into(), "Game sound type", tr("game_sound_type_title"), Box::new(|s| s.game_sound.as_ref().map(|g| Value::from(g.0))),
            types.into_iter().map(Value::from).collect(), None, oppo(|_, v| vec![Cmd::GameSoundType(int(v))]));
    }
    if row(r::HEAD_GESTURE_TYPE) {
        write("headMotionType".into(), "Head gesture type", tr("head_motion_type_title"), Box::new(|s| s.head_motion.map(Value::from)),
            ints(0..=1), None, oppo(|_, v| vec![Cmd::HeadMotion(int(v))]));
    }
    for &(id, key, english, title) in SWITCHES {
        let listed = s.features.iter().any(|f| f.0 == id);
        if !(listed || restore) || !row(key) { continue; }
        write(switch_key(id), english, tr(title), feat(id), ints(0..=1), Some(id),
            oppo(move |s, v| crate::home_logic::feature_cmds(s, id, int(v) == 1)));
    }
    if let Some(p) = out.iter_mut().find(|p| p.spec.key == "anc") { p.refused_why = no_ear; }
    let gesture = |side: u8, act: u8, options: Vec<Value>| Probe {
        write: oppo(move |_, v| vec![Cmd::Gesture(side, act, int(v))]), options, reads: Some(|s| s.keyfn_reads),
        ..Probe::plain(&format!("gesture_{side}_{act}"), Kind::Write, "Gestures", tr("gesture_title"),
            Box::new(move |s| gesture_function(s, side, act).map(Value::from)))
    };
    if restore {
        // The slot the test changed, not the one it would pick now.
        out.extend(pending_restore().keys().filter_map(|k| {
            let (side, act) = k.strip_prefix("gesture_")?.split_once('_')?;
            Some(gesture(side.parse().ok()?, act.parse().ok()?, vec![]))
        }));
    } else if row(r::CONTROLS) {
        out.push(match gesture_slot(s) {
            Some((side, act, options)) => gesture(side, act, options.into_iter().map(Value::from).collect()),
            None => Probe::skipped("gesture_none", "Gestures", tr("gesture_title"), "no gesture to change"),
        });
    }
    let feature = |key: &str, english: &'static str, label: String, id: u8| Probe {
        write: oppo(move |s, v| crate::home_logic::feature_cmds(s, id, int(v) == 1)),
        options: vec![0.into(), 1.into()], busy: Some(id),
        ..Probe::plain(key, Kind::Write, english, label, Box::new(move |s| s.features.iter().find(|f| f.0 == id).map(|f| Value::from(f.1))))
    };
    if row(r::GOLDEN) {
        // On needs a profile on the buds: with it off and none on this computer, there is nothing to turn on.
        let on = s.features.contains(&(FEATURE_HEARING, 1));
        out.push(if !restore && !on && crate::hearing_logic::records().is_empty() {
            Probe::skipped("golden", "Hearing profile", tr("row_golden_title"), "no hearing profile")
        } else {
            Probe { refused_why: if on { |_| None } else { |_| Some("no hearing profile on the earbuds") },
                ..feature("golden", "Hearing profile", tr("row_golden_title"), FEATURE_HEARING) }
        });
    }
    // 3D audio and high-quality audio exclude each other on most models: then the step of the one that is on turns it off, the
    // other one runs inside it, and the first one comes back.
    let exclusive = !restore && crate::home_logic::exclusive(s);
    let (hires_on, spatial_on) = (s.features.contains(&(FEATURE_HIRES, 1)), crate::home_logic::spatial_on(s));
    let spatial = || if crate::home_logic::spatial_by_type(s) {
        Probe {
            write: oppo(|s, v| crate::home_logic::spatial_cmds(s, int(v))),
            options: (0..=if crate::home_logic::head_tracking(s) { 2 } else { 1 }).map(Value::from).collect(),
            ..Probe::plain("spatial", Kind::Write, "3D audio", tr("row_spatial_title"), Box::new(|s| s.spatial_type.map(Value::from)))
        }
    } else { feature("spatial", "3D audio", tr("row_spatial_title"), FEATURE_SPATIAL) };
    let hires = || Probe { restarts: true, ..feature("hires", "High-quality audio", tr("row_hires_title"), FEATURE_HIRES) };
    let hires_why = if crate::home_logic::codec_picker(s) { Some("it follows the codec picker") }
        // Buds with a codec list take the switch only while the computer plays LDAC or LHDC.
        else if !restore && crate::home_logic::hires_locked(s) { Some("the computer plays no LDAC or LHDC") } else { None };
    let test_hires = row(r::HIRES) && hires_why.is_none();
    if let Some(w) = hires_why.filter(|_| row(r::HIRES)) { out.push(Probe::skipped("hires", "High-quality audio", tr("row_hires_title"), w)); }
    if row(r::SPATIAL) && test_hires && exclusive && hires_on { out.push(Probe { inner: Some(Box::new(spatial())), ..hires() }); }
    else if row(r::SPATIAL) && test_hires && exclusive && spatial_on { out.push(Probe { inner: Some(Box::new(hires())), ..spatial() }); }
    else {
        if row(r::SPATIAL) { out.push(if exclusive && hires_on { Probe::skipped("spatial", "3D audio", tr("row_spatial_title"), "high-quality audio is on") } else { spatial() }); }
        if test_hires { out.push(hires()); }
    }
    if row(r::WEAR) { out.extend(wear_probes(s)); }
    if row(r::FIND) { out.push(Probe::plain("find", Kind::Person, "Find my earbuds", tr("row_find_title"), Box::new(|_| None))); }
    out
}

/// The person moves the buds, and the wear report shows it. Skipped for buds that sent no wear report of both sides.
fn wear_probes(s: &Snapshot) -> Vec<Probe> {
    let skip = (s.wear[0].is_none() || s.wear[1].is_none()).then_some("no wear report of both earbuds");
    [("wear_in", "Both buds in the ears"), ("wear_out", "One bud out"), ("case", "A bud in the case")]
        .map(|(key, english)| Probe { skip, ..Probe::plain(key, Kind::Person, english, tr("row_wear_title"), Box::new(|_| None)) }).into()
}

/// The steps of Soundcore buds. The driver's copy takes a write at once, so each write asks the buds for their state after it.
fn soundcore_probes(x: &Value) -> Vec<Probe> {
    let mut out = vec![Probe::plain("battery", Kind::Read, "Battery", tr("problem_cat_battery"),
        Box::new(|s| s.battery.iter().any(Option::is_some).then_some(Value::Bool(true))))];
    for st in sc::steps(x, tr) {
        let (key, options) = match st.options {
            Err(why) => { out.push(Probe::skipped(&st.key, st.english, st.title, why)); continue }
            Ok(o) => (st.key, o),
        };
        let (k1, k2) = (key.clone(), key.clone());
        out.push(Probe {
            options, reads: Some(|_| soundcore().map_or(0, |x| x.1 as u32)),
            write: Box::new(move |_, v| {
                // The buds need a moment to take a write, and can still report the old value after it: read until they
                // report the new one (reports 416, 430).
                let (k, want, reads) = (k2.clone(), v.clone(), soundcore().map_or(0, |x| x.1));
                let until = Instant::now() + CONFIRM;
                after(Duration::from_millis(400), move || {
                    while Instant::now() < until && !soundcore().is_some_and(|x| x.1 > reads && sc::read(&x.0, &k).as_ref() == Some(&want)) {
                        link(|l| l.send_cmd(Ui::Json(json!({ "c": "scRead" }))));
                        std::thread::sleep(SOUNDCORE_AGAIN);
                    }
                });
                vec![Ui::Json(sc::write(&k2, v))]
            }),
            ..Probe::plain(&key, Kind::Write, st.english, st.title, Box::new(move |_| soundcore().and_then(|x| sc::read(&x.0, &k1))))
        });
    }
    out
}

fn home_logic_game_id(s: &Snapshot) -> u8 { crate::home_logic::game_id(s) }

/// The count of the buds' refusals of this step's setting: a new one during a write means the buds refused it.
fn refusals(s: &Snapshot, p: &Probe) -> u64 {
    match p.busy {
        // High-quality audio restarts the buds: the engine gives up before the link is back, which is no refusal.
        Some(k) => s.notice.as_ref().filter(|n| n.key == k && !(p.restarts && matches!(n.kind, ToastKind::NoAnswer | ToastKind::NotChanged)))
            .map_or(0, |n| u64::from(n.seq) + 1),
        None => u64::from(s.write_naks),
    }
}

/// The step on the page: number, name, times.
struct Live {
    index: usize,
    count: usize,
    name: String,
    step_at: Instant,
    started: Instant,
    restoring: bool,
    /// A step with the person: what to do, and the labels of its button and of the second one (Skip).
    ask: Option<[String; 3]>,
}

impl Live {
    fn restoring() -> Self {
        Live { index: 0, count: 0, name: String::new(), step_at: Instant::now(), started: Instant::now(), restoring: true, ask: None }
    }

    fn json(&self) -> Value {
        if self.restoring || self.count == 0 { return json!({ "title": tr("test_restoring"), "time": "" }); }
        let title = tr("test_step_of").replace("%1$d", &(self.index + 1).to_string()).replace("%2$d", &self.count.to_string()).replace("%3$s", &self.name);
        let time = tr("test_times").replace("%1$s", &clock(self.step_at.elapsed().as_millis())).replace("%2$s", &clock(self.started.elapsed().as_millis()));
        json!({ "title": title, "time": time, "ask": self.ask })
    }
}

/// Why a run ended before its last step.
enum Abort { Stop, LinkLost }

fn abort(s: &Snapshot) -> Option<Abort> {
    if test(|t| t.stop) { return Some(Abort::Stop); }
    (s.status != Status::On).then_some(Abort::LinkLost)
}

/// Waits a tick, with the page's timer every [PAINT].
fn tick(last_paint: &mut Instant) {
    std::thread::sleep(TICK);
    if last_paint.elapsed() >= PAINT { *last_paint = Instant::now(); changed(); }
}

/// Sends one value and waits for it.
fn write_once(p: &Probe, value: &Value, before: Option<&Value>) -> Result<(Outcome, Option<Value>), Abort> {
    let s = snapshot();
    let refused0 = refusals(&s, p);
    crate::session::log("NOTE", Vec::new(), Some(format!("MODEL TEST: auto {} set {} (was {})", p.spec.key, show(value), before.map_or("-".into(), show))));
    link(|l| for c in (p.write)(&s, value) { l.send_cmd(c); });
    let until = Instant::now() + if p.restarts { RESTART_CONFIRM } else { CONFIRM };
    let reads0 = p.reads.map(|f| f(&s));
    let mut paint = Instant::now();
    loop {
        tick(&mut paint);
        let s = snapshot();
        let linked = s.status == Status::On;
        // High-quality audio restarts the buds: that step waits for the link to come back.
        if let Some(a) = abort(&s).filter(|a| !(p.restarts && matches!(a, Abort::LinkLost))) { return Err(a); }
        let v = (p.read)(&s);
        let reported = p.reads.is_none_or(|f| Some(f(&s)) != reads0);
        let late = Instant::now() >= until;
        let refused = refusals(&s, p) > refused0 || (late && p.reads.is_some() && reported && v.as_ref() == before);
        // The value can show before the sync engine ends the write (a read-confirmed key), and the engine drops a
        // write to a busy key: the next write waits for the end.
        let settled = p.busy.is_none_or(|k| !s.busy.contains(&k));
        if (v.as_ref() == Some(value) && settled && reported && linked) || refused || late {
            if !linked { return Err(Abort::LinkLost); }
            // A value the buds did not report is only the core's own copy: it does not count.
            let o = outcome(value, before, v.as_ref().filter(|_| reported), refused && v.as_ref() != Some(value));
            return Ok((o, v));
        }
    }
}

/// Shows what the person has to do.
fn ask(prompt: &str, yes: &str, no: &str) {
    test(|t| { t.answer = None; if let Some(l) = t.live.as_mut() { l.ask = Some([tr(prompt), tr(yes), tr(no)]); } });
    changed();
}

/// Waits for the person's click, or until `done`: then None.
fn answer(done: impl Fn(&Snapshot) -> bool) -> Result<Option<bool>, Abort> {
    let mut paint = Instant::now();
    loop {
        let s = snapshot();
        if let Some(a) = abort(&s) { return Err(a); }
        if done(&s) { return Ok(None); }
        if let Some(yes) = test(|t| t.answer.take()) { return Ok(Some(yes)); }
        tick(&mut paint);
    }
}

/// A step with the person.
fn person_step(key: &str) -> Result<Res, Abort> {
    let skipped = || Ok(Res::new(SKIPPED_S, "skipped by the person"));
    if key != "find" {
        ask(match key { "wear_in" => "test_put_both", "wear_out" => "test_take_one", _ => "test_put_case" }, "test_broken", "test_skip");
        return match answer(|s| moved(key, &s.wear))? {
            None => Ok(Res::new(WORKS_S, "")),
            // The bud moved, and no report came.
            Some(true) => Ok(Res::new(BROKEN_S, "no value")),
            Some(false) => skipped(),
        };
    }
    let ear = |s: &Snapshot| in_ear(s.wear[0]) || in_ear(s.wear[1]);
    loop {
        ask("test_take_both", "find_play", "test_skip");
        if answer(|_| false)? == Some(false) { return skipped(); }
        // The tone is loud: not with a bud in an ear.
        if !ear(&snapshot()) { break; }
        crate::popup::toast(tr("test_take_both"));
    }
    if play_tone(ear)?.is_some_and(|status| status != 0) { return Ok(Res::new(BROKEN_S, "change: refused")); }
    ask("test_heard", "test_works", "test_broken");
    Ok(if answer(|_| false)? == Some(true) { Res::new(WORKS_S, "") } else { Res::new(BROKEN_S, NOT_HEARD) })
}

/// Plays the buds' locator tone for [TONE] and gives their answer to its start. The stop always goes out.
fn play_tone(ear: impl Fn(&Snapshot) -> bool) -> Result<Option<u8>, Abort> {
    let count = snapshot().find_ack.1;
    let mut status = None;
    let mut cut = None;
    let mut paint = Instant::now();
    link(|l| l.send_cmd(Cmd::Find(true)));
    let started = Instant::now();
    // A bud that goes into an ear stops the tone at once.
    while started.elapsed() < TONE && cut.is_none() && !ear(&snapshot()) {
        tick(&mut paint);
        let s = snapshot();
        // The first answer is the one to the start.
        if status.is_none() && s.find_ack.1 != count { status = Some(s.find_ack.0); }
        cut = abort(&s);
    }
    link(|l| l.send_cmd(Cmd::Find(false)));
    match cut { Some(a) => Err(a), None => Ok(status) }
}

/// One step: its result, or why the run stops.
fn run_step(p: &Probe, model: &str, snap: &BTreeMap<String, Value>, inside: &mut Vec<Entry>) -> Result<Res, Abort> {
    if let Some(why) = p.skip { return Ok(Res::new(SKIPPED_S, why)); }
    match p.spec.kind {
        Kind::Read => Ok(read_result((p.read)(&snapshot()).is_some())),
        Kind::Person => person_step(&p.spec.key),
        Kind::Write => {
            let Some(original) = snap.get(&p.spec.key) else { return Ok(Res::new(SKIPPED_S, "no value read")) };
            // An earlier step can have changed it: 3D audio on turns high-quality audio off on some firmware (report 417).
            let start = if p.inner.is_none() { (p.read)(&snapshot()) } else { None }.unwrap_or_else(|| original.clone());
            let Some(value) = pick(&p.options, Some(&start)) else { return Ok(Res::new(SKIPPED_S, "one option only")) };
            keep_original(model, &p.spec.key, original);
            let (change, now) = write_once(p, &value, Some(&start))?;
            // Refused: the first value never left the buds. After no answer a write can still land: the restore writes it again.
            if change.why == "refused" && now.as_ref() == Some(original) { original_back(model, &p.spec.key); }
            if let Some(why) = (p.refused_why)(&snapshot()).filter(|_| change.why == "refused") { return Ok(Res::new(SKIPPED_S, why)); }
            // The first value goes back even after a failed change: a wrong value can have stuck. Nothing to do when it is there.
            if now.as_ref() == Some(original) {
                if change.ok { original_back(model, &p.spec.key); }
                return Ok(result(&change, Some(&Outcome { ok: true, why: String::new() })));
            }
            // After a restart the link still reads the buds' state: the next write waits for its end.
            std::thread::sleep(if p.restarts { HANDSHAKE } else { STEP_GAP });
            if let Some(q) = &p.inner {
                let step_at = Instant::now();
                let res = if change.ok { run_step(q, model, snap, inside)? } else { Res::new(SKIPPED_S, "the other setting did not turn off") };
                crate::session::log("NOTE", Vec::new(), Some(format!("MODEL TEST: auto {} {} {}", q.spec.key, res.result, res.why).trim_end().to_string()));
                inside.push(Entry { key: q.spec.key.clone(), english: q.spec.english, label: q.label.clone(), res, ms: step_at.elapsed().as_millis() });
                std::thread::sleep(if q.restarts { HANDSHAKE } else { STEP_GAP });
            }
            let (restore, _) = write_once(p, original, now.as_ref())?;
            if restore.ok { original_back(model, &p.spec.key); }
            Ok(result(&change, Some(&restore)))
        }
    }
}

/// After this many restores that did not confirm, the values go: they must not undo the person's later changes forever.
const UNDO_TRIES: u64 = 5;

/// The settings a test changed and the buds have not confirmed back yet, by model (`settings.json` "test_undo"):
/// `{"<model>": {"values": {..}, "tries": n}}`.
fn undo() -> serde_json::Map<String, Value> { crate::load_settings()["test_undo"].as_object().cloned().unwrap_or_default() }

/// The values to set back for the current model; empty when no test left any.
fn pending_restore() -> BTreeMap<String, Value> {
    model_id(&snapshot()).and_then(|m| undo().get(&m)?["values"].as_object().cloned()).into_iter().flatten().collect()
}

/// Changes the saved values and the tries of `model`; no values left removes the entry.
fn edit_undo(model: &str, change: impl FnOnce(&mut serde_json::Map<String, Value>, &mut u64)) {
    let mut all = undo();
    let old = all.remove(model).unwrap_or_default();
    let mut values = old["values"].as_object().cloned().unwrap_or_default();
    let mut tries = old["tries"].as_u64().unwrap_or(0);
    change(&mut values, &mut tries);
    if !values.is_empty() { all.insert(model.into(), json!({ "values": values, "tries": tries })); }
    let pending = !all.is_empty();
    crate::save_setting("test_undo", all.into());
    test(|t| t.pending = pending);
}

/// Before the test changes `key`: keeps its first value. A value still waiting from an earlier test is the person's own
/// and stays.
fn keep_original(model: &str, key: &str, value: &Value) {
    edit_undo(model, |v, tries| { v.entry(key).or_insert_with(|| value.clone()); *tries = 0; });
}

/// The buds have the first value of `key` again.
fn original_back(model: &str, key: &str) { edit_undo(model, |v, _| { v.remove(key); }); }

/// The automatic test: the snapshot, each step, then the restore.
fn run_auto() {
    let s = snapshot();
    let all = probes(&s, false);
    let read: BTreeMap<String, Value> = all.iter().flat_map(Probe::each).filter(|p| p.spec.kind == Kind::Write)
        .filter_map(|p| (p.read)(&s).map(|v| (p.spec.key.clone(), v))).collect();
    // A test cut off before its restore left the person's own values: they win over the values read now.
    let mut snap = read.clone();
    for (k, v) in pending_restore() { if read.contains_key(&k) { snap.insert(k, v); } }
    crate::session::log("NOTE", Vec::new(), Some(format!("MODEL TEST: snapshot {}",
        snap.iter().map(|(k, v)| format!("{k}={}", show(v))).collect::<Vec<_>>().join(", "))));
    let model = model_id(&s).unwrap_or_default();
    let order: Vec<&Probe> = plan(all.iter().map(|p| p.spec.clone()).collect()).iter()
        .filter_map(|sp| all.iter().find(|p| p.spec.key == sp.key)).collect();
    let started = Instant::now();
    let mut entries: Vec<Entry> = vec![];
    let mut cut: Option<Abort> = None;
    for (i, p) in order.iter().enumerate() {
        let step_at = Instant::now();
        test(|t| t.live = Some(Live { index: i, count: order.len(), name: p.label.clone(),
            step_at, started, restoring: false, ask: None }));
        changed();
        let mut inside = vec![];
        let done = run_step(p, &model, &snap, &mut inside);
        entries.append(&mut inside);
        match done {
            Ok(res) => {
                crate::session::log("NOTE", Vec::new(), Some(format!("MODEL TEST: auto {} {}{}", p.spec.key, res.result,
                    if res.why.is_empty() { String::new() } else { format!(" ({})", res.why) })));
                // Its setting did not go off, so the step inside it had no chance.
                if let Some(q) = p.inner.as_ref().filter(|q| !entries.iter().any(|e| e.key == q.spec.key)) {
                    entries.push(Entry { key: q.spec.key.clone(), english: q.spec.english, label: q.label.clone(),
                        res: Res::new(SKIPPED_S, "the other setting did not turn off"), ms: 0 });
                }
                entries.push(Entry { key: p.spec.key.clone(), english: p.spec.english, label: p.label.clone(), res, ms: step_at.elapsed().as_millis() });
                test(|t| if let Some(st) = t.state.as_mut() { st.auto = entries.clone(); });
                changed();
                std::thread::sleep(STEP_GAP);
            }
            Err(a) => {
                let why = match a { Abort::Stop => "stopped", Abort::LinkLost => "link lost" };
                for q in order[i..].iter().flat_map(|p| p.each()) {
                    if entries.iter().any(|e| e.key == q.spec.key) { continue; }
                    entries.push(Entry { key: q.spec.key.clone(), english: q.spec.english, label: q.label.clone(), res: Res::new(SKIPPED_S, why), ms: 0 });
                }
                cut = Some(a);
                break;
            }
        }
    }
    if matches!(cut, Some(Abort::LinkLost)) {
        // The restore waits for the link ([apply]), when a setting is left to restore.
        let res = if undo().contains_key(&model) { Res::new(BROKEN_S, "link lost, waits for the link") } else { Res::new(WORKS_S, "") };
        save_results(entries, res, vec![]);
        test(|t| { t.live = None; t.status = tr("test_link_lost"); });
        changed();
        return;
    }
    restore_all(&model, entries);
}

/// A test cut off earlier: its saved values go back, with the steps these buds have now.
fn resume_restore() {
    if pending_restore().is_empty() { test(|t| t.live = None); changed(); return; }
    // The rows, and with them the steps, come from the status reply: wait for it.
    let until = Instant::now() + CONFIRM;
    let mut paint = Instant::now();
    let s = loop {
        let s = snapshot();
        if s.status != Status::On { test(|t| t.live = None); changed(); return; }
        if s.features_read || soundcore().is_some() || Instant::now() >= until { break s; }
        tick(&mut paint);
    };
    let done = test(|t| t.state.as_ref().map(|st| st.auto.clone()).unwrap_or_default());
    restore_all(&model_id(&s).unwrap_or_default(), done);
}

/// Writes each saved value, one at a time, and waits for each to confirm. The value now does not count: a write of the test
/// can still be on its way.
fn restore_all(model: &str, entries: Vec<Entry>) {
    test(|t| { t.live = Some(Live::restoring()); t.stop = false; });
    changed();
    let (saved, all) = (pending_restore(), probes(&snapshot(), true));
    edit_undo(model, |v, tries| { *tries += 1; if *tries > UNDO_TRIES { v.clear(); } });
    let writes: Vec<&Probe> = all.iter().flat_map(Probe::each).filter(|p| p.spec.kind == Kind::Write && p.skip.is_none()).collect();
    let mut restored = vec![];
    let mut failed = vec![];
    for key in restore_order(&saved) {
        // A setting with no step on these buds now is not restored: its saved value stays for the next link.
        let Some(p) = writes.iter().find(|p| p.spec.key == key) else { failed.push(key.clone()); continue };
        let want = &saved[&key];
        let mut reads0 = None;
        let mut sent = false;
        let until = Instant::now() + if p.restarts { RESTART_CONFIRM } else { CONFIRM };
        let mut paint = Instant::now();
        loop {
            let s = snapshot();
            let linked = s.status == Status::On;
            let late = Instant::now() >= until;
            // A lost link ends the restore: nothing goes to a dead link, and the next link restores. High-quality audio
            // restarts the buds: that one waits for the link.
            if !linked && (!p.restarts || late) {
                crate::session::log("NOTE", Vec::new(), Some("MODEL TEST: restore cut off, the link is lost".into()));
                save_results(entries, Res::new(BROKEN_S, "link lost, waits for the link"), vec![]);
                test(|t| t.live = None);
                changed();
                return;
            }
            // The sync engine drops a write to a setting it still writes.
            let settled = linked && s.busy.is_empty();
            if !sent && settled {
                crate::session::log("NOTE", Vec::new(), Some(format!("MODEL TEST: restore {key} to {}", show(want))));
                reads0 = p.reads.map(|f| f(&s));
                link(|l| for c in (p.write)(&s, want) { l.send_cmd(c); });
                sent = true;
            } else if sent && settled && (p.read)(&s).as_ref() == Some(want) && p.reads.is_none_or(|f| Some(f(&s)) != reads0) {
                original_back(model, &key);
                restored.push(key.clone());
                if p.restarts { std::thread::sleep(HANDSHAKE); }
                break;
            } else if late { failed.push(key.clone()); break; }
            tick(&mut paint);
        }
    }
    let res = if failed.is_empty() { Res::new(WORKS_S, "") } else { Res::new(BROKEN_S, &format!("not confirmed: {}", failed.join(" "))) };
    crate::session::log("NOTE", Vec::new(), Some(format!("MODEL TEST: restore {} {} {}", res.result, restored.join(" "), res.why).trim_end().to_string()));
    restored.extend(failed);
    save_results(entries, res, restored);
    test(|t| t.live = None);
    changed();
}

/// The results into the test's state; each feature without a mark of the person gets the result's mark, or
/// [SKIP] when no step tested it.
fn save_results(entries: Vec<Entry>, restore: Res, restored: Vec<String>) {
    let keys: Vec<&'static str> = shown(&Buds::of(&snapshot())).iter().map(|f| f.0).collect();
    test(|t| {
        let Some(st) = t.state.as_mut() else { return };
        let results: Vec<(String, Res)> = entries.iter().map(|e| (e.key.clone(), e.res.clone())).collect();
        for k in keys {
            if st.marks.get(k).is_some_and(|m| *m != 0) { continue; }
            let (mark, why) = mark_from(k, &results).unwrap_or((SKIP, String::new()));
            st.marks.insert(k, mark);
            if mark == BROKEN { st.notes.insert(k, why); }
        }
        st.auto = entries;
        st.restore = Some(restore);
        st.restored = restored;
    });
}

/// A result in the person's language; a broken one says why.
fn result_text(r: &Res) -> String {
    match r.result {
        WORKS_S => tr("test_works"),
        BROKEN_S if r.why == NOT_HEARD => tr("test_broken"),
        BROKEN_S => format!("{}: {}", tr("test_broken"), why_text(&r.why)),
        _ => tr("test_skipped"),
    }
}

/// The reason of an automatic result in the person's language. A note the person wrote stays as it is.
fn why_text(why: &str) -> String {
    if why.starts_with("restore:") { tr("test_why_not_restored") }
    else if why == "change: refused" { tr("test_why_refused") }
    else if why.starts_with("change: read back") { tr("test_why_wrong") }
    else if why.starts_with("change: no confirmed reply") || why == "no value" { tr("test_why_no_reply") }
    else if why.starts_with("link lost") { tr("test_link_lost") }
    else { why.to_string() }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec(k: &str, kind: Kind) -> Spec { Spec { key: k.into(), kind, english: "" } }

    #[test]
    fn the_buds_restart_after_the_other_settings_and_the_person_comes_last() {
        let p = plan(vec![spec("case", Kind::Person), spec("find", Kind::Person), spec("wear_out", Kind::Person), spec("wear_in", Kind::Person),
            spec("hires", Kind::Write), spec("sw_09", Kind::Write), spec("gesture_1_3", Kind::Write),
            spec("anc", Kind::Write), spec("battery", Kind::Read), spec("golden", Kind::Write)]);
        let keys: Vec<&str> = p.iter().map(|s| s.key.as_str()).collect();
        assert_eq!(keys, ["battery", "anc", "gesture_1_3", "golden", "sw_09", "hires", "wear_in", "wear_out", "find", "case"]);
    }

    #[test]
    fn the_wear_report_ends_a_step_that_moves_the_buds() {
        assert!(moved("wear_in", &[Some(3), Some(7), None]));
        assert!(!moved("wear_in", &[Some(3), Some(1), None]));
        assert!(moved("wear_out", &[Some(3), Some(1), None]));
        assert!(!moved("wear_out", &[Some(3), None, None]));
        assert!(moved("case", &[Some(4), Some(3), None]));
    }

    #[test]
    fn a_step_with_the_person_marks_works() {
        assert_eq!(mark_from("find", &[("find".to_string(), Res::new(WORKS_S, ""))]), Some((WORKS, String::new())));
        assert_eq!(mark_from("find", &[("find".to_string(), Res::new(BROKEN_S, NOT_HEARD))]).map(|m| m.0), Some(BROKEN));
    }

    #[test]
    fn a_gesture_counts_only_when_all_its_slots_agree() {
        let s = |k: Vec<[u8; 4]>| Snapshot { keyfn: Some(k), ..Default::default() };
        assert_eq!(gesture_function(&s(vec![[1, 1, 2, 5], [1, 6, 2, 0x1D]]), 1, 2), Some(5));
        assert_eq!(gesture_function(&s(vec![[1, 2, 5, 7], [1, 3, 5, 0]]), 1, 5), None);
        assert_eq!(gesture_function(&s(vec![[1, 1, 2, 5]]), 2, 2), None);
    }

    #[test]
    fn the_new_value_comes_from_the_options_and_differs() {
        let v = |x: i64| Value::from(x);
        assert_eq!(pick(&[json!("Off"), json!("Transparency")], Some(&json!("Transparency"))), Some(json!("Off")));
        assert_eq!(pick(&[v(0), v(1)], Some(&v(0))), Some(v(1)));
        assert_eq!(pick(&[v(0), v(1), v(2)], Some(&v(100))), Some(v(0)));
        assert_eq!(pick(&[v(0), v(1)], None), None);
        assert_eq!(pick(&[v(0)], Some(&v(0))), None);
    }

    #[test]
    fn an_outcome_says_why_a_write_failed() {
        let v = |x: i64| Value::from(x);
        assert!(outcome(&v(1), Some(&v(0)), Some(&v(1)), false).ok);
        assert_eq!(outcome(&v(1), Some(&v(0)), Some(&v(0)), true).why, "refused");
        assert_eq!(outcome(&json!("ANC-Medium"), Some(&json!("Off")), Some(&json!("Off")), true).why, "refused");
        assert_eq!(outcome(&v(1), Some(&v(0)), Some(&v(2)), false).why, "read back 2, wanted 1");
        assert_eq!(outcome(&v(1), Some(&v(0)), Some(&v(0)), false).why, "no confirmed reply in 10 s");
        assert_eq!(outcome(&json!("ANC-Deep"), Some(&json!("Off")), Some(&json!("Transparency")), false).why,
            "read back Transparency, wanted ANC-Deep");
    }

    #[test]
    fn a_write_works_only_when_the_change_and_the_restore_confirm() {
        let ok = Outcome { ok: true, why: String::new() };
        let bad = |w: &str| Outcome { ok: false, why: w.into() };
        assert_eq!(result(&ok, Some(&ok)), Res::new(WORKS_S, ""));
        assert_eq!(result(&bad("refused"), Some(&ok)), Res::new(BROKEN_S, "change: refused"));
        assert_eq!(result(&ok, Some(&bad("x"))), Res::new(BROKEN_S, "restore: x"));
        assert_eq!(result(&ok, None), Res::new(BROKEN_S, "restore: not sent"));
        assert_eq!(read_result(false), Res::new(BROKEN_S, "no value"));
    }

    #[test]
    fn high_quality_audio_goes_back_first_when_off_and_last_when_on() {
        let saved = |hires: i64| BTreeMap::from([("anc".to_string(), json!("Off")), ("hires".to_string(), json!(hires)), ("spatial".to_string(), json!(1 - hires))]);
        assert_eq!(restore_order(&saved(0)), ["hires", "anc", "spatial"]);
        assert_eq!(restore_order(&saved(1)), ["anc", "spatial", "hires"]);
    }

    #[test]
    fn an_automatic_result_never_says_works() {
        let r = vec![
            ("anc".to_string(), Res::new(WORKS_S, "")), ("eq".to_string(), Res::new(BROKEN_S, "change: refused")),
            ("sw_04".to_string(), Res::new(WORKS_S, "")), ("game".to_string(), Res::new(SKIPPED_S, "one option only")),
            ("gesture_2_3".to_string(), Res::new(WORKS_S, "")),
        ];
        assert_eq!(mark_from("anc", &r), Some((SETTING, String::new())));
        assert_eq!(mark_from("eq", &r), Some((BROKEN, "change: refused".into())));
        assert_eq!(mark_from("wear", &r), Some((SETTING, String::new())));
        assert_eq!(mark_from("gestures", &r), Some((SETTING, String::new())));
        assert_eq!(mark_from("game", &r), None);
        assert_eq!(mark_from("find", &r), None);
    }

    #[test]
    fn the_auto_object_and_the_json_line() {
        let a = auto_json(&[("anc".into(), Res::new(WORKS_S, "")), ("eq".into(), Res::new(BROKEN_S, "change: refused"))],
            &Res::new(WORKS_S, ""), &["eq".into()]);
        assert_eq!(a["anc"]["result"], "works");
        assert_eq!(a["eq"]["why"], "change: refused");
        assert_eq!(a["restore"]["restored"][0], "eq");
        let line = |auto: Option<Value>| {
            let l = json_line_from("065414", "OnePlus Buds 4", "1", None, &[], &["anc"], &BTreeSet::from(["anc"]), &HashMap::new(), &BTreeSet::new(), auto);
            serde_json::from_str::<Value>(l.strip_prefix(JSON_PREFIX).unwrap()).unwrap()
        };
        assert!(line(None).get("auto").is_none());
        assert_eq!(line(Some(a))["auto"]["anc"]["result"], "works");
    }

    #[test]
    fn the_description_line_names_each_step() {
        let e = |k: &str, english: &'static str, res: Res| Entry { key: k.into(), english, label: String::new(), res, ms: 0 };
        let line = auto_line(&[e("anc", "Noise control", Res::new(WORKS_S, "")), e("eq", "Equalizer", Res::new(BROKEN_S, "change: refused"))],
            &Res::new(WORKS_S, ""));
        assert_eq!(line, "Automatic test: Noise control works, Equalizer broken (change: refused), restore works");
    }

    #[test]
    fn a_clock_shows_minutes_and_seconds() { assert_eq!(clock(125_000), "2:05"); }
}
