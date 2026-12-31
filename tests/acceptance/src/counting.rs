//! A counting global allocator for the memory tests (design.md revision 6, C-101 and C-102, B.7).
//!
//! Live heap is the bytes requested from the Rust global allocator minus the bytes returned (C-101). A test binary
//! installs it with `#[global_allocator] static A: Counting = Counting;` and holds a single test, so nothing else
//! runs while it measures. Allocations of at least `track_min()` bytes are also remembered (pointer, size, and the
//! phase set when they were made) so a test can tell whether a block the size of a whole file is still alive.
//!
//! Written by the Phase 1.5 Reviewer. Read-only for the Coder.

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicUsize, Ordering::SeqCst};

pub struct Counting;

static LIVE: AtomicIsize = AtomicIsize::new(0);
static PEAK: AtomicIsize = AtomicIsize::new(0);
static TRACK_MIN: AtomicUsize = AtomicUsize::new(usize::MAX);
static PHASE: AtomicUsize = AtomicUsize::new(0);
static OVERFLOW: AtomicBool = AtomicBool::new(false);

const SLOTS: usize = 4096;
static PTRS: [AtomicUsize; SLOTS] = [const { AtomicUsize::new(0) }; SLOTS];
static SIZES: [AtomicUsize; SLOTS] = [const { AtomicUsize::new(0) }; SLOTS];
static PHASES: [AtomicUsize; SLOTS] = [const { AtomicUsize::new(0) }; SLOTS];

fn grow(n: usize) {
    let now = LIVE.fetch_add(n as isize, SeqCst) + n as isize;
    PEAK.fetch_max(now, SeqCst);
}

fn shrink(n: usize) {
    LIVE.fetch_sub(n as isize, SeqCst);
}

fn track(p: *mut u8, size: usize) {
    if size < TRACK_MIN.load(SeqCst) {
        return;
    }
    for i in 0..SLOTS {
        if PTRS[i].compare_exchange(0, p as usize, SeqCst, SeqCst).is_ok() {
            SIZES[i].store(size, SeqCst);
            PHASES[i].store(PHASE.load(SeqCst), SeqCst);
            return;
        }
    }
    OVERFLOW.store(true, SeqCst);
}

fn untrack(p: *mut u8, size: usize) {
    // The threshold is set once and never lowered, so a smaller block was never tracked.
    if size < TRACK_MIN.load(SeqCst) {
        return;
    }
    for i in 0..SLOTS {
        if PTRS[i].compare_exchange(p as usize, 0, SeqCst, SeqCst).is_ok() {
            SIZES[i].store(0, SeqCst);
            return;
        }
    }
}

// SAFETY: every call is forwarded unchanged to `System`; the counters only observe sizes and addresses.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        // SAFETY: forwarded with the caller's layout.
        let p = unsafe { System.alloc(layout) };
        if !p.is_null() {
            grow(layout.size());
            track(p, layout.size());
        }
        p
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        // SAFETY: forwarded with the caller's layout.
        let p = unsafe { System.alloc_zeroed(layout) };
        if !p.is_null() {
            grow(layout.size());
            track(p, layout.size());
        }
        p
    }

    unsafe fn dealloc(&self, p: *mut u8, layout: Layout) {
        untrack(p, layout.size());
        shrink(layout.size());
        // SAFETY: `p` was allocated by `System` with this layout.
        unsafe { System.dealloc(p, layout) }
    }

    unsafe fn realloc(&self, p: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        // SAFETY: forwarded unchanged; `p` was allocated by `System` with `layout`.
        let q = unsafe { System.realloc(p, layout, new_size) };
        if !q.is_null() {
            untrack(p, layout.size());
            if new_size >= layout.size() {
                grow(new_size - layout.size());
            } else {
                shrink(layout.size() - new_size);
            }
            track(q, new_size);
        }
        q
    }
}

/// Live heap in bytes since the process started.
pub fn live() -> isize {
    LIVE.load(SeqCst)
}

/// The highest live heap since the last `reset_peak`.
pub fn peak() -> isize {
    PEAK.load(SeqCst)
}

/// Starts a new peak measurement at the current live heap.
pub fn reset_peak() {
    PEAK.store(LIVE.load(SeqCst), SeqCst);
}

/// Remembers every later allocation of at least `n` bytes. Set once, before the measurement.
pub fn set_track_min(n: usize) {
    TRACK_MIN.store(n.max(1), SeqCst);
}

/// Tags later allocations with `phase` (for example, the index of the file being loaded).
pub fn set_phase(phase: usize) {
    PHASE.store(phase, SeqCst);
}

/// The tracked blocks that are still alive, as `(size, phase)`.
pub fn tracked_live() -> Vec<(usize, usize)> {
    let mut v = Vec::new();
    for i in 0..SLOTS {
        if PTRS[i].load(SeqCst) != 0 {
            v.push((SIZES[i].load(SeqCst), PHASES[i].load(SeqCst)));
        }
    }
    v
}

/// True when more large blocks were alive at once than can be tracked (the check is then incomplete).
pub fn overflowed() -> bool {
    OVERFLOW.load(SeqCst)
}

/// Bytes as MiB with two decimals, for reports.
pub fn mib(n: isize) -> String {
    format!("{:.2} MiB", n as f64 / (1024.0 * 1024.0))
}
