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

/// Buds 4: an ANC write leaves the state alone; the reply reads the mode back, and the read decides.
#[test]
fn an_anc_write_shows_only_what_the_buds_report() {
    let mut d = Driver::new(Settings { model_manual: Some("065414".into()), ..Default::default() });
    let end = init(&mut d);
    // The buds report Off (raw 0x0008).
    d.on_bytes(end + 1, 0, &build_packet(0x810C, 1, &[0, 1, 1, 0x08, 0]));
    assert_eq!(d.snapshot().anc.as_deref(), Some("Off"));
    assert_eq!(sent(&d.command(end + 2, Cmd::Anc("Transparency".into()))), [0x0404]);
    assert_eq!(d.snapshot().anc.as_deref(), Some("Off"), "no optimistic mode");
    // The write's reply asks for the mode.
    assert_eq!(sent(&d.on_bytes(end + 3, 0, &build_packet(0x8404, 2, &[0]))), [0x010C]);
    // The buds kept Off: the read wins.
    d.on_bytes(end + 4, 0, &build_packet(0x810C, 3, &[0, 1, 1, 0x08, 0]));
    assert_eq!(d.snapshot().anc.as_deref(), Some("Off"));
    // Their push of the new mode sets it.
    d.on_bytes(end + 5, 0, &build_packet(0x0204, 4, &[3, 1, 1, 0x00, 0x01]));
    assert_eq!(d.snapshot().anc.as_deref(), Some("Transparency"));
    // A hold-cycle reply with no mode write pending reads nothing.
    assert!(sent(&d.on_bytes(end + 6, 0, &build_packet(0x8404, 5, &[0]))).is_empty());
}

/// A preset the Android app created with the range 0 to 0 (report 389) gets the real range at its next select or edit.
#[test]
fn a_saved_preset_with_no_gain_range_gets_one() {
    use buds_core::types::{Preset, EQ_RANGE};
    let mut d = Driver::new(Settings { model_manual: Some("065414".into()), ..Default::default() });
    let end = init(&mut d);
    let p = Preset { tag: [0, 0], id: 4, ..Preset::new("A", vec![62]) };
    let mut frames: Vec<Vec<u8>> = Vec::new();
    for e in d.command(end + 1, Cmd::EqSave(p)) { if let Effect::Send(f) = e { frames.push(f); } }
    let f = frames.iter().find(|f| cmd_of(f) == 0x0418).expect("a save");
    assert_eq!(f[9..13], [0x02, EQ_RANGE[0], EQ_RANGE[1], 4]);
}

/// A noise pick shows as pending until the buds report it. The read-back can still have the old mode (Buds Z2, report 387).
#[test]
fn an_anc_pick_stays_pending_until_the_buds_report_it() {
    use buds_core::feature_sync::ACK_MS;
    let mut d = Driver::new(Settings { model_manual: Some("065414".into()), ..Default::default() });
    let end = init(&mut d);
    d.on_bytes(end + 1, 0, &build_packet(0x810C, 1, &[0, 1, 1, 0x08, 0]));
    assert_eq!(d.snapshot().anc_pending, None);
    d.command(end + 2, Cmd::Anc("Transparency".into()));
    assert_eq!(d.snapshot().anc_pending.as_deref(), Some("Transparency"));
    assert_eq!(d.common().noise_pending.as_deref(), Some("Transparency"));
    // The reply alone does not settle it, nor a read-back that still has the old mode.
    d.on_bytes(end + 3, 0, &build_packet(0x8404, 2, &[0]));
    assert_eq!(d.snapshot().anc_pending.as_deref(), Some("Transparency"));
    d.on_bytes(end + 4, 0, &build_packet(0x810C, 3, &[0, 1, 1, 0x08, 0]));
    assert_eq!(d.snapshot().anc_pending.as_deref(), Some("Transparency"));
    d.on_bytes(end + 5, 0, &build_packet(0x0204, 4, &[3, 1, 1, 0x00, 0x01]));
    assert_eq!(d.snapshot().anc_pending, None);
    assert_eq!(d.snapshot().anc.as_deref(), Some("Transparency"));
    // Buds that ack a write and keep the old mode: the pick ends at the deadline.
    d.command(end + 6, Cmd::Anc("Off".into()));
    d.on_bytes(end + 7, 0, &build_packet(0x8404, 5, &[0]));
    d.on_bytes(end + 8, 0, &build_packet(0x810C, 6, &[0, 1, 1, 0x00, 0x01]));
    assert_eq!(d.snapshot().anc_pending.as_deref(), Some("Off"));
    d.tick(end + 7 + ACK_MS);
    assert_eq!(d.snapshot().anc_pending, None);
    assert_eq!(d.snapshot().anc.as_deref(), Some("Transparency"));
}

