//! Windows 11: the Quick Settings card. The "qs" window shows the QuickBuds controls next to the Quick Settings
//! flyout (Win+A). It sits on the side of the flyout away from the taskbar, with the same x and width. With too little
//! room there (a large scale, the media card open) it sits beside the flyout.
//! It follows the flyout when the flyout moves or changes height, and it hides when the flyout closes.
//! Windows 10 and Windows 11 21H2 have no DWMSBT_TRANSIENTWINDOW backdrop: below build 22621 this module does nothing.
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
//! If the flyout closes while the pointer is on the card, a brief grace delay lets the click complete.

use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, AtomicU64, Ordering::SeqCst};
use std::sync::{Mutex, OnceLock};
use tauri::{AppHandle, Emitter};
use windows_sys::Win32::Foundation::{CloseHandle, LocalFree, HWND, POINT, RECT};
use windows_sys::Win32::Graphics::Dwm::{
    DwmExtendFrameIntoClientArea, DwmGetWindowAttribute, DwmSetWindowAttribute, DWMSBT_TRANSIENTWINDOW, DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS,
    DWMWA_SYSTEMBACKDROP_TYPE, DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
};
use windows_sys::Win32::UI::Controls::MARGINS;
use windows_sys::Win32::Graphics::Gdi::{CreateRectRgn, DeleteObject, GetRgnBox, GetWindowRgn, GetMonitorInfoW, MonitorFromPoint, MONITOR_DEFAULTTOPRIMARY, SIMPLEREGION, COMPLEXREGION, MonitorFromRect, MONITORINFO, MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTONULL};
use windows_sys::Win32::System::Registry::{RegGetValueW, RegNotifyChangeKeyValue, RegOpenKeyExW, KEY_NOTIFY, REG_NOTIFY_CHANGE_LAST_SET, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_BINARY, RRF_RT_REG_DWORD, RRF_RT_REG_SZ};
use windows_sys::Win32::System::Threading::{GetCurrentThreadId, GetThreadDescription, OpenProcess, OpenThread, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION, THREAD_QUERY_LIMITED_INFORMATION};
use windows_sys::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK};
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, FindWindowW, GetAncestor, GetClassNameW, GetCursorPos, GetForegroundWindow, GetMessageW, GetSystemMetrics, GetWindowRect,
    GetWindowThreadProcessId, IsIconic, IsWindow, IsWindowVisible, PeekMessageW, PostThreadMessageW, SendNotifyMessageW, SetWindowPos,
    SystemParametersInfoW, CHILDID_SELF, EVENT_OBJECT_CLOAKED, EVENT_OBJECT_HIDE, EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_SHOW,
    EVENT_OBJECT_UNCLOAKED, EVENT_SYSTEM_FOREGROUND, GA_ROOTOWNER, HWND_TOPMOST, MSG, OBJID_WINDOW, PM_NOREMOVE, SM_CYVIRTUALSCREEN,
    SM_YVIRTUALSCREEN, SPI_GETCLIENTAREAANIMATION, SWP_ASYNCWINDOWPOS, SWP_HIDEWINDOW, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER,
    SWP_SHOWWINDOW, WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS, WM_NCACTIVATE, WM_QUIT,
};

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
/// Handle to the running hook thread so `turn_off` can wait for all hooks to unhook cleanly.
static HOOK_THREAD: Mutex<Option<std::thread::JoinHandle<()>>> = Mutex::new(None);
/// Serializes `turn_on` and `turn_off` so hook threads cannot race or leak.
static HOOK_LOCK: Mutex<()> = Mutex::new(());
/// Serializes `place`, `hide`, and `hide_now` so concurrent callers cannot race on `SHOWN`, `TARGET`, or `SetWindowPos`.
static STATE: Mutex<()> = Mutex::new(());
/// Where the card window goes (with its invisible frame) and whether it sits above the flyout: `place` sets it,
/// the slide and `hide_now` read it.
static TARGET: Mutex<Option<(RECT, bool)>> = Mutex::new(None);
/// The slide that runs: 0 none, 1 in, 2 out. While one runs, `place` only moves TARGET.
static MOTION: AtomicU32 = AtomicU32::new(0);
/// The card window's backdrop: 0 not set, 1 dark, 2 light ([acrylic]).
static BACKDROP: AtomicU32 = AtomicU32::new(0);
/// Counts the slides: a newer one stops an older one.
static SLIDE: AtomicU64 = AtomicU64::new(0);

