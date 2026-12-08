//! What every brand driver shares: the effects it gives the shell, and [`BudsDriver`], the interface the shells use.
//! A shell holds one driver for each brand and gives each link to the driver of its brand (docs/CORE-API.md).

use std::any::Any;

use serde_json::{json, Value};

use crate::model::Common;
use crate::samsung::models::{SPP_LEGACY, SPP_NEW};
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
    /// A bud gesture fired (OPPO push `0x0204 F1`): the side (1 left, 2 right), the gesture as the buds report it
    /// (0 single, 2 double, 3 triple, 4 hold, 7 and 8 slide) and the function it ran. The Android app uses it to
    /// tell which gesture sent the voice assistant command ("Open app").
    Gesture { side: u8, act: u8, func: u8 },
    /// The buds sent no byte within [`SILENT_AFTER_MS`] of the link opening: the service has no protocol behind it.
    /// The shell ends the link and tries another service. Once for each link.
    Silent,
}

/// How long a new link may stay without any byte from the buds. The buds answer the first frame in under a second.
pub const SILENT_AFTER_MS: u64 = 8000;

/// The brands that have a driver.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Brand {
    /// OPPO, OnePlus and realme: `oppo::driver`.
    Oppo,
    /// Anker Soundcore: `soundcore::driver`.
    Soundcore,
    /// Samsung Galaxy Buds: `samsung::driver`.
    Samsung,
}

/// The OPPO control services. 079A first: the one Buds 4 answers. 1107 for other models.
pub const OPPO_SERVICES: [u128; 2] = [0x0000079A_D102_11E1_9B23_00025B00A5A5, 0x00001107_D102_11E1_9B23_00025B00A5A5];

/// Plain SPP: the Soundcore fallback, and the OPPO fallback for some realme buds (issue #49).
pub const PLAIN_SPP: u128 = 0x00001101_0000_1000_8000_00805F9B34FB;

/// The Soundcore vendor services are `0CF12D31-FAC3-4553-BD80-D6832E7xxxxx`: the last digits differ per model
/// (OpenSCQ30, `soundcore.rs`).
fn is_soundcore_service(u: u128) -> bool { u >> 20 == 0x0CF12D31_FAC3_4553_BD80_D6832E7 }

impl Brand {
    /// Every brand, in the order [`detect`](Self::detect) tries them.
    ///
    /// `Brand::Samsung` joins this list when the shells have its pages: until then `detect` must not claim Galaxy
    /// Buds, or a shell would open a link it has no screen for. [`from_id`](Self::from_id) finds it already.
    pub const ALL: [Brand; 2] = [Brand::Soundcore, Brand::Oppo];

    /// A new driver for this brand. The OPPO driver starts with the default settings.
    pub fn driver(self) -> Box<dyn BudsDriver> {
        match self {
            Brand::Oppo => Box::new(Watched::new(crate::oppo::driver::Driver::new(Default::default()))),
            Brand::Soundcore => Box::new(Watched::new(crate::soundcore::driver::Driver::new())),
            Brand::Samsung => Box::new(Watched::new(crate::samsung::driver::Driver::new())),
        }
    }

    /// The brand's name in the shells and in JSON.
    pub fn id(self) -> &'static str {
        match self {
            Brand::Oppo => "oppo",
            Brand::Soundcore => "soundcore",
            Brand::Samsung => "samsung",
        }
    }

    /// The brand with this id: every brand that has a driver, also one that is not in [`ALL`](Self::ALL) yet.
    pub fn from_id(id: &str) -> Option<Brand> {
        Self::ALL.into_iter().chain([Brand::Samsung]).find(|b| b.id() == id)
    }

    /// This brand's control services in the system's cached service list.
    fn owns(self, u: u128) -> bool {
        match self {
            Brand::Oppo => OPPO_SERVICES.contains(&u),
            Brand::Soundcore => is_soundcore_service(u),
            Brand::Samsung => u == SPP_NEW || u == SPP_LEGACY,
        }
    }

    /// A name that only this brand's buds have.
    fn named(self, name: &str) -> bool {
        let prefix = |p: &str| name.trim().get(..p.len()).is_some_and(|n| n.eq_ignore_ascii_case(p));
        match self {
            Brand::Oppo => false,
            Brand::Soundcore => prefix("soundcore"),
            // Buds2 and later can carry a name of their own, so a name is a hint, not a proof.
            Brand::Samsung => {
                name.to_ascii_lowercase().contains("galaxy buds")
                    || ["Buds2", "Buds3", "Buds4", "Buds FE", "Buds Core"].into_iter().any(prefix)
            }
        }
    }

    /// The brand of buds from the services the system lists for them and their name. None: no brand claims them;
    /// the shell can still try OPPO, which has no name rule and some buds of which list no service.
    pub fn detect(services: &[u128], name: &str) -> Option<Brand> {
        Self::ALL.into_iter().find(|b| services.iter().any(|&u| b.owns(u)) || b.named(name))
    }

    /// The services a connect tries, in order, from the ones the buds list (`offered`, empty when unknown).
    /// OPPO: its two services, then plain SPP when the buds list services but neither of them (issue #49).
    /// Plain SPP on OnePlus buds opens a link that never answers: [`Effect::Silent`] ends it, and the shell skips that
    /// service on the next try.
    /// Soundcore: its vendor services, else plain SPP. Buds with a vendor service do not answer on SPP (OpenSCQ30).
    /// Samsung: the new service (Buds2 and later), else the legacy one (Buds 2019), else plain SPP (Buds+, Live, Pro).
    pub fn services(self, offered: &[u128]) -> Vec<u128> {
        match self {
            Brand::Oppo => {
                let plain_only = !offered.is_empty() && !offered.iter().any(|u| OPPO_SERVICES.contains(u));
                OPPO_SERVICES.into_iter().chain(plain_only.then_some(PLAIN_SPP)).collect()
            }
            Brand::Soundcore => {
                let own: Vec<u128> = offered.iter().copied().filter(|&u| self.owns(u)).collect();
                if own.is_empty() { vec![PLAIN_SPP] } else { own }
            }
            Brand::Samsung => {
                let pick = [SPP_NEW, SPP_LEGACY].into_iter().find(|u| offered.contains(u));
                vec![pick.unwrap_or(PLAIN_SPP)]
            }
        }
    }
}

