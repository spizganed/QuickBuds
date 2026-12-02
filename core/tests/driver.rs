//! The OPPO driver's step queue: the init timing and the order of UI commands.
use buds_core::oppo::driver::{Cmd, Driver, Effect, Settings};
use buds_core::types::{build_packet, cmd_of};

fn sent(e: &[Effect]) -> Vec<u16> {
    e.iter().filter_map(|e| match e { Effect::Send(p) => Some(cmd_of(p)), _ => None }).collect()
}

#[test]
fn init_waits_300_ms_then_sends_200_ms_apart() {
    let mut d = Driver::new(Settings::default());
    assert!(sent(&d.connected(0, "X".into())).is_empty());
    assert_eq!(d.next_wake(), Some(300));
    assert!(sent(&d.tick(299)).is_empty());
    assert_eq!(sent(&d.tick(300)), [0x0100]);
    assert_eq!(d.next_wake(), Some(500));
    assert_eq!(sent(&d.tick(500)), [0x0103]);
    assert_eq!(sent(&d.tick(700)), [0x0200]);
}

#[test]
fn a_command_waits_for_the_end_of_the_init() {
    let mut d = Driver::new(Settings::default());
    d.connected(0, "X".into());
    assert!(sent(&d.command(10, Cmd::Find(true))).is_empty());
    // The init ends once every read had its wait; then the command goes out.
    let mut all = Vec::new();
    let mut now = 0;
    while let Some(t) = d.next_wake() {
        // The battery poll keeps a wake after the init: stop before it.
        if t > 60_000 { break; }
        now = t.max(now + 1);
        all.extend(sent(&d.tick(now)));
    }
    assert_eq!(all.last(), Some(&0x0400));
}

#[test]
fn with_no_link_a_command_does_nothing() {
    let mut d = Driver::new(Settings::default());
    assert!(sent(&d.command(0, Cmd::Find(true))).is_empty());
    assert_eq!(d.next_wake(), None);
}

#[test]
fn bytes_before_the_header_are_logged_as_discarded() {
    let mut d = Driver::new(Settings::default());
    d.connected(0, "X".into());
    let mut data = vec![0x01, 0x02];
    data.extend(build_packet(0x8106, 1, &[0, 1, 1, 0x46]));
    let e = d.on_bytes(5, 0, &data);
    assert!(e.iter().any(|e| matches!(e, Effect::Log { dir: "DISCARDED RX", .. })));
}

#[test]
fn common_state_carries_battery_and_connection() {
    use buds_core::model::{Level, Wear};
    let mut d = Driver::new(Settings::default());
    assert!(!d.common().connected);
    d.connected(0, "X".into());
    d.on_bytes(5, 0, &build_packet(0x8106, 1, &[0, 3, 1, 0x46, 2, 0xC6, 3, 0]));
    let c = d.common();
    assert!(c.connected);
    assert_eq!(c.battery[0], Some(Level { value: 0x46, max: 100, charging: false }));
    assert_eq!(c.battery[1], Some(Level { value: 0x46, max: 100, charging: true }));
    assert_eq!(c.battery[2], None);
    assert_eq!(c.wear, [Wear::Unknown; 2]);
    // Nothing read yet: only the rows that need no reply.
    assert!(c.features.contains("earbuds"));
}

#[test]
fn a_case_level_0_shows_the_last_real_one_and_a_real_one_is_saved() {
    use buds_core::model::Level;
    let mut d = Driver::new(Settings { case_level: Some(80), ..Default::default() });
    d.connected(0, "X".into());
    d.on_bytes(5, 0, &build_packet(0x8106, 1, &[0, 1, 3, 0]));
    assert_eq!(d.common().battery[2], Some(Level { value: 80, max: 100, charging: false }));
    let e = d.on_bytes(6, 0, &build_packet(0x8106, 1, &[0, 1, 3, 0x41]));
    assert!(e.iter().any(|e| matches!(e, Effect::Save("case_level", v) if v == 0x41)));
    assert_eq!(d.common().battery[2].map(|l| l.value), Some(0x41));
}

#[test]
fn the_saved_eq_shows_until_the_buds_answer() {
    use buds_core::oppo::driver::EqSaved;
    let mut d = Driver::new(Settings { eq_saved: Some(EqSaved { current: Some(4), bass_level: Some(2), custom: vec![] }), ..Default::default() });
    d.connected(0, "X".into());
    assert_eq!(d.snapshot().eq_current, Some(4));
    assert_eq!(d.snapshot().bass_level, Some(2));
}

