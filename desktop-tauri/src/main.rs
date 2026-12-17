//! QuickBuds for the desktop, Tauri UI. The frontend is in `ui/`.
#![cfg_attr(windows, windows_subsystem = "windows")]

mod bt;
mod devlog;
mod gesture_logic;
mod hearing_logic;
mod instance;
mod home_logic;
mod row_rules;
mod session;

#[cfg(target_os = "linux")]
mod blur;
mod app;
mod crash;
mod hearing;
mod modeltest;
mod popup;
mod link;
mod pages;
mod report;
mod support;
mod update;
#[cfg(target_os = "linux")]
mod tray;
#[cfg(windows)]
mod qs_card;

pub use buds_core::{cmd, msg, profile, protocol, types, wire};

pub mod icons { include!(concat!(env!("OUT_DIR"), "/icons.rs")); }
pub mod strings { include!(concat!(env!("OUT_DIR"), "/strings.rs")); }

#[cfg(not(target_os = "macos"))]
use tauri::PhysicalPosition;
use tauri::{AppHandle, Emitter, Manager, RunEvent, WebviewWindow, WebviewWindowBuilder, WindowEvent};

// ---- helpers `session` expects at the crate root ----

#[cfg(not(windows))]
fn local_now() -> [u32; 7] {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    // SAFETY: localtime_r fills the zeroed tm from a valid time_t.
    let tm = unsafe {
        let t = now.as_secs() as libc::time_t;
        let mut tm: libc::tm = std::mem::zeroed();
        libc::localtime_r(&t, &mut tm);
        tm
    };
    [tm.tm_year as u32 + 1900, tm.tm_mon as u32 + 1, tm.tm_mday as u32, tm.tm_hour as u32, tm.tm_min as u32, tm.tm_sec as u32, now.subsec_millis()]
}

#[cfg(windows)]
fn local_now() -> [u32; 7] {
    // SAFETY: GetLocalTime fills the zeroed SYSTEMTIME.
    let st = unsafe {
        let mut st = std::mem::zeroed();
        windows_sys::Win32::System::SystemInformation::GetLocalTime(&mut st);
        st
    };
    [st.wYear, st.wMonth, st.wDay, st.wHour, st.wMinute, st.wSecond, st.wMilliseconds].map(u32::from)
}

/// Without an "in ear" seen, "out" may only mean the model has no sensor: shown as in the ear (the app's rule).
fn wear_sensor_seen(s: &session::Snapshot) -> bool {
    let Some(id) = s.model.and_then(|m| m["id"].as_str()) else { return true };
    let mut seen = load_settings()["wear_seen"].clone();
    if seen[id] == true { return true; }
    if !s.wear.iter().any(|w| matches!(w, Some(2 | 3 | 7))) { return false; }
    seen[id] = true.into();
    save_setting("wear_seen", seen);
    true
}

/// `settings.json` in the user's config folder.
fn settings_path() -> Option<std::path::PathBuf> {
    #[cfg(windows)]
    let dir = std::env::var_os("APPDATA").map(|d| std::path::PathBuf::from(d).join("QuickBuds"));
    #[cfg(target_os = "macos")]
    let dir = std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join("Library/Application Support/QuickBuds"));
    #[cfg(not(any(windows, target_os = "macos")))]
    let dir = std::env::var_os("XDG_CONFIG_HOME").map(std::path::PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".config")))
        .map(|d| d.join("quickbuds"));
    dir.map(|d| d.join("settings.json"))
}

fn load_settings() -> serde_json::Value {
    settings_path().and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_else(|| serde_json::json!({}))
}

/// One save at a time: the session, the ping, the hearing test and the UI save from their own threads.
static SETTINGS_SAVE: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Read, change one key, write. The write goes to a temp file and a rename replaces the file, so a reader never
/// sees a half-written file (which reads as `{}`, and the next save would then drop every other key).
fn save_setting(key: &str, value: serde_json::Value) {
    let Some(path) = settings_path() else { return };
    let _one = SETTINGS_SAVE.lock().unwrap_or_else(|e| e.into_inner());
    let mut all = load_settings();
    all[key] = value;
    if let Some(dir) = path.parent() { let _ = std::fs::create_dir_all(dir); }
    let tmp = path.with_extension("json.tmp");
    if std::fs::write(&tmp, serde_json::to_string_pretty(&all).unwrap_or_default()).is_ok() {
        let _ = std::fs::rename(&tmp, &path);
    }
}