/// The card is not yet seen above the flyout on a real PC. `true` brings the setting back.
const CARD_WORKS: bool = true;

/// Windows 11 22H2 (build 22621 or later, required for DWMSBT_TRANSIENTWINDOW). The build number comes from the
/// registry: GetVersionEx reports Windows 8 to an app without a compatibility manifest.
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
        r == 0 && text(&buf).parse::<u32>().is_ok_and(|b| b >= 22621)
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
///
/// Windows' text size makes the page larger than the monitor's scale: `dpr` has both, so the height takes the rest here.
pub fn fit(height: f64, dpr: Option<f64>) {
    let card = CARD.load(SeqCst) as HWND;
    // SAFETY: no pointers; a window that is gone gives 0.
    let dpi = if card.is_null() { 0 } else { unsafe { GetDpiForWindow(card) } };
    let text = dpr.filter(|d| d.is_finite() && *d > 0.0 && dpi != 0).map_or(1.0, |d| d * 96.0 / f64::from(dpi));
    HEIGHT.store((height * text).ceil().max(0.0) as u32, SeqCst);
    // The page has drawn, so DWM has the backdrop by now: the active hint sent at creation came before it.
    if !card.is_null() { acrylic(card, shell_light()); }
    let f = FLYOUT.load(SeqCst);
    if f != 0 { update(f as HWND); }
}

fn turn_on(app: &AppHandle) {
    let _g = HOOK_LOCK.lock().unwrap();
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
        // Shown from the start, parked beyond the virtual screen: WebView2 draws nothing for about 200 ms after its
        // window shows, and the first open would slide an empty card. [hide_now] parks it there after.
        // SAFETY: a valid window and out pointers.
        unsafe {
            let mut mi: MONITORINFO = std::mem::zeroed();
            mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
            GetMonitorInfoW(MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY), &mut mi);
            SetWindowPos(hwnd, below_taskbar(), mi.rcWork.left, park_y(true, 0), 0, 0, SWP_NOACTIVATE | SWP_NOSIZE | SWP_SHOWWINDOW);
        }
        // The backdrop too: set on the first open, its first frame was the flat fallback.
        acrylic(hwnd, shell_light());
    });
    if HOOKS.load(SeqCst) == 0 {
        let (tx, rx) = std::sync::mpsc::sync_channel(1);
        let handle = std::thread::spawn(move || run_hooks(tx));
        let _ = rx.recv();
        *HOOK_THREAD.lock().unwrap() = Some(handle);
    }
}

fn turn_off(app: &AppHandle) {
    let _g = HOOK_LOCK.lock().unwrap();
    let tid = HOOKS.swap(0, SeqCst);
    // SAFETY: WM_QUIT ends the message loop of the hook thread.
    if tid != 0 { unsafe { PostThreadMessageW(tid, WM_QUIT, 0, 0) }; }
    if let Some(handle) = HOOK_THREAD.lock().unwrap().take() { let _ = handle.join(); }
    hide_now();
    *TARGET.lock().unwrap() = None;
    FLYOUT.store(0, SeqCst);
    CARD.store(0, SeqCst);
    HEIGHT.store(0, SeqCst);
    BACKDROP.store(0, SeqCst);
    // `destroy`: the card's web engine stops while the setting is off.
    let h = app.clone();
    let _ = app.run_on_main_thread(move || { if let Some(w) = tauri::Manager::get_webview_window(&h, "qs") { let _ = w.destroy(); } });
}

/// PID-scoped object hooks owned exclusively by the hook thread.
struct FlyoutHooks {
    pid: u32,
    hooks: [HWINEVENTHOOK; 3],
}

thread_local! {
    static PID_HOOKS: RefCell<FlyoutHooks> = const { RefCell::new(FlyoutHooks { pid: 0, hooks: [std::ptr::null_mut(); 3] }) };
}

