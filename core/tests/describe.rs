//! The packet log's text (`types::describe*`): every frame the reports show gets a name.

use buds_core::protocol::decode;
use buds_core::types::{build_packet, describe, describe_other, describe_tx};

fn rx(cmd: u16, p: &[u8]) -> Option<String> {
    let f = build_packet(cmd, 1, p);
    decode(&f).as_ref().map(describe).or_else(|| describe_other(&f))
}

#[test]
fn switches_carry_their_names() {
    assert_eq!(rx(0x810D, &[0, 2, 0x06, 1, 0x1B, 0]).unwrap(), "Status: Low latency on, 3D audio off");
    assert_eq!(describe_tx(0x0403, &[0x11, 1]).unwrap(), "Set feature: Dual connection on");
}

#[test]
fn gestures_carry_their_names() {
    let t = rx(0x8108, &[0, 2, 1, 1, 4, 8, 4, 6, 2, 0x1D]).unwrap();
    assert_eq!(t, "Gestures: L hold = ANC cycle, Both double tap (call) = answer/end call");
}

#[test]
fn the_frames_of_the_reports_have_text() {
    assert_eq!(rx(0x050E, &[2, 1, 0x1A, 1, 0, 0, 2, 2, 1, 0, 0]).unwrap(), "Push 050E, not read by the vendor app: L=282 R=258");
    assert_eq!(rx(0x0517, &[0x0B, 0]).unwrap(), "Smart link state on, level 0");
    assert_eq!(rx(0x8201, &[0, 3]).unwrap(), "Notification registered 03");
    assert_eq!(rx(0x0204, &[3, 2, 1, 5]).unwrap(), "Hold cycle push (1) 05");
    assert_eq!(rx(0x0508, &[0xFB, 5, 2]).unwrap(), "Bass level push 2");
    assert!(rx(0x810C, &[1]).unwrap().contains("FAILED (status 1)"));
    assert!(rx(0x810F, &[0]).unwrap().ends_with("no data"));
    assert_eq!(describe_tx(0x0201, &[8]).unwrap(), "Register notification 08");
    assert_eq!(describe_tx(0x8500, &[0, 1, 2, 3, 4]).unwrap(), "Time answer");
    assert_eq!(describe_tx(0x8204, &[0, 0xF2]).unwrap(), "Answer to push F2");
}
