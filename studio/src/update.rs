//! Automatic updates for a copy of Cuba put there by Cuba's own installer. The Microsoft Store updates
//! its copy itself, and a copy run from anywhere else (a build folder, a USB stick) is left alone.
//!
//! At most once a day, in the background: ask GitHub for the latest release. If it is newer, download
//! its installer and signature, and keep them only if the ed25519 signature checks out against the key
//! built in here. When Cuba closes, that installer runs silently and replaces it.
//!
//! On Linux a copy put there by install.sh works the same way: the download is the .tar.gz, and closing Cuba
//! puts the program inside it in place of the old one. A copy from the .deb belongs to the system, so there
//! Cuba only says that a newer version is out.
//! Nothing about the user or their designs is sent: only a plain request for the latest release.

use std::path::{Path, PathBuf};
use std::sync::mpsc;

const FEED: &str = "https://api.github.com/repos/sikandervsn/cuba/releases/latest";
const ASSET: &str = if cfg!(windows) { "Cuba-Setup-x64.exe" } else { "Cuba-Linux-x64.tar.gz" };
/// Public half of the release-signing key (scripts/sign-update.js signs with the private half).
const KEY: [u8; 32] = [
    0x12, 0xc7, 0xf8, 0x58, 0x57, 0x7a, 0x11, 0x9e, 0xab, 0x17, 0x9f, 0xc9, 0x61, 0xf3, 0xd4, 0x76,
    0x38, 0xaf, 0xb0, 0xee, 0xd2, 0x43, 0xc9, 0x4f, 0x28, 0x41, 0x6a, 0x62, 0xd2, 0x1c, 0x9f, 0xeb,
];
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

pub struct Ready { pub version: String, pub installer: PathBuf }
/// `Out`: a newer version exists, but the system's package manager has to install it.
pub enum Found { Ready(Ready), Out(String), UpToDate, Failed(String) }

fn base() -> Option<PathBuf> { crate::plat::data_dir() }
fn dir() -> Option<PathBuf> { base().map(|b| b.join("update")) }
fn off_path() -> Option<PathBuf> { base().map(|b| b.join("no-auto-update")) }
/// A test feed (a local file or server) instead of GitHub; the signature is still required.
fn test_feed() -> Option<String> { std::env::var("CUBA_UPDATE_FEED").ok().filter(|s| !s.is_empty()) }

pub fn enabled() -> bool { off_path().is_some_and(|p| !p.exists()) }
pub fn set_enabled(on: bool) {
    let Some(p) = off_path() else { return };
    if on { let _ = std::fs::remove_file(p); } else {
        if let Some(d) = p.parent() { let _ = std::fs::create_dir_all(d); }
        let _ = std::fs::write(p, "Delete this file to turn automatic updates back on (or use File > Updates in Cuba).\n");
    }
}

/// Installed from the .deb: Cuba may say what is new, but not replace itself.
pub fn by_system() -> bool { cfg!(target_os = "linux") && std::env::current_exe().is_ok_and(|e| e == Path::new("/usr/bin/cuba")) }

/// The program install.sh put there, if that is the one running (it leaves its path in Cuba's folder).
#[cfg(not(windows))]
fn installed() -> Option<PathBuf> {
    let p = std::fs::canonicalize(std::fs::read_to_string(base()?.join("installed")).ok()?.trim_end_matches('\n')).ok()?;
    (std::env::current_exe().ok()? == p).then_some(p)
}
#[cfg(not(windows))]
pub fn managed() -> bool { by_system() || installed().is_some() }

/// Installed by Cuba's installer: its uninstaller sits next to it, and it is not the Store's copy.
#[cfg(windows)]
pub fn managed() -> bool {
    if test_feed().is_some() { return true; }
    let Ok(exe) = std::env::current_exe() else { return false };
    !exe.to_string_lossy().to_ascii_lowercase().contains("\\windowsapps\\") && exe.with_file_name("uninstall.exe").exists()
}

