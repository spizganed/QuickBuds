//! Windows 11: the Quick Settings card. The "qs" window shows the QuickBuds controls next to the Quick Settings
//! flyout (Win+A). It sits on the side of the flyout away from the taskbar, with the same x and width.
//! It follows the flyout when the flyout moves or changes height, and it hides when the flyout closes.
//! Windows 10 has no such flyout: below build 22000 this module does nothing.
//!
//! The flyout title is localized, so the card finds the flyout by window class and process image:
//! - 24H2 and later: class `ControlCenterWindow` in ShellHost.exe. Sources: windhawk-mods PR #6229
//!   (Taskbar Flyout Anchor, `IsQuickSettingsWindow`), windhawk-mods issue #909, vercel-labs/agent-desktop issue #644.
//!   One report sees this class in explorer.exe (windhawk-mods issue #7452), so explorer.exe is accepted too.
//! - Before 24H2: a `Windows.UI.Core.CoreWindow` of ShellExperienceHost.exe on the thread with the description
//!   "QuickActions". The Notification Center has the same class on the thread "ActionCenter".
//!   Sources: the reviews of windhawk-mods PR #6229 and PR #6481 (the check of the Shell Flyout Positions mod).
//!
//! On 26H2 (build 26300) ControlCenterWindow is a window as tall as the work area, shown and hidden, never destroyed.
//! Its window region is the panel plus a margin: 12 px at the sides and bottom, 8 px at the top (measured at 100 %).
//! The card takes the panel from the region ([flyout_rect]); the window rectangle put it above the screen.
//! ShellHost moves the flyout with SetWindowPos (PR #6229), so EVENT_OBJECT_LOCATIONCHANGE follows it.
//! A CoreWindow opens by uncloak, so the cloak events count as show and hide.
//!
//! The card window has WS_EX_NOACTIVATE (`focusable: false` in tauri.conf.json) and shows with SWP_NOACTIVATE.
//! A click on the card does not take the focus, so the flyout stays open and the click goes through.
//! If the flyout closes all the same, the card stays until the mouse button is up, so the click completes.

use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, AtomicU64, Ordering::SeqCst};
use std::sync::OnceLock;
use tauri::{AppHandle, Emitter};
use windows_sys::Win32::Foundation::{CloseHandle, LocalFree, HWND, POINT, RECT};
use windows_sys::Win32::Graphics::Dwm::{
    DwmExtendFrameIntoClientArea, DwmGetWindowAttribute, DwmSetWindowAttribute, DWMSBT_TRANSIENTWINDOW, DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS,
    DWMWA_SYSTEMBACKDROP_TYPE, DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
};
use windows_sys::Win32::UI::Controls::MARGINS;
use windows_sys::Win32::Graphics::Gdi::{CreateRectRgn, DeleteObject, GetRgnBox, GetWindowRgn, GetMonitorInfoW, MonitorFromPoint, MONITOR_DEFAULTTOPRIMARY, SIMPLEREGION, COMPLEXREGION, MonitorFromRect, MONITORINFO, MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTONULL};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_BINARY, RRF_RT_REG_DWORD, RRF_RT_REG_SZ};
use windows_sys::Win32::System::Threading::{GetCurrentThreadId, GetThreadDescription, OpenProcess, OpenThread, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION, THREAD_QUERY_LIMITED_INFORMATION};
use windows_sys::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK};
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_ESCAPE, VK_LBUTTON, VK_LWIN, VK_RWIN};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, GetClassNameW, GetCursorPos, GetMessageW, GetWindowRect, GetWindowThreadProcessId, IsIconic, IsWindowVisible,
    PostThreadMessageW, SetWindowPos, CHILDID_SELF, EVENT_OBJECT_CLOAKED, EVENT_OBJECT_HIDE, EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_SHOW,
    EVENT_OBJECT_UNCLOAKED, HWND_TOPMOST, MSG, OBJID_WINDOW, SWP_ASYNCWINDOWPOS, SWP_HIDEWINDOW, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    SWP_NOZORDER, SWP_SHOWWINDOW, WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS, WM_QUIT,
    CallNextHookEx, FindWindowW, SendMessageW, SetWindowsHookExW, SystemParametersInfoW, UnhookWindowsHookEx, HHOOK, KBDLLHOOKSTRUCT, MSLLHOOKSTRUCT,
    SPI_GETCLIENTAREAANIMATION, WH_KEYBOARD_LL, WH_MOUSE_LL, WM_APP, WM_KEYDOWN, WM_LBUTTONDOWN, WM_MBUTTONDOWN, WM_NCACTIVATE, WM_RBUTTONDOWN,
    WM_SYSKEYDOWN,
};
use std::sync::Mutex;

/// The space between the card and the flyout, in logical px. The flyout keeps the same space to the taskbar.
const GAP: f64 = 12.0;

