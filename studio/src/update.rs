//! Automatic updates for a copy of Cuba put there by Cuba's own installer. The Microsoft Store updates
//! its copy itself, and a copy run from anywhere else (a build folder, a USB stick) is left alone.
//!
//! At most once a day, in the background: ask GitHub for the latest release. If it is newer, download
//! its installer and signature, and keep them only if the ed25519 signature checks out against the key
//! built in here. When Cuba closes, that installer runs silently and replaces it.
//! Nothing about the user or their designs is sent: only a plain request for the latest release.

use std::path::{Path, PathBuf};
use std::sync::mpsc;

const FEED: &str = "https://api.github.com/repos/sikandervsn/cuba/releases/latest";
const ASSET: &str = "Cuba-Setup-x64.exe";
/// Public half of the release-signing key (scripts/sign-update.js signs with the private half).
const KEY: [u8; 32] = [
    0x12, 0xc7, 0xf8, 0x58, 0x57, 0x7a, 0x11, 0x9e, 0xab, 0x17, 0x9f, 0xc9, 0x61, 0xf3, 0xd4, 0x76,
    0x38, 0xaf, 0xb0, 0xee, 0xd2, 0x43, 0xc9, 0x4f, 0x28, 0x41, 0x6a, 0x62, 0xd2, 0x1c, 0x9f, 0xeb,
];
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

pub struct Ready { pub version: String, pub installer: PathBuf }
pub enum Found { Ready(Ready), UpToDate, Failed(String) }

fn base() -> Option<PathBuf> { std::env::var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join("Cuba")) }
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

/// Installed by Cuba's installer: its uninstaller sits next to it, and it is not the Store's copy.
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
    if let Some(r) = waiting(&d) { return Some(Found::Ready(r)); }
    if !force {
        let recent = std::fs::metadata(d.join("last-check")).and_then(|m| m.modified()).ok()
            .and_then(|t| t.elapsed().ok()).is_some_and(|e| e.as_secs() < 20 * 3600);
        if recent { return None; }
    }
    Some(fetch(&d).unwrap_or_else(Found::Failed))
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
    let text = curl(&[feed.as_str()])?;
    let rel: serde_json::Value = serde_json::from_slice(&text).map_err(|_| "the update server sent something unexpected".to_string())?;
    let tag = rel["tag_name"].as_str().ok_or("no version in the latest release")?;
    if !newer(tag, VERSION) { return Ok(Found::UpToDate); }
    let version = tag.trim_start_matches(['v', 'V']).to_string();
    let url = |name: &str| rel["assets"].as_array().and_then(|a| a.iter().find(|x| x["name"] == name)).and_then(|x| x["browser_download_url"].as_str()).map(String::from);
    let (Some(exe_url), Some(sig_url)) = (url(ASSET), url(&format!("{ASSET}.sig"))) else { return Err(format!("Cuba {version} has no signed installer yet")) };
    let (exe, sig) = (d.join(ASSET), d.join(format!("{ASSET}.sig")));
    let _ = std::fs::remove_file(d.join("pending.txt"));
    for (u, p) in [(&exe_url, &exe), (&sig_url, &sig)] {
        let part = p.with_extension("part");
        curl(&["-o", &part.to_string_lossy(), u])?;
        std::fs::rename(&part, p).map_err(|e| e.to_string())?;
    }
    if !verify(&exe, &sig) {
        let _ = std::fs::remove_file(&exe); let _ = std::fs::remove_file(&sig);
        return Err(format!("the download of Cuba {version} is not signed by Cuba, so it was thrown away"));
    }
    std::fs::write(d.join("pending.txt"), &version).map_err(|e| e.to_string())?;
    Ok(Found::Ready(Ready { version, installer: exe }))
}

/// Windows' own curl.exe (Windows 10 1803 and later): no HTTP code in Cuba itself.
fn curl(args: &[&str]) -> Result<Vec<u8>, String> {
    let root = std::env::var_os("SystemRoot").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
    let exe = root.join("System32").join("curl.exe");
    if !exe.exists() { return Err("updates need curl.exe (Windows 10 1803 or later)".into()); }
    let mut c = std::process::Command::new(exe);
    c.args(["-fsSL", "--max-time", "900", "-A", "Cuba-updater"]);
    if test_feed().is_none() { c.args(["--proto", "=https", "--proto-redir", "=https"]); }
    c.args(args);
    #[cfg(windows)]
    { use std::os::windows::process::CommandExt; c.creation_flags(0x0800_0000); }
    let o = c.output().map_err(|e| format!("curl: {e}"))?;
    if !o.status.success() { return Err("could not reach the update server (offline?)".into()); }
    Ok(o.stdout)
}

fn verify(file: &Path, sig: &Path) -> bool {
    use ed25519_dalek::{Signature, VerifyingKey};
    let (Ok(data), Ok(s)) = (std::fs::read(file), std::fs::read(sig)) else { return false };
    let Ok(s) = <[u8; 64]>::try_from(s.as_slice()) else { return false };
    VerifyingKey::from_bytes(&KEY).is_ok_and(|k| k.verify_strict(&data, &Signature::from_bytes(&s)).is_ok())
}

/// Run the checked installer silently; it waits until Cuba has closed, then replaces it.
pub fn apply(r: &Ready) {
    let d = r.installer.parent().map(Path::to_path_buf);
    if !d.as_deref().is_some_and(|d| verify(&r.installer, &d.join(format!("{ASSET}.sig")))) { return; }
    let mut c = std::process::Command::new(&r.installer);
    c.args(["--silent", "--update"]);
    #[cfg(windows)]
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
}
