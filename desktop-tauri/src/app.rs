//! The app's own commands: settings, App update, Feedback, the daily count and starting with the computer.

use crate::tr;
use crate::update::{self, Release};
use serde_json::{json, Value};
use std::sync::Mutex;
use tauri::{AppHandle, Emitter};

/// (locale tag, "" = system default), in the order of the language list in the UI.
pub const LANGUAGES: &[&str] = &[
    "", "en", "zh-CN", "zh-TW", "ja", "ko", "in", "ms", "cs", "de", "es", "fil", "fr", "it", "hu", "nl", "pl", "pt", "ro", "sv", "vi",
    "tr", "el", "ru", "uk", "hi", "bn", "th",
];

/// The settings the page may write, with the type each one holds.
const KEYS: &[&str] = &["anc_pick_first", "usage_ping", "clear_battery", "dev_tools_button", "update_auto", "update_beta", "connect_popup", "qs_native"];
/// `style`: the UI keeps the style itself; this copy is for the header of a report (`report.rs`).
const STR_KEYS: &[&str] = &["anc_on_connect", "style"];

/// The release the last update check found.
static FOUND: Mutex<Option<Release>> = Mutex::new(None);

/// Counts this install once a day: platform, version and the install ID (docs/PRIVACY.md).
pub fn ping() {
    let st = crate::load_settings();
    if st["usage_ping"].as_bool() == Some(false) { return; }
    let today = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() / 86_400).unwrap_or(0);
    if st["usage_ping_day"].as_u64() == Some(today) { return; }
    let body = json!({
        "platform": if cfg!(windows) { "Windows" } else if cfg!(target_os = "macos") { "macOS" } else { "Linux" },
        "version": env!("CARGO_PKG_VERSION"),
        "id": crate::report::app_id(),
        // The id of the last reply stored: the Worker marks it seen only now (0 = none), as on Android.
        "ack": st["reply_id"].as_u64().unwrap_or(0),
    });
    let (code, text) = crate::report::post_to("ping", &body.to_string());
    if code != 200 { return; }
    crate::save_setting("usage_ping_day", today.into());
    // A reply of the developer to a report of this install: keep one until the user sees it.
    let Ok(v) = serde_json::from_str::<Value>(&text) else { return };
    let (rt, rid) = (v["reply"]["text"].as_str().unwrap_or(""), v["reply"]["id"].as_u64().unwrap_or(0));
    if !rt.trim().is_empty() && rid > 0 && st["reply_id"].as_u64() != Some(rid) && st["reply_text"].as_str().is_none() {
        crate::save_setting("reply_id", rid.into());
        crate::save_setting("reply_text", rt.into());
    }
}

/// The reply was shown: forget its text. The id stays, and the next count sends it as `ack`.
#[tauri::command]
pub fn reply_seen() {
    crate::save_setting("reply_text", Value::Null);
}

#[tauri::command]
pub fn get_settings() -> Value {
    let st = crate::load_settings();
    let flag = |k: &str, d: bool| st[k].as_bool().unwrap_or(d);
    let lang = st["language"].as_str().unwrap_or("");
    json!({
        "version": env!("CARGO_PKG_VERSION"),
        "language": LANGUAGES.iter().position(|l| *l == lang).unwrap_or(0),
        "usage_ping": flag("usage_ping", true),
        "clear_battery": flag("clear_battery", false),
        "anc_pick_first": flag("anc_pick_first", false),
        "connect_popup": flag("connect_popup", false),
        "dev_tools_button": flag("dev_tools_button", false),
        "update_auto": flag("update_auto", true),
        "update_beta": flag("update_beta", update::is_beta(env!("CARGO_PKG_VERSION"))),
        "anc_on_connect": st["anc_on_connect"].as_str().unwrap_or(""),
        "panel_corner": st["panel_corner"].as_u64().filter(|&c| c <= 4).unwrap_or(0),
        "panel_offset": st["panel_offset"].as_u64().map(|o| o.min(120)).unwrap_or(12),
        "popup_position": st["popup_position"].as_u64().filter(|&p| p <= 5).unwrap_or(0),
        "popup_offset": st["popup_offset"].as_u64().map(|o| o.min(120)).unwrap_or(0),
        "autostart": autostart_on(),
        "qs_supported": qs_supported(),
        "qs_card": qs_supported() && flag("qs_card", false),
        // The card's look: Windows 11 (the flyout's cards and tiles) or the app's own.
        "qs_native": flag("qs_native", true),
        "reply": st["reply_text"].as_str(),
        "canInstall": update::can_install(),
    })
}