// ---- strings ----

fn locale_for(tag: &str) -> &'static str {
    let tag = tag.replace('_', "-");
    let parts: Vec<&str> = tag.split(['-', '.']).collect();
    let lang = match parts[0].to_lowercase().as_str() {
        "zh" if parts.iter().any(|p| ["Hant", "TW", "HK", "MO"].contains(p)) => "zh-TW".to_string(),
        "zh" => "zh-CN".into(),
        "id" => "in".into(),
        "tl" => "fil".into(),
        l => l.into(),
    };
    strings::LOCALES.iter().find(|l| l.0 == lang).map_or("", |l| l.0)
}

/// The strings of the saved language (`settings.json` "language"), else the system's. A key a locale lacks falls back to English.
fn translations() -> std::sync::Arc<Vec<String>> {
    if let Some(t) = TRANSLATIONS.lock().unwrap().as_ref() { return t.clone(); }
    let saved = load_settings()["language"].as_str().unwrap_or("").to_string();
    let locale = locale_for(&if saved.is_empty() { sys_locale::get_locale().unwrap_or_default() } else { saved });
    let table = |tag: &str| strings::LOCALES.iter().find(|l| l.0 == tag).map(|l| l.1);
    let base = table("").unwrap();
    let chosen = table(locale).unwrap_or(base);
    let all: std::sync::Arc<Vec<String>> = std::sync::Arc::new(chosen.iter().zip(base).map(|(c, b)| c.or(*b).unwrap_or("").to_string()).collect());
    *TRANSLATIONS.lock().unwrap() = Some(all.clone());
    all
}

static TRANSLATIONS: std::sync::Mutex<Option<std::sync::Arc<Vec<String>>>> = std::sync::Mutex::new(None);

/// The language changed: the next `tr` reads the strings again.
pub fn reset_translations() { *TRANSLATIONS.lock().unwrap() = None; }

/// One string of the chosen language; an unknown key shows as itself.
pub fn tr(key: &str) -> String {
    strings::KEYS.iter().position(|k| *k == key).map_or_else(|| key.to_string(), |i| translations()[i].clone())
}

// ---- windows ----

/// Corner radius per window in logical px. The CSS uses the same values.
#[cfg(not(windows))]
fn radius(label: &str) -> i32 { if label == "panel" { 24 } else { 22 } }

/// The window of this label. A window that is closed has no web engine running, so it is built again on demand.
fn window(app: &AppHandle, label: &str) -> Option<WebviewWindow> {
    if let Some(w) = app.get_webview_window(label) { return Some(w); }
    let cfg = app.config().app.windows.iter().find(|w| w.label == label)?.clone();
    let b = WebviewWindowBuilder::from_config(app, &cfg).ok()?;
    #[cfg(target_os = "macos")]
    let b = if label == "main" { b.decorations(true).title_bar_style(tauri::TitleBarStyle::Overlay).hidden_title(true) } else { b };
    let w = b.build().ok()?;
    style(&w, label);
    Some(w)
}

