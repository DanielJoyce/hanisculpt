// SPDX-License-Identifier: AGPL-3.0-only

//! The mask and the paint a gesture found, packed after it (issue 674), and
//! with the paint how far it had drifted ([`crate::paint::drift`]).
//!
//! A gesture leaves the voxels it found of its body's mask and paint as they
//! lie, which costs the end of a stroke nothing: they are shared, not copied.
//! The history packs them when it is next asked ([`History::go_on_packing`],
//! once a frame), on a thread of its own, and files what comes back. Packed
//! by the stroke itself, on every core, the end of one mask stroke of 7,800
//! bricks went from 9 ms to 69 and its undo from 30 ms to 610
//! (`docs/PERFORMANCE.md`, under issue 674).
//!
//! The field is not left so: it has always been packed as the stroke ends,
//! and is quicker to pack than it was.
//!
//! An entry is whole at every moment, packed or not, and weighs what it holds
//! at that moment ([`StrokeEdit::bytes`]). One undone while it is being packed
//! is undone from the voxels, and what the thread makes of it is dropped.

use std::sync::mpsc::{Receiver, TryRecvError};

use super::{
    Change, Entry, History, PriorDrifts, PriorMasks, PriorPaints, StrokeEdit, prior_bytes,
};
use crate::brick::{Packs, Stored};
use crate::paint::field::Rgba;

/// Bricks packed at each asking where there is no thread to do it on, the
/// browser: in all, however many bodies' parts the entry has (issue 758). An
/// arithmetic guess, not measured there: a brick of a soft mask takes about 80
/// microseconds on one core of the build machine.
const BRICKS_AT_A_TIME: usize = 16;

/// The prior contents of what lies beside the field.
#[derive(Debug, Default, Clone)]
pub(super) struct Sides {
    pub(super) masks: PriorMasks,
    pub(super) paints: PriorPaints,
    pub(super) drifts: PriorDrifts,
    /// How many bricks, of the three lists in that order, are as small as they
    /// get. The next, if there is one, is of voxels nobody has tried to pack.
    settled: usize,
    /// What they weigh.
    pub(super) bytes: usize,
}

/// One brick of [`Sides`]. A drift is kept as a paint is.
enum Next<'a> {
    Mask(&'a mut Option<Stored<u8>>),
    Paint(&'a mut Option<Stored<Rgba>>),
}

impl Sides {
    pub(super) fn new(masks: PriorMasks, paints: PriorPaints, drifts: PriorDrifts) -> Self {
        let bytes = masks.iter().map(prior_bytes).sum::<usize>()
            + paints.iter().map(prior_bytes).sum::<usize>()
            + drifts.iter().map(prior_bytes).sum::<usize>();
        let mut sides = Self { masks, paints, drifts, settled: 0, bytes };
        sides.skip_settled();
        sides
    }

    /// Pass over what has no voxels to pack.
    fn skip_settled(&mut self) {
        while self.is_loose() && !self.next_has_voxels() {
            self.settled += 1;
        }
    }

    /// How many bricks there are in all three lists.
    fn len(&self) -> usize {
        self.masks.len() + self.paints.len() + self.drifts.len()
    }

    /// The next brick to be looked at, which there is one of.
    fn next(&mut self) -> Next<'_> {
        let Some(at) = self.settled.checked_sub(self.masks.len()) else {
            return Next::Mask(&mut self.masks[self.settled].1);
        };
        match at.checked_sub(self.paints.len()) {
            None => Next::Paint(&mut self.paints[at].1),
            Some(at) => Next::Paint(&mut self.drifts[at].1),
        }
    }

    fn next_has_voxels(&mut self) -> bool {
        match self.next() {
            Next::Mask(brick) => matches!(brick, Some(Stored::Whole(_))),
            Next::Paint(brick) => matches!(brick, Some(Stored::Whole(_))),
        }
    }

    /// Whether any of it is still to be packed.
    fn is_loose(&self) -> bool {
        self.settled < self.len()
    }

    /// Pack the next `most` bricks that are still to be packed, and say how
    /// many it packed.
    fn pack(&mut self, most: usize) -> usize {
        fn tighten<T: Packs>(brick: &mut Option<Stored<T>>) -> usize {
            brick.as_mut().map_or(0, Stored::tighten)
        }
        for packed in 0..most {
            if !self.is_loose() {
                return packed;
            }
            self.bytes -= match self.next() {
                Next::Mask(brick) => tighten(brick),
                Next::Paint(brick) => tighten(brick),
            };
            self.settled += 1;
            self.skip_settled();
        }
        most
    }
}

