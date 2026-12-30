// SPDX-License-Identifier: AGPL-3.0-only

//! How far through a long operation is, said by the thread that does it and
//! read by another that waits: a body smoothed all over
//! ([`crate::Volume::smooth_all_over_telling`]), a document rebuilt at another
//! voxel size ([`crate::Document::resampled`]).
//!
//! And the way back: the thread that waits may ask the operation to stop
//! ([`Progress::stop`]). Every loop that tells its steps asks before each piece
//! whether it is to go on ([`Steps::goes_on`]), and an operation that was
//! stopped gives `None` and nothing half made.

use std::ops::Range;
use std::sync::atomic::{AtomicU8, AtomicU32, AtomicUsize, Ordering};

/// How far through an operation is, in thousandths, which never goes back, and
/// whether it is to stop.
#[derive(Debug, Default)]
pub struct Progress {
    thousandths: AtomicU32,
    /// [`GOING`], and then for good [`STOPPED`] or [`COMMITTED`].
    state: AtomicU8,
    /// It is stopped by its own steps once it is so far: a stop in the middle
    /// that waits for no clock.
    #[cfg(test)]
    stops_at: Option<u32>,
    /// The steps told from there on. See [`Progress::told_past_the_stop`].
    #[cfg(test)]
    past: AtomicUsize,
}

const GOING: u8 = 0;
const STOPPED: u8 = 1;
const COMMITTED: u8 = 2;

impl Progress {
    /// Thousandths of the operation done.
    pub fn thousandths(&self) -> u32 {
        self.thousandths.load(Ordering::Relaxed)
    }

    /// Have the operation end as soon as the pieces in hand are done. Whether
    /// it will: not once it is past stopping ([`Progress::commit`]).
    pub fn stop(&self) -> bool {
        self.settle(STOPPED)
    }

    /// Whether it was asked to stop, and will.
    pub fn is_stopped(&self) -> bool {
        self.state.load(Ordering::Relaxed) == STOPPED
    }

    /// The operation is about to do what cannot be taken back, a file put in
    /// place of another: whether it may, which it may not once it was stopped.
    /// From then on it cannot be. Of this and a [`Progress::stop`] at one
    /// moment one is refused, so that nothing is done after "stopped" was said.
    pub fn commit(&self) -> bool {
        self.settle(COMMITTED)
    }

    /// Whether it is past stopping.
    pub fn is_committed(&self) -> bool {
        self.state.load(Ordering::Relaxed) == COMMITTED
    }

    /// Whether it is in `state` from here on: the first asked for stands.
    fn settle(&self, state: u8) -> bool {
        let was = self.state.compare_exchange(GOING, state, Ordering::AcqRel, Ordering::Acquire);
        was.is_ok() || was == Err(state)
    }

    /// All of it, for an operation that is the whole of the work.
    pub fn whole(&self) -> Stretch<'_> {
        self.stretch(0..1000)
    }

    /// The thousandths `of` it, for one of several operations done one after
    /// another.
    #[contracts::debug_requires(of.start <= of.end && of.end <= 1000)]
    pub fn stretch(&self, of: Range<u32>) -> Stretch<'_> {
        Stretch { progress: self, from: of.start, to: of.end }
    }

    #[cfg(test)]
    pub(crate) fn that_stops_at(thousandths: u32) -> Self {
        Self { stops_at: Some(thousandths), ..Self::default() }
    }

    /// How many times a step was told once it was as far as it stops at. Each
    /// thread that tells one has asked for the stop itself, and so begins no
    /// other piece: at most one a thread, however slow each is and whichever
    /// of them comes first.
    #[cfg(test)]
    pub(crate) fn told_past_the_stop(&self) -> usize {
        self.past.load(Ordering::Relaxed)
    }
}

/// The part of a [`Progress`] one operation has to say.
#[derive(Debug, Clone, Copy)]
pub struct Stretch<'a> {
    progress: &'a Progress,
    from: u32,
    to: u32,
}

impl Stretch<'_> {
    /// The share of it that `these` are, of `of` that share it out: for one
    /// part of the operation after another.
    #[contracts::debug_requires(these.start <= these.end && these.end <= of.max(1))]
    pub fn share(self, these: Range<usize>, of: usize) -> Self {
        let length = (self.to - self.from) as usize;
        let at = |part: usize| self.from + (length * part / of.max(1)) as u32;
        Self { from: at(these.start), to: at(these.end), ..self }
    }

    /// Whether the operation was asked to stop.
    pub fn is_stopped(self) -> bool {
        self.progress.is_stopped()
    }

    /// Whether all of it has been told, or it was stopped.
    pub fn is_over(self) -> bool {
        self.progress.is_stopped() || self.progress.thousandths() >= self.to
    }
}

/// How many small pieces are done between one look at whether to go on and the
/// next ([`Steps::goes_on_to`]).
const IN_ONE_GO: usize = 1024;

/// The steps an operation is made of, told as they are done, from as many
/// threads as do them.
#[derive(Debug)]
pub struct Steps<'a> {
    stretch: Stretch<'a>,
    done: AtomicUsize,
    of: usize,
}

impl<'a> Steps<'a> {
    /// An operation of `of` steps, said in `stretch`.
    pub fn new(stretch: Stretch<'a>, of: usize) -> Self {
        Self { stretch, done: AtomicUsize::new(0), of }
    }

    /// Whether the operation is to go on: asked before each piece of it.
    pub fn goes_on(&self) -> bool {
        !self.stretch.progress.is_stopped()
    }