/// The blur behind the window, and on Linux the panel's place in the corner.
fn style(w: &WebviewWindow, label: &str) {
    #[cfg(target_os = "linux")]
    {
        // WebKit's default draws on the GPU only when it thinks the page needs it. The UI has many animations.
        let _ = w.with_webview(|wv| {
            use webkit2gtk::{HardwareAccelerationPolicy, SettingsExt, WebViewExt};
            if let Some(st) = wv.inner().settings() { st.set_hardware_acceleration_policy(HardwareAccelerationPolicy::Always); }
        });
        let gw = w.gtk_window().expect("gtk window");
        // The compositor pins the panel to a corner (KDE, wlroots). Others place it themselves ([place_panel]).
        use gtk_layer_shell::LayerShell;
        if matches!(label, "panel" | "popup") && gtk_layer_shell::is_supported() && !gw.is_layer_window() {
            use gtk::prelude::WidgetExt;
            use gtk_layer_shell::{Edge, KeyboardMode, Layer};
            // The layer role needs a window that is not realized, and the compositor needs a size to map it.
            if gw.is_realized() {
                gw.hide();
                gw.unrealize();
            }
            gw.set_size_request(if label == "popup" { 340 } else { 350 }, if label == "popup" { 160 } else { 360 });
            gw.init_layer_shell();
            gw.set_layer(Layer::Overlay);
            gw.set_namespace(if label == "popup" { "quickbuds-popup" } else { "quickbuds-panel" });
            // The popup never takes the keyboard focus.
            gw.set_keyboard_mode(if label == "popup" { KeyboardMode::None } else { KeyboardMode::OnDemand });
            if label == "popup" {
                gw.set_anchor(Edge::Bottom, true);
                gw.set_layer_shell_margin(Edge::Bottom, 0);
            } else {
                anchor_panel(&gw, panel_corner(w), 12);
            }
        }
        if label == "panel" {
            use gtk::prelude::WidgetExt;
            let app = w.app_handle().clone();
            gw.connect_key_press_event(move |_, ev| {
                if ev.keyval() == gtk::gdk::keys::constants::Escape {
                    dismiss_panel(&app);
                    return gtk::glib::Propagation::Stop;
                }
                gtk::glib::Propagation::Proceed
            });
        }
        // The popup is a card with a margin in a transparent window: a blur would show as a box around it.
        if label != "popup" { blur::enable(&gw, radius(label)); }
    }
    #[cfg(windows)]
    {
        use tauri::{utils::config::WindowEffectsConfig, window::Effect};
        // The panel gets no Acrylic: it fills the whole rectangular window, a grey box around the round card. The page tints itself (app.css).
        // The Quick Settings card draws its own Acrylic (qs_card.rs).
        if !matches!(label, "panel" | "popup" | "qs") {
            let _ = w.set_effects(WindowEffectsConfig { effects: vec![Effect::Acrylic], state: None, radius: None, color: None, interactive: false });
        }
    }
    #[cfg(target_os = "macos")]
    {
        use tauri::{utils::config::WindowEffectsConfig, window::{Effect, EffectState}};
        if label == "main" { let _ = w.set_effects(WindowEffectsConfig {
            effects: vec![Effect::Popover],
            state: Some(EffectState::Active),
            // macOS rounds the decorated main window itself.
            radius: (label != "main").then(|| f64::from(radius(label))),
            color: None,
            interactive: false,
        }); }
    }
    #[cfg(not(any(target_os = "linux", windows, target_os = "macos")))]
    let _ = (w, label);
}

/// When the panel last closed because it lost focus. A click on the tray icon takes the focus first,
/// so the click that closes the panel must not open it again.
static PANEL_CLOSED: std::sync::Mutex<Option<std::time::Instant>> = std::sync::Mutex::new(None);
/// When the panel last opened. On Linux a focus bounce right after opening must not close it again.
static PANEL_OPENED: std::sync::Mutex<Option<std::time::Instant>> = std::sync::Mutex::new(None);
/// What a window needs to open without a blank frame, and to give its web engine back when it stays hidden.
struct Slot {
    /// A new window stays hidden until its page has drawn (`main_ready`, `fit_panel`).
    pending: std::sync::atomic::AtomicBool,
    /// Counts the openings and closings: a hidden window is destroyed 45 s later unless it was shown again.
    gen: std::sync::atomic::AtomicU64,
}
impl Slot {
    const fn new() -> Slot { Slot { pending: std::sync::atomic::AtomicBool::new(false), gen: std::sync::atomic::AtomicU64::new(0) } }
}
static MAIN: Slot = Slot::new();
static PANEL: Slot = Slot::new();

#[cfg(target_os = "macos")]
static MAC_APP: std::sync::OnceLock<AppHandle> = std::sync::OnceLock::new();
#[cfg(target_os = "macos")]
static PANEL_HEIGHT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(430);

#[cfg(target_os = "macos")]
extern "C" {
    fn qb_macos_tray_init(icon_bytes: *const u8, icon_len: usize, on_click: extern "C" fn(), on_close: extern "C" fn());
    fn qb_macos_popover_is_shown() -> bool;
    fn qb_macos_popover_show(ns_win: *mut std::ffi::c_void, width: f64, height: f64);
    fn qb_macos_popover_resize(width: f64, height: f64);
    fn qb_macos_popover_close();
}