static APP: OnceLock<AppHandle> = OnceLock::new();
/// The card window (HWND as isize). 0: no card window.
static CARD: AtomicIsize = AtomicIsize::new(0);
/// The last window found to be the flyout. Each flyout check is then one compare.
static FLYOUT: AtomicIsize = AtomicIsize::new(0);
/// The card content height in CSS px, from the page (`fit_qs`). 0: the page has not drawn yet.
static HEIGHT: AtomicU32 = AtomicU32::new(0);
static SHOWN: AtomicBool = AtomicBool::new(false);
/// Counts the shows and hides: a newer one stops a hide that waits for the mouse button.
static GEN: AtomicU64 = AtomicU64::new(0);
/// The thread of the event hooks. 0: the hooks are off.
static HOOKS: AtomicU32 = AtomicU32::new(0);
/// Where the card window goes (with its invisible frame) and the work area's top and bottom: `place` sets it, the slide
/// reads it on each frame.
static TARGET: Mutex<Option<(RECT, i32, i32)>> = Mutex::new(None);
/// The slide that runs: 0 none, 1 in, 2 out. While one runs, `place` only moves TARGET.
static MOTION: AtomicU32 = AtomicU32::new(0);
/// The card window's backdrop: 0 not set, 1 dark, 2 light ([acrylic]).
static BACKDROP: AtomicU32 = AtomicU32::new(0);
/// Counts the slides: a newer one stops an older one.
static SLIDE: AtomicU64 = AtomicU64::new(0);
/// Thread messages to the hook thread: the input hooks on (while the card shows) and off.
const INPUT_ON: u32 = WM_APP + 1;
const INPUT_OFF: u32 = WM_APP + 2;

/// The card is not yet seen above the flyout on a real PC. `true` brings the setting back.
const CARD_WORKS: bool = true;

/// Windows 11 (build 22000 or later). The build number comes from the registry: GetVersionEx reports
/// Windows 8 to an app without a compatibility manifest.
pub fn supported() -> bool {
    if !CARD_WORKS { return false; }
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let key = wide(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion");
        let name = wide("CurrentBuildNumber");
        let mut buf = [0u16; 32];
        let mut size = (buf.len() * 2) as u32;
        // SAFETY: the buffer and its size in bytes are valid for the call.
        let r = unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, key.as_ptr(), name.as_ptr(), RRF_RT_REG_SZ, std::ptr::null_mut(), buf.as_mut_ptr().cast(), &mut size) };
        r == 0 && text(&buf).parse::<u32>().is_ok_and(|b| b >= 22000)
    })
}

/// The setting "Show above Quick Settings". Off by default.
pub fn enabled() -> bool { supported() && crate::load_settings()["qs_card"].as_bool().unwrap_or(false) }

/// At app start: builds the card and starts the hooks when the setting is on.
pub fn start(app: &AppHandle) {
    let _ = APP.set(app.clone());
    crate::session::log("NOTE", Vec::new(), Some(format!("QS card: supported {}, on {}", supported(), enabled())));
    if enabled() { turn_on(app); }
}

/// App settings › Show above Quick Settings (`app::set_qs_card`).
pub fn set(app: &AppHandle, on: bool) {
    if !supported() { return; }
    crate::save_setting("qs_card", on.into());
    if on { turn_on(app); } else { turn_off(app); }
}

/// The page has drawn or changed its height (`app::fit_qs`). A shown card takes the new height at once.
pub fn fit(height: f64) {
    HEIGHT.store(height.ceil().max(0.0) as u32, SeqCst);
    // The page has drawn, so DWM has the backdrop by now: the active hint sent at creation came before it.
    let card = CARD.load(SeqCst) as HWND;
    if !card.is_null() { acrylic(card, shell_light()); }
    let f = FLYOUT.load(SeqCst);
    if f != 0 { update(f as HWND); }
}

fn turn_on(app: &AppHandle) {
    let h = app.clone();
    // A window is built on the main thread.
    let _ = app.run_on_main_thread(move || {
        let Some(w) = crate::window(&h, "qs") else { crate::session::log("NOTE", Vec::new(), Some("QS card: no card window".into())); return };
        let Ok(hwnd) = w.hwnd() else { crate::session::log("NOTE", Vec::new(), Some("QS card: no card HWND".into())); return };
        let hwnd = hwnd.0 as HWND;
        // The 8 px round corners of the Windows 11 flyouts. DWM clips the Acrylic backdrop to them.
        let pref = DWMWCP_ROUND;
        // SAFETY: a valid window and a 4-byte value of the attribute's type.
        unsafe { DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE as u32, (&pref as *const i32).cast(), 4) };
        CARD.store(hwnd as isize, SeqCst);
        // Shown from the start, behind the taskbar (below the primary work area): WebView2 draws nothing for about
        // 200 ms after its window shows, and the first open would slide an empty card. [hide_now] parks it there after.
        // SAFETY: a valid window and out pointers.
        unsafe {
            let mut mi: MONITORINFO = std::mem::zeroed();
            mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
            GetMonitorInfoW(MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY), &mut mi);
            SetWindowPos(hwnd, below_taskbar(), mi.rcWork.left, mi.rcWork.bottom + 32, 0, 0, SWP_NOACTIVATE | SWP_NOSIZE | SWP_SHOWWINDOW);
        }
        // The backdrop too: set on the first open, its first frame was the flat fallback.
        acrylic(hwnd, shell_light());
    });
    if HOOKS.load(SeqCst) == 0 { std::thread::spawn(run_hooks); }
}

