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
const MAGIC: &[u8; 8] = b"CUBASTP3";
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
    items.iter().map(|it| {
        h = fnv(h, serde_json::to_string(it).unwrap_or_default().as_bytes());
        // An import is decided by what is in the file, not only by its name.
        if let crate::model::Feature::Import { path, .. } = &it.f { h = fnv(h, file_stamp(path, dir().as_deref()).as_bytes()); }
        h
    }).collect()
}

/// Which file this is: full path, size and time of the last change. Remembered in `dir`, so a
/// design whose imported file was moved away still opens from the steps built with it.
fn file_stamp(path: &str, dir: Option<&std::path::Path>) -> String {
    let full = std::path::absolute(path).unwrap_or_else(|_| path.into()).to_string_lossy().to_lowercase();
    let note = dir.map(|d| d.join(format!("{:032x}.step-file", fnv(1, full.as_bytes()))));
    let known = note.as_ref().and_then(|n| std::fs::read_to_string(n).ok());
    let Ok(m) = std::fs::metadata(path) else { return known.unwrap_or(full) };
    let t = m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |t| t.as_nanos());
    let now = format!("{full}|{}|{t}", m.len());
    if let (Some(n), true) = (note, known.as_ref() != Some(&now)) {
        if let Some(d) = n.parent() { let _ = std::fs::create_dir_all(d); }
        let _ = std::fs::write(n, &now);
    }
    now
}