#[cfg(target_os = "macos")]
extern "C" fn on_mac_tray_click() {
    if let Some(app) = MAC_APP.get() {
        show_panel(app);
    }
}

#[cfg(target_os = "macos")]
extern "C" fn on_mac_popover_close() {
    if let Some(app) = MAC_APP.get() {
        dismiss_panel(app);
    }
}

/// Opens the quick panel. A panel that is still alive shows at once; a new one shows when its page is ready.
fn show_panel(app: &AppHandle) {
    use std::sync::atomic::Ordering::SeqCst;
    if PANEL_CLOSED.lock().unwrap().is_some_and(|t| t.elapsed() < std::time::Duration::from_millis(300)) { return; }
    if PANEL.pending.load(SeqCst) { return; }
    if PANEL_OPENED.lock().unwrap().is_some_and(|t| t.elapsed() < std::time::Duration::from_millis(250)) { return; }
    if let Some(p) = app.get_webview_window("panel") {
        if p.is_visible().unwrap_or(false) {
            dismiss_panel(app);
            return;
        }
    }
    *PANEL_OPENED.lock().unwrap() = Some(std::time::Instant::now());
    PANEL.gen.fetch_add(1, SeqCst);
    let fresh = app.get_webview_window("panel").is_none();
    let Some(p) = window(app, "panel") else { return };
    if fresh { PANEL.pending.store(true, SeqCst); } else { place_panel(&p); }
}

/// Where the user last clicked the tray icon, in screen coordinates. None: no click point is known.
static TRAY_AT: std::sync::Mutex<Option<(f64, f64)>> = std::sync::Mutex::new(None);

/// Keeps the tray click point. The panel opens in the screen corner nearest to it (issue #46).
pub fn tray_click(x: f64, y: f64) {
    // Some tray hosts send 0, 0 for every click: that is no point.
    let at = (x != 0.0 || y != 0.0).then_some((x, y));
    // The log shows what the tray host sent, for a panel in the wrong corner (report #232).
    session::log("NOTE", Vec::new(), Some(match at { Some((x, y)) => format!("TRAY CLICK: x={x} y={y}"), None => "TRAY CLICK: no position".into() }));
    *TRAY_AT.lock().unwrap() = at;
}

/// The panel's corner as (left, top) for App settings › Panel corner ([corner]). Automatic takes the half of the
/// screen with the tray click.
fn panel_corner(p: &WebviewWindow) -> (bool, bool) {
    let half = TRAY_AT.lock().unwrap().and_then(|(x, y)| corner_at(p, x, y));
    corner(load_settings()["panel_corner"].as_u64(), half)
}

/// The corner as (left, top). `setting`: 1 top left, 2 top right, 3 bottom left, 4 bottom right, else Automatic.
/// `half`: the screen half of the tray click, when the host sent a point.
/// With no point, Linux takes the top right. On Wayland only the bar knows where the icon is, and the hosts that send
/// `Activate(0, 0)` are the Quickshell bars (Noctalia, DankMaterialShell). Their bar is at the top by default
/// (report #232). KDE, GNOME and Waybar send the point. Windows always sends the point; its taskbar is at the bottom.
fn corner(setting: Option<u64>, half: Option<(bool, bool)>) -> (bool, bool) {
    match setting {
        Some(1) => (true, true),
        Some(2) => (false, true),
        Some(3) => (true, false),
        Some(4) => (false, false),
        _ => half.unwrap_or((false, cfg!(any(target_os = "linux", target_os = "macos")))),
    }
}

/// The SNI host sends the click in logical pixels, as GDK counts them.
#[cfg(target_os = "linux")]
fn corner_at(_p: &WebviewWindow, x: f64, y: f64) -> Option<(bool, bool)> {
    use gtk::gdk::prelude::MonitorExt;
    let g = gtk::gdk::Display::default()?.monitor_at_point(x as i32, y as i32)?.geometry();
    Some((x - (g.x() as f64) < g.width() as f64 / 2.0, y - (g.y() as f64) < g.height() as f64 / 2.0))
}