fn turn_off(app: &AppHandle) {
    let tid = HOOKS.swap(0, SeqCst);
    // SAFETY: WM_QUIT ends the message loop of the hook thread.
    if tid != 0 { unsafe { PostThreadMessageW(tid, WM_QUIT, 0, 0) }; }
    hide_now();
    CARD.store(0, SeqCst);
    HEIGHT.store(0, SeqCst);
    BACKDROP.store(0, SeqCst);
    // `destroy`: the card's web engine stops while the setting is off.
    let h = app.clone();
    let _ = app.run_on_main_thread(move || { if let Some(w) = tauri::Manager::get_webview_window(&h, "qs") { let _ = w.destroy(); } });
}

/// The hook thread. Out-of-context hooks call back on this thread through its message loop.
fn run_hooks() {
    let flags = WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS;
    // SAFETY: the callback is a valid `extern "system"` function; the hooks end on this thread.
    unsafe {
        let hooks: [HWINEVENTHOOK; 3] = [
            SetWinEventHook(EVENT_OBJECT_SHOW, EVENT_OBJECT_HIDE, std::ptr::null_mut(), Some(on_event), 0, 0, flags),
            SetWinEventHook(EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_LOCATIONCHANGE, std::ptr::null_mut(), Some(on_event), 0, 0, flags),
            SetWinEventHook(EVENT_OBJECT_CLOAKED, EVENT_OBJECT_UNCLOAKED, std::ptr::null_mut(), Some(on_event), 0, 0, flags),
        ];
        // The message queue exists now (SetWinEventHook makes it), so WM_QUIT from `turn_off` arrives.
        HOOKS.store(GetCurrentThreadId(), SeqCst);
        let mut msg: MSG = std::mem::zeroed();
        let mut input: Vec<HHOOK> = Vec::new();
        let off = |input: &mut Vec<HHOOK>| for h in input.drain(..) { UnhookWindowsHookEx(h); };
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            match msg.message {
                INPUT_ON if input.is_empty() => {
                    let me = GetModuleHandleW(std::ptr::null());
                    input = [SetWindowsHookExW(WH_KEYBOARD_LL, Some(on_key), me, 0), SetWindowsHookExW(WH_MOUSE_LL, Some(on_mouse), me, 0)]
                        .into_iter().filter(|h| !h.is_null()).collect();
                }
                INPUT_OFF => off(&mut input),
                _ => { DispatchMessageW(&msg); }
            }
        }
        off(&mut input);
        for h in hooks { if !h.is_null() { UnhookWinEvent(h); } }
    }
}

unsafe extern "system" fn on_event(_: HWINEVENTHOOK, _event: u32, hwnd: HWND, obj: i32, child: i32, _: u32, _: u32) {
    // Only events of whole windows. The cursor and the caret send many location events of their own.
    if hwnd.is_null() || obj != OBJID_WINDOW || child != CHILDID_SELF as i32 { return; }
    if hwnd as isize != FLYOUT.load(SeqCst) {
        if !is_flyout(hwnd) { return; }
        FLYOUT.store(hwnd as isize, SeqCst);
        crate::session::log("NOTE", Vec::new(), Some(format!("QS card: flyout window found ({})", window_name(hwnd))));
    }
    update(hwnd);
}

/// The Quick Settings flyout of this Windows build (the sources are at the top of this file).
fn is_flyout(hwnd: HWND) -> bool {
    let mut cls = [0u16; 64];
    // SAFETY: the buffer length is given in characters.
    let n = unsafe { GetClassNameW(hwnd, cls.as_mut_ptr(), cls.len() as i32) };
    let cls = String::from_utf16_lossy(&cls[..n.max(0) as usize]);
    let core = match cls.as_str() { "ControlCenterWindow" => false, "Windows.UI.Core.CoreWindow" => true, _ => return false };
    let mut pid = 0;
    // SAFETY: a valid out pointer.
    let tid = unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
    let exe = process_name(pid).to_ascii_lowercase();
    let ok = if core { exe == "shellexperiencehost.exe" && thread_name(tid) == "QuickActions" } else { exe == "shellhost.exe" || exe == "explorer.exe" };
    // A window of a flyout class that fails the check: one log line for each window, so a new Windows build shows.
    static REJECTED: AtomicIsize = AtomicIsize::new(0);
    let shell = matches!(exe.as_str(), "shellexperiencehost.exe" | "shellhost.exe" | "explorer.exe");
    if !ok && shell && REJECTED.swap(hwnd as isize, SeqCst) != hwnd as isize {
        crate::session::log("NOTE", Vec::new(), Some(format!("QS card: not the flyout ({})", window_name(hwnd))));
    }
    ok
}