impl StrokeEdit {
    /// This entry with all of it packed, for a test of what one weighs.
    #[cfg(test)]
    pub(crate) fn packed(mut self) -> Self {
        self.sides.pack(usize::MAX);
        self
    }
}

impl Entry {
    fn sides(&self) -> impl Iterator<Item = &Sides> {
        self.changes.iter().filter_map(|change| match change {
            Change::Bricks { edit, .. } => Some(&edit.sides),
            _ => None,
        })
    }

    fn sides_mut(&mut self) -> impl Iterator<Item = &mut Sides> {
        self.changes.iter_mut().filter_map(|change| match change {
            Change::Bricks { edit, .. } => Some(&mut edit.sides),
            _ => None,
        })
    }

    fn is_loose(&self) -> bool {
        self.sides().any(Sides::is_loose)
    }
}

/// An entry's sides on the packing thread.
pub(super) struct Away {
    /// [`Entry::serial`] of it.
    entry: u64,
    back: Receiver<Vec<Sides>>,
}

impl History {
    /// Whether anything it holds is still to be packed: what a window asks
    /// itself before it goes to sleep, as only [`History::go_on_packing`]
    /// files what the thread has made.
    pub fn is_packing(&self) -> bool {
        self.packing.is_some() || self.undo.iter().chain(&self.redo).any(Entry::is_loose)
    }

    /// File what has been packed since the last asking, and send off the next
    /// entry that has anything to pack. One entry at a time, on one thread,
    /// so that a stroke has the pool to itself; where there are no threads, a
    /// few bricks of it here.
    pub fn go_on_packing(&mut self) {
        if let Some(away) = &self.packing {
            let back = match away.back.try_recv() {
                Err(TryRecvError::Empty) => return,
                Ok(back) => Some(back),
                Err(TryRecvError::Disconnected) => None,
            };
            let entry = away.entry;
            self.packing = None;
            self.change_sides(entry, |entry| match back {
                Some(back) => {
                    entry.sides_mut().zip(back).for_each(|(sides, packed)| *sides = packed)
                }
                // The thread came to grief. Its entry is good as it is, and
                // is not sent again.
                None => entry.sides_mut().for_each(|sides| sides.settled = sides.len()),
            });
        }
        let Some(next) = self.undo.iter().chain(&self.redo).find(|entry| entry.is_loose()) else {
            return;
        };
        let serial = next.serial;
        #[cfg(not(target_arch = "wasm32"))]
        {
            let mut sides: Vec<Sides> = next.sides().cloned().collect();
            let (send, back) = std::sync::mpsc::channel();
            let thread = std::thread::Builder::new().name("undo packing".to_string());
            let started = thread.spawn(move || {
                for sides in &mut sides {
                    sides.pack(usize::MAX);
                }
                // Nobody is waiting if the history has gone.
                let _ = send.send(sides);
            });
            if started.is_ok() {
                self.packing = Some(Away { entry: serial, back });
                return;
            }
        }
        self.pack_here(serial, BRICKS_AT_A_TIME);
    }

    /// Pack up to `most` bricks of an entry, here and now: each body's part of
    /// it is given what the parts before it left.
    fn pack_here(&mut self, serial: u64, most: usize) {
        self.change_sides(serial, |entry| {
            let mut left = most;
            for sides in entry.sides_mut() {
                left -= sides.pack(left);
            }
        });
    }

    /// Change how an entry holds its sides, if it is still here, and weigh it
    /// again. **Nothing is let go for it**: packing makes an entry no larger.
    fn change_sides(&mut self, serial: u64, change: impl FnOnce(&mut Entry)) {
        let mut entries = self.undo.iter_mut().chain(&mut self.redo);
        let Some(entry) = entries.find(|entry| entry.serial == serial) else {
            return;
        };
        let weight = |entry: &Entry| entry.sides().map(|sides| sides.bytes).sum::<usize>();
        let before = weight(entry);
        change(entry);
        let saved = before - weight(entry);
        entry.stroke_bytes -= saved;
        self.bytes -= saved;
    }
}

#[cfg(test)]
#[path = "packing_tests.rs"]
mod tests;
