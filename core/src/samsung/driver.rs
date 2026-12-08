//! The Samsung driver: sans-IO, the same shape as the Soundcore driver (docs/CORE-API.md). The facts come from
//! GalaxyBudsClient (GPL-3.0) and Gadgetbridge (AGPL-3.0); docs/SAMSUNG-PROTOCOL.md has them with their sources.
//!
//! Connect: the driver sends nothing. The buds push their status (0x60, 0x61) on connect and on every change.
//! The first 0x61 of a link gets one MANAGER_INFO; without it some buds stay quiet. The model comes from the
//! Bluetooth name, so a renamed pair of Buds2 or later shows battery and wear only.
//!
//! Every write is read back: a command changes no state. The state changes when the buds answer: an ack (0x42) with
//! the value now in force, a push (0x77, 0x81, 0x9B) or the next 0x61.

use super::models::{self, Layout, Model};
use super::msg::{self, id, Msg, Noise, Status};
use super::packet::{encode, encode_in, Frame, Framing, Reader};
use crate::feature_sync::ACK_MS;
use crate::model::{Common, Level};
use serde_json::{json, Value};

pub use crate::driver::Effect;

/// The noise control keys this driver gives (`Common::noise`). The first three are the Soundcore keys.
pub const NOISE_OFF: &str = "Off";
pub const NOISE_TRANSPARENCY: &str = "Transparency";
pub const NOISE_ANC: &str = "ANC";
pub const NOISE_ADAPTIVE: &str = "Adaptive";

/// The equalizer presets, by their number: 0 is off.
pub const EQ_PRESETS: [&str; 6] = ["Off", "Bass boost", "Soft", "Dynamic", "Clear", "Treble boost"];

/// MANAGER_INFO: client type 1, then 2 for a phone that is not a Samsung, then the Android SDK number. The third
/// byte is the one GalaxyBudsClient sends on every platform (its default, 34).
const MANAGER_INFO: [u8; 3] = [1, 2, 34];

/// The type byte of an EQ off write on the Galaxy Buds (2019) when the buds reported none: the normal set, "dynamic".
const LEGACY_EQ_DEFAULT_TYPE: u8 = 7;

pub enum Cmd {
    /// A noise control key.
    Anc(String),
    LowLatency(bool),
    /// An equalizer preset: 0 off, 1 to 5 ([`EQ_PRESETS`]).
    Eq(u8),
    /// Find My Earbuds: start or stop the ring.
    Find(bool),
}

pub struct Driver {
    reader: Reader,
    common: Common,
    model: Option<&'static Model>,
    /// The framing of the last packet, for a link whose model is unknown.
    framing: Framing,
    rev: u8,
    noise: Option<Noise>,
    /// When `Common::noise_pending` gives up: the buds did not report the picked mode in `ACK_MS`.
    noise_deadline: Option<u64>,
    ambient_volume: Option<u8>,
    eq: Option<u8>,
    eq_type: Option<u8>,
    touch_lock: Option<bool>,
    finding: bool,
    manager_sent: bool,
    ready: bool,
    out: Vec<Effect>,
}

impl Default for Driver {
    fn default() -> Self {
        Driver {
            reader: Reader::new(), common: Common::default(), model: None, framing: Framing::Plus, rev: 0, noise: None, noise_deadline: None,
            ambient_volume: None, eq: None, eq_type: None, touch_lock: None, finding: false, manager_sent: false,
            ready: false, out: Vec::new(),
        }
    }
}

fn noise_key(n: Noise) -> &'static str {
    match n {
        Noise::Off => NOISE_OFF,
        Noise::Anc => NOISE_ANC,
        Noise::Ambient => NOISE_TRANSPARENCY,
        Noise::Adaptive => NOISE_ADAPTIVE,
    }
}

fn noise_of(key: &str) -> Option<Noise> {
    Some(match key {
        NOISE_OFF => Noise::Off,
        NOISE_TRANSPARENCY => Noise::Ambient,
        NOISE_ADAPTIVE => Noise::Adaptive,
        k if k.starts_with(NOISE_ANC) => Noise::Anc,
        _ => return None,
    })
}

