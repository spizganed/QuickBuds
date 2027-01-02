//! Crash records. The app writes each log line to `log.txt` while it runs. A panic writes its message to
//! `crash.txt`; on Linux and macOS a fatal signal (SIGSEGV, SIGBUS, SIGILL, SIGFPE, SIGABRT) writes its name there too, and
//! on Windows an unhandled exception its code and place.
//! At the next start a non-empty `crash.txt` and the old `log.txt` become `crash-<time>.txt`, and the main
//! window offers to send it. All files are in the settings folder. Why: the log lives in memory, and a crash
//! lost it (report #228). On macOS the record also gets the crashed thread from the system's crash report
//! (`~/Library/Logs/DiagnosticReports/*.ips`): the signal name alone did not show the cause (D1 #330, #331).

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

/// `log.txt` starts again when it grows past this size. The Worker keeps the last 1 000 000 characters.
const LOG_LIMIT: u64 = 4_000_000;

/// The record keeps the end of the old log only: the Worker keeps 1 000 000 characters, and the dialog shows it all.
pub const RECORD_LOG: usize = 500_000;

static LIVE: Mutex<Option<File>> = Mutex::new(None);
static LIVE_BYTES: AtomicU64 = AtomicU64::new(0);
static CRASH: OnceLock<File> = OnceLock::new();
/// The record of the last run's crash: the text and the path of its file. The main window takes it once.
static PENDING: Mutex<Option<(String, String)>> = Mutex::new(None);

fn dir() -> Option<PathBuf> { crate::settings_path().and_then(|p| p.parent().map(PathBuf::from)) }

/// Reads the last run's crash, starts the new `log.txt` and installs the handlers. Call once in `main`, after the single-instance check.
pub fn start() {
    let Some(dir) = dir() else { return };
    let _ = std::fs::create_dir_all(&dir);
    let crash = dir.join("crash.txt");
    let log = dir.join("log.txt");
    let found = std::fs::read_to_string(&crash).unwrap_or_default();
    if !found.trim().is_empty() {
        let old = std::fs::read_to_string(&log).unwrap_or_default();
        let old = tail(&old, RECORD_LOG);
        // The handler writes `crash.txt` at the crash: its time finds the system's report, also later in [with_system_report].
        #[cfg(target_os = "macos")]
        let at = std::fs::metadata(&crash).and_then(|m| m.modified()).ok();
        #[cfg(target_os = "macos")]
        let report = at.and_then(system_report);
        #[cfg(not(target_os = "macos"))]
        let report: Option<String> = None;
        let text = record(&found, report.as_deref(), old);
        let [y, mo, d, h, mi, s, _] = crate::local_now();
        let saved = dir.join(format!("crash-{y:04}{mo:02}{d:02}-{h:02}{mi:02}{s:02}.txt"));
        let _ = std::fs::write(&saved, &text);
        #[cfg(target_os = "macos")]
        if let (None, Some(at)) = (&report, at) { *RETRY.lock().unwrap() = Some((at, found, old.to_string(), saved.clone())); }
        *PENDING.lock().unwrap() = Some((text, saved.display().to_string()));
    }
    let _ = std::fs::rename(&log, dir.join("log-previous.txt"));
    if let Ok(f) = OpenOptions::new().create(true).write(true).truncate(true).open(&crash) { let _ = CRASH.set(f); }
    if let Ok(f) = OpenOptions::new().create(true).write(true).truncate(true).open(&log) {
        *LIVE.lock().unwrap() = Some(f);
        // The header asks Windows through `reg` and `cmd`: off the start path.
        std::thread::spawn(|| line(&crate::report::app_header()));
    }
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if let Some(mut f) = CRASH.get() {
            let thread = std::thread::current();
            let _ = writeln!(f, "QuickBuds {} crash: panic in thread {}: {info}", env!("CARGO_PKG_VERSION"), thread.name().unwrap_or("?"));
        }
        previous(info);
    }));
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    signals::install();
    #[cfg(windows)]
    exceptions::install();
}

/// The crash record: the lines of `crash.txt`, the system's crash report, then the end of the old log.
fn record(found: &str, report: Option<&str>, log: &str) -> String {
    let found = match report { Some(r) => format!("{}\n{r}", found.trim_end()), None => found.to_string() };
    crate::report::scrub(format!("{}\n{}", found.trim_end(), log))
}

/// The record parts when the start found no system report: (crash time, `crash.txt` lines, old log end, saved file).
#[cfg(target_os = "macos")]
static RETRY: Mutex<Option<(std::time::SystemTime, String, String, PathBuf)>> = Mutex::new(None);

