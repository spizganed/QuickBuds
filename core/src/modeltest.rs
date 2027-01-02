//! "Test my earbuds": how a write step and the restore run, for the Android and the desktop app. No I/O and no clock: the
//! app gives a [`Look`] at the buds every 100 ms or so, and does what comes back. Steps, texts, storage and the
//! steps with the person stay in the apps.
//!
//! One copy, because each app had its own and the fixes of reports 416, 417, 443 and 445 reached one of them only.

use serde_json::{json, Value};
use std::collections::BTreeMap;

/// The time a write has to show its confirmed value. realme Buds Air7 Pro report a new noise mode after up to 8 s (report 392).
pub const CONFIRM_MS: u64 = 10_000;
/// The time high-quality audio has: the buds restart, and the link comes back after one or more tries.
pub const RESTART_CONFIRM_MS: u64 = 40_000;
/// The pause between two writes: buds that still switch the noise mode refuse the next one (report 445, 78 ms).
pub const GAP_MS: u64 = 400;
/// After a restart the link still reads the buds' state: the next write waits for its end.
pub const HANDSHAKE_MS: u64 = 6_000;

pub const WORKS: &str = "works";
pub const BROKEN: &str = "broken";
pub const SKIPPED: &str = "skipped";

/// The buds now, for the setting of the step.
#[derive(Clone, Debug, Default)]
pub struct Look {
    pub now: u64,
    pub linked: bool,
    pub value: Option<Value>,
    /// The count of the buds' reports, for a setting whose value shows a write at once: it is confirmed only when this went
    /// up. None: the value is always the buds' own.
    pub reads: Option<u64>,
    /// The sync engine still writes: it drops a second write to a busy setting.
    pub busy: bool,
    /// The count of refusals of this setting.
    pub refusals: u64,
    /// The count of writes the engine ended with no answer or no change. High-quality audio's restart does that too, so it
    /// is no refusal there.
    pub unconfirmed: u64,
}

/// What the app does next. `Forget`: the buds have the first value again, so the saved one goes.
#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    Wait,
    Write(Value),
    Forget,
    /// Run the step inside this one, then look again.
    Inner,
    /// `refused`: the buds refused the change, and the app can know a reason that says nothing about the feature.
    Done { result: &'static str, why: String, refused: bool },
    LinkLost,
}

#[derive(Clone, Debug, PartialEq)]
struct Outcome { ok: bool, why: String }

fn show(v: &Value) -> String { v.as_str().map_or_else(|| v.to_string(), String::from) }

/// How a write ended: `last` is the value the buds report, `before` the one before the write.
fn outcome(target: &Value, before: &Value, last: Option<&Value>, refused: bool) -> Outcome {
    let no = |why: String| Outcome { ok: false, why };
    match last {
        Some(l) if l == target => Outcome { ok: true, why: String::new() },
        _ if refused => no("refused".into()),
        Some(l) if l != before => no(format!("read back {}, wanted {}", show(l), show(target))),
        _ => no(format!("no confirmed reply in {} s", CONFIRM_MS / 1000)),
    }
}

/// One write and its wait.
#[derive(Clone, Debug)]
struct Sent { target: Value, before: Value, until: u64, reads: Option<u64>, refusals: u64, unconfirmed: u64 }

enum Wrote { Waits, LinkLost, Ended(Outcome, Option<Value>) }

impl Sent {
    fn new(target: Value, before: Value, l: &Look, restarts: bool) -> Self {
        let time = if restarts { RESTART_CONFIRM_MS } else { CONFIRM_MS };
        Sent { target, before, until: l.now + time, reads: l.reads, refusals: l.refusals, unconfirmed: l.unconfirmed }
    }