impl Driver {
    pub fn new() -> Self { Self::default() }

    pub fn common(&self) -> Common { self.common.clone() }
    pub fn model(&self) -> Option<&'static Model> { self.model }
    pub fn next_wake(&self) -> Option<u64> { self.noise_deadline }

    pub fn connected(&mut self, _now: u64, name: String) -> Vec<Effect> {
        let model = models::by_name(&name);
        *self = Driver { model, framing: model.map_or(Framing::Plus, Model::framing), ..Driver::new() };
        self.common = Common { connected: true, name, ..Default::default() };
        if let Some(m) = model {
            let c = &mut self.common;
            c.model_id = Some(m.id.into());
            c.noise_modes = m.noise_modes().into_iter().map(String::from).collect();
            if c.noise_modes.len() > 1 { c.features.insert("anc"); }
            if m.low_latency { c.features.insert("game"); }
            c.features.insert("eq");
            c.features.insert("find");
        } else {
            self.note(format!("no Galaxy Buds model for the name {:?}", self.common.name));
        }
        self.out.push(Effect::State);
        std::mem::take(&mut self.out)
    }

    pub fn disconnected(&mut self, _now: u64) -> Vec<Effect> {
        *self = Driver::new();
        vec![Effect::State]
    }

    pub fn tick(&mut self, now: u64) -> Vec<Effect> {
        if self.noise_deadline.is_some_and(|t| now >= t) {
            self.noise_deadline = None;
            self.common.noise_pending = None;
            return vec![Effect::State];
        }
        Vec::new()
    }

    pub fn command(&mut self, now: u64, c: Cmd) -> Vec<Effect> {
        let mut state = false;
        match c {
            Cmd::Anc(key) => if self.set_noise(&key) {
                // The canonical key, so the buds' report of it compares equal.
                self.common.noise_pending = noise_of(&key).map(|n| noise_key(n).into());
                self.noise_deadline = Some(now + ACK_MS);
                state = true;
            },
            Cmd::LowLatency(on) => match self.model {
                Some(m) if m.low_latency => self.send(id::LOW_LATENCY, &[on as u8]),
                _ => self.note("low latency: the model has none".into()),
            },
            Cmd::Eq(p) => self.set_eq(p),
            Cmd::Find(true) => match self.model {
                Some(m) => self.send(m.find_start(self.rev), &[]),
                None => self.note("find: no model".into()),
            },
            Cmd::Find(false) => self.send(id::FIND_STOP, &[]),
        }
        // No buds state changes here: the buds' answer does it. A noise pick shows as pending.
        if state { self.out.push(Effect::State); }
        std::mem::take(&mut self.out)
    }

    pub fn on_bytes(&mut self, _now: u64, data: &[u8]) -> Vec<Effect> {
        let mut changed = false;
        for f in self.reader.push(data) {
            match f {
                Frame::Bad(b) => self.out.push(Effect::Log { dir: "DISCARDED RX", bytes: b, human: None }),
                Frame::Packet(p) => {
                    self.framing = p.framing;
                    self.out.push(Effect::Log {
                        dir: "RX", bytes: encode_in(p.framing, p.id, &p.payload), human: Some(format!("{:02X}", p.id)),
                    });
                    changed |= self.packet(msg::decode(self.model.map(|m| m.layout), &p));
                }
            }
        }
        if changed { self.out.push(Effect::State); }
        std::mem::take(&mut self.out)
    }

    fn send(&mut self, msg_id: u8, payload: &[u8]) {
        let frame = encode(self.framing, msg_id, payload);
        self.out.push(Effect::Log { dir: "TX", bytes: frame.clone(), human: Some(format!("{msg_id:02X}")) });
        self.out.push(Effect::Send(frame));
    }

    fn note(&mut self, text: String) {
        self.out.push(Effect::Log { dir: "NOTE", bytes: Vec::new(), human: Some(text) });
    }

    fn layout(&self) -> Option<Layout> { self.model.map(|m| m.layout) }

