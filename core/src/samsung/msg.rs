//! The messages of the buds, decoded: the status packets 0x60 and 0x61, and the pushes and answers around them.
//! One layout family has one set of offsets (docs/SAMSUNG-PROTOCOL.md, section 4). A tail field is read only when
//! the payload has it: older firmware sends a shorter payload.

use super::models::Layout;
use super::packet::{Framing, Packet};
use crate::model::Wear;

/// Message ids. The same numbers on every model.
pub mod id {
    pub const ACK: u8 = 0x42;
    pub const RESP: u8 = 0x51;
    pub const STATUS: u8 = 0x60;
    pub const EXTENDED_STATUS: u8 = 0x61;
    pub const NOISE_UPDATE: u8 = 0x77;
    pub const NOISE_CONTROLS: u8 = 0x78;
    pub const SET_AMBIENT: u8 = 0x80;
    pub const AMBIENT_UPDATE: u8 = 0x81;
    pub const LOW_LATENCY: u8 = 0x85;
    pub const EQUALIZER: u8 = 0x86;
    pub const MANAGER_INFO: u8 = 0x88;
    pub const TOUCH_UPDATED: u8 = 0x91;
    pub const SET_ANC: u8 = 0x98;
    pub const ANC_UPDATE: u8 = 0x9B;
    pub const FIND_START: u8 = 0xA0;
    pub const FIND_STOP: u8 = 0xA1;
    pub const FIND_START_WORN: u8 = 0xA6;
}

/// The noise control mode byte of 0x77, 0x78 and the Pro-and-later status.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Noise {
    Off,
    Anc,
    Ambient,
    Adaptive,
}

impl Noise {
    pub fn from_mode(b: u8) -> Option<Noise> {
        Some(match b { 0 => Noise::Off, 1 => Noise::Anc, 2 => Noise::Ambient, 3 => Noise::Adaptive, _ => return None })
    }

    pub fn mode(self) -> u8 {
        match self { Noise::Off => 0, Noise::Anc => 1, Noise::Ambient => 2, Noise::Adaptive => 3 }
    }
}

/// What a status packet says. A field is None when the layout or the payload has no such byte.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Status {
    /// The status revision of the buds' firmware (0x61: payload byte 0).
    pub rev: Option<u8>,
    /// Left, right, case: the raw byte. 0 to 100 is a percent; the driver treats the rest as unknown.
    pub battery: [Option<u8>; 3],
    /// Left, right.
    pub wear: Option<[Wear; 2]>,
    /// Left, right, case.
    pub charging: Option<[bool; 3]>,
    pub noise: Option<Noise>,
    pub ambient_volume: Option<u8>,
    /// Adjust sound sync: the low latency mode.
    pub low_latency: Option<bool>,
    /// 0 off, 1 to 5 the presets (bass boost, soft, dynamic, clear, treble boost), the same on every model.
    pub eq: Option<u8>,
    /// The raw type byte of the Galaxy Buds (2019) equalizer: the write needs it to turn the equalizer off.
    pub eq_type: Option<u8>,
    pub touch_lock: Option<bool>,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Msg {
    /// 0x60.
    Status(Status),
    /// 0x61.
    Extended(Status),
    /// 0x77: the noise control mode.
    Noise(u8),
    /// 0x81.
    Ambient(bool),
    /// 0x9B (Buds Live).
    Anc(bool),
    /// 0x91.
    TouchLock(bool),
    /// 0x42: the buds took command `id` and give its current values.
    Ack { id: u8, values: Vec<u8> },
    /// 0x51: the result of command `id`; 0 is success.
    Resp { id: u8, result: u8 },
    /// 0xA1 from the buds: the ring stopped.
    FindStop,
    Other(u8),
}

/// A placement nibble: 0 not connected, 1 worn, 2 out of the case and not worn, 3 in the case, 4 in a closed case.
fn placement(n: u8) -> Wear {
    match n { 1 => Wear::InEar, 2 => Wear::Out, 3 | 4 => Wear::InCase, _ => Wear::Unknown }
}