    fn look(&self, l: &Look, restarts: bool) -> Wrote {
        // High-quality audio restarts the buds: that step waits for the link to come back.
        if !l.linked && !restarts { return Wrote::LinkLost; }
        let reported = l.reads.is_none() || l.reads > self.reads;
        let late = l.now >= self.until;
        let value = l.value.as_ref().filter(|_| reported);
        let refused = l.refusals > self.refusals || (!restarts && l.unconfirmed > self.unconfirmed)
            || (late && l.reads.is_some() && value == Some(&self.before));
        let confirmed = l.linked && !l.busy && value == Some(&self.target);
        if !confirmed && !refused && !late { return Wrote::Waits; }
        if !l.linked { return Wrote::LinkLost; }
        Wrote::Ended(outcome(&self.target, &self.before, value, refused), l.value.clone())
    }
}

enum At { Start, Change(Sent), Gap { until: u64, now: Value }, Inside { now: Value }, InsideGap { until: u64, now: Value }, Restore(Sent), End }

/// One write step: the change, the step inside it, and the restore.
pub struct Step { original: Value, target: Value, before: Value, restarts: bool, inner: bool, change: Option<Outcome>, at: At, forget: bool, done: Option<Act> }

impl Step {
    /// `original`: the value the buds had before the test. `current`: the value now; an earlier step can have changed it (3D
    /// audio on turns high-quality audio off on some firmware, report 417). None: no other option to write.
    pub fn new(original: Value, current: Option<Value>, options: &[Value], restarts: bool, inner: bool) -> Option<Self> {
        let before = current.filter(|_| !inner).unwrap_or_else(|| original.clone());
        let target = options.iter().find(|o| **o != before)?.clone();
        Some(Step { original, target, before, restarts, inner, change: None, at: At::Start, forget: false, done: None })
    }

    fn end(&mut self, restore: Option<Outcome>) -> Act {
        self.at = At::End;
        let change = self.change.clone().unwrap_or(Outcome { ok: false, why: "not sent".into() });
        let (result, why) = match restore {
            _ if !change.ok => (BROKEN, format!("change: {}", change.why)),
            Some(r) if !r.ok => (BROKEN, format!("restore: {}", r.why)),
            _ => (WORKS, String::new()),
        };
        let done = Act::Done { result, refused: change.why == "refused", why };
        if std::mem::take(&mut self.forget) { self.done = Some(done); Act::Forget } else { done }
    }

    pub fn look(&mut self, l: &Look) -> Act {
        if let Some(d) = self.done.take() { return d; }
        match &self.at {
            At::Start => {
                if !l.linked { return Act::LinkLost; }
                if l.busy { return Act::Wait; }
                self.at = At::Change(Sent::new(self.target.clone(), self.before.clone(), l, self.restarts));
                Act::Write(self.target.clone())
            }
            At::Change(s) => match s.look(l, self.restarts) {
                Wrote::Waits => Act::Wait,
                Wrote::LinkLost => Act::LinkLost,
                Wrote::Ended(o, now) => {
                    // The first value is on the buds: nothing to restore. After no answer a write can still land, so the
                    // saved value stays for the restore at the end.
                    let back = now.as_ref() == Some(&self.original);
                    self.forget = back && (o.ok || o.why == "refused");
                    self.change = Some(o);
                    if back { return self.end(None); }
                    // The first value goes back also after a failed change: a wrong value can have stuck.
                    self.at = At::Gap { until: l.now + self.gap(), now: now.unwrap_or(Value::Null) };
                    Act::Wait
                }
            },
            At::Gap { until, now } => {
                if l.now < *until { return Act::Wait; }
                // The buds did not come back after the restart.
                if !l.linked && l.now >= *until + RESTART_CONFIRM_MS { return Act::LinkLost; }
                let now = now.clone();
                if self.inner && l.linked && self.change.as_ref().is_some_and(|c| c.ok) { self.at = At::Inside { now }; return Act::Inner; }
                self.restore(now, l)
            }
            // The step inside ended.
            At::Inside { now } => {
                // The step inside restarts the buds when this one does not.
                let gap = if self.restarts { GAP_MS } else { HANDSHAKE_MS };
                self.at = At::InsideGap { until: l.now + gap, now: now.clone() };
                Act::Wait
            }
            At::InsideGap { until, now } => {
                if l.now < *until { return Act::Wait; }
                if !l.linked && l.now >= *until + RESTART_CONFIRM_MS { return Act::LinkLost; }
                let now = now.clone();
                self.restore(now, l)
            }
            At::Restore(s) => match s.look(l, self.restarts) {
                Wrote::Waits => Act::Wait,
                Wrote::LinkLost => Act::LinkLost,
                Wrote::Ended(o, _) => { self.forget = o.ok; self.end(Some(o)) }
            },
            At::End => Act::Wait,
        }
    }