#[test]
fn quick_anc_taps_keep_the_last_pick() {
    let mut d = Driver::new(Settings { model_manual: Some("065414".into()), ..Default::default() });
    let end = init(&mut d);
    d.on_bytes(end + 1, 0, &build_packet(0x810C, 1, &[0, 1, 1, 0x08, 0]));
    d.command(end + 2, Cmd::Anc("Transparency".into()));
    d.command(end + 3, Cmd::Anc("ANC-Medium".into()));
    // Reply and read-back of the first write: the last pick stays.
    assert_eq!(sent(&d.on_bytes(end + 4, 0, &build_packet(0x8404, 2, &[0]))), [0x010C]);
    assert_eq!(d.snapshot().anc_pending.as_deref(), Some("ANC-Medium"));
    d.on_bytes(end + 5, 0, &build_packet(0x810C, 3, &[0, 1, 1, 0x00, 0x01]));
    assert_eq!(d.snapshot().anc.as_deref(), Some("Transparency"));
    assert_eq!(d.snapshot().anc_pending.as_deref(), Some("ANC-Medium"));
    // A push between the taps does not clear it either.
    d.on_bytes(end + 6, 0, &build_packet(0x0204, 4, &[3, 1, 1, 0x00, 0x01]));
    assert_eq!(d.snapshot().anc_pending.as_deref(), Some("ANC-Medium"));
    // The second reply and its read-back settle it.
    assert_eq!(sent(&d.on_bytes(end + 7, 0, &build_packet(0x8404, 5, &[0]))), [0x010C]);
    assert_eq!(d.snapshot().anc_pending.as_deref(), Some("ANC-Medium"));
    d.on_bytes(end + 8, 0, &build_packet(0x810C, 6, &[0, 1, 1, 0x02, 0]));
    assert_eq!(d.snapshot().anc_pending, None);
    assert_eq!(d.snapshot().anc.as_deref(), Some("ANC-Medium"));
}

#[test]
fn a_refused_anc_write_clears_the_pick() {
    let mut d = Driver::new(Settings { model_manual: Some("065414".into()), ..Default::default() });
    let end = init(&mut d);
    d.command(end + 1, Cmd::Anc("Transparency".into()));
    d.on_bytes(end + 2, 0, &build_packet(0x8404, 1, &[0x0E]));
    assert_eq!(d.snapshot().anc_pending, None);
}

#[test]
fn an_unanswered_anc_write_clears_the_pick_at_the_deadline() {
    use buds_core::feature_sync::ACK_MS;
    let mut d = Driver::new(Settings { model_manual: Some("065414".into()), ..Default::default() });
    let end = init(&mut d);
    d.command(end + 1, Cmd::Anc("Transparency".into()));
    let wake = d.next_wake().expect("a deadline");
    assert!(wake <= end + 1 + ACK_MS);
    d.tick(end + ACK_MS);
    assert_eq!(d.snapshot().anc_pending.as_deref(), Some("Transparency"));
    let e = d.tick(end + 1 + ACK_MS);
    assert_eq!(d.snapshot().anc_pending, None);
    assert!(e.iter().any(|e| matches!(e, Effect::State)));
}

#[test]
fn a_link_drop_clears_the_anc_pick() {
    let mut d = Driver::new(Settings { model_manual: Some("065414".into()), ..Default::default() });
    let end = init(&mut d);
    d.command(end + 1, Cmd::Anc("Transparency".into()));
    d.disconnected(end + 2);
    assert_eq!(d.snapshot().anc_pending, None);
    assert_eq!(d.common().noise_pending, None);
}

