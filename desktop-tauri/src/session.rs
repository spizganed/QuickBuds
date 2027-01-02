//! The link to the buds on its own thread: finds them, opens the socket and runs the driver of their brand on it
//! (`buds_core::driver::BudsDriver`). The driver holds the protocol; this file holds the I/O, the clock and the
//! settings file. Nothing is polled after connect.

use crate::bt;
use buds_core::driver::{Brand, BudsDriver, Effect};
use buds_core::model::Wear;
use buds_core::oppo::driver::{Driver, Settings};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender, TryRecvError};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub use buds_core::oppo::driver::{Cmd, Snapshot, Status};
use buds_core::oppo::types::{is_known_name, HearingEv, FEATURE_HIRES, FEATURE_POWER_SAVING};

/// A monotonic clock for the driver: the desktop can go longer than 49 days.
fn now_ms() -> u64 {
    static T0: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    T0.get_or_init(Instant::now).elapsed().as_millis() as u64
}

fn unix_s() -> u32 { SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as u32) }

/// The driver's settings from `settings.json`, for the buds at `addr` (0: none yet).
fn settings(addr: u64) -> Settings {
    let all = crate::load_settings();
    Settings {
        product_id: all["product_id"].as_str().map(Into::into),
        model_manual: all["model_manual"].as_str().map(Into::into),
        clear_battery: all["clear_battery"].as_bool() == Some(true),
        // Only OPPO and OnePlus phones make 3D audio themselves.
        phone_spatial: false,
        case_level: all["case_levels"][format!("{addr:012X}")].as_u64().map(|l| l as u8),
        // The desktop pages show the EQ at once: the init sequence reads it.
        eq_saved: None,
    }
}

/// The last real case level of the buds at `addr`, kept per address (`settings.json` "case_levels").
fn save_case_level(addr: u64, level: serde_json::Value) {
    let mut all = crate::load_settings()["case_levels"].as_object().cloned().unwrap_or_default();
    all.insert(format!("{addr:012X}"), level);
    crate::save_setting("case_levels", all.into());
}

/// A command for the link thread. `Oppo`: a typed command for the OPPO driver (the OPPO pages). `Json`: a UI command
/// for the driver of any brand, the same JSON the Android app sends (`{"c": <name>, ...}`, docs/CORE-API.md).
pub enum Ui { Connect, Disconnect, Oppo(Cmd), Json(Value) }

impl From<Cmd> for Ui {
    fn from(c: Cmd) -> Self {
        match c {
            Cmd::Connect => Ui::Connect,
            Cmd::Disconnect => Ui::Disconnect,
            c => Ui::Oppo(c),
        }
    }
}

/// A new state: the snapshot, and on a link of another brand than OPPO the driver's state (`app_state`, with `brand`).
type Emit = Box<dyn Fn(Snapshot, Option<Value>) + Send>;

/// The OPPO driver, when `d` is one: its typed commands, settings and snapshot.
fn oppo(d: &mut dyn BudsDriver) -> Option<&mut Driver> { d.as_any_mut().downcast_mut::<Driver>() }

/// The state for the pages: the OPPO snapshot, or for another brand the snapshot from the brand-neutral state and the
/// driver's own state.
fn state_of(d: &mut dyn BudsDriver) -> (Snapshot, Option<Value>) {
    match oppo(d) {
        Some(o) => (o.snapshot().clone(), None),
        None => (common_snapshot(d), Some(d.app_state())),
    }
}

/// One packet log line (Dev tools).
pub struct Line {
    /// Local time, "18:23:05.123".
    pub at: String,
    /// "TX", "RX", "DISCARDED RX", or "NOTE" (a connection change in words, no bytes).
    pub dir: &'static str,
    pub bytes: Vec<u8>,
    /// The decoded description; None = a packet nothing here names (amber in Human).
    pub human: Option<String>,
}

// ponytail: unbounded; a cap if a days-long session ever shows in memory.
pub static LOG: Mutex<Vec<Line>> = Mutex::new(Vec::new());

/// Hearing profile replies and pushes, in order, for the page and the test to take (`hearing::apply`).
pub static HEARING: Mutex<Vec<HearingEv>> = Mutex::new(Vec::new());

