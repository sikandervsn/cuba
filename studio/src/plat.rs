//! Where Cuba meets the machine: files, threads and the clock. On a PC these are the standard
//! library's own; in a browser, files live in memory (kept in the browser's storage by web.rs)
//! and threads are web workers that share this program's memory.

#[cfg(not(target_arch = "wasm32"))]
mod native {
    pub use std::thread;
    pub use std::time::{Instant, UNIX_EPOCH};
    pub fn pid() -> u32 { std::process::id() }
    /// Cuba's own folder for the autosave, recent files and built steps.
    #[cfg(windows)]
    pub fn data_dir() -> Option<std::path::PathBuf> { std::env::var_os("LOCALAPPDATA").map(|d| std::path::PathBuf::from(d).join("Cuba")) }
    #[cfg(not(windows))]
    pub fn data_dir() -> Option<std::path::PathBuf> {
        let abs = |k: &str| std::env::var_os(k).map(std::path::PathBuf::from).filter(|p| p.is_absolute());
        Some(abs("XDG_DATA_HOME").or_else(|| abs("HOME").map(|h| h.join(".local/share")))?.join("cuba"))
    }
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

#[cfg(target_arch = "wasm32")]
mod browser {
    pub use web_time::{Instant, SystemTime, UNIX_EPOCH};
    pub fn pid() -> u32 { 0 }
    pub fn data_dir() -> Option<std::path::PathBuf> { Some("/data".into()) }

    /// A lock that spins: the page's own thread may not sleep, and every use here is short.
    pub struct Spin<T>(std::sync::Mutex<T>);
    impl<T> Spin<T> {
        pub const fn new(v: T) -> Self { Spin(std::sync::Mutex::new(v)) }
        pub fn lock(&self) -> std::sync::MutexGuard<'_, T> {
            loop {
                match self.0.try_lock() {
                    Ok(g) => return g,
                    Err(std::sync::TryLockError::Poisoned(e)) => return e.into_inner(),
                    Err(std::sync::TryLockError::WouldBlock) => std::hint::spin_loop(),
                }
            }
        }
    }

    pub mod fs {
        //! Files kept in memory. Everything under /data and /files is also kept by the browser.
        use super::{Spin, SystemTime};
        use std::collections::BTreeMap;
        use std::io::{Error, ErrorKind, Result};
        use std::path::{Path, PathBuf};
        use std::sync::Arc;

        struct Entry { data: Arc<Vec<u8>>, at: SystemTime }
        static FILES: Spin<BTreeMap<PathBuf, Entry>> = Spin::new(BTreeMap::new());
        /// What changed since the page last looked: (path, still there, written by Cuba itself).
        static CHANGED: Spin<Vec<(PathBuf, bool, bool)>> = Spin::new(Vec::new());

        pub struct Metadata { len: u64, at: SystemTime }
        impl Metadata {
            pub fn len(&self) -> u64 { self.len }
            pub fn modified(&self) -> Result<SystemTime> { Ok(self.at) }
        }
        fn none() -> Error { Error::new(ErrorKind::NotFound, "this file is not in the browser: open it again") }

        pub fn data(p: impl AsRef<Path>) -> Result<Arc<Vec<u8>>> { FILES.lock().get(p.as_ref()).map(|e| e.data.clone()).ok_or_else(none) }
        pub fn read(p: impl AsRef<Path>) -> Result<Vec<u8>> { data(p).map(|d| d.to_vec()) }
        pub fn read_to_string(p: impl AsRef<Path>) -> Result<String> {
            String::from_utf8(read(p)?).map_err(|_| Error::new(ErrorKind::InvalidData, "this file is not text"))
        }
        pub fn write(p: impl AsRef<Path>, d: impl AsRef<[u8]>) -> Result<()> { put(p.as_ref(), d.as_ref().to_vec(), SystemTime::now()); CHANGED.lock().push((p.as_ref().into(), true, true)); Ok(()) }
        /// A file that came from outside: one the user picked, or one the browser kept from last time.
        pub fn put(p: &Path, d: Vec<u8>, at: SystemTime) { FILES.lock().insert(p.into(), Entry { data: Arc::new(d), at }); }
        pub fn keep(p: &Path) { CHANGED.lock().push((p.into(), true, false)); }
        pub fn changes() -> Vec<(PathBuf, bool, bool)> { std::mem::take(&mut *CHANGED.lock()) }

