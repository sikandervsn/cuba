//! Every finished step, remembered on disk: a solid is never built twice on this machine.
//!
//! A step's key is a stable 128-bit fingerprint of everything that decides its result: the
//! engine and cache format, and every step up to and including it, in order (a chain, so one
//! changed step changes the key of every step after it). Reopening a design, re-running a
//! script, undoing back to an earlier state, or building a part that shares its first steps with
//! another one resumes from the deepest step already on disk.
//!
//! A stored step is the engine's own exact binary form of the solid (number for number the
//! solid that was built, with its face history) and the names Cuba gave its faces and edges,
//! compressed. Files are written whole to a temporary name and renamed, so a crash leaves no
//! half file; a file that does not read back is deleted and the step is built again. The folder
//! is kept under a size cap, oldest first.
//!
//! `CUBA_CACHE=off` turns it off; `CUBA_CACHE_DIR` puts it somewhere else (the tests use this).

use crate::model::Item;
use solidcraft_kernel::Body;
use std::path::PathBuf;
use std::sync::Mutex;

/// Changes whenever anything that can change a step's result changes: the engine, this format.
const SALT: &str = concat!("cuba-steps-1|engine solidcraft v0.59.0|cuba ", env!("CARGO_PKG_VERSION"));
const MAGIC: &[u8; 8] = b"CUBASTP2";
/// The folder's size cap.
const MAX_BYTES: u64 = 1 << 30;
/// Steps that took at least this long are kept even when they are not the last one.
pub const KEEP_MS: f64 = 100.0;

pub fn enabled() -> bool { std::env::var("CUBA_CACHE").map_or(true, |v| v != "off") }

fn dir() -> Option<PathBuf> {
    if let Some(d) = std::env::var_os("CUBA_CACHE_DIR") { return Some(PathBuf::from(d)); }
    std::env::var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join("Cuba").join("steps"))
}

/// 128-bit FNV-1a: stable across runs, builds and machines.
fn fnv(seed: u128, bytes: &[u8]) -> u128 {
    const PRIME: u128 = 0x0000000001000000000000000000013B;
    let mut h = seed ^ 0x6c62272e07bb014262b821756295c58d;
    for &b in bytes { h ^= b as u128; h = h.wrapping_mul(PRIME); }
    h
}

/// The key of each step's result.
pub fn keys(items: &[Item]) -> Vec<u128> {
    let mut h = fnv(0, SALT.as_bytes());
    items.iter().map(|it| { h = fnv(h, serde_json::to_string(it).unwrap_or_default().as_bytes()); h }).collect()
}

fn path(key: u128) -> Option<PathBuf> { dir().map(|d| d.join(format!("{key:032x}.step-cache"))) }

/// The stored solid of the step with `key`, and its names, if there is one that reads back.
pub fn load(key: u128) -> Option<(Body, Option<Vec<String>>)> {
    let p = path(key)?;
    let raw = std::fs::read(&p).ok()?;
    let got = (|| {
        if raw.len() < 24 || &raw[..8] != MAGIC || raw[8..24] != key.to_le_bytes() { return None; }
        let data = miniz_oxide::inflate::decompress_to_vec(&raw[24..]).ok()?;
        let n = u32::from_le_bytes(data.get(..4)?.try_into().ok()?) as usize;
        let meta: Meta = serde_json::from_slice(data.get(4..4 + n)?).ok()?;
        let body = solidcraft_kernel::decode_native_body(data.get(4 + n..)?).ok()?;
        if let Some(v) = meta.volume { crate::mass::remember(&body, v); }
        Some((body, meta.names))
    })();
    if got.is_none() { let _ = std::fs::remove_file(&p); }
    else { let _ = std::fs::File::options().append(true).open(&p).and_then(|f| f.set_modified(std::time::SystemTime::now())); }
    got
}

static PENDING: Mutex<Vec<std::thread::JoinHandle<()>>> = Mutex::new(Vec::new());

/// Keep the solid of the step with `key` (written in the background).
pub fn store(key: u128, body: &Body, names: Option<&[String]>) {
    let Some(p) = path(key) else { return };
    if p.exists() { return; }
    let (body, names) = (body.clone(), names.map(|n| n.to_vec()));
    let h = std::thread::spawn(move || {
        let Ok(bytes) = solidcraft_kernel::encode_native_body(&body) else { return };
        // The volume already measured goes with it: the same solid always reports the same number.
        let nj = serde_json::to_vec(&Meta { names, volume: crate::mass::known(&body) }).unwrap_or_default();
        let mut data = (nj.len() as u32).to_le_bytes().to_vec();
        data.extend_from_slice(&nj);
        data.extend_from_slice(&bytes);
        let mut out = MAGIC.to_vec();
        out.extend_from_slice(&key.to_le_bytes());
        out.extend_from_slice(&miniz_oxide::deflate::compress_to_vec(&data, 1));
        let Some(d) = p.parent() else { return };
        if std::fs::create_dir_all(d).is_err() { return; }
        let tmp = p.with_extension(format!("tmp{}", std::process::id()));
        if std::fs::write(&tmp, &out).is_ok() && std::fs::rename(&tmp, &p).is_err() { let _ = std::fs::remove_file(&tmp); }
        prune(d);
    });
    if let Ok(mut v) = PENDING.lock() { v.retain(|h| !h.is_finished()); v.push(h); }
}

/// Wait for every step still being written (before a command-line run exits).
pub fn flush() {
    let hs: Vec<_> = PENDING.lock().map(|mut v| v.drain(..).collect()).unwrap_or_default();
    for h in hs { let _ = h.join(); }
}

/// Keep the folder under its cap, removing the steps used least recently.
fn prune(d: &std::path::Path) {
    let Ok(rd) = std::fs::read_dir(d) else { return };
    let mut files: Vec<(std::time::SystemTime, u64, PathBuf)> = rd.filter_map(|e| e.ok()).filter_map(|e| {
        let m = e.metadata().ok()?;
        Some((m.modified().ok()?, m.len(), e.path()))
    }).collect();
    let mut total: u64 = files.iter().map(|f| f.1).sum();
    if total <= MAX_BYTES { return; }
    files.sort();
    for (_, len, p) in files { if total <= MAX_BYTES * 9 / 10 { break; } if std::fs::remove_file(&p).is_ok() { total -= len; } }
}

#[derive(serde::Serialize, serde::Deserialize)]
struct Meta { names: Option<Vec<String>>, volume: Option<f64> }
