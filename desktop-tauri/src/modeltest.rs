//! Test my earbuds: the phone's `ModelTest`, with the same feature keys and the same report text. Start clears the log
//! and reconnects; the automatic check notes which reads the buds answered; the automatic test (the phone's
//! `ModelTestAuto`) saves the settings, sets and reads back each feature it can, asks the person only to move the buds,
//! and sets the saved settings back; the person marks the rest; Send posts one "Test" report, always with the log.

use crate::session::{Cmd, Snapshot, Status, LOG};
use crate::row_rules;
use crate::tr;
use crate::types::*;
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
    out.extend(shown(s).iter().filter_map(|f| ROW_KEY.iter().find(|(k, _)| *k == f.0).map(|(_, row)| *row)));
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
    Some(match mark { WORKS => "works", BROKEN => "broken", SKIP => "skip", _ => return None })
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

/// The command ids of the RX frames the app did not decode: the phone's `UNATTR RX:` lines. A `0x0204` push stays
/// out, as on the phone: its sub-type is not a command.
fn unknown_rx() -> BTreeSet<u16> {
    LOG.lock().unwrap().iter()
        .filter(|l| l.dir == "RX" && l.human.is_none())
        .map(|l| cmd_of(&l.bytes))
        .filter(|c| *c != EVT_PUSH)
        .collect()
}


fn shown(s: &Snapshot) -> Vec<&'static Feature> { FEATURES.iter().filter(|f| (f.3)(s)).collect() }

fn model_id(s: &Snapshot) -> Option<String> { s.model.and_then(|m| m["id"].as_str()).map(String::from) }

/// The test in progress for one model: kept while the person tries features on other pages.
struct State {
    model: String,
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
    /// Set by Skip (a physical step) and Stop; the runner reads and clears them.
    skip: bool,
    stop: bool,
    /// Settings wait to go back ([pending_restore]); kept here so a state change reads no file.
    pending: bool,
}