/// Windows sends the click in physical pixels.
#[cfg(not(target_os = "linux"))]
fn corner_at(p: &WebviewWindow, x: f64, y: f64) -> Option<(bool, bool)> {
    let m = p.available_monitors().ok()?.into_iter().find(|m| {
        let (mp, ms) = (m.position(), m.size());
        x >= mp.x as f64 && y >= mp.y as f64 && x < mp.x as f64 + ms.width as f64 && y < mp.y as f64 + ms.height as f64
    })?;
    let (mp, ms) = (m.position(), m.size());
    Some((x - (mp.x as f64) < ms.width as f64 / 2.0, y - (mp.y as f64) < ms.height as f64 / 2.0))
}

/// Pins a layer-shell window to a corner. The compositor keeps it clear of the taskbar, so the edge margin is 0.
/// `side`: the margin to the left or right edge, in px.
#[cfg(target_os = "linux")]
fn anchor_panel(gw: &gtk::ApplicationWindow, (left, top): (bool, bool), side: i32) {
    use gtk_layer_shell::{Edge, LayerShell};
    gw.set_anchor(Edge::Top, top); gw.set_anchor(Edge::Bottom, !top);
    gw.set_anchor(Edge::Left, left); gw.set_anchor(Edge::Right, !left);
    gw.set_layer_shell_margin(if top { Edge::Top } else { Edge::Bottom }, 0);
    gw.set_layer_shell_margin(if left { Edge::Left } else { Edge::Right }, side);
}

/// Puts the panel in a corner of the work area ([panel_corner]), clear of the taskbar, and shows it.
/// On macOS, shows it inside a native NSPopover anchored to the menubar icon.
fn place_panel(p: &WebviewWindow) {
    #[cfg(target_os = "macos")]
    {
        let h = PANEL_HEIGHT.load(std::sync::atomic::Ordering::SeqCst) as f64;
        let win = p.clone();
        let _ = p.run_on_main_thread(move || {
            if let Ok(ns) = win.ns_window() {
                unsafe { qb_macos_popover_show(ns, 350.0, h); }
            }
        });
        return;
    }
    #[cfg(not(target_os = "macos"))]
    {
        let (left, top) = panel_corner(p);
        #[cfg(target_os = "linux")]
        {
            use gtk_layer_shell::LayerShell;
            let win = p.clone();
            let _ = p.run_on_main_thread(move || {
                if let Ok(g) = win.gtk_window() { if g.is_layer_window() { anchor_panel(&g, (left, top), 12); } }
            });
        }
        if let (Ok(Some(m)), Ok(size)) = (p.current_monitor(), p.outer_size()) {
            let wa = m.work_area();
            let margin = (12.0 * m.scale_factor()) as i32;
            let x = if left { wa.position.x + margin } else { wa.position.x + wa.size.width as i32 - size.width as i32 - margin };
            let y = if top { wa.position.y + margin } else { wa.position.y + wa.size.height as i32 - size.height as i32 - margin };
            let _ = p.set_position(PhysicalPosition::new(x, y));
        }
        *PANEL_OPENED.lock().unwrap() = Some(std::time::Instant::now());
        let _ = p.show();
        let _ = p.set_focus();
    }
}

/// Hides a window. It stays alive for 45 s, so the next open is fast; then its web engine goes.
fn hide_later(app: &AppHandle, label: &'static str, slot: &'static Slot) {
    use std::sync::atomic::Ordering::SeqCst;
    let Some(w) = app.get_webview_window(label) else { return };
    #[cfg(target_os = "macos")]
    if label == "panel" {
        let _ = w.run_on_main_thread(move || unsafe {
            if qb_macos_popover_is_shown() { qb_macos_popover_close(); }
        });
    } else {
        let _ = w.hide();
    }
    #[cfg(not(target_os = "macos"))]
    let _ = w.hide();
    let gen = slot.gen.fetch_add(1, SeqCst) + 1;
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_secs(45));
        if slot.gen.load(SeqCst) != gen { return; }
        let h = app.clone();
        let _ = app.run_on_main_thread(move || {
            // Re-check on the main thread so a concurrent show() cannot have its newly opened window destroyed.
            // `destroy`, not `close`: `close` emits CloseRequested, and the main window's handler turns that back into a hide.
            if slot.gen.load(SeqCst) == gen {
                if let Some(w) = h.get_webview_window(label) {
                    #[cfg(target_os = "macos")]
                    if label == "panel" {
                        if !unsafe { qb_macos_popover_is_shown() } { let _ = w.destroy(); }
                        return;
                    }
                    let _ = w.destroy();
                }
            }
        });
    });
}

