//! realme Buds Air Pro (product id 200006, issue #49): the frames of the realme Link capture
//! `local/logs/realme_airpro_200006_realmelink_20261208.log.txt`, fed to the driver.
use buds_core::model::Wear;
use buds_core::oppo::driver::{Cmd, Driver, Effect, Settings};
use buds_core::types::{build_packet, cmd_of};

/// The payload of a sent frame: the header is `AA len 00 00 cmd(2) seq paylen(2)`.
fn payloads(e: &[Effect], cmd: u16) -> Vec<Vec<u8>> {
    e.iter().filter_map(|e| match e { Effect::Send(p) if cmd_of(p) == cmd => Some(p[9..].to_vec()), _ => None }).collect()
}

/// A driver whose init ran to the end, with the Air Pro's product id answered. The bytes are `0x8100` and `0x8103` from the capture and the app log.
fn air_pro() -> (Driver, u64, Vec<Effect>) {
    let mut d = Driver::new(Settings::default());
    d.connected(0, "realme Buds Air Pro".into());
    d.on_bytes(1, 0, &build_packet(0x8100, 1, &[0x00, 0xFF, 0xFF]));
    d.on_bytes(1, 0, &build_packet(0x8103, 2, &[0x00, 0x06, 0x00, 0x20]));
    let (mut now, mut all) = (1, Vec::new());
    while let Some(t) = d.next_wake() {
        if t > 60_000 { break; }
        now = t.max(now + 1);
        all.extend(d.tick(now));
    }
    (d, now, all)
}

const GESTURE_QUERY: [u8; 15] = [0x0E, 0x01, 0x03, 0x04, 0x05, 0x06, 0x0B, 0x0C, 0x08, 0x0D, 0x11, 0x1F, 0x1A, 0x1B, 0x00];
/// The capture's `0x8108` reply: dev 02 act 02 fn 05; dev 01 act 03 fn 06; dev 02 act 03 fn 06; dev 01 act 04 fn 08; dev 02 act 04 fn 08.
const GESTURE_REPLY: [u8; 22] = [0x00, 0x05, 0x02, 0x01, 0x02, 0x05, 0x01, 0x01, 0x03, 0x06, 0x02, 0x01, 0x03, 0x06,
    0x01, 0x01, 0x04, 0x08, 0x02, 0x01, 0x04, 0x08];

#[test]
fn the_model_comes_from_the_product_id() {
    let (d, _, _) = air_pro();
    assert_eq!(d.snapshot().model.and_then(|m| m["id"].as_str()), Some("200006"));
}

#[test]
fn the_init_asks_only_the_ids_the_buds_answer() {
    let (_, _, sent) = air_pro();
    assert_eq!(payloads(&sent, 0x010D), [vec![3, 0x04, 0x05, 0x06]]);
    // The gesture read carries the capture's payload; the hold cycle is read as type 2.
    assert_eq!(payloads(&sent, 0x0108), [GESTURE_QUERY.to_vec()]);
    assert!(payloads(&sent, 0x010C).contains(&vec![2, 2]));
}

#[test]
fn the_status_reply_and_the_game_mode_read_back() {
    let (mut d, end, _) = air_pro();
    // Capture: feature 04 = 01, 05 = 00, 06 = 00.
    d.on_bytes(end + 1, 0, &build_packet(0x810D, 1, &[0, 3, 0x04, 1, 0x05, 0, 0x06, 0]));
    let s = d.snapshot();
    assert_eq!(s.features, [(0x04, 1), (0x05, 0), (0x06, 0)]);
    assert_eq!(s.low_latency, Some(false));
    // Game mode on: the push `05 01` and the read-back `01 06 01`.
    d.on_bytes(end + 2, 0, &build_packet(0x0204, 2, &[0x05, 0x01]));
    assert_eq!(d.snapshot().low_latency, Some(true));
    d.on_bytes(end + 3, 0, &build_packet(0x810D, 3, &[0, 1, 0x06, 1]));
    assert_eq!(d.snapshot().low_latency, Some(true));
}

#[test]
fn the_anc_reply_names_the_mode_and_the_hold_cycle_is_type_2() {
    let (mut d, end, _) = air_pro();
    // `00 02 02 0B` then `00 01 01 <mask>`: 08 ANC, 01 Off, 02 Transparency (the capture's three writes).
    d.on_bytes(end + 1, 0, &build_packet(0x810C, 1, &[0, 2, 2, 0x0B]));
    assert_eq!(d.snapshot().hold_masks, [(2, 0x0B)]);
    for (raw, mode) in [(0x08u8, "ANC-Medium"), (0x01, "Off"), (0x02, "Transparency")] {
        d.on_bytes(end + 2, 0, &build_packet(0x810C, 2, &[0, 1, 1, raw]));
        assert_eq!(d.snapshot().anc.as_deref(), Some(mode), "mask {raw:02X}");
    }
    // The writes: `01 01 <mask>`.
    for (mode, mask) in [("ANC-Medium", 0x08u8), ("Off", 0x01), ("Transparency", 0x02)] {
        let e = d.command(end + 3000, Cmd::Anc(mode.into()));
        assert_eq!(payloads(&e, 0x0404), [vec![1, 1, mask]], "{mode}");
        d.on_bytes(end + 3001, 0, &build_packet(0x8404, 9, &[0]));
        let _ = d.tick(end + 6000);
    }
    // The hold cycle write: kind 02, mask 0B.
    let e = d.command(end + 9000, Cmd::HoldModes(0x0B, 2));
    assert_eq!(payloads(&e, 0x0404), [vec![2, 2, 0x0B]]);
}

