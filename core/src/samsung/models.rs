//! The Samsung Galaxy Buds models: one table row each (docs/SAMSUNG-PROTOCOL.md, section 3). The facts come from
//! GalaxyBudsClient (`Model/Specifications/`, GPL-3.0) and Gadgetbridge (AGPL-3.0).

use super::packet::Framing;
use crate::driver::PLAIN_SPP;

/// The service of the Galaxy Buds (2019). Its last group ends in `34fd`, not in `34fb` like plain SPP.
pub const SPP_LEGACY: u128 = 0x00001102_0000_1000_8000_00805F9B34FD;
/// The service of Buds2 and later.
pub const SPP_NEW: u128 = 0x2e73a4ad_332d_41fc_90e2_16bef06523f2;

/// The RFCOMM service a model listens on.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Service {
    Legacy,
    Plain,
    New,
}

impl Service {
    pub fn uuid(self) -> u128 {
        match self {
            Service::Legacy => SPP_LEGACY,
            Service::Plain => PLAIN_SPP,
            Service::New => SPP_NEW,
        }
    }
}

/// How the 0x61 status packet is laid out: one family has one set of offsets (`msg.rs`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Layout {
    /// Buds (2019).
    Legacy,
    /// Buds+.
    Plus,
    /// Buds Live: ANC is one bool.
    Live,
    /// Buds Pro: a noise control mode byte, and a long tail of its own.
    Pro,
    Buds2,
    Buds2Pro,
    /// Buds FE, Buds Core, Buds3 FE.
    Fe,
    /// Buds3, Buds3 Pro.
    Buds3,
    /// Buds4, Buds4 Pro.
    Buds4,
}

/// Which message starts Find My Earbuds.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Find {
    /// 0xA0: the buds ring in the case or out of it.
    Ring,
    /// 0xA6 from this status revision on: the buds ring while worn. Before it: 0xA0.
    RingWornFrom(u8),
}

#[derive(Debug)]
pub struct Model {
    /// The Samsung model code.
    pub id: &'static str,
    pub name: &'static str,
    /// Parts of the Bluetooth name. The longest part that the name contains picks the model.
    pub patterns: &'static [&'static str],
    pub service: Service,
    pub layout: Layout,
    /// The highest ambient volume the buds take.
    pub max_ambient: u8,
    pub anc: bool,
    pub ambient: bool,
    pub adaptive: bool,
    pub low_latency: bool,
    pub find: Find,
}

impl Model {
    pub fn framing(&self) -> Framing { if self.layout == Layout::Legacy { Framing::Legacy } else { Framing::Plus } }

    /// The noise control keys, in the UI's order.
    pub fn noise_modes(&self) -> Vec<&'static str> {
        let mut v = vec!["Off"];
        if self.ambient { v.push("Transparency"); }
        if self.anc { v.push("ANC"); }
        if self.adaptive { v.push("Adaptive"); }
        v
    }

    /// The message that starts Find My Earbuds on a status revision.
    pub fn find_start(&self, rev: u8) -> u8 {
        match self.find {
            Find::RingWornFrom(r) if rev >= r => 0xA6,
            _ => 0xA0,
        }
    }
}

const fn m(
    id: &'static str, name: &'static str, patterns: &'static [&'static str], service: Service, layout: Layout,
    max_ambient: u8, (anc, ambient, adaptive, low_latency): (bool, bool, bool, bool), find: Find,
) -> Model {
    Model { id, name, patterns, service, layout, max_ambient, anc, ambient, adaptive, low_latency, find }
}

use Find::{Ring, RingWornFrom};
use Layout as L;
use Service::{Legacy, New, Plain};

/// Every model, oldest first.
pub const MODELS: [Model; 13] = [
    m("SM-R170", "Galaxy Buds", &["Galaxy Buds ("], Legacy, L::Legacy, 4, (false, true, false, false), Ring),
    m("SM-R175", "Galaxy Buds+", &["Galaxy Buds+ ("], Plain, L::Plus, 2, (false, true, false, true), Ring),
    m("SM-R180", "Galaxy Buds Live", &["Buds Live"], Plain, L::Live, 0, (true, false, false, true), Ring),
    m("SM-R190", "Galaxy Buds Pro", &["Buds Pro"], Plain, L::Pro, 3, (true, true, false, true), Ring),
    m("SM-R177", "Galaxy Buds2", &["Buds2"], New, L::Buds2, 2, (true, true, false, true), RingWornFrom(9)),
    m("SM-R510", "Galaxy Buds2 Pro", &["Buds2 Pro"], New, L::Buds2Pro, 2, (true, true, false, true), RingWornFrom(4)),
    m("SM-R400N", "Galaxy Buds FE", &["Buds FE"], New, L::Fe, 2, (true, true, false, true), RingWornFrom(0)),
    m("SM-R410", "Galaxy Buds Core", &["Buds Core"], New, L::Fe, 2, (true, true, false, true), RingWornFrom(0)),
    m("SM-R530", "Galaxy Buds3", &["Buds3"], New, L::Buds3, 2, (true, true, true, true), RingWornFrom(0)),
    m("SM-R420", "Galaxy Buds3 FE", &["Buds3 FE"], New, L::Fe, 2, (true, true, true, true), RingWornFrom(0)),
    m("SM-R630", "Galaxy Buds3 Pro", &["Buds3 Pro"], New, L::Buds3, 2, (true, true, true, true), RingWornFrom(0)),
    m("SM-R540", "Galaxy Buds4", &["Buds4"], New, L::Buds4, 2, (true, true, true, true), RingWornFrom(0)),
    m("SM-R640", "Galaxy Buds4 Pro", &["Buds4 Pro"], New, L::Buds4, 4, (true, true, true, true), RingWornFrom(0)),
];