#[test]
fn a_stand_in_case_level_shows_while_the_link_gives_none() {
    let mut d = Driver::new(Settings::default());
    d.connected(0, "X".into());
    d.on_bytes(5, 0, &build_packet(0x8106, 1, &[0, 1, 1, 0x5A]));
    d.case_stand_in(10, 80, false);
    assert_eq!(d.common().battery[2].map(|l| l.value), Some(80));
    // The link's own case level wins.
    d.on_bytes(20, 0, &build_packet(0x8106, 1, &[0, 1, 3, 0x41]));
    assert_eq!(d.common().battery[2].map(|l| l.value), Some(0x41));
}

#[test]
fn the_levels_of_the_last_link_show_until_the_buds_report() {
    let mut d = Driver::new(Settings::default());
    d.connected(0, "X".into());
    d.on_bytes(5, 0, &build_packet(0x8106, 1, &[0, 2, 1, 0x5A, 3, 0x3C]));
    d.disconnected(10);
    d.connected(20, "X".into());
    assert_eq!(d.common().battery[2].map(|l| l.value), Some(0x3C));
    // Other buds start empty.
    d.disconnected(30);
    d.connected(40, "Y".into());
    assert_eq!(d.common().battery[2], None);
}

/// Runs the init to its end; returns the time.
fn init(d: &mut Driver) -> u64 {
    d.connected(0, "X".into());
    let mut now = 0;
    while let Some(t) = d.next_wake() {
        if t > 60_000 { break; }
        now = t.max(now + 1);
        d.tick(now);
    }
    now
}

#[test]
fn the_battery_is_read_every_5_minutes() {
    use buds_core::oppo::driver::BATTERY_POLL_MS;
    let mut d = Driver::new(Settings::default());
    let end = init(&mut d);
    assert_eq!(d.next_wake(), Some(end + BATTERY_POLL_MS));
    assert!(sent(&d.tick(end + BATTERY_POLL_MS - 1)).is_empty());
    assert_eq!(sent(&d.tick(end + BATTERY_POLL_MS)), [0x0106]);
    assert_eq!(d.next_wake(), Some(end + 2 * BATTERY_POLL_MS));
}

#[test]
fn the_all_zero_wear_push_reads_the_battery() {
    let mut d = Driver::new(Settings::default());
    let end = init(&mut d);
    // 0x0204 subType 02: 3 parts, all 0 (lid closed).
    let e = d.on_bytes(end + 1, 0, &build_packet(0x0204, 1, &[2, 3, 1, 0, 2, 0, 3, 0]));
    assert_eq!(sent(&e), [0x0106]);
    assert!(e.iter().any(|e| matches!(e, Effect::LidClose)));
    let e = d.on_bytes(end + 2, 0, &build_packet(0x0204, 2, &[2, 3, 1, 3, 2, 3, 3, 4]));
    assert!(sent(&e).is_empty());
    assert!(!e.iter().any(|e| matches!(e, Effect::LidClose)));
}

/// Fall detection: wear bit 3 with switch `16` on asks the shell once for each fall.
#[test]
fn the_fall_flag_with_the_lost_reminder_on_notifies_once() {
    let fallen = |e: &[Effect]| e.iter().filter(|e| matches!(e, Effect::Fallen)).count();
    let mut d = Driver::new(Settings::default());
    let end = init(&mut d);
    // Push 02: left in ear with bit 3, right in ear. Switch 16 not reported yet: no notice.
    assert_eq!(fallen(&d.on_bytes(end + 1, 0, &build_packet(0x0204, 1, &[2, 2, 1, 0x0B, 2, 3]))), 0);
    d.on_bytes(end + 2, 0, &build_packet(0x810D, 2, &[0, 1, 0x16, 1]));
    assert_eq!(fallen(&d.on_bytes(end + 3, 0, &build_packet(0x0204, 3, &[2, 2, 1, 0x09, 2, 3]))), 0, "still the same fall");
    assert_eq!(fallen(&d.on_bytes(end + 4, 0, &build_packet(0x0204, 4, &[2, 2, 1, 1, 2, 3]))), 0);
    assert_eq!(fallen(&d.on_bytes(end + 5, 0, &build_packet(0x0204, 5, &[2, 2, 1, 0x09, 2, 3]))), 1);
    assert_eq!(fallen(&d.on_bytes(end + 6, 0, &build_packet(0x0204, 6, &[2, 2, 1, 0x09, 2, 3]))), 0);
    // Switch off: no notice.
    d.on_bytes(end + 7, 0, &build_packet(0x810D, 7, &[0, 1, 0x16, 0]));
    d.on_bytes(end + 8, 0, &build_packet(0x0204, 8, &[2, 2, 1, 1, 2, 3]));
    assert_eq!(fallen(&d.on_bytes(end + 9, 0, &build_packet(0x0204, 9, &[2, 2, 1, 0x09, 2, 3]))), 0);
}