/// The alert volume changes only from the buds: the ack's level, then the read after it.
#[test]
fn the_alert_volume_follows_the_ack_and_the_read() {
    let mut d = Driver::new(Settings::default());
    let end = init(&mut d);
    d.on_bytes(end + 1, 0, &build_packet(0x8130, 1, &[0, 5]));
    assert_eq!(sent(&d.command(end + 2, Cmd::AlertVolume(8))), [0x0427]);
    assert_eq!(d.snapshot().alert_volume, Some(5), "no optimistic level");
    assert_eq!(sent(&d.tick(end + 2 + 250)), [0x0130]);
    d.on_bytes(end + 300, 0, &build_packet(0x8427, 2, &[0, 8]));
    assert_eq!(d.snapshot().alert_volume, Some(8));
    // The read shows what the buds kept.
    d.on_bytes(end + 301, 0, &build_packet(0x8130, 3, &[0, 7]));
    assert_eq!(d.snapshot().alert_volume, Some(7));
}

/// Runs the queued steps until `until`.
fn run_to(d: &mut Driver, from: u64, until: u64) -> Vec<u16> {
    let mut all = Vec::new();
    let mut now = from;
    while let Some(t) = d.next_wake() {
        if t > until { break; }
        now = t.max(now + 1);
        all.extend(sent(&d.tick(now)));
    }
    all
}

/// A switch write changes nothing until the buds report; the buds' last report wins, a stale one included.
#[test]
fn a_switch_write_shows_only_what_the_buds_report() {
    use buds_core::types::{FEATURE_DUAL, FEATURE_GAME_EQ};
    let feature = |d: &Driver, id: u8| d.snapshot().features.iter().find(|x| x.0 == id).map(|x| x.1);
    for (id, c) in [(0x04u8, Cmd::Features(vec![(0x04, true)])), (FEATURE_DUAL, Cmd::Dual(true)), (FEATURE_GAME_EQ, Cmd::GameEq(true))] {
        let mut d = Driver::new(Settings::default());
        let end = init(&mut d);
        d.on_bytes(end + 1, 0, &build_packet(0x810D, 1, &[0, 1, id, 0]));
        assert_eq!(sent(&d.command(end + 2, c))[0], 0x0403);
        assert_eq!(feature(&d, id), Some(0), "no optimistic value for {id:02X}");
        assert!(run_to(&mut d, end + 2, end + 2000).contains(&0x010D), "read-back for {id:02X}");
        assert_eq!(feature(&d, id), Some(0), "still no value before the reply for {id:02X}");
        // The read-back says on: shown.
        d.on_bytes(end + 2001, 0, &build_packet(0x810D, 2, &[0, 1, id, 1]));
        assert_eq!(feature(&d, id), Some(1));
        // A later report that differs wins at once: no hold window.
        d.on_bytes(end + 2002, 0, &build_packet(0x0503, 3, &[1, id, 0]));
        assert_eq!(feature(&d, id), Some(0), "the buds' report wins for {id:02X}");
    }
}

#[test]
fn a_basswave_write_shows_only_what_the_buds_report() {
    let mut d = Driver::new(Settings::default());
    let end = init(&mut d);
    d.on_bytes(end + 1, 0, &build_packet(0x810D, 1, &[0, 1, 0x1D, 0]));
    d.command(end + 2, Cmd::BassWave(true));
    assert_eq!(d.snapshot().bass_on, Some(false));
    assert!(run_to(&mut d, end + 2, end + 2000).contains(&0x010D));
    d.on_bytes(end + 2001, 0, &build_packet(0x810D, 2, &[0, 1, 0x1D, 1]));
    assert_eq!(d.snapshot().bass_on, Some(true));
    d.on_bytes(end + 2002, 0, &build_packet(0x810D, 3, &[0, 1, 0x1D, 0]));
    assert_eq!(d.snapshot().bass_on, Some(false));
}

/// EQ pick and bass level: no state until the EQ read-back, which wins even when it differs.
#[test]
fn an_eq_write_shows_only_what_the_buds_report() {
    let mut d = Driver::new(Settings::default());
    let end = init(&mut d);
    d.on_bytes(end + 1, 0, &build_packet(0x810F, 1, &[0, 1]));
    d.on_bytes(end + 1, 0, &build_packet(0x8124, 1, &[0, 0, 0, 2]));
    d.command(end + 2, Cmd::EqBuiltIn(3));
    d.command(end + 3, Cmd::BassLevel(4, 0));
    assert_eq!(d.snapshot().eq_current, Some(1), "no optimistic pick");
    assert_eq!(d.snapshot().bass_level, Some(2), "no optimistic level");
    assert!(run_to(&mut d, end + 3, end + 3000).contains(&0x010F));
    assert_eq!(d.snapshot().eq_current, Some(1));
    // The buds kept the old preset: the read wins at once.
    d.on_bytes(end + 3001, 0, &build_packet(0x810F, 2, &[0, 1]));
    assert_eq!(d.snapshot().eq_current, Some(1));
    d.on_bytes(end + 3002, 0, &build_packet(0x810F, 3, &[0, 3]));
    assert_eq!(d.snapshot().eq_current, Some(3));
    d.on_bytes(end + 3003, 0, &build_packet(0x8124, 4, &[0, 0, 0, 4]));
    assert_eq!(d.snapshot().bass_level, Some(4));
}

