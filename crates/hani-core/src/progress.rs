// SPDX-License-Identifier: AGPL-3.0-only

//! How far through a long operation is, said by the thread that does it and
//! read by another that waits: a body smoothed all over
//! ([`crate::Volume::smooth_all_over_telling`]), a document rebuilt at another
//! voxel size ([`crate::Document::resampled`]).

use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};

/// How far through an operation is, in thousandths. It never goes back.
#[derive(Debug, Default)]
pub struct Progress(AtomicU32);

impl Progress {
    /// Thousandths of the operation done.
    pub fn thousandths(&self) -> u32 {
        self.0.load(Ordering::Relaxed)
    }
}

/// The steps an operation is made of, told as they are done, from as many
/// threads as do them.
#[derive(Debug)]
pub struct Steps<'a> {
    progress: &'a Progress,
    done: AtomicUsize,
    of: usize,
}

impl<'a> Steps<'a> {
    /// An operation of `of` steps, said in `progress`.
    pub fn new(progress: &'a Progress, of: usize) -> Self {
        Self { progress, done: AtomicUsize::new(0), of }
    }

    /// How many steps were told, which may be more than there were.
    #[cfg(test)]
    pub(crate) fn done(&self) -> usize {
        self.done.load(Ordering::Relaxed)
    }

    /// `by` more steps are done.
    pub fn step(&self, by: usize) {
        if by == 0 {
            return;
        }
        let done = self.done.fetch_add(by, Ordering::Relaxed) + by;
        let thousandths = (done * 1000 / self.of.max(1)).min(1000) as u32;
        // The most of the two, as two threads may come here in either order.
        self.progress.0.fetch_max(thousandths, Ordering::Relaxed);
    }
}

/// `steps` shared out over `pieces` that are done in any order and by any
/// thread: each piece done tells its share, and all of them tell `steps`,
/// neither one more nor one less.
#[derive(Debug)]
pub(crate) struct Shared<'a> {
    steps: &'a Steps<'a>,
    of: usize,
    pieces: usize,
    done: AtomicUsize,
}

impl<'a> Shared<'a> {
    pub(crate) fn new(steps: &'a Steps<'a>, of: usize, pieces: usize) -> Self {
        Self { steps, of, pieces, done: AtomicUsize::new(0) }
    }

    /// One more of the pieces is done.
    pub(crate) fn piece_done(&self) {
        let before = self.done.fetch_add(1, Ordering::Relaxed);
        let told = |pieces: usize| self.of * pieces / self.pieces.max(1);
        self.steps.step(told(before + 1) - told(before));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    proptest! {
        /// Whatever the steps are cut into, the last of them says that all is
        /// done, and no reading is lower than the one before it.
        #[test]
        fn the_last_step_says_all_and_none_goes_back(
            by in proptest::collection::vec(0usize..400, 1..60),
        ) {
            let progress = Progress::default();
            let steps = Steps::new(&progress, by.iter().sum());
            let mut last = 0;
            for step in &by {
                steps.step(*step);
                prop_assert!(progress.thousandths() >= last, "it went back");
                last = progress.thousandths();
            }
            let of: usize = by.iter().sum();
            prop_assert_eq!(last, if of == 0 { 0 } else { 1000 });
        }

        /// The shares of any number of pieces come to exactly what was shared,
        /// so that what follows them is not said too early or too late.
        #[test]
        fn the_shares_of_the_pieces_come_to_the_whole(
            of in 0usize..5_000,
            pieces in 1usize..3_000,
        ) {
            let progress = Progress::default();
            let steps = Steps::new(&progress, of);
            let shared = Shared::new(&steps, of, pieces);
            for _ in 0..pieces {
                shared.piece_done();
            }
            prop_assert_eq!(steps.done(), of);
        }
    }
}
