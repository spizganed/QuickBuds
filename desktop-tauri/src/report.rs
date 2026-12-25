//! The report path for Feedback and Test my earbuds: header, scrubbed packet log, preview, Worker post.

use crate::session::{Line, Snapshot, LOG};
use crate::types::*;
use std::io::Write;
use std::process::Stdio;

const WORKER: &str = "https://quickbuds-report.spizganed.workers.dev/report";
/// The Category options, in the Worker's own words; it drops any other value (report-worker/src/index.js).
pub const CATEGORIES: [&str; 6] = ["UI", "Lag", "Connection", "Feature not working", "Battery", "Other"];

/// The first line of a sent or exported log: app, computer, system, buds model and firmware. The second: the app style.
pub fn header(s: &Snapshot) -> String {
    let model = s.model.and_then(|m| m["name"].as_str()).unwrap_or(if s.name.is_empty() { "unknown buds" } else { s.name.as_str() });
    let id = s.model.and_then(|m| m["id"].as_str()).unwrap_or("?");
    format!("{} | {model} ({id}) firmware {}\nSettings: style {}", app_header(), s.firmware.as_deref().unwrap_or("?"),
        crate::load_settings()["style"].as_str().unwrap_or("?"))
}

/// App, computer and system: the first line of `log.txt` (`crash.rs`), before any buds are known.
pub fn app_header() -> String { format!("QuickBuds {} | {} | {}", env!("CARGO_PKG_VERSION"), computer(), system()) }

#[cfg(target_os = "linux")]
fn computer() -> String {
    let read = |f: &str| std::fs::read_to_string(format!("/sys/class/dmi/id/{f}")).map(|s| s.trim().to_string()).unwrap_or_default();
    format!("{} {}", read("sys_vendor"), read("product_name")).trim().to_string()
}

#[cfg(target_os = "linux")]
fn system() -> String {
    let os = std::fs::read_to_string("/etc/os-release").unwrap_or_default();
    let name = os.lines().find_map(|l| l.strip_prefix("PRETTY_NAME=")).unwrap_or("Linux").trim_matches('"').to_string();
    let kernel = std::fs::read_to_string("/proc/sys/kernel/osrelease").unwrap_or_default();
    format!("{name} (kernel {})", kernel.trim())
}

#[cfg(target_os = "macos")]
fn computer() -> String {
    let out = crate::update::quiet("sysctl").args(["-n", "hw.model"]).output();
    out.ok().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).filter(|s| !s.is_empty()).unwrap_or_else(|| "Mac".into())
}

#[cfg(target_os = "macos")]
fn system() -> String {
    let ver = crate::update::quiet("sw_vers").arg("-productVersion").output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default();
    let kern = crate::update::quiet("uname").arg("-r").output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default();
    format!("macOS {} (Darwin {})", ver, kern).trim().to_string()
}

/// Maker and model from the BIOS keys (`reg` ships with Windows).
#[cfg(windows)]
fn computer() -> String {
    let out = crate::update::quiet("reg").args(["query", r"HKLM\HARDWARE\DESCRIPTION\System\BIOS"]).output();
    let text = out.map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default();
    let value = |k: &str| text.lines().find(|l| l.trim_start().starts_with(k))
        .and_then(|l| l.split("REG_SZ").nth(1)).map(|v| v.trim().to_string()).unwrap_or_default();
    format!("{} {}", value("SystemManufacturer"), value("SystemProductName")).trim().to_string()
}

#[cfg(windows)]
fn system() -> String {
    let out = crate::update::quiet("cmd").args(["/c", "ver"]).output();
    out.map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_else(|_| "Windows".into())
}

/// This computer's own name, which the Bluetooth adapter and the buds' device list carry.
fn host() -> Option<String> {
    #[cfg(windows)]
    let name = std::env::var("COMPUTERNAME").ok();
    #[cfg(target_os = "macos")]
    let name = {
        let mut buf = [0u8; 256];
        let ok = unsafe { libc::gethostname(buf.as_mut_ptr().cast(), buf.len()) } == 0;
        if ok {
            let end = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
            String::from_utf8(buf[..end].to_vec()).ok()
        } else { None }
    };
    #[cfg(target_os = "linux")]
    let name = std::fs::read_to_string("/etc/hostname").ok().map(|s| s.trim().to_string());
    name.filter(|n| n.len() >= 3)
}