fn dismiss_panel(app: &AppHandle) {
    *PANEL_CLOSED.lock().unwrap() = Some(std::time::Instant::now());
    hide_later(app, "panel", &PANEL);
}

/// Opens the main window. A window that is still alive shows at once; a new one shows when its page is ready.
fn show_main(app: &AppHandle) {
    use std::sync::atomic::Ordering::SeqCst;
    MAIN.gen.fetch_add(1, SeqCst);
    let fresh = app.get_webview_window("main").is_none();
    let Some(w) = window(app, "main") else { return };
    if fresh { MAIN.pending.store(true, SeqCst); } else { let _ = w.show(); let _ = w.set_focus(); }
}

/// The main page has drawn: a new window shows now.
#[tauri::command]
fn main_ready(app: AppHandle) {
    if MAIN.pending.swap(false, std::sync::atomic::Ordering::SeqCst) {
        if let Some(w) = app.get_webview_window("main") { let _ = w.show(); let _ = w.set_focus(); }
    }
}

/// The panel's "Open QuickBuds" button.
/// `async`: it can build the main window, and on Windows that deadlocks WebView2 inside a synchronous command (a white, frozen window).
/// `run_on_main_thread`: GTK calls must run on the main thread on Linux.
#[tauri::command(async)]
fn open_main(app: AppHandle) {
    let h = app.clone();
    let _ = app.run_on_main_thread(move || {
        dismiss_panel(&h);
        show_main(&h);
    });
}

#[tauri::command]
fn quit(app: AppHandle) { app.exit(0); }

/// Counts the window size changes: a newer change stops an older animation.
static SIZE_GEN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// The main window has a fixed size the user cannot change. The pixel style asks for a larger one: its dot text is wide.
/// The window grows or shrinks over 250 ms (ease out), not in one jump.
#[tauri::command]
fn main_size(app: AppHandle, width: f64, height: f64) {
    use std::sync::atomic::Ordering;
    let Some(w) = app.get_webview_window("main") else { return };
    let gen = SIZE_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    std::thread::spawn(move || {
        let scale = w.scale_factor().unwrap_or(1.0);
        let (fw, fh) = w.inner_size().map(|s| (s.width as f64 / scale, s.height as f64 / scale)).unwrap_or((width, height));
        // A window that is not resizable ignores set_size on some systems: allow it while it animates.
        let _ = w.set_resizable(true);
        const STEPS: u32 = 16;
        for i in 1..=STEPS {
            if SIZE_GEN.load(Ordering::SeqCst) != gen { return; }
            let t = f64::from(i) / f64::from(STEPS);
            let e = 1.0 - (1.0 - t).powi(3);
            let _ = w.set_size(tauri::LogicalSize::new(fw + (width - fw) * e, fh + (height - fh) * e));
            std::thread::sleep(std::time::Duration::from_millis(16));
        }
        let _ = w.set_resizable(false);
    });
}

/// Sizes the panel to its content. The panel has no frame, so the user cannot resize it by hand.
#[tauri::command]
fn fit_panel(app: AppHandle, height: f64) {
    #[cfg(target_os = "macos")]
    {
        let h = height.max(100.0);
        PANEL_HEIGHT.store(h as u64, std::sync::atomic::Ordering::SeqCst);
        let Some(p) = app.get_webview_window("panel") else { return };
        if PANEL.pending.swap(false, std::sync::atomic::Ordering::SeqCst) {
            place_panel(&p);
        } else {
            let _ = p.run_on_main_thread(move || unsafe { qb_macos_popover_resize(350.0, h); });
        }
        return;
    }
    #[cfg(not(target_os = "macos"))]
    {
        let Some(p) = app.get_webview_window("panel") else { return };
        // Whole physical pixels, rounded up: a logical size that rounds down at 125 % or 150 % scale leaves the content 1 px too tall for the window.
        let scale = p.scale_factor().unwrap_or(1.0);
        let _ = p.set_size(tauri::PhysicalSize::new((350.0 * scale).round() as u32, (height * scale).ceil() as u32));
        // A layer-shell surface takes its size from the size request.
        #[cfg(target_os = "linux")]
        {
            use gtk::prelude::WidgetExt;
            let win = p.clone();
            let _ = p.run_on_main_thread(move || { if let Ok(g) = win.gtk_window() { g.set_size_request(350, height as i32); } });
        }
        if PANEL.pending.swap(false, std::sync::atomic::Ordering::SeqCst) || p.is_visible().unwrap_or(false) { place_panel(&p); }
    }
}