/// [text], or on macOS the record with the system's crash report when the start found none yet: ReportCrash
/// can write the `.ips` after the app is open again. The saved `crash-<time>.txt` gets it too.
pub fn with_system_report(text: String) -> String {
    #[cfg(target_os = "macos")]
    {
        let mut retry = RETRY.lock().unwrap();
        let full = retry.as_ref().and_then(|(at, found, log, saved)| {
            let full = record(found, Some(&system_report(*at)?), log);
            let _ = std::fs::write(saved, &full);
            Some(full)
        });
        if let Some(full) = full { *retry = None; return full; }
    }
    text
}

/// The system's crash report of the crash at [at]: the newest `QuickBuds*.ips` written from 1 min before to
/// 10 min after it. ReportCrash writes the `.ips` seconds or more after the crash.
#[cfg(target_os = "macos")]
fn system_report(at: std::time::SystemTime) -> Option<String> {
    use std::time::{Duration, SystemTime};
    let from = at.checked_sub(Duration::from_secs(60)).unwrap_or(SystemTime::UNIX_EPOCH);
    let to = at + Duration::from_secs(600);
    let dir = PathBuf::from(std::env::var_os("HOME")?).join("Library/Logs/DiagnosticReports");
    let mut reports: Vec<_> = std::fs::read_dir(dir).ok()?.flatten()
        .filter(|e| { let n = e.file_name().to_string_lossy().to_lowercase(); n.starts_with("quickbuds") && n.ends_with(".ips") })
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .filter(|(t, _)| *t >= from && *t <= to)
        .collect();
    reports.sort_by(|a, b| b.0.cmp(&a.0));
    reports.into_iter().find_map(|(_, p)| ips_digest(&std::fs::read_to_string(p).ok()?))
}

/// The exception, the termination reason, the app's own message and the crashed thread's frames of a macOS `.ips`
/// report (a JSON header line, then the JSON body). Image names only, no paths. None when it does not parse.
#[cfg(any(target_os = "macos", test))]
fn ips_digest(ips: &str) -> Option<String> {
    let body: serde_json::Value = serde_json::from_str(ips.split_once('\n')?.1).ok()?;
    let mut out = String::from("macOS crash report:\n");
    let e = &body["exception"];
    out += &format!("Exception: {} {} {}\n", e["type"].as_str().unwrap_or("?"), e["signal"].as_str().unwrap_or(""), e["subtype"].as_str().unwrap_or(""));
    if !body["termination"].is_null() { out += &format!("Termination: {}\n", body["termination"]); }
    if !body["asi"].is_null() { out += &format!("Info: {}\n", body["asi"]); }
    let images = body["usedImages"].as_array().map(Vec::as_slice).unwrap_or_default();
    let frames = |label: &str, frames: &serde_json::Value| -> String {
        let mut s = format!("{label}:\n");
        for (i, f) in frames.as_array().map(Vec::as_slice).unwrap_or_default().iter().take(40).enumerate() {
            let image = f["imageIndex"].as_u64().and_then(|n| images.get(n as usize)).and_then(|m| m["name"].as_str()).unwrap_or("?");
            let at = match f["symbol"].as_str() {
                Some(sym) => format!("{sym} + {}", f["symbolLocation"].as_u64().unwrap_or(0)),
                None => format!("+0x{:x}", f["imageOffset"].as_u64().unwrap_or(0)),
            };
            s += &format!("  {i:2} {image}  {at}\n");
        }
        s
    };
    if !body["lastExceptionBacktrace"].is_null() { out += &frames("Exception backtrace", &body["lastExceptionBacktrace"]); }
    let n = body["faultingThread"].as_u64()? as usize;
    let thread = &body["threads"][n];
    let name = thread["name"].as_str().or(thread["queue"].as_str()).unwrap_or("?");
    out += &frames(&format!("Crashed thread {n} ({name})"), &thread["frames"]);
    // The images of the frames without a symbol (our stripped binary): the UUID finds the build's dSYM, the arch picks its slice.
    let mut unnamed: Vec<u64> = [&body["lastExceptionBacktrace"], &thread["frames"]].iter()
        .flat_map(|f| f.as_array().map(Vec::as_slice).unwrap_or_default())
        .filter(|f| f["symbol"].is_null())
        .filter_map(|f| f["imageIndex"].as_u64())
        .collect();
    unnamed.sort_unstable();
    unnamed.dedup();
    for m in unnamed.iter().filter_map(|&n| images.get(n as usize)) {
        out += &format!("Image {}: arch {} UUID {} base 0x{:x}\n", m["name"].as_str().unwrap_or("?"), m["arch"].as_str().unwrap_or("?"),
            m["uuid"].as_str().unwrap_or("?"), m["base"].as_u64().unwrap_or(0));
    }
    Some(out)
}

