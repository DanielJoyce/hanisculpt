// SPDX-License-Identifier: AGPL-3.0-only

//! What an operation copies, visits and marks, counted in the doors that every
//! operation goes through (issue 667).
//!
//! An operation is slow for one of a few causes, and most of them are shared:
//! voxels copied, voxels visited that do not change, bricks remeshed that came
//! out the same. Which of them it is was worked out for one operation at a
//! time, from times taken on a busy machine. These are counts, which come out
//! the same on any machine, and a clock beside them for the one thread that
//! asks for it.
//!
//! **Nothing of this is in a shipped build.** The hooks below are empty there
//! and take what they would count as a closure that is never called. They count
//! under `cfg(test)` and under the `test-support` feature, and only once a test
//! asks: see `counted` and `count_everywhere`, which
//! `crate::testing::tally` hands to the application's tests.
//!
//! # What is counted, and what is not
//!
//! - **Bytes copied**: what a copy sets down, when it is set down. A brick of
//!   any grid at the first write that finds its voxels shared, which is where
//!   it is copied ([`crate::brick::Voxels`]), or for the stroke's record; a
//!   box gathered for a brush to read; a brick put back from that record; and
//!   a brick packed, for the history or a file, or unpacked out of history. What the mesher
//!   gathers to mesh a brick is meshing and is not here.
//! - **Voxels visited**: the voxels an edit's loop went to, whether it changed
//!   them or not. A field edit counts each line it walks, less what it passes
//!   over; a mask or paint edit counts its box in each brick, and a merge's
//!   paint the voxels of the other body it can lie on, and the pass that puts
//!   distances back each voxel it works out, each time; **a brick opened
//!   by `make_dense` is counted whole**, since every writer that opens one that
//!   way goes over all of it. One that writes a voxel or two opens it by `open`
//!   and counts for itself. A voxel read by something that writes no voxel (a
//!   pick, a pass over a brick to see whether it holds one value) is no visit.
//! - **Bricks marked**: what is handed over to be meshed again, once for each
//!   time it is handed over.
//! - **Chunks of the relief worked out**: what the rolling ball works out
//!   (`paint/ball.rs`), each time. On the thread that is counted and not in the
//!   background, whose threads have no tally: so this is what a press waits for.
//!   And the times it set about it, whatever the chunks: each works a margin out
//!   that it shares with no other, and there is one at least for every ball.
//!
//! How many voxels *changed* is not counted here. A body before and a body
//! after say it, and say it whatever road the change came by, so a writer that
//! goes past these doors shows as voxels changed that nobody visited.

/// Which of a body's three grids of voxels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(not(any(test, feature = "test-support")), allow(dead_code))]
pub enum Grid {
    Field,
    Mask,
    Paint,
}

/// What a stretch of time went on, for the clock. What is none of these is the
/// operation's own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(not(any(test, feature = "test-support")), allow(dead_code))]
pub enum Part {
    /// Working out which bricks an edit goes to, and which voxels of them it
    /// cannot change: `Plan::make` and the lines of `volume/settled.rs`.
    Planning,
    Copying,
    Visiting(Grid),
    /// Reading voxel after voxel and writing none: the search of a stamp's box
    /// for surface that is new, the look for bricks of one value at the end of
    /// a stroke, the share of a body that is masked. Timed and not counted.
    Scanning,
    /// Putting back what an edit across the cores wrote, with the stroke's
    /// record of it, and marking what it changed. An edit on one core does
    /// both a brick at a time, in its visit.
    Marking,
    Meshing,
}

#[cfg(not(any(test, feature = "test-support")))]
pub(crate) use off::*;
#[cfg(any(test, feature = "test-support"))]
pub use on::{Spent, Tally, clock, count_everywhere, counted, counted_here, spent, taken};
#[cfg(any(test, feature = "test-support"))]
pub(crate) use on::{Visited, copied, during, marked, rolled, visited};

/// The hooks as they are shipped: nothing.
#[cfg(not(any(test, feature = "test-support")))]
mod off {
    use super::{Grid, Part};

    #[inline(always)]
    pub(crate) fn copied(_bytes: impl FnOnce() -> usize) {}

    #[inline(always)]
    pub(crate) fn visited(_grid: Grid, _voxels: impl FnOnce() -> usize) {}

    #[inline(always)]
    pub(crate) fn marked(_bricks: impl FnOnce() -> usize) {}

    #[inline(always)]
    pub(crate) fn rolled(_chunks: impl FnOnce() -> usize) {}

    #[inline(always)]
    pub(crate) fn during(_part: Part) -> During {
        During
    }

    /// See `on::During`.
    pub(crate) struct During;

    /// See `on::Visited`.
    pub(crate) struct Visited;

    impl Visited {
        #[inline(always)]
        pub(crate) fn of(_grid: Grid) -> Self {
            Visited
        }

        #[inline(always)]
        pub(crate) fn add(&mut self, _voxels: impl FnOnce() -> usize) {}
    }
}