/// A driver with a silent-link watch: it gives [`Effect::Silent`] when no byte arrives within [`SILENT_AFTER_MS`]
/// after `connected`. One watch for every brand; the drivers do not know it. `as_any_mut` gives the inner driver.
pub struct Watched<D: BudsDriver> {
    inner: D,
    /// The time the link is silent, until the first byte arrives.
    deadline: Option<u64>,
}

impl<D: BudsDriver> Watched<D> {
    pub fn new(inner: D) -> Self { Watched { inner, deadline: None } }

    fn watch(&mut self, now: u64, mut out: Vec<Effect>) -> Vec<Effect> {
        if self.deadline.is_some_and(|d| now >= d) {
            self.deadline = None;
            out.push(Effect::Log { dir: "NOTE", bytes: Vec::new(),
                human: Some(format!("No byte from the buds in {} s: the link is silent", SILENT_AFTER_MS / 1000)) });
            out.push(Effect::Silent);
        }
        out
    }
}

impl<D: BudsDriver + 'static> BudsDriver for Watched<D> {
    fn brand(&self) -> Brand { self.inner.brand() }
    fn connected(&mut self, now: u64, name: String) -> Vec<Effect> {
        self.deadline = Some(now + SILENT_AFTER_MS);
        self.inner.connected(now, name)
    }
    fn on_bytes(&mut self, now: u64, unix: u32, data: &[u8]) -> Vec<Effect> {
        if !data.is_empty() { self.deadline = None; }
        self.inner.on_bytes(now, unix, data)
    }
    fn command(&mut self, now: u64, cmd: &Value) -> Option<Vec<Effect>> { self.inner.command(now, cmd) }
    fn tick(&mut self, now: u64) -> Vec<Effect> {
        let out = self.inner.tick(now);
        self.watch(now, out)
    }
    fn disconnected(&mut self, now: u64) -> Vec<Effect> {
        self.deadline = None;
        self.inner.disconnected(now)
    }
    fn next_wake(&self) -> Option<u64> { [self.inner.next_wake(), self.deadline].into_iter().flatten().min() }
    fn common(&self) -> Common { self.inner.common() }
    fn app_state(&self) -> Value { self.inner.app_state() }
    fn case_stand_in(&mut self, now: u64, level: u8, charging: bool) -> Vec<Effect> { self.inner.case_stand_in(now, level, charging) }
    fn as_any_mut(&mut self) -> &mut dyn Any { self.inner.as_any_mut() }
}

/// A UUID as text: "0000079A-D102-11E1-9B23-00025B00A5A5", any case, dashes optional.
pub fn parse_uuid(t: &str) -> Option<u128> {
    let hex: String = t.chars().filter(|c| *c != '-').collect();
    if hex.len() != 32 { return None; }
    u128::from_str_radix(&hex, 16).ok()
}

