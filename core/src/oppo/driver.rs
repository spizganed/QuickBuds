//! The OPPO, OnePlus and realme driver, with no I/O: the init sequence, the replies and pushes, the UI's commands
//! and the feature-sync engine. A shell owns the socket and the clock. It passes in the bytes it reads
//! ([`Driver::on_bytes`]), the UI's commands ([`Driver::command`]) and the time ([`Driver::tick`]). It runs the
//! [`Effect`]s that come back: it writes the frames, logs the lines and shows the [`Snapshot`].
//!
//! A wait between two frames is a [`Step::Wait`] in the step queue. The shell calls [`Driver::tick`] at
//! [`Driver::next_wake`] or sooner. The queue runs one UI command at a time, as the blocking link did:
//! the commands that come during a command wait, then go in one batch through [`eq_logic::sent`].

use std::collections::{HashMap, VecDeque};

use serde_json::Value;

use crate::cmd;
use crate::feature_sync::{Confirm, FeatureSync, ACK_MS, Operation, Out, ToastKind};
use crate::model::{Common, Level, Wear};
use crate::oppo::eq_logic;
pub use crate::driver::Effect;
use crate::oppo::profile::Profile;
use crate::oppo::protocol::{answer_for, decode, Framer};
use crate::oppo::types::*;

/// A failure toast the engine asked for: the UI names the setting and shows the text.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Notice {
    /// The setting the user touched.
    pub key: u8,
    pub kind: ToastKind,
    /// Changes with each toast, so the same text shows again.
    pub seq: u32,
}

pub enum Cmd {
    Anc(String),
    LowLatency(bool),
    EqBuiltIn(u8),
    /// Select and save a custom preset (a band edit or rename is the same frame).
    EqSave(Preset),
    EqCreate(Preset),
    EqDelete(Preset),
    BassWave(bool),
    /// (level, band): band 0 is the one BassWave level, 1-3 a realme dynamic sound slider.
    BassLevel(i8, u8),
    /// `0x0403` switches in this order, then the status re-read.
    Features(Vec<(u8, bool)>),
    /// The locator tone on both buds.
    Find(bool),
    /// The model list's pick changed ([`Settings::model_manual`]): the model is looked up again.
    ModelPicked,
    /// Earbud settings opened: the reads the phone's screen does then (alert volume, tap sensitivity).
    EarbudReads,
    AlertVolume(u8),
    TapLevel(u8),
    GameSoundType(u8),
    /// Game equalizer (feature `21`): the switch, then the state the phone's app watcher sends. The desktop
    /// has no app detection, so a switch that is on means a game app is open.
    GameEq(bool),
    /// `0x0420 01 <state>` only: the phone's app watcher saw a game app come (true) or go.
    GameEqState(bool),
    /// `0x0407`: volume enhancer, then the `0x0110` read-back.
    VolumeEnhancer(bool),
    /// `0x0114`: the codec again; the phone can switch codec after the connect.
    CodecRead,
    /// `0x0132`: the preferred device again.
    PreferredRead,
    /// `0x0422`: 0 off, 1 fixed, 2 head tracking, then the read-back.
    SpatialType(u8),
    /// `0x041A` codec and Hi-Res; the buds restart and the link comes back by itself.
    Codec(u8, bool),
    /// The Hi-Res switch: one engine operation; `drop_spatial` writes 3D audio off first (OPPO-PROTOCOL.md section 18).
    Hires { on: bool, drop_spatial: bool },
    HeadMotion(u8),
    /// `0x0405` start / stop.
    FitTest(bool),
    /// Personalized ANC: `0x011A` (is a result stored?).
    PncQuery,
    /// `0x0412 <action>`; using the stored result re-reads the status after it.
    Pnc(u8),
    /// `0x010D`, after a Personalized ANC result applied (the buds switch `0C` on themselves).
    StatusRead,
    /// The Dual connection switch.
    Dual(bool),
    /// Dual connection opened: the device list, the status, and the preferred device if shown.
    DualReads(bool),
    /// Connect, disconnect or forget another device on the list; the list is read back after.
    DeviceAct([u8; 6], cmd::DeviceAct),
    /// None = automatic.
    Preferred(Option<[u8; 6]>),
    /// Controls opened: the gesture table and the hold cycles of these noise types.
    ControlsReads(Vec<u8>),
    /// One gesture on one bud: (dev, act, fn), written into every slot that bud has for it, outside on-call.
    Gesture(u8, u8, u8),
    /// Several of them: one entry in each write, one table read after the last.
    Gestures(Vec<[u8; 3]>),
    /// The hold's noise cycle: (mask, type).
    HoldModes(u32, u8),
    /// A both-buds entry (`dev 04`): button, act, fn.
    OnCall(u8, u8, u8),
    /// Hearing profile frames, in order; a switch among them re-reads the status after.
    Hearing(Vec<Frame>),
    /// `0x0106`: the battery levels. The driver sends it every [`BATTERY_POLL_MS`] by itself.
    BatteryRead,
    /// The shell's own: it opens the link. The driver ignores it.
    Connect,
    /// The shell's own: it closes the link. The driver ignores it.
    Disconnect,
}

#[derive(Clone, Copy, Default, PartialEq)]
pub enum Status {
    #[default]
    Off,
    Connecting,
    On,
}

#[derive(Clone, Default)]
pub struct Snapshot {
    pub status: Status,
    pub name: String,
    /// Left, right, case: (level, charging).
    pub battery: [Option<(u8, bool)>; 3],
    /// Left, right, case: raw wear status (OPPO-PROTOCOL.md section 13); None until the buds report it. Raw 0 is a bud
    /// asleep in the closed case, not an unknown state.
    pub wear: [Option<u8>; 3],
    /// The events the buds offer (`0x8200`), once read.
    pub offered: Option<Vec<u8>>,
    pub anc: Option<String>,
    /// The mode the user picked while its write is not settled: the UI shows it in place of [`Snapshot::anc`]. It
    /// clears when the read-back after the last reply arrives, on a refusal, on no answer, and on a link change.
    pub anc_pending: Option<String>,
    pub modes: AncModes,
    pub low_latency: Option<bool>,
    /// The model in use: the manual pick, else [detected](Self::detected).
    pub model: Option<&'static Value>,
    /// What the product id (else the name) says.
    pub detected: Option<&'static Value>,
    /// The model was picked by hand: its `models.json` flags count as features (`Capabilities.offered`).
    pub manual: bool,
    pub caps: Caps,
    pub firmware: Option<String>,
    pub eq_current: Option<u8>,
    pub eq_custom: Vec<Preset>,
    /// The buds answered the custom preset list read (`0x0122`) on this link, even with an empty list.
    pub eq_custom_read: bool,
    pub bass_on: Option<bool>,
    pub bass_level: Option<i8>,
    /// realme dynamic sound: the level the buds last reported for each slider (low, medium, high).
    pub bass_bands: [Option<i8>; 3],
    /// `0x810D`: every feature id the buds listed, with its value.
    pub features: Vec<(u8, u8)>,
    /// A `0x810D` reply arrived on this link. Until then [`Snapshot::features`] is empty because nothing is read,
    /// not because the buds have no switches: the phone keeps its saved reply.
    pub features_read: bool,
    pub alert_volume: Option<u8>,
    pub volume_enhancer: Option<bool>,
    /// (level, the buds' default)
    pub tap_level: Option<(u8, u8)>,
    /// (selected, offered types) from `0x812B`.
    pub game_sound: Option<(u8, Vec<u8>)>,
    pub head_motion: Option<u8>,
    /// The level Smart chose (`ANC-Light` ...), OPPO-PROTOCOL.md section 14.
    pub smart_level: Option<String>,
    /// Counts ANC writes refused with no bud in an ear (status 14, OPPO-PROTOCOL.md section 14): each one shows the hint.
    pub anc_refused: u32,
    /// Counts every write the buds answered with a non-zero status (ANC and the plain writes). The model test reads it.
    pub write_naks: u32,
    /// Counts the gesture table reads. A gesture write shows in `keyfn` at once; the read after it raises this.
    pub keyfn_reads: u32,
    /// The last answer to the find tone: its status, and a count that changes with each one.
    pub find_ack: (u8, u32),
    /// `0x812A` / push `0x0510`: 0 off, 1 fixed, 2 head tracking.
    pub spatial_type: Option<u8>,
    /// The current codec (`0x8114`) and the offered ones (`0x8123`), OPPO-PROTOCOL.md section 18 Codec picker.
    pub codec: Option<u8>,
    pub codecs: Vec<u8>,
    /// The last fit test result, and a count that changes with each one.
    pub fit: (u8, u8, u32),
    /// The last Personalized ANC event (1 stored, 2 ack, 3 result), its value, and a count that changes with each.
    pub pnc: (u8, u8, u32),
    /// The buds' paired-device list (Dual connection).
    pub devices: Vec<PairedDevice>,
    /// None = automatic.
    pub preferred: Option<[u8; 6]>,
    /// The last gesture table read, `[dev, btn, act, fn]`; None until read (no write without it).
    pub keyfn: Option<Vec<[u8; 4]>>,
    /// [`Snapshot::keyfn`] holds writes that no read after them has answered yet.
    pub keyfn_pending: bool,
    /// The hold's noise cycles read: (type, mask).
    pub hold_masks: Vec<(u8, u32)>,
    /// Settings the feature-sync engine is applying: their rows show "Applying…" and take no tap.
    pub busy: Vec<u8>,
    /// The last failure: the overview shows it for a moment, then hides it.
    pub notice: Option<Notice>,
}

/// The game-mode id the buds write and read. A model's `gameId` wins, for a model whose capture proves another id
/// (OPPO-PROTOCOL.md section 16).
pub fn game_id(s: &Snapshot) -> u8 {
    Profile(s.model).game_id().unwrap_or_else(|| s.caps.game_mode_id())
}