#[tauri::command]
pub fn set_setting(key: String, value: Value) {
    if (KEYS.contains(&key.as_str()) && value.is_boolean())
        || (STR_KEYS.contains(&key.as_str()) && value.is_string())
    {
        crate::save_setting(&key, value);
    }
}

/// App settings › Panel corner: 0 automatic, 1 top left, 2 top right, 3 bottom left, 4 bottom right.
#[tauri::command]
pub fn set_panel_corner(index: u64) {
    if index <= 4 { crate::save_setting("panel_corner", index.into()); }
}

/// App settings › Panel edge offset (logical px, 0..=120).
#[tauri::command]
pub fn set_panel_offset(offset: u64) {
    crate::save_setting("panel_offset", offset.min(120).into());
}

/// App settings › Popup position: 0 bottom centre, 1 top left, 2 top centre, 3 top right, 4 bottom left, 5 bottom right.
#[tauri::command]
pub fn set_popup_position(index: u64) {
    if index <= 5 { crate::save_setting("popup_position", index.into()); }
}

/// App settings › Popup edge offset (logical px, 0..=120).
#[tauri::command]
pub fn set_popup_offset(offset: u64) {
    crate::save_setting("popup_offset", offset.min(120).into());
}

/// App settings › Preview connection popup.
/// `async`: building a window on Windows inside a synchronous command deadlocks WebView2.
#[tauri::command(async)]
pub fn preview_popup() {
    crate::popup::preview();
}

/// App settings › Preview tray panel.
/// `async`: building a window on Windows inside a synchronous command deadlocks WebView2.
#[tauri::command(async)]
pub fn preview_panel(app: tauri::AppHandle) {
    let h = app.clone();
    let _ = app.run_on_main_thread(move || crate::preview_panel_window(&h));
}

/// Windows 11 has the Quick Settings flyout for the card (`qs_card.rs`).
fn qs_supported() -> bool {
    #[cfg(windows)]
    { crate::qs_card::supported() }
    #[cfg(not(windows))]
    { false }
}

/// App settings › Show above Quick Settings (Windows 11 only).
/// `async`: it can build a window, and on Windows that deadlocks WebView2 inside a synchronous command.
#[tauri::command(async)]
pub fn set_qs_card(app: AppHandle, on: bool) {
    #[cfg(windows)]
    crate::qs_card::set(&app, on);
    #[cfg(not(windows))]
    let _ = (app, on);
}

/// The Quick Settings card page has drawn or changed its height, in CSS px.
#[tauri::command]
pub fn fit_qs(height: f64, dpr: Option<f64>) {
    #[cfg(windows)]
    crate::qs_card::fit(height, dpr);
    #[cfg(not(windows))]
    let _ = (height, dpr);
}

/// Saves the language and tells every window to load its strings again.
#[tauri::command]
pub fn set_language(app: AppHandle, index: usize) {
    let Some(tag) = LANGUAGES.get(index) else { return };
    crate::save_setting("language", (*tag).into());
    crate::reset_translations();
    let _ = app.emit("reload", ());
}

/// A new random install ID: the next count is a new install.
#[tauri::command]
pub fn reset_install_id() {
    crate::save_setting("app_id", Value::Null);
    crate::save_setting("usage_ping_day", Value::Null);
    crate::save_setting("reply_id", Value::Null);
    crate::save_setting("reply_text", Value::Null);
}

#[tauri::command]
pub fn open_url(url: String) {
    if url.starts_with("https://") { update::open_url(&url); }
}

// ---- starting with the computer ----

#[cfg(target_os = "linux")]
fn autostart_file() -> Option<std::path::PathBuf> {
    let dir = std::env::var_os("XDG_CONFIG_HOME").map(std::path::PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".config")))?;
    Some(dir.join("autostart").join("quickbuds.desktop"))
}

#[cfg(target_os = "macos")]
fn autostart_file() -> Option<std::path::PathBuf> {
    std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join("Library/LaunchAgents/app.quickbuds.desktop.plist"))
}