/// Windows: the page needs the WebView2 runtime (Windows 11 has it; an older Windows 10 may not).
/// Without it the app would not open and show nothing. This says what is missing and opens the download page.
#[cfg(windows)]
fn check_webview2() {
    let key = |hive: &str, path: &str| update::quiet("reg").args(["query", &format!("{hive}\\{path}"), "/v", "pv"]).output().is_ok_and(|o| o.status.success());
    let id = r"SOFTWARE\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}";
    let wow = r"SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}";
    if key("HKLM", wow) || key("HKLM", id) || key("HKCU", id) { return; }
    use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW, IDOK, MB_ICONERROR, MB_OKCANCEL};
    let wide = |s: &str| s.encode_utf16().chain(std::iter::once(0)).collect::<Vec<u16>>();
    let text = wide("QuickBuds needs the Microsoft WebView2 runtime. Choose OK to open the download page, then start QuickBuds again.");
    let title = wide("QuickBuds");
    let r = unsafe { MessageBoxW(std::ptr::null_mut(), text.as_ptr(), title.as_ptr(), MB_OKCANCEL | MB_ICONERROR) };
    if r == IDOK { update::open_url("https://developer.microsoft.com/microsoft-edge/webview2/#download"); }
    std::process::exit(1);
}

/// The first copy: each hello from a second start shows the main window.
fn serve_instance(app: AppHandle, l: instance::Listener) {
    instance::serve(l, move || {
        let h = app.clone();
        let _ = app.run_on_main_thread(move || show_main(&h));
    });
}

