//! The browser page: starts the window and the workers, and moves files between Cuba's in-memory
//! files (plat.rs) and the browser. The page's half is web/app.js. Nothing is ever sent anywhere:
//! files are read from the device, kept in this browser's own storage and saved as downloads.

use crate::gui::Pick;
use crate::plat::{fs, Spin, SystemTime};
use std::path::{Path, PathBuf};
use wasm_bindgen::prelude::*;

#[wasm_bindgen(js_namespace = cubaHost)]
extern "C" {
    #[wasm_bindgen(js_name = pick)]
    fn js_pick(accept: &str, tag: u32);
    #[wasm_bindgen(js_name = saveName)]
    fn js_save_name(stem: &str, ext: &str) -> Option<String>;
    #[wasm_bindgen(js_name = store)]
    fn js_store(path: &str, data: &[u8]);
    #[wasm_bindgen(js_name = forget)]
    fn js_forget(path: &str);
    #[wasm_bindgen(js_name = download)]
    fn js_download(name: &str, data: &[u8]);
    #[wasm_bindgen(js_name = unsaved)]
    fn js_unsaved(yes: bool);
    #[wasm_bindgen(js_name = numberKeys)]
    pub fn number_keys(yes: bool);
    #[wasm_bindgen(js_name = failed)]
    fn js_failed(why: &str);
}

static INBOX: Spin<Vec<(u32, String)>> = Spin::new(Vec::new());

/// Ask the browser for a file; it arrives later in [`next_file`].
pub fn pick(what: Pick, exts: &[&str]) {
    js_pick(&exts.iter().map(|e| format!(".{e}")).collect::<Vec<_>>().join(","), what as u32);
}
/// Where a saved file goes in memory: writing there also hands it over as a download.
pub fn save_name(stem: &str, ext: &str, _desc: &str) -> Option<String> { js_save_name(stem, ext).map(|n| format!("/files/{}", clean(&n))) }
fn clean(n: &str) -> String { n.chars().map(|c| if matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') { '-' } else { c }).collect() }

/// The next file the user chose or dropped, and what it is for.
pub fn next_file() -> Option<(Pick, String)> {
    let mut b = INBOX.lock();
    if b.is_empty() { return None; }
    let (t, p) = b.remove(0);
    Some((match t { 1 => Pick::Insert, 2 => Pick::Import, _ => Pick::Open }, p))
}

fn arrived(tag: u32, name: &str, data: Vec<u8>) {
    let p = PathBuf::from(format!("/files/{}", clean(name)));
    fs::put(&p, data, SystemTime::now());
    fs::keep(&p);
    INBOX.lock().push((tag, p.to_string_lossy().into_owned()));
}
/// Read a file dropped on the page.
pub fn dropped(f: std::sync::Arc<dyn eframe::egui::DroppedFile>) {
    wasm_bindgen_futures::spawn_local(async move {
        let name = f.path().file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        match f.bytes_async().await { Ok(b) => { arrived(0, &name, b); wake(); } Err(e) => js_failed(&e) }
    });
}

thread_local! { static CTX: std::cell::RefCell<Option<eframe::egui::Context>> = const { std::cell::RefCell::new(None) }; }
fn wake() { CTX.with(|c| if let Some(c) = &*c.borrow() { c.request_repaint(); }) }

/// Give the browser what changed: Cuba's own files to keep, saved and exported ones to download.
pub fn hand_over(dirty: bool) {
    thread_local! { static LAST: std::cell::Cell<bool> = const { std::cell::Cell::new(false) }; }
    if LAST.with(|l| l.replace(dirty)) != dirty { js_unsaved(dirty); }
    for (p, there, ours) in fs::changes() {
        let path = p.to_string_lossy();
        if !there { js_forget(&path); continue; }
        let Ok(d) = fs::data(&p) else { continue };
        let export = p.parent() == Some(Path::new("/files"));
        if export && ours {
            js_download(&path["/files/".len()..], &d);
            // Only designs are kept for Open recent; an exported file is the user's from here on.
            if p.extension().is_none_or(|e| !e.eq_ignore_ascii_case("cuba")) { let _ = fs::remove_file(&p); continue; }
        }
        js_store(&path, &d);
    }
}

/// A file the browser kept from last time (before `start`).
#[wasm_bindgen]
pub fn kept(path: &str, data: Vec<u8>, ms: f64) { fs::put(Path::new(path), data, SystemTime::UNIX_EPOCH + std::time::Duration::from_millis(ms.max(0.0) as u64)); }

/// The file the user picked.
#[wasm_bindgen]
pub fn picked(tag: u32, name: &str, data: Vec<u8>) { arrived(tag, name, data); wake(); }

/// A worker's whole life (it never returns).
#[wasm_bindgen]
pub fn work() { crate::plat::thread::work() }
#[wasm_bindgen]
pub fn workers_ready() -> usize { crate::plat::thread::ready() }

#[wasm_bindgen]
pub async fn start(canvas: web_sys::HtmlCanvasElement) -> Result<(), JsValue> {
    std::panic::set_hook(Box::new(|i| js_failed(&i.to_string())));
    let _ = crate::model::START.set(crate::plat::Instant::now());
    let opts = eframe::WebOptions { depth_buffer: 24, ..Default::default() };
    eframe::WebRunner::new().start(canvas, opts, Box::new(|cc| {
        CTX.with(|c| *c.borrow_mut() = Some(cc.egui_ctx.clone()));
        Ok(crate::gui::start(cc, None, None))
    })).await
}

static STATE: Spin<(bool, String, String)> = Spin::new((false, String::new(), String::new()));
pub fn note(busy: bool, status: &str, error: &str) {
    let mut s = STATE.lock();
    s.0 = busy;
    if s.1 != status { s.1 = status.into(); }
    if s.2 != error { s.2 = error.into(); }
}
/// What Cuba is doing, for tests and for the page: [busy, status, error].
#[wasm_bindgen]
pub fn state() -> String { let s = STATE.lock(); serde_json::json!([s.0, s.1, s.2]).to_string() }
