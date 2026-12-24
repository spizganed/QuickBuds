//! App update from GitHub releases, like the phone's: check on start, then replace the binary in place.
//! `curl` and `tar` do the work (both ship with Windows 10+ and practically every Linux), so no HTTP or
//! archive crate. An AppImage swaps the AppImage file itself (`$APPIMAGE`), as it is the whole app. A binary in a
//! folder we cannot write (a package, `/usr/bin`) is never touched: the release page is offered instead.
//! macOS: the app bundle from the DMG takes the place of the running one ([install_bundle]).

use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::Command;

const WORKER: &str = "https://quickbuds-report.spizganed.workers.dev/latest";
const API: &str = "https://api.github.com/repos/spizganed/QuickBuds/releases?per_page=30";
pub const PAGE: &str = "https://github.com/spizganed/QuickBuds/releases/latest";

/// The AppImage this process runs from: its runtime sets `APPIMAGE` to the file's path.
fn appimage() -> Option<PathBuf> { if cfg!(windows) { None } else { std::env::var_os("APPIMAGE").map(PathBuf::from) } }

/// The release file this build updates from: an installed Windows copy takes the installer, a portable one the zip.
fn asset() -> &'static str {
    if installed() { "-windows-x64-setup.exe" } else if cfg!(windows) { "-windows-x64.zip" }
    else if cfg!(target_os = "macos") { "-macos.dmg" } else { "-linux-x64.AppImage" }
}

/// Windows: the installer (packaging/windows/quickbuds.iss) put this copy in place. Its uninstaller sits beside it.
fn installed() -> bool {
    cfg!(windows) && exe().and_then(|e| e.parent().map(|d| d.join("unins000.exe").is_file())).unwrap_or(false)
}

pub struct Release { pub version: String, pub url: String, pub sums: Option<String>, pub notes: String }

pub fn quiet(cmd: &str) -> Command {
    #[allow(unused_mut)]
    let mut c = Command::new(cmd);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW: no console flashing up
    }
    c
}

fn curl(args: &[&str]) -> Result<Vec<u8>, String> {
    let out = quiet("curl").args(["-fsSL", "--max-time", "120"]).args(args).output()
        .map_err(|e| format!("curl: {e}"))?;
    if out.status.success() { Ok(out.stdout) } else { Err(String::from_utf8_lossy(&out.stderr).trim().to_string()) }
}

/// "4.3.1" from "v4.3.1" or "desktop-v4.3.1"; `None` for any other tag.
fn version_of(tag: &str) -> Option<&str> { tag.strip_prefix("desktop-v").or_else(|| tag.strip_prefix('v')) }

/// "6.4.0-beta.2" → [6, 4, 0, 2]; a stable "6.4.0" → [6, 4, 0, MAX], so it sorts above its betas.
/// Other suffixes ("-debug") count as stable.
fn parts(v: &str) -> Vec<u32> {
    let (num, pre) = v.split_once('-').unwrap_or((v, ""));
    let mut p: Vec<u32> = num.split('.').map(|x| x.parse().unwrap_or(0)).collect();
    p.resize(3.max(p.len()), 0);
    p.push(pre.strip_prefix("beta").map(|b| b.trim_start_matches('.')).and_then(|b| b.parse().ok()).unwrap_or(u32::MAX));
    p
}

pub fn newer(remote: &str, local: &str) -> bool { parts(remote) > parts(local) }

/// True for a beta version ("6.4.0-beta.1").
pub fn is_beta(v: &str) -> bool { parts(v).last() != Some(&u32::MAX) }