/// Unhooks any PID-scoped object hooks on the hook thread.
fn unhook_flyout_events() {
    PID_HOOKS.with(|cell| {
        let mut state = cell.borrow_mut();
        for h in &mut state.hooks {
            if !h.is_null() {
                // SAFETY: handle was returned by SetWinEventHook on this thread.
                unsafe { UnhookWinEvent(*h) };
                *h = std::ptr::null_mut();
            }
        }
        state.pid = 0;
    });
}

/// Binds `FLYOUT` to `hwnd` and registers object hooks strictly for the flyout's PID.
/// Must be called on the hook thread.
fn bind_flyout(hwnd: HWND) {
    let mut pid = 0u32;
    // SAFETY: valid out pointer.
    unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
    if pid == 0 { return; }
    let prev = FLYOUT.swap(hwnd as isize, SeqCst);
    if prev != hwnd as isize {
        crate::session::log("NOTE", Vec::new(), Some(format!("QS card: flyout window found ({})", window_name(hwnd))));
    }
    PID_HOOKS.with(|cell| {
        let mut state = cell.borrow_mut();
        if state.pid == pid && state.hooks.iter().any(|h| !h.is_null()) { return; }
        for h in &mut state.hooks {
            if !h.is_null() {
                // SAFETY: handle was returned by SetWinEventHook on this thread.
                unsafe { UnhookWinEvent(*h) };
                *h = std::ptr::null_mut();
            }
        }
        let flags = WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS;
        // SAFETY: `on_flyout_event` is a valid `extern "system"` callback; hooks are unhooked on this thread.
        state.hooks = unsafe {
            [
                SetWinEventHook(EVENT_OBJECT_SHOW, EVENT_OBJECT_HIDE, std::ptr::null_mut(), Some(on_flyout_event), pid, 0, flags),
                SetWinEventHook(EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_LOCATIONCHANGE, std::ptr::null_mut(), Some(on_flyout_event), pid, 0, flags),
                SetWinEventHook(EVENT_OBJECT_CLOAKED, EVENT_OBJECT_UNCLOAKED, std::ptr::null_mut(), Some(on_flyout_event), pid, 0, flags),
            ]
        };
        state.pid = pid;
    });
}

/// The hook thread. Registers a single global `EVENT_SYSTEM_FOREGROUND` hook to discover the flyout and detect
/// foreground loss; object hooks (`SHOW`/`HIDE`/`CLOAKED`/`LOCATIONCHANGE`) are scoped strictly to the flyout PID.
fn run_hooks(ready: std::sync::mpsc::SyncSender<u32>) {
    let flags = WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS;
    // SAFETY: callbacks are valid `extern "system"` functions; all hooks are unhooked on this thread before exit.
    unsafe {
        let mut msg: MSG = std::mem::zeroed();
        // Force message queue creation before sending `tid` so `WM_QUIT` from `turn_off` can never be lost.
        PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_NOREMOVE);
        let fg_hook = SetWinEventHook(
            EVENT_SYSTEM_FOREGROUND,
            EVENT_SYSTEM_FOREGROUND,
            std::ptr::null_mut(),
            Some(on_foreground),
            0,
            0,
            flags,
        );
        let tid = GetCurrentThreadId();
        HOOKS.store(tid, SeqCst);
        let _ = ready.send(tid);

        // If the flyout window already exists (e.g. hidden ControlCenterWindow on 24H2+), bind immediately.
        let existing = FindWindowW(wide("ControlCenterWindow").as_ptr(), std::ptr::null());
        if !existing.is_null() && is_flyout(existing) {
            bind_flyout(existing);
            if flyout_rect(existing).is_some() { update(existing); }
        } else {
            let fg = GetForegroundWindow();
            if !fg.is_null() && is_flyout(fg) {
                bind_flyout(fg);
                update(fg);
            }
        }

        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 { DispatchMessageW(&msg); }
        unhook_flyout_events();
        if !fg_hook.is_null() { UnhookWinEvent(fg_hook); }
    }
}