/// Device list and device manager packets (OPPO-PROTOCOL.md section 19) hold addresses and names: only the header stays.
/// The `0x0204` push carries them in sub `06` (device list) and sub `F2` (connected-devices info).
fn device_bytes(l: &Line) -> bool {
    if l.bytes.len() < 10 || l.bytes[0] != 0xAA { return soundcore_device_bytes(&l.bytes); }
    let pl = payload_of(&l.bytes);
    // A batch reply can hold the device list; each answer is also a line of its own. `0x040B` is realme Link's device action: `01 <MAC> <action>`.
    matches!(cmd_of(&l.bytes), 0x8112 | 0x0429 | 0x8132 | 0x040B | 0x812F)
        || (cmd_of(&l.bytes) == EVT_PUSH && matches!(pl.first(), Some(&0x06) | Some(&0xF2)))
}

/// A Soundcore frame (SOUNDCORE-PROTOCOL.md section 2: direction 5 bytes, command 2, length 2) with device data: the
/// device list `0b 01`, and connect, disconnect, forget `0b 82`, `0b 81`, `0b 83` (an address).
fn soundcore_device_bytes(b: &[u8]) -> bool {
    b.len() > SC_HEAD && (b[..5] == [0x08, 0xEE, 0, 0, 0] || b[..5] == [0x09, 0xFF, 0, 0, 1])
        && b[5] == 0x0B && matches!(b[6], 0x01 | 0x81 | 0x82 | 0x83)
}

const SC_HEAD: usize = 9;

/// The log as sent: header, the last [RECORD_LOG](crate::crash::RECORD_LOG) bytes of lines, without addresses, device data or this
/// computer's name. The Worker cuts a longer log from the start, and the header with it.
pub fn log_text(s: &Snapshot) -> String {
    scrub(header(s) + "\n" + crate::crash::tail(&lines(&LOG.lock().unwrap()), crate::crash::RECORD_LOG))
}

fn lines(log: &[Line]) -> String { log.iter().map(|l| line_text(l) + "\n").collect() }

/// One log line as sent: a device list packet keeps only its header.
pub fn line_text(l: &Line) -> String {
    if device_bytes(l) {
        let head = if l.bytes[0] == 0xAA { l.bytes.len() - payload_of(&l.bytes).len() } else { SC_HEAD };
        format!("{} {} {} [device data removed]", l.at, l.dir, hex(&l.bytes[..head]))
    } else {
        crate::devlog::raw(l)
    }
}

/// Addresses and this computer's name out of [text].
pub fn scrub(text: String) -> String {
    let text = scrub_macs(&text);
    match host() { Some(h) => text.replace(&h, "[this computer]"), None => text }
}