/// The newest release that carries this platform's archive. Stable: the Worker answers one release; when it
/// fails or that release has no archive for this platform, GitHub answers once. Beta: GitHub answers the list,
/// pre-releases included; when GitHub fails, the stable path answers.
pub fn latest(beta: bool) -> Result<Release, String> {
    let list = || -> Result<Value, String> {
        serde_json::from_slice(&curl(&["-H", "Accept: application/vnd.github+json", API])?).map_err(|e| e.to_string())
    };
    if beta {
        match list() {
            Ok(l) => if let Some(r) = pick(&l, asset(), true) { return Ok(r); },
            Err(e) => eprintln!("update: beta list failed: {e}"),
        }
    }
    let one = curl(&[WORKER]).and_then(|b| serde_json::from_slice::<Value>(&b).map_err(|e| e.to_string()));
    if let Ok(r) = one {
        if let Some(r) = pick_one(&r, asset(), false) { return Ok(r); }
    }
    pick(&list()?, asset(), false).ok_or_else(|| "no release found".into())
}

/// One release, when it is public and carries this platform's archive. A pre-release counts only when `beta`.
fn pick_one(r: &Value, asset: &str, beta: bool) -> Option<Release> {
    if r["draft"] == true || (r["prerelease"] == true && !beta) { return None; }
    let version = version_of(r["tag_name"].as_str()?)?.to_string();
    let urls: Vec<&str> = r["assets"].as_array()?.iter().filter_map(|a| a["browser_download_url"].as_str()).collect();
    let url = urls.iter().find(|u| u.ends_with(asset))?.to_string();
    let sums = urls.iter().find(|u| u.ends_with("SHA256SUMS")).map(|u| u.to_string());
    let notes = r["body"].as_str().unwrap_or("").trim().to_string();
    Some(Release { version, url, sums, notes })
}

fn pick(list: &Value, asset: &str, beta: bool) -> Option<Release> {
    list.as_array()?.iter()
        .filter_map(|r| pick_one(r, asset, beta))
        .max_by(|a, b| parts(&a.version).cmp(&parts(&b.version)))
}

/// The file an update replaces: the AppImage, else the running binary.
fn exe() -> Option<PathBuf> { appimage().or_else(|| std::env::current_exe().ok())?.canonicalize().ok() }

fn old(exe: &Path) -> PathBuf { exe.with_extension("old") }

/// macOS: the app bundle of the binary `QuickBuds.app/Contents/MacOS/quickbuds`, when it can be replaced. None in the
/// mounted DMG, and in the read-only copy macOS starts a downloaded app from until it is moved (App Translocation).
fn bundle_of(exe: &Path) -> Option<PathBuf> {
    let b = exe.ancestors().nth(3)?;
    let path = b.to_string_lossy();
    (b.extension()? == "app" && !path.starts_with("/Volumes/") && !path.contains("/AppTranslocation/")).then(|| b.to_path_buf())
}

/// What an update replaces: the app bundle on macOS, else the running binary.
fn target() -> Option<PathBuf> { if cfg!(target_os = "macos") { bundle_of(&exe()?) } else { exe() } }

/// Whether [install] can replace the running app: its folder is writable. On Linux only an AppImage updates itself.
pub fn can_install() -> bool {
    if cfg!(target_os = "linux") && appimage().is_none() { return false; }
    let Some(dir) = target().and_then(|e| e.parent().map(Path::to_path_buf)) else { return false };
    let probe = dir.join(".quickbuds-write-test");
    let ok = std::fs::write(&probe, b"").is_ok();
    let _ = std::fs::remove_file(probe);
    ok
}

/// Leftovers of the last update; run on start.
pub fn clean_up() {
    if let Some(e) = target() {
        let _ = if cfg!(target_os = "macos") { std::fs::remove_dir_all(old(&e)) } else { std::fs::remove_file(old(&e)) };
        if let Some(dir) = e.parent() { let _ = std::fs::remove_dir_all(dir.join(".quickbuds-update")); }
    }
}

fn find(dir: &Path, name: &std::ffi::OsStr) -> Option<PathBuf> {
    for e in std::fs::read_dir(dir).ok()?.flatten() {
        let p = e.path();
        if p.is_dir() { if let Some(f) = find(&p, name) { return Some(f); } } else if p.file_name() == Some(name) { return Some(p); }
    }
    None
}