/// A gesture push names the side, the gesture and the function for the shell ("Open app" on Android).
#[test]
fn a_gesture_push_tells_the_shell_which_gesture_fired() {
    let mut d = Driver::new(Settings::default());
    let end = init(&mut d);
    // His Buds 4, right triple tap set to voice assistant: `F1 02 01 03 03 03`.
    let e = d.on_bytes(end + 1, 0, &build_packet(0x0204, 1, &[0xF1, 2, 1, 3, 3, 3]));
    assert!(e.iter().any(|e| matches!(e, Effect::Gesture { side: 2, act: 3, func: 3 })));
    assert!(!e.iter().any(|e| matches!(e, Effect::State)));
}

/// Case level 0 or no case cell: the shell is asked for a level from outside the link (the BLE advertisement).
#[test]
fn a_battery_report_without_a_case_level_asks_for_one() {
    let unknown = |cells: &[u8]| {
        let mut d = Driver::new(Settings::default());
        let end = init(&mut d);
        d.on_bytes(end + 1, 0, &build_packet(0x8106, 0xF0, cells)).into_iter().any(|e| matches!(e, Effect::CaseUnknown))
    };
    assert!(unknown(&[0, 3, 1, 0x46, 2, 0x46, 3, 0]));
    assert!(unknown(&[0, 2, 1, 0x46, 2, 0x46]));
    assert!(!unknown(&[0, 3, 1, 0x46, 2, 0x46, 3, 0x32]));
}

#[test]
fn find_phone_rings_only_on_a_find_phone_model() {
    let rings = |manual: Option<&str>| {
        let mut d = Driver::new(Settings { model_manual: manual.map(Into::into), ..Default::default() });
        let end = init(&mut d);
        d.on_bytes(end + 1, 0, &build_packet(0x0502, 1, &[0x05]))
            .into_iter().any(|e| matches!(e, Effect::FindPhone(true)))
    };
    assert!(rings(Some("050812")));
    assert!(!rings(None));
}

#[test]
fn switches_stay_null_until_the_status_read_answers() {
    // An empty map would erase the phone's saved reply, and with it the home rows of the last buds.
    use buds_core::oppo::app_json::state;
    let mut d = Driver::new(Settings::default());
    d.connected(0, "X".into());
    assert!(state(&d)["switches"].is_null());
    d.on_bytes(5, 0, &build_packet(0x810D, 1, &[0, 1, 0x04, 1]));
    assert_eq!(state(&d)["switches"]["4"], 1);
    d.disconnected(10);
    assert!(state(&d)["switches"].is_null());
}

#[test]
fn the_init_reads_the_eq() {
    // Issue D1 #260: with no EQ read on connect, a custom EQ was gone after re-entering the app.
    // The default caps list nothing, so the reads go in one 0x012F batch: each entry is cmd (u16 LE), length 0.
    let mut d = Driver::new(Settings::default());
    d.connected(0, "X".into());
    let (mut batch, mut now) = (Vec::new(), 0);
    while let Some(t) = d.next_wake() {
        if t > 60_000 { break; }
        now = t.max(now + 1);
        for e in d.tick(now) {
            if let Effect::Send(p) = e { if cmd_of(&p) == 0x012F { batch = p; } }
        }
    }
    let has = |c: u16| { let b = [c.to_le_bytes()[0], c.to_le_bytes()[1], 0, 0]; batch.windows(4).any(|w| w == b) };
    assert!(has(0x010F), "EQ read missing: {batch:x?}");
    assert!(has(0x0122), "custom EQ read missing: {batch:x?}");
}