fn contains(name: &str, part: &str) -> bool { name.to_ascii_lowercase().contains(&part.to_ascii_lowercase()) }

/// The model of a Bluetooth name. The most specific pattern wins: "Buds2 Pro" before "Buds2".
pub fn by_name(name: &str) -> Option<&'static Model> {
    MODELS.iter()
        .filter_map(|m| m.patterns.iter().filter(|p| contains(name, p)).map(|p| (p.len(), m)).max_by_key(|x| x.0))
        .max_by_key(|x| x.0)
        .map(|x| x.1)
}

pub fn by_id(id: &str) -> Option<&'static Model> { MODELS.iter().find(|m| m.id == id) }

#[cfg(test)]
mod tests {
    use super::*;

    fn id(name: &str) -> Option<&'static str> { by_name(name).map(|m| m.id) }

    #[test]
    fn the_most_specific_name_wins() {
        assert_eq!(id("Galaxy Buds (1234)"), Some("SM-R170"));
        assert_eq!(id("Galaxy Buds+ (1234)"), Some("SM-R175"));
        assert_eq!(id("Galaxy Buds Live (1234)"), Some("SM-R180"));
        assert_eq!(id("Galaxy Buds Pro (1234)"), Some("SM-R190"));
        assert_eq!(id("Galaxy Buds2 (1234)"), Some("SM-R177"));
        assert_eq!(id("Buds2"), Some("SM-R177"));
        assert_eq!(id("Galaxy Buds2 Pro (1234)"), Some("SM-R510"));
        assert_eq!(id("Galaxy Buds FE (1234)"), Some("SM-R400N"));
        assert_eq!(id("Galaxy Buds Core (1234)"), Some("SM-R410"));
        assert_eq!(id("Galaxy Buds3 (1234)"), Some("SM-R530"));
        assert_eq!(id("Galaxy Buds3 FE (1234)"), Some("SM-R420"));
        assert_eq!(id("Galaxy Buds3 Pro (1234)"), Some("SM-R630"));
        assert_eq!(id("Galaxy Buds4 (1234)"), Some("SM-R540"));
        assert_eq!(id("Galaxy Buds4 Pro (1234)"), Some("SM-R640"));
        assert_eq!(id("My earbuds"), None);
    }

    #[test]
    fn ids_are_unique_and_services_match_the_facts() {
        for (i, a) in MODELS.iter().enumerate() {
            assert!(MODELS[i + 1..].iter().all(|b| b.id != a.id), "{}", a.id);
        }
        assert_eq!(by_id("SM-R170").unwrap().service.uuid(), SPP_LEGACY);
        assert_eq!(by_id("SM-R190").unwrap().service.uuid(), PLAIN_SPP);
        assert_eq!(by_id("SM-R640").unwrap().service.uuid(), SPP_NEW);
        assert_eq!(by_id("SM-R170").unwrap().framing(), Framing::Legacy);
        assert_eq!(by_id("SM-R175").unwrap().framing(), Framing::Plus);
    }

    #[test]
    fn find_start_follows_the_revision() {
        let b2 = by_id("SM-R177").unwrap();
        assert_eq!((b2.find_start(8), b2.find_start(9)), (0xA0, 0xA6));
        let pro2 = by_id("SM-R510").unwrap();
        assert_eq!((pro2.find_start(3), pro2.find_start(4)), (0xA0, 0xA6));
        assert_eq!(by_id("SM-R530").unwrap().find_start(0), 0xA6);
        assert_eq!(by_id("SM-R190").unwrap().find_start(99), 0xA0);
    }

    #[test]
    fn noise_modes() {
        assert_eq!(by_id("SM-R175").unwrap().noise_modes(), ["Off", "Transparency"]);
        assert_eq!(by_id("SM-R180").unwrap().noise_modes(), ["Off", "ANC"]);
        assert_eq!(by_id("SM-R510").unwrap().noise_modes(), ["Off", "Transparency", "ANC"]);
        assert_eq!(by_id("SM-R540").unwrap().noise_modes(), ["Off", "Transparency", "ANC", "Adaptive"]);
    }
}