fn test<R>(f: impl FnOnce(&mut Test) -> R) -> R {
    static T: OnceLock<Mutex<Test>> = OnceLock::new();
    f(&mut T.get_or_init(|| Mutex::new(Test { phase: Phase::Idle, run: 0, state: None, busy: false, status: String::new(),
        live: None, skip: false, stop: false, pending: !crate::load_settings()["test_restore"].is_null() }))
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

/// Clears the log, drops the link and connects again; [apply] follows the status from there.
fn start(s: &Snapshot) {
    if test(|t| t.phase != Phase::Idle || t.live.is_some()) { return; }
    let run = test(|t| { t.run += 1; t.run });
    LOG.lock().unwrap().clear();
    let name = s.model.and_then(|m| m["name"].as_str()).unwrap_or("unknown model");
    crate::session::log("NOTE", Vec::new(), Some(format!("MODEL TEST: start, {name}")));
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
            after(EXTRA_READS, || { link(|l| { l.send_cmd(Cmd::EarbudReads); l.send_cmd(Cmd::DualReads(false)); }); });
            after(HANDSHAKE, move || { if test(|t| t.run == run && t.phase == Phase::Reading) { finish(); } });
        }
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
    let checks = [s.battery.iter().any(Option::is_some), s.caps.read(), !s.features.is_empty()];
    crate::session::log("NOTE", Vec::new(), Some(format!("MODEL TEST: check battery={} features={} states={}", checks[0], checks[1], checks[2])));
    test(|t| {
        t.state = Some(State { model, checks, marks: HashMap::new(), notes: HashMap::new(), auto: vec![], restore: None, restored: vec![] });
        t.busy = false;
        t.status.clear();
        t.live = Some(Live::restoring());
        t.skip = false;
        t.stop = false;
    });
    changed();
    std::thread::spawn(run_auto);
}

/// Every feature shown has a mark, and every "does not work" has a note.
fn complete(s: &Snapshot, st: &State) -> bool {
    shown(s).iter().all(|f| match st.marks.get(f.0) {
        None | Some(0) => false,
        Some(&BROKEN) => st.notes.get(f.0).is_some_and(|n| !n.is_empty()),
        _ => true,
    })
}

/// Send needs the automatic test ended, every feature marked, and a log with frames from the buds.
fn ready(s: &Snapshot) -> bool {
    test(|t| t.live.is_none() && t.state.as_ref().is_some_and(|st| complete(s, st))) && LOG.lock().unwrap().iter().any(|l| l.dir == "RX")
}

/// [diff] from the state of the test in progress: the ids this app asks ([status_query]), the last status reply,
/// the rows shown, and the marks.
fn diff_state(s: &Snapshot, st: &State) -> Diff {
    let mut asked = status_query(s.model);
    // The count comes first.
    if !asked.is_empty() { asked.remove(0); }
    let reply = (!s.features.is_empty()).then_some(s.features.as_slice());
    diff(&asked, reply, &rows(s), &st.marks)
}

fn json_line(s: &Snapshot, st: &State) -> String {
    let keys: Vec<&'static str> = shown(s).iter().map(|f| f.0).collect();
    let name = s.model.and_then(|m| m["name"].as_str()).unwrap_or("unknown model");
    let id = crate::load_settings()["product_id"].as_str().unwrap_or_default().to_string();
    let auto = st.restore.as_ref().map(|r| auto_json(&st.auto.iter().map(|e| (e.key.clone(), e.res.clone())).collect::<Vec<_>>(), r, &st.restored));
    json_line_from(&id, name, s.firmware.as_deref().unwrap_or(""), s.caps.0.as_deref(), &s.features, &keys, &rows(s), &st.marks, &unknown_rx(), auto)
}

/// The report's description, in English for the developer: the check, the diagnosis, then one line per feature.
fn description(s: &Snapshot, st: &State) -> String {
    let check: Vec<String> = CHECKS.iter().zip(st.checks)
        .map(|((_, _, name), ok)| format!("{name} {}", if ok { "answered" } else { "no answer" })).collect();
    let mut lines = vec![
        format!("Model test ({})", if cfg!(windows) { "Windows" } else if cfg!(target_os = "macos") { "macOS" } else { "Linux" }),
        format!("Automatic check: {}", check.join(", ")),
    ];
    if let Some(r) = &st.restore { lines.push(auto_line(&st.auto, r)); }
    let diagnosis = diff_state(s, st);
    if !diagnosis.empty() { lines.push(format!("Diagnosis: {}", diagnosis.text())); }
    for f in shown(s) {
        lines.push(match st.marks.get(f.0) {
            Some(&WORKS) => format!("{}: works", f.2),
            Some(&BROKEN) => format!("{}: does not work: {}", f.2, st.notes.get(f.0).map_or("", |n| n.as_str())),
            _ => format!("{}: skipped", f.2),
        });
    }
    lines.join("\n")
}

fn draft(s: &Snapshot) -> Option<crate::report::Draft> {
    let model = s.model.and_then(|m| m["name"].as_str())?.to_string();
    let description = test(|t| t.state.as_ref().map(|st| description(s, st)))?;
    Some(crate::report::Draft { model, categories: vec!["Test"], description, log: Some(crate::report::log_text(s)), crash: false })
}

/// The page: the automatic check, the feature rows with their marks, the diagnosis, and what blocks Send.
pub fn json_state(s: &Snapshot) -> Value {
    let id = model_id(s);
    // A state for another model is dropped.
    test(|t| if t.state.as_ref().is_some_and(|st| Some(&st.model) != id.as_ref()) { t.state = None; });
    let ready = ready(s);
    test(|t| {
        let body = t.state.as_ref().map(|st| {
            let d = diff_state(s, st);
            let list = |v: &[u8]| v.iter().map(|id| format!("0x{id:02X}")).collect::<Vec<_>>().join(" ");
            let mut diagnosis = vec![];
            if !d.missing.is_empty() { diagnosis.push(tr("test_diff_missing").replace("%1$s", &list(&d.missing))); }
            if !d.extra.is_empty() { diagnosis.push(tr("test_diff_extra").replace("%1$s", &list(&d.extra))); }
            if !d.hidden.is_empty() {
                let names: Vec<&str> = FEATURES.iter().filter(|f| d.hidden.contains(&f.0)).map(|f| f.2).collect();
                diagnosis.push(tr("test_diff_hidden").replace("%1$s", &names.join(", ")));
            }
            let names: Vec<String> = st.restored.iter().map(|k| st.auto.iter().find(|e| &e.key == k).map_or(k.clone(), |e| e.label.clone())).collect();
            let restore = match &st.restore {
                None => String::new(),
                Some(r) if r.result != WORKS_S => tr("test_restore_failed").replace("%1$s", &why_text(&r.why)),
                Some(_) if names.is_empty() => tr("test_restore_none"),
                Some(_) => tr("test_restored").replace("%1$s", &names.join(", ")),
            };
            json!({
                "auto": st.auto.iter().map(|e| json!({ "title": entry_title(e), "sub": format!("{} · {}", result_text(&e.res), clock(e.ms)) })).collect::<Vec<_>>(),
                "restore": restore,
                "checks": CHECKS.iter().zip(st.checks).map(|((_, label, _), ok)| json!({ "title": tr(label), "sub": tr(if ok { "test_answered" } else { "test_no_answer" }) })).collect::<Vec<_>>(),
                "diagnosis": diagnosis,
                "rows": shown(s).iter().map(|f| {
                    let mark = st.marks.get(f.0).copied().unwrap_or(0);
                    json!({ "title": tr(f.1), "mark": mark, "note": st.notes.get(f.0).map(|n| why_text(n)).unwrap_or_default(),
                        "sub": tr(match mark { WORKS => "test_works", BROKEN => "test_broken", SKIP => "test_skipped", _ => "test_not_marked" }) })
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
    let feature = || shown(s).get(cmd["i"].as_u64().unwrap_or(u64::MAX) as usize).copied();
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
        "test_skip" => test(|t| t.skip = true),
        "test_stop" => test(|t| t.stop = true),
        _ => return None,
    }
    changed();
    Some(vec![])
}

/// What would be sent.
pub fn preview(s: &Snapshot) -> Option<String> { draft(s).map(|d| crate::report::preview(&d)) }

fn send(s: &Snapshot) {
    if !ready(s) { return; }
    // The machine-readable line goes in first, so the log this report sends carries it.
    test(|t| if let Some(st) = t.state.as_ref() { crate::session::log("NOTE", Vec::new(), Some(json_line(s, st))); });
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

/// The time a write has to show its confirmed value.
const CONFIRM: Duration = Duration::from_secs(4);
/// How often a step checks the buds' state.
const TICK: Duration = Duration::from_millis(100);
/// The pause between two steps.
const STEP_GAP: Duration = Duration::from_millis(400);
/// How often the page gets the step's timer while a step waits.
const PAINT: Duration = Duration::from_millis(500);

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind { Physical, Read, Write }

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
/// `ModelTestAuto.SWITCHES`. Not here: power saving and high-quality audio (the buds restart), Personalized ANC (on
/// starts a test), the hearing profile (it needs a result), and the write-only rows (no read back).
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

/// The step order. Both buds go in first: some buds refuse a noise mode with no bud in an ear. The other physical
/// steps come last, so the writes run with the buds in the ears.
const ORDER: &[&str] = &["wear_in", "battery", "firmware", "anc", "eq", "bass", "game", "wind", "spatial", "dual",
    "alert", "tap", "gameSoundType", "headMotionType"];
const TAIL: &[&str] = &["wear_out", "case"];

/// [specs] in step order: the fixed ones, then the switches by key, then the tail.
fn plan(mut specs: Vec<Spec>) -> Vec<Spec> {
    let rank = |k: &str| ORDER.iter().position(|o| *o == k)
        .unwrap_or_else(|| TAIL.iter().position(|o| *o == k).map_or(500, |p| 1000 + p));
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

/// The keys whose value now differs from the snapshot: the final restore writes them again.
fn differs(snapshot: &BTreeMap<String, Value>, now: &HashMap<String, Option<Value>>) -> Vec<String> {
    snapshot.iter().filter(|(k, v)| now.get(*k).and_then(|n| n.as_ref()) != Some(*v)).map(|(k, _)| k.clone()).collect()
}

/// The automatic steps behind each feature key of [FEATURES]. The others (hires, golden, gestures, find) need a
/// person: a restart, a hearing test, a tap, a sound.
const MARK_KEYS: &[(&str, &[&str])] = &[
    ("battery", &["battery"]), ("anc", &["anc"]), ("wind", &["wind"]), ("game", &["game"]), ("spatial", &["spatial"]),
    ("eq", &["eq"]), ("dual", &["dual"]), ("wear", &["wear_in", "wear_out", "sw_04"]),
];

/// The mark an automatic result gives a feature, with the note of a broken one. None: the person marks it.
fn mark_from(feature: &str, results: &[(String, Res)]) -> Option<(i32, String)> {
    let keys = MARK_KEYS.iter().find(|(k, _)| *k == feature)?.1;
    let rs: Vec<&Res> = keys.iter().filter_map(|k| results.iter().find(|(rk, _)| rk == k).map(|(_, r)| r))
        .filter(|r| r.result != SKIPPED_S).collect();
    if rs.is_empty() { return None; }
    Some(match rs.iter().find(|r| r.result == BROKEN_S) { Some(b) => (BROKEN, b.why.clone()), None => (WORKS, String::new()) })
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

/// A physical step is done when the wear report shows it.
fn physical_done(key: &str, wear: &[Option<u8>; 3]) -> bool {
    let (l, r) = (wear[0], wear[1]);
    match key {
        "wear_in" => in_ear(l) && in_ear(r),
        "wear_out" => (in_ear(l) && r.is_some() && !in_ear(r)) || (in_ear(r) && l.is_some() && !in_ear(l)),
        "case" => in_case(l) || in_case(r),
        _ => false,
    }
}

type Read = Box<dyn Fn(&Snapshot) -> Option<Value> + Send + Sync>;
type Write = Box<dyn Fn(&Snapshot, &Value) -> Vec<Cmd> + Send + Sync>;

/// One step on these buds: how to read the value, set it, and the values the model offers. `busy`: the setting key
/// of the buds' refusal notice.
struct Probe { spec: Spec, label: String, prompt: String, read: Read, write: Write, options: Vec<Value>, busy: Option<u8> }

impl Probe {
    fn plain(key: &str, kind: Kind, english: &'static str, label: String, prompt: String, read: Read) -> Self {
        Probe { spec: Spec { key: key.into(), kind, english }, label, prompt, read, write: Box::new(|_, _| vec![]), options: vec![], busy: None }
    }
}

fn int(v: &Value) -> u8 { v.as_u64().unwrap_or(0) as u8 }

/// The steps these buds support. A write step needs a row the pages show, a value the buds reported, and the model's
/// own option list (the phone's `ModelTestActivity.probes`).
fn probes(s: &Snapshot) -> Vec<Probe> {
    use crate::row_rules as r;
    let rows = row_rules::of(s);
    let row = |k: &str| rows.contains(k);
    let mut out = vec![];
    let none = || -> Read { Box::new(|_| None) };
    if row(r::WEAR) {
        out.push(Probe::plain("wear_in", Kind::Physical, "Both buds in the ears", tr("row_wear_title"), tr("test_put_both"), none()));
        out.push(Probe::plain("wear_out", Kind::Physical, "One bud out", tr("row_wear_title"), tr("test_take_one"), none()));
        out.push(Probe::plain("case", Kind::Physical, "A bud in the case", tr("status_case"), tr("test_put_case"), none()));
    }
    out.push(Probe::plain("battery", Kind::Read, "Battery", tr("problem_cat_battery"), String::new(),
        Box::new(|s| s.battery.iter().any(Option::is_some).then_some(Value::Bool(true)))));
    if row(r::FIRMWARE) {
        out.push(Probe::plain("firmware", Kind::Read, "Firmware", tr("row_firmware_title"), String::new(),
            Box::new(|s| s.firmware.clone().map(Value::from))));
    }
    let mut write = |key: String, english: &'static str, label: String, read: Read, options: Vec<Value>, busy: Option<u8>, write: Write| {
        out.push(Probe { spec: Spec { key, kind: Kind::Write, english }, label, prompt: String::new(), read, write, options, busy });
    };
    let feat = |id: u8| -> Read { Box::new(move |s| s.features.iter().find(|f| f.0 == id).map(|f| Value::from(f.1))) };
    let ints = |r: std::ops::RangeInclusive<i64>| r.map(Value::from).collect::<Vec<_>>();

    let modes: Vec<Value> = s.modes.names().into_iter().map(Value::from).collect();
    if row(r::ANC) && modes.len() > 1 {
        write("anc".into(), "Noise control", tr("anc_section"), Box::new(|s| s.anc.clone().map(Value::from)), modes, None,
            Box::new(|_, v| vec![Cmd::Anc(show(v))]));
    }
    let builtins: Vec<u8> = eq_builtins(s.model, s.firmware.as_deref()).into_iter().map(|(id, _)| id).collect();
    if row(r::EQ) && builtins.len() > 1 {
        let ids = builtins.clone();
        write("eq".into(), "Equalizer", tr("row_eq_title"), Box::new(|s| s.eq_current.map(Value::from)),
            builtins.into_iter().map(Value::from).collect(), None,
            // The person's own preset goes back as it is; a built-in one by its id.
            Box::new(move |s, v| {
                let id = int(v);
                if ids.contains(&id) { return vec![Cmd::EqBuiltIn(id)]; }
                s.eq_custom.iter().find(|p| p.id == id).cloned().map(Cmd::EqSave).into_iter().collect()
            }));
    }
    if row(r::BASS_WAVE) && s.bass_on == Some(true) {
        write("bass".into(), "Bass boost level", tr("eq_basswave"), Box::new(|s| s.bass_level.map(Value::from)), ints(-5..=5), None,
            Box::new(|_, v| vec![Cmd::BassLevel(v.as_i64().unwrap_or(0) as i8, 0)]));
    }
    if row(r::GAME) {
        write("game".into(), "Low latency", tr("row_game_title"), Box::new(|s| s.low_latency.map(|b| Value::from(b as u8))),
            ints(0..=1), Some(home_logic_game_id(s)), Box::new(|_, v| vec![Cmd::LowLatency(int(v) == 1)]));
    }
    // 3D audio and high-quality audio exclude each other on most models: with Hi-Res on, 3D audio on would turn it
    // off, and the restore would not turn it on again.
    let hires_free = !crate::home_logic::exclusive(s) || !s.features.contains(&(FEATURE_HIRES, 1));
    if row(r::SPATIAL) && hires_free {
        if crate::home_logic::spatial_by_type(s) {
            let types = if crate::home_logic::head_tracking(s) { ints(0..=2) } else { ints(0..=1) };
            write("spatial".into(), "3D audio", tr("row_spatial_title"), Box::new(|s| s.spatial_type.map(Value::from)), types, None,
                Box::new(|s, v| crate::home_logic::spatial_cmds(s, int(v))));
        } else {
            write("spatial".into(), "3D audio", tr("row_spatial_title"), feat(FEATURE_SPATIAL), ints(0..=1), Some(FEATURE_SPATIAL),
                Box::new(|s, v| crate::home_logic::spatial_cmds(s, int(v))));
        }
    }
    // Dual connection off drops another connected device, and the restore does not bring it back.
    if row(r::DUAL) && !s.devices.iter().any(|d| d.connected && !d.this_device) {
        write("dual".into(), "Dual connection", tr("dual_title"), feat(FEATURE_DUAL), ints(0..=1), Some(FEATURE_DUAL),
            Box::new(|_, v| vec![Cmd::Dual(int(v) == 1)]));
    }
    if row(r::ALERT_VOLUME) {
        write("alert".into(), "Alert sound volume", tr("row_alert_title"), Box::new(|s| s.alert_volume.map(Value::from)), ints(1..=10), None,
            Box::new(|_, v| vec![Cmd::AlertVolume(int(v))]));
    }
    if row(r::TAP_LEVEL) {
        write("tap".into(), "Tap sensitivity", tr("tap_level_title"), Box::new(|s| s.tap_level.map(|t| Value::from(t.0))), ints(1..=5), None,
            Box::new(|_, v| vec![Cmd::TapLevel(int(v))]));
    }
    if row(r::GAME_SOUND_TYPE) {
        // The types the Earbud settings page offers: Off and the named ones the buds list.
        let mut types: Vec<u8> = vec![0];
        for t in s.game_sound.as_ref().map(|g| g.1.clone()).unwrap_or_default() { if !types.contains(&t) { types.push(t); } }
        types.retain(|t| matches!(t, 0 | 1 | 3));
        write("gameSoundType".into(), "Game sound type", tr("game_sound_type_title"), Box::new(|s| s.game_sound.as_ref().map(|g| Value::from(g.0))),
            types.into_iter().map(Value::from).collect(), None, Box::new(|_, v| vec![Cmd::GameSoundType(int(v))]));
    }
    if row(r::HEAD_GESTURE_TYPE) {
        write("headMotionType".into(), "Head gesture type", tr("head_motion_type_title"), Box::new(|s| s.head_motion.map(Value::from)),
            ints(0..=1), None, Box::new(|_, v| vec![Cmd::HeadMotion(int(v))]));
    }
    for &(id, key, english, title) in SWITCHES {
        let listed = s.features.iter().any(|f| f.0 == id);
        if !listed || !row(key) { continue; }
        write(switch_key(id), english, tr(title), feat(id), ints(0..=1), Some(id),
            Box::new(move |s, v| crate::home_logic::feature_cmds(s, id, int(v) == 1)));
    }
    out
}

fn home_logic_game_id(s: &Snapshot) -> u8 { crate::home_logic::game_id(s) }

/// The count of the buds' refusals of this step's setting: a new one during a write means the buds refused it.
fn refusals(s: &Snapshot, p: &Probe) -> u64 {
    match p.busy {
        Some(k) => s.notice.as_ref().filter(|n| n.key == k).map_or(0, |n| u64::from(n.seq) + 1),
        None => u64::from(s.write_naks),
    }
}

/// The step on the page: number, name, times, the physical instruction.
struct Live {
    index: usize,
    count: usize,
    name: String,
    prompt: String,
    physical: bool,
    step_at: Instant,
    started: Instant,
    restoring: bool,
}

impl Live {
    fn restoring() -> Self {
        Live { index: 0, count: 0, name: String::new(), prompt: String::new(), physical: false, step_at: Instant::now(), started: Instant::now(), restoring: true }
    }

    fn json(&self) -> Value {
        if self.restoring || self.count == 0 { return json!({ "title": tr("test_restoring"), "time": "", "prompt": "", "physical": false }); }
        let title = tr("test_step_of").replace("%1$d", &(self.index + 1).to_string()).replace("%2$d", &self.count.to_string()).replace("%3$s", &self.name);
        let time = tr("test_times").replace("%1$s", &clock(self.step_at.elapsed().as_millis())).replace("%2$s", &clock(self.started.elapsed().as_millis()));
        json!({ "title": title, "time": time, "prompt": if self.physical { self.prompt.clone() } else { String::new() }, "physical": self.physical })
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
    let until = Instant::now() + CONFIRM;
    let mut paint = Instant::now();
    loop {
        tick(&mut paint);
        let s = snapshot();
        if let Some(a) = abort(&s) { return Err(a); }
        let v = (p.read)(&s);
        let refused = refusals(&s, p) != refused0;
        // The value can show before the sync engine ends the write (a read-confirmed key), and the engine drops a
        // write to a busy key: the next write waits for the end.
        let settled = p.busy.is_none_or(|k| !s.busy.contains(&k));
        if (v.as_ref() == Some(value) && settled) || refused || Instant::now() >= until {
            return Ok((outcome(value, before, v.as_ref(), refused && v.as_ref() != Some(value)), v));
        }
    }
}

/// One step: its result, or why the run stops.
fn run_step(p: &Probe, snap: &BTreeMap<String, Value>) -> Result<Res, Abort> {
    match p.spec.kind {
        Kind::Read => Ok(read_result((p.read)(&snapshot()).is_some())),
        Kind::Physical => {
            let mut paint = Instant::now();
            loop {
                let s = snapshot();
                if let Some(a) = abort(&s) { return Err(a); }
                if physical_done(&p.spec.key, &s.wear) { return Ok(Res::new(WORKS_S, "")); }
                if test(|t| std::mem::take(&mut t.skip)) { return Ok(Res::new(SKIPPED_S, "skipped by the person")); }
                tick(&mut paint);
            }
        }
        Kind::Write => {
            let Some(original) = snap.get(&p.spec.key) else { return Ok(Res::new(SKIPPED_S, "no value read")) };
            let Some(value) = pick(&p.options, Some(original)) else { return Ok(Res::new(SKIPPED_S, "one option only")) };
            let (change, now) = write_once(p, &value, Some(original))?;
            // The first value goes back even after a failed change: a wrong value can have stuck.
            if !change.ok && now.as_ref() == Some(original) {
                return Ok(result(&change, Some(&Outcome { ok: true, why: String::new() })));
            }
            let (restore, _) = write_once(p, original, now.as_ref())?;
            Ok(result(&change, Some(&restore)))
        }
    }
}

/// The values to set back for the current model, from a test cut off earlier (`settings.json` "test_restore").
fn pending_restore() -> Option<BTreeMap<String, Value>> {
    let model = model_id(&snapshot())?;
    let saved = crate::load_settings()["test_restore"].clone();
    if saved["model"].as_str() != Some(&model) { return None; }
    saved["values"].as_object().map(|o| o.iter().map(|(k, v)| (k.clone(), v.clone())).collect())
}

fn save_restore(values: &BTreeMap<String, Value>) {
    let Some(model) = model_id(&snapshot()) else { return };
    crate::save_setting("test_restore", json!({ "model": model, "values": values }));
    test(|t| t.pending = true);
}

fn clear_restore() {
    crate::save_setting("test_restore", Value::Null);
    test(|t| t.pending = false);
}

/// The automatic test: the snapshot, each step, then the restore.
fn run_auto() {
    let s = snapshot();
    let all = probes(&s);
    let read: BTreeMap<String, Value> = all.iter().filter(|p| p.spec.kind == Kind::Write)
        .filter_map(|p| (p.read)(&s).map(|v| (p.spec.key.clone(), v))).collect();
    // A test cut off before its restore left the person's own values: they win over the values read now.
    let mut snap = read.clone();
    for (k, v) in pending_restore().unwrap_or_default() { if read.contains_key(&k) { snap.insert(k, v); } }
    crate::session::log("NOTE", Vec::new(), Some(format!("MODEL TEST: snapshot {}",
        snap.iter().map(|(k, v)| format!("{k}={}", show(v))).collect::<Vec<_>>().join(", "))));
    save_restore(&snap);
    let order: Vec<&Probe> = plan(all.iter().map(|p| p.spec.clone()).collect()).iter()
        .filter_map(|sp| all.iter().find(|p| p.spec.key == sp.key)).collect();
    let started = Instant::now();
    let mut entries: Vec<Entry> = vec![];
    let mut cut: Option<Abort> = None;
    for (i, p) in order.iter().enumerate() {
        let step_at = Instant::now();
        test(|t| t.live = Some(Live { index: i, count: order.len(), name: p.label.clone(),
            prompt: p.prompt.clone(), physical: p.spec.kind == Kind::Physical, step_at, started, restoring: false }));
        test(|t| t.skip = false);
        changed();
        match run_step(p, &snap) {
            Ok(res) => {
                crate::session::log("NOTE", Vec::new(), Some(format!("MODEL TEST: auto {} {}{}", p.spec.key, res.result,
                    if res.why.is_empty() { String::new() } else { format!(" ({})", res.why) })));
                entries.push(Entry { key: p.spec.key.clone(), english: p.spec.english, label: p.label.clone(), res, ms: step_at.elapsed().as_millis() });
                test(|t| if let Some(st) = t.state.as_mut() { st.auto = entries.clone(); });
                changed();
                std::thread::sleep(STEP_GAP);
            }
            Err(a) => {
                let why = match a { Abort::Stop => "stopped", Abort::LinkLost => "link lost" };
                for q in &order[i..] {
                    entries.push(Entry { key: q.spec.key.clone(), english: q.spec.english, label: q.label.clone(), res: Res::new(SKIPPED_S, why), ms: 0 });
                }
                cut = Some(a);
                break;
            }
        }
    }
    if matches!(cut, Some(Abort::LinkLost)) {
        // The restore waits for the link ([apply]).
        save_results(entries, Res::new(BROKEN_S, "link lost, waits for the link"), vec![]);
        test(|t| { t.live = None; t.status = tr("test_link_lost"); });
        changed();
        return;
    }
    restore_all(&all, &snap, entries);
}

/// A test cut off earlier: its saved values go back, with the steps these buds have now.
fn resume_restore() {
    let Some(snap) = pending_restore() else { test(|t| t.live = None); changed(); return };
    // The rows, and with them the steps, come from the status reply: wait for it.
    let until = Instant::now() + CONFIRM;
    let mut paint = Instant::now();
    let s = loop {
        let s = snapshot();
        if s.status != Status::On { test(|t| t.live = None); changed(); return; }
        if s.features_read || Instant::now() >= until { break s; }
        tick(&mut paint);
    };
    let done = test(|t| t.state.as_ref().map(|st| st.auto.clone()).unwrap_or_default());
    restore_all(&probes(&s), &snap, done);
}

/// Writes each saved value that differs now, one at a time, and waits for each to confirm.
fn restore_all(all: &[Probe], snap: &BTreeMap<String, Value>, entries: Vec<Entry>) {
    test(|t| { t.live = Some(Live::restoring()); t.stop = false; });
    changed();
    let s = snapshot();
    let writes: Vec<&Probe> = all.iter().filter(|p| p.spec.kind == Kind::Write).collect();
    let now: HashMap<String, Option<Value>> = writes.iter().map(|p| (p.spec.key.clone(), (p.read)(&s))).collect();
    let mut restored = vec![];
    let mut failed = vec![];
    for key in differs(snap, &now) {
        // A setting with no step on these buds now is not restored: its saved value stays for the next link.
        let Some(p) = writes.iter().find(|p| p.spec.key == key) else { failed.push(key.clone()); continue };
        let want = &snap[&key];
        crate::session::log("NOTE", Vec::new(), Some(format!("MODEL TEST: restore {key} to {}", show(want))));
        let s = snapshot();
        link(|l| for c in (p.write)(&s, want) { l.send_cmd(c); });
        let until = Instant::now() + CONFIRM;
        let mut paint = Instant::now();
        loop {
            tick(&mut paint);
            let s = snapshot();
            // A lost link ends the restore: nothing goes to a dead link, and the next link restores.
            if s.status != Status::On {
                crate::session::log("NOTE", Vec::new(), Some("MODEL TEST: restore cut off, the link is lost".into()));
                save_results(entries, Res::new(BROKEN_S, "link lost, waits for the link"), vec![]);
                test(|t| t.live = None);
                changed();
                return;
            }
            if (p.read)(&s).as_ref() == Some(want) { restored.push(key.clone()); break; }
            if Instant::now() >= until { failed.push(key.clone()); break; }
        }
    }
    let res = if failed.is_empty() { Res::new(WORKS_S, "") } else { Res::new(BROKEN_S, &format!("not confirmed: {}", failed.join(" "))) };
    if failed.is_empty() { clear_restore(); }
    crate::session::log("NOTE", Vec::new(), Some(format!("MODEL TEST: restore {} {} {}", res.result, restored.join(" "), res.why).trim_end().to_string()));
    restored.extend(failed);
    save_results(entries, res, restored);
    test(|t| t.live = None);
    changed();
}

/// The results into the test's state; each feature without a mark of the person gets the result's mark.
fn save_results(entries: Vec<Entry>, restore: Res, restored: Vec<String>) {
    let s = snapshot();
    let keys: Vec<&'static str> = shown(&s).iter().map(|f| f.0).collect();
    test(|t| {
        let Some(st) = t.state.as_mut() else { return };
        let results: Vec<(String, Res)> = entries.iter().map(|e| (e.key.clone(), e.res.clone())).collect();
        for k in keys {
            if st.marks.get(k).is_some_and(|m| *m != 0) { continue; }
            if let Some((mark, why)) = mark_from(k, &results) {
                st.marks.insert(k, mark);
                if mark == BROKEN { st.notes.insert(k, why); }
            }
        }
        st.auto = entries;
        st.restore = Some(restore);
        st.restored = restored;
    });
}

/// A step's row title: the physical steps add their instruction.
fn entry_title(e: &Entry) -> String {
    match e.key.as_str() {
        "wear_in" => format!("{} · {}", e.label, tr("test_put_both")),
        "wear_out" => format!("{} · {}", e.label, tr("test_take_one")),
        "case" => format!("{} · {}", e.label, tr("test_put_case")),
        _ => e.label.clone(),
    }
}

/// A result in the person's language; a broken one says why.
fn result_text(r: &Res) -> String {
    match r.result {
        WORKS_S => tr("test_works"),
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
    fn both_buds_go_in_first_and_the_other_physical_steps_last() {
        let p = plan(vec![spec("case", Kind::Physical), spec("sw_09", Kind::Write), spec("anc", Kind::Write),
            spec("wear_out", Kind::Physical), spec("battery", Kind::Read), spec("wear_in", Kind::Physical)]);
        let keys: Vec<&str> = p.iter().map(|s| s.key.as_str()).collect();
        assert_eq!(keys, ["wear_in", "battery", "anc", "sw_09", "wear_out", "case"]);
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
        assert_eq!(outcome(&v(1), Some(&v(0)), Some(&v(0)), false).why, "no confirmed reply in 4 s");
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
    fn the_restore_writes_only_what_differs() {
        let snap: BTreeMap<String, Value> = [("anc".to_string(), json!("Off")), ("eq".to_string(), json!(1)), ("sw_09".to_string(), json!(0))].into();
        let now: HashMap<String, Option<Value>> = [("anc".to_string(), Some(json!("Off"))), ("eq".to_string(), Some(json!(2))), ("sw_09".to_string(), None)].into();
        assert_eq!(differs(&snap, &now), ["eq", "sw_09"]);
    }

    #[test]
    fn auto_results_mark_the_features() {
        let r = vec![
            ("anc".to_string(), Res::new(WORKS_S, "")), ("eq".to_string(), Res::new(BROKEN_S, "change: refused")),
            ("wear_in".to_string(), Res::new(WORKS_S, "")), ("wear_out".to_string(), Res::new(SKIPPED_S, "skipped by the person")),
            ("game".to_string(), Res::new(SKIPPED_S, "one option only")),
        ];
        assert_eq!(mark_from("anc", &r), Some((WORKS, String::new())));
        assert_eq!(mark_from("eq", &r), Some((BROKEN, "change: refused".into())));
        assert_eq!(mark_from("wear", &r), Some((WORKS, String::new())));
        assert_eq!(mark_from("game", &r), None);
        for k in ["hires", "golden", "gestures", "find"] { assert_eq!(mark_from(k, &r), None); }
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
    fn physical_steps_read_the_wear_report() {
        assert!(physical_done("wear_in", &[Some(3), Some(7), None]));
        assert!(!physical_done("wear_in", &[Some(3), Some(1), None]));
        assert!(physical_done("wear_out", &[Some(3), Some(1), None]));
        assert!(!physical_done("wear_out", &[Some(3), None, None]));
        assert!(physical_done("case", &[Some(4), Some(3), None]));
        assert_eq!(clock(125_000), "2:05");
    }
}