    /// One decoded message. True when the state changed.
    fn packet(&mut self, m: Msg) -> bool {
        match m {
            Msg::Status(s) => self.apply(s),
            Msg::Extended(s) => {
                let changed = self.apply(s);
                if !self.manager_sent {
                    self.manager_sent = true;
                    self.send(id::MANAGER_INFO, &MANAGER_INFO);
                }
                if !self.ready {
                    self.ready = true;
                    self.out.push(Effect::Ready);
                }
                changed
            }
            Msg::Noise(b) => match Noise::from_mode(b) {
                Some(n) => self.set_noise_state(n),
                None => { self.note(format!("noise mode {b}")); false }
            },
            Msg::Ambient(on) => {
                if self.model.is_some_and(|m| !m.ambient) { return false; }
                if on { self.set_noise_state(Noise::Ambient) }
                else if self.noise == Some(Noise::Ambient) { self.set_noise_state(Noise::Off) }
                else { false }
            }
            Msg::Anc(on) => {
                if self.layout() != Some(Layout::Live) { return false; }
                if on { self.set_noise_state(Noise::Anc) }
                else if self.noise == Some(Noise::Anc) { self.set_noise_state(Noise::Off) }
                else { false }
            }
            Msg::TouchLock(l) => { self.touch_lock = Some(l); true }
            Msg::Ack { id, values } => self.ack(id, &values),
            Msg::Resp { id, result } => {
                if result != 0 { self.note(format!("command {id:02X} failed with result {result}")); return false; }
                self.find_state(id)
            }
            Msg::FindStop => self.find_state(id::FIND_STOP),
            Msg::Other(i) => { self.note(format!("unknown message {i:02X}")); false }
        }
    }

    /// The ring state from a find message the buds took or pushed.
    fn find_state(&mut self, msg_id: u8) -> bool {
        let now = match msg_id {
            id::FIND_START | id::FIND_START_WORN => true,
            id::FIND_STOP => false,
            _ => return false,
        };
        std::mem::replace(&mut self.finding, now) != now
    }

    /// An ack: the command id and the value now in force.
    fn ack(&mut self, msg_id: u8, v: &[u8]) -> bool {
        let layout = self.layout();
        let on = v.first().map(|&b| b == 1);
        match (msg_id, on) {
            (id::NOISE_CONTROLS, _) => match v.first().and_then(|&b| Noise::from_mode(b)) {
                Some(n) => self.set_noise_state(n),
                None => false,
            },
            (id::SET_ANC, Some(on)) => self.set_noise_state(if on { Noise::Anc } else { Noise::Off }),
            (id::SET_AMBIENT, Some(on)) => self.set_noise_state(if on { Noise::Ambient } else { Noise::Off }),
            (id::LOW_LATENCY, Some(on)) if layout != Some(Layout::Legacy) => {
                std::mem::replace(&mut self.common.low_latency, Some(on)) != Some(on)
            }
            (id::EQUALIZER, _) => {
                let (eq, ty) = match (layout, v) {
                    (Some(Layout::Legacy), &[on, ty, ..]) => (msg::legacy_eq_of(on, ty), Some(ty)),
                    (Some(Layout::Legacy), _) => return false,
                    (_, &[p, ..]) if p <= 5 => (p, None),
                    _ => return false,
                };
                self.eq_type = ty.or(self.eq_type);
                std::mem::replace(&mut self.eq, Some(eq)) != Some(eq)
            }
            (id::FIND_START | id::FIND_START_WORN | id::FIND_STOP, _) => self.find_state(msg_id),
            _ => false,
        }
    }

    fn set_noise_state(&mut self, n: Noise) -> bool {
        // The buds report the picked mode: the pick is settled. Another mode (between quick taps) keeps it.
        let settled = self.common.noise_pending.as_deref() == Some(noise_key(n));
        if settled {
            self.common.noise_pending = None;
            self.noise_deadline = None;
        }
        if self.noise == Some(n) { return settled; }
        self.noise = Some(n);
        self.common.noise = Some(noise_key(n).into());
        true
    }