#[test]
fn the_wear_push_maps_2_to_in_ear() {
    let (mut d, end, _) = air_pro();
    // Capture: L out (1), R in ear (2), case lid open (4).
    d.on_bytes(end + 1, 0, &build_packet(0x0204, 1, &[0x02, 0x03, 0x01, 0x01, 0x02, 0x02, 0x03, 0x04]));
    let c = d.common();
    assert_eq!(c.wear, [Wear::Out, Wear::InEar]);
    d.on_bytes(end + 2, 0, &build_packet(0x0204, 2, &[0x02, 0x03, 0x01, 0x02, 0x02, 0x02, 0x03, 0x04]));
    assert_eq!(d.common().wear, [Wear::InEar, Wear::InEar]);
    d.on_bytes(end + 3, 0, &build_packet(0x0204, 3, &[0x02, 0x03, 0x01, 0x00, 0x02, 0x02, 0x03, 0x04]));
    assert_eq!(d.common().wear, [Wear::InCase, Wear::InEar]);
}

#[test]
fn the_sparse_gesture_table_and_its_single_entry_writes() {
    let (mut d, end, _) = air_pro();
    d.on_bytes(end + 1, 0, &build_packet(0x8108, 1, &GESTURE_REPLY));
    assert_eq!(d.snapshot().keyfn.as_deref().map(<[_]>::len), Some(5));
    // Left tap (act 02) has no entry: Play/pause creates it. The write is one entry, `01 <dev> 01 <act> <fn>`.
    let e = d.command(end + 2, Cmd::Gesture(1, 2, 0x01));
    assert_eq!(payloads(&e, 0x0401), [vec![1, 1, 1, 2, 0x01]]);
    assert!(d.snapshot().keyfn.clone().unwrap().contains(&[1, 1, 2, 0x01]));
    // The next write waits for the ack and the read after it.
    d.on_bytes(end + 3, 0, &build_packet(0x8401, 2, &[0]));
    d.on_bytes(end + 4, 0, &build_packet(0x8108, 3, &[&[0, 6][..], &GESTURE_REPLY[2..], &[1, 1, 2, 1]].concat()));
    // An entry that exists is changed in place: left triple tap to Off.
    let e = d.command(end + 3000, Cmd::Gesture(1, 3, 0x00));
    assert_eq!(payloads(&e, 0x0401), [vec![1, 1, 1, 3, 0x00]]);
    let t = d.snapshot().keyfn.clone().unwrap();
    assert_eq!(t.iter().filter(|e| e[0] == 1 && e[2] == 3).count(), 1);
    // The write is acked and read back with the capture's payload.
    let s = d.tick(end + 3001).into_iter().chain(d.tick(end + 6000)).collect::<Vec<_>>();
    assert!(payloads(&s, 0x0108).iter().all(|p| *p == GESTURE_QUERY));
}

#[test]
fn the_empty_gesture_table_is_still_a_table() {
    // Every gesture Off: `00 00`. The first write still goes out.
    let (mut d, end, _) = air_pro();
    d.on_bytes(end + 1, 0, &build_packet(0x8108, 1, &[0, 0]));
    let e = d.command(end + 2, Cmd::Gesture(2, 3, 0x06));
    assert_eq!(payloads(&e, 0x0401), [vec![1, 2, 1, 3, 0x06]]);
}

/// A model picked by hand names other switch ids: the connect's reads run again, and only on a real change.
#[test]
fn a_model_pick_reads_the_buds_again() {
    let (mut d, mut now, _) = air_pro();
    d.set_settings(Settings { model_manual: Some("064812".into()), ..Default::default() });
    let mut run = |d: &mut Driver| {
        let mut all = d.command(now, Cmd::ModelPicked);
        let end = now + 20_000;
        while let Some(t) = d.next_wake().filter(|t| *t <= end) { now = t.max(now + 1); all.extend(d.tick(now)); }
        all
    };
    let sent = run(&mut d);
    let status = payloads(&sent, 0x010D);
    assert!(status.first().is_some_and(|p| p.contains(&0x18)), "{status:?}");
    assert!(!sent.iter().any(|e| matches!(e, Effect::Ready)));
    assert!(payloads(&run(&mut d), 0x0108).is_empty());
}