fn parse(v: &str) -> Option<(u32, u32, u32)> {
    let mut it = v.trim().trim_start_matches(['v', 'V']).split('.').map(|x| x.parse::<u32>().ok());
    Some((it.next()??, it.next().flatten().unwrap_or(0), it.next().flatten().unwrap_or(0)))
}
fn newer(tag: &str, cur: &str) -> bool { matches!((parse(tag), parse(cur)), (Some(a), Some(b)) if a > b) }

/// After an update: the version now running, once (then the downloaded files are cleared away).
pub fn just_updated() -> Option<String> {
    let d = dir()?;
    let v = std::fs::read_to_string(d.join("pending.txt")).ok()?;
    if v.trim() != VERSION { return None; }
    for f in ["pending.txt", ASSET, &format!("{ASSET}.sig")] { let _ = std::fs::remove_file(d.join(f)); }
    Some(VERSION.to_string())
}

/// Look for an update in the background. `force` (File > Check for updates now) skips the
/// once-a-day limit and the on/off setting. Calls `ctx.request_repaint()` when there is an answer.
pub fn check(ctx: &eframe::egui::Context, force: bool) -> Option<mpsc::Receiver<Found>> {
    if !managed() { return None; }
    let (tx, rx) = mpsc::channel();
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let r = run(force);
        if let Some(r) = r { let _ = tx.send(r); ctx.request_repaint(); }
    });
    Some(rx)
}

fn run(force: bool) -> Option<Found> {
    if !force && !enabled() { return None; }
    let d = dir()?;
    // An update downloaded and checked earlier, not installed yet (Cuba was reopened too soon): offer it again.
    if let Some(r) = waiting(&d).filter(|_| !by_system()) { return Some(Found::Ready(r)); }
    if !force && recent(&d) { return None; }
    Some(fetch(&d).unwrap_or_else(Found::Failed))
}

/// Asked within the last day.
fn recent(d: &Path) -> bool {
    std::fs::metadata(d.join("last-check")).and_then(|m| m.modified()).ok()
        .and_then(|t| t.elapsed().ok()).is_some_and(|e| e.as_secs() < 20 * 3600)
}

fn waiting(d: &Path) -> Option<Ready> {
    let v = std::fs::read_to_string(d.join("pending.txt")).ok()?;
    let v = v.trim().to_string();
    let exe = d.join(ASSET);
    (newer(&v, VERSION) && verify(&exe, &d.join(format!("{ASSET}.sig")))).then_some(Ready { version: v, installer: exe })
}

fn fetch(d: &Path) -> Result<Found, String> {
    std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    let _ = std::fs::write(d.join("last-check"), VERSION);
    let feed = test_feed().unwrap_or_else(|| FEED.to_string());
    let text = get(&feed, None)?;
    let rel: serde_json::Value = serde_json::from_slice(&text).map_err(|_| "the update server sent something unexpected".to_string())?;
    let tag = rel["tag_name"].as_str().ok_or("no version in the latest release")?;
    if !newer(tag, VERSION) { return Ok(Found::UpToDate); }
    let version = tag.trim_start_matches(['v', 'V']).to_string();
    if by_system() { return Ok(Found::Out(version)); }
    let url = |name: &str| rel["assets"].as_array().and_then(|a| a.iter().find(|x| x["name"] == name)).and_then(|x| x["browser_download_url"].as_str()).map(String::from);
    let (Some(exe_url), Some(sig_url)) = (url(ASSET), url(&format!("{ASSET}.sig"))) else { return Err(format!("Cuba {version} has no signed installer yet")) };
    let (exe, sig) = (d.join(ASSET), d.join(format!("{ASSET}.sig")));
    let _ = std::fs::remove_file(d.join("pending.txt"));
    for (u, p) in [(&exe_url, &exe), (&sig_url, &sig)] {
        let part = p.with_extension("part");
        get(u, Some(&part))?;
        std::fs::rename(&part, p).map_err(|e| e.to_string())?;
    }
    if !verify(&exe, &sig) {
        let _ = std::fs::remove_file(&exe); let _ = std::fs::remove_file(&sig);
        return Err(format!("the download of Cuba {version} is not signed by Cuba, so it was thrown away"));
    }
    std::fs::write(d.join("pending.txt"), &version).map_err(|e| e.to_string())?;
    Ok(Found::Ready(Ready { version, installer: exe }))
}

