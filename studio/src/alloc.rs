//! Memory for the browser version. WebAssembly's own allocator has one lock for everybody, and a
//! model build asks for small pieces millions of times: eight workers were slower than four. Here
//! every worker keeps its own free pieces, and only whole batches of them pass through a lock.
//! Large pieces still come from the system allocator.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::UnsafeCell;
use std::ptr::null_mut;
use std::sync::atomic::{AtomicBool, Ordering};

/// Largest piece handled here.
const MAX: usize = 32768;
const CLASSES: usize = 44;

/// A free piece: the next one in its batch, and (first piece only) the next batch.
struct Piece { next: *mut Piece, batch: *mut Piece }

/// Sizes go up by 16 to 256, then in four steps per doubling.
fn class(size: usize) -> usize {
    if size <= 256 { return size.div_ceil(16).max(1) - 1; }
    let top = (usize::BITS - 1 - (size - 1).leading_zeros()) as usize; // 2^top < size <= 2^(top+1)
    16 + (top - 8) * 4 + ((size - 1 - (1 << top)) >> (top - 2))
}
fn class_size(c: usize) -> usize {
    if c < 16 { return (c + 1) * 16; }
    let (d, s) = ((c - 16) / 4, (c - 16) % 4);
    (1 << (d + 8)) + ((s + 1) << (d + 6))
}
fn batch_len(c: usize) -> usize { (8192 / class_size(c)).clamp(2, 64) }

/// One worker's free pieces of one size: the batch in use, and a full one in reserve.
#[derive(Clone, Copy)]
struct Bin { head: *mut Piece, len: usize, spare: *mut Piece }
struct Bins(UnsafeCell<[Bin; CLASSES]>);
thread_local! { static MINE: Bins = const { Bins(UnsafeCell::new([Bin { head: null_mut(), len: 0, spare: null_mut() }; CLASSES])) }; }

/// Full batches nobody is using.
struct Shared { busy: AtomicBool, top: UnsafeCell<*mut Piece> }
// SAFETY: `top` is only touched while `busy` is held.
unsafe impl Sync for Shared {}
static SHARED: [Shared; CLASSES] = [const { Shared { busy: AtomicBool::new(false), top: UnsafeCell::new(null_mut()) } }; CLASSES];
impl Shared {
    fn with<R>(&self, f: impl FnOnce(&mut *mut Piece) -> R) -> R {
        while self.busy.compare_exchange_weak(false, true, Ordering::Acquire, Ordering::Relaxed).is_err() { std::hint::spin_loop(); }
        // SAFETY: `busy` is held.
        let r = f(unsafe { &mut *self.top.get() });
        self.busy.store(false, Ordering::Release);
        r
    }
}

pub struct Alloc;

/// A full batch: one put back earlier, or new memory cut into pieces.
unsafe fn batch(c: usize) -> *mut Piece {
    let b = SHARED[c].with(|top| { let b = *top; if !b.is_null() { *top = (*b).batch; } b });
    if !b.is_null() { return b; }
    let (n, size) = (batch_len(c), class_size(c));
    let p = System.alloc(Layout::from_size_align_unchecked(n * size, 16));
    if p.is_null() { return null_mut(); }
    for i in 0..n {
        let next = if i + 1 < n { p.add((i + 1) * size).cast() } else { null_mut() };
        p.add(i * size).cast::<Piece>().write(Piece { next, batch: null_mut() });
    }
    p.cast()
}

/// Has this worker its own thread-locals yet? A new worker first asks for the memory they will live
/// in, and until then every worker sees the same few bytes at the bottom of memory instead.
#[cfg(target_arch = "wasm32")]
fn started() -> bool {
    let base: usize;
    // SAFETY: only reads a global that the linker always makes in a build with threads.
    unsafe { core::arch::asm!(".globaltype __tls_base, i32", "global.get __tls_base", "local.set {}", out(local) base, options(nomem, nostack, preserves_flags)); }
    base != 0
}
#[cfg(not(target_arch = "wasm32"))]
fn started() -> bool { true }

fn small(l: &Layout) -> bool { l.size() <= MAX && l.align() <= 16 }