fn autostart_on() -> bool {
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    { autostart_file().is_some_and(|f| f.exists()) }
    #[cfg(windows)]
    { update::quiet("reg").args(["query", r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run", "/v", "QuickBuds"]).output().is_ok_and(|o| o.status.success()) }
}

/// Starts QuickBuds in the tray when the user signs in. Windows: the Run key (untested on a real PC).
#[tauri::command]
pub fn set_autostart(on: bool) {
    let Ok(exe) = std::env::current_exe() else { return };
    // An AppImage runs from its own file, not from the unpacked binary.
    let exe = std::env::var_os("APPIMAGE").map(std::path::PathBuf::from).unwrap_or(exe);
    #[cfg(target_os = "linux")]
    if let Some(f) = autostart_file() {
        if on {
            if let Some(d) = f.parent() { let _ = std::fs::create_dir_all(d); }
            let _ = std::fs::write(&f, format!("[Desktop Entry]\nType=Application\nName=QuickBuds\nExec=\"{}\" --tray\nTerminal=false\n", exe.display()));
        } else {
            let _ = std::fs::remove_file(f);
        }
    }
    #[cfg(target_os = "macos")]
    if let Some(f) = autostart_file() {
        if on {
            if let Some(d) = f.parent() { let _ = std::fs::create_dir_all(d); }
            let escaped = exe.display().to_string().replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
            let plist = format!(
                "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
                <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
                <plist version=\"1.0\">\n<dict>\n\
                \t<key>Label</key>\n\t<string>app.quickbuds.desktop</string>\n\
                \t<key>ProgramArguments</key>\n\t<array>\n\t\t<string>{escaped}</string>\n\t\t<string>--tray</string>\n\t</array>\n\
                \t<key>RunAtLoad</key>\n\t<true/>\n\
                </dict>\n</plist>\n"
            );
            let _ = std::fs::write(&f, plist);
        } else {
            let _ = std::fs::remove_file(f);
        }
    }
    #[cfg(windows)]
    {
        let key = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
        if on {
            let _ = update::quiet("reg").args(["add", key, "/v", "QuickBuds", "/t", "REG_SZ", "/d", &format!("\"{}\" --tray", exe.display()), "/f"]).output();
        } else {
            let _ = update::quiet("reg").args(["delete", key, "/v", "QuickBuds", "/f"]).output();
        }
    }
}

// ---- App update ----

/// Looks for a newer release. Answer: { latest, newer, error }. With the beta channel off, a beta build also gets
/// the latest stable release, so the user goes back to stable at once.
#[tauri::command]
pub async fn update_check() -> Value {
    // A test of the update page: `QB_FAKE_UPDATE=1` offers a newer version and "downloads" it. Nothing is installed.
    if std::env::var_os("QB_FAKE_UPDATE").is_some() {
        *FOUND.lock().unwrap() = Some(Release { version: "99.0.0".into(), url: String::new(), sums: None, notes: "## Fake update\n- A test of the update page.\n- Nothing is installed.".into() });
        return json!({ "latest": "99.0.0", "newer": true, "notes": "## Fake update\n- A test of the update page.\n- Nothing is installed." });
    }
    update::clean_up();
    // Until the user sets the channel, a beta build is on it, so it finds the next beta.
    let beta = crate::load_settings()["update_beta"].as_bool().unwrap_or(update::is_beta(env!("CARGO_PKG_VERSION")));
    match update::latest(beta) {
        Ok(r) => {
            let local = env!("CARGO_PKG_VERSION");
            let newer = update::newer(&r.version, local) || (!beta && update::is_beta(local) && r.version != local);
            let v = json!({ "latest": r.version, "newer": newer, "notes": r.notes });
            *FOUND.lock().unwrap() = newer.then_some(r);
            v
        }
        Err(e) => json!({ "error": e }),
    }
}

/// Downloads the release, checks its SHA256SUMS, replaces the program and quits so the new one runs alone.
/// Where the program cannot replace itself, it opens the release page.
#[tauri::command]
pub async fn update_install(app: AppHandle) -> Value {
    let Some(r) = FOUND.lock().unwrap().take() else { return json!({ "error": "no release" }) };
    if std::env::var_os("QB_FAKE_UPDATE").is_some() {
        for i in 0..=50u64 { let _ = app.emit("update_progress", json!({ "done": i, "total": 50 })); tokio_sleep(80).await; }
        *FOUND.lock().unwrap() = Some(r);
        return json!({ "error": "fake update: nothing was installed" });
    }
    if !update::can_install() { update::open_page(); *FOUND.lock().unwrap() = Some(r); return json!({ "page": true }); }
    let a2 = app.clone();
    let sent = move |done: u64, total: u64| { let _ = a2.emit("update_progress", json!({ "done": done, "total": total })); };
    match tauri::async_runtime::spawn_blocking(move || { let res = update::install(&r, &sent); (res, r) }).await {
        Ok((Ok(()), _)) => { app.exit(0); json!({}) }
        // macOS can refuse the swap: the page still has the DMG.
        Ok((Err(e), r)) => { if cfg!(target_os = "macos") { update::open_page(); } *FOUND.lock().unwrap() = Some(r); json!({ "error": e }) }
        Err(e) => json!({ "error": e.to_string() }),
    }
}

async fn tokio_sleep(ms: u64) { let _ = tauri::async_runtime::spawn_blocking(move || std::thread::sleep(std::time::Duration::from_millis(ms))).await; }

// ---- Feedback ----

/// The form of the Feedback page checked and made into a report: the draft, or the note to show.
fn draft(snap: &crate::session::Snapshot, form: &Value) -> Result<crate::report::Draft, String> {
    let model = form["model"].as_str().unwrap_or("").trim().to_string();
    let description = form["description"].as_str().unwrap_or("").trim().to_string();
    let categories = form["categories"].as_array().into_iter().flatten().filter_map(|i| i.as_u64())
        .filter_map(|i| crate::report::CATEGORIES.get(i as usize).copied()).collect();
    if !crate::report::known(&model) {
        return Err(format!("{}\n{}: {}#supported-earbuds", tr("problem_unsupported"), tr("problem_supported_list"),
            update::PAGE.trim_end_matches("/releases/latest")));
    }
    if description.is_empty() { return Err(tr("problem_description_hint")); }
    let with_log = form["log"].as_bool().unwrap_or(true);
    let log = with_log.then(|| crate::report::log_text(snap));
    Ok(crate::report::Draft { model, categories, description, log, crash: false })
}

/// What the report would send: { text } or { note }.
#[tauri::command]
pub fn report_preview(link: tauri::State<crate::link::Link>, form: Value) -> Value {
    match draft(&link.snapshot(), &form) { Ok(d) => json!({ "text": crate::report::preview(&d) }), Err(note) => json!({ "note": note }) }
}

/// Sends the report. Answer: { ok } or { note }.
#[tauri::command]
pub async fn report_send(link: tauri::State<'_, crate::link::Link>, form: Value) -> Result<Value, ()> {
    let d = match draft(&link.snapshot(), &form) { Ok(d) => d, Err(note) => return Ok(json!({ "note": note })) };
    let (ok, message) = crate::report::send(d);
    Ok(if ok { json!({ "ok": true }) } else { json!({ "note": message.unwrap_or_else(|| tr("problem_failed")) }) })
}

/// The last run's crash, once: { text, path }, or null.
#[tauri::command]
pub fn crash_pending() -> Value {
    crate::crash::take_pending().map_or(Value::Null, |(text, path)| json!({ "text": text, "path": path }))
}

/// Sends the crash record [text]. Answer: { ok } or { note }.
#[tauri::command]
pub async fn crash_send(text: String) -> Result<Value, ()> {
    let (ok, message) = tauri::async_runtime::spawn_blocking(move || {
        let log = Some(crate::crash::with_system_report(text));
        crate::report::send(crate::report::Draft { model: String::new(), categories: vec!["Other"], description: "App crash".into(), log, crash: true })
    }).await.unwrap_or((false, None));
    Ok(if ok { json!({ "ok": true }) } else { json!({ "note": message.unwrap_or_else(|| tr("problem_failed")) }) })
}

/// What the test would send: { text }, or {} before the test ran.
#[tauri::command]
pub fn test_preview(link: tauri::State<crate::link::Link>) -> Value {
    match crate::modeltest::preview(&link.snapshot()) { Some(t) => json!({ "text": t }), None => json!({}) }
}

/// A script error of the page, printed under `QB_DEBUG=1`.
#[tauri::command]
pub fn js_log(msg: String) { if std::env::var_os("QB_DEBUG").is_some() { eprintln!("js: {msg}"); } }