/// The last part of a download URL: the file name `SHA256SUMS` lists.
fn file_name(url: &str) -> &str { url.rsplit('/').next().unwrap_or(url) }

/// Checks `path` against the `SHA256SUMS` text. A missing line is an error.
fn verify(path: &Path, url: &str, sums: &str) -> Result<(), String> {
    let name = file_name(url);
    let want = sums.lines().find_map(|l| {
        let mut f = l.split_whitespace();
        let sum = f.next()?;
        (f.next()?.trim_start_matches('*') == name).then_some(sum)
    }).ok_or_else(|| format!("SHA256SUMS has no line for {name}."))?;
    let got = hex(&sha256(&std::fs::read(path).map_err(|e| e.to_string())?));
    if got.eq_ignore_ascii_case(want) { Ok(()) }
    else { Err("The download does not match SHA256SUMS. QuickBuds kept this version.".into()) }
}

fn hex(b: &[u8]) -> String { b.iter().map(|x| format!("{x:02x}")).collect() }

/// SHA-256 (FIPS 180-4). The standard library has no hash and `sha2` is not a dependency.
fn sha256(data: &[u8]) -> [u8; 32] {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
        0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
        0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
        0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
        0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
        0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
        0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
    ];
    let mut h: [u32; 8] = [0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19];
    let mut msg = data.to_vec();
    msg.push(0x80);
    while msg.len() % 64 != 56 { msg.push(0); }
    msg.extend_from_slice(&((data.len() as u64).wrapping_mul(8)).to_be_bytes());
    for chunk in msg.chunks_exact(64) {
        let mut w = [0u32; 64];
        for i in 0..16 { w[i] = u32::from_be_bytes([chunk[4 * i], chunk[4 * i + 1], chunk[4 * i + 2], chunk[4 * i + 3]]); }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ (!e & g);
            let t1 = hh.wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g; g = f; f = e; e = d.wrapping_add(t1);
            d = c; c = b; b = a; a = t1.wrapping_add(t2);
        }
        for (x, y) in h.iter_mut().zip([a, b, c, d, e, f, g, hh]) { *x = x.wrapping_add(y); }
    }
    let mut out = [0u8; 32];
    for (i, v) in h.iter().enumerate() { out[4 * i..4 * i + 4].copy_from_slice(&v.to_be_bytes()); }
    out
}

/// The size of the file at `url` (after redirects), 0 when the server does not say.
fn size_of(url: &str) -> u64 {
    curl(&["-I", url]).ok().and_then(|h| {
        String::from_utf8_lossy(&h).lines().rev()
            .find_map(|l| l.to_ascii_lowercase().strip_prefix("content-length:").and_then(|v| v.trim().parse().ok()))
    }).unwrap_or(0)
}