/// Game sound type, 3D audio type, head gesture type and tap level: the read-back sets them, never the write.
#[test]
fn typed_writes_show_only_what_the_buds_report() {
    let mut d = Driver::new(Settings::default());
    let end = init(&mut d);
    d.on_bytes(end + 1, 0, &build_packet(0x812B, 1, &[0, 0, 2, 0, 3]));
    d.on_bytes(end + 1, 0, &build_packet(0x812A, 1, &[0, 0]));
    d.on_bytes(end + 1, 0, &build_packet(0x8134, 1, &[0, 0]));
    d.on_bytes(end + 1, 0, &build_packet(0x8133, 1, &[0, 2, 3]));
    for c in [Cmd::GameSoundType(3), Cmd::SpatialType(2), Cmd::HeadMotion(1), Cmd::TapLevel(4)] { d.command(end + 2, c); }
    let reads = run_to(&mut d, end + 2, end + 5000);
    for r in [0x012B, 0x012A, 0x0134, 0x0133] { assert!(reads.contains(&r), "read-back {r:04X} missing: {reads:04X?}"); }
    let s = d.snapshot();
    assert_eq!((s.game_sound.as_ref().map(|g| g.0), s.spatial_type, s.head_motion, s.tap_level), (Some(0), Some(0), Some(0), Some((2, 3))));
    d.on_bytes(end + 5001, 0, &build_packet(0x812B, 2, &[0, 3, 2, 0, 3]));
    d.on_bytes(end + 5001, 0, &build_packet(0x812A, 2, &[0, 2]));
    d.on_bytes(end + 5001, 0, &build_packet(0x8134, 2, &[0, 1]));
    d.on_bytes(end + 5001, 0, &build_packet(0x8133, 2, &[0, 4, 3]));
    let s = d.snapshot();
    assert_eq!((s.game_sound.as_ref().map(|g| g.0), s.spatial_type, s.head_motion, s.tap_level), (Some(3), Some(2), Some(1), Some((4, 3))));
}

/// Buds 4: a refused ANC level write keeps the old level; a level the buds took names the plain ANC report.
#[test]
fn an_anc_level_is_stored_only_when_the_buds_take_it() {
    let mut d = Driver::new(Settings { model_manual: Some("065414".into()), ..Default::default() });
    let end = init(&mut d);
    // Plain noise cancelling (report bit 1), no level known: the first level.
    d.on_bytes(end + 1, 0, &build_packet(0x810C, 1, &[0, 1, 1, 0x02, 0]));
    assert_eq!(d.snapshot().anc.as_deref(), Some("ANC-Light"));
    // Refused with no bud in an ear (status 0E): the read-back keeps the old level.
    d.command(end + 2, Cmd::Anc("ANC-Deep".into()));
    assert_eq!(sent(&d.on_bytes(end + 3, 0, &build_packet(0x8404, 2, &[0x0E]))), [0x010C]);
    d.on_bytes(end + 4, 0, &build_packet(0x810C, 3, &[0, 1, 1, 0x02, 0]));
    assert_eq!(d.snapshot().anc.as_deref(), Some("ANC-Light"));
    // Taken (status 0): the read-back names the new level.
    d.command(end + 5, Cmd::Anc("ANC-Deep".into()));
    d.on_bytes(end + 6, 0, &build_packet(0x8404, 4, &[0]));
    d.on_bytes(end + 7, 0, &build_packet(0x810C, 5, &[0, 1, 1, 0x02, 0]));
    assert_eq!(d.snapshot().anc.as_deref(), Some("ANC-Deep"));
    // A noise-cancelling push also means the buds took it.
    d.command(end + 8, Cmd::Anc("ANC-Medium".into()));
    d.on_bytes(end + 9, 0, &build_packet(0x0204, 6, &[3, 1, 1, 0x02, 0x00]));
    assert_eq!(d.snapshot().anc.as_deref(), Some("ANC-Medium"));
}

