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
    assert_eq!(describe_tx(0x8500, &[0, 1, 2, 3, 4]).unwrap(), "Time answer 67305985");
    assert_eq!(describe_tx(0x8204, &[0, 0xF2]).unwrap(), "Answer to push F2");
}

/// Every command in the doc's tables has a name in the log, and the log names no command that the doc lacks.
#[test]
fn the_names_are_the_docs() {
    let doc = include_str!("../../docs/OPPO-PROTOCOL.md");
    let rows = |from: &str, to: &str| {
        let part = doc.split_once(from).expect(from).1.split_once(to).expect(to).0;
        part.lines().filter_map(|l| l.strip_prefix("| `0x")).flat_map(|l| {
            // `| \`0x0115\` / \`0x011E\` | ...`: the first cell can hold two.
            let cell = l.split(" | ").next().unwrap();
            cell.split("0x").filter_map(|c| u16::from_str_radix(c.get(..4)?, 16).ok()).collect::<Vec<_>>()
        }).collect::<Vec<_>>()
    };
    let documented = [rows("## 7. Queries", "## 8. "), rows("## 8. Subscriptions", "## 9. "), rows("## 9. Writes", "## 10. ")].concat();
    assert!(documented.len() > 90, "the tables moved: {}", documented.len());
    // `0x0204` is the push: only the buds send it.
    let missing: Vec<_> = documented.iter().filter(|&&c| c != 0x0204 && describe_tx(c, &[]).is_none()).map(|c| format!("{c:04X}")).collect();
    assert!(missing.is_empty(), "documented, no name in the log: {missing:?}");
    let extra: Vec<_> = (0x0100..0x0500).filter(|c| describe_tx(*c, &[]).is_some() && !documented.contains(c)).map(|c| format!("{c:04X}")).collect();
    assert!(extra.is_empty(), "named in the log, not in the doc's tables: {extra:?}");
}

/// A write's text holds its values: two different payloads never read the same.
#[test]
fn a_write_says_what_it_sets() {
    let t = |cmd, p: &[u8]| describe_tx(cmd, p).unwrap();
    assert_eq!(t(0x0401, &[3, 1, 1, 2, 1, 1, 1, 3, 0, 2, 1, 5, 7]), "Set gestures: L double tap = play/pause, R slide = volume, L triple tap = none");
    assert_eq!(t(0x0401, &[3, 1, 1, 2, 1, 1, 1, 3, 0, 2, 1, 5, 0]), "Set gestures: L double tap = play/pause, 2 others none");
    assert_eq!(t(0x0418, &[2, 0xFA, 6, 5, 2, b'M', b'y', 2, 0x3E, 0, 6, 0xFA, 0, 0xFF]), "Save custom EQ: 5 \"My\" (62:+6 250:-1)");
    assert_eq!(t(0x010D, &[2, 0x06, 0x1B]), "Query status: Low latency, 3D audio");
    assert_eq!(t(0x010C, &[2, 1]), "Query hold cycle (1)");
    assert_eq!(t(0x012F, &[2, 0x06, 1, 0, 0, 0x0C, 1, 2, 0, 1, 1]), "Batch query, 2 queries: Query battery; Query ANC mode");
    assert_eq!(t(0x041B, &[0xFB, 5, 0xFD, 2]), "Set bass boost band 2 level -3");
    assert_eq!(t(0x041A, &[3, 1, 0]), "Set codec LDAC, high-quality");
    assert_eq!(t(0x0413, &[8, 0, 1]), "Phone state for dual connection: auto switch=1");
    assert_eq!(t(0x040E, &[3, 1, 2, 3, 0xE2]), "Hearing test tone R3=-30");
    // An address stays out of the text.
    assert_eq!(t(0x0429, &[2, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66]), "Device manager: disconnect");
    assert_eq!(t(0x040B, &[1, 0x66, 0x55, 0x44, 0x33, 0x22, 0x11, 2]), "Device action: forget");
    // No layout here: the bytes show.
    assert_eq!(t(0x0419, &[1, 2]), "Host capabilities: 01 02");
}

#[test]
fn a_reply_says_what_it_holds() {
    assert_eq!(rx(0x0204, &[0xF1, 1, 1, 4, 8, 3]).unwrap(), "Gesture fired: L hold = ANC cycle");
    assert_eq!(rx(0x0204, b"\xF4{\"cmd\":\"bt_acl\",\"earside\":\"R\"}").unwrap(), "Diagnostic: bt_acl");
    assert_eq!(rx(0x8205, &[1, 2, 1, 0, 2, 1]).unwrap(), "Notifications registered 01 02 refused (1)");
    assert_eq!(rx(0x8418, &[0, 4]).unwrap(), "Save custom EQ: ok, 04");
    assert_eq!(rx(0x810D, &[0, 0x17, 1, 0, 1, 0]).unwrap(), "Status: cut short, 17 01 00 01 00");
    assert_eq!(rx(0x810B, &[0, 1, 2]).unwrap(), "Colour id reply, not read: 01 02");
    assert!(rx(0x8100, &[0, 1]).unwrap().starts_with("Supported commands: 0100"));
}