/// Global foreground hook: discovers/re-binds the flyout on open or shell restart, and slides the card out when
/// foreground moves away from the flyout.
unsafe extern "system" fn on_foreground(_: HWINEVENTHOOK, _event: u32, hwnd: HWND, _obj: i32, _child: i32, _: u32, _: u32) {
    if hwnd.is_null() { return; }
    let cached = FLYOUT.load(SeqCst) as HWND;
    let valid = !cached.is_null() && IsWindow(cached) != 0;
    if !valid && !cached.is_null() {
        FLYOUT.store(0, SeqCst);
        unhook_flyout_events();
    }
    if valid && hwnd == cached {
        update(hwnd);
        return;
    }
    // Check candidate flyout window (checks class first; never queries process/thread on unrelated apps).
    if is_flyout(hwnd) {
        bind_flyout(hwnd);
        update(hwnd);
        return;
    }
    // Foreground moved to another window while the card is shown: slide out unless it belongs to the flyout or card.
    if SHOWN.load(SeqCst) && MOTION.load(SeqCst) != 2 {
        let card = CARD.load(SeqCst) as HWND;
        if hwnd == card || (valid && is_flyout_related(hwnd, cached)) { return; }
        slide(2);
    }
}

/// PID-scoped object hook for the flyout process: tracks show/hide/cloak/location changes without global hooking.
unsafe extern "system" fn on_flyout_event(_: HWINEVENTHOOK, _event: u32, hwnd: HWND, obj: i32, child: i32, _: u32, _: u32) {
    // Only events of whole windows. The cursor and the caret send many location events of their own.
    if hwnd.is_null() || obj != OBJID_WINDOW || child != CHILDID_SELF as i32 { return; }
    if hwnd as isize != FLYOUT.load(SeqCst) { return; }
    update(hwnd);
}

/// True when `hwnd` is owned by `flyout` or lives on the flyout's UI thread (e.g. a Quick Settings subpage or
/// XAML popup), so focus moving to it does not dismiss the card.
fn is_flyout_related(hwnd: HWND, flyout: HWND) -> bool {
    // SAFETY: valid window handles and out pointers.
    unsafe {
        if GetAncestor(hwnd, GA_ROOTOWNER) == flyout { return true; }
        let (mut pid, mut fpid) = (0u32, 0u32);
        let tid = GetWindowThreadProcessId(hwnd, &mut pid);
        let ftid = GetWindowThreadProcessId(flyout, &mut fpid);
        fpid != 0 && pid == fpid && tid == ftid
    }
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
    let first = {
        let _g = STATE.lock().unwrap();
        let card = CARD.load(SeqCst) as HWND;
        let css_h = HEIGHT.load(SeqCst);
        if card.is_null() || css_h == 0 || HOOKS.load(SeqCst) == 0 {
            if !SHOWN.load(SeqCst) {
                crate::session::log("NOTE", Vec::new(), Some(format!("QS card: not shown (card {}, height {css_h}, hooks {})", !card.is_null(), HOOKS.load(SeqCst) != 0)));
            }
            return;
        }
        GEN.fetch_add(1, SeqCst);
        let first = !SHOWN.load(SeqCst);
        // SAFETY: valid windows and out pointers.
        unsafe {
            // The DPI of the flyout's monitor. The card uses the same scale there.
            let dpi = match GetDpiForWindow(flyout) { 0 => 96, d => d };
            let scale = f64::from(dpi) / 96.0;
            let (w, h, gap) = (r.right - r.left, (f64::from(css_h) * scale).ceil() as i32, (GAP * scale).round() as i32);
            let mut mi: MONITORINFO = std::mem::zeroed();
            mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
            GetMonitorInfoW(MonitorFromRect(&r, MONITOR_DEFAULTTONEAREST), &mut mi);
            let (x, y, above) = card_place(&r, &mi.rcWork, h, gap);
            let flags = SWP_NOACTIVATE | SWP_SHOWWINDOW;
            // On a monitor with another DPI the first move changes the card's DPI, and the window resizes itself for it.
            // The second move then sets the exact size. On first open, move to the parked Y so it does not flash on screen.
            if GetDpiForWindow(card) != dpi {
                let py = if first { park_y(above, h) } else { y };
                SetWindowPos(card, below_taskbar(), x, py, w, h, if first { SWP_NOACTIVATE } else { flags });
            }
            // The window shadow adds an invisible frame (7 px at 100 %, not at the top): the window grows by it, so the
            // visible card has its place and the flyout's width.
            let f = frame(card);
            let light = shell_light();
            if first { acrylic(card, light); }
            let win = RECT { left: x - f.left, top: y - f.top, right: x + w + f.right, bottom: y + h + f.bottom };
            *TARGET.lock().unwrap() = Some((win, above));
            if first { slide(1); }
            else if MOTION.load(SeqCst) == 0 { SetWindowPos(card, below_taskbar(), win.left, win.top, win.right - win.left, win.bottom - win.top, flags | SWP_ASYNCWINDOWPOS); }
            // One line for each show: the flyout window and the place the card took.
            if first {
                let w_ = mi.rcWork;
                crate::session::log("NOTE", Vec::new(), Some(format!(
                    "QS card: flyout {} {},{},{},{}; work {},{},{},{}; dpi {dpi}; card x {x} y {y} h {h}",
                    window_name(flyout), r.left, r.top, r.right, r.bottom, w_.left, w_.top, w_.right, w_.bottom)));
            }
        }
        if first { SHOWN.store(true, SeqCst); }
        first
    };
    // The page plays its opening animation.
    if first {
        // The Windows 11 look takes the shell's theme and accent, as the flyout does. Read on each show: the user may change them.
        let light = shell_light();
        if let Some(app) = APP.get() { let _ = app.emit_to("qs", "qs-shown", serde_json::json!({ "light": light, "accent": accent(light) })); }
        follow(flyout);
    }
}

