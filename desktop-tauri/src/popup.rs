//! The connect popup: a small card with the model name and the battery rings, shown when earbuds connect.
//! `session.rs` asks for it once per Bluetooth connect, when the link is ready and the buds have reported a battery
//! level (`request`). It stays off until the setting "Connect popup" is on, and it does not show over a main window
//! the user is looking at.
//!
//! The "popup" window has no focus (`focusable: false`): it never takes the keyboard from the app in front. It has
//! a 12 px transparent margin around the card, so the card sits 12 px from the screen edge, as the quick panel does.
//! It opens at the bottom centre of the work area, clear of the taskbar, as the phone's popup does.
//! The page (`ui/app.js`, view `popup`) draws the card, closes it after 4 s and sends the click.

use crate::Slot;
use std::sync::OnceLock;
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, WebviewWindow};

/// The card width plus the margin on both sides, in logical px (`tauri.conf.json`).
const WIDTH: f64 = 340.0;

static APP: OnceLock<AppHandle> = OnceLock::new();
/// `pending`: the next `fit_popup` shows the window. `gen`: a hidden window is destroyed 45 s later.
static POPUP: Slot = Slot::new();

pub fn init(app: &AppHandle) { let _ = APP.set(app.clone()); }

/// Shows the popup, if the setting is on and the user is not in the main window. Called from the link thread.
pub fn request() {
    let Some(app) = APP.get() else { return };
    if crate::load_settings()["connect_popup"].as_bool() != Some(true) { return; }
    let h = app.clone();
    let _ = app.run_on_main_thread(move || {
        let main_in_use = h.get_webview_window("main").is_some_and(|m| m.is_visible().unwrap_or(false) && m.is_focused().unwrap_or(false));
        crate::session::log("NOTE", Vec::new(), Some(format!("Popup: {}", if main_in_use { "not shown, the main window is in use" } else { "show" })));
        if !main_in_use { show(&h); }
    });
}

/// A new window loads its page, which then asks for its size. A window that is alive plays the page again.
fn show(app: &AppHandle) {
    use std::sync::atomic::Ordering::SeqCst;
    POPUP.gen.fetch_add(1, SeqCst);
    POPUP.pending.store(true, SeqCst);
    if app.get_webview_window("popup").is_some() {
        let _ = app.emit_to("popup", "popup-shown", ());
    } else if crate::window(app, "popup").is_none() {
        POPUP.pending.store(false, SeqCst);
        crate::session::log("NOTE", Vec::new(), Some("Popup: no window".into()));
    }
}

/// The page has drawn, or its content changed: sizes the window to it and puts it at the bottom centre. A window
/// that waits for its page shows now. Returns true when the card is at the top (never: it slides up from the bottom).
#[tauri::command]
pub fn fit_popup(app: AppHandle, height: f64, dpr: Option<f64>) -> bool {
    let Some(p) = app.get_webview_window("popup") else { return false };
    let scale = p.scale_factor().unwrap_or(1.0);
    // WebView2 applies browser/text-size zoom in devicePixelRatio even when monitor scale_factor() stays 1.0.
    let h_scale = dpr.filter(|d| d.is_finite() && *d > 0.0).unwrap_or(scale);
    let size = tauri::PhysicalSize::new((WIDTH * scale).round() as u32, (height * h_scale).ceil() as u32);
    let _ = p.set_size(size);
    let show_now = POPUP.pending.swap(false, std::sync::atomic::Ordering::SeqCst);
    // A layer-shell surface takes its size from the size request; anchor, size, and show in one main-thread closure so it never flashes at the old size/anchor.
    #[cfg(target_os = "linux")]
    {
        use gtk::prelude::WidgetExt;
        use gtk_layer_shell::{Edge, LayerShell};
        let win = p.clone();
        let _ = p.run_on_main_thread(move || {
            let is_layer = win.gtk_window().is_ok_and(|g| {
                g.set_size_request(WIDTH as i32, height.ceil() as i32);
                if g.is_layer_window() {
                    // Bottom only: the compositor centres the surface across.
                    for (e, on) in [(Edge::Top, false), (Edge::Bottom, true), (Edge::Left, false), (Edge::Right, false)] { g.set_anchor(e, on); }
                    g.set_layer_shell_margin(Edge::Bottom, 0);
                    true
                } else {
                    false
                }
            });
            if !is_layer { place_fallback(&win, size); }
            if show_now {
                if !is_layer { let _ = win.set_always_on_top(true); }
                let shown = win.show();
                crate::session::log("NOTE", Vec::new(), Some(format!("Popup: page drawn, height {height}, {}", if shown.is_ok() { "shown" } else { "show failed" })));
            }
        });
        false
    }
    #[cfg(not(target_os = "linux"))]
    {
        let top = place_fallback(&p, size);
        if show_now {
            // Over the app in front: the config's alwaysOnTop did not hold on Windows (the browser drew over the card).
            let _ = p.set_always_on_top(true);
            let shown = p.show();
            crate::session::log("NOTE", Vec::new(), Some(format!("Popup: page drawn, height {height}, {}", if shown.is_ok() { "shown" } else { "show failed" })));
        }
        top
    }
}

/// Puts the window at the bottom centre of the work area, clear of the taskbar, as the phone's popup sits at the
/// bottom centre of the screen. The card slides up from the bottom. [size]: the size just set; the window may not have
/// it yet (on Windows `outer_size` still gave the old one, and the grown window went behind the taskbar).
fn place_fallback(p: &WebviewWindow, size: tauri::PhysicalSize<u32>) -> bool {
    if let Some(m) = p.current_monitor().ok().flatten().or_else(|| p.primary_monitor().ok().flatten()) {
        let wa = m.work_area();
        let x = wa.position.x + (wa.size.width as i32 - size.width as i32) / 2;
        let y = wa.position.y + wa.size.height as i32 - size.height as i32;
        let _ = p.set_position(PhysicalPosition::new(x, y));
    }
    false
}

/// The page has faded out (or the 4 s are over): hides the window.
#[tauri::command]
pub fn close_popup(app: AppHandle) {
    let h = app.clone();
    let _ = app.run_on_main_thread(move || crate::hide_later(&h, "popup", &POPUP));
}

/// The user clicked the card: opens and focuses the main window, and closes the popup.
/// `async`: it can build the main window, and on Windows that deadlocks WebView2 inside a synchronous command.
#[tauri::command(async)]
pub fn popup_open(app: AppHandle) {
    let h = app.clone();
    let _ = app.run_on_main_thread(move || {
        crate::hide_later(&h, "popup", &POPUP);
        crate::show_main(&h);
    });
}