/// Fetch an address, into a file or as the answer, with the system's own curl or wget: no HTTP code in Cuba itself.
#[cfg(not(windows))]
fn get(url: &str, to: Option<&Path>) -> Result<Vec<u8>, String> {
    let to = to.map(|p| p.to_string_lossy().into_owned());
    let mut c = std::process::Command::new("curl");
    c.args(["-fsSL", "--connect-timeout", "30", "--max-time", "900", "-A", "Cuba-updater"]);
    if test_feed().is_none() { c.args(["--proto", "=https", "--proto-redir", "=https"]); }
    if let Some(p) = &to { c.args(["-o", p]); }
    let o = match c.arg(url).output() {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => std::process::Command::new("wget")
            .args(["-q", "--timeout=30", "--tries=2", "-U", "Cuba-updater", "-O", to.as_deref().unwrap_or("-"), url]).output()
            .map_err(|_| "updates need curl or wget".to_string())?,
        o => o.map_err(|e| format!("curl: {e}"))?,
    };
    if !o.status.success() { return Err("could not reach the update server (offline?)".into()); }
    Ok(o.stdout)
}
/// Windows' own curl.exe (Windows 10 1803 and later): no HTTP code in Cuba itself.
#[cfg(windows)]
fn get(url: &str, to: Option<&Path>) -> Result<Vec<u8>, String> {
    let root = std::env::var_os("SystemRoot").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
    let exe = root.join("System32").join("curl.exe");
    if !exe.exists() { return Err("updates need curl.exe (Windows 10 1803 or later)".into()); }
    let mut c = std::process::Command::new(exe);
    c.args(["-fsSL", "--max-time", "900", "-A", "Cuba-updater"]);
    if test_feed().is_none() { c.args(["--proto", "=https", "--proto-redir", "=https"]); }
    if let Some(p) = to { c.arg("-o").arg(p); }
    c.arg(url);
    { use std::os::windows::process::CommandExt; c.creation_flags(0x0800_0000); }
    let o = c.output().map_err(|e| format!("curl: {e}"))?;
    if !o.status.success() { return Err("could not reach the update server (offline?)".into()); }
    Ok(o.stdout)
}

fn verify(file: &Path, sig: &Path) -> bool { signed(file, sig).is_some() }

/// The file's contents, if Cuba's key signed them.
fn signed(file: &Path, sig: &Path) -> Option<Vec<u8>> {
    use ed25519_dalek::{Signature, VerifyingKey};
    let data = std::fs::read(file).ok()?;
    let s = <[u8; 64]>::try_from(std::fs::read(sig).ok()?.as_slice()).ok()?;
    VerifyingKey::from_bytes(&KEY).is_ok_and(|k| k.verify_strict(&data, &Signature::from_bytes(&s)).is_ok()).then_some(data)
}

/// The program inside a Linux package (.tar.gz as packaging/linux/pack.js writes it).
#[cfg(any(not(windows), test))]
fn unpack(gz: &[u8]) -> Option<Vec<u8>> {
    if !gz.starts_with(&[0x1f, 0x8b, 8, 0]) { return None; }
    let tar = miniz_oxide::inflate::decompress_to_vec_with_limit(gz.get(10..)?, 1 << 29).ok()?;
    let mut at = 0;
    while let Some(h) = tar.get(at..at + 512) {
        let text = |r: std::ops::Range<usize>| std::str::from_utf8(&h[r]).ok().map(|s| s.trim_end_matches(['\0', ' ']).to_string());
        let name = text(0..100)?;
        if name.is_empty() { return None; }
        let size = usize::from_str_radix(&text(124..136)?, 8).ok()?;
        if h[156] == b'0' && name.ends_with("/cuba") { return tar.get(at + 512..at + 512 + size).map(<[u8]>::to_vec); }
        at += 512 + size.div_ceil(512) * 512;
    }
    None
}