/// A UUID as Android and Windows write it: upper case with dashes.
pub fn uuid_text(u: u128) -> String {
    let h = format!("{u:032X}");
    format!("{}-{}-{}-{}-{}", &h[..8], &h[8..12], &h[12..16], &h[16..20], &h[20..])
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
        Effect::Silent => json!({ "silent": true }),
        Effect::Gesture { side, act, func } => json!({ "gesture": { "side": side, "act": act, "func": func } }),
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

    const A40: &str = "0cf12d31-fac3-4553-bd80-d6832e7e6b2c";

    #[test]
    fn brand_from_services_and_name() {
        let a40 = parse_uuid(A40).unwrap();
        assert_eq!(Brand::detect(&[a40], "Liberty 5"), Some(Brand::Soundcore));
        assert_eq!(Brand::detect(&[], "soundcore Space A40"), Some(Brand::Soundcore));
        assert_eq!(Brand::detect(&[OPPO_SERVICES[0]], "OnePlus Buds 4"), Some(Brand::Oppo));
        assert_eq!(Brand::detect(&[PLAIN_SPP], "realme Buds T100"), None);
        assert_eq!(Brand::from_id("soundcore"), Some(Brand::Soundcore));
        assert_eq!(Brand::from_id("sony"), None);
    }

    #[test]
    fn services_of_a_connect() {
        let a40 = parse_uuid(A40).unwrap();
        assert_eq!(Brand::Soundcore.services(&[a40, PLAIN_SPP]), vec![a40]);
        assert_eq!(Brand::Soundcore.services(&[PLAIN_SPP]), vec![PLAIN_SPP]);
        assert_eq!(Brand::Oppo.services(&[]), OPPO_SERVICES.to_vec());
        assert_eq!(Brand::Oppo.services(&[OPPO_SERVICES[1]]), OPPO_SERVICES.to_vec());
        assert_eq!(Brand::Oppo.services(&[PLAIN_SPP]), vec![OPPO_SERVICES[0], OPPO_SERVICES[1], PLAIN_SPP]);
    }

    #[test]
    fn samsung_rules() {
        let b = Brand::Samsung;
        assert!(b.owns(SPP_NEW) && b.owns(SPP_LEGACY) && !b.owns(PLAIN_SPP));
        assert!(!b.owns(OPPO_SERVICES[0]));
        for n in ["Galaxy Buds2 Pro (1A2B)", "Galaxy Buds+ (1234)", "Buds2", "buds3 pro", "Buds4 Pro", "Buds FE", "Buds Core"] {
            assert!(b.named(n), "{n}");
        }
        for n in ["OnePlus Buds 4", "soundcore Liberty 5", "Buds Pro", "My buds", ""] {
            assert!(!b.named(n), "{n}");
        }
        assert_eq!(b.services(&[PLAIN_SPP, SPP_NEW, SPP_LEGACY]), vec![SPP_NEW]);
        assert_eq!(b.services(&[PLAIN_SPP, SPP_LEGACY]), vec![SPP_LEGACY]);
        assert_eq!(b.services(&[PLAIN_SPP]), vec![PLAIN_SPP]);
        assert_eq!(b.services(&[]), vec![PLAIN_SPP]);
        assert_eq!(b.id(), "samsung");
        assert_eq!(Brand::from_id("samsung"), Some(Brand::Samsung));
        // Not in ALL yet: `detect` leaves Galaxy Buds to the shells' fallback.
        assert_eq!(Brand::detect(&[SPP_NEW], "Galaxy Buds2 (1)"), None);
        assert_eq!(b.driver().brand(), Brand::Samsung);
    }

    fn silent(e: &[Effect]) -> usize { e.iter().filter(|e| matches!(e, Effect::Silent)).count() }

    #[test]
    fn a_silent_link_is_reported_once_for_every_brand() {
        for b in [Brand::Oppo, Brand::Soundcore, Brand::Samsung] {
            let mut d = b.driver();
            d.connected(100, "X".into());
            assert!(d.next_wake().is_some_and(|t| t <= 100 + SILENT_AFTER_MS), "{b:?}");
            assert_eq!(silent(&d.tick(100 + SILENT_AFTER_MS - 1)), 0, "{b:?}");
            assert_eq!(silent(&d.tick(100 + SILENT_AFTER_MS)), 1, "{b:?}");
            assert_eq!(silent(&d.tick(100 + SILENT_AFTER_MS + 500)), 0, "{b:?}");
        }
    }

    #[test]
    fn a_byte_from_the_buds_ends_the_watch() {
        for b in [Brand::Oppo, Brand::Soundcore, Brand::Samsung] {
            let mut d = b.driver();
            d.connected(0, "X".into());
            d.on_bytes(1000, 0, &[0xAA]);
            assert_eq!(silent(&d.tick(SILENT_AFTER_MS + 1)), 0, "{b:?}");
        }
    }

    #[test]
    fn a_new_link_restarts_the_watch_and_a_drop_clears_it() {
        let mut d = Brand::Oppo.driver();
        d.connected(0, "X".into());
        d.disconnected(10);
        assert_eq!(silent(&d.tick(SILENT_AFTER_MS + 1)), 0);
        d.connected(20_000, "X".into());
        assert_eq!(silent(&d.tick(20_000 + SILENT_AFTER_MS)), 1);
    }

    #[test]
    fn the_watch_keeps_the_inner_driver_reachable() {
        let mut d = Brand::Oppo.driver();
        assert!(d.as_any_mut().downcast_mut::<crate::oppo::driver::Driver>().is_some());
    }

    #[test]
    fn uuid_text_round_trip() {
        assert_eq!(uuid_text(OPPO_SERVICES[0]), "0000079A-D102-11E1-9B23-00025B00A5A5");
        assert_eq!(parse_uuid(&uuid_text(PLAIN_SPP)), Some(PLAIN_SPP));
        assert_eq!(parse_uuid("xyz"), None);
    }

    #[test]
    fn effects_carry_hex_frames() {
        let t = effects_json(vec![Effect::Send(vec![0xAA, 0x07]), Effect::Ready]);
        assert_eq!(t, r#"[{"send":"AA07"},{"ready":true}]"#);
    }
}