    /// Whether a loop on one thread is to go on to the `index`-th of its small
    /// pieces, a step each. Asked and told only once in many ([`IN_ONE_GO`]),
    /// so that it costs a loop over every triangle nothing.
    pub fn goes_on_to(&self, index: usize) -> bool {
        if !index.is_multiple_of(IN_ONE_GO) {
            return true;
        }
        if index > 0 {
            self.step(IN_ONE_GO);
        }
        self.goes_on()
    }

    /// The rest of a loop of `of` small pieces that asked
    /// [`Steps::goes_on_to`] for each and is through: what it had not told yet.
    pub fn through(&self, of: usize) {
        self.step(of - of.saturating_sub(1) / IN_ONE_GO * IN_ONE_GO);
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
        let Stretch { progress, from, to } = self.stretch;
        let told = (done * (to - from) as usize / self.of.max(1)).min((to - from) as usize);
        let thousandths = from + told as u32;
        // The most of the two, as two threads may come here in either order.
        progress.thousandths.fetch_max(thousandths, Ordering::Relaxed);
        #[cfg(test)]
        if progress.stops_at.is_some_and(|at| thousandths >= at) {
            progress.past.fetch_add(1, Ordering::Relaxed);
            progress.stop();
        }
    }
}

/// Whom an operation that is a part of another tells, and in how many steps, if
/// anyone waits to hear.
pub(crate) type Told<'a> = Option<(&'a Steps<'a>, usize)>;

/// Whether it is to go on: yes, where there is nobody to tell.
pub(crate) fn goes_on(told: Told<'_>) -> bool {
    told.is_none_or(|(steps, _)| steps.goes_on())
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
    /// With no pieces to do, they are done.
    pub(crate) fn new(steps: &'a Steps<'a>, of: usize, pieces: usize) -> Self {
        if pieces == 0 && steps.goes_on() {
            steps.step(of);
        }
        Self { steps, of, pieces, done: AtomicUsize::new(0) }
    }

    /// [`Shared::new`], if there is anyone to tell.
    pub(crate) fn of(told: Told<'a>, pieces: usize) -> Option<Self> {
        told.map(|(steps, of)| Self::new(steps, of, pieces))
    }

    /// See [`Steps::goes_on`].
    pub(crate) fn goes_on(&self) -> bool {
        self.steps.goes_on()
    }

    /// Whether a loop is to go on to the next of its pieces, which is told if
    /// it is. Yes, where there is nobody to tell.
    pub(crate) fn takes_the_next(shared: &Option<Self>) -> bool {
        shared.as_ref().is_none_or(|shared| {
            let goes_on = shared.goes_on();
            if goes_on {
                shared.piece_done();
            }
            goes_on
        })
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

    /// Of a stop and a commit the first stands, and the other is told so,
    /// asked again too.
    #[test]
    fn what_is_committed_is_not_stopped_nor_the_other_way_round() {
        let stopped = Progress::default();
        assert!(stopped.stop() && stopped.stop() && !stopped.commit());
        assert!(stopped.is_stopped() && !stopped.is_committed());
        let committed = Progress::default();
        assert!(committed.commit() && !committed.stop());
        assert!(committed.is_committed() && !committed.is_stopped());
        assert!(Steps::new(committed.whole(), 1).goes_on());
    }

    proptest! {
        /// The shares of a stretch lie end to end and make up the whole of it.
        #[test]
        fn shares_lie_end_to_end(from in 0_u32..500, long in 0_u32..500, parts in 1_usize..70) {
            let progress = Progress::default();
            let whole = progress.stretch(from..from + long);
            let mut at = from;
            for part in 0..parts {
                let share = whole.share(part..part + 1, parts);
                prop_assert_eq!(share.from, at);
                at = share.to;
            }
            prop_assert_eq!(at, from + long);
        }
    }

    proptest! {
        /// Whatever the steps are cut into, the last of them says that all is
        /// done, and no reading is lower than the one before it.
        #[test]
        fn the_last_step_says_all_and_none_goes_back(
            by in proptest::collection::vec(0usize..400, 1..60),
        ) {
            let progress = Progress::default();
            let steps = Steps::new(progress.whole(), by.iter().sum());
            let mut last = 0;
            for step in &by {
                steps.step(*step);
                prop_assert!(progress.thousandths() >= last, "it went back");
                last = progress.thousandths();
            }
            let of: usize = by.iter().sum();
            prop_assert_eq!(last, if of == 0 { 0 } else { 1000 });
        }

        /// Operations one after another each say their own stretch and no more,
        /// and the last ends the whole.
        #[test]
        fn stretches_one_after_another_are_the_whole(
            at in 0u32..=1000,
            steps in proptest::array::uniform2(1usize..300),
        ) {
            let progress = Progress::default();
            for (stretch, of, end) in [(0..at, steps[0], at), (at..1000, steps[1], 1000)] {
                let steps = Steps::new(progress.stretch(stretch.clone()), of);
                for _ in 0..of {
                    steps.step(1);
                    prop_assert!(progress.thousandths() >= stretch.start);
                }
                prop_assert_eq!(progress.thousandths(), end);
            }
        }

        /// The shares of any number of pieces come to exactly what was shared,
        /// so that what follows them is not said too early or too late.
        #[test]
        fn the_shares_of_the_pieces_come_to_the_whole(
            of in 0usize..5_000,
            pieces in 0usize..3_000,
        ) {
            let progress = Progress::default();
            let steps = Steps::new(progress.whole(), of);
            let shared = Shared::new(&steps, of, pieces);
            for _ in 0..pieces {
                shared.piece_done();
            }
            prop_assert_eq!(steps.done(), of);
        }
    }
}