    fn gap(&self) -> u64 { if self.restarts { HANDSHAKE_MS } else { GAP_MS } }

    fn restore(&mut self, now: Value, l: &Look) -> Act {
        if !l.linked { return if self.restarts { Act::Wait } else { Act::LinkLost }; }
        if l.busy { return Act::Wait; }
        self.at = At::Restore(Sent::new(self.original.clone(), now, l, self.restarts));
        Act::Write(self.original.clone())
    }
}

/// What the restore does next. `Back`: the buds confirmed the value of `key`, so the saved one goes.
#[derive(Clone, Debug, PartialEq)]
pub enum RestoreAct { Wait, Write(String, Value), Back(String), Done { result: &'static str, why: String, keys: Vec<String> }, LinkLost }

/// Sets saved values back, one at a time. The value now does not count: a write of the test can still be on its way.
pub struct Restore { todo: Vec<(String, Value)>, i: usize, from: Option<u64>, sent: Option<Option<u64>>, until: u64, restored: Vec<String>, failed: Vec<String> }

impl Restore {
    pub fn new(saved: &BTreeMap<String, Value>) -> Self {
        let todo = order(saved).into_iter().map(|k| { let v = saved[&k].clone(); (k, v) }).collect();
        Restore { todo, i: 0, from: None, sent: None, until: 0, restored: vec![], failed: vec![] }
    }

    /// The setting the next look is about. None: the restore is done.
    pub fn key(&self) -> Option<&str> { self.todo.get(self.i).map(|t| t.0.as_str()) }

    /// The app cannot write this setting: it stays saved.
    pub fn skip(&mut self, now: u64) { if let Some(k) = self.key().map(String::from) { self.failed.push(k); self.next(now); } }

    fn next(&mut self, from: u64) { self.i += 1; self.sent = None; self.until = 0; self.from = Some(from); }