/// A window's class, process and thread description, for the log.
fn window_name(hwnd: HWND) -> String {
    let mut cls = [0u16; 64];
    let mut pid = 0;
    // SAFETY: the buffer length is given in characters; a valid out pointer.
    let tid = unsafe { GetClassNameW(hwnd, cls.as_mut_ptr(), cls.len() as i32); GetWindowThreadProcessId(hwnd, &mut pid) };
    format!("{} in {}, thread \"{}\"", text(&cls), process_name(pid), thread_name(tid))
}

/// The file name of a process image, "" when Windows refuses the query.
fn process_name(pid: u32) -> String {
    // SAFETY: the handle is checked and closed; the buffer size is given in characters.
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() { return String::new(); }
        let mut buf = [0u16; 260];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(h, 0, buf.as_mut_ptr(), &mut len) != 0;
        CloseHandle(h);
        if !ok { return String::new(); }
        let path = String::from_utf16_lossy(&buf[..len as usize]);
        path.rsplit('\\').next().unwrap_or("").to_string()
    }
}

/// The description of a thread (SetThreadDescription), "" when there is none.
fn thread_name(tid: u32) -> String {
    // SAFETY: the handle is checked and closed; Windows allocates the text and LocalFree releases it.
    unsafe {
        let h = OpenThread(THREAD_QUERY_LIMITED_INFORMATION, 0, tid);
        if h.is_null() { return String::new(); }
        let mut p: *mut u16 = std::ptr::null_mut();
        let mut out = String::new();
        if GetThreadDescription(h, &mut p) >= 0 && !p.is_null() {
            let len = (0..).take_while(|&i| *p.add(i) != 0).count();
            out = String::from_utf16_lossy(std::slice::from_raw_parts(p, len));
            LocalFree(p.cast());
        }
        CloseHandle(h);
        out
    }
}

/// The flyout's panel on the screen without its shadow, in physical px. None: the flyout is closed.
fn flyout_rect(hwnd: HWND) -> Option<RECT> {
    // SAFETY: valid out pointers of the sizes given.
    unsafe {
        if IsWindowVisible(hwnd) == 0 || IsIconic(hwnd) != 0 { return None; }
        let mut cloaked = 0u32;
        if DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED as u32, (&mut cloaked as *mut u32).cast(), 4) >= 0 && cloaked != 0 { return None; }
        let mut r: RECT = std::mem::zeroed();
        if DwmGetWindowAttribute(hwnd, DWMWA_EXTENDED_FRAME_BOUNDS as u32, (&mut r as *mut RECT).cast(), std::mem::size_of::<RECT>() as u32) < 0 {
            GetWindowRect(hwnd, &mut r);
        }
        if let Some(panel) = region_panel(hwnd) { r = panel; }
        // A closed flyout can stay "visible" off every screen or with no size.
        if r.right - r.left < 40 || r.bottom - r.top < 40 || MonitorFromRect(&r, MONITOR_DEFAULTTONULL).is_null() { return None; }
        Some(r)
    }
}

/// The visible panel of a flyout window with a window region (ControlCenterWindow on 26H2): the region box on the
/// screen, less the margin around the panel. None: the window has no region.
fn region_panel(hwnd: HWND) -> Option<RECT> {
    // SAFETY: the region handle is checked and deleted; valid out pointers.
    unsafe {
        let rgn = CreateRectRgn(0, 0, 0, 0);
        if rgn.is_null() { return None; }
        let mut b: RECT = std::mem::zeroed();
        let kind = GetWindowRgn(hwnd, rgn);
        let ok = (kind == SIMPLEREGION as i32 || kind == COMPLEXREGION as i32) && GetRgnBox(rgn, &mut b) != 0;
        DeleteObject(rgn);
        let mut w: RECT = std::mem::zeroed();
        if !ok || GetWindowRect(hwnd, &mut w) == 0 { return None; }
        let scale = f64::from(match GetDpiForWindow(hwnd) { 0 => 96, d => d }) / 96.0;
        let (side, top) = ((12.0 * scale).round() as i32, (8.0 * scale).round() as i32);
        // The region is in window coordinates.
        Some(RECT { left: w.left + b.left + side, top: w.top + b.top + top, right: w.left + b.right - side, bottom: w.top + b.bottom - side })
    }
}