/// The last [max] bytes of [text] or fewer, from the start of a line.
pub fn tail(text: &str, max: usize) -> &str {
    if text.len() <= max { return text; }
    let mut cut = text.len() - max;
    while !text.is_char_boundary(cut) { cut += 1; }
    let rest = &text[cut..];
    rest.find('\n').map_or(rest, |i| &rest[i + 1..])
}

/// Appends one line to `log.txt`.
pub fn line(text: &str) {
    let mut live = LIVE.lock().unwrap();
    let Some(f) = live.as_mut() else { return };
    let n = text.len() as u64 + 1;
    if LIVE_BYTES.fetch_add(n, Ordering::Relaxed) + n > LOG_LIMIT {
        // The file has no append mode: the cut also moves the write position back to the start.
        use std::io::Seek;
        let _ = f.set_len(0);
        let _ = f.rewind();
        LIVE_BYTES.store(n, Ordering::Relaxed);
    }
    let _ = writeln!(f, "{text}");
}

/// A crash record waits: the start opens the main window even with `--tray`.
pub fn has_pending() -> bool { PENDING.lock().unwrap().is_some() }

/// The last run's crash, once: (text, path of the saved file).
pub fn take_pending() -> Option<(String, String)> { PENDING.lock().unwrap().take() }

/// An access violation in WinRT, WebView2 or the Win32 code ends the app with no panic.
#[cfg(windows)]
mod exceptions {
    use std::io::Write;
    use windows_sys::Win32::System::Diagnostics::Debug::{SetUnhandledExceptionFilter, EXCEPTION_POINTERS};
    use windows_sys::Win32::System::LibraryLoader::{GetModuleFileNameW, GetModuleHandleExW, GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT};

    // SAFETY: the filter has the type Windows calls.
    pub fn install() { unsafe { SetUnhandledExceptionFilter(Some(on_exception)); } }

    /// Writes the code and the module with the offset in it, then lets Windows end the app as usual.
    unsafe extern "system" fn on_exception(info: *const EXCEPTION_POINTERS) -> i32 {
        const CONTINUE_SEARCH: i32 = 0;
        if info.is_null() || (*info).ExceptionRecord.is_null() { return CONTINUE_SEARCH; }
        let (code, at) = ((*(*info).ExceptionRecord).ExceptionCode, (*(*info).ExceptionRecord).ExceptionAddress);
        let mut module = std::ptr::null_mut();
        let mut path = [0u16; 260];
        let flags = GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT;
        let n = if GetModuleHandleExW(flags, at as *const u16, &mut module) != 0 { GetModuleFileNameW(module, path.as_mut_ptr(), 260) as usize } else { 0 };
        // The file name only: the path has the user's name.
        let start = path[..n].iter().rposition(|&c| c == u16::from(b'\\')).map_or(0, |i| i + 1);
        if let Some(mut f) = super::CRASH.get() {
            let _ = writeln!(f, "QuickBuds {} crash: exception 0x{:08X} at {}+0x{:x}", env!("CARGO_PKG_VERSION"), code as u32,
                String::from_utf16_lossy(&path[start..n]), (at as usize).wrapping_sub(module as usize));
        }
        CONTINUE_SEARCH
    }
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
mod signals {
    use std::os::fd::AsRawFd;
    use std::sync::atomic::{AtomicI32, Ordering};
    use std::sync::OnceLock;

    const SIGNALS: [(libc::c_int, &[u8]); 5] = [
        (libc::SIGSEGV, b"QuickBuds crash: signal SIGSEGV\n"),
        (libc::SIGBUS, b"QuickBuds crash: signal SIGBUS\n"),
        (libc::SIGILL, b"QuickBuds crash: signal SIGILL\n"),
        (libc::SIGFPE, b"QuickBuds crash: signal SIGFPE\n"),
        (libc::SIGABRT, b"QuickBuds crash: signal SIGABRT\n"),
    ];
    static FD: AtomicI32 = AtomicI32::new(-1);
    /// The handlers before ours: Rust's stack overflow check, or the default.
    static OLD: OnceLock<Vec<(libc::c_int, libc::sigaction)>> = OnceLock::new();