    pub fn look(&mut self, l: &Look) -> RestoreAct {
        let Some((key, want)) = self.todo.get(self.i).cloned() else {
            let why = if self.failed.is_empty() { String::new() } else { format!("not confirmed: {}", self.failed.join(" ")) };
            let keys = self.restored.iter().chain(&self.failed).cloned().collect();
            return RestoreAct::Done { result: if self.failed.is_empty() { WORKS } else { BROKEN }, why, keys };
        };
        if self.from.is_some_and(|t| l.now < t) { return RestoreAct::Wait; }
        let restarts = key == "hires";
        if self.until == 0 { self.until = l.now + if restarts { RESTART_CONFIRM_MS } else { CONFIRM_MS }; }
        let late = l.now >= self.until;
        // Nothing goes to a dead link: the next link restores. High-quality audio restarts the buds and waits for it.
        if !l.linked { return if restarts && !late { RestoreAct::Wait } else { RestoreAct::LinkLost }; }
        if !l.busy {
            match self.sent {
                None if !late => { self.sent = Some(l.reads); return RestoreAct::Write(key, want); }
                Some(reads) if l.value.as_ref() == Some(&want) && (l.reads.is_none() || l.reads > reads) => {
                    self.restored.push(key.clone());
                    self.next(l.now + if restarts { HANDSHAKE_MS } else { GAP_MS });
                    return RestoreAct::Back(key);
                }
                _ => {}
            }
        }
        if late { self.failed.push(key); self.next(l.now); }
        RestoreAct::Wait
    }
}

/// The order of the restore. High-quality audio and 3D audio exclude each other: the one that goes off comes before the one
/// that goes on. High-quality audio restarts the buds, so it is first or last. The others go by name: `gold_profile` comes
/// before `golden`, because a profile turns its switch on.
fn order(saved: &BTreeMap<String, Value>) -> Vec<String> {
    let mut keys: Vec<String> = saved.keys().cloned().collect();
    keys.sort_by_key(|k| if k != "hires" { 1 } else if saved[k] == 0 { 0 } else { 2 });
    keys
}

/// The engine for the JNI bridge: a step or a restore, with JSON in and out.
pub enum Engine { Step(Step), Restore(Restore) }

impl Engine {
    /// `{"saved": {..}}` is a restore; else `{"original", "current", "options", "restarts", "inner"}` is a step.
    pub fn from_json(v: &Value) -> Option<Self> {
        if let Some(saved) = v["saved"].as_object() {
            return Some(Engine::Restore(Restore::new(&saved.iter().map(|(k, v)| (k.clone(), v.clone())).collect())));
        }
        let some = |v: &Value| (!v.is_null()).then(|| v.clone());
        Step::new(some(&v["original"])?, some(&v["current"]), v["options"].as_array()?, v["restarts"] == true, v["inner"] == true).map(Engine::Step)
    }