/// A raw wear status (OPPO-PROTOCOL.md section 13): 2, 3 and 7 in the ear, 4 in the case, 0 in the closed case, 1 and 5
/// out. 2 is the realme Buds Air Pro's in-ear state: it has no bit 0.
fn wear(raw: Option<u8>) -> Wear {
    match raw {
        Some(2 | 3 | 7) => Wear::InEar,
        Some(0 | 4) => Wear::InCase,
        Some(1 | 5) => Wear::Out,
        _ => Wear::Unknown,
    }
}

/// The brand-neutral state of an OPPO snapshot. The features are the rows `row_rules` gives; the model's gesture list
/// decides the controls row.
pub fn common(s: &Snapshot, phone_spatial: bool) -> Common {
    use std::collections::HashMap;
    let reply: HashMap<u8, u8> = s.features.iter().copied().collect();
    let features = if s.status == Status::On {
        crate::oppo::row_rules::rows(&crate::oppo::row_rules::Input {
            model: s.model, reply: (!s.features.is_empty()).then_some(&reply), bitmap: s.caps.0.as_deref(),
            product_anc: !s.modes.is_empty(), phone_spatial_ok: phone_spatial, manual: s.manual, gestures: None,
            firmware: s.firmware.as_deref(), eq_custom_read: s.eq_custom_read,
        })
    } else { Default::default() };
    Common {
        connected: s.status == Status::On,
        name: s.name.clone(),
        model_id: s.model.and_then(|m| m["id"].as_str()).map(Into::into),
        battery: s.battery.map(|b| b.map(|(value, charging)| Level { value, max: 100, charging })),
        wear: [wear(s.wear[0]), wear(s.wear[1])],
        noise: s.anc.clone(),
        noise_pending: s.anc_pending.clone(),
        noise_modes: s.modes.names(),
        low_latency: s.low_latency,
        features,
    }
}

/// The user's settings that the driver reads. The shell loads them and passes them in.
#[derive(Clone, Default)]
pub struct Settings {
    /// The last product id the buds reported.
    pub product_id: Option<String>,
    /// The model id picked by hand in the model list.
    pub model_manual: Option<String>,
    /// Settings › Hide old battery levels.
    pub clear_battery: bool,
    /// The phone makes 3D audio itself (OPPO and OnePlus phones on Android): buds without `0xEF03` then show the row.
    pub phone_spatial: bool,
    /// The last real case level of these buds. A case level 0 (a closed case) shows it (issue #47).
    pub case_level: Option<u8>,
    /// The EQ saved for these buds: the state shows it until the buds answer.
    pub eq_saved: Option<EqSaved>,
}

/// A saved EQ state of one pair of buds.
#[derive(Clone, Default)]
pub struct EqSaved {
    pub current: Option<u8>,
    pub bass_level: Option<i8>,
    pub custom: Vec<Preset>,
}


/// One entry of the step queue.
enum Step {
    /// A frame: (command, sequence byte or the next counter value, payload).
    Tx(u16, Option<u8>, Vec<u8>),
    /// A write whose ack with status 0 applies [`Pending`].
    Write(Frame, Pending),
    /// Read and apply what comes for this long, then go on.
    Wait(u64),
    /// Builds the next steps when it runs, from what the buds answered before.
    Run(fn(&mut Driver) -> Vec<Step>),
    /// One UI command.
    Cmd(Cmd),
    /// Show the snapshot.
    Emit,
    /// One gesture entry written; the next step waits for its ack, [`ACK_MS`] at most.
    GestureWrite([u8; 4]),
    /// The table read after the gesture writes; the next step waits for its reply, [`ACK_MS`] at most.
    GestureRead,
    /// The init sequence is done.
    Ready,
}

/// The value a write asks for. The buds' ack with status 0 applies it; the read after the write, when the buds
/// answer it, then has the last word.
enum Pending {
    /// A `0x0403` switch: (id, on).
    Feature(u8, bool),
    Eq(u8),
    EqSave(Preset),
    /// (level, band): band 0 is the BassWave level.
    Bass(i8, u8),
    GameSound(u8),
    Spatial(u8),
    Head(u8),
    Tap(u8),
    VolumeEnhancer(bool),
}