/// A refused plain switch write raises the notice, as an engine refusal does.
#[test]
fn a_refused_switch_write_raises_the_notice() {
    use buds_core::feature_sync::ToastKind;
    let mut d = Driver::new(Settings::default());
    let end = init(&mut d);
    let e = d.command(end + 1, Cmd::Features(vec![(0x04, true)]));
    let seq = e.iter().find_map(|e| match e { Effect::Send(p) if cmd_of(p) == 0x0403 => Some(buds_core::types::seq_of(p)), _ => None }).unwrap();
    d.on_bytes(end + 2, 0, &build_packet(0x8403, seq, &[2]));
    let n = d.snapshot().notice.expect("notice");
    assert_eq!((n.key, n.kind), (0x04, ToastKind::RefusedNow));
}

/// The seq byte of the last frame of `cmd` in `e`.
fn seq_sent(e: &[Effect], cmd: u16) -> u8 {
    e.iter().rev().find_map(|e| match e { Effect::Send(p) if cmd_of(p) == cmd => Some(buds_core::types::seq_of(p)), _ => None }).unwrap()
}

/// The write's ack with status 0 applies the value; a non-zero status keeps the old one; a later read that differs wins.
#[test]
fn a_write_ack_applies_the_value_and_a_later_read_wins() {
    let mut d = Driver::new(Settings::default());
    let end = init(&mut d);
    d.on_bytes(end + 1, 0, &build_packet(0x810D, 1, &[0, 1, 0x04, 0]));
    d.on_bytes(end + 1, 0, &build_packet(0x812A, 1, &[0, 0]));
    d.on_bytes(end + 1, 0, &build_packet(0x8133, 1, &[0, 2, 3]));
    let feature = |d: &Driver| d.snapshot().features.iter().find(|x| x.0 == 0x04).map(|x| x.1);

    // Refused: the old value stays.
    let s = seq_sent(&d.command(end + 2, Cmd::Features(vec![(0x04, true)])), 0x0403);
    d.on_bytes(end + 3, 0, &build_packet(0x8403, s, &[2]));
    assert_eq!(feature(&d), Some(0));
    run_to(&mut d, end + 3, end + 2000);
    // Accepted: shown at the ack.
    let s = seq_sent(&d.command(end + 2001, Cmd::Features(vec![(0x04, true)])), 0x0403);
    d.on_bytes(end + 2002, 0, &build_packet(0x8403, s, &[0]));
    assert_eq!(feature(&d), Some(1));
    // The read-back says off: it wins.
    d.on_bytes(end + 2003, 0, &build_packet(0x810D, 2, &[0, 1, 0x04, 0]));
    assert_eq!(feature(&d), Some(0));
    run_to(&mut d, end + 2003, end + 4000);

    // A typed write the buds ack: shown, then the read-back wins.
    let s = seq_sent(&d.command(end + 4001, Cmd::SpatialType(2)), 0x0422);
    d.on_bytes(end + 4002, 0, &build_packet(0x8422, s, &[0]));
    assert_eq!(d.snapshot().spatial_type, Some(2));
    d.on_bytes(end + 4003, 0, &build_packet(0x812A, 3, &[0, 1]));
    assert_eq!(d.snapshot().spatial_type, Some(1));
    run_to(&mut d, end + 4003, end + 6000);
    let s = seq_sent(&d.command(end + 6001, Cmd::TapLevel(4)), 0x042D);
    d.on_bytes(end + 6002, 0, &build_packet(0x842D, s, &[1]));
    assert_eq!(d.snapshot().tap_level, Some((2, 3)), "refused tap level keeps the old one");
}