pub(crate) fn log(dir: &'static str, bytes: Vec<u8>, human: Option<String>) {
    let [y, mo, d, h, mi, sec, ms] = crate::local_now();
    let at = format!("{h:02}:{mi:02}:{sec:02}.{ms:03}");
    let mut all = LOG.lock().unwrap();
    let first = all.is_empty();
    let mut put = |line: Line| { crate::crash::line(&crate::report::line_text(&line)); all.push(line); };
    // A session can last for days, and the lines have only the time.
    static DAY: Mutex<[u32; 3]> = Mutex::new([0; 3]);
    if std::mem::replace(&mut *DAY.lock().unwrap(), [y, mo, d]) != [y, mo, d] || first {
        put(Line { at: at.clone(), dir: "NOTE", bytes: Vec::new(), human: Some(format!("DAY {y}-{mo:02}-{d:02}")) });
    }
    put(Line { at, dir, bytes, human });
}

pub fn spawn(emit: impl Fn(Snapshot, Option<Value>) + Send + 'static) -> Sender<Ui> {
    let (tx, rx) = channel();
    std::thread::spawn(move || run(rx, Box::new(emit)));
    tx
}

/// Failed connect rounds before the window says so.
const CONNECT_TRIES: u32 = 3;
/// A link lost this soon after such a change is the restart, not the case or the user.
const RESTART_DROP: Duration = Duration::from_secs(20);
/// How long the system is asked for the audio of buds that restart.
const RESTART_AUDIO: Duration = Duration::from_secs(40);

enum End { Lost, UserDisconnect, Quit, Silent }

/// Addresses that answered as buds before (`settings.json` "buds"), for systems that do not list the vendor service.
fn remembered() -> Vec<u64> {
    crate::load_settings()["buds"].as_array().into_iter().flatten()
        .filter_map(|v| u64::from_str_radix(v.as_str()?, 16).ok()).collect()
}

fn remember(addr: u64) {
    let mut list = remembered();
    if addr == 0 || list.contains(&addr) { return; }
    list.push(addr);
    crate::save_setting("buds", list.iter().map(|a| format!("{a:012X}")).collect::<Vec<_>>().into());
}