/// Settings › Personalization › Colors › "Choose your default Windows mode" is Light. The flyout follows it.
pub(crate) fn shell_light() -> bool {
    let key = wide(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
    let name = wide("SystemUsesLightTheme");
    let (mut v, mut size) = (0u32, 4u32);
    // SAFETY: a 4-byte buffer and its size.
    let r = unsafe { RegGetValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr(), RRF_RT_REG_DWORD, std::ptr::null_mut(), (&mut v as *mut u32).cast(), &mut size) };
    r == 0 && v != 0
}

/// Runs [f] each time the user changes the colours or the Windows mode. Blocks: for a thread of its own.
pub fn on_theme_change(f: impl Fn()) {
    let path = wide(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
    let mut key = std::ptr::null_mut();
    // SAFETY: a valid path and out pointer; the key stays open for the thread's life. The call waits for the next change.
    unsafe {
        if RegOpenKeyExW(HKEY_CURRENT_USER, path.as_ptr(), 0, KEY_NOTIFY, &mut key) != 0 { return; }
        while RegNotifyChangeKeyValue(key, 0, REG_NOTIFY_CHANGE_LAST_SET, std::ptr::null_mut(), 0) == 0 { f(); }
    }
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
        SendNotifyMessageW(card, WM_NCACTIVATE, 1, 0);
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
        while SHOWN.load(SeqCst) && HOOKS.load(SeqCst) != 0 {
            let now = flyout_rect(flyout as HWND).map(|r| (r.left, r.top, r.right, r.bottom));
            if now != last { if last.is_some() { update(flyout as HWND); } last = now; }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
    });
}

/// The card's left and top edge, and whether it slides in from the bottom (`true` with the taskbar at the bottom, `false`
/// with the taskbar at the top). It sits above or below the flyout. When it fits on neither side, it sits beside the
/// flyout, on the taskbar's end and inside the work area: its top went off the screen at 125 % with the media card open.
fn card_place(flyout: &RECT, work: &RECT, h: i32, gap: i32) -> (i32, i32, bool) {
    let above = flyout.top - work.top;
    let below = work.bottom - flyout.bottom;
    if above >= h + gap { return (flyout.left, flyout.top - gap - h, true); }
    if below >= h + gap { return (flyout.left, flyout.bottom + gap, false); }
    let (w, up) = (flyout.right - flyout.left, above >= below);
    let y = if up { (flyout.bottom - h).max(work.top) } else { flyout.top.min(work.bottom - h).max(work.top) };
    let x = if flyout.left - gap - w >= work.left { flyout.left - gap - w } else { (flyout.right + gap).min(work.right - w) };
    (x, y, up)
}

