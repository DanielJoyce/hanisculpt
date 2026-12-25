// SPDX-License-Identifier: AGPL-3.0-only

//! The bricks of a grid beside the field, a mask or a layer of paint, and
//! beside them what is asked of the whole grid at every move or release
//! (issue 667): which bricks may be folded, and what the grid adds up to.
//!
//! Each used to be found by reading every voxel of every dense brick: 33 ms a
//! move for the mask's card and 17 ms a release on a large body, as measured in
//! `docs/PERFORMANCE.md`. Here the doors that change a brick note which it
//! was, and only those are read.
//!
//! **It reads as the map it holds and is written only through the doors
//! below,** so a writer that forgets to note it does not compile.

use std::ops::Deref;

use contracts::debug_ensures;
use glam::IVec3;
use rayon::prelude::*;
use rustc_hash::{FxHashMap, FxHashSet};

use super::Held;
use super::side_write::SideBrick;
use crate::brick::BrickCoord;

/// Bricks to add up from which it is done across the cores: one is some 2.5 us
/// (measured), and waking the cores is more than a few of them.
const ACROSS_FROM: usize = 32;

/// See the module.
#[derive(Debug, Clone)]
pub(crate) struct KeptBricks<B> {
    map: FxHashMap<BrickCoord, B>,
    /// The bricks put or written since the last fold: every brick that a
    /// fold would change is one of them.
    unfolded: FxHashSet<BrickCoord>,
    /// The bricks put or written since they were last added up. A write only
    /// notes its brick here: adding up at every write made a small stamp on a
    /// small body 15 to 25 in 100 slower (measured).
    unsummed: FxHashSet<BrickCoord>,
    /// [`SideBrick::sum`] of each brick that is not one of those, where it is
    /// not nought.
    sums: FxHashMap<BrickCoord, u64>,
    /// All of `sums`.
    sum: u64,
}

impl<B> Default for KeptBricks<B> {
    fn default() -> Self {
        KeptBricks {
            map: FxHashMap::default(),
            unfolded: FxHashSet::default(),
            unsummed: FxHashSet::default(),
            sums: FxHashMap::default(),
            sum: 0,
        }
    }
}

impl<B> Deref for KeptBricks<B> {
    type Target = FxHashMap<BrickCoord, B>;

    #[inline]
    fn deref(&self) -> &Self::Target {
        &self.map
    }
}

/// Whether a fold might change `brick`: one with an array, which may hold one
/// value all over, or a tile of what a brick that is not there reads as.
fn may_fold<B: SideBrick>(brick: &B) -> bool {
    match brick.held() {
        Held::Dense(_) => true,
        Held::Uniform(value) => value == B::ABSENT,
    }
}

impl<B: SideBrick> From<FxHashMap<BrickCoord, B>> for KeptBricks<B> {
    /// Of a whole grid made elsewhere, which is read once, across the cores.
    fn from(map: FxHashMap<BrickCoord, B>) -> Self {
        let unfolded = map.iter().filter(|(_, brick)| may_fold(*brick)).map(|(at, _)| *at);
        let unfolded = unfolded.collect();
        let sums: FxHashMap<BrickCoord, u64> = map
            .par_iter()
            .map(|(at, brick)| (*at, brick.sum()))
            .filter(|(_, sum)| *sum > 0)
            .collect::<Vec<_>>()
            .into_iter()
            .collect();
        let sum = sums.values().sum();
        KeptBricks { map, unfolded, unsummed: FxHashSet::default(), sums, sum }
    }
}

impl<B: SideBrick> KeptBricks<B> {
    /// What every voxel of the grid adds up to: what is kept, and what was
    /// written since, read now.
    pub(crate) fn sum(&self) -> u64 {
        self.sum + self.added_up().iter().map(|(_, sum)| sum).sum::<u64>()
    }

    /// The bricks not added up yet and what each comes to.
    fn added_up(&self) -> Vec<(BrickCoord, u64)> {
        let one = |at: &BrickCoord| (*at, self.map.get(at).map_or(0, B::sum));
        if self.unsummed.len() < ACROSS_FROM {
            self.unsummed.iter().map(one).collect()
        } else {
            self.unsummed.par_iter().map(one).collect()
        }
    }

    /// Note that the brick at `coord` is another than it was.
    fn note(&mut self, coord: BrickCoord) {
        self.unfolded.insert(coord);
        if self.unsummed.insert(coord) {
            self.sum -= self.sums.remove(&coord).unwrap_or(0);
        }
    }

    /// Put `brick` at `coord`, and hand back what was there.
    pub(crate) fn insert(&mut self, coord: BrickCoord, brick: B) -> Option<B> {
        self.note(coord);
        self.map.insert(coord, brick)
    }