// SAFETY: a piece is handed to one owner at a time: it is in exactly one list while free, lists are
// a worker's own or behind a lock, and size and alignment follow from the class of the layout.
unsafe impl GlobalAlloc for Alloc {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        if !small(&l) { return System.alloc(l); }
        let c = class(l.size());
        // Cut to the full size of its class, so that it can join the others when it is freed.
        if !started() { return System.alloc(Layout::from_size_align_unchecked(class_size(c), 16)); }
        MINE.with(|m| {
            let b = &mut (&mut *m.0.get())[c];
            if b.head.is_null() {
                if b.spare.is_null() { b.head = batch(c); if b.head.is_null() { return null_mut(); } } else { b.head = std::mem::replace(&mut b.spare, null_mut()); }
                b.len = batch_len(c);
            }
            let p = b.head;
            b.head = (*p).next;
            b.len -= 1;
            p.cast()
        })
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        if !small(&l) { return System.dealloc(p, l); }
        // Before the start there is no list to put it in: a handful of bytes are left unused.
        if !started() { return; }
        let c = class(l.size());
        MINE.with(|m| {
            let b = &mut (&mut *m.0.get())[c];
            if b.len == batch_len(c) {
                let full = std::mem::replace(&mut b.spare, b.head);
                if !full.is_null() { SHARED[c].with(|top| { (*full).batch = *top; *top = full; }); }
                (b.head, b.len) = (null_mut(), 0);
            }
            let p = p.cast::<Piece>();
            p.write(Piece { next: b.head, batch: null_mut() });
            b.head = p;
            b.len += 1;
        })
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, size: usize) -> *mut u8 {
        let new = Layout::from_size_align_unchecked(size, l.align());
        match (small(&l), small(&new)) {
            (true, true) if class(l.size()) == class(size) => return p,
            (false, false) => return System.realloc(p, l, size),
            _ => {}
        }
        let q = self.alloc(new);
        if !q.is_null() { std::ptr::copy_nonoverlapping(p, q, l.size().min(size)); self.dealloc(p, l); }
        q
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_size_fits_its_class_and_wastes_little() {
        for s in 0..=MAX {
            let c = class(s);
            assert!(c < CLASSES && class_size(c) >= s && class_size(c) % 16 == 0, "{s}");
            assert!(c == 0 || class_size(c - 1) < s, "{s} should be in a smaller class");
        }
    }

    /// Several threads take, resize and give back pieces, also each other's; nobody's bytes change.
    #[test]
    fn pieces_never_overlap() {
        type Held = Vec<(usize, Layout, u8)>;
        let swap: std::sync::Mutex<Held> = Default::default();
        let give = |(p, l, tag): (usize, Layout, u8)| unsafe {
            let p = p as *mut u8;
            assert!(p as usize % l.align() == 0);
            assert!(std::slice::from_raw_parts(p, l.size()).iter().all(|b| *b == tag), "a piece was overwritten");
            Alloc.dealloc(p, l);
        };
        std::thread::scope(|s| for t in 0..8u64 {
            let (swap, give) = (&swap, &give);
            s.spawn(move || {
                let mut x = t * 7919 + 1;
                let mut rnd = move |n: usize| { x ^= x << 13; x ^= x >> 7; x ^= x << 17; (x % n as u64) as usize };
                let mut held: Held = vec![];
                for i in 0..60_000 {
                    if held.len() < 200 || rnd(2) == 0 {
                        let big = if rnd(50) == 0 { 60_000 } else if rnd(8) == 0 { 5000 } else { 300 };
                        let l = Layout::from_size_align(1 + rnd(big), 1 << rnd(6)).unwrap();
                        let tag = (i % 251) as u8;
                        unsafe { let p = Alloc.alloc(l); p.write_bytes(tag, l.size()); held.push((p as usize, l, tag)); }
                    } else {
                        let k = rnd(held.len());
                        let (p, l, tag) = held.swap_remove(k);
                        match rnd(3) {
                            0 => { let n = 1 + rnd(l.size() * 2); unsafe {
                                let q = Alloc.realloc(p as *mut u8, l, n);
                                assert!(std::slice::from_raw_parts(q, n.min(l.size())).iter().all(|b| *b == tag), "resizing lost bytes");
                                q.write_bytes(tag, n);
                                held.push((q as usize, Layout::from_size_align(n, l.align()).unwrap(), tag));
                            } }
                            1 => { let mut o = swap.lock().unwrap(); o.push((p, l, tag)); if o.len() > 50 { let k = rnd(o.len()); let g = o.swap_remove(k); drop(o); give(g); } }
                            _ => give((p, l, tag)),
                        }
                    }
                }
                held.into_iter().for_each(give);
            });
        });
        swap.into_inner().unwrap().into_iter().for_each(give);
    }
}