/// Downloads `url` to `path`; `progress(done, total)` runs about 10 times a second.
fn download(url: &str, path: &Path, progress: &dyn Fn(u64, u64)) -> Result<(), String> {
    let total = size_of(url);
    let mut child = quiet("curl").args(["-fsSL", "--max-time", "600", "-o"]).arg(path).arg(url)
        .stderr(std::process::Stdio::piped()).spawn().map_err(|e| format!("curl: {e}"))?;
    loop {
        if let Some(st) = child.try_wait().map_err(|e| e.to_string())? {
            if !st.success() {
                let mut err = String::new();
                if let Some(mut e) = child.stderr.take() { let _ = std::io::Read::read_to_string(&mut e, &mut err); }
                return Err(err.trim().to_string());
            }
            progress(total.max(1), total.max(1));
            return Ok(());
        }
        progress(std::fs::metadata(path).map(|m| m.len()).unwrap_or(0), total);
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
}

/// Downloads `r`, swaps the binary (a running one can be renamed on both systems) and starts the new one.
/// The caller quits right after. The download must match the release's `SHA256SUMS`.
pub fn install(r: &Release, progress: &dyn Fn(u64, u64)) -> Result<(), String> {
    let exe = target().ok_or("cannot find the running binary")?;
    if cfg!(target_os = "macos") { return install_bundle(r, &exe, progress); }
    let dir = exe.parent().ok_or("no folder")?;
    let sums_url = r.sums.as_deref().ok_or("This release has no SHA256SUMS file. Update stopped.")?;
    let sums = String::from_utf8_lossy(&curl(&[sums_url])?).into_owned();
    let tmp = dir.join(".quickbuds-update");
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).map_err(|e| e.to_string())?;
    if installed() {
        // The installer replaces the program, keeps the uninstall entry at the new version, and starts the new app.
        let setup = tmp.join("setup.exe");
        download(&r.url, &setup, progress)?;
        verify(&setup, &r.url, &sums)?;
        quiet(setup.to_str().ok_or("path")?).args(["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART"])
            .spawn().map_err(|e| e.to_string())?;
        return Ok(());
    }
    let new = if appimage().is_some() {
        let new = tmp.join("QuickBuds.AppImage");
        download(&r.url, &new, progress)?;
        verify(&new, &r.url, &sums)?;
        #[cfg(unix)]
        std::fs::set_permissions(&new, std::os::unix::fs::PermissionsExt::from_mode(0o755)).map_err(|e| e.to_string())?;
        new
    } else {
        let archive = tmp.join("update.zip");
        download(&r.url, &archive, progress)?;
        verify(&archive, &r.url, &sums)?;
        let ok = quiet("tar").arg("-xf").arg(&archive).arg("-C").arg(&tmp).status().map_err(|e| format!("tar: {e}"))?;
        if !ok.success() { return Err("could not unpack the download".into()); }
        find(&tmp, exe.file_name().ok_or("name")?).ok_or("the download has no QuickBuds binary")?
    };
    let _ = std::fs::remove_file(old(&exe));
    std::fs::rename(&exe, old(&exe)).map_err(|e| e.to_string())?;
    if let Err(e) = std::fs::rename(&new, &exe) {
        let _ = std::fs::rename(old(&exe), &exe);
        return Err(e.to_string());
    }
    let mut start = host(exe.to_str().ok_or("path")?);
    // The old copy still runs for a moment: the new one waits for the single-instance port (main.rs).
    start.arg("--after-update");
    // Its own process group: it outlives whatever started the old one (a terminal, a launcher).
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut start, 0);
    start.spawn().map_err(|e| e.to_string())?;
    Ok(())
}

/// macOS: downloads the DMG, checks it, copies the app out of it beside `bundle`, and swaps the two bundles. The old one
/// stays as `QuickBuds.old` until the next start. macOS can refuse the swap (App Management): the old app then stays.
fn install_bundle(r: &Release, bundle: &Path, progress: &dyn Fn(u64, u64)) -> Result<(), String> {
    let run = |cmd: &str, args: &[&std::ffi::OsStr]| -> Result<(), String> {
        let out = quiet(cmd).args(args).output().map_err(|e| format!("{cmd}: {e}"))?;
        if out.status.success() { Ok(()) } else { Err(format!("{cmd}: {}", String::from_utf8_lossy(&out.stderr).trim())) }
    };
    let sums_url = r.sums.as_deref().ok_or("This release has no SHA256SUMS file. Update stopped.")?;
    let sums = String::from_utf8_lossy(&curl(&[sums_url])?).into_owned();
    // Beside the app: a rename works only inside one volume.
    let tmp = bundle.parent().ok_or("no folder")?.join(".quickbuds-update");
    let _ = std::fs::remove_dir_all(&tmp);
    let volume = tmp.join("volume");
    std::fs::create_dir_all(&volume).map_err(|e| e.to_string())?;
    let dmg = tmp.join("QuickBuds.dmg");
    download(&r.url, &dmg, progress)?;
    verify(&dmg, &r.url, &sums)?;
    let new = tmp.join("QuickBuds.app");
    run("hdiutil", &["attach".as_ref(), "-nobrowse".as_ref(), "-readonly".as_ref(), "-mountpoint".as_ref(), volume.as_os_str(), dmg.as_os_str()])?;
    let copied = run("ditto", &[volume.join("QuickBuds.app").as_os_str(), new.as_os_str()]);
    let _ = run("hdiutil", &["detach".as_ref(), "-force".as_ref(), volume.as_os_str()]);
    copied?;
    run("codesign", &["--verify".as_ref(), "--deep".as_ref(), new.as_os_str()])?;
    let _ = std::fs::remove_dir_all(old(bundle));
    std::fs::rename(bundle, old(bundle)).map_err(|e| e.to_string())?;
    if let Err(e) = std::fs::rename(&new, bundle) {
        let _ = std::fs::rename(old(bundle), bundle);
        return Err(e.to_string());
    }
    // `-n`: the old copy still runs for a moment. The new one waits for the single-instance port (main.rs).
    run("open", &["-n".as_ref(), bundle.as_os_str(), "--args".as_ref(), "--after-update".as_ref()])
}

