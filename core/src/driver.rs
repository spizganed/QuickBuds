//! What every brand driver shares: the effects it gives the shell, and [`BudsDriver`], the interface the shells use.
//! A shell holds one driver for each brand and gives each link to the driver of its brand (docs/CORE-API.md).

use std::any::Any;

use serde_json::{json, Value};

use crate::model::Common;
use crate::types::HearingEv;

/// What the shell does for the driver, in order.
pub enum Effect {
    /// Write these bytes to the socket.
    Send(Vec<u8>),
    /// One packet log line: "TX", "RX", "DISCARDED RX" or "NOTE" (words only, no bytes).
    Log { dir: &'static str, bytes: Vec<u8>, human: Option<String> },
    /// The state changed: show it.
    State,
    /// A hearing profile reply or push, for the hearing page (OPPO).
    Hearing(HearingEv),
    /// Store this setting (`Value::Null` removes it).
    Save(&'static str, Value),
    /// The init sequence is done.
    Ready,
    /// Find phone (realme, model flag `findPhone`): true rings the phone, false stops it.
    FindPhone(bool),
    /// The all-zero wear push came: the lid closes and the link drops next. The shell does not reconnect then.
    LidClose,
    /// The link gave no case level, or 0: the shell can read one outside the link ([`BudsDriver::case_stand_in`]).
    CaseUnknown,
    /// Fall detection (switch `16` on): a wear report set the fall flag. The shell tells the user.
    Fallen,
}

/// The brands that have a driver.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Brand {
    /// OPPO, OnePlus and realme: `oppo::driver`.
    Oppo,
    /// Anker Soundcore: `soundcore::driver`.
    Soundcore,
}

impl Brand {
    /// A new driver for this brand. The OPPO driver starts with the default settings.
    pub fn driver(self) -> Box<dyn BudsDriver> {
        match self {
            Brand::Oppo => Box::new(crate::oppo::driver::Driver::new(Default::default())),
            Brand::Soundcore => Box::new(crate::soundcore::driver::Driver::new()),
        }
    }
}

/// One brand's driver, as the shells use it. A driver does no I/O and never reads a clock or a file.
/// Every input returns the effects for the shell, in order.
pub trait BudsDriver: Send {
    fn brand(&self) -> Brand;
    /// The shell opened the link to buds named `name`. The init sequence starts.
    fn connected(&mut self, now: u64, name: String) -> Vec<Effect>;
    /// Bytes from the socket. `unix`: the wall clock in seconds, for the drivers that send it.
    fn on_bytes(&mut self, now: u64, unix: u32, data: &[u8]) -> Vec<Effect>;
    /// A UI command as JSON (`{"c": <name>, ...}`). None: the brand has no such command, or a field is missing.
    fn command(&mut self, now: u64, cmd: &Value) -> Option<Vec<Effect>>;
    /// The clock. The shell calls it at [`next_wake`](Self::next_wake) or sooner.
    fn tick(&mut self, now: u64) -> Vec<Effect>;
    /// The link is gone.
    fn disconnected(&mut self, now: u64) -> Vec<Effect>;
    /// The time of the next [`tick`](Self::tick); None: no tick is due.
    fn next_wake(&self) -> Option<u64>;
    /// The brand-neutral state.
    fn common(&self) -> Common;
    /// The state as the Android app reads it (`RustDriver.kt`): the shared keys and the brand's own keys.
    fn app_state(&self) -> Value;
    /// A case level the phone read outside the link (the BLE advertisement). Only a driver that asks for one
    /// ([`Effect::CaseUnknown`]) uses it.
    fn case_stand_in(&mut self, _now: u64, _level: u8, _charging: bool) -> Vec<Effect> { Vec::new() }
    /// The concrete driver, for the brand's own settings.
    fn as_any_mut(&mut self) -> &mut dyn Any;
}

pub fn hex(b: &[u8]) -> String { b.iter().map(|x| format!("{x:02X}")).collect() }

pub fn unhex(t: &str) -> Vec<u8> {
    let t: Vec<u8> = t.bytes().filter(u8::is_ascii_hexdigit).collect();
    t.chunks_exact(2).filter_map(|c| u8::from_str_radix(std::str::from_utf8(c).ok()?, 16).ok()).collect()
}

fn floats(v: &[f32]) -> Vec<Value> { v.iter().map(|&f| json!(f)).collect() }

/// The effects as a JSON array, in order. `send` and `log` carry hex bytes.
pub fn effects_json(effects: Vec<Effect>) -> String {
    let list: Vec<Value> = effects.into_iter().map(|e| match e {
        Effect::Send(p) => json!({ "send": hex(&p) }),
        Effect::Log { dir, bytes, human } => json!({ "log": dir, "hex": hex(&bytes), "human": human }),
        Effect::State => json!({ "state": true }),
        Effect::Save(k, v) => json!({ "save": k, "value": v }),
        Effect::Ready => json!({ "ready": true }),
        Effect::FindPhone(on) => json!({ "findPhone": on }),
        Effect::LidClose => json!({ "lidClose": true }),
        Effect::CaseUnknown => json!({ "caseUnknown": true }),
        Effect::Fallen => json!({ "fallen": true }),
        Effect::Hearing(h) => json!({ "hearing": match h {
            HearingEv::Status(kind, st) => json!({ "t": "status", "kind": kind, "status": st }),
            HearingEv::Refused(st) => json!({ "t": "refused", "status": st }),
            HearingEv::EarScan(uid, d) => json!({ "t": "earScan", "uid": uid, "hex": hex(&d) }),
            HearingEv::Filter(uid, en, c) => json!({ "t": "filter", "uid": uid, "enhance": en,
                "curves": c.map(|(fs, l, r)| json!({ "fs": fs, "left": floats(&l), "right": floats(&r) })) }),
            HearingEv::ScanCurves(uid, (fs, l, r)) => json!({ "t": "scanCurves", "uid": uid, "fs": fs, "left": floats(&l), "right": floats(&r) }),
            HearingEv::Active(uid, name, v) => json!({ "t": "active", "uid": uid, "name": name, "values": v }),
            HearingEv::ActiveScan(uid, d) => json!({ "t": "activeScan", "uid": uid, "hex": hex(&d) }),
        } }),
    }).collect();
    Value::Array(list).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn effects_carry_hex_frames() {
        let t = effects_json(vec![Effect::Send(vec![0xAA, 0x07]), Effect::Ready]);
        assert_eq!(t, r#"[{"send":"AA07"},{"ready":true}]"#);
    }
}