#[cfg(test)]
mod stamp_tests {
    #[test]
    fn a_changed_file_is_a_new_import_and_a_missing_one_is_the_last_known() {
        let d = std::env::temp_dir().join(format!("cuba-stamp-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let f = d.join("a.step");
        let p = f.to_string_lossy().to_string();
        std::fs::write(&f, "one").unwrap();
        let one = super::file_stamp(&p, Some(&d));
        assert_eq!(one, super::file_stamp(&p, Some(&d)));
        std::fs::write(&f, "three").unwrap();
        let two = super::file_stamp(&p, Some(&d));
        assert_ne!(one, two);
        std::fs::remove_file(&f).unwrap();
        assert_eq!(two, super::file_stamp(&p, Some(&d)));
        let _ = std::fs::remove_dir_all(&d);
    }
}

fn path(key: u128) -> Option<PathBuf> { dir().map(|d| d.join(format!("{key:032x}.step-cache"))) }

/// The stored solid of the step with `key`, and its names, if there is one that reads back.
pub fn load(key: u128) -> Option<(Body, Option<Vec<String>>, Vec<(usize, crate::model::Feature)>)> {
    let p = path(key)?;
    let raw = std::fs::read(&p).ok()?;
    let got = (|| {
        if raw.len() < 24 || &raw[..8] != MAGIC || raw[8..24] != key.to_le_bytes() { return None; }
        let data = miniz_oxide::inflate::decompress_to_vec(&raw[24..]).ok()?;
        let n = u32::from_le_bytes(data.get(..4)?.try_into().ok()?) as usize;
        let meta: Meta = serde_json::from_slice(data.get(4..4 + n)?).ok()?;
        let body = solidcraft_kernel::decode_native_body(data.get(4 + n..)?).ok()?;
        if let Some(v) = meta.volume { crate::mass::remember(&body, v); }
        Some((body, meta.names, meta.updates))
    })();
    if got.is_none() { let _ = std::fs::remove_file(&p); }
    else { let _ = std::fs::File::options().append(true).open(&p).and_then(|f| f.set_modified(std::time::SystemTime::now())); }
    got
}

static PENDING: Mutex<Vec<std::thread::JoinHandle<()>>> = Mutex::new(Vec::new());

/// Keep the solid of the step with `key` (written in the background).
pub fn store(key: u128, body: &Body, names: Option<&[String]>, updates: Vec<(usize, crate::model::Feature)>) {
    let Some(p) = path(key) else { return };
    if p.exists() { return; }
    let (body, names) = (body.clone(), names.map(|n| n.to_vec()));
    let h = std::thread::spawn(move || {
        let Ok(bytes) = solidcraft_kernel::encode_native_body(&body) else { return };
        // The volume already measured goes with it: the same solid always reports the same number.
        let nj = serde_json::to_vec(&Meta { names, volume: crate::mass::known(&body), updates }).unwrap_or_default();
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
struct Meta { names: Option<Vec<String>>, volume: Option<f64>, #[serde(default)] updates: Vec<(usize, crate::model::Feature)> }

/// A step that failed: its error, kept like a result (the same inputs fail the same way).
pub fn load_fail(key: u128) -> Option<String> {
    let p = path(key)?.with_extension("step-fail");
    let raw = std::fs::read(&p).ok()?;
    if raw.len() < 24 || &raw[..8] != MAGIC || raw[8..24] != key.to_le_bytes() { let _ = std::fs::remove_file(&p); return None; }
    String::from_utf8(raw[24..].to_vec()).ok()
}

pub fn store_fail(key: u128, error: &str) {
    let Some(p) = path(key).map(|p| p.with_extension("step-fail")) else { return };
    let Some(d) = p.parent() else { return };
    if std::fs::create_dir_all(d).is_err() { return; }
    let mut out = MAGIC.to_vec();
    out.extend_from_slice(&key.to_le_bytes());
    out.extend_from_slice(error.as_bytes());
    let tmp = p.with_extension(format!("tmp{}", std::process::id()));
    if std::fs::write(&tmp, &out).is_ok() && std::fs::rename(&tmp, &p).is_err() { let _ = std::fs::remove_file(&tmp); }
}

/// What the window shows of a solid (its mesh, edge lines, face points) and its volume: the same
/// for the same solid, so kept with its step and never worked out twice.
#[derive(Default)]
pub struct View {
    pub pos: Vec<[f32; 3]>,
    pub tris: Vec<[u32; 3]>,
    pub tri_face: Vec<u32>,
    pub edges: Vec<Vec<[f32; 3]>>,
    pub edge_mids: Vec<[f64; 3]>,
    pub face_pts: Vec<[f64; 3]>,
    pub volume: f64,
}
const VIEW_MAGIC: &[u8; 8] = b"CUBAVEW1";

pub fn load_view(key: u128) -> Option<View> {
    let p = path(key)?.with_extension("step-view");
    let raw = std::fs::read(&p).ok()?;
    let v = (|| {
        if raw.len() < 24 || &raw[..8] != VIEW_MAGIC || raw[8..24] != key.to_le_bytes() { return None; }
        let d = miniz_oxide::inflate::decompress_to_vec(&raw[24..]).ok()?;
        let mut r = Reader { d: &d, at: 0 };
        let mut v = View::default();
        let n = r.u32()? as usize; v.pos = (0..n).map(|_| Some([r.f32()?, r.f32()?, r.f32()?])).collect::<Option<_>>()?;
        let n = r.u32()? as usize; v.tris = (0..n).map(|_| Some([r.u32()?, r.u32()?, r.u32()?])).collect::<Option<_>>()?;
        let n = r.u32()? as usize; v.tri_face = (0..n).map(|_| r.u32()).collect::<Option<_>>()?;
        let n = r.u32()? as usize; v.edges = (0..n).map(|_| { let m = r.u32()? as usize; (0..m).map(|_| Some([r.f32()?, r.f32()?, r.f32()?])).collect::<Option<Vec<_>>>() }).collect::<Option<_>>()?;
        let n = r.u32()? as usize; v.edge_mids = (0..n).map(|_| Some([r.f64()?, r.f64()?, r.f64()?])).collect::<Option<_>>()?;
        let n = r.u32()? as usize; v.face_pts = (0..n).map(|_| Some([r.f64()?, r.f64()?, r.f64()?])).collect::<Option<_>>()?;
        v.volume = r.f64()?;
        (r.at == d.len() && v.tris.iter().flatten().all(|&i| (i as usize) < v.pos.len())).then_some(v)
    })();
    if v.is_none() { let _ = std::fs::remove_file(&p); }
    v
}

pub fn store_view(key: u128, v: &View) {
    let Some(p) = path(key).map(|p| p.with_extension("step-view")) else { return };
    if p.exists() { return; }
    let mut d = Vec::with_capacity(v.pos.len() * 12 + v.tris.len() * 16 + 64);
    let u = |d: &mut Vec<u8>, x: u32| d.extend_from_slice(&x.to_le_bytes());
    u(&mut d, v.pos.len() as u32); for q in &v.pos { for x in q { d.extend_from_slice(&x.to_le_bytes()); } }
    u(&mut d, v.tris.len() as u32); for t in &v.tris { for x in t { u(&mut d, *x); } }
    u(&mut d, v.tri_face.len() as u32); for x in &v.tri_face { u(&mut d, *x); }
    u(&mut d, v.edges.len() as u32); for e in &v.edges { u(&mut d, e.len() as u32); for q in e { for x in q { d.extend_from_slice(&x.to_le_bytes()); } } }
    u(&mut d, v.edge_mids.len() as u32); for q in &v.edge_mids { for x in q { d.extend_from_slice(&x.to_le_bytes()); } }
    u(&mut d, v.face_pts.len() as u32); for q in &v.face_pts { for x in q { d.extend_from_slice(&x.to_le_bytes()); } }
    d.extend_from_slice(&v.volume.to_le_bytes());
    let h = std::thread::spawn(move || {
        let mut out = VIEW_MAGIC.to_vec();
        out.extend_from_slice(&key.to_le_bytes());
        out.extend_from_slice(&miniz_oxide::deflate::compress_to_vec(&d, 1));
        let Some(dir) = p.parent() else { return };
        if std::fs::create_dir_all(dir).is_err() { return; }
        let tmp = p.with_extension(format!("tmp{}", std::process::id()));
        if std::fs::write(&tmp, &out).is_ok() && std::fs::rename(&tmp, &p).is_err() { let _ = std::fs::remove_file(&tmp); }
    });
    if let Ok(mut q) = PENDING.lock() { q.retain(|h| !h.is_finished()); q.push(h); }
}

struct Reader<'a> { d: &'a [u8], at: usize }
impl Reader<'_> {
    fn take<const N: usize>(&mut self) -> Option<[u8; N]> { let b = self.d.get(self.at..self.at + N)?.try_into().ok()?; self.at += N; Some(b) }
    fn u32(&mut self) -> Option<u32> { self.take::<4>().map(u32::from_le_bytes) }
    fn f32(&mut self) -> Option<f32> { self.take::<4>().map(f32::from_le_bytes).filter(|x| x.is_finite()) }
    fn f64(&mut self) -> Option<f64> { self.take::<8>().map(f64::from_le_bytes).filter(|x| x.is_finite()) }
}