/// Opens the release page in the browser.
pub fn open_page() { open_url(PAGE); }

/// Opens [url] in the browser.
pub fn open_url(url: &str) {
    let _ = if cfg!(windows) { quiet("explorer").arg(url).spawn() }
        else if cfg!(target_os = "macos") { quiet("open").arg(url).spawn() }
        else { host("xdg-open").arg(url).spawn() };
}

/// A command for a program outside the AppImage: without the GTK paths its AppRun sets for the bundled GTK
/// (linuxdeploy-plugin-gtk), which break the host's GTK programs, a browser for one.
fn host(cmd: &str) -> Command {
    let mut c = quiet(cmd);
    if let Some(dir) = std::env::var_os("APPDIR").filter(|_| appimage().is_some()) {
        for v in ["GTK_DATA_PREFIX", "GTK_THEME", "GDK_BACKEND", "GSETTINGS_SCHEMA_DIR", "GI_TYPELIB_PATH",
            "GTK_EXE_PREFIX", "GTK_PATH", "GTK_IM_MODULE_FILE", "GDK_PIXBUF_MODULE_FILE"] {
            c.env_remove(v);
        }
        let ours = format!("{}/usr/share:", dir.to_string_lossy());
        if let Ok(dirs) = std::env::var("XDG_DATA_DIRS") { c.env("XDG_DATA_DIRS", dirs.replacen(&ours, "", 1)); }
    }
    c
}