    pub(crate) fn remove(&mut self, coord: BrickCoord) -> Option<B> {
        self.note(coord);
        self.map.remove(&coord)
    }

    /// Write one voxel, given its place in its brick. What it holds already is
    /// no write: a tile stays one, and voxels that another body shares are not
    /// copied.
    pub(crate) fn write(&mut self, coord: BrickCoord, index: usize, value: B::Value) {
        if self.map.get(&coord).map_or(B::ABSENT, |brick| brick.at(index)) == value {
            return;
        }
        self.note(coord);
        self.map.entry(coord).or_insert_with(|| B::tile(B::ABSENT)).open()[index] = value;
    }

    /// Lift the brick at `coord` out, to be written and put back by
    /// [`KeptBricks::put_back`]. A tile is left in its place and not a gap:
    /// thousands of removals a stroke leave enough deletion markers in the
    /// table to cost 20 percent of it, measured on the field's.
    pub(crate) fn lift(&mut self, coord: BrickCoord) -> Option<B> {
        let held = self.map.get_mut(&coord)?;
        Some(std::mem::replace(held, B::tile(B::ABSENT)))
    }

    /// Put back a brick that was lifted out, and whether it changed.
    pub(crate) fn put_back(&mut self, coord: BrickCoord, brick: B, changed: bool) {
        if changed {
            self.note(coord);
        }
        self.map.insert(coord, brick);
    }

    /// Fold each brick that holds one value into a tile, drop those that hold
    /// what a brick that is not there reads as, and add up what was written.
    /// No voxel reads back anything else, and only what was put or written
    /// since the last fold is looked at.
    #[debug_ensures(self.is_as_counted_afresh(), "what is kept is what a fresh count finds")]
    #[debug_ensures(
        self.map.values().all(|brick| {
            brick.one_value().is_none_or(|value| {
                value != B::ABSENT && matches!(brick.held(), Held::Uniform(_))
            })
        }),
        "nothing is left to fold"
    )]
    pub(crate) fn fold(&mut self) {
        for coord in std::mem::take(&mut self.unfolded) {
            let Some(brick) = self.map.get_mut(&coord) else {
                continue;
            };
            match brick.one_value() {
                Some(value) if value == B::ABSENT => drop(self.map.remove(&coord)),
                Some(value) => *brick = B::tile(value),
                None => {}
            }
        }
        // What a fold did not write adds up to what it did: a brick comes to
        // the same whichever way it is stored.
        let added_up = self.added_up();
        self.unsummed.clear();
        for (coord, sum) in added_up.into_iter().filter(|(_, sum)| *sum > 0) {
            self.sums.insert(coord, sum);
            self.sum += sum;
        }
    }

    /// Every brick moved by whole bricks, its voxels shared and what is kept
    /// of it gone with it, so that a copy of a body reads no voxel.
    pub(crate) fn translated(&self, by_bricks: IVec3) -> Self {
        let moved = |at: &BrickCoord| BrickCoord(at.0 + by_bricks);
        KeptBricks {
            map: crate::rebuild::sides::translated(&self.map, by_bricks),
            unfolded: self.unfolded.iter().map(moved).collect(),
            unsummed: self.unsummed.iter().map(moved).collect(),
            sums: self.sums.iter().map(|(at, sum)| (moved(at), *sum)).collect(),
            sum: self.sum,
        }
    }

    /// How many bricks are read each time the grid is added up.
    #[cfg(test)]
    pub(crate) fn waiting_to_add_up(&self) -> usize {
        self.unsummed.len()
    }

    /// How many bricks the next fold looks at.
    #[cfg(test)]
    pub(crate) fn waiting_to_fold(&self) -> usize {
        self.unfolded.len()
    }

    /// Whether what is kept is what reading every voxel finds: the sums, and
    /// that no brick a fold would change is missing from those it looks at.
    /// For the contracts and the tests, which are its only readers.
    #[cfg_attr(not(any(test, debug_assertions)), allow(dead_code))]
    pub(crate) fn is_as_counted_afresh(&self) -> bool {
        let folds = |brick: &B| {
            brick
                .one_value()
                .is_some_and(|value| value == B::ABSENT || matches!(brick.held(), Held::Dense(_)))
        };
        self.sum == self.sums.values().sum::<u64>()
            && self.sums.keys().all(|at| self.map.contains_key(at) && !self.unsummed.contains(at))
            && self.map.iter().all(|(at, brick)| {
                let summed = self.sums.get(at).copied().unwrap_or(0);
                (self.unsummed.contains(at) || summed == brick.sum())
                    && (!folds(brick) || self.unfolded.contains(at))
            })
    }
}