/// Shows the card at the flyout, or hides it when the flyout is closed.
fn update(flyout: HWND) {
    match flyout_rect(flyout) { Some(r) => place(flyout, r), None => hide() }
}

fn place(flyout: HWND, r: RECT) {
    let card = CARD.load(SeqCst) as HWND;
    let css_h = HEIGHT.load(SeqCst);
    if card.is_null() || css_h == 0 || HOOKS.load(SeqCst) == 0 {
        if !SHOWN.load(SeqCst) {
            crate::session::log("NOTE", Vec::new(), Some(format!("QS card: not shown (card {}, height {css_h}, hooks {})", !card.is_null(), HOOKS.load(SeqCst) != 0)));
        }
        return;
    }
    GEN.fetch_add(1, SeqCst);
    // SAFETY: valid windows and out pointers.
    unsafe {
        // The DPI of the flyout's monitor. The card uses the same scale there.
        let dpi = match GetDpiForWindow(flyout) { 0 => 96, d => d };
        let scale = f64::from(dpi) / 96.0;
        let (w, h, gap) = (r.right - r.left, (f64::from(css_h) * scale).ceil() as i32, (GAP * scale).round() as i32);
        let mut mi: MONITORINFO = std::mem::zeroed();
        mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        GetMonitorInfoW(MonitorFromRect(&r, MONITOR_DEFAULTTONEAREST), &mut mi);
        let y = card_top(&r, &mi.rcWork, h, gap);
        let flags = SWP_NOACTIVATE | SWP_SHOWWINDOW;
        // On a monitor with another DPI the first move changes the card's DPI, and the window resizes itself for it.
        // The second move then sets the exact size.
        let first = !SHOWN.load(SeqCst);
        if GetDpiForWindow(card) != dpi { SetWindowPos(card, below_taskbar(), r.left, y, w, h, if first { SWP_NOACTIVATE } else { flags }); }
        // The window shadow adds an invisible frame (7 px at 100 %, not at the top): the window grows by it, so the
        // visible card has the flyout's x and width.
        let f = frame(card);
        let light = shell_light();
        if !SHOWN.load(SeqCst) { acrylic(card, light); }
        let win = RECT { left: r.left - f.left, top: y - f.top, right: r.right + f.right, bottom: y + h + f.bottom };
        *TARGET.lock().unwrap() = Some((win, mi.rcWork.top, mi.rcWork.bottom));
        if first { slide(1); }
        else if MOTION.load(SeqCst) == 0 { SetWindowPos(card, below_taskbar(), win.left, win.top, win.right - win.left, win.bottom - win.top, flags | SWP_ASYNCWINDOWPOS); }
        // One line for each show: the flyout window and the place the card took.
        if !SHOWN.load(SeqCst) {
            let w_ = mi.rcWork;
            crate::session::log("NOTE", Vec::new(), Some(format!(
                "QS card: flyout {} {},{},{},{}; work {},{},{},{}; dpi {dpi}; card y {y} h {h}",
                window_name(flyout), r.left, r.top, r.right, r.bottom, w_.left, w_.top, w_.right, w_.bottom)));
        }
    }
    // The page plays its opening animation.
    if !SHOWN.swap(true, SeqCst) {
        // The Windows 11 look takes the shell's theme and accent, as the flyout does. Read on each show: the user may change them.
        let light = shell_light();
        if let Some(app) = APP.get() { let _ = app.emit_to("qs", "qs-shown", serde_json::json!({ "light": light, "accent": accent(light) })); }
        follow(flyout);
        // SAFETY: a thread message to the hook thread.
        unsafe { PostThreadMessageW(HOOKS.load(SeqCst), INPUT_ON, 0, 0) };
    }
}

/// Settings › Personalization › Colors › "Choose your default Windows mode" is Light. The flyout follows it.
fn shell_light() -> bool {
    let key = wide(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
    let name = wide("SystemUsesLightTheme");
    let (mut v, mut size) = (0u32, 4u32);
    // SAFETY: a 4-byte buffer and its size.
    let r = unsafe { RegGetValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr(), RRF_RT_REG_DWORD, std::ptr::null_mut(), (&mut v as *mut u32).cast(), &mut size) };
    r == 0 && v != 0
}