/// Put the checked program in place of the running one, in one step: a Cuba still open keeps the old one.
/// First it has to start here and be the version it was announced as.
#[cfg(not(windows))]
pub fn apply(r: &Ready) {
    use std::os::unix::fs::PermissionsExt;
    let Some(d) = r.installer.parent() else { return };
    let Some(exe) = installed() else { return };
    let new = exe.with_file_name(".cuba-new");
    let swap = || -> Option<()> {
        let program = unpack(&signed(&r.installer, &d.join(format!("{ASSET}.sig")))?)?;
        std::fs::write(&new, program).ok()?;
        std::fs::set_permissions(&new, std::fs::Permissions::from_mode(0o755)).ok()?;
        let o = std::process::Command::new(&new).arg("--version").output().ok()?;
        if !o.status.success() || !o.stdout.starts_with(format!("cuba {}\n", r.version).as_bytes()) { return None; }
        std::fs::rename(&new, &exe).ok()
    };
    if swap().is_none() {
        // Not offered again until the next daily look.
        let _ = std::fs::remove_file(&new);
        let _ = std::fs::remove_file(d.join("pending.txt"));
    }
}

/// Run the checked installer silently; it waits until Cuba has closed, then replaces it.
#[cfg(windows)]
pub fn apply(r: &Ready) {
    let d = r.installer.parent().map(Path::to_path_buf);
    if !d.as_deref().is_some_and(|d| verify(&r.installer, &d.join(format!("{ASSET}.sig")))) { return; }
    let mut c = std::process::Command::new(&r.installer);
    c.args(["--silent", "--update"]);
    { use std::os::windows::process::CommandExt; c.creation_flags(0x0000_0008 | 0x0800_0000); } // detached, no window
    let _ = c.spawn();
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn versions() {
        assert!(newer("v1.2.2", "1.2.1"));
        assert!(newer("v1.10.0", "1.9.9"));
        assert!(!newer("v1.2.1", "1.2.1"));
        assert!(!newer("v1.2.0", "1.2.1"));
        assert!(!newer("garbage", "1.2.1"));
        assert!(newer("v2", "1.9.9"));
    }
    #[test]
    fn a_linux_package_gives_its_program_and_nothing_else() {
        let entry = |name: &str, kind: u8, data: &[u8]| {
            let mut h = vec![0u8; 512];
            h[..name.len()].copy_from_slice(name.as_bytes());
            h[124..135].copy_from_slice(format!("{:011o}", data.len()).as_bytes());
            h[156] = kind;
            h.extend(data); h.resize(h.len().div_ceil(512) * 512, 0); h
        };
        let gz = |parts: &[Vec<u8>]| [&[0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 0, 3][..], &miniz_oxide::deflate::compress_to_vec(&[parts.concat(), vec![0; 1024]].concat(), 6), &[0; 8]].concat();
        let program: Vec<u8> = (0..1500).map(|i| i as u8).collect();
        let good = gz(&[entry("cuba-1.2.5/", b'5', b""), entry("cuba-1.2.5/install.sh", b'0', b"echo"), entry("cuba-1.2.5/cuba", b'0', &program)]);
        assert_eq!(unpack(&good), Some(program));
        assert_eq!(unpack(&good[..good.len() / 2]), None);
        assert_eq!(unpack(&gz(&[entry("cuba-1.2.5/install.sh", b'0', b"echo")])), None);
        assert_eq!(unpack(b"not a package"), None);
    }
}