    pub fn install() {
        let Some(f) = super::CRASH.get() else { return };
        FD.store(f.as_raw_fd(), Ordering::Relaxed);
        let mut old = Vec::new();
        for (sig, _) in SIGNALS {
            // SAFETY: zeroed sigaction structs, filled before the call; the handler is async-signal-safe.
            unsafe {
                let mut sa: libc::sigaction = std::mem::zeroed();
                sa.sa_sigaction = on_signal as extern "C" fn(libc::c_int) as libc::sighandler_t;
                // The alternate stack: a stack overflow cannot run a handler on the full stack.
                sa.sa_flags = libc::SA_ONSTACK;
                libc::sigemptyset(&mut sa.sa_mask);
                let mut prev: libc::sigaction = std::mem::zeroed();
                if libc::sigaction(sig, &sa, &mut prev) == 0 { old.push((sig, prev)); }
            }
        }
        let _ = OLD.set(old);
    }

    /// Writes the signal name, puts the earlier handler back and returns. A fault runs again into that handler;
    /// `abort` raises SIGABRT again with the default action. Only `write` and `sigaction`: both are async-signal-safe.
    extern "C" fn on_signal(sig: libc::c_int) {
        let fd = FD.load(Ordering::Relaxed);
        if let Some((_, msg)) = SIGNALS.iter().find(|(s, _)| *s == sig) {
            // SAFETY: a valid fd and a static buffer.
            if fd >= 0 { unsafe { libc::write(fd, msg.as_ptr().cast(), msg.len()); } }
        }
        if let Some((_, prev)) = OLD.get().and_then(|v| v.iter().find(|(s, _)| *s == sig)) {
            // SAFETY: the action saved by `install`.
            unsafe { libc::sigaction(sig, prev, std::ptr::null_mut()); }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{ips_digest, record, tail};

    #[test]
    fn ips_digest_names_the_crashed_frames() {
        let ips = r#"{"app_name":"QuickBuds","bug_type":"309"}
{"exception":{"type":"EXC_BAD_ACCESS","signal":"SIGSEGV","subtype":"KERN_INVALID_ADDRESS at 0x10"},
 "faultingThread":1,
 "usedImages":[{"name":"QuickBuds","path":"/Applications/QuickBuds.app/Contents/MacOS/QuickBuds","arch":"arm64","uuid":"0a1b2c3d-0000-4000-8000-000000000001","base":4294967296},{"name":"libobjc.A.dylib","arch":"arm64","uuid":"ffff"}],
 "threads":[{"frames":[]},{"name":"QuickBuds.IOBluetooth","frames":[
   {"imageIndex":1,"imageOffset":28,"symbol":"objc_msgSend","symbolLocation":28},
   {"imageIndex":0,"imageOffset":4660}]}]}"#;
        let d = ips_digest(ips).unwrap();
        assert!(d.contains("EXC_BAD_ACCESS SIGSEGV KERN_INVALID_ADDRESS at 0x10"));
        assert!(d.contains("Crashed thread 1 (QuickBuds.IOBluetooth)"));
        assert!(d.contains("0 libobjc.A.dylib  objc_msgSend + 28"));
        assert!(d.contains("1 QuickBuds  +0x1234"));
        assert!(d.contains("Image QuickBuds: arch arm64 UUID 0a1b2c3d-0000-4000-8000-000000000001 base 0x100000000\n"));
        assert!(!d.contains("Image libobjc"));
        assert!(!d.contains("/Applications"));
        assert_eq!(ips_digest("not json"), None);
    }

    #[test]
    fn record_puts_the_system_report_between_the_crash_and_the_log() {
        assert_eq!(record("crash: signal SIGSEGV\n", Some("macOS crash report:\nx\n"), "log\n"), "crash: signal SIGSEGV\nmacOS crash report:\nx\nlog\n");
        assert_eq!(record("crash: signal SIGSEGV\n", None, "log\n"), "crash: signal SIGSEGV\nlog\n");
    }

    #[test]
    fn tail_keeps_whole_lines_from_the_end() {
        assert_eq!(tail("abc\ndef\n", 100), "abc\ndef\n");
        assert_eq!(tail("abc\ndef\nghi\n", 6), "ghi\n");
        // The cut lands inside "é": it moves to the next character, then to the next line.
        assert_eq!(tail("ééé\nxy\n", 5), "xy\n");
    }
}