        pub fn metadata(p: impl AsRef<Path>) -> Result<Metadata> { FILES.lock().get(p.as_ref()).map(|e| Metadata { len: e.data.len() as u64, at: e.at }).ok_or_else(none) }
        pub fn exists(p: impl AsRef<Path>) -> Result<bool> { Ok(FILES.lock().contains_key(p.as_ref())) }
        pub fn canonicalize(p: impl AsRef<Path>) -> Result<PathBuf> { Ok(p.as_ref().into()) }
        pub fn create_dir_all(_: impl AsRef<Path>) -> Result<()> { Ok(()) }
        pub fn remove_file(p: impl AsRef<Path>) -> Result<()> {
            FILES.lock().remove(p.as_ref()).ok_or_else(none)?;
            CHANGED.lock().push((p.as_ref().into(), false, true));
            Ok(())
        }
        pub fn rename(a: impl AsRef<Path>, b: impl AsRef<Path>) -> Result<()> {
            let e = FILES.lock().remove(a.as_ref()).ok_or_else(none)?;
            FILES.lock().insert(b.as_ref().into(), e);
            let mut c = CHANGED.lock();
            c.retain(|x| x.0 != a.as_ref());
            c.push((b.as_ref().into(), true, true));
            Ok(())
        }
        pub fn copy(a: impl AsRef<Path>, b: impl AsRef<Path>) -> Result<u64> { let d = read(a)?; write(b, &d)?; Ok(d.len() as u64) }
        pub fn touch(p: &Path) { if let Some(e) = FILES.lock().get_mut(p) { e.at = SystemTime::now(); } }
        pub fn list(d: &Path) -> Vec<(SystemTime, u64, PathBuf)> { FILES.lock().iter().filter(|(p, _)| p.parent() == Some(d)).map(|(p, e)| (e.at, e.data.len() as u64, p.clone())).collect() }
    }

    pub mod thread {
        //! Jobs for a fixed set of web workers, started with the page. A job that nobody has begun
        //! is done by whoever waits for it, so waiting never needs a free worker. On the page's own
        //! thread, which may not wait, scoped jobs run in place.
        use super::Spin;
        use std::collections::VecDeque;
        use std::marker::PhantomData;
        use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
        use std::sync::{Arc, Condvar, Mutex};

        type Job = Box<dyn FnOnce() + Send>;
        struct Slot { job: Spin<Option<Job>>, done: AtomicBool, m: Mutex<()>, cv: Condvar }
        impl Slot {
            fn new(j: Job) -> Arc<Slot> { Arc::new(Slot { job: Spin::new(Some(j)), done: AtomicBool::new(false), m: Mutex::new(()), cv: Condvar::new() }) }
            fn run(&self) {
                let job = self.job.lock().take();
                let Some(j) = job else { return };
                j();
                self.done.store(true, Ordering::SeqCst);
                if on_worker() { drop(self.m.lock()); }
                self.cv.notify_all();
            }
            fn wait(&self) {
                self.run();
                if !on_worker() { while !self.done.load(Ordering::SeqCst) { std::hint::spin_loop(); } return; }
                let mut g = self.m.lock().unwrap_or_else(|e| e.into_inner());
                while !self.done.load(Ordering::SeqCst) { g = self.cv.wait(g).unwrap_or_else(|e| e.into_inner()); }
            }
        }

        static QUEUE: Spin<VecDeque<Arc<Slot>>> = Spin::new(VecDeque::new());
        /// Goes up with every job, and is what an idle worker sleeps on.
        static BELL: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(0);
        static WORKERS: AtomicUsize = AtomicUsize::new(0);
        thread_local! { static WORKER: std::cell::Cell<bool> = const { std::cell::Cell::new(false) }; }
        fn on_worker() -> bool { WORKER.with(|w| w.get()) }