/// `AA:BB:CC:DD:EE:FF` (or with `-`) -> `XX:XX:XX:XX:XX:XX`.
fn scrub_macs(s: &str) -> String {
    let b = s.as_bytes();
    let is_mac = |i: usize| i + 17 <= b.len()
        && (0..6).all(|k| b[i + 3 * k].is_ascii_hexdigit() && b[i + 3 * k + 1].is_ascii_hexdigit())
        && (0..5).all(|k| b[i + 3 * k + 2] == b':' || b[i + 3 * k + 2] == b'-')
        && (i == 0 || !b[i - 1].is_ascii_alphanumeric())
        && (i + 17 == b.len() || !b[i + 17].is_ascii_alphanumeric());
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < b.len() {
        if is_mac(i) { out += "XX:XX:XX:XX:XX:XX"; i += 17; continue; }
        let ch = s[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

/// One report; [Draft::log] is None when the person turned it off.
pub(crate) struct Draft {
    pub model: String,
    pub categories: Vec<&'static str>,
    pub description: String,
    pub log: Option<String>,
    pub crash: bool,
}

/// What the person reads before Send: one block per field, the log last.
pub fn preview(d: &Draft) -> String {
    let mut blocks = vec![format!("Model:\n{}", d.model)];
    if !d.categories.is_empty() { blocks.push(format!("Category:\n{}", d.categories.join(", "))); }
    blocks.push(format!("Description:\n{}", d.description));
    if let Some(log) = &d.log { blocks.push(format!("Log:\n{log}")); }
    blocks.join("\n\n")
}

/// Posts [body] to [url] through `curl`'s standard input. The answer code (0: no connection) and text.
fn post(url: &str, body: &str) -> (u16, String) {
    let child = crate::update::quiet("curl")
        .args(["-sS", "--max-time", "30", "-w", "\n%{http_code}", "-H", "Content-Type: application/json; charset=UTF-8", "--data-binary", "@-", url])
        .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn();
    let Ok(mut child) = child else { return (0, String::new()) };
    if child.stdin.take().map(|mut i| i.write_all(body.as_bytes())).is_none() { return (0, String::new()); }
    let out = child.wait_with_output().map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default();
    let (text, code) = out.rsplit_once('\n').unwrap_or(("", out.as_str()));
    (code.trim().parse().unwrap_or(0), text.to_string())
}

/// A random version 4 UUID. `RandomState` is seeded by the system's random source: two of them give 128 random bits, with no extra crate.
fn new_id() -> String {
    use std::hash::{BuildHasher, Hasher};
    let r = |_: u8| std::collections::hash_map::RandomState::new().build_hasher().finish();
    let (a, b) = (r(0), r(1));
    format!("{:08x}-{:04x}-4{:03x}-{:04x}-{:012x}", (a >> 32) as u32, (a >> 16) as u16, (a & 0xfff) as u16,
        0x8000 | (b >> 48) as u16 & 0x3fff, b & 0xffff_ffff_ffff)
}

/// The install ID: a random UUID made on the first start and kept in `settings.json` ("app_id"). It ties to no device,
/// account or address. Sent with the daily ping and with a problem report. Delete the key to get a new one.
pub fn app_id() -> String {
    if let Some(id) = crate::load_settings()["app_id"].as_str() { return id.to_string(); }
    let id = new_id();
    crate::save_setting("app_id", id.clone().into());
    id
}

/// Posts [d] to the Worker.
/// Returns (sent, the Worker's answer text when it refused the report).
pub fn send(d: Draft) -> (bool, Option<String>) {
    let json = serde_json::json!({
        "app": format!("QuickBuds {} {}", env!("CARGO_PKG_VERSION"), if cfg!(windows) { "Windows" } else if cfg!(target_os = "macos") { "macOS" } else { "Linux" }),
        "model": d.model, "categories": d.categories, "description": d.description, "log": d.log, "crash": d.crash,
        "id": app_id(),
    });
    let (code, text) = post(WORKER, &json.to_string());
    let message = serde_json::from_str::<serde_json::Value>(&text).ok()
        .and_then(|v| v["message"].as_str().map(String::from));
    (code == 200, if code == 200 { None } else { message })
}

/// A model name from the list, any case.
pub fn known(model: &str) -> bool {
    // As the Worker's list (`report-worker/src/known.js`): the OPPO family and Soundcore.
    models().iter().chain(soundcore_models()).any(|m| m["name"].as_str().is_some_and(|n| n.eq_ignore_ascii_case(model)))
}

/// Posts [body] to the Worker route `report` or `ping`.
pub fn post_to(route: &str, body: &str) -> (u16, String) { post(&WORKER.replace("/report", &format!("/{route}")), body) }

#[cfg(test)]
mod tests {
    use super::*;

    fn line(dir: &'static str, bytes: Vec<u8>) -> Line { Line { at: "12:00:00.000".into(), dir, bytes, human: None } }

    #[test]
    fn known_takes_soundcore_models() {
        assert!(known("Soundcore Q20i") && known("OnePlus Buds 4") && !known("Some Buds"));
    }

    #[test]
    fn device_frames_keep_only_their_header() {
        let mac = [0x11, 0x22, 0x33, 0x44, 0x55, 0x66];
        // realme Link device action `0x040B 01 <MAC> 02`.
        let t = line_text(&line("TX", build_packet(0x040B, 5, &[&[1u8][..], &mac, &[2]].concat())));
        assert!(t.ends_with("[device data removed]") && !t.contains("11 22 33"), "{t}");
        // A batch reply that answers `0x0112`.
        let t = line_text(&line("RX", build_packet(0x812F, 5, &[&[0u8, 1, 0x12, 0x01, 8, 0, 0, 1][..], &mac].concat())));
        assert!(t.ends_with("[device data removed]") && !t.contains("11 22 33"), "{t}");
        // Soundcore forget `0b 83 <MAC>`, then the checksum.
        let sc = [&[0x08, 0xEE, 0, 0, 0, 0x0B, 0x83, 16, 0][..], &mac, &[0x77]].concat();
        let t = line_text(&line("TX", sc));
        assert!(t.ends_with("08 EE 00 00 00 0B 83 10 00 [device data removed]"), "{t}");
        // Other Soundcore frames stay whole.
        let state = vec![0x09, 0xFF, 0, 0, 1, 0x01, 0x01, 11, 0, 5, 0x1A];
        assert!(!line_text(&line("RX", state)).contains("removed"));
    }

    #[test]
    fn a_line_has_the_phone_logs_form() {
        let mut l = line("TX", vec![0xAA, 7, 0, 0, 6, 1, 5, 0, 0]);
        l.human = Some("Query battery".into());
        assert_eq!(line_text(&l), "12:00:00.000 TX: AA 07 00 00 06 01 05 00 00 (Query battery)");
    }
}