/// The flyout's Acrylic on the card: the system backdrop (DWMSBT_TRANSIENTWINDOW), the material the flyout uses. It
/// draws a flat fallback colour while its window is inactive, and the card never activates (it would take the focus
/// from the flyout), so WM_NCACTIVATE tells the window it is active without activating it: DWM then draws the live
/// Acrylic. The backdrop is set once (again when the shell theme changes: setting it makes DWM draw it anew, a flicker);
/// WM_NCACTIVATE goes on each show. The blur of SetWindowCompositionAttribute's accent policy stays live too, but it
/// only mixes a flat tint over the blur, and the flyout keeps the hue of what is behind it.
fn acrylic(card: HWND, light: bool) {
    let want = if light { 2 } else { 1 };
    // SAFETY: a valid window and values of the attributes' types.
    unsafe {
        if BACKDROP.swap(want, SeqCst) != want {
            let (dark, kind) = (i32::from(!light), DWMSBT_TRANSIENTWINDOW);
            let all = MARGINS { cxLeftWidth: -1, cxRightWidth: -1, cyTopHeight: -1, cyBottomHeight: -1 };
            DwmSetWindowAttribute(card, DWMWA_USE_IMMERSIVE_DARK_MODE as u32, (&dark as *const i32).cast(), 4);
            DwmExtendFrameIntoClientArea(card, &all);
            DwmSetWindowAttribute(card, DWMWA_SYSTEMBACKDROP_TYPE as u32, (&kind as *const i32).cast(), 4);
        }
        SendMessageW(card, WM_NCACTIVATE, 1, 0);
    }
}

/// The accent shade the flyout fills an active tile with, as #rrggbb: AccentPalette (8 RGBA colours, lightest
/// first) entry 1 (Light 2) on dark, entry 4 (Dark 1) on light. None: no palette.
fn accent(light: bool) -> Option<String> {
    let key = wide(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Accent");
    let name = wide("AccentPalette");
    let mut buf = [0u8; 32];
    let mut size = buf.len() as u32;
    // SAFETY: the buffer and its size in bytes are valid for the call.
    let r = unsafe { RegGetValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr(), RRF_RT_REG_BINARY, std::ptr::null_mut(), buf.as_mut_ptr().cast(), &mut size) };
    if r != 0 || size < 32 { return None; }
    let c = &buf[if light { 16 } else { 4 }..];
    Some(format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2]))
}

/// The invisible frame of [card] on each side: its window rectangle less its visible bounds.
unsafe fn frame(card: HWND) -> RECT {
    let (mut w, mut v): (RECT, RECT) = (std::mem::zeroed(), std::mem::zeroed());
    if GetWindowRect(card, &mut w) == 0
        || DwmGetWindowAttribute(card, DWMWA_EXTENDED_FRAME_BOUNDS as u32, (&mut v as *mut RECT).cast(), std::mem::size_of::<RECT>() as u32) < 0
    {
        return std::mem::zeroed();
    }
    RECT { left: (v.left - w.left).max(0), top: (v.top - w.top).max(0), right: (w.right - v.right).max(0), bottom: (w.bottom - v.bottom).max(0) }
}