fn main() {
    let instance = instance::single_instance();
    crash::start();
    #[cfg(windows)]
    check_webview2();
    // Wayland finds the window icon through the application ID: the program name. `quickbuds.desktop` (install script, AppImage) names the icon.
    #[cfg(target_os = "linux")]
    gtk::glib::set_prgname(Some("quickbuds"));
    let app = tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![fit_panel, main_size, main_ready, open_main, quit, link::get_snapshot, link::get_log, link::copy_log, link::send, link::get_strings, app::get_settings, app::set_setting, app::reply_seen, app::set_panel_corner, app::set_language, app::reset_install_id, app::open_url, app::set_autostart, app::set_qs_card, app::fit_qs, popup::fit_popup, popup::close_popup, popup::popup_open, app::update_check, app::update_install, app::report_preview, app::report_send, app::test_preview, app::js_log, app::crash_pending, app::crash_send, support::support_due, support::support_off])
        .setup(move |app| {
            if let Some(l) = instance { serve_instance(app.handle().clone(), l); }
            hearing::init(app.handle());
            modeltest::init(app.handle());
            popup::init(app.handle());
            link::start(app.handle());
            // The ping counts once a day; a tray app runs for days, so it tries every hour. The answer can carry a reply.
            std::thread::spawn(|| loop { app::ping(); std::thread::sleep(std::time::Duration::from_secs(3600)); });
            let update_app = app.handle().clone();
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_secs(5));
                loop {
                    if load_settings()["update_auto"].as_bool().unwrap_or(true) {
                        let res = tauri::async_runtime::block_on(app::update_check());
                        if res["newer"].as_bool() == Some(true) {
                            let _ = update_app.emit("update-available", res);
                        }
                    }
                    std::thread::sleep(std::time::Duration::from_secs(6 * 3600));
                }
            });
            // macOS: no Dock icon (an accessory app); the app lives in the menu bar.
            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Accessory);

            // Windows: a left click opens the panel, a double click opens the app, a right click shows the menu. Linux has `tray.rs`. macOS uses native NSStatusItem + NSPopover.
            #[cfg(windows)]
            {
                use tauri::menu::{Menu, MenuItem};
                use tauri::tray::{MouseButton, MouseButtonState, TrayIconEvent};
                let menu = Menu::with_items(app, &[
                    &MenuItem::with_id(app, "quick", tr("tray_quick"), true, None::<&str>)?,
                    &MenuItem::with_id(app, "open", tr("tray_open"), true, None::<&str>)?,
                    &MenuItem::with_id(app, "quit", tr("tray_quit"), true, None::<&str>)?,
                ])?;
                tauri::tray::TrayIconBuilder::new()
                    .icon(tauri::image::Image::from_bytes(include_bytes!("../icons/tray.png")).expect("tray icon"))
                    .tooltip("QuickBuds")
                    .menu(&menu)
                    .show_menu_on_left_click(false)
                    .on_menu_event(|app, e| match e.id.as_ref() {
                        "quick" => show_panel(app),
                        "open" => open_main(app.clone()),
                        _ => quit(app.clone()),
                    })
                    .on_tray_icon_event(|tray, e| match e {
                        // The first click of a double click opens the panel; the second closes it again, then the app opens.
                        TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, position, .. } => {
                            tray_click(position.x, position.y);
                            show_panel(tray.app_handle());
                        }
                        TrayIconEvent::DoubleClick { button: MouseButton::Left, .. } => open_main(tray.app_handle().clone()),
                        _ => {}
                    })
                    .build(app)?;
            }
            #[cfg(target_os = "macos")]
            {
                let _ = MAC_APP.set(app.handle().clone());
                let icon = include_bytes!("../icons/tray.png");
                unsafe { qb_macos_tray_init(icon.as_ptr(), icon.len(), on_mac_tray_click, on_mac_popover_close); }
            }
            #[cfg(target_os = "linux")]
            tray::start(app.handle());
            // Windows 11: the card next to the Quick Settings flyout.
            #[cfg(windows)]
            qs_card::start(app.handle());

            // `--panel` opens the quick panel at start, for tests on a desktop without tray clicks.
            if std::env::args().any(|a| a == "--panel") { show_panel(app.handle()); } else if !std::env::args().any(|a| a == "--tray") || crash::has_pending() { show_main(app.handle()); }
            Ok(())
        })
        // The panel closes when the user clicks elsewhere: a closed window runs no web engine.
        // On macOS, NSPopoverBehaviorTransient handles click-outside dismissal natively.
        .on_window_event(|w, e| match (w.label(), e) {
            #[cfg(not(target_os = "macos"))]
            ("panel", WindowEvent::Focused(false)) => {
                if PANEL_OPENED.lock().unwrap().is_some_and(|t| t.elapsed() < std::time::Duration::from_millis(250)) { return; }
                dismiss_panel(w.app_handle());
            }
            // The close button hides the window; the tray keeps the app running.
            ("main", WindowEvent::CloseRequested { api, .. }) => { api.prevent_close(); hide_later(w.app_handle(), "main", &MAIN); }
            _ => {}
        })
        .build(tauri::generate_context!())
        .expect("build QuickBuds");
    app.run(|app, e| {
        match e {
            // Closing the last window leaves the app in the tray; the Quit item exits with a code.
            RunEvent::ExitRequested { code: None, api, .. } => api.prevent_exit(),
            #[cfg(target_os = "macos")]
            RunEvent::Reopen { has_visible_windows: false, .. } => show_main(app),
            _ => { let _ = app; }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::corner;

    #[test]
    fn the_setting_wins_over_the_click() {
        assert_eq!(corner(Some(1), Some((false, false))), (true, true));
        assert_eq!(corner(Some(4), Some((true, true))), (false, false));
    }

    #[test]
    fn automatic_takes_the_click_half() {
        assert_eq!(corner(Some(0), Some((true, false))), (true, false));
        assert_eq!(corner(None, Some((false, true))), (false, true));
    }

    #[test]
    fn no_point_opens_at_the_top_right_on_linux() {
        assert_eq!(corner(None, None), (false, cfg!(any(target_os = "linux", target_os = "macos"))));
        assert_eq!(corner(Some(0), None), (false, cfg!(any(target_os = "linux", target_os = "macos"))));
    }
}