#[cfg(any(test, feature = "test-support"))]
mod on {
    use std::cell::{Cell, RefCell};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
    use std::time::Duration;

    use web_time::Instant;

    use super::{Grid, Part};

    /// What was counted.
    #[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
    pub struct Tally {
        pub copied_bytes: u64,
        /// By [`Grid`]: the field, the mask, the paint.
        pub visited: [u64; 3],
        pub marked: u64,
        /// Chunks of the relief worked out.
        pub rolled: u64,
        /// How many times some of them were, together.
        pub times_rolled: u64,
    }

    impl Tally {
        pub fn visited_in(&self, grid: Grid) -> u64 {
            self.visited[grid as usize]
        }

        pub fn all_visited(&self) -> u64 {
            self.visited.iter().sum()
        }
    }

    #[derive(Debug, Default)]
    struct Counters {
        copied: AtomicU64,
        visited: [AtomicU64; 3],
        marked: AtomicU64,
        rolled: AtomicU64,
        times_rolled: AtomicU64,
    }

    impl Counters {
        const fn nought() -> Self {
            Counters {
                copied: AtomicU64::new(0),
                visited: [const { AtomicU64::new(0) }; 3],
                marked: AtomicU64::new(0),
                rolled: AtomicU64::new(0),
                times_rolled: AtomicU64::new(0),
            }
        }

        fn take(&self) -> Tally {
            Tally {
                copied_bytes: self.copied.swap(0, Ordering::Relaxed),
                visited: [0, 1, 2].map(|grid| self.visited[grid].swap(0, Ordering::Relaxed)),
                marked: self.marked.swap(0, Ordering::Relaxed),
                rolled: self.rolled.swap(0, Ordering::Relaxed),
                times_rolled: self.times_rolled.swap(0, Ordering::Relaxed),
            }
        }
    }

    /// The one every thread counts into that has none of its own.
    static EVERYWHERE: Counters = Counters::nought();
    static COUNTING_EVERYWHERE: AtomicBool = AtomicBool::new(false);

    thread_local! {
        /// The one this thread counts into, set on the threads of a pool made
        /// by `counted`. Tests run beside one another, and a count they all
        /// shared would be of all of them.
        static MINE: RefCell<Option<Arc<Counters>>> = const { RefCell::new(None) };
        static CLOCK: RefCell<Option<Clock>> = const { RefCell::new(None) };
        static CLOCKED: Cell<bool> = const { Cell::new(false) };
    }

    /// Hand the counters in force on this thread to `count`, if there are any.
    fn with(count: impl FnOnce(&Counters)) {
        MINE.with_borrow(|mine| match mine {
            Some(mine) => count(mine),
            None if COUNTING_EVERYWHERE.load(Ordering::Relaxed) => count(&EVERYWHERE),
            None => {}
        });
    }

    pub(crate) fn copied(bytes: impl FnOnce() -> usize) {
        with(|counters| {
            counters.copied.fetch_add(bytes() as u64, Ordering::Relaxed);
        });
    }

    pub(crate) fn visited(grid: Grid, voxels: impl FnOnce() -> usize) {
        with(|counters| {
            counters.visited[grid as usize].fetch_add(voxels() as u64, Ordering::Relaxed);
        });
    }

    pub(crate) fn marked(bricks: impl FnOnce() -> usize) {
        with(|counters| {
            counters.marked.fetch_add(bricks() as u64, Ordering::Relaxed);
        });
    }

    pub(crate) fn rolled(chunks: impl FnOnce() -> usize) {
        with(|counters| {
            counters.rolled.fetch_add(chunks() as u64, Ordering::Relaxed);
            counters.times_rolled.fetch_add(1, Ordering::Relaxed);
        });
    }

    /// Voxels visited in one brick, added up a line at a time and counted once,
    /// when it goes.
    pub(crate) struct Visited {
        grid: Grid,
        voxels: usize,
        counting: bool,
    }

    impl Visited {
        pub(crate) fn of(grid: Grid) -> Self {
            let mut counting = false;
            with(|_| counting = true);
            Visited { grid, voxels: 0, counting }
        }

        #[inline]
        pub(crate) fn add(&mut self, voxels: impl FnOnce() -> usize) {
            if self.counting {
                self.voxels += voxels();
            }
        }
    }

    impl Drop for Visited {
        fn drop(&mut self) {
            if self.counting {
                visited(self.grid, || self.voxels);
            }
        }
    }

    /// Do `work` and say what it counted, and nothing of what other tests do
    /// beside it.
    ///
    /// The work runs in a pool of threads of its own, each of which counts into
    /// this one tally, so that what an edit does across cores is counted too.
    /// A thread the work starts for itself is not.
    pub fn counted<R: Send>(work: impl FnOnce() -> R + Send) -> (R, Tally) {
        let counters = Arc::new(Counters::nought());
        let theirs = Arc::clone(&counters);
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(4)
            .start_handler(move |_| MINE.set(Some(Arc::clone(&theirs))))
            .build()
            .expect("four threads");
        let result = pool.install(work);
        (result, counters.take())
    }