fn placements(b: u8) -> [Wear; 2] { [placement(b >> 4), placement(b & 15)] }

/// The wear byte of the Galaxy Buds (2019): 0 none, 1 right, 16 left, 17 both. GalaxyBudsClient's code says so;
/// its notes say left is 1 and right is 16. The 2019 buds cannot tell "in the case" from "out".
fn legacy_wear(b: u8) -> [Wear; 2] {
    let w = |on: bool| if on { Wear::InEar } else { Wear::Out };
    [w(b & 16 != 0), w(b & 1 != 0)]
}

/// The charging byte: bit 4 left, bit 2 right, bit 0 case.
fn charging(b: u8) -> [bool; 3] { [b & 16 != 0, b & 4 != 0, b & 1 != 0] }

/// The offset of the charging byte in 0x61, for the layouts that have it.
fn charging_at(layout: Layout, rev: u8) -> Option<usize> {
    match layout {
        Layout::Buds2 if rev >= 10 => Some(36),
        Layout::Buds2Pro if rev >= 11 => Some(41 + (rev >= 3) as usize + (rev >= 8) as usize),
        Layout::Fe => Some(43),
        Layout::Buds3 => Some(42),
        Layout::Buds4 => Some(43),
        _ => None,
    }
}

/// The 0x60 packet has the charging byte on Buds2 and later.
fn status_has_charging(layout: Layout) -> bool {
    matches!(layout, Layout::Buds2 | Layout::Buds2Pro | Layout::Fe | Layout::Buds3 | Layout::Buds4)
}

/// The EQ byte of the Galaxy Buds (2019): enabled, then a type 0 to 9. Types 0 to 4 and 5 to 9 are two sets that
/// have the same 5 names.
pub fn legacy_eq_of(on: u8, ty: u8) -> u8 {
    if on == 0 { 0 } else if ty >= 5 { (ty - 4).min(5) } else { ty + 1 }
}

/// The layout of a packet: the model's, else the legacy one when the packet is a legacy packet.
fn layout_of(layout: Option<Layout>, framing: Framing) -> Option<Layout> {
    layout.or((framing == Framing::Legacy).then_some(Layout::Legacy))
}

/// 0x60.
pub fn status(layout: Option<Layout>, framing: Framing, p: &[u8]) -> Status {
    let b = |i: usize| p.get(i).copied();
    let mut s = Status { battery: [b(1), b(2), None], ..Default::default() };
    if layout_of(layout, framing) == Some(Layout::Legacy) {
        s.wear = b(5).map(legacy_wear);
        return s;
    }
    s.rev = b(0);
    s.wear = b(5).map(placements);
    s.battery[2] = b(6);
    if layout.is_some_and(status_has_charging) { s.charging = b(7).map(charging); }
    s
}

/// 0x61. With no layout (a renamed pair of buds on the Plus framing) only the bytes that every Plus-and-later
/// layout shares are read.
pub fn extended(layout: Option<Layout>, framing: Framing, p: &[u8]) -> Status {
    let b = |i: usize| p.get(i).copied();
    let mut s = Status { rev: b(0), battery: [b(2), b(3), None], ..Default::default() };
    let Some(l) = layout_of(layout, framing) else {
        s.wear = b(6).map(placements);
        s.battery[2] = b(7);
        return s;
    };
    let rev = s.rev.unwrap_or(0);
    let ambient = |on: Option<u8>| on.map(|v| if v == 1 { Noise::Ambient } else { Noise::Off });
    match l {
        Layout::Legacy => {
            s.wear = b(6).map(legacy_wear);
            s.noise = ambient(b(7));
            s.ambient_volume = b(9);
            if let (Some(on), Some(ty)) = (b(10), b(11)) {
                s.eq = Some(legacy_eq_of(on, ty));
                s.eq_type = Some(ty);
            }
            // 15 bytes: a lock byte and a byte of touch options. 14 bytes: one byte, the lock in its high nibble.
            s.touch_lock = if p.len() >= 15 { b(12).map(|v| v != 0) } else { b(12).map(|v| v >> 4 != 0) };
        }
        Layout::Plus => {
            s.wear = b(6).map(placements);
            s.battery[2] = b(7);
            s.noise = ambient(b(8));
            s.ambient_volume = b(9);
            s.low_latency = b(10).map(|v| v == 1);
            s.eq = b(11);
            s.touch_lock = b(12).map(|v| v != 0);
        }
        _ => {
            s.wear = b(6).map(placements);
            s.battery[2] = b(7);
            s.low_latency = b(8).map(|v| v == 1);
            s.eq = b(9);
            s.touch_lock = match l {
                Layout::Live | Layout::Pro => b(10).map(|v| v == 1),
                // Buds2 and later: bit 7 set means the touch pad works. Buds4 has no lock.
                Layout::Buds4 => None,
                _ => b(10).map(|v| v & 0x80 == 0),
            };
            if l == Layout::Live {
                s.noise = b(12).map(|v| if v == 1 { Noise::Anc } else { Noise::Off });
            } else {
                s.noise = b(12).and_then(Noise::from_mode);
                s.ambient_volume = b(23);
            }
            if let Some(at) = charging_at(l, rev) { s.charging = b(at).map(charging); }
        }
    }
    s
}