/// A second write before the first ack replaces the waiting value: the first ack applies nothing.
#[test]
fn a_second_write_replaces_the_waiting_value() {
    let mut d = Driver::new(Settings::default());
    let end = init(&mut d);
    d.on_bytes(end + 1, 0, &build_packet(0x810F, 1, &[0, 1]));
    let e = d.command(end + 2, Cmd::EqBuiltIn(2));
    let first = seq_sent(&e, 0x0406);
    // The second pick goes out after the first one's reads.
    let mut sent_second = None;
    let mut now = end + 2;
    d.command(end + 3, Cmd::EqBuiltIn(3));
    while let Some(t) = d.next_wake() {
        if t > end + 5000 { break; }
        now = t.max(now + 1);
        let e = d.tick(now);
        if e.iter().any(|e| matches!(e, Effect::Send(p) if cmd_of(p) == 0x0406)) { sent_second = Some(seq_sent(&e, 0x0406)); }
    }
    let second = sent_second.expect("second pick sent");
    d.on_bytes(now + 1, 0, &build_packet(0x8406, first, &[0]));
    assert_eq!(d.snapshot().eq_current, Some(1), "the replaced write applies nothing");
    d.on_bytes(now + 2, 0, &build_packet(0x8406, second, &[0]));
    assert_eq!(d.snapshot().eq_current, Some(3));
}

/// Buds that list no read for these settings get no read; the ack alone shows the value.
#[test]
fn unlisted_reads_are_not_sent() {
    let mut d = Driver::new(Settings::default());
    let end = init(&mut d);
    // A bitmap that lists only the commands every model has.
    d.on_bytes(end + 1, 0, &build_packet(0x8100, 1, &[0, 0]));
    for (i, (c, write)) in [(Cmd::HeadMotion(1), 0x0431u16), (Cmd::SpatialType(1), 0x0422), (Cmd::TapLevel(3), 0x042D), (Cmd::GameSoundType(1), 0x0423)].into_iter().enumerate() {
        let t = end + 2 + i as u64 * 3000;
        let e = d.command(t, c);
        assert_eq!(sent(&e), [write]);
        let s = seq_sent(&e, write);
        assert!(run_to(&mut d, t, t + 2000).is_empty(), "no read after {write:04X}");
        d.on_bytes(t + 2001, 0, &build_packet(write | 0x8000, s, &[0]));
    }
    assert_eq!((d.snapshot().head_motion, d.snapshot().spatial_type, d.snapshot().tap_level), (Some(1), Some(1), Some((3, 0))));
}

#[test]
fn a_refused_write_counts_as_a_nak_for_the_model_test() {
    let mut d = Driver::new(Settings { model_manual: Some("065414".into()), ..Default::default() });
    let end = init(&mut d);
    d.command(end + 1, Cmd::Anc("Transparency".into()));
    d.on_bytes(end + 2, 0, &build_packet(0x8404, 1, &[1]));
    assert_eq!(d.snapshot().write_naks, 1, "any non-zero ANC status");
    assert_eq!(d.snapshot().anc_refused, 0, "only status 14 shows the in-ear hint");
    // A plain write: the ack of status 1 counts, the one of status 0 does not.
    d.on_bytes(end + 3, 0, &build_packet(0x810F, 1, &[0, 1]));
    let seq = seq_sent(&d.command(end + 4, Cmd::EqBuiltIn(3)), 0x0406);
    d.on_bytes(end + 5, 0, &build_packet(0x8406, seq, &[1]));
    assert_eq!(d.snapshot().write_naks, 2);
}

#[test]
fn a_gesture_read_and_a_find_answer_count_for_the_model_test() {
    let mut d = Driver::new(Settings { model_manual: Some("065414".into()), ..Default::default() });
    let end = init(&mut d);
    d.on_bytes(end + 1, 0, &build_packet(0x8108, 1, &[0, 1, 1, 1, 2, 5]));
    let reads = d.snapshot().keyfn_reads;
    // The write shows at once, but only the read after it counts: refused buds report the old function.
    d.command(end + 2, Cmd::Gesture(1, 2, 6));
    assert_eq!((d.snapshot().keyfn.as_ref().unwrap()[0][3], d.snapshot().keyfn_reads), (6, reads));
    d.on_bytes(end + 700, 0, &build_packet(0x8108, 2, &[0, 1, 1, 1, 2, 5]));
    assert_eq!((d.snapshot().keyfn.as_ref().unwrap()[0][3], d.snapshot().keyfn_reads), (5, reads + 1));
    assert_eq!(d.snapshot().find_ack, (0, 0));
    d.on_bytes(end + 701, 0, &build_packet(0x8400, 3, &[0]));
    assert_eq!(d.snapshot().find_ack, (0, 1));
}