    /// The same of what this thread does itself, for what has to stay on it
    /// (a window's application). What it hands to other threads is not
    /// counted: chunks of the relief are, as they are where they are asked for.
    pub fn counted_here<R>(work: impl FnOnce() -> R) -> (R, Tally) {
        let counters = Arc::new(Counters::nought());
        let before = MINE.replace(Some(Arc::clone(&counters)));
        let result = work();
        MINE.set(before);
        (result, counters.take())
    }

    /// Count on every thread of the process that has no tally of its own, the
    /// ones that save a file included. For an instrument that is run alone:
    /// beside other tests it counts them as well.
    pub fn count_everywhere(on: bool) {
        EVERYWHERE.take();
        COUNTING_EVERYWHERE.store(on, Ordering::Relaxed);
    }

    /// What was counted everywhere since this was last asked.
    pub fn taken() -> Tally {
        EVERYWHERE.take()
    }

    /// How long this thread spent on each [`Part`].
    #[derive(Debug, Default, Clone, Copy, PartialEq)]
    pub struct Spent {
        pub planning: Duration,
        pub copying: Duration,
        /// By [`Grid`], as the voxels are counted.
        pub visiting: [Duration; 3],
        pub scanning: Duration,
        pub marking: Duration,
        pub meshing: Duration,
    }

    impl Spent {
        /// All of it together. What is left of a stretch of time without it is
        /// the operation's own.
        pub fn all(&self) -> Duration {
            let visiting: Duration = self.visiting.iter().sum();
            self.planning + self.copying + visiting + self.scanning + self.marking + self.meshing
        }
    }

    impl std::ops::AddAssign for Spent {
        fn add_assign(&mut self, more: Spent) {
            self.planning += more.planning;
            self.copying += more.copying;
            for (grid, more) in self.visiting.iter_mut().zip(more.visiting) {
                *grid += more;
            }
            self.scanning += more.scanning;
            self.marking += more.marking;
            self.meshing += more.meshing;
        }
    }

    /// A clock that charges each moment to the innermost part under way, so
    /// that the copying inside a visit is copying and is counted once.
    ///
    /// It is told the time and never asks for it, so that a test can tell it.
    pub(super) struct Clock {
        since: Instant,
        under_way: Vec<Part>,
        spent: Spent,
    }

    impl Clock {
        pub(super) fn started(now: Instant) -> Self {
            Clock { since: now, under_way: Vec::new(), spent: Spent::default() }
        }

        pub(super) fn begin(&mut self, part: Part, now: Instant) {
            self.charge(now);
            self.under_way.push(part);
        }

        pub(super) fn end(&mut self, now: Instant) {
            self.charge(now);
            self.under_way.pop();
        }

        pub(super) fn taken(&mut self, now: Instant) -> Spent {
            self.charge(now);
            std::mem::take(&mut self.spent)
        }

        fn charge(&mut self, now: Instant) {
            let passed = now - std::mem::replace(&mut self.since, now);
            match self.under_way.last() {
                Some(Part::Planning) => self.spent.planning += passed,
                Some(Part::Copying) => self.spent.copying += passed,
                Some(Part::Visiting(grid)) => self.spent.visiting[*grid as usize] += passed,
                Some(Part::Scanning) => self.spent.scanning += passed,
                Some(Part::Marking) => self.spent.marking += passed,
                Some(Part::Meshing) => self.spent.meshing += passed,
                None => {}
            }
        }
    }

    /// Time the parts on this thread, or stop. What other threads do is time
    /// this one spends waiting, and is charged to the part it waits in.
    pub fn clock(on: bool) {
        CLOCK.set(on.then(|| Clock::started(Instant::now())));
        CLOCKED.set(on);
    }

    /// What this thread spent since this was last asked.
    pub fn spent() -> Spent {
        CLOCK.with_borrow_mut(|clock| {
            clock.as_mut().map_or_else(Spent::default, |clock| clock.taken(Instant::now()))
        })
    }

    /// Charge the time until what this returns goes to `part`.
    #[must_use = "the part ends when this is dropped"]
    pub(crate) fn during(part: Part) -> During {
        let timed = CLOCKED.get();
        if timed {
            CLOCK.with_borrow_mut(|clock| {
                if let Some(clock) = clock.as_mut() {
                    clock.begin(part, Instant::now());
                }
            });
        }
        During { timed }
    }

    pub(crate) struct During {
        timed: bool,
    }

    impl Drop for During {
        fn drop(&mut self) {
            if self.timed {
                CLOCK.with_borrow_mut(|clock| {
                    if let Some(clock) = clock.as_mut() {
                        clock.end(Instant::now());
                    }
                });
            }
        }
    }
}

#[cfg(test)]
mod tests;