    fn set_battery(&mut self, i: usize, raw: u8, charging: Option<bool>) {
        let was = self.common.battery[i].is_some_and(|b| b.charging);
        // Above 100, and 0, mean unknown (0: a bud out of reach, a case that has not reported).
        self.common.battery[i] = (1..=100).contains(&raw).then(|| Level {
            value: raw, max: 100, charging: charging.unwrap_or(was),
        });
    }

    fn apply(&mut self, s: Status) -> bool {
        let before = (self.common.clone(), self.noise, self.ambient_volume, self.eq, self.eq_type, self.touch_lock);
        if let Some(r) = s.rev { self.rev = r; }
        for (i, raw) in s.battery.iter().enumerate() {
            if let Some(raw) = *raw { self.set_battery(i, raw, s.charging.map(|c| c[i])); }
        }
        if let Some(w) = s.wear { self.common.wear = w; }
        if let Some(n) = s.noise { self.set_noise_state(n); }
        self.ambient_volume = s.ambient_volume.or(self.ambient_volume);
        if let Some(l) = s.low_latency { self.common.low_latency = Some(l); }
        self.eq = s.eq.or(self.eq);
        self.eq_type = s.eq_type.or(self.eq_type);
        self.touch_lock = s.touch_lock.or(self.touch_lock);
        before != (self.common.clone(), self.noise, self.ambient_volume, self.eq, self.eq_type, self.touch_lock)
    }

    /// True when the write went out.
    fn set_noise(&mut self, key: &str) -> bool {
        let Some(m) = self.model else { self.note("noise control: no model".into()); return false };
        let Some(n) = noise_of(key).filter(|n| m.noise_modes().contains(&noise_key(*n))) else {
            self.note(format!("noise control {key:?}: the model has no such mode"));
            return false;
        };
        match m.layout {
            Layout::Legacy | Layout::Plus => self.send(id::SET_AMBIENT, &[(n == Noise::Ambient) as u8]),
            Layout::Live => self.send(id::SET_ANC, &[(n == Noise::Anc) as u8]),
            _ => self.send(id::NOISE_CONTROLS, &[n.mode()]),
        }
        true
    }

    fn set_eq(&mut self, p: u8) {
        let Some(m) = self.model else { return self.note("equalizer: no model".into()) };
        if p > 5 { return self.note(format!("equalizer preset {p}")); }
        if m.layout == Layout::Legacy {
            // The Galaxy Buds (2019): on or off, then a type. Types 5 to 9 are the normal set.
            if p == 0 { self.send(id::EQUALIZER, &[0, self.eq_type.unwrap_or(LEGACY_EQ_DEFAULT_TYPE)]) }
            else { self.send(id::EQUALIZER, &[1, 4 + p]) }
        } else {
            self.send(id::EQUALIZER, &[p]);
        }
    }