/// A Y coordinate beyond the virtual screen (below when the card sits above the flyout, above otherwise),
/// so a parked card stays shown for WebView2 without appearing on a stacked monitor.
fn park_y(above_flyout: bool, height: i32) -> i32 {
    // SAFETY: GetSystemMetrics has no pointers.
    unsafe {
        let vy = GetSystemMetrics(SM_YVIRTUALSCREEN);
        if above_flyout { vy + GetSystemMetrics(SM_CYVIRTUALSCREEN) + 32 } else { vy - height - 32 }
    }
}

/// Hides the card. If the pointer is on the card when the flyout closes, waits briefly so a click command can go out.
fn hide() {
    let gen = {
        let _g = STATE.lock().unwrap();
        if !SHOWN.load(SeqCst) || MOTION.load(SeqCst) == 2 { return; }
        let gen = GEN.fetch_add(1, SeqCst) + 1;
        // The flyout is gone already (the hide comes at the end of its own slide): the card goes at once.
        if !pointer_on_card() { hide_now_locked(); return; }
        gen
    };
    std::thread::spawn(move || {
        // The page sends the command on the click; a short wait lets it go out first.
        std::thread::sleep(std::time::Duration::from_millis(250));
        let _g = STATE.lock().unwrap();
        if GEN.load(SeqCst) == gen { hide_now_locked(); }
    });
}

fn hide_now() {
    let _g = STATE.lock().unwrap();
    hide_now_locked();
}

fn hide_now_locked() {
    SHOWN.store(false, SeqCst);
    SLIDE.fetch_add(1, SeqCst);
    MOTION.store(0, SeqCst);
    let card = CARD.load(SeqCst) as HWND;
    if card.is_null() { return; }
    // The card waits beyond the virtual screen, still shown: WebView2 draws nothing for about 200 ms after its window
    // shows, which is the whole slide in. Beyond the virtual screen bounds keeps it off any stacked monitor.
    let target = *TARGET.lock().unwrap();
    if let Some((w, above)) = target {
        let y = park_y(above, w.bottom - w.top);
        // SAFETY: a valid window.
        unsafe { SetWindowPos(card, below_taskbar(), w.left, y, w.right - w.left, w.bottom - w.top, SWP_NOACTIVATE | SWP_SHOWWINDOW) };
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
        if HOOKS.load(SeqCst) == 0 || SHOWN.load(SeqCst) { return; }
        let f = FLYOUT.load(SeqCst) as HWND;
        if !f.is_null() && flyout_rect(f).is_some() { update(f); }
    });
}

/// Puts the card [off] px from its place, towards the taskbar, where the taskbar covers it ([below_taskbar]).
fn frame_at(card: HWND, off: f64) {
    let Some((w, above)) = *TARGET.lock().unwrap() else { return };
    let off = off.round() as i32;
    let y = if above { w.top + off } else { w.top - off };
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
    use super::{card_place, offset_at, IN_CURVE, OUT_CURVE, RECT};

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
        assert_eq!(card_place(&rect(1500, 520, 1860, 1020), &rect(0, 0, 1920, 1032), 200, 12), (1500, 308, true));
        // Tall 4K screen: card is still above the flyout even though its top is in the lower half of the work area.
        assert_eq!(card_place(&rect(3400, 1600, 3760, 2100), &rect(0, 0, 3840, 2112), 200, 12), (3400, 1388, true));
    }

    #[test]
    fn the_card_goes_below_with_the_taskbar_at_the_top() {
        assert_eq!(card_place(&rect(1500, 60, 1860, 560), &rect(0, 48, 1920, 1080), 200, 12), (1500, 572, false));
    }

    #[test]
    fn a_card_that_fits_on_neither_side_goes_beside_the_flyout() {
        // 1080p at 125 %, the media card open: 283 px above the flyout, the card needs 450.
        assert_eq!(card_place(&rect(1455, 283, 1905, 1005), &rect(0, 0, 1920, 1020), 450, 15), (990, 555, true));
        // The taskbar at the top, and a flyout at the left edge.
        assert_eq!(card_place(&rect(15, 75, 465, 797), &rect(0, 60, 1920, 1080), 450, 15), (480, 75, false));
        // Taller than the work area: the top stays on the screen.
        assert_eq!(card_place(&rect(1455, 283, 1905, 1005), &rect(0, 0, 1920, 1020), 1100, 15).1, 0);
    }
}
