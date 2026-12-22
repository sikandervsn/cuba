//! Where Cuba meets the machine: files, threads and the clock. On a PC these are the standard
//! library's own.

#[cfg(not(target_arch = "wasm32"))]
mod native {
    pub use std::thread;
    pub use std::time::{Instant, UNIX_EPOCH};
    pub fn pid() -> u32 { std::process::id() }
    /// Cuba's own folder for the autosave, recent files and built steps.
    pub fn data_dir() -> Option<std::path::PathBuf> { std::env::var_os("LOCALAPPDATA").map(|d| std::path::PathBuf::from(d).join("Cuba")) }
    pub mod fs {
        pub use std::fs::*;
        use std::path::{Path, PathBuf};
        /// Mark a file as used just now.
        pub fn touch(p: &Path) { let _ = File::options().append(true).open(p).and_then(|f| f.set_modified(std::time::SystemTime::now())); }
        /// The files in a folder: when each last changed, its size and its path.
        pub fn list(d: &Path) -> Vec<(std::time::SystemTime, u64, PathBuf)> {
            let Ok(rd) = read_dir(d) else { return vec![] };
            rd.filter_map(|e| e.ok()).filter_map(|e| { let m = e.metadata().ok()?; Some((m.modified().ok()?, m.len(), e.path())) }).collect()
        }
    }
}
#[cfg(not(target_arch = "wasm32"))]
pub use native::*;