impl Pending {
    /// Writes with the same command and key replace each other: only the last one waits.
    fn key(&self) -> u8 {
        match self { Pending::Feature(id, _) => *id, Pending::Bass(_, band) => *band, _ => 0 }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Phase {
    /// No link.
    Off,
    /// The init sequence runs: UI commands wait.
    Init,
    /// Connected.
    Run,
}

/// Engine seqs travel as `0xC0..0xDF`; the generic counter never uses that range.
fn wire_seq(seq: u32) -> u8 {
    0xC0 + (seq % 0x20) as u8
}

/// The packet log line for a failed setting, as the phone writes it.
fn toast_log(key: u8, kind: ToastKind, codec: Option<u8>) -> String {
    let name = match kind {
        ToastKind::RefusedMissing | ToastKind::RefusedNow => "REFUSED",
        ToastKind::NotChanged => "NOT CHANGED",
        ToastKind::NoAnswer => "NO ANSWER",
    };
    let codec = codec.map_or("null".to_string(), |c| c.to_string());
    format!("FEATURE {name}: key=0x{key:02X} kind={} codec={codec}", kind.name())
}

/// How many times the init asks again for replies that did not come.
const INIT_RETRIES: u8 = 6;

/// The engine's period while an operation is active.
const ENGINE_TICK_MS: u64 = 500;

/// A stand-in case level counts this long: the phone scans at most once in 5 min.
const STAND_IN_MS: u64 = 5 * 60_000;

/// The battery read period while connected. Some buds push no level change for a long time.
pub const BATTERY_POLL_MS: u64 = 5 * 60_000;

pub struct Driver {
    settings: Settings,
    phase: Phase,
    s: Snapshot,
    out: Vec<Effect>,
    // The feature-sync engine and its state: kept across a reconnect (`docs/FEATURE-SYNC.md`).
    engine: FeatureSync,
    /// Wire sequence byte -> the engine's own number, for the writes and the reads the engine sent.
    /// Wire seq of an in-flight engine request -> (expected reply cmd, engine seq).
    wire: HashMap<u8, (u16, u32)>,
    /// The settings still applying: kept across a reconnect, for a fresh snapshot.
    busy: Vec<u8>,
    /// The last failure: kept, so a disconnect can still show it.
    notice: Option<Notice>,
    last_tick: u64,
    // One link's state.
    /// The byte stream into whole packets (docs/OPPO-PROTOCOL.md section 2).
    framer: Framer,
    seq: u8,
    /// The last ANC level the buds took, to name a report that says only "noise cancelling".
    level: Option<String>,
    /// The ANC level written and not yet taken: a `0x8404` reply with status 0 or a noise-cancelling push stores it.
    level_pending: Option<String>,
    /// The feature id of each `0x0403` write by sequence byte, so a refusal in the log names its switch.
    feature_writes: HashMap<u8, u8>,
    steps: VecDeque<Step>,
    /// The buds answered the product id read on this link.
    product_id_read: bool,
    /// The init's asks after the first one ([`Driver::init_replies`]).
    init_retries: u8,
    /// The end of the running [`Step::Wait`].
    wait_until: Option<u64>,
    /// The reply that ends the running wait early (a gesture write's ack, or the read after).
    awaiting: Option<u16>,
    /// UI commands that came while a step ran.
    pending: Vec<Cmd>,
    /// The last time the shell gave.
    now: u64,
    /// The case level of the last link report that had a case cell (0: the buds could not read it).
    link_case: Option<u8>,
    /// "Hide old battery levels" is on and the last report left the case out: no case level shows.
    case_hidden: bool,
    /// The last stand-in case level: (level, charging, when).
    stand_in: Option<(u8, bool, u64)>,
    /// The battery levels of the last link and the device name they came from.
    last_battery: Option<(String, [Option<(u8, bool)>; 3])>,
    /// The parts the last battery report gave a level for: left, right, case.
    reported: [bool; 3],
    /// The time of the next battery read; None before the init sequence ends.
    poll_at: Option<u64>,
    /// The last wear report had the fall flag: [`Effect::Fallen`] comes once for each fall.
    fallen: bool,
    /// The mode writes that wait for their `0x8404` reply; each reply then reads the mode back.
    anc_due: u32,
    /// The mode read-backs sent and not yet answered.
    anc_reads: u32,
    /// When [`Snapshot::anc_pending`] gives up: the buds did not report the picked mode in [`ACK_MS`].
    anc_deadline: Option<u64>,
    /// The writes that wait for their ack: (command, sequence byte, value), oldest first.
    acks: Vec<(u16, u8, Pending)>,
}

impl Driver {
    pub fn new(settings: Settings) -> Self {
        Driver {
            settings, phase: Phase::Off, s: Snapshot::default(), out: Vec::new(),
            engine: FeatureSync::default(), wire: HashMap::new(), busy: Vec::new(), notice: None, last_tick: 0,
            framer: Framer::default(), seq: 0, level: None, level_pending: None, feature_writes: HashMap::new(),
            steps: VecDeque::new(), product_id_read: false, init_retries: 0, wait_until: None, awaiting: None, pending: Vec::new(), now: 0,
            link_case: None, case_hidden: false, stand_in: None, last_battery: None, reported: [false; 3], poll_at: None, fallen: false,
            anc_due: 0, anc_reads: 0, anc_deadline: None, acks: Vec::new(),
        }
    }

    pub fn snapshot(&self) -> &Snapshot { &self.s }

    /// The brand-neutral state (`crate::model`).
    pub fn common(&self) -> Common { common(&self.s, self.settings.phone_spatial) }

    /// A bud in the closed case that the last report left out, while the other bud was in it: its old level goes, because
    /// it charges unseen (OPPO-PROTOCOL.md section 13).
    fn drop_closed_in(&mut self) {
        for i in 0..2 {
            if self.s.wear[i] == Some(0) && !self.reported[i] && self.reported[1 - i] { self.s.battery[i] = None; }
        }
    }

    /// A case level the phone read outside the link: the BLE advertisement (`AdvertCaseScan`). The buds give none
    /// while no bud sits in the open case (issue #47, report #184). It shows while the link gives no case level or
    /// 0, and stays as any shown level does. A case 0 from the link takes it while it is under 5 min old.
    pub fn case_stand_in(&mut self, now: u64, level: u8, charging: bool) -> Vec<Effect> {
        self.now = now;
        if level == 0 { return std::mem::take(&mut self.out); }
        self.stand_in = Some((level, charging, now));
        if matches!(self.link_case, None | Some(0)) && !self.case_hidden {
            self.s.battery[2] = Some((level, charging));
            if self.settings.case_level != Some(level) {
                self.settings.case_level = Some(level);
                self.out.push(Effect::Save("case_level", level.into()));
            }
            self.out.push(Effect::State);
        }
        std::mem::take(&mut self.out)
    }

    /// The shell loaded the settings again (a command can follow a change).
    pub fn set_settings(&mut self, settings: Settings) { self.settings = settings; }

    /// The latest time at which the shell calls [`tick`](Self::tick) again. None: only new bytes or a command matter.
    pub fn next_wake(&self) -> Option<u64> {
        let engine = self.engine.active().then_some(self.last_tick + ENGINE_TICK_MS);
        let step = match self.wait_until {
            Some(t) => Some(t),
            None if !self.steps.is_empty() || !self.pending.is_empty() => Some(self.now),
            None => None,
        };
        let poll = self.poll_at.filter(|_| self.phase == Phase::Run);
        [engine, step, poll, self.anc_deadline].into_iter().flatten().min()
    }

    /// The link is up to buds named `name`. The init sequence starts.
    pub fn connected(&mut self, now: u64, name: String) -> Vec<Effect> {
        self.now = now;
        self.framer = Framer::default();
        self.seq = 0;
        self.level = None;
        self.level_pending = None;
        self.feature_writes.clear();
        self.fallen = false;
        self.anc_settle();
        self.acks.clear();
        self.steps.clear();
        self.product_id_read = false;
        self.init_retries = 0;
        self.wait_until = None;
        self.awaiting = None;
        self.pending.clear();
        self.link_case = None;
        self.case_hidden = false;
        self.stand_in = None;
        self.poll_at = None;
        let detected = find_model(None, Some(&name));
        // The levels of the last link of these buds show until the buds report: a part a report leaves out keeps its
        // level, as Settings › Hide old battery levels off promises.
        // The charging flags are not kept: only a report of now proves a charge.
        let battery = self.last_battery.take().filter(|(n, _)| *n == name && !self.settings.clear_battery)
            .map(|(_, b)| b.map(|p| p.map(|(l, _)| (l, false))));
        self.reported = [false; 3];
        self.s = Snapshot { status: Status::On, name, detected, battery: battery.unwrap_or_default(), ..Default::default() };
        if let Some(eq) = &self.settings.eq_saved {
            self.s.eq_current = eq.current;
            self.s.bass_level = eq.bass_level;
            self.s.eq_custom = eq.custom.clone();
        }
        self.pick_model();
        // A new link: forget the last link's sequence bytes, let the engine continue a restart wait,
        // and show again what it is still applying.
        self.wire.clear();
        self.s.busy = self.busy.clone();
        self.s.notice = self.notice;
        self.phase = Phase::Init;
        self.last_tick = now;
        let outs = self.engine.reconnect(now);
        self.exec(outs);
        self.out.push(Effect::State);
        // OPPO-PROTOCOL.md "Init sequence", section 6: 300 ms before the first frame, then 200 ms apart; reads only if listed.
        self.steps.extend([Step::Wait(300)]);
        for f in [cmd::handshake(), cmd::product_id(), cmd::broadcast_codes()] {
            self.steps.extend([Step::Tx(f.0, None, f.1), Step::Wait(200)]);
        }
        self.steps.push_back(Step::Run(Driver::init_replies));
        self.drive();
        std::mem::take(&mut self.out)
    }

    /// The link is gone (lost, or closed by the user).
    pub fn disconnected(&mut self, now: u64) -> Vec<Effect> {
        self.now = now;
        if self.phase != Phase::Off {
            self.last_battery = Some((self.s.name.clone(), self.s.battery));
            let outs = self.engine.disconnect(now);
            if self.exec(outs) { self.out.push(Effect::State); }
        }
        self.phase = Phase::Off;
        self.anc_settle();
        self.steps.clear();
        self.wait_until = None;
        self.awaiting = None;
        self.pending.clear();
        // The rows of the last buds stay, dimmed by the app, until other buds connect. `features_read` goes, so the
        // phone keeps its saved reply.
        let last = std::mem::take(&mut self.s);
        self.s = Snapshot { busy: self.busy.clone(), notice: self.notice, detected: last.detected, model: last.model,
            manual: last.manual, modes: last.modes, caps: last.caps, features: last.features, firmware: last.firmware,
            ..Default::default() };
        self.out.push(Effect::State);
        std::mem::take(&mut self.out)
    }

    /// A UI command. It runs when the commands before it are done.
    pub fn command(&mut self, now: u64, c: Cmd) -> Vec<Effect> {
        self.now = now;
        // With no link, a command does nothing: the next connect reads the buds again.
        if self.phase != Phase::Off && !matches!(c, Cmd::Connect | Cmd::Disconnect) { self.pending.push(c); }
        self.drive();
        std::mem::take(&mut self.out)
    }

    /// The clock: runs the steps that are due and the engine's failure detector.
    pub fn tick(&mut self, now: u64) -> Vec<Effect> {
        self.now = now;
        if self.anc_deadline.is_some_and(|t| now >= t) {
            self.anc_settle();
            self.out.push(Effect::State);
        }
        if self.engine.active() && now.saturating_sub(self.last_tick) >= ENGINE_TICK_MS {
            self.last_tick = now;
            let outs = self.engine.tick(now);
            if self.exec(outs) { self.out.push(Effect::State); }
        }
        if self.phase == Phase::Run && self.poll_at.is_some_and(|t| now >= t) {
            self.poll_at = Some(now + BATTERY_POLL_MS);
            if self.s.caps.supports(CMD_QUERY_BATTERY) { self.pending.push(Cmd::BatteryRead); }
        }
        self.drive();
        std::mem::take(&mut self.out)
    }

    /// Bytes from the socket. `unix` is the wall clock in seconds, for the buds' time request.
    pub fn on_bytes(&mut self, now: u64, unix: u32, data: &[u8]) -> Vec<Effect> {
        self.now = now;
        let mut changed = false;
        let frames = self.framer.push(data);
        for p in frames.into_iter().flat_map(|p| {
            // A batch reply is logged as it came, then handled as the replies it carries.
            if cmd_of(&p) != CMD_BATCH_REPLY { return vec![p]; }
            let parts = unbatch(&p);
            self.out.push(Effect::Log { dir: "RX", human: Some(format!("Batch reply, {} answers, one line each below", parts.len())), bytes: p });
            parts
        }).collect::<Vec<_>>() {
            changed |= self.frame(&p, unix);
        }
        let skipped = std::mem::take(&mut self.framer.discarded);
        if !skipped.is_empty() { self.out.push(Effect::Log { dir: "DISCARDED RX", bytes: skipped, human: None }); }
        if changed { self.out.push(Effect::State); }
        self.drive();
        std::mem::take(&mut self.out)
    }

    /// Drops the pending mode pick and the counts behind it: the UI shows the buds' mode again.
    fn anc_settle(&mut self) {
        self.anc_due = 0;
        self.anc_reads = 0;
        self.anc_deadline = None;
        self.s.anc_pending = None;
    }

    fn note(&mut self, text: String) {
        self.out.push(Effect::Log { dir: "NOTE", bytes: Vec::new(), human: Some(text) });
    }

    /// The manual pick, else the detected model; the ANC modes follow it.
    fn pick_model(&mut self) {
        let manual = self.settings.model_manual.as_deref()
            .and_then(|id| models().iter().find(|m| m["id"].as_str() == Some(id)));
        self.s.manual = manual.is_some();
        self.s.model = manual.or(self.s.detected);
        self.s.modes = AncModes::of(self.s.model);
    }

    fn send(&mut self, cmd: u16, seq: Option<u8>, payload: &[u8]) -> u8 {
        // 0xC0..0xDF belongs to the feature-sync engine: skip it.
        let seq = seq.unwrap_or_else(|| { self.seq = if self.seq >= 0xBF { 0x01 } else { self.seq + 1 }; self.seq });
        let p = build_packet(cmd, seq, payload);
        if cmd == CMD_SET_FEATURE && !payload.is_empty() {
            if self.feature_writes.len() > 16 { self.feature_writes.clear(); }
            self.feature_writes.insert(seq, payload[0]);
        }
        let mut human = describe_tx(cmd, payload);
        // A mode write names the model's mode for its bit.
        if let (CMD_SET_ANC, [1, 1, bits @ ..]) = (cmd, payload) {
            let bit = bits.iter().rev().fold(0u32, |v, &b| v << 8 | b as u32).trailing_zeros() as u8;
            if let Some(name) = self.s.modes.name_of_bit(bit) { human = Some(format!("Set ANC {name} (bit {bit})")); }
        }
        self.out.push(Effect::Log { dir: "TX", bytes: p.clone(), human });
        self.out.push(Effect::Send(p));
        seq
    }

    /// The ack of a write that waits ([`Pending`]): status 0 applies its value, any other status drops it. A model
    /// with `"seqless":1` answers with its own counter: the oldest write of that command is the one acked.
    fn ack(&mut self, cmd: u16, seq: u8, status: u8) -> bool {
        let i = self.acks.iter().position(|a| a.0 == cmd && a.1 == seq)
            .or_else(|| Profile(self.s.model).seqless().then(|| self.acks.iter().position(|a| a.0 == cmd)).flatten());
        let Some(i) = i else { return false };
        let (_, _, p) = self.acks.remove(i);
        if status != 0 {
            self.s.write_naks += 1;
            return true;
        }
        let s = &mut self.s;
        match p {
            Pending::Feature(id, on) => {
                if let Some(x) = s.features.iter_mut().find(|x| x.0 == id) { x.1 = on as u8; }
                if id == FEATURE_BASSWAVE { s.bass_on = Some(on); }
            }
            Pending::Eq(id) => s.eq_current = Some(id),
            Pending::EqSave(p) => {
                s.eq_current = Some(p.id);
                if let Some(x) = s.eq_custom.iter_mut().find(|x| x.id == p.id) { *x = p; }
            }
            Pending::Bass(l, 0) => s.bass_level = Some(l),
            Pending::Bass(l, band) => if (1..=3).contains(&band) { s.bass_bands[band as usize - 1] = Some(l) },
            Pending::GameSound(t) => if let Some(g) = s.game_sound.as_mut() { g.0 = t },
            Pending::Spatial(t) => s.spatial_type = Some(t),
            Pending::Head(t) => s.head_motion = Some(t),
            Pending::VolumeEnhancer(on) => s.volume_enhancer = Some(on),
            Pending::Tap(l) => s.tap_level = Some((l, s.tap_level.map_or(0, |t| t.1))),
        }
        true
    }

    /// The engine number for a reply `(cmd, seq)`. A model with `"seqless":1` (realme Buds T100, report #100)
    /// answers with its own counter, so the newest outstanding engine request for `cmd` is the one that the reply answers.
    fn take_engine_seq(&mut self, cmd: u16, seq: u8) -> Option<u32> {
        if self.wire.get(&seq).is_some_and(|&(c, _)| c == cmd) {
            return self.wire.remove(&seq).map(|(_, e)| e);
        }
        if !Profile(self.s.model).seqless() { return None; }
        let wire = *self.wire.iter().filter(|(_, &(c, _))| c == cmd).max_by_key(|(_, &(_, e))| e)?.0;
        self.note(format!("SYNC: reply cmd=0x{cmd:04X} seq=0x{seq:02X} pairs with request seq=0x{wire:02X} (seqless model)"));
        self.wire.remove(&wire).map(|(_, e)| e)
    }

    /// Runs the feature-sync engine's output list. True when the snapshot changed. With no link, only the
    /// toasts and the busy list count.
    fn exec(&mut self, outs: Vec<Out>) -> bool {
        let link = self.phase != Phase::Off;
        let mut changed = false;
        for out in outs {
            match out {
                Out::Send { id, value, seq } if link => {
                    let (cmd, payload) = cmd::feature(id, value == 1);
                    self.wire.insert(wire_seq(seq), (cmd | 0x8000, seq));
                    self.send(cmd, Some(wire_seq(seq)), &payload);
                }
                Out::Read { seq } if link => {
                    self.wire.insert(wire_seq(seq), (CMD_QUERY_STATUS | 0x8000, seq));
                    let q = status_query(self.s.model);
                    self.send(CMD_QUERY_STATUS, Some(wire_seq(seq)), &q);
                }
                Out::Changed { id, value } if link => {
                    match self.s.features.iter_mut().find(|x| x.0 == id) {
                        Some(x) => x.1 = value,
                        None => self.s.features.push((id, value)),
                    }
                    if id == game_id(&self.s) { self.s.low_latency = Some(value == 1); }
                    changed = true;
                }
                Out::Busy { key, on } => {
                    if on {
                        if !self.busy.contains(&key) { self.busy.push(key); }
                    } else {
                        self.busy.retain(|&k| k != key);
                    }
                    changed = true;
                }
                Out::Toast { key, kind } => {
                    let codec = if link { self.s.codec } else { None };
                    self.note(toast_log(key, kind, codec));
                    // The count goes on across reconnects, so the same text shows again.
                    let seq = self.notice.map_or(0, |n| n.seq) + 1;
                    self.notice = Some(Notice { key, kind, seq });
                    changed = true;
                }
                _ => {}
            }
        }
        self.s.busy = self.busy.clone();
        self.s.notice = self.notice;
        changed
    }

    /// Runs the steps that are due. A UI command runs only when the steps before it are done.
    fn drive(&mut self) {
        if self.phase == Phase::Off { return; }
        loop {
            if let Some(until) = self.wait_until {
                if self.now < until { return; }
                self.wait_until = None;
                self.awaiting = None;
            }
            let step = match self.steps.pop_front() {
                Some(s) => s,
                None => {
                    if self.phase != Phase::Run || self.pending.is_empty() { return; }
                    // Quick EQ clicks queue behind a write: only the last pick is sent. A save with changes is kept.
                    let cmds = std::mem::take(&mut self.pending);
                    let sent = eq_logic::sent(&cmds, &self.s.eq_custom);
                    for (c, keep) in cmds.into_iter().zip(sent) {
                        if keep { self.steps.extend([Step::Cmd(c), Step::Emit]); }
                    }
                    continue;
                }
            };
            match step {
                Step::Tx(cmd, seq, payload) => { self.send(cmd, seq, &payload); }
                Step::Write((cmd, payload), p) => {
                    let seq = self.send(cmd, None, &payload);
                    self.acks.retain(|a| !(a.0 == cmd && a.2.key() == p.key()));
                    // Writes the buds never ack do not pile up.
                    if self.acks.len() > 16 { self.acks.remove(0); }
                    self.acks.push((cmd, seq, p));
                }
                Step::Wait(ms) => if ms > 0 { self.wait_until = Some(self.now + ms) },
                Step::GestureWrite([dev, button, act, func]) => {
                    let (cmd, payload) = cmd::gesture_table(&[crate::msg::Binding { dev, button, act, func }]);
                    self.send(cmd, None, &payload);
                    self.await_reply(cmd);
                }
                Step::GestureRead => {
                    let q = Profile(self.s.model).gesture_query();
                    self.send(CMD_QUERY_KEY_FUNCTION, None, &q);
                    self.await_reply(CMD_QUERY_KEY_FUNCTION);
                }
                Step::Run(f) => { let next = f(self); self.front(next) }
                Step::Cmd(c) => { let next = self.run_cmd(c); self.front(next) }
                Step::Emit => self.out.push(Effect::State),
                Step::Ready => {
                    self.phase = Phase::Run;
                    self.poll_at = Some(self.now + BATTERY_POLL_MS);
                    self.out.push(Effect::Ready)
                }
            }
        }
    }

    /// Holds the queue until the reply to `cmd`, or [`ACK_MS`]. One request waits at a time, so the command alone
    /// matches it, on buds that answer with their own sequence byte too.
    fn await_reply(&mut self, cmd: u16) {
        self.awaiting = Some(cmd | 0x8000);
        self.wait_until = Some(self.now + ACK_MS);
    }

    /// Puts `steps` before the queued ones, in their order.
    fn front(&mut self, steps: Vec<Step>) {
        for s in steps.into_iter().rev() { self.steps.push_front(s); }
    }

    /// A status read with the generic sequence byte `00`.
    fn status_read(&self) -> Step { Step::Tx(CMD_QUERY_STATUS, Some(0x00), status_query(self.s.model)) }

    /// The buds can lose the first frames of a link (report #425: no reply for some seconds). Without the command list
    /// every command counts as supported, so the wrong low latency id goes out. While that list is missing, every
    /// unanswered frame goes out again, [`INIT_RETRIES`] times at most. Then the init goes on without. A missing product id
    /// does not wait: the Nord Buds 3r and others never answer that read.
    fn init_replies(&mut self) -> Vec<Step> {
        let caps_read = self.s.caps.read();
        if caps_read || self.init_retries == INIT_RETRIES { return self.init_reads(); }
        self.init_retries += 1;
        let mut st = Vec::new();
        for (f, read) in [(cmd::handshake(), caps_read), (cmd::product_id(), self.product_id_read), (cmd::broadcast_codes(), self.s.offered.is_some())] {
            if !read { st.extend([Step::Tx(f.0, None, f.1), Step::Wait(200)]); }
        }
        st.extend([Step::Wait(600), Step::Run(Driver::init_replies)]);
        st
    }

    /// Init, after the handshake, the product id and the broadcast codes have had their answers.
    /// Each read goes out in order only if the buds list it.
    fn init_reads(&mut self) -> Vec<Step> {
        let mut st = Vec::new();
        let caps = self.s.caps.clone();
        // Buds with a game sound type keep a vendor id for each phone. `9A 07`, from the phone's own earbud app, sends
        // a low latency write (`28`) to another switch; HeyMelody's `FF FF` resets it (OPPO-PROTOCOL.md section 16).
        if caps.read() && caps.supports(CMD_GAME_SOUND) {
            let f = cmd::vendor_id();
            st.extend([Step::Tx(f.0, None, f.1), Step::Wait(200)]);
        }
        let ids = notify_ids(&caps, self.s.offered.as_deref());
        if !ids.is_empty() {
            if caps.supports(CMD_REGISTER_NOTIFY) { let f = cmd::register(&ids); st.push(Step::Tx(f.0, None, f.1)); }
            else { for &id in &ids { let f = cmd::register_one(id); st.push(Step::Tx(f.0, None, f.1)); } }
        }
        let mut queries: Vec<(u16, Option<u8>, Vec<u8>)> = vec![
            (CMD_QUERY_STATUS, Some(0x00), status_query(self.s.model)),
            (CMD_QUERY_ANC, None, cmd::anc_read(1, 1).1),
        ];
        // The level Smart chose, OPPO-PROTOCOL.md section 14.
        if self.s.modes.supports("ANC-Smart") { queries.push((CMD_QUERY_ANC, None, cmd::anc_read(4, 1).1)); }
        queries.extend([
            (CMD_QUERY_ALERT_VOLUME, None, vec![]),
            (CMD_QUERY_BATTERY, Some(0xF0), vec![]),
            (CMD_QUERY_WEARING, Some(0xF2), vec![]),
            // The gesture table every gesture write is built from.
            (CMD_QUERY_KEY_FUNCTION, None, Profile(self.s.model).gesture_query()),
        ]);
        // The hold's noise cycles.
        for t in Profile(self.s.model).hold_types() { queries.push((CMD_QUERY_ANC, None, cmd::anc_read(2, t).1)); }
        for c in [CMD_QUERY_FIRMWARE, CMD_QUERY_SPATIAL_TYPE, CMD_QUERY_CODEC_LIST, CMD_QUERY_CODEC, CMD_QUERY_GAME_SOUND, CMD_QUERY_HEAD_MOTION] {
            queries.push((c, None, vec![]));
        }
        // The EQ, so a saved or changed EQ shows after a reconnect.
        for c in [CMD_QUERY_EQ, CMD_QUERY_EQ_ALL, CMD_QUERY_BASSWAVE, CMD_QUERY_BASS_BANDS] { queries.push((c, None, vec![])); }
        // Buds with the `0x012F` batch get the reads in one frame, as HeyMelody sends them.
        let batch = caps.supports(CMD_BATCH);
        let mut reads = Vec::new();
        for (cmd, seq, payload) in queries {
            if !caps.supports(cmd) { continue; }
            if batch { reads.push((cmd, payload)); } else { st.extend([Step::Wait(200), Step::Tx(cmd, seq, payload)]); }
        }
        if !reads.is_empty() { let f = cmd::batch(&reads); st.extend([Step::Wait(200), Step::Tx(f.0, None, f.1)]); }
        // realme Link hands 3D audio to the buds on every connect; else the `1B` switch can do nothing (issue #9).
        if Profile(self.s.model).spatial_toggle() && caps.supports(CMD_SPATIAL_SOURCE) {
            let f = cmd::spatial_source(0);
            st.extend([Step::Wait(200), Step::Tx(f.0, None, f.1)]);
        }
        st.push(Step::Ready);
        st
    }

    /// The EQ reads these buds list, in order (`sendThenRead`); after a write too, since only the buds know
    /// the ids after a create or delete.
    fn eq_reads(&self) -> Vec<Step> {
        let mut st = Vec::new();
        for cmd in [CMD_QUERY_EQ, CMD_QUERY_EQ_ALL, CMD_QUERY_BASSWAVE, CMD_QUERY_BASS_BANDS] {
            if !self.s.caps.supports(cmd) { continue; }
            st.extend([Step::Tx(cmd, None, vec![]), Step::Wait(120)]);
        }
        st
    }

    /// A write, then the EQ re-read.
    fn eq_write(&self, write: Step) -> Vec<Step> {
        let mut st = vec![write, Step::Wait(250)];
        st.push(Step::Run(|d| d.eq_reads()));
        st
    }

    /// A write, then after `wait` ms the read `read` if the buds list it.
    fn write_read(&self, write: Step, wait: u64, read: u16) -> Vec<Step> {
        let mut st = vec![write];
        if self.s.caps.supports(read) { st.extend([Step::Wait(wait), Step::Tx(read, None, vec![])]); }
        st
    }

    /// One received packet. True when the snapshot changed.
    fn frame(&mut self, p: &[u8], unix: u32) -> bool {
        let mut changed = false;
        let e = decode(p);
        // The ANC write's reply: status 0 means the buds took the level; any other status drops it.
        // A noise-cancelling push also means they took it.
        let anc_reply = cmd_of(p) == CMD_SET_ANC | 0x8000;
        let took = match &e {
            _ if anc_reply && self.anc_due > 0 => Some(payload_of(p).first() == Some(&0)),
            Some(Event::AncRaw(raw)) if cmd_of(p) == EVT_PUSH && self.s.modes.is_nc(*raw) => Some(true),
            _ => None,
        };
        match took {
            Some(true) => if let Some(l) = self.level_pending.take() { self.level = Some(l) },
            Some(false) => self.level_pending = None,
            None => {}
        }
        let human = match &e {
            // The model's mode name for a mode report, and the state of a low-latency push.
            Some(Event::AncRaw(raw)) => self.s.modes.mode_for_raw(*raw, self.level.as_deref())
                .map(|m| format!("ANC {m} (bit {})", raw.trailing_zeros())),
            Some(Event::GameMode(pl)) => game_on(pl, self.settings.product_id.as_deref())
                .map(|on| format!("Low latency push: {}", if on { "on" } else { "off" })),
            _ => None,
        }.or_else(|| e.as_ref().map(describe)).or_else(|| describe_other(p));
        // Some buds drop the link a few seconds after an unanswered request (issue #2: the time request).
        let answer = answer_for(p, unix).map(|a| (a, seq_of(p)));
        // The reply to an ANC write: read the mode back, so the state shows what the buds took. A refusal (status 14
        // with no bud in an ear) reads it too (OPPO-PROTOCOL.md section 14).
        let refused = anc_reply && payload_of(p).first().is_some_and(|&st| st != 0);
        let mut read_anc = refused;
        if anc_reply && self.anc_due > 0 {
            self.anc_due -= 1;
            read_anc = true;
        }
        if read_anc {
            self.anc_reads += 1;
            self.anc_deadline = Some(self.now + ACK_MS);
        }
        // A refusal ends the pick: the UI snaps back to the buds' mode.
        if refused && self.s.anc_pending.take().is_some() { changed = true; }
        if refused { self.s.write_naks += 1; changed = true; }
        let need_ear = refused && payload_of(p).first() == Some(&0x0E);
        self.out.push(Effect::Log { dir: "RX", bytes: p.to_vec(), human });
        if cmd_of(p) == CMD_FIND_BUDS | 0x8000 {
            self.s.find_ack = (payload_of(p).first().copied().unwrap_or(0xFF), self.s.find_ack.1 + 1);
            changed = true;
        }
        // The ack of a write that waits applies its value (status 0) or keeps the old one.
        if cmd_of(p) & 0xFF00 == 0x8400 {
            changed |= self.ack(cmd_of(p) & 0x7FFF, seq_of(p), payload_of(p).first().copied().unwrap_or(0xFF));
        }
        // Any status goes on: some buds answer 01 and still store the gesture. The read shows what they kept.
        if self.awaiting == Some(cmd_of(p)) {
            self.awaiting = None;
            self.wait_until = None;
            if matches!(e, Some(Event::KeyFunctions(_))) {
                self.s.keyfn_pending = false;
                changed = true;
            }
        }
        // A feature-write reply: the engine decides what a refusal means, else the old path logs it.
        // Status 1: the buds lack the switch. Status 2: they have it and will not take it now
        // (high-quality audio needs an LDAC or LHDC link on buds that offer a codec list; #33, #42, #44).
        if cmd_of(p) == CMD_SET_FEATURE | 0x8000 {
            let seq = seq_of(p);
            let status = payload_of(p).first().copied().unwrap_or(0);
            match self.take_engine_seq(cmd_of(p), seq) {
                Some(engine_seq) => {
                    self.feature_writes.remove(&seq);
                    let outs = self.engine.ack(engine_seq, status, self.now);
                    changed |= self.exec(outs);
                }
                None => if let Some(id) = self.feature_writes.remove(&seq) {
                    if status != 0 {
                        let text = format!("FEATURE REFUSED: id=0x{id:02X} status={status} codec={:?} offered={:?}", self.s.codec, self.s.codecs);
                        self.note(text);
                        // The same notice as an engine refusal, so every shell tells the user and the test sees it.
                        let kind = if status == 1 { ToastKind::RefusedMissing } else { ToastKind::RefusedNow };
                        changed |= self.exec(vec![Out::Toast { key: id, kind }]);
                    }
                }
            }
        }
        if let Some(((cmd, pl), seq)) = answer { self.send(cmd, Some(seq), &pl); }
        // The all-zero wear push comes just before a lid close drops the link (OPPO-PROTOCOL.md section 13): read the
        // case level now, so the last level is not 0 or blank.
        if cmd_of(p) == EVT_PUSH && self.s.caps.supports(CMD_QUERY_BATTERY) {
            if let Some(Event::Wear(v, _)) = &e {
                let zero = |i: u8| v.iter().any(|&(k, st)| k == i && st == 0);
                if zero(1) && zero(2) && zero(3) {
                    self.note("battery on lid close".into());
                    self.send(CMD_QUERY_BATTERY, None, &[]);
                    self.out.push(Effect::LidClose);
                }
            }
        }
        // Fall detection: the buds set wear bit 3 while switch `16` is on (OPPO-PROTOCOL.md section 13).
        if let Some(Event::Wear(_, fallen)) = &e {
            let on = self.s.features.iter().any(|&(id, v)| id == FEATURE_LOST_REMINDER && v != 0);
            if *fallen && !self.fallen && on {
                self.note("FALLEN: wear bit 3".into());
                self.out.push(Effect::Fallen);
            }
            self.fallen = *fallen;
        }
        // Find phone (realme): `0x0502 05` rings the phone, `06` stops it. HeyMelody models use 0x0502 for the
        // camera, so only a model with the `findPhone` flag acts on it (OPPO-PROTOCOL.md section 11).
        if cmd_of(p) == REQ_FIND_PHONE {
            let action = payload_of(p).first().copied();
            self.note(format!("FIND PHONE: action={action:?}"));
            if Profile(self.s.model).find_phone() {
                match action { Some(0x05) => self.out.push(Effect::FindPhone(true)), Some(0x06) => self.out.push(Effect::FindPhone(false)), _ => {} }
            }
        }
        if read_anc { let f = cmd::anc_read(1, 1); self.send(f.0, None, &f.1); }
        if need_ear { self.s.anc_refused += 1; changed = true; }
        // A status read reply counts only for the ids it asked. Some firmware runs past its own table and answers
        // memory bytes as more ids (realme Buds Air 3 Neo, report 126): those are not features.
        let e = match e {
            Some(Event::Features(f)) => {
                let asked = crate::oppo::row_rules::ask_ids(self.s.model);
                Some(Event::Features(f.into_iter().filter(|x| {
                    asked.contains(&x.0) || x.0 == FEATURE_GAME_EQ || x.0 == FEATURE_LOST_REMINDER
                }).collect()))
            }
            e => e,
        };
        // The engine's own reports: a status read reply, or a game-mode push.
        match &e {
            Some(Event::Features(f)) => {
                let seq = self.take_engine_seq(cmd_of(p), seq_of(p));
                let outs = self.engine.report(f, seq, self.now, false);
                changed |= self.exec(outs);
            }
            // Confirms a push write, game mode included (realme Buds T200 Lite, report 182).
            Some(Event::FeaturePush(f)) => {
                let outs = self.engine.report(f, None, self.now, true);
                changed |= self.exec(outs);
            }
            Some(Event::GameMode(pl)) => {
                if let Some(on) = game_on(pl, self.settings.product_id.as_deref()) {
                    let key = game_id(&self.s);
                    let outs = self.engine.report(&[(key, on as u8)], None, self.now, true);
                    changed |= self.exec(outs);
                }
            }
            _ => {}
        }
        let readback = cmd_of(p) == CMD_QUERY_ANC | 0x8000 && matches!(e, Some(Event::AncRaw(_)));
        if readback { self.anc_reads = self.anc_reads.saturating_sub(1); }
        if let Some(e) = e { changed |= self.apply(e); }
        // The pick settles once every write has its reply, the read-back after the last reply is in, and the buds report
        // the picked mode. Buds Z2 answer that read with the old mode and push the new one 0.2 s later (report 387).
        if self.s.anc_pending.is_some() && self.anc_due == 0 && self.anc_reads == 0 && self.s.anc == self.s.anc_pending {
            self.anc_settle();
            changed = true;
        }
        changed
    }

    fn apply(&mut self, e: Event) -> bool {
        let now = self.now;
        let s = &mut self.s;
        if matches!(e, Event::Features(_)) { s.features_read = true; }
        match e {
            Event::Caps(c) => s.caps = c,
            Event::ProductId(id) => {
                self.product_id_read = true;
                // Other buds than the manual pick was made for: back to Automatic (`ModelCatalog`).
                if self.settings.product_id.as_deref() != Some(id.as_str()) {
                    self.settings.product_id = Some(id.clone());
                    self.out.push(Effect::Save("product_id", id.as_str().into()));
                    if self.settings.model_manual.take().is_some() { self.out.push(Effect::Save("model_manual", Value::Null)); }
                }
                s.detected = find_model(Some(&id), Some(&s.name));
                self.pick_model();
                let s = &mut self.s;
                // The bridge (or an unknown device name) shows the model's name instead.
                if let Some(n) = s.model.and_then(|m| m["name"].as_str()) {
                    if !is_known_name(&s.name) { s.name = n.to_string(); }
                }
            }
            Event::Firmware(f) => s.firmware = Some(f),
            Event::EqCurrent(id) => s.eq_current = Some(id),
            Event::Offered(o) => s.offered = Some(o),
            Event::EqCustom(list) => { s.eq_custom = list; s.eq_custom_read = true; }
            Event::BassLevel(l) => s.bass_level = Some(l),
            Event::BassBands(v) => for (band, level) in v {
                if (1..=3).contains(&band) { s.bass_bands[band as usize - 1] = Some(level); }
            },
            Event::Battery(v) => {
                // Settings › Hide old battery levels: a part the report leaves out is cleared, not kept.
                let clear = self.settings.clear_battery;
                self.reported = [1, 2, 3].map(|p| v.iter().any(|c| c.0 == p && c.1 > 0));
                // A level that stays from an older report shows no charge.
                for (b, _) in s.battery.iter_mut().zip(self.reported).filter(|(_, r)| !r) { *b = b.map(|(l, _)| (l, false)); }
                let prev_case = s.battery[2].filter(|&(l, _)| l > 0);
                if clear { s.battery = [None; 3]; }
                let case_cell = v.iter().find(|c| c.0 == 3).map(|c| c.1);
                if case_cell.is_some() || clear { self.link_case = case_cell; }
                self.case_hidden = clear && case_cell.is_none();
                if matches!(self.link_case, None | Some(0)) && !self.case_hidden { self.out.push(Effect::CaseUnknown); }
                let fresh = self.stand_in.filter(|t| now.saturating_sub(t.2) < STAND_IN_MS && t.0 > 0).map(|t| (t.0, t.1));
                let saved = self.settings.case_level.filter(|&c| c > 0);
                let fallback = |charging: bool| {
                    fresh
                        .or_else(|| saved.map(|c| (c, charging)))
                        .or_else(|| (!clear).then_some(prev_case).flatten())
                };
                for (i, level, charging) in v {
                    if !(1..=3).contains(&i) { continue; }
                    // Level 0 is "not known" (a closed case). The case then shows its last real level.
                    if level == 0 {
                        if i == 3 {
                            if let Some(l) = fallback(charging) { s.battery[2] = Some(l); }
                        }
                        continue;
                    }
                    s.battery[i as usize - 1] = Some((level, charging));
                    if i == 3 && self.settings.case_level != Some(level) {
                        self.settings.case_level = Some(level);
                        self.out.push(Effect::Save("case_level", level.into()));
                    }
                }
                if case_cell.is_none() && !self.case_hidden && s.battery[2].is_none() {
                    if let Some(l) = fallback(false) { s.battery[2] = Some(l); }
                }
                self.drop_closed_in();
            }
            Event::Wear(v, _) => {
                for (i, st) in v {
                    if (1..=3).contains(&i) { s.wear[i as usize - 1] = Some(st); }
                }
                self.drop_closed_in();
            }
            Event::AncRaw(raw) => match s.modes.mode_for_raw(raw, self.level.as_deref()) {
                Some(m) => s.anc = Some(m),
                None => return false,
            },
            Event::GameMode(pl) => match game_on(&pl, self.settings.product_id.as_deref()) {
                // The engine moves this switch: a tap never holds it.
                Some(on) => s.low_latency = Some(on),
                None => return false,
            },
            Event::VolumeEnhancer(on) => s.volume_enhancer = Some(on),
            Event::AlertVolume(l) => s.alert_volume = Some(l),
            Event::TapLevel(l, d) => s.tap_level = Some((l, d)),
            Event::TapPush(l) => s.tap_level = Some((l, s.tap_level.map_or(0, |t| t.1))),
            Event::GameSound(t, all) => s.game_sound = Some((t, all)),
            Event::HeadMotion(t) => s.head_motion = Some(t),
            // The state does not change: the shell learns which gesture fired.
            Event::Button { side, act, func } => { self.out.push(Effect::Gesture { side, act, func }); return false }
            Event::SmartLevel(m) => s.smart_level = (m != 0).then(|| s.modes.level_for_bit(m.trailing_zeros() as u8)).flatten().map(Into::into),
            Event::SpatialType(t) => s.spatial_type = Some(t),
            Event::Codec(c) => s.codec = Some(c),
            Event::Codecs(c) => s.codecs = c,
            Event::FitResult(l, r) => s.fit = (l, r, s.fit.2 + 1),
            Event::PncStored(e) => s.pnc = (1, e as u8, s.pnc.2 + 1),
            Event::PncAck(st) => s.pnc = (2, st, s.pnc.2 + 1),
            Event::PncResult(r) => s.pnc = (3, r, s.pnc.2 + 1),
            Event::Devices(d) => s.devices = d,
            Event::Preferred(m) => s.preferred = m,
            Event::Hearing(h) => self.out.push(Effect::Hearing(h)),
            Event::KeyFunctions(t) => { s.keyfn = Some(t); s.keyfn_reads += 1; }
            Event::HoldMask(k, m) => match s.hold_masks.iter_mut().find(|x| x.0 == k) { Some(x) => x.1 = m, None => s.hold_masks.push((k, m)) },
            // A read reply and a push carry the same `(id, value)` pairs. The buds' last report wins.
            Event::Features(f) | Event::FeaturePush(f) => {
                let get = |id: u8| f.iter().find(|x| x.0 == id).map(|x| x.1 == 1);
                s.low_latency = get(game_id(s)).or(s.low_latency);
                s.bass_on = get(FEATURE_BASSWAVE).or(s.bass_on);
                for (id, v) in f {
                    match s.features.iter_mut().find(|x| x.0 == id) { Some(x) => x.1 = v, None => s.features.push((id, v)) }
                }
            }
        }
        true
    }

    /// One UI command: the steps it sends. A write changes no state: the buds' reply, push or read-back does.
    fn run_cmd(&mut self, cmd: Cmd) -> Vec<Step> {
        let tx = |f: Frame| Step::Tx(f.0, None, f.1);
        let sw = |id: u8, on: bool| Step::Write(cmd::feature(id, on), Pending::Feature(id, on));
        match cmd {
            Cmd::Anc(mode) => {
                // A mode this model does not list is never sent: its bit would be another mode's.
                let Some(bit) = self.s.modes.bit(&mode) else { return vec![] };
                // The level waits for the buds; a refused write keeps the old one.
                self.level_pending = LEVELS.contains(&mode.as_str()).then(|| mode.clone());
                // The state keeps the old mode: the buds' push `03` or the read after the reply sets it. The UI shows
                // the pick until then.
                self.anc_due += 1;
                self.anc_deadline = Some(self.now + ACK_MS);
                self.s.anc_pending = Some(mode);
                self.out.push(Effect::State);
                vec![tx(cmd::anc_set(bit))]
            }
            Cmd::LowLatency(on) => {
                // One engine operation: the switch moves when the buds push the state.
                let key = game_id(&self.s);
                // A model whose buds apply the write and never push sets "gameConfirm":"read" (T300, T310).
                let confirm = if Profile(self.s.model).game_confirm_read() { Confirm::Read } else { Confirm::Push };
                self.note(format!("SYNC: tap key=0x{key:02X} on={on} confirm={confirm:?}"));
                let op = Operation { key, writes: vec![(key, on as u8)], confirm, restarts: false };
                let outs = self.engine.tap(op, self.now);
                self.exec(outs);
                vec![]
            }
            // The writes below change no state: the read-back after each one (or the buds' push) sets it.
            Cmd::EqBuiltIn(id) => self.eq_write(Step::Write(cmd::eq_select(id), Pending::Eq(id))),
            Cmd::EqSave(mut p) => {
                // The Android app created presets with the range 0 to 0 up to 6.6.6-beta.1 (report 389), and the buds keep it.
                if p.tag == [0, 0] { p.tag = EQ_RANGE; }
                let f = (CMD_SAVE_CUSTOM_EQ, p.encode(EQ_SAVE));
                self.eq_write(Step::Write(f, Pending::EqSave(p)))
            }
            // No value waits: the buds assign and renumber ids.
            Cmd::EqCreate(p) => self.eq_write(tx((CMD_SAVE_CUSTOM_EQ, p.encode(EQ_CREATE)))),
            Cmd::EqDelete(p) => self.eq_write(tx((CMD_SAVE_CUSTOM_EQ, p.encode(EQ_DELETE)))),
            Cmd::BassWave(on) => vec![sw(FEATURE_BASSWAVE, on), Step::Wait(250), self.status_read()],
            Cmd::BassLevel(l, band) => self.eq_write(Step::Write(cmd::bass_set(l, band), Pending::Bass(l, band))),
            // As `setFeatures`: the write, then the status read that shows what the buds kept.
            // Power saving restarts the buds: the link drops and the idle rescan reconnects.
            // Game mode and Hi-Res follow the engine: their ack applies nothing.
            Cmd::Features(changes) => {
                let game = game_id(&self.s);
                let mut st = Vec::new();
                for (id, on) in changes {
                    let w = if id == FEATURE_HIRES || id == game { tx(cmd::feature(id, on)) } else { sw(id, on) };
                    st.extend([w, Step::Wait(100)]);
                }
                st.extend([Step::Wait(300), self.status_read()]);
                st
            }
            Cmd::Hires { on, drop_spatial } => {
                // One engine operation; the Hi-Res write restarts the link. 3D audio off goes first (OPPO-PROTOCOL.md section 18).
                let writes = if drop_spatial { vec![(FEATURE_SPATIAL, 0), (FEATURE_HIRES, on as u8)] } else { vec![(FEATURE_HIRES, on as u8)] };
                let op = Operation { key: FEATURE_HIRES, writes, confirm: Confirm::Read, restarts: true };
                let outs = self.engine.tap(op, self.now);
                self.exec(outs);
                vec![]
            }
            Cmd::Find(on) => vec![tx(cmd::find(on))],
            Cmd::FitTest(on) => vec![tx(cmd::fit_test(on))],
            Cmd::PncQuery => vec![tx(cmd::personal_anc_stored())],
            Cmd::Pnc(action) => {
                let mut st = vec![tx(cmd::personal_anc(action))];
                if action == 2 { st.extend([Step::Wait(600), self.status_read()]); }
                st
            }
            Cmd::StatusRead => vec![self.status_read()],
            // HeyMelody's order: the switch, the status re-read, then the follow-up; the buds push the list.
            Cmd::Dual(on) => {
                vec![sw(FEATURE_DUAL, on), Step::Wait(250), self.status_read(), Step::Wait(250),
                    tx(cmd::phone_state(cmd::PhoneState { auto_switch: Some(!on), ..Default::default() }))]
            }
            Cmd::DualReads(preferred) => {
                let mut st = vec![tx(cmd::devices_read()), Step::Wait(120), self.status_read()];
                if preferred && self.s.caps.supports(CMD_QUERY_PREFERRED) {
                    st.extend([Step::Wait(120), tx(cmd::preferred_read())]);
                }
                st
            }
            Cmd::DeviceAct(mac, act) => {
                let f = if act == cmd::DeviceAct::Forget { "unpairDevice" } else { "connectDisconnectDevice" };
                let caps = &self.s.caps;
                let p = Profile(self.s.model);
                let frame = match device_route(p.dual_device(f), p.device_action(), |c| caps.supports(c)) {
                    Some(CMD_MULTI_CONNECT) => cmd::device_manager(mac, act),
                    Some(_) => cmd::device_action(mac, act),
                    None => return vec![],
                };
                // A connect takes the buds a few seconds; the push `0204 06` shows it. The read shows a refused write.
                vec![tx(frame), Step::Wait(800), tx(cmd::devices_read())]
            }
            Cmd::Preferred(mac) => vec![tx(cmd::preferred_set(mac)), Step::Wait(250), tx(cmd::preferred_read())],
            // As `writeThenRead`: the ack, then the read-back (if the buds list it) sets the state.
            Cmd::GameSoundType(t) => self.write_read(Step::Write(cmd::game_sound(t), Pending::GameSound(t)), 400, CMD_QUERY_GAME_SOUND),
            // The switch, then the state the phone's watcher would send: the desktop has no app detection.
            Cmd::GameEq(on) => vec![sw(FEATURE_GAME_EQ, on), Step::Wait(150), tx(cmd::game_eq(on)),
                Step::Wait(300), self.status_read()],
            Cmd::SpatialType(t) => self.write_read(Step::Write(cmd::spatial(t), Pending::Spatial(t)), 400, CMD_QUERY_SPATIAL_TYPE),
            Cmd::Codec(c, hires) => vec![tx(cmd::codec(c, hires))],
            Cmd::GameEqState(on) => vec![tx(cmd::game_eq(on))],
            Cmd::VolumeEnhancer(on) => self.write_read(Step::Write(cmd::volume_enhancer(on), Pending::VolumeEnhancer(on)), 250, CMD_QUERY_VOLUME_ENHANCER),
            Cmd::CodecRead => if self.s.caps.supports(CMD_QUERY_CODEC) { vec![tx(cmd::codec_read())] } else { vec![] },
            Cmd::PreferredRead => if self.s.caps.supports(CMD_QUERY_PREFERRED) { vec![tx(cmd::preferred_read())] } else { vec![] },
            Cmd::HeadMotion(t) => self.write_read(Step::Write(cmd::head_gesture(t), Pending::Head(t)), 400, CMD_QUERY_HEAD_MOTION),
            Cmd::ModelPicked => {
                let id = |d: &Self| d.s.model.and_then(|m| m["id"].as_str());
                let was = id(self);
                self.pick_model();
                // The model names the switch ids, the hold types and the gesture query of the connect's reads: ask again.
                if self.phase != Phase::Run || id(self) == was { return vec![]; }
                self.init_reads().into_iter().filter(|s| !matches!(s, Step::Ready)).collect()
            }
            Cmd::EarbudReads => {
                let mut st = Vec::new();
                for cmd in [CMD_QUERY_ALERT_VOLUME, CMD_QUERY_TAP_LEVEL, CMD_QUERY_GAME_SOUND, CMD_QUERY_HEAD_MOTION] {
                    if !self.s.caps.supports(cmd) { continue; }
                    st.extend([Step::Tx(cmd, None, vec![]), Step::Wait(120)]);
                }
                if Profile(self.s.model).write_only("volumeEnhancer") && self.s.caps.supports(CMD_QUERY_VOLUME_ENHANCER) {
                    st.push(Step::Tx(CMD_QUERY_VOLUME_ENHANCER, None, vec![]));
                }
                st
            }
            // Sent on release only, so the buds play one prompt per change. The ack carries the level, and the read
            // after it shows what the buds kept: the state changes only from these.
            Cmd::AlertVolume(l) => {
                let mut st = vec![tx(cmd::alert_volume(l.clamp(1, 10)))];
                if self.s.caps.supports(CMD_QUERY_ALERT_VOLUME) { st.extend([Step::Wait(250), tx(cmd::alert_volume_read())]); }
                st
            }
            // Unverified on hardware: the ack, then the read-back sets the slider to what the buds kept.
            Cmd::TapLevel(l) => {
                let l = l.clamp(1, 5);
                self.write_read(Step::Write(cmd::tap_level(l), Pending::Tap(l)), 250, CMD_QUERY_TAP_LEVEL)
            }
            Cmd::ControlsReads(types) => {
                if !self.s.caps.supports(CMD_QUERY_KEY_FUNCTION) { return vec![]; }
                let mut st = vec![Step::Tx(CMD_QUERY_KEY_FUNCTION, None, Profile(self.s.model).gesture_query())];
                for t in types { st.extend([Step::Wait(120), tx(cmd::anc_read(2, t))]); }
                st
            }
            // This bud's slots change in the table at once; the read after the writes has the last word.
            // No table read: nothing is sent. A sparse table (realme Buds Air Pro) is the exception.
            Cmd::Gesture(dev, act, f) => self.run_cmd(Cmd::Gestures(vec![[dev, act, f]])),
            // One entry in each frame (OPPO-PROTOCOL.md section 15): the realme T110 and T01 store only the first
            // entry of a list, and ack it all.
            Cmd::Gestures(list) => {
                // A sparse table lists no gesture that is off: a write can add the entry.
                let sparse = Profile(self.s.model).sparse_gestures();
                if sparse { self.s.keyfn.get_or_insert_with(Vec::new); }
                // With a write not read back, the table does not prove what the buds hold: nothing is skipped.
                let confirmed = !self.s.keyfn_pending;
                let Some(table) = self.s.keyfn.as_mut() else { return vec![] };
                let (mut hit, mut writes) = (false, Vec::new());
                for [dev, act, f] in list {
                    if sparse && !table.iter().any(|e| e[0] == dev && e[1] == BUTTON_PRIMARY && e[2] == act) {
                        table.push([dev, BUTTON_PRIMARY, act, 0]);
                    }
                    let slot = |e: &&mut [u8; 4]| e[0] == dev && e[2] == act && if sparse { e[1] == BUTTON_PRIMARY } else { e[1] != BUTTON_ON_CALL };
                    for e in table.iter_mut().filter(slot) {
                        hit = true;
                        if confirmed && e[3] == f { continue; }
                        e[3] = f;
                        writes.push(*e);
                    }
                }
                if !hit { return vec![]; }
                self.s.keyfn_pending |= !writes.is_empty();
                let mut st = vec![Step::Emit];
                st.extend(writes.into_iter().map(Step::GestureWrite));
                st.push(Step::GestureRead);
                st
            }
            Cmd::HoldModes(mask, t) => vec![tx(cmd::hold_cycle(t, mask)), Step::Wait(400), tx(cmd::anc_read(2, t))],
            Cmd::OnCall(btn, act, f) => vec![
                tx(cmd::gesture_table(&[crate::msg::Binding { dev: 4, button: btn, act, func: f }])),
                Step::Wait(400), Step::Tx(CMD_QUERY_KEY_FUNCTION, None, vec![])],
            Cmd::Hearing(frames) => {
                let switch = frames.iter().any(|f| f.0 == CMD_SET_FEATURE);
                let mut st = Vec::new();
                for (cmd, p) in frames { st.extend([Step::Tx(cmd, None, p), Step::Wait(60)]); }
                if switch { st.extend([Step::Wait(400), self.status_read()]); }
                st
            }
            Cmd::BatteryRead => vec![Step::Tx(CMD_QUERY_BATTERY, None, vec![])],
            Cmd::Connect | Cmd::Disconnect => vec![],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn case_battery_zero_keeps_known_level() {
        let mut d = Driver::new(Settings::default());
        d.connected(0, "X".into());
        d.apply(Event::Battery(vec![(1, 70, false), (2, 70, false), (3, 80, false)]));
        assert_eq!(d.snapshot().battery[2], Some((80, false)));

        // Even if settings lost case_level, !clear_battery keeps the existing level on level 0.
        d.set_settings(Settings::default());
        d.apply(Event::Battery(vec![(1, 70, false), (2, 70, false), (3, 0, false)]));
        assert_eq!(d.snapshot().battery[2], Some((80, false)));

        // A report that omits the case cell also keeps the known level.
        d.apply(Event::Battery(vec![(1, 65, false), (2, 65, false)]));
        assert_eq!(d.snapshot().battery[2], Some((80, false)));
    }

    #[test]
    fn a_bud_in_the_closed_case_shows_no_old_level() {
        let mut d = Driver::new(Settings::default());
        d.connected(0, "X".into());
        d.apply(Event::Wear(vec![(1, 4), (2, 3), (3, 4)], true));
        d.apply(Event::Battery(vec![(1, 70, true), (2, 60, false), (3, 80, true)]));
        assert_eq!(d.snapshot().battery, [Some((70, true)), Some((60, false)), Some((80, true))]);
        // The lid closes: the buds report only the bud outside (report 385). The case keeps its level, not its charge.
        d.apply(Event::Battery(vec![(2, 60, false)]));
        d.apply(Event::Wear(vec![(1, 0), (2, 3), (3, 4)], true));
        assert_eq!(d.snapshot().battery, [None, Some((60, false)), Some((80, false))]);
        // Buds that still report the bud in the closed case keep its level (report 382).
        d.apply(Event::Battery(vec![(1, 71, true), (2, 60, false), (3, 80, false)]));
        assert_eq!(d.snapshot().battery[0], Some((71, true)));
        // Both buds in as the lid closes: the last levels stay for the next connect.
        d.apply(Event::Wear(vec![(1, 0), (2, 0), (3, 0)], true));
        d.apply(Event::Battery(vec![]));
        assert_eq!(d.snapshot().battery[0], Some((71, false)));
    }

    #[test]
    fn several_gestures_go_out_one_entry_in_each_write() {
        let mut d = Driver::new(Settings::default());
        d.connected(0, "X".into());
        // The call entry (button 6) stays.
        d.s.keyfn = Some(vec![[1, 1, 2, 1], [1, 2, 5, 7], [1, 3, 5, 7], [1, 6, 2, 0x1D], [2, 1, 2, 6]]);
        let steps = d.run_cmd(Cmd::Gestures(vec![[1, 2, 0], [1, 5, 0], [2, 2, 6]]));
        assert_eq!(d.s.keyfn, Some(vec![[1, 1, 2, 0], [1, 2, 5, 0], [1, 3, 5, 0], [1, 6, 2, 0x1D], [2, 1, 2, 6]]));
        let writes: Vec<_> = steps.iter().filter_map(|s| match s { Step::GestureWrite(e) => Some(*e), _ => None }).collect();
        assert_eq!(writes, [[1, 1, 2, 0], [1, 2, 5, 0], [1, 3, 5, 0]]);
        assert!(matches!(steps.last(), Some(Step::GestureRead)));
        assert!(d.run_cmd(Cmd::Gestures(vec![[2, 3, 0]])).is_empty());
    }

    #[test]
    fn stand_in_updates_case_level_and_ignores_zero() {
        let mut d = Driver::new(Settings { clear_battery: true, ..Default::default() });
        d.connected(0, "X".into());
        d.apply(Event::Battery(vec![(1, 70, false), (2, 70, false), (3, 0, false)]));
        let e = d.case_stand_in(10, 80, false);
        assert!(e.iter().any(|e| matches!(e, Effect::Save("case_level", v) if *v == 80)));
        assert_eq!(d.snapshot().battery[2], Some((80, false)));

        // A zero stand-in never replaces the known level.
        d.case_stand_in(20, 0, false);
        assert_eq!(d.snapshot().battery[2], Some((80, false)));

        // After the 5 min stand-in window, clear_battery still shows the saved case_level on level 0.
        d.now = 10 + STAND_IN_MS + 1;
        d.apply(Event::Battery(vec![(1, 65, false), (2, 65, false), (3, 0, false)]));
        assert_eq!(d.snapshot().battery[2], Some((80, false)));
    }

    #[test]
    fn status_reply_filters_unasked_ids_before_engine_and_apply() {
        let mut d = Driver::new(Settings::default());
        d.connected(0, "realme Buds Air 3 Neo".into());
        let asked = crate::oppo::row_rules::ask_ids(d.s.model);
        let len_byte = asked.len() as u8;
        assert!(!asked.contains(&len_byte) || !asked.contains(&0xFE));
        // Status reply with one asked id (0x05), the status_query length byte, and a garbage id (0xFE).
        let payload = [0x00, 0x03, 0x05, 0x01, len_byte, 0x01, 0xFE, 0x01];
        let pkt = build_packet(CMD_QUERY_STATUS | 0x8000, 1, &payload);
        d.on_bytes(10, 0, &pkt);
        assert!(d.snapshot().features.contains(&(0x05, 1)));
        assert!(!d.snapshot().features.iter().any(|&(id, _)| id == 0xFE));
        if !asked.contains(&len_byte) {
            assert!(!d.snapshot().features.iter().any(|&(id, _)| id == len_byte));
        }
        assert_eq!(d.engine.value(0xFE), None);
    }

    #[test]
    fn seqless_wire_does_not_cross_match_commands() {
        let mut d = Driver::new(Settings::default());
        let seqless_model = models().iter().find(|m| Profile(Some(m)).seqless()).expect("seqless model in models.json");
        d.connected(0, seqless_model["name"].as_str().unwrap().into());
        d.s.model = Some(seqless_model);
        d.wire.insert(1, (CMD_SET_FEATURE | 0x8000, 42));
        // An unrelated status reply (0x810D) must not steal a pending 0x8403 ack.
        assert_eq!(d.take_engine_seq(CMD_QUERY_STATUS | 0x8000, 99), None);
        assert_eq!(d.take_engine_seq(CMD_SET_FEATURE | 0x8000, 99), Some(42));
    }

    #[test]
    fn the_air_pro_answers_a_status_read_with_its_own_seq() {
        // Report 375: the ack of write `C7` carries `15`, so low latency ended as "no answer" though the buds took it.
        let mut d = Driver::new(Settings::default());
        d.connected(0, "realme Buds Air Pro".into());
        d.s.model = models().iter().find(|m| m["id"] == "200006");
        d.wire.insert(0x11, (CMD_QUERY_STATUS | 0x8000, 7));
        assert_eq!(d.take_engine_seq(CMD_QUERY_STATUS | 0x8000, 0x15), Some(7));
    }
}