/// While the card shows, follows the flyout's panel. On 26H2 the panel changes height (the media card comes a moment
/// after the flyout opens) with no window event: only its window region changes.
fn follow(flyout: HWND) {
    let flyout = flyout as isize;
    std::thread::spawn(move || {
        let mut last = None;
        while SHOWN.load(SeqCst) {
            let now = flyout_rect(flyout as HWND).map(|r| (r.left, r.top, r.right, r.bottom));
            if now != last { if last.is_some() { update(flyout as HWND); } last = now; }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
    });
}

/// The card's top edge. The card goes on the side of the flyout that has room for it: above with the taskbar at the
/// bottom, below with the taskbar at the top. With little room on both sides, the side with more room.
fn card_top(flyout: &RECT, work: &RECT, h: i32, gap: i32) -> i32 {
    let above = flyout.top - work.top;
    let below = work.bottom - flyout.bottom;
    if above >= h + gap || above >= below { flyout.top - gap - h } else { flyout.bottom + gap }
}

/// Hides the card. While the user holds the mouse button on the card, it stays until the button is up,
/// so the click on the card completes when the flyout closes first.
fn hide() {
    if !SHOWN.load(SeqCst) || MOTION.load(SeqCst) == 2 { return; }
    let gen = GEN.fetch_add(1, SeqCst) + 1;
    // The flyout is gone already (the hide comes at the end of its own slide): the card goes at once.
    if !pointer_on_card() { hide_now(); return; }
    std::thread::spawn(move || {
        let start = std::time::Instant::now();
        // SAFETY: GetAsyncKeyState has no pointers.
        while unsafe { GetAsyncKeyState(i32::from(VK_LBUTTON)) } < 0 && start.elapsed() < std::time::Duration::from_secs(3) {
            std::thread::sleep(std::time::Duration::from_millis(30));
        }
        // The page sends the command on the click; a short wait lets it go out first.
        std::thread::sleep(std::time::Duration::from_millis(250));
        if GEN.load(SeqCst) == gen { hide_now(); }
    });
}

fn hide_now() {
    SHOWN.store(false, SeqCst);
    SLIDE.fetch_add(1, SeqCst);
    MOTION.store(0, SeqCst);
    // SAFETY: a thread message to the hook thread.
    unsafe { PostThreadMessageW(HOOKS.load(SeqCst), INPUT_OFF, 0, 0) };
    let card = CARD.load(SeqCst) as HWND;
    if card.is_null() { return; }
    // The card waits behind the taskbar, still shown: WebView2 draws nothing for about 200 ms after its window shows,
    // which is the whole slide in. Below the edge by its shadow too; with an auto-hiding taskbar that is off the screen.
    let target = *TARGET.lock().unwrap();
    if let Some((w, top, bottom)) = target {
        let far = if w.top < (top + bottom) / 2 { bottom - w.top } else { w.bottom - top };
        frame_at(card, f64::from(far + 32));
        return;
    }
    let flags = SWP_HIDEWINDOW | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS;
    // SAFETY: a valid window.
    unsafe { SetWindowPos(card, std::ptr::null_mut(), 0, 0, 0, 0, flags) };
}

/// The flyout's own slide, filmed on 26H2 at 100 % (one frame each 12 ms): ms after the flyout shows (in) or after the
/// key or press that closes it (out), and its offset from its place in px. The times are 25 ms (in) and 37 ms (out)
/// early: the card's moves reach the screen that much later (the event, the hook, DWM), filmed side by side. The card moves with it as one of its cards:
/// the same offset at the same time, shown and gone in the same frame. Before the first point and after the last, the
/// card is hidden.
const IN_CURVE: [(f64, f64); 19] = [
    (34.0, 248.0), (47.0, 181.0), (59.0, 150.0), (70.0, 125.0), (83.0, 104.0), (95.0, 87.0), (107.0, 72.0), (120.0, 59.0),
    (133.0, 48.0), (145.0, 38.0), (158.0, 30.0), (169.0, 23.0), (181.0, 18.0), (193.0, 13.0), (205.0, 9.0), (218.0, 6.0),
    (229.0, 3.0), (241.0, 2.0), (252.0, 0.0),
];
const OUT_CURVE: [(f64, f64); 12] = [
    (0.0, 0.0), (3.0, 0.0), (16.0, 2.0), (28.0, 6.0), (43.0, 13.0), (52.0, 22.0), (64.0, 35.0), (76.0, 51.0), (90.0, 72.0),
    (113.0, 120.0), (138.0, 197.0), (155.0, 350.0),
];

/// The offset at [t] ms on [curve], by straight lines between its points. None: before the first point.
fn offset_at(curve: &[(f64, f64)], t: f64) -> Option<f64> {
    if t < curve[0].0 { return None; }
    let i = curve.iter().position(|&(ct, _)| ct >= t).unwrap_or(curve.len() - 1).max(1);
    let ((t0, o0), (t1, o1)) = (curve[i - 1], curve[i]);
    Some(o0 + (o1 - o0) * ((t - t0) / (t1 - t0)).clamp(0.0, 1.0))
}

/// Settings › Accessibility › Visual effects › Animation effects. Off, the flyout does not slide, and nor does the card.
fn animations_on() -> bool {
    let mut on = 1i32;
    // SAFETY: a valid out pointer of the size the action takes.
    unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, (&mut on as *mut i32).cast(), 0) };
    on != 0
}

/// Slides the card in (1) or out (2) with the flyout. Out ends with the card hidden; when the flyout is still open then
/// (Esc on one of its pages only goes back), the card comes back in.
fn slide(kind: u32) {
    let n = SLIDE.fetch_add(1, SeqCst) + 1;
    MOTION.store(kind, SeqCst);
    std::thread::spawn(move || {
        let card = CARD.load(SeqCst) as HWND;
        let live = || SLIDE.load(SeqCst) == n;
        if !animations_on() {
            if kind == 1 { frame_at(card, 0.0); MOTION.store(0, SeqCst); } else { hide_now(); }
            return;
        }
        let curve: &[(f64, f64)] = if kind == 1 { &IN_CURVE } else { &OUT_CURVE };
        let start = std::time::Instant::now();
        // SAFETY: GetDpiForWindow has no pointers.
        let scale = f64::from(match unsafe { GetDpiForWindow(card) } { 0 => 96, d => d }) / 96.0;
        while live() {
            let t = start.elapsed().as_secs_f64() * 1000.0;
            if t > curve[curve.len() - 1].0 { break; }
            if let Some(off) = offset_at(curve, t) { frame_at(card, off * scale); }
            std::thread::sleep(std::time::Duration::from_millis(4));
        }
        if !live() { return; }
        if kind == 1 { frame_at(card, 0.0); MOTION.store(0, SeqCst); return; }
        hide_now();
        std::thread::sleep(std::time::Duration::from_millis(350));
        let f = FLYOUT.load(SeqCst) as HWND;
        if !f.is_null() && flyout_rect(f).is_some() { update(f); }
    });
}