#[cfg(test)]
mod download_tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::Mutex;

    /// A server for one file: answers HEAD with the size, GET with the body in slow chunks.
    fn serve(body: Vec<u8>) -> String {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = l.local_addr().unwrap();
        std::thread::spawn(move || {
            for stream in l.incoming() {
                let Ok(mut s) = stream else { continue };
                let mut buf = [0u8; 1024];
                let n = s.read(&mut buf).unwrap_or(0);
                let head = std::str::from_utf8(&buf[..n]).unwrap_or("").starts_with("HEAD");
                let _ = write!(s, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
                if !head {
                    for c in body.chunks(20_000) { let _ = s.write_all(c); let _ = s.flush(); std::thread::sleep(std::time::Duration::from_millis(60)); }
                }
            }
        });
        format!("http://{addr}/QuickBuds-linux-x64.AppImage")
    }

    #[test]
    fn a_beta_sorts_below_its_stable_and_above_the_last_stable() {
        assert!(newer("6.4.0-beta.1", "6.3.0"));
        assert!(newer("6.4.0-beta.2", "6.4.0-beta.1"));
        assert!(newer("6.4.0", "6.4.0-beta.2"));
        assert!(!newer("6.3.0", "6.4.0-beta.1"));
        assert!(!newer("6.3", "6.3.0"));
        assert!(is_beta("6.4.0-beta.1") && !is_beta("6.4.0"));
    }

    #[test]
    fn the_beta_channel_picks_a_pre_release() {
        let a = |tag: &str, pre: bool| serde_json::json!({ "tag_name": tag, "prerelease": pre,
            "assets": [{ "browser_download_url": format!("https://x/{tag}-linux-x64.AppImage") }] });
        let list = serde_json::json!([a("v6.4.0-beta.1", true), a("v6.3.0", false), a("desktop-v6.3.1", false)]);
        assert_eq!(pick(&list, "-linux-x64.AppImage", false).unwrap().version, "6.3.1");
        assert_eq!(pick(&list, "-linux-x64.AppImage", true).unwrap().version, "6.4.0-beta.1");
    }

    #[test]
    fn download_reports_progress_and_writes_the_file() {
        let body: Vec<u8> = (0..200_000u32).map(|i| (i % 251) as u8).collect();
        let url = serve(body.clone());
        assert_eq!(size_of(&url), body.len() as u64);
        let dir = std::env::temp_dir().join(format!("qb-dl-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("file.bin");
        let seen = Mutex::new(Vec::new());
        download(&url, &path, &|done, total| seen.lock().unwrap().push((done, total))).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), body);
        let seen = seen.into_inner().unwrap();
        assert!(seen.iter().any(|&(d, t)| t == 200_000 && d > 0 && d < t), "no partial progress: {seen:?}");
        assert_eq!(*seen.last().unwrap(), (200_000, 200_000));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn download_fails_on_a_refused_connection() {
        let dir = std::env::temp_dir().join(format!("qb-dl-fail-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert!(download("http://127.0.0.1:1/nothing", &dir.join("x"), &|_, _| {}).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(all(test, unix))]
mod install_tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    /// A server with two files: the new AppImage and its SHA256SUMS.
    fn serve(files: Vec<(&'static str, Vec<u8>)>) -> String {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = l.local_addr().unwrap();
        std::thread::spawn(move || {
            for stream in l.incoming() {
                let Ok(mut s) = stream else { continue };
                let mut buf = [0u8; 2048];
                let n = s.read(&mut buf).unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]).into_owned();
                let head = req.starts_with("HEAD");
                let path = req.split_whitespace().nth(1).unwrap_or("/").to_string();
                match files.iter().find(|(name, _)| path.ends_with(name)) {
                    Some((_, body)) => {
                        let _ = write!(s, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
                        if !head { let _ = s.write_all(body); }
                    }
                    None => { let _ = write!(s, "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"); }
                }
            }
        });
        format!("http://{addr}")
    }

    /// The whole update on an AppImage: download, SHA256SUMS check, swap, old file kept, new file started.
    #[test]
    fn installs_a_newer_appimage_and_starts_it() {
        let dir = std::env::temp_dir().join(format!("qb-install-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let marker = dir.join("started");
        let current = dir.join("QuickBuds.AppImage");
        std::fs::write(&current, "#!/bin/sh\necho old\n").unwrap();
        let new_body = format!("#!/bin/sh\necho started > {}\n", marker.display()).into_bytes();
        let name = "QuickBuds-linux-x64.AppImage";
        let sums = format!("{}  {name}\n", hex(&sha256(&new_body))).into_bytes();
        let base = serve(vec![(name, new_body.clone()), ("SHA256SUMS", sums)]);
        std::env::set_var("APPIMAGE", &current);
        let r = Release { version: "9.9.9".into(), url: format!("{base}/{name}"), sums: Some(format!("{base}/SHA256SUMS")), notes: String::new() };
        let seen = std::sync::Mutex::new(0u64);
        install(&r, &|done, _| { let mut m = seen.lock().unwrap(); *m = (*m).max(done); }).unwrap();
        assert_eq!(std::fs::read(&current).unwrap(), new_body, "the AppImage was not replaced");
        assert_eq!(std::fs::read(old(&current.canonicalize().unwrap())).unwrap(), b"#!/bin/sh\necho old\n", "the old file is not kept");
        for _ in 0..50 { if marker.exists() { break; } std::thread::sleep(std::time::Duration::from_millis(100)); }
        assert!(marker.exists(), "the new AppImage did not start");
        assert!(*seen.lock().unwrap() > 0);
        // A download that does not match SHA256SUMS changes nothing.
        let bad = serve(vec![(name, b"#!/bin/sh\necho tampered\n".to_vec()), ("SHA256SUMS", format!("{}  {name}\n", hex(&sha256(b"something else"))).into_bytes())]);
        let before = std::fs::read(&current).unwrap();
        let r2 = Release { version: "9.9.10".into(), url: format!("{bad}/{name}"), sums: Some(format!("{bad}/SHA256SUMS")), notes: String::new() };
        assert!(install(&r2, &|_, _| {}).is_err());
        assert_eq!(std::fs::read(&current).unwrap(), before, "a bad download replaced the file");
        std::env::remove_var("APPIMAGE");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The macOS update with stand-ins for the Mac tools: the bundle is replaced, the old one kept, the new one opened.
    #[test]
    fn swaps_the_mac_bundle_and_opens_it() {
        let dir = std::env::temp_dir().join(format!("qb-mac-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (tools, bundle) = (dir.join("bin"), dir.join("Applications/QuickBuds.app"));
        std::fs::create_dir_all(&tools).unwrap();
        std::fs::create_dir_all(&bundle).unwrap();
        std::fs::write(bundle.join("version"), "old").unwrap();
        let tool = |name: &str, script: &str| {
            let f = tools.join(name);
            std::fs::write(&f, format!("#!/bin/sh\n{script}\n")).unwrap();
            std::fs::set_permissions(&f, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
        };
        // `hdiutil attach` puts an app into the mount point; the link to /Applications is in the real DMG too.
        tool("hdiutil", "[ \"$1\" = attach ] && mkdir \"$5/QuickBuds.app\" && echo new > \"$5/QuickBuds.app/version\" && ln -s / \"$5/Applications\"; [ \"$1\" = detach ] && rm -r \"$3\"; exit 0");
        tool("ditto", "cp -R \"$1\" \"$2\"");
        tool("codesign", "[ -f \"$3/version\" ]");
        tool("open", &format!("printf '%s' \"$*\" > {}", dir.join("opened").display()));
        // In front of PATH: Linux has an `open` of its own. No other test uses these names.
        std::env::set_var("PATH", format!("{}:{}", tools.display(), std::env::var("PATH").unwrap()));
        let name = "QuickBuds9.9.9-macos.dmg";
        let base = serve(vec![(name, b"dmg".to_vec()), ("SHA256SUMS", format!("{}  {name}\n", hex(&sha256(b"dmg"))).into_bytes())]);
        let r = |sums: &str| Release { version: "9.9.9".into(), url: format!("{base}/{name}"), sums: Some(sums.into()), notes: String::new() };
        // No checksum file: nothing changes.
        assert!(install_bundle(&r(&format!("{base}/missing")), &bundle, &|_, _| {}).is_err());
        assert_eq!(std::fs::read_to_string(bundle.join("version")).unwrap(), "old");
        install_bundle(&r(&format!("{base}/SHA256SUMS")), &bundle, &|_, _| {}).unwrap();
        assert_eq!(std::fs::read_to_string(bundle.join("version")).unwrap().trim(), "new");
        assert_eq!(std::fs::read_to_string(dir.join("Applications/QuickBuds.old/version")).unwrap(), "old");
        assert_eq!(std::fs::read_to_string(dir.join("opened")).unwrap().trim(), format!("-n {} --args --after-update", bundle.display()));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_bundle_is_replaced_only_where_it_is_installed() {
        let b = |p: &str| bundle_of(Path::new(p));
        assert_eq!(b("/Applications/QuickBuds.app/Contents/MacOS/quickbuds"), Some("/Applications/QuickBuds.app".into()));
        assert_eq!(b("/Volumes/QuickBuds/QuickBuds.app/Contents/MacOS/quickbuds"), None);
        assert_eq!(b("/private/var/folders/x/AppTranslocation/1-2/d/QuickBuds.app/Contents/MacOS/quickbuds"), None);
        assert_eq!(b("/Users/me/quickbuds"), None);
    }
}