        fn post(s: Arc<Slot>) {
            QUEUE.lock().push_back(s);
            BELL.fetch_add(1, Ordering::SeqCst);
            // SAFETY: waking sleepers on a static that is always there.
            unsafe { core::arch::wasm32::memory_atomic_notify(BELL.as_ptr(), 1); }
        }
        /// A worker's whole life: take the next job, or sleep until there is one.
        pub fn work() -> ! {
            WORKER.with(|w| w.set(true));
            WORKERS.fetch_add(1, Ordering::SeqCst);
            loop {
                let seen = BELL.load(Ordering::SeqCst);
                let next = QUEUE.lock().pop_front();
                match next {
                    Some(s) => s.run(),
                    // SAFETY: only workers get here, and they may sleep.
                    None => unsafe { core::arch::wasm32::memory_atomic_wait32(BELL.as_ptr(), seen, -1); },
                }
            }
        }
        pub fn ready() -> usize { WORKERS.load(Ordering::SeqCst) }

        pub fn available_parallelism() -> std::io::Result<std::num::NonZeroUsize> {
            Ok(std::num::NonZeroUsize::new(if on_worker() { ready() } else { 1 }).unwrap_or(std::num::NonZeroUsize::MIN))
        }

        pub struct JoinHandle<T> { slot: Arc<Slot>, out: Arc<Spin<Option<T>>> }
        impl<T> JoinHandle<T> {
            pub fn join(self) -> std::thread::Result<T> { self.slot.wait(); self.out.lock().take().ok_or_else(|| Box::new("job lost") as _) }
            pub fn is_finished(&self) -> bool { self.slot.done.load(Ordering::SeqCst) }
        }
        pub fn spawn<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> JoinHandle<T> {
            let out = Arc::new(Spin::new(None));
            let o = out.clone();
            let slot = Slot::new(Box::new(move || { let v = f(); *o.lock() = Some(v); }));
            post(slot.clone());
            JoinHandle { slot, out }
        }

        pub struct Scope<'scope, 'env: 'scope> { open: Spin<Vec<Arc<Slot>>>, _s: PhantomData<&'scope mut &'scope ()>, _e: PhantomData<&'env mut &'env ()> }
        pub struct ScopedJoinHandle<'scope, T> { slot: Arc<Slot>, out: Arc<Spin<Option<T>>>, _s: PhantomData<&'scope ()> }
        impl<T> ScopedJoinHandle<'_, T> {
            pub fn join(self) -> std::thread::Result<T> { self.slot.wait(); self.out.lock().take().ok_or_else(|| Box::new("job lost") as _) }
        }
        impl<'scope, 'env> Scope<'scope, 'env> {
            pub fn spawn<T: Send + 'scope>(&'scope self, f: impl FnOnce() -> T + Send + 'scope) -> ScopedJoinHandle<'scope, T> {
                let out = Arc::new(Spin::new(None));
                let o = out.clone();
                let job: Box<dyn FnOnce() + Send + 'scope> = Box::new(move || { let v = f(); *o.lock() = Some(v); });
                // SAFETY: `scope` waits for every job before it returns, so nothing borrowed outlives its
                // owner (a panic aborts in this build, so there is no early way out).
                let slot = Slot::new(unsafe { std::mem::transmute::<Box<dyn FnOnce() + Send + 'scope>, Job>(job) });
                if on_worker() { self.open.lock().push(slot.clone()); post(slot.clone()); } else { slot.run(); }
                ScopedJoinHandle { slot, out, _s: PhantomData }
            }
        }
        pub fn scope<'env, F, T>(f: F) -> T where F: for<'scope> FnOnce(&'scope Scope<'scope, 'env>) -> T {
            let s = Scope { open: Spin::new(Vec::new()), _s: PhantomData, _e: PhantomData };
            // SAFETY: the scope lives until every job of it has ended, below.
            let r = f(unsafe { &*(&s as *const Scope<'_, 'env>) });
            let open = std::mem::take(&mut *s.open.lock());
            for j in open { j.wait(); }
            r
        }
    }
}
#[cfg(target_arch = "wasm32")]
pub use browser::*;

/// Called first on a thread that builds the model: the window goes before it. A big build keeps every
/// core busy, and on Linux the window then waited its turn behind all of its threads (10 s for a click
/// on a small laptop). The threads it starts are the same; with nothing else to do it is as fast as before.
pub fn background() {
    #[cfg(target_os = "linux")]
    {
        extern "C" { fn setpriority(which: i32, who: u32, prio: i32) -> i32; }
        // SAFETY: plain system call; which = 0 (PRIO_PROCESS) with who = 0 is the calling thread on Linux.
        unsafe { setpriority(0, 0, 10); }
    }
}