/// Puts the card [off] px from its place, towards the taskbar, where the taskbar covers it ([below_taskbar]).
fn frame_at(card: HWND, off: f64) {
    let Some((w, top, bottom)) = *TARGET.lock().unwrap() else { return };
    let down = w.top < (top + bottom) / 2;
    let off = off.round() as i32;
    let y = if down { w.top + off } else { w.top - off };
    // SAFETY: a valid window.
    unsafe { SetWindowPos(card, below_taskbar(), w.left, y, w.right - w.left, w.bottom - w.top, SWP_NOACTIVATE | SWP_SHOWWINDOW) };
}

/// The card's place in the z-order: right under the taskbar. That keeps it topmost over the apps, while the taskbar
/// covers it when it slides behind the taskbar's edge and the flyout (a higher system band) covers it where they meet.
fn below_taskbar() -> HWND {
    // SAFETY: a valid class name.
    let bar = unsafe { FindWindowW(wide("Shell_TrayWnd").as_ptr(), std::ptr::null()) };
    if bar.is_null() { HWND_TOPMOST } else { bar }
}

/// Starts the card's slide out with the flyout's: Esc and the Windows key close the flyout, and so does a press outside
/// the flyout and the card. Windows tells nothing else until the flyout is gone.
fn closing() {
    if SHOWN.load(SeqCst) && MOTION.load(SeqCst) != 2 { slide(2); }
}

unsafe extern "system" fn on_key(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if code >= 0 && (w == WM_KEYDOWN as usize || w == WM_SYSKEYDOWN as usize) {
        let vk = (*(l as *const KBDLLHOOKSTRUCT)).vkCode;
        if vk == u32::from(VK_ESCAPE) || vk == u32::from(VK_LWIN) || vk == u32::from(VK_RWIN) { closing(); }
    }
    CallNextHookEx(std::ptr::null_mut(), code, w, l)
}

unsafe extern "system" fn on_mouse(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if code >= 0 && matches!(w as u32, WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN) {
        let p = (*(l as *const MSLLHOOKSTRUCT)).pt;
        let inside = |r: RECT| p.x >= r.left && p.x < r.right && p.y >= r.top && p.y < r.bottom;
        let f = FLYOUT.load(SeqCst) as HWND;
        let mut c: RECT = std::mem::zeroed();
        let on_card = GetWindowRect(CARD.load(SeqCst) as HWND, &mut c) != 0 && inside(c);
        if !on_card && !(!f.is_null() && flyout_rect(f).is_some_and(inside)) { closing(); }
    }
    CallNextHookEx(std::ptr::null_mut(), code, w, l)
}

fn pointer_on_card() -> bool {
    let card = CARD.load(SeqCst) as HWND;
    if card.is_null() { return false; }
    // SAFETY: valid out pointers.
    unsafe {
        let (mut p, mut r): (POINT, RECT) = (std::mem::zeroed(), std::mem::zeroed());
        GetCursorPos(&mut p) != 0 && GetWindowRect(card, &mut r) != 0 && p.x >= r.left && p.x < r.right && p.y >= r.top && p.y < r.bottom
    }
}

fn wide(s: &str) -> Vec<u16> { s.encode_utf16().chain(std::iter::once(0)).collect() }

fn text(buf: &[u16]) -> String { String::from_utf16_lossy(&buf[..buf.iter().position(|&c| c == 0).unwrap_or(buf.len())]) }

#[cfg(test)]
mod tests {
    use super::{card_top, offset_at, IN_CURVE, OUT_CURVE, RECT};

    #[test]
    fn the_slide_follows_the_filmed_points() {
        assert_eq!(offset_at(&IN_CURVE, 20.0), None);
        assert_eq!(offset_at(&IN_CURVE, 34.0), Some(248.0));
        assert_eq!(offset_at(&IN_CURVE, 252.0), Some(0.0));
        // Halfway between (59, 150) and (70, 125).
        assert!((offset_at(&IN_CURVE, 64.5).unwrap() - 137.5).abs() < 1e-9);
        assert_eq!(offset_at(&OUT_CURVE, 2.0), Some(0.0));
        assert_eq!(offset_at(&OUT_CURVE, 155.0), Some(350.0));
    }

    fn rect(left: i32, top: i32, right: i32, bottom: i32) -> RECT { RECT { left, top, right, bottom } }

    #[test]
    fn the_card_goes_above_with_the_taskbar_at_the_bottom() {
        // 1080p, taskbar 48 px at the bottom, flyout 500 px tall 12 px above it.
        assert_eq!(card_top(&rect(1500, 520, 1860, 1020), &rect(0, 0, 1920, 1032), 200, 12), 308);
    }

    #[test]
    fn the_card_goes_below_with_the_taskbar_at_the_top() {
        assert_eq!(card_top(&rect(1500, 60, 1860, 560), &rect(0, 48, 1920, 1080), 200, 12), 572);
    }
}