pub fn decode(layout: Option<Layout>, p: &Packet) -> Msg {
    let d = &p.payload;
    let first = d.first().copied();
    match p.id {
        id::STATUS => Msg::Status(status(layout, p.framing, d)),
        id::EXTENDED_STATUS => Msg::Extended(extended(layout, p.framing, d)),
        id::NOISE_UPDATE => first.map_or(Msg::Other(p.id), Msg::Noise),
        id::AMBIENT_UPDATE => first.map_or(Msg::Other(p.id), |v| Msg::Ambient(v == 1)),
        id::ANC_UPDATE => first.map_or(Msg::Other(p.id), |v| Msg::Anc(v == 1)),
        id::TOUCH_UPDATED => first.map_or(Msg::Other(p.id), |v| Msg::TouchLock(v != 0)),
        id::ACK => first.map_or(Msg::Other(p.id), |i| Msg::Ack { id: i, values: d[1..].to_vec() }),
        id::RESP if d.len() >= 2 => Msg::Resp { id: d[0], result: d[1] },
        id::FIND_STOP => Msg::FindStop,
        _ => Msg::Other(p.id),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::samsung::models::by_id;
    use crate::samsung::packet::{Frame, Reader};

    pub const BUDS_REV3: &str = "fe0112610300465f0100000000020107002201a575ee";
    pub const PLUS_REV13: &str = "fd1b10610d00575401001165000000030022010401040100000003001e55dd";
    pub const LIVE_REV9: &str = "fd1c106109010f610100116400000022010017011701000003001000000281dd";
    pub const PRO_REV10: &str = "fd290c610a02595e010113640001002200002a012a0101000355000201000002001000010000220200009d24dd";
    pub const BUDS2_REV10: &str = "fd2810610a0364640101113300033f2201003c013c0102000366000100100000000011020101000000bea3dd";
    pub const BUDS2PRO_REV13: &str = "fd3100610d046464010033580001bf220001460146010000033500030010010101013203010101000cae0100030001000101b637dd";
    pub const FE_REV2: &str = "fd31106102063a590100110000008f3300004a014a01030004650001001000000101110300000000e80300009d0e1d005000c2cfdd";
    pub const BUDS4PRO_REV4: &str = "fd411061040d4659010111000000ff220100670167010700049a00020410000000001102000000000000000000000000000000000101000000ff01010000000c00013825dd";

    /// The 0x61 packet of a capture, decoded for a model.
    pub fn capture(model: &str, hex: &str) -> Status {
        let mut frames = Reader::new().push(&crate::driver::unhex(hex));
        let Some(Frame::Packet(p)) = frames.pop() else { panic!("no packet in {hex}") };
        assert_eq!(p.id, id::EXTENDED_STATUS);
        let layout = by_id(model).map(|m| m.layout);
        match decode(layout, &p) { Msg::Extended(s) => s, m => panic!("{m:?}") }
    }

    const BOTH_IN: [Wear; 2] = [Wear::InEar, Wear::InEar];

    #[test]
    fn buds_2019_rev3() {
        let s = capture("SM-R170", BUDS_REV3);
        assert_eq!(s.rev, Some(3));
        assert_eq!(s.battery, [Some(70), Some(95), None]);
        assert_eq!(s.wear, Some([Wear::Out, Wear::Out]));
        assert_eq!((s.noise, s.ambient_volume), (Some(Noise::Off), Some(2)));
        // Equalizer on, type 7: the second set, "dynamic".
        assert_eq!((s.eq, s.eq_type), (Some(3), Some(7)));
        assert_eq!((s.touch_lock, s.low_latency), (Some(false), None));
    }

    #[test]
    fn buds_plus_rev13() {
        let s = capture("SM-R175", PLUS_REV13);
        assert_eq!(s.rev, Some(13));
        assert_eq!(s.battery, [Some(87), Some(84), Some(101)]);
        assert_eq!(s.wear, Some(BOTH_IN));
        assert_eq!((s.noise, s.ambient_volume, s.low_latency), (Some(Noise::Off), Some(0), Some(false)));
        assert_eq!((s.eq, s.touch_lock, s.charging), (Some(3), Some(false), None));
    }

    #[test]
    fn buds_live_rev9() {
        let s = capture("SM-R180", LIVE_REV9);
        assert_eq!(s.battery, [Some(15), Some(97), Some(100)]);
        assert_eq!(s.wear, Some(BOTH_IN));
        assert_eq!((s.noise, s.ambient_volume), (Some(Noise::Anc), None));
        assert_eq!((s.low_latency, s.eq, s.touch_lock), (Some(false), Some(0), Some(false)));
    }

    #[test]
    fn buds_pro_rev10() {
        let s = capture("SM-R190", PRO_REV10);
        assert_eq!(s.battery, [Some(89), Some(94), Some(100)]);
        assert_eq!(s.wear, Some([Wear::InEar, Wear::InCase]));
        assert_eq!((s.noise, s.ambient_volume, s.eq), (Some(Noise::Off), Some(2), Some(1)));
        assert_eq!(s.touch_lock, Some(false));
    }

    #[test]
    fn buds2_rev10() {
        let s = capture("SM-R177", BUDS2_REV10);
        assert_eq!(s.battery, [Some(100), Some(100), Some(51)]);
        assert_eq!((s.noise, s.ambient_volume, s.eq), (Some(Noise::Anc), Some(1), Some(3)));
        assert_eq!(s.charging, Some([false; 3]));
        // The touch byte is 0x3f: bit 7 (touch enabled) is clear, so the pad counts as locked.
        assert_eq!(s.touch_lock, Some(true));
    }

    #[test]
    fn buds2_pro_rev13() {
        let s = capture("SM-R510", BUDS2PRO_REV13);
        assert_eq!(s.battery, [Some(100), Some(100), Some(88)]);
        assert_eq!(s.wear, Some([Wear::InCase; 2]));
        assert_eq!((s.noise, s.ambient_volume, s.eq), (Some(Noise::Off), Some(3), Some(1)));
        assert_eq!(s.charging, Some([false; 3]));
    }

    #[test]
    fn buds_fe_rev2() {
        let s = capture("SM-R400N", FE_REV2);
        assert_eq!(s.battery, [Some(58), Some(89), Some(0)]);
        assert_eq!((s.noise, s.ambient_volume, s.eq, s.touch_lock), (Some(Noise::Off), Some(1), Some(0), Some(false)));
        assert_eq!(s.charging, Some([false; 3]));
    }

    #[test]
    fn buds4_pro_rev4() {
        let s = capture("SM-R640", BUDS4PRO_REV4);
        assert_eq!(s.battery, [Some(70), Some(89), Some(0)]);
        assert_eq!(s.wear, Some(BOTH_IN));
        assert_eq!((s.noise, s.ambient_volume, s.touch_lock), (Some(Noise::Anc), Some(2), None));
        assert_eq!(s.charging, Some([false; 3]));
    }

    #[test]
    fn a_short_payload_has_only_its_head() {
        // A Pro-and-later payload cut after the noise byte: the tail fields are absent, not zero.
        let p = Packet { id: id::EXTENDED_STATUS, payload: vec![4, 0, 50, 60, 1, 1, 0x11, 80, 0, 2, 0xFF, 0x22, 3], framing: Framing::Plus };
        let Msg::Extended(s) = decode(Some(Layout::Buds4), &p) else { panic!() };
        assert_eq!(s.noise, Some(Noise::Adaptive));
        assert_eq!((s.ambient_volume, s.charging), (None, None));
        assert_eq!(s.battery, [Some(50), Some(60), Some(80)]);
    }

    #[test]
    fn the_charging_byte_sits_by_revision() {
        // Buds2 Pro rev 13: 41, plus 1 from rev 3, plus 1 from rev 8.
        let mut payload = vec![0u8; 44];
        payload[0] = 11;
        payload[43] = 0b0001_0101;
        let s = extended(Some(Layout::Buds2Pro), Framing::Plus, &payload);
        assert_eq!(s.charging, Some([true, true, true]));
        payload[0] = 10;
        assert_eq!(extended(Some(Layout::Buds2Pro), Framing::Plus, &payload).charging, None);
    }

    #[test]
    fn status_0x60() {
        // Plus layout: revision, L, R, coupled, main, placement, case.
        let s = status(Some(Layout::Plus), Framing::Plus, &[13, 80, 81, 1, 0, 0x13, 77]);
        assert_eq!(s.battery, [Some(80), Some(81), Some(77)]);
        assert_eq!(s.wear, Some([Wear::InEar, Wear::InCase]));
        assert_eq!(s.charging, None);
        // Buds2 and later add the charging byte.
        let s = status(Some(Layout::Buds2), Framing::Plus, &[10, 80, 81, 1, 0, 0x33, 77, 0b0001_0001]);
        assert_eq!(s.charging, Some([true, false, true]));
        // Legacy: the wear byte, 17 both.
        let s = status(None, Framing::Legacy, &[0, 40, 41, 1, 1, 17]);
        assert_eq!((s.battery, s.wear), ([Some(40), Some(41), None], Some(BOTH_IN)));
        assert_eq!(status(None, Framing::Legacy, &[0, 40, 41, 1, 1, 16]).wear, Some([Wear::InEar, Wear::Out]));
    }

    #[test]
    fn a_renamed_pair_gives_the_shared_head() {
        let mut frames = Reader::new().push(&crate::driver::unhex(BUDS2_REV10));
        let Some(Frame::Packet(p)) = frames.pop() else { panic!() };
        let Msg::Extended(s) = decode(None, &p) else { panic!() };
        assert_eq!(s.battery, [Some(100), Some(100), Some(51)]);
        assert_eq!((s.noise, s.eq), (None, None));
    }

    #[test]
    fn pushes_and_answers() {
        let pk = |id: u8, payload: &[u8]| Packet { id, payload: payload.to_vec(), framing: Framing::Plus };
        assert_eq!(decode(None, &pk(id::NOISE_UPDATE, &[1])), Msg::Noise(1));
        assert_eq!(decode(None, &pk(id::AMBIENT_UPDATE, &[1])), Msg::Ambient(true));
        assert_eq!(decode(None, &pk(id::ANC_UPDATE, &[0])), Msg::Anc(false));
        assert_eq!(decode(None, &pk(id::ACK, &[0x78, 2])), Msg::Ack { id: 0x78, values: vec![2] });
        assert_eq!(decode(None, &pk(id::RESP, &[0x78, 0])), Msg::Resp { id: 0x78, result: 0 });
        assert_eq!(decode(None, &pk(id::FIND_STOP, &[])), Msg::FindStop);
        assert_eq!(decode(None, &pk(id::NOISE_UPDATE, &[])), Msg::Other(id::NOISE_UPDATE));
        assert_eq!(decode(None, &pk(0x12, &[1])), Msg::Other(0x12));
    }
}