fn run(rx: Receiver<Ui>, emit: Emit) {
    let mut paused = false;
    let mut manual = false;
    // One driver for each brand, kept across links (as `core-jni` keeps them). The OPPO one also runs with no link.
    let mut drivers: HashMap<Brand, Box<dyn BudsDriver>> = HashMap::new();
    let mut oppo_driver = Brand::Oppo.driver();
    if let Some(o) = oppo(oppo_driver.as_mut()) { o.set_settings(settings(0)); }
    drivers.insert(Brand::Oppo, oppo_driver);
    let mut last_err = String::new();
    // Buds whose link got no byte ([`Effect::Silent`]): the rescan skips them until the user taps Connect.
    let mut silent: HashSet<u64> = HashSet::new();
    // Buds that got "Noise control on connect" in this Bluetooth connect. A new link to them (a lost link, the
    // earbud test) is not a new connect. They leave the set when the system reports no link to them.
    let mut anc_done: HashSet<u64> = HashSet::new();
    // Buds the system had a link to when the app started: their first link is no connect, so no popup.
    let mut at_start: Option<HashSet<u64>> = None;
    // Buds the user's own change restarted: they come back with no audio link, so the system is asked for it until then.
    let mut restarted: Option<(u64, Instant)> = None;
    // Connect rounds in a row with no open link, by buds the system has a link to.
    let mut failed: HashMap<u64, u32> = HashMap::new();
    loop {
        if !paused {
            if let Some((addr, until)) = restarted {
                if Instant::now() >= until { restarted = None; }
                else if bt::paired().iter().any(|d| d.addr == addr && !d.connected) { bt::bring_up(addr); }
            }
            // Auto-connect follows audio: only buds the system has a link to. Buds are found by the brand's
            // control service or name (`Brand::detect`), or as the device that answered before; a known OPPO model
            // name is the last resort. A user Connect also tries any other connected device.
            let known = remembered();
            let rank = |d: &bt::Device| if d.brand.is_some() || known.contains(&d.addr) { 0 } else if is_known_name(&d.name) { 1 } else { 2 };
            // A user Connect first asks the system to bring up the audio of known buds that have no link.
            if manual {
                silent.clear();
                for d in bt::paired().iter().filter(|d| !d.connected && rank(d) < 2) { bt::bring_up(d.addr); }
            }
            let paired = bt::paired();
            anc_done.retain(|a| paired.iter().any(|d| d.addr == *a && d.connected));
            let at_start = at_start.get_or_insert_with(|| paired.iter().filter(|d| d.connected).map(|d| d.addr).collect());
            at_start.retain(|a| paired.iter().any(|d| d.addr == *a && d.connected));
            let mut devices: Vec<_> = paired.into_iter().filter(|d| d.connected && (manual || rank(d) < 2)).collect();
            devices.sort_by_key(rank);
            for d in devices.into_iter().filter(|d| !silent.contains(&d.addr)) {
                // No brand claims them: OPPO, which has no name rule and some buds of which list no service.
                let brand = d.brand.unwrap_or(Brand::Oppo);
                // The pages keep their brand while the link comes up.
                let pages = (brand != Brand::Oppo).then(|| json!({ "brand": brand.id() }));
                emit(Snapshot { status: Status::Connecting, name: d.name.clone(), ..Default::default() }, pages);
                let link = match bt::connect(d.addr, brand) {
                    Ok(l) => l,
                    Err(e) => {
                        // One line per new error, not one per 5 s rescan.
                        let msg = format!("Connect to {} failed: {e}", d.name);
                        if msg != last_err { log("NOTE", Vec::new(), Some(msg.clone())); last_err = msg; }
                        let tries = failed.entry(d.addr).or_default();
                        *tries += 1;
                        if *tries == CONNECT_TRIES && rank(&d) < 2 {
                            crate::popup::toast(crate::tr("connect_gave_up").replace("%1$d", &tries.to_string()));
                        }
                        continue;
                    }
                };
                last_err.clear();
                failed.remove(&d.addr);
                restarted = None;
                log("NOTE", Vec::new(), Some(format!("Connected to {} ({})", d.name, brand.id())));
                let driver = drivers.entry(brand).or_insert_with(|| brand.driver()).as_mut();
                // The link closes at the end of this block.
                let new_connect = anc_done.insert(d.addr);
                let popup_due = new_connect && !at_start.remove(&d.addr);
                let anc = if new_connect { AncOnConnect::Waiting } else { AncOnConnect::Done(String::new()) };
                let (end, lid_closed) = {
                    let mut c = Conn { link, addr: d.addr, driver: &mut *driver, emit: &emit, ready: false, silent: false, anc, popup_due, lid_closed: false, restarts: None };
                    let end = c.serve(&rx, d.name);
                    if c.restarts.is_some_and(|t| t.elapsed() < RESTART_DROP) && matches!(end, End::Lost) { restarted = Some((d.addr, Instant::now() + RESTART_AUDIO)); }
                    (end, c.lid_closed)
                };
                let outs = driver.disconnected(now_ms());
                effects(&emit, driver, d.addr, outs.into_iter().filter(|e| !matches!(e, Effect::Send(_))).collect());
                match end {
                    // `bt.rs` offers no other service of these buds: the next try is the user's Connect.
                    End::Silent => {
                        log("NOTE", Vec::new(), Some("No answer on the link: not trying again until Connect".into()));
                        silent.insert(d.addr);
                    }
                    End::Lost => {
                        log("NOTE", Vec::new(), Some("Connection lost".into()));
                        // The buds went into the case and the lid closed: that ends the Bluetooth connection, also when
                        // the system still lists it as connected at the next scan (Windows clears it seconds later).
                        if lid_closed { anc_done.remove(&d.addr); }
                    }
                    End::UserDisconnect => { log("NOTE", Vec::new(), Some("Disconnected".into())); paused = true }
                    End::Quit => return,
                }
                break;
            }
            let (snap, _) = state_of(drivers.get_mut(&Brand::Oppo).expect("OPPO driver").as_mut());
            emit(snap, None);
        }
        manual = false;
        // An active engine needs its failure detector with no link too (a restart wait).
        let mut waits = false;
        for d in drivers.values_mut() {
            let outs = d.tick(now_ms());
            effects(&emit, d.as_mut(), 0, outs);
            waits |= d.next_wake().is_some();
        }
        // ponytail: a 5 s rescan while idle, 500 ms while the engine waits; a Windows device-change
        // notification if the rescan ever costs.
        let wait = if waits { Duration::from_millis(500) } else { Duration::from_secs(5) };
        match rx.recv_timeout(wait) {
            Ok(Ui::Connect) => { paused = false; manual = true; }
            Ok(Ui::Disconnect) => paused = true,
            Ok(_) | Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}

/// Runs the driver's effects that need no link, and shows the state when it changed.
fn effects(emit: &Emit, driver: &mut dyn BudsDriver, addr: u64, outs: Vec<Effect>) {
    let (mut changed, mut ready) = (false, false);
    for e in outs {
        match e {
            Effect::Send(_) => {}
            Effect::Log { dir, bytes, human } => log(dir, bytes, human),
            Effect::State => changed = true,
            Effect::Hearing(h) => HEARING.lock().unwrap().push(h),
            Effect::Save("case_level", value) => save_case_level(addr, value),
            Effect::Save(key, value) => crate::save_setting(key, value),
            // Buds that named their model are remembered, renamed or not.
            Effect::Ready => {
                if driver.common().model_id.is_some() { remember(addr) }
                ready = true;
            }
            // The desktop has no ringer: the driver's NOTE line is the record.
            Effect::FindPhone(_) | Effect::LidClose | Effect::CaseUnknown | Effect::Fallen | Effect::Gesture { .. } | Effect::Silent => {}
        }
    }
    if changed { let (snap, own) = state_of(driver); emit(snap, own); }
    // After the state: the restore reads the model from it.
    if ready { crate::modeltest::link_ready(); }
}

struct Conn<'a> {
    link: bt::Link,
    /// 0 for the bridge.
    addr: u64,
    driver: &'a mut dyn BudsDriver,
    emit: &'a Emit,
    /// The driver gave [`Effect::Ready`] on this link.
    ready: bool,
    /// The driver gave [`Effect::Silent`] on this link.
    silent: bool,
    anc: AncOnConnect,
    /// The connect popup is due on this link: it is the first link of a Bluetooth connect (the same edge as
    /// "Noise control on connect"), and the popup has not shown yet, or the lid closed since.
    popup_due: bool,
    /// Every wear value is 0: the buds are in the closed case (OPPO-PROTOCOL.md section 13). They can link like that.
    lid_closed: bool,
    /// When the user last changed a setting on this link that restarts the buds ([restarts_buds]).
    restarts: Option<Instant>,
}

/// Settings › Noise control on connect, once for each Bluetooth connect, and the last mode the buds reported.
enum AncOnConnect {
    /// Due on this link: the link is not ready, or the buds have not reported a mode yet.
    Waiting,
    /// Decided. Holds the last mode the buds reported; a change is saved as `anc_last_mode`.
    Done(String),
}

/// A setting that restarts the buds: the link drops, and they come back without the computer's audio.
fn restarts_buds(c: &Ui) -> bool {
    match c {
        Ui::Oppo(Cmd::Codec(..)) => true,
        Ui::Oppo(Cmd::Features(f)) => f.iter().any(|(id, _)| matches!(*id, FEATURE_HIRES | FEATURE_POWER_SAVING)),
        Ui::Json(v) => v["c"] == "hires",
        _ => false,
    }
}

/// The mode to send on connect: the setting, or the last mode for "last". None when it is "keep", unknown or not
/// offered. A brand with one noise cancelling mode ("ANC") takes any saved ANC level as it.
fn anc_target(settings: &Value, offered: &[String]) -> Option<String> {
    let pref = settings["anc_on_connect"].as_str().unwrap_or("");
    let raw = if pref == "last" { settings["anc_last_mode"].as_str().unwrap_or("") } else { pref };
    if raw.is_empty() { return None; }
    let has = |m: &str| offered.iter().any(|x| x == m);
    if has(raw) { Some(raw.into()) } else if raw.starts_with("ANC") && has("ANC") { Some("ANC".into()) } else { None }
}

impl Conn<'_> {
    /// Writes the frames, then runs the other effects. Err when the link is gone.
    fn run_effects(&mut self, outs: Vec<Effect>) -> Result<(), String> {
        let mut rest = Vec::new();
        for e in outs {
            match e {
                Effect::Send(p) => self.link.write(&p)?,
                e => rest.push(e),
            }
        }
        self.ready |= rest.iter().any(|e| matches!(e, Effect::Ready));
        self.silent |= rest.iter().any(|e| matches!(e, Effect::Silent));
        if rest.iter().any(|e| matches!(e, Effect::State)) {
            self.lid_closed = state_of(self.driver).0.wear == [Some(0); 3];
            // The popup comes each time the lid opens.
            self.popup_due |= self.lid_closed;
        }
        effects(self.emit, self.driver, self.addr, rest);
        // The popup shows the battery: it waits for the first level the buds report.
        if self.popup_due && !self.lid_closed && self.ready && self.driver.common().battery.iter().any(Option::is_some) {
            self.popup_due = false;
            crate::popup::request();
        }
        self.anc_mode()
    }

    /// Runs "Noise control on connect" once the link is ready and the buds reported their mode, and saves each later
    /// mode the buds report as the last mode. The state changes only from the buds' reports, never from the write.
    fn anc_mode(&mut self) -> Result<(), String> {
        if !self.ready { return Ok(()); }
        let c = self.driver.common();
        let Some(cur) = c.noise else { return Ok(()) };
        match &self.anc {
            AncOnConnect::Done(last) if *last == cur => Ok(()),
            AncOnConnect::Done(_) => {
                self.anc = AncOnConnect::Done(cur.clone());
                if crate::load_settings()["anc_last_mode"].as_str() != Some(cur.as_str()) { crate::save_setting("anc_last_mode", cur.into()); }
                Ok(())
            }
            AncOnConnect::Waiting => {
                let target = anc_target(&crate::load_settings(), &c.noise_modes).filter(|t| *t != cur);
                let Some(target) = target else {
                    // No change on connect: the buds' mode is the last mode. A different saved mode triggers the save.
                    self.anc = AncOnConnect::Done(String::new());
                    return self.anc_mode();
                };
                // The buds' mode at connect is not the user's pick: it is not saved.
                self.anc = AncOnConnect::Done(cur.clone());
                log("NOTE", Vec::new(), Some(format!("ANC on connect: {cur} -> {target}")));
                let outs = self.driver.command(now_ms(), &json!({ "c": "anc", "mode": target })).unwrap_or_default();
                self.run_effects(outs)
            }
        }
    }

    fn serve(&mut self, rx: &Receiver<Ui>, name: String) -> End {
        if let Some(o) = oppo(self.driver) { o.set_settings(settings(self.addr)); }
        let mut outs = self.driver.connected(now_ms(), name);
        // The user's model pick for another brand (`model_manual_<brand>`, `link::send`).
        let brand = self.driver.brand();
        if brand != Brand::Oppo {
            let pick = crate::load_settings()[format!("model_manual_{}", brand.id())].clone();
            outs.extend(self.driver.command(now_ms(), &json!({ "c": "model", "id": pick })).unwrap_or_default());
        }
        match self.pump(rx, outs) {
            Ok(end) => end,
            Err(_) => End::Lost,
        }
    }

    /// The link loop: the UI's commands, the clock, and the bytes the buds send. The read waits 50 ms at most.
    fn pump(&mut self, rx: &Receiver<Ui>, first: Vec<Effect>) -> Result<End, String> {
        self.run_effects(first)?;
        let mut buf = [0u8; 1024];
        loop {
            loop {
                let cmd = rx.try_recv();
                if cmd.as_ref().is_ok_and(restarts_buds) { self.restarts = Some(Instant::now()); }
                let outs = match cmd {
                    Ok(Ui::Disconnect) => return Ok(End::UserDisconnect),
                    Ok(Ui::Connect) => continue,
                    // The OPPO pages' commands reach only an OPPO driver. A command can follow a settings change
                    // (the model pick).
                    Ok(Ui::Oppo(c)) => match oppo(self.driver) {
                        Some(o) => { o.set_settings(settings(self.addr)); o.command(now_ms(), c) }
                        None => continue,
                    },
                    // A command this brand does not have gives nothing.
                    Ok(Ui::Json(v)) => self.driver.command(now_ms(), &v).unwrap_or_default(),
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => return Ok(End::Quit),
                };
                self.run_effects(outs)?;
            }
            let outs = self.driver.tick(now_ms());
            self.run_effects(outs)?;
            if self.silent { return Ok(End::Silent); }
            let n = self.link.read(&mut buf)?;
            if n > 0 {
                let outs = self.driver.on_bytes(now_ms(), unix_s(), &buf[..n]);
                self.run_effects(outs)?;
            }
        }
    }
}

/// The snapshot of a link of another brand, from the brand-neutral state: the tray, the report and the overview read
/// it. Levels in steps become percents. Wear uses the OPPO raw values (1 out, 3 in the ear, 4 in the case).
pub(crate) fn common_snapshot(d: &dyn BudsDriver) -> Snapshot {
    let c = d.common();
    let wear = |w: Wear| match w { Wear::Unknown => None, Wear::InEar => Some(3), Wear::Out => Some(1), Wear::InCase => Some(4) };
    Snapshot {
        status: if c.connected { Status::On } else { Status::Off },
        name: c.name,
        battery: c.battery.map(|b| b.map(|l| ((l.value as u32 * 100 / l.max.max(1) as u32) as u8, l.charging))),
        wear: [wear(c.wear[0]), wear(c.wear[1]), None],
        anc: c.noise,
        anc_pending: c.noise_pending,
        low_latency: c.low_latency,
        firmware: d.app_state()["firmware"].as_str().map(Into::into),
        ..Default::default()
    }
}