#[test]
fn the_volume_enhancer_shows_what_the_buds_report() {
    let mut d = Driver::new(Settings::default());
    let end = init(&mut d);
    // The capability reply of the realme Buds Air 5: bit 11 lists the write and its read.
    d.on_bytes(end + 1, 0, &build_packet(0x8100, 1, &[0, 0xBF, 0x0F, 0x5A, 0x00]));
    d.on_bytes(end + 2, 0, &build_packet(0x8110, 2, &[0, 0]));
    assert_eq!(d.snapshot().volume_enhancer, Some(false));
    let e = d.command(end + 3, Cmd::VolumeEnhancer(true));
    let s = seq_sent(&e, 0x0407);
    assert!(run_to(&mut d, end + 4, end + 400).contains(&0x0110));
    d.on_bytes(end + 401, 0, &build_packet(0x8407, s, &[0]));
    assert_eq!(d.snapshot().volume_enhancer, Some(true));
    // The read has the last word.
    d.on_bytes(end + 402, 0, &build_packet(0x8110, 3, &[0, 0]));
    assert_eq!(d.snapshot().volume_enhancer, Some(false));
}

/// Report #425, OnePlus Nord Buds 2: the first frames of a link got no reply.
#[test]
fn lost_init_replies_are_asked_again() {
    let mut d = Driver::new(Settings::default());
    d.connected(0, "X".into());
    assert_eq!(run_to(&mut d, 0, 1500), [0x0100, 0x0103, 0x0200, 0x0100, 0x0103, 0x0200]);
    // The second ask is answered: the bitmap lists `0x0403` and not `0x012B`, so low latency is id 06.
    d.on_bytes(1550, 0, &build_packet(0x8100, 1, &[0, 0x80]));
    d.on_bytes(1550, 0, &build_packet(0x8103, 2, &[0, 0x14, 0x24, 0x06]));
    let rest = run_to(&mut d, 1550, 30_000);
    assert!(rest.contains(&0x010D) && !rest.contains(&0x0100) && !rest.contains(&0x0103), "{rest:04X?}");
    let e = d.command(30_000, Cmd::LowLatency(true));
    assert!(e.iter().any(|e| matches!(e, Effect::Send(p) if cmd_of(p) == 0x0403 && p.ends_with(&[0x06, 1]))));
}

#[test]
fn buds_that_never_answer_the_init_still_become_ready() {
    let mut d = Driver::new(Settings::default());
    d.connected(0, "X".into());
    let (mut now, mut all, mut ready) = (0, Vec::new(), false);
    while let Some(t) = d.next_wake() {
        if t > 60_000 { break; }
        now = t.max(now + 1);
        let e = d.tick(now);
        ready |= e.iter().any(|e| matches!(e, Effect::Ready));
        all.extend(sent(&e));
    }
    assert!(ready);
    // The first ask and 6 more, then the reads go out once.
    assert_eq!(all.iter().filter(|&&c| c == 0x0100).count(), 7);
    // With no list every command counts as supported: the reads go out in one batch.
    assert_eq!(all.iter().filter(|&&c| c == 0x012F).count(), 1);
}

/// The Nord Buds 3r answer the handshake and never the product id read: the init does not wait for it.
#[test]
fn a_product_id_that_never_comes_does_not_hold_the_init() {
    let mut d = Driver::new(Settings::default());
    d.connected(0, "X".into());
    run_to(&mut d, 0, 400);
    d.on_bytes(400, 0, &build_packet(0x8100, 1, &[0, 0x80]));
    let rest = run_to(&mut d, 400, 2000);
    // Asked once, at 500 ms.
    assert!(rest.contains(&0x010D) && !rest.contains(&0x0100) && rest.iter().filter(|&&c| c == 0x0103).count() == 1, "{rest:04X?}");
}

/// Report #414, realme Buds Wireless 3 Neo: each reply carries the buds' own sequence byte.
#[test]
fn the_wireless_3_neo_answers_with_its_own_seq() {
    let mut d = Driver::new(Settings::default());
    d.connected(0, "realme Buds Wireless 3 Neo".into());
    let now = run_to_end(&mut d);
    // Report #414: no find earbuds on these (`noFind`).
    assert!(!d.common().features.contains("find"));
    d.command(now, Cmd::LowLatency(true));
    // The log's frames: the ack of our `C1` carries `26`, then the push.
    d.on_bytes(now + 50, 0, &[0xAA, 0x08, 0x04, 0x00, 0x03, 0x84, 0x26, 0x01, 0x00, 0x00]);
    d.on_bytes(now + 52, 0, &[0xAA, 0x09, 0x04, 0x00, 0x04, 0x02, 0x28, 0x02, 0x00, 0x05, 0x01]);
    run_to(&mut d, now + 52, now + 10_000);
    assert_eq!(d.snapshot().low_latency, Some(true));
    assert!(d.snapshot().busy.is_empty());
    assert!(d.snapshot().notice.is_none());
}