    /// The driver's own state for the apps (`app_json::state`, key `ss`).
    pub fn state_json(&self) -> Value {
        let m = self.model;
        json!({
            "model": m.map(|m| m.id),
            "modelName": m.map(|m| m.name),
            "rev": self.rev,
            "ambientVolume": self.ambient_volume,
            "ambientMax": m.map(|m| m.max_ambient),
            "eq": self.eq,
            "eqPresets": EQ_PRESETS,
            "touchLock": self.touch_lock,
            "finding": self.finding,
            // The buds ring while worn: the app can warn before it starts the ring.
            "findWorn": m.is_some_and(|m| m.find_start(self.rev) == id::FIND_START_WORN),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::samsung::msg::tests::*;

    fn sent(e: &[Effect]) -> Vec<Vec<u8>> {
        e.iter().filter_map(|e| if let Effect::Send(b) = e { Some(b.clone()) } else { None }).collect()
    }

    fn rx(d: &mut Driver, id: u8, payload: &[u8]) -> Vec<Effect> {
        d.on_bytes(0, &encode_in(d.framing, id, payload))
    }

    fn link(name: &str, hex: &str) -> Driver {
        let mut d = Driver::new();
        d.connected(0, name.into());
        d.on_bytes(0, &crate::driver::unhex(hex));
        d
    }

    #[test]
    fn connect_sends_nothing_and_the_first_status_sends_manager_info_once() {
        let mut d = Driver::new();
        assert!(sent(&d.connected(0, "Galaxy Buds2 Pro (1A2B)".into())).is_empty());
        let e = d.on_bytes(0, &crate::driver::unhex(BUDS2PRO_REV13));
        assert_eq!(sent(&e), [encode(Framing::Plus, 0x88, &[1, 2, 34])]);
        assert!(e.iter().any(|e| matches!(e, Effect::Ready)));
        let e = d.on_bytes(0, &crate::driver::unhex(BUDS2PRO_REV13));
        assert!(sent(&e).is_empty());
        // A new link sends it again.
        d.disconnected(0);
        d.connected(0, "Galaxy Buds2 Pro (1A2B)".into());
        assert_eq!(sent(&d.on_bytes(0, &crate::driver::unhex(BUDS2PRO_REV13))).len(), 1);
    }

    #[test]
    fn the_legacy_buds_answer_in_their_framing() {
        let mut d = Driver::new();
        d.connected(0, "Galaxy Buds (1234)".into());
        let e = d.on_bytes(0, &crate::driver::unhex(BUDS_REV3));
        assert_eq!(sent(&e), [encode(Framing::Legacy, 0x88, &[1, 2, 34])]);
        assert_eq!(sent(&e)[0][0], 0xFE);
    }

    #[test]
    fn common_from_a_capture() {
        let d = link("Galaxy Buds Pro (1234)", PRO_REV10);
        let c = d.common();
        assert!(c.connected);
        assert_eq!(c.model_id.as_deref(), Some("SM-R190"));
        assert_eq!(c.battery[0].map(|l| l.value), Some(89));
        assert_eq!(c.battery[2].map(|l| (l.value, l.max)), Some((100, 100)));
        assert_eq!(c.wear, [crate::model::Wear::InEar, crate::model::Wear::InCase]);
        assert_eq!(c.noise.as_deref(), Some("Off"));
        assert_eq!(c.noise_modes, ["Off", "Transparency", "ANC"]);
        assert_eq!(c.low_latency, Some(false));
        assert!(["anc", "game", "eq", "find"].iter().all(|k| c.features.contains(k)));
        // A case level above 100 is unknown.
        assert_eq!(link("Galaxy Buds+ (1234)", PLUS_REV13).common().battery[2], None);
        assert_eq!(link("Galaxy Buds+ (1234)", PLUS_REV13).common().battery[0].map(|l| l.value), Some(87));
    }

    #[test]
    fn charging_comes_from_the_status() {
        let mut d = link("Galaxy Buds2 (1234)", BUDS2_REV10);
        assert_eq!(d.common().battery[2].map(|l| l.charging), Some(false));
        rx(&mut d, 0x60, &[10, 100, 100, 1, 1, 0x33, 51, 0b0001_0001]);
        let c = d.common();
        assert_eq!([c.battery[0], c.battery[1], c.battery[2]].map(|l| l.is_some_and(|l| l.charging)), [true, false, true]);
    }

    #[test]
    fn model_without_a_name_match_reads_the_shared_head() {
        let d = link("My buds", BUDS2_REV10);
        let c = d.common();
        assert_eq!(c.model_id, None);
        assert!(c.features.is_empty());
        assert_eq!(c.battery[2].map(|l| l.value), Some(51));
    }

    fn cmd(d: &mut Driver, c: Cmd) -> Vec<Vec<u8>> { sent(&d.command(0, c)) }
    fn f(id: u8, p: &[u8]) -> Vec<u8> { encode(Framing::Plus, id, p) }

    #[test]
    fn noise_commands_per_family() {
        let mut pro = link("Galaxy Buds2 Pro (1)", BUDS2PRO_REV13);
        assert_eq!(cmd(&mut pro, Cmd::Anc("ANC".into())), [f(0x78, &[1])]);
        assert_eq!(cmd(&mut pro, Cmd::Anc("Transparency".into())), [f(0x78, &[2])]);
        assert_eq!(cmd(&mut pro, Cmd::Anc("Off".into())), [f(0x78, &[0])]);
        // No adaptive mode on the Buds2 Pro: no write.
        assert!(cmd(&mut pro, Cmd::Anc("Adaptive".into())).is_empty());
        let mut b4 = link("Galaxy Buds4 Pro (1)", BUDS4PRO_REV4);
        assert_eq!(cmd(&mut b4, Cmd::Anc("Adaptive".into())), [f(0x78, &[3])]);
        let mut live = link("Galaxy Buds Live (1)", LIVE_REV9);
        assert_eq!(cmd(&mut live, Cmd::Anc("ANC".into())), [f(0x98, &[1])]);
        assert_eq!(cmd(&mut live, Cmd::Anc("Off".into())), [f(0x98, &[0])]);
        assert!(cmd(&mut live, Cmd::Anc("Transparency".into())).is_empty());
        let mut plus = link("Galaxy Buds+ (1)", PLUS_REV13);
        assert_eq!(cmd(&mut plus, Cmd::Anc("Transparency".into())), [f(0x80, &[1])]);
        assert_eq!(cmd(&mut plus, Cmd::Anc("Off".into())), [f(0x80, &[0])]);
        assert!(cmd(&mut plus, Cmd::Anc("ANC".into())).is_empty());
    }

    #[test]
    fn low_latency_eq_and_find_frames() {
        let mut plus = link("Galaxy Buds+ (1)", PLUS_REV13);
        assert_eq!(cmd(&mut plus, Cmd::LowLatency(true)), [f(0x85, &[1])]);
        assert_eq!(cmd(&mut plus, Cmd::Eq(0)), [f(0x86, &[0])]);
        assert_eq!(cmd(&mut plus, Cmd::Eq(5)), [f(0x86, &[5])]);
        assert!(cmd(&mut plus, Cmd::Eq(6)).is_empty());
        assert_eq!(cmd(&mut plus, Cmd::Find(true)), [f(0xA0, &[])]);
        assert_eq!(cmd(&mut plus, Cmd::Find(false)), [f(0xA1, &[])]);
        assert_eq!(f(0xA0, &[]), crate::driver::unhex("fd0300a0eab5dd"));
        // The 2019 buds: no low latency; the equalizer is on/off and a type; legacy frames.
        let mut old = link("Galaxy Buds (1)", BUDS_REV3);
        assert!(cmd(&mut old, Cmd::LowLatency(true)).is_empty());
        assert_eq!(cmd(&mut old, Cmd::Eq(2)), [encode(Framing::Legacy, 0x86, &[1, 6])]);
        // Off keeps the type the buds reported (7).
        assert_eq!(cmd(&mut old, Cmd::Eq(0)), [encode(Framing::Legacy, 0x86, &[0, 7])]);
        assert_eq!(cmd(&mut old, Cmd::Find(true)), [encode(Framing::Legacy, 0xA0, &[])]);
    }

    #[test]
    fn find_start_uses_the_worn_message_by_revision() {
        let mut b2 = link("Galaxy Buds2 (1)", BUDS2_REV10);
        assert_eq!(cmd(&mut b2, Cmd::Find(true)), [f(0xA6, &[])]);
        let mut b3 = Driver::new();
        b3.connected(0, "Galaxy Buds3 (1)".into());
        assert_eq!(cmd(&mut b3, Cmd::Find(true)), [f(0xA6, &[])]);
        let mut pro2 = link("Galaxy Buds2 Pro (1)", BUDS2PRO_REV13);
        assert_eq!(cmd(&mut pro2, Cmd::Find(true)), [f(0xA6, &[])]);
        // Revision 3 of the Buds2 Pro rings in the case too: 0xA0.
        let mut old = Driver::new();
        old.connected(0, "Galaxy Buds2 Pro (1)".into());
        old.rev = 3;
        assert_eq!(cmd(&mut old, Cmd::Find(true)), [f(0xA0, &[])]);
    }

    #[test]
    fn a_write_changes_nothing_until_the_buds_answer() {
        let mut d = link("Galaxy Buds2 Pro (1)", BUDS2PRO_REV13);
        let before = d.common();
        // The pick shows as pending; the buds' own state stays.
        assert!(d.command(0, Cmd::Anc("ANC".into())).iter().any(|e| matches!(e, Effect::State)));
        assert_eq!(d.common().noise_pending.as_deref(), Some("ANC"));
        d.command(0, Cmd::LowLatency(true));
        d.command(0, Cmd::Eq(3));
        assert_eq!(d.common(), Common { noise_pending: Some("ANC".into()), ..before });
        assert_eq!(d.state_json()["eq"], 1);
        // The acks bring the values.
        rx(&mut d, 0x42, &[0x78, 1]);
        assert_eq!(d.common().noise.as_deref(), Some("ANC"));
        assert_eq!(d.common().noise_pending, None, "the report settles the pick");
        rx(&mut d, 0x42, &[0x85, 1]);
        assert_eq!(d.common().low_latency, Some(true));
        rx(&mut d, 0x42, &[0x86, 3]);
        assert_eq!(d.state_json()["eq"], 3);
        // A push changes the mode, and the next 0x61 sets the truth again.
        let e = rx(&mut d, 0x77, &[2]);
        assert!(e.iter().any(|e| matches!(e, Effect::State)));
        assert_eq!(d.common().noise.as_deref(), Some("Transparency"));
        d.on_bytes(0, &crate::driver::unhex(BUDS2PRO_REV13));
        assert_eq!(d.common().noise.as_deref(), Some("Off"));
    }

    #[test]
    fn an_ack_with_a_different_value_wins_over_the_request() {
        let mut d = link("Galaxy Buds2 (1)", BUDS2_REV10);
        d.command(0, Cmd::Anc("Off".into()));
        // The buds refuse and report ANC still on.
        rx(&mut d, 0x42, &[0x78, 1]);
        assert_eq!(d.common().noise.as_deref(), Some("ANC"));
    }

    #[test]
    fn pushes_of_the_other_families() {
        let mut live = link("Galaxy Buds Live (1)", LIVE_REV9);
        assert_eq!(live.common().noise.as_deref(), Some("ANC"));
        rx(&mut live, 0x9B, &[0]);
        assert_eq!(live.common().noise.as_deref(), Some("Off"));
        rx(&mut live, 0x42, &[0x98, 1]);
        assert_eq!(live.common().noise.as_deref(), Some("ANC"));
        let mut plus = link("Galaxy Buds+ (1)", PLUS_REV13);
        rx(&mut plus, 0x81, &[1]);
        assert_eq!(plus.common().noise.as_deref(), Some("Transparency"));
        rx(&mut plus, 0x81, &[0]);
        assert_eq!(plus.common().noise.as_deref(), Some("Off"));
        rx(&mut plus, 0x42, &[0x80, 1]);
        assert_eq!(plus.common().noise.as_deref(), Some("Transparency"));
    }

    #[test]
    fn legacy_eq_ack_has_the_on_flag_and_the_type() {
        let mut old = link("Galaxy Buds (1)", BUDS_REV3);
        assert_eq!(old.state_json()["eq"], 3);
        rx(&mut old, 0x42, &[0x86, 1, 5]);
        assert_eq!(old.state_json()["eq"], 1);
        rx(&mut old, 0x42, &[0x86, 0, 5]);
        assert_eq!(old.state_json()["eq"], 0);
    }

    #[test]
    fn find_state_follows_the_buds() {
        let mut d = link("Galaxy Buds Pro (1)", PRO_REV10);
        d.command(0, Cmd::Find(true));
        assert_eq!(d.state_json()["finding"], false);
        rx(&mut d, 0x51, &[0xA0, 0]);
        assert_eq!(d.state_json()["finding"], true);
        rx(&mut d, 0xA1, &[]);
        assert_eq!(d.state_json()["finding"], false);
        // A failed result changes nothing.
        let e = rx(&mut d, 0x51, &[0xA0, 7]);
        assert_eq!(d.state_json()["finding"], false);
        assert!(e.iter().any(|e| matches!(e, Effect::Log { dir: "NOTE", .. })));
    }
}