    /// A look as JSON, and the act as `{"do": "..", ..}`. `{"skip": true}`: the app cannot write the restore's setting.
    pub fn look_json(&mut self, v: &Value) -> Value {
        let n = |k: &str| v[k].as_u64();
        let l = Look { now: n("now").unwrap_or(0), linked: v["linked"] == true, value: (!v["value"].is_null()).then(|| v["value"].clone()),
            reads: n("reads"), busy: v["busy"] == true, refusals: n("refusals").unwrap_or(0), unconfirmed: n("unconfirmed").unwrap_or(0) };
        match self {
            Engine::Step(s) => match s.look(&l) {
                Act::Wait => json!({ "do": "wait" }),
                Act::Write(v) => json!({ "do": "write", "value": v }),
                Act::Forget => json!({ "do": "forget" }),
                Act::Inner => json!({ "do": "inner" }),
                Act::Done { result, why, refused } => json!({ "do": "done", "result": result, "why": why, "refused": refused }),
                Act::LinkLost => json!({ "do": "lost" }),
            },
            Engine::Restore(r) => {
                if v["skip"] == true { r.skip(l.now); }
                let mut o = match if v["skip"] == true { RestoreAct::Wait } else { r.look(&l) } {
                    RestoreAct::Wait => json!({ "do": "wait" }),
                    RestoreAct::Write(k, v) => json!({ "do": "write", "key": k, "value": v }),
                    RestoreAct::Back(k) => json!({ "do": "back", "key": k }),
                    RestoreAct::Done { result, why, keys } => json!({ "do": "done", "result": result, "why": why, "keys": keys }),
                    RestoreAct::LinkLost => json!({ "do": "lost" }),
                };
                // The setting the next look is about.
                o["next"] = r.key().map_or(Value::Null, Into::into);
                o
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Buds that do what a test tells them, and a clock of 100 ms steps.
    struct Buds { look: Look, writes: Vec<(u64, Value)> }

    impl Buds {
        fn new(value: Value) -> Self { Buds { look: Look { now: 1000, linked: true, value: Some(value), ..Look::default() }, writes: vec![] } }

        /// Runs the step to its end. `react` gets each write and each tick, with the time since the last write.
        fn run(&mut self, s: &mut Step, mut react: impl FnMut(&mut Look, Option<&Value>, usize, u64)) -> (Act, bool) {
            let mut forgot = false;
            for _ in 0..5000 {
                match s.look(&self.look) {
                    Act::Write(v) => { self.writes.push((self.look.now, v.clone())); react(&mut self.look, Some(&v), self.writes.len(), 0); }
                    Act::Forget => forgot = true,
                    Act::Wait | Act::Inner => {}
                    end => return (end, forgot),
                }
                self.look.now += 100;
                let since = self.writes.last().map_or(0, |w| self.look.now - w.0);
                react(&mut self.look, None, self.writes.len(), since);
            }
            panic!("the step never ended");
        }
    }

    fn step(original: Value, options: Value, restarts: bool) -> Step { Step::new(original, None, options.as_array().unwrap(), restarts, false).unwrap() }
    fn done(result: &'static str, why: &str, refused: bool) -> Act { Act::Done { result, why: why.into(), refused } }

    #[test]
    fn a_change_and_its_restore_confirm_with_a_pause_between() {
        // Report 445: the restore went out 78 ms after the change, and the buds refused it.
        let mut b = Buds::new(json!("ANC-Light"));
        let got = b.run(&mut step(json!("ANC-Light"), json!(["ANC-Smart", "ANC-Light"]), false), |l, w, _, _| if let Some(w) = w { l.value = Some(w.clone()) });
        assert_eq!(got, (done(WORKS, "", false), true));
        assert_eq!(b.writes.iter().map(|w| w.1.clone()).collect::<Vec<_>>(), [json!("ANC-Smart"), json!("ANC-Light")]);
        assert!(b.writes[1].0 - b.writes[0].0 >= GAP_MS);
    }

    #[test]
    fn a_late_report_of_soundcore_buds_is_no_refusal() {
        // Report 430: the first state after the write still had the old value.
        let mut b = Buds::new(json!(false));
        b.look.reads = Some(3);
        let got = b.run(&mut step(json!(false), json!([false, true]), false), |l, w, n, since| {
            if w.is_some() { return; }
            if since == 400 { l.reads = l.reads.map(|r| r + 1); }
            if since == 3000 { l.reads = l.reads.map(|r| r + 1); l.value = Some(json!(n == 1)); }
        });
        assert_eq!(got, (done(WORKS, "", false), true));
        // The old value to the end is one.
        let mut b = Buds::new(json!(true));
        b.look.reads = Some(3);
        let got = b.run(&mut step(json!(true), json!([false, true]), false), |l, w, _, _| if w.is_none() { l.reads = l.reads.map(|r| r + 1) });
        assert_eq!(got, (done(BROKEN, "change: refused", true), true));
        assert_eq!(b.writes.len(), 1);
    }

    #[test]
    fn a_value_the_buds_did_not_report_does_not_count() {
        let mut b = Buds::new(json!(0));
        b.look.reads = Some(1);
        let got = b.run(&mut step(json!(0), json!([0, 1]), false), |l, w, _, _| if let Some(w) = w { l.value = Some(w.clone()) });
        // The saved value stays: the writes can still land.
        assert_eq!(got, (done(BROKEN, "change: no confirmed reply in 10 s", false), false));
        assert_eq!(b.writes.len(), 2);
    }

    #[test]
    fn a_slow_restart_is_no_refusal() {
        // Report 443: the engine gave up 15 s after the ack, and the status came 5 s later.
        let mut b = Buds::new(json!(1));
        let got = b.run(&mut step(json!(1), json!([0, 1]), true), |l, w, n, since| {
            if w.is_some() { l.linked = false; }
            if since == 15_000 { l.unconfirmed += 1; l.linked = true; }
            if since == 20_000 { l.value = Some(json!(n as i32 - 1)); }
        });
        assert_eq!(got, (done(WORKS, "", false), true));
        assert!(b.writes[1].0 - b.writes[0].0 >= 20_000 + HANDSHAKE_MS);
        // The same notice on another setting ends the step.
        let mut b = Buds::new(json!(1));
        let got = b.run(&mut step(json!(1), json!([0, 1]), false), |l, _, _, since| if since == 2000 { l.unconfirmed += 1 });
        assert_eq!(got, (done(BROKEN, "change: refused", true), true));
    }

    #[test]
    fn buds_that_do_not_come_back_end_the_test() {
        let mut b = Buds::new(json!(1));
        assert_eq!(b.run(&mut step(json!(1), json!([0, 1]), true), |l, w, _, _| if w.is_some() { l.linked = false }), (Act::LinkLost, false));
        // Gone after the change confirmed.
        let mut b = Buds::new(json!(1));
        let got = b.run(&mut step(json!(1), json!([0, 1]), true), |l, w, _, since| { if let Some(w) = w { l.value = Some(w.clone()); } if since == 300 { l.linked = false; } });
        assert_eq!(got, (Act::LinkLost, false));
        // Any other setting: at once.
        let mut b = Buds::new(json!(1));
        b.run(&mut step(json!(1), json!([0, 1]), false), |l, _, _, since| if since == 300 { l.linked = false });
        assert_eq!(b.look.now, 1300);
    }

    #[test]
    fn a_refused_restore_keeps_the_saved_value() {
        let mut b = Buds::new(json!(1));
        let got = b.run(&mut step(json!(1), json!([0, 1]), false), |l, w, n, _| if let Some(w) = w { if n == 1 { l.value = Some(w.clone()) } else { l.refusals += 1 } });
        assert_eq!(got, (done(BROKEN, "restore: refused", false), false));
    }

    #[test]
    fn a_wrong_value_goes_back_too() {
        let mut b = Buds::new(json!(1));
        let got = b.run(&mut step(json!(1), json!([0, 1]), false), |l, w, n, _| if w.is_some() { l.value = Some(json!(if n == 1 { 7 } else { 1 })) });
        assert_eq!(got, (done(BROKEN, "change: read back 7, wanted 0", false), true));
    }

    #[test]
    fn the_step_starts_from_the_value_now() {
        // Report 417: 3D audio turned high-quality audio off before its step. On is the change, and the first value.
        let mut b = Buds::new(json!(0));
        let mut s = Step::new(json!(1), Some(json!(0)), &[json!(0), json!(1)], false, false).unwrap();
        assert_eq!(b.run(&mut s, |l, w, _, _| if let Some(w) = w { l.value = Some(w.clone()) }), (done(WORKS, "", false), true));
        assert_eq!(b.writes.iter().map(|w| w.1.clone()).collect::<Vec<_>>(), [json!(1)]);
        assert!(Step::new(json!(0), None, &[json!(0)], false, false).is_none());
        // A custom EQ preset is not in the list: the first built-in one is the change, the custom one the restore.
        assert_eq!(Step::new(json!(100), None, &[json!(0), json!(1)], false, false).unwrap().target, json!(0));
    }

    #[test]
    fn the_step_inside_runs_while_the_setting_is_off() {
        let mut look = Look { now: 0, linked: true, value: Some(json!(1)), ..Look::default() };
        let mut s = Step::new(json!(1), Some(json!(1)), &[json!(0), json!(1)], false, true).unwrap();
        let (mut acts, mut at) = (vec![], vec![]);
        for _ in 0..200 {
            let a = s.look(&look);
            if let Act::Write(v) = &a { look.value = Some(v.clone()); }
            if a != Act::Wait { at.push(look.now); acts.push(a); }
            look.now += 100;
        }
        assert_eq!(acts, [Act::Write(json!(0)), Act::Inner, Act::Write(json!(1)), Act::Forget, done(WORKS, "", false)]);
        assert!(at[2] - at[1] >= HANDSHAKE_MS);
    }

    fn restore(saved: Value, mut look: Look, mut react: impl FnMut(&mut Look, &RestoreAct)) -> Vec<RestoreAct> {
        let mut r = Restore::new(&saved.as_object().unwrap().iter().map(|(k, v)| (k.clone(), v.clone())).collect());
        let mut acts = vec![];
        for _ in 0..5000 {
            let a = r.look(&look);
            look.now += 100;
            react(&mut look, &a);
            if a != RestoreAct::Wait { acts.push(a); }
            if matches!(acts.last(), Some(RestoreAct::Done { .. } | RestoreAct::LinkLost)) { return acts; }
        }
        panic!("the restore never ended");
    }

    #[test]
    fn the_restore_writes_one_after_the_other() {
        let linked = || Look { now: 5, linked: true, ..Look::default() };
        let acts = restore(json!({ "spatial": 1, "hires": 0, "anc": "Off" }), linked(), |l, a| if let RestoreAct::Write(_, v) = a { l.value = Some(v.clone()) });
        let keys: Vec<&str> = acts.iter().filter_map(|a| match a { RestoreAct::Back(k) => Some(k.as_str()), _ => None }).collect();
        assert_eq!(keys, ["hires", "anc", "spatial"]);
        assert!(matches!(acts.last(), Some(RestoreAct::Done { result: WORKS, .. })));
        // A setting the buds do not confirm stays saved, and the rest goes on.
        let acts = restore(json!({ "anc": "Off", "dual": 1 }), linked(), |l, a| if let RestoreAct::Write(k, v) = a { if k == "dual" { l.value = Some(v.clone()) } });
        assert_eq!(acts.last(), Some(&RestoreAct::Done { result: BROKEN, why: "not confirmed: anc".into(), keys: vec!["dual".into(), "anc".into()] }));
        assert_eq!(restore(json!({ "anc": "Off" }), Look::default(), |_, _| {}), [RestoreAct::LinkLost]);
    }

    #[test]
    fn the_order_of_the_restore() {
        let of = |v: Value| order(&v.as_object().unwrap().iter().map(|(k, v)| (k.clone(), v.clone())).collect());
        assert_eq!(of(json!({ "spatial": 1, "hires": 0, "anc": "Off" })), ["hires", "anc", "spatial"]);
        assert_eq!(of(json!({ "hires": 1, "spatial": 0, "anc": "Off" })), ["anc", "spatial", "hires"]);
        assert_eq!(of(json!({ "golden": 0, "gold_profile": 7 })), ["gold_profile", "golden"]);
    }

    #[test]
    fn the_json_bridge() {
        let mut e = Engine::from_json(&json!({ "original": 0, "current": 0, "options": [0, 1] })).unwrap();
        let look = |now: u64, value: i32| json!({ "now": now, "linked": true, "value": value });
        assert_eq!(e.look_json(&look(1, 0)), json!({ "do": "write", "value": 1 }));
        assert_eq!(e.look_json(&look(2, 1)), json!({ "do": "wait" }));
        assert_eq!(e.look_json(&look(500, 1)), json!({ "do": "write", "value": 0 }));
        assert_eq!(e.look_json(&look(600, 0)), json!({ "do": "forget" }));
        assert_eq!(e.look_json(&look(600, 0)), json!({ "do": "done", "result": "works", "why": "", "refused": false }));
        let mut r = Engine::from_json(&json!({ "saved": { "anc": "Off", "x": 1 } })).unwrap();
        assert_eq!(r.look_json(&json!({ "now": 1, "linked": true })), json!({ "do": "write", "key": "anc", "value": "Off", "next": "anc" }));
        assert_eq!(r.look_json(&json!({ "now": 2, "linked": true, "value": "Off" })), json!({ "do": "back", "key": "anc", "next": "x" }));
        assert_eq!(r.look_json(&json!({ "now": 3, "skip": true })), json!({ "do": "wait", "next": null }));
    }
}