/// Runs the queued steps to the end of the init; returns the time.
fn run_to_end(d: &mut Driver) -> u64 {
    run_to(d, 0, 30_000);
    30_000
}

fn packets(e: &[Effect], cmd: u16) -> Vec<Vec<u8>> {
    e.iter().filter_map(|e| match e { Effect::Send(p) if cmd_of(p) == cmd => Some(p[9..].to_vec()), _ => None }).collect()
}

/// Reports #418 and #421: the T110 and T01 store only the first entry of a list, so each frame carries one.
#[test]
fn gesture_writes_go_one_by_one_and_end_with_one_read() {
    let mut d = Driver::new(Settings::default());
    let t = init(&mut d);
    let table = |e: &[u8]| build_packet(0x8108, 1, &[&[0, (e.len() / 4) as u8][..], e].concat());
    d.on_bytes(t, 0, &table(&[1, 1, 2, 1, 2, 1, 2, 1, 1, 1, 3, 6]));
    let e = d.command(t + 1, Cmd::Gestures(vec![[1, 2, 0], [2, 2, 1], [1, 3, 5]]));
    // Right double tap has its function already: no write for it.
    assert_eq!(packets(&e, 0x0401), [[1, 1, 1, 2, 0]]);
    assert!(d.snapshot().keyfn_pending);
    // A second command waits for the whole first one.
    assert!(sent(&d.command(t + 2, Cmd::Gestures(vec![[2, 2, 0]]))).is_empty());
    // Status 01 is no stop.
    let e = d.on_bytes(t + 10, 0, &build_packet(0x8401, 1, &[1]));
    assert_eq!(packets(&e, 0x0401), [[1, 1, 1, 3, 5]]);
    // No ack: the read goes out after the timeout.
    assert!(sent(&d.tick(t + 3009)).is_empty());
    assert_eq!(sent(&d.tick(t + 3010)), [0x0108]);
    let e = d.on_bytes(t + 3050, 0, &table(&[1, 1, 2, 0, 2, 1, 2, 1, 1, 1, 3, 5]));
    assert_eq!(packets(&e, 0x0401), [[1, 2, 1, 2, 0]]);
    let e = d.on_bytes(t + 3060, 0, &build_packet(0x8401, 2, &[0]));
    assert_eq!(sent(&e), [0x0108]);
    d.on_bytes(t + 3070, 0, &table(&[1, 1, 2, 0, 2, 1, 2, 0, 1, 1, 3, 5]));
    assert!(!d.snapshot().keyfn_pending);
    assert_eq!(d.snapshot().keyfn, Some(vec![[1, 1, 2, 0], [2, 1, 2, 0], [1, 1, 3, 5]]));
}

#[test]
fn the_vendor_id_is_reset_only_with_a_game_sound_type() {
    // Bitmap bit 49 is `0x0423`.
    let reads = |last: u8| {
        let mut d = Driver::new(Settings::default());
        d.connected(0, "X".into());
        run_to(&mut d, 0, 700);
        d.on_bytes(700, 0, &build_packet(0x8100, 1, &[0, 0, 0, 0, 0, 0, 0, last]));
        d.on_bytes(700, 0, &build_packet(0x8103, 2, &[0, 0x14, 0x40, 0x06]));
        let mut all = Vec::new();
        let mut now = 700;
        while let Some(t) = d.next_wake() {
            if t > 30_000 { break; }
            now = t.max(now + 1);
            all.extend(d.tick(now));
        }
        all
    };
    let with = reads(0x02);
    assert_eq!(packets(&with, 0x0102), [[0xFF, 0xFF]]);
    let order = sent(&with);
    assert!(order.iter().position(|&c| c == 0x0102) < order.iter().position(|&c| c == 0x010D));
    assert!(packets(&reads(0), 0x0102).is_empty());
}
