// SPDX-License-Identifier: AGPL-3.0-only

//! The system's allocator, counting the bytes out and the most there were at
//! once: what a bound on memory is held to, in place of the engine's own
//! sums, which are what is being held to account.
//!
//! The allocator is the whole process's, so that a test that reads it is in a
//! binary of its own, one test to it, and names it with `mod counting;`. An
//! example takes it by its path.

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

struct Counting;

static OUT: AtomicU64 = AtomicU64::new(0);
static MOST: AtomicU64 = AtomicU64::new(0);

// SAFETY: every call is passed on to the system's allocator as it came; the
// counting beside it allocates nothing. `realloc` is the trait's own, which
// has the old block and the new out at once, as the system's may.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let out = OUT.fetch_add(layout.size() as u64, Relaxed) + layout.size() as u64;
        MOST.fetch_max(out, Relaxed);
        // SAFETY: the caller's promises are this function's own.
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, at: *mut u8, layout: Layout) {
        OUT.fetch_sub(layout.size() as u64, Relaxed);
        // SAFETY: as above.
        unsafe { System.dealloc(at, layout) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

/// What some work took of the memory.
#[derive(Debug, Clone, Copy)]
pub struct Took {
    /// The most bytes it had out at once, over what was out before it.
    pub most: u64,
    /// What it left out behind it.
    pub kept: u64,
}

/// What `work` gives, and what it took.
pub fn counted<T>(work: impl FnOnce() -> T) -> (T, Took) {
    let before = OUT.load(Relaxed);
    MOST.store(before, Relaxed);
    let made = work();
    let took = Took {
        most: MOST.load(Relaxed).saturating_sub(before),
        kept: OUT.load(Relaxed).saturating_sub(before),
    };
    (made, took)
}
