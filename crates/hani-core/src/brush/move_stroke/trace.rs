// SPDX-License-Identifier: AGPL-3.0-only

//! Which voxels a lay of Move writes, and where each of them comes from.
//!
//! Worked out once a lay for the field, the mask and every layer of the paint
//! together: they all come from the same place, and finding it is most of what
//! a voxel costs. [`Survey`] goes over the bricks that the steps to be laid
//! reach, cube by cube down to a block of four voxels a side, and leaves out
//! of each grid what it can show would come back as it is:
//!
//! - What none of those steps reaches.
//! - What the mask held whole.
//! - What comes from a part of the lock that held one value, and holds that
//!   value now. *Now*, because a longer drag before this one may have brought
//!   something in, which has to be taken out again.

use glam::{IVec3, Vec3};
use rayon::prelude::*;
use rustc_hash::FxHashMap;

use super::super::Skipping;
use super::course::Course;
use super::store::{BLOCK, BLOCKS_A_BRICK, Store, block_index, cells};
use crate::brick::{BRICK_DIM, BrickCoord, brick_index};
use crate::mask::UNMASKED;
use crate::paint::field::{PaintField, bricks_between};
use crate::paint::layers::MAX_LAYERS;
use crate::volume::side_write::GridBrick;
use crate::volume::{Bits, Held, Volume};

/// Voxels in a block.
const BLOCK_VOXELS: usize = (BLOCK * BLOCK * BLOCK) as usize;

/// How far apart the places are, in voxels, between which the share that the
/// mask left is taken to go in a straight line.
const CLOSE: f32 = 0.5;

/// Which of a body's grids: the field, the mask, and then each layer of the
/// paint that the lock keeps, in its order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Which(usize);

impl Which {
    pub const FIELD: Which = Which(0);
    pub const MASK: Which = Which(1);

    pub const fn layer(index: usize) -> Which {
        Which(2 + index)
    }
}

/// Some of a body's grids, a bit each.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Grids(u64);

const _: () = assert!(MAX_LAYERS + 2 <= u64::BITS as usize);

impl Grids {
    /// All that the lock keeps.
    pub fn kept(store: &Store) -> Self {
        let mask = if store.is_masked() { 1 << Which::MASK.0 } else { 0 };
        Grids(1 << Which::FIELD.0 | mask | Self::layers(store).0)
    }

    /// Its layers of paint alone.
    pub fn layers(store: &Store) -> Self {
        let layers = store.paint.as_ref().map_or(0, |paint| paint.layers.len());
        Grids(((1 << layers) - 1) << Which::layer(0).0)
    }

    fn each(self) -> impl Iterator<Item = Which> {
        (0..u64::BITS as usize).filter(move |&which| self.0 >> which & 1 != 0).map(Which)
    }
}

/// Where what is at a voxel was at the lock.
#[derive(Debug, Clone, Copy)]
pub(super) struct Source {
    pub at: Vec3,
    /// The share of every step that the mask left it.
    pub free: f32,
}

/// The way from the lock, and the body as it was there.
#[derive(Clone, Copy)]
pub(super) struct Past<'a> {
    pub course: &'a Course,
    pub kept: &'a Store,
}

impl Past<'_> {
    /// Where what is at `at` now was at the lock. `None` where no step from
    /// `until` on reaches it, and where the mask held it.
    pub fn of(&self, at: Vec3, until: usize) -> Option<Source> {
        self.of_free(at, until, None)
    }

    /// [`Past::of`], for a caller that may know the share that the mask left.
    #[inline]
    fn of_free(&self, at: Vec3, until: usize, free: Option<f32>) -> Option<Source> {
        let from = self.course.reached(at, until)?;
        let free = free.unwrap_or_else(|| self.free(at, from));
        (free > 0.0).then(|| Source { at: self.course.back(at, free, from), free })
    }

    /// The share that the mask left what is at `at` after step `from`.
    ///
    /// The mask goes with the material, so it is the share where that came
    /// from, which hangs on the share: the `f` for which what lies `f` of the
    /// way back was left just `f`. The least there is, since what the mask
    /// held more stood where it was when what it held less ran up against it.
    ///
    /// Found by halving, from nothing up. A half is passed over where all of
    /// the mask on its stretch of the way left more than it goes to, which is
    /// most of them.
    fn free(&self, at: Vec3, from: usize) -> f32 {
        let own = self.kept.free(at);
        if own <= 0.0 || !self.kept.is_masked() {
            return own;
        }
        let place = |share| {
            let at = self.course.back(at, share, from);
            (share, at, self.kept.free(at))
        };
        let mut here = (0.0, at, own);
        // The ends still to come, the nearest last. Halving goes no deeper
        // than the bits of a share.
        let mut ends = [(0.0, Vec3::ZERO, 0.0); 24];
        ends[0] = place(1.0);
        let mut left = 1;
        while left > 0 {
            let there = ends[left - 1];
            // Never the whole way at once: a drag there and back has both its
            // ends in one place.
            if there.0 - here.0 <= 0.25 {
                let (least, most) = self.kept.free_in(here.1.min(there.1), here.1.max(there.1));
                if least >= there.0 {
                    here = there;
                    left -= 1;
                    continue;
                }
                if least == most {
                    return least.max(here.0);
                }
                if here.1.distance_squared(there.1) <= CLOSE * CLOSE || left == ends.len() {
                    let (over, under) = (here.2 - here.0, there.0 - there.2);
                    if under < 0.0 {
                        here = there;
                        left -= 1;
                        continue;
                    }
                    if here.2 == there.2 {
                        return here.2;
                    }
                    let along = if over > 0.0 { over / (over + under) } else { 0.0 };
                    return here.0 + (there.0 - here.0) * along;
                }
            }
            ends[left] = place(0.5 * (here.0 + there.0));
            left += 1;
        }
        here.0
    }
}

/// What a lay writes of one brick, and from where.
#[derive(Debug)]
pub(super) struct Traced {
    /// Which copy of the brush writes it: the first of those that reach it.
    pub owner: usize,
    /// Of each grid, the blocks that are written, a bit each.
    written: Vec<[u64; BLOCKS_A_BRICK / 64]>,
    /// Of each block, where in `sources` its voxels are.
    index: Box<[u16; BLOCKS_A_BRICK]>,
    /// Of each voxel of a block that is written for any grid, where it comes
    /// from; `None` for one that is left as it is.
    sources: Vec<[Option<Vec3>; BLOCK_VOXELS]>,
}

/// Which of `sources` a block has that is written for no grid.
const NONE: u16 = u16::MAX;

impl Traced {
    /// Whether anything of a grid is written.
    pub fn writes(&self, which: Which) -> bool {
        self.written.get(which.0).is_some_and(|blocks| blocks.iter().any(|&bits| bits != 0))
    }

    /// Set the bit of each voxel that is not written of a grid, for a door
    /// that asks (`Volume::edit_voxels_leaving`).
    pub fn leave(&self, which: Which, lines: &mut Bits) {
        let blocks = &self.written[which.0];
        for (line, bits) in lines.iter_mut().enumerate() {
            let (y, z) = (line % BRICK_DIM, line / BRICK_DIM);
            for x in (0..BRICK_DIM as i32).step_by(BLOCK as usize) {
                let block = block_index(IVec3::new(x, y as i32, z as i32));
                if blocks[block / 64] >> (block % 64) & 1 == 0 {
                    *bits |= ((1 << BLOCK) - 1) << x;
                }
            }
        }
    }

    /// Where what is at `voxel` now was at the lock, or `None` for one that
    /// is left as it is.
    #[inline]
    pub fn source(&self, voxel: IVec3) -> Option<Vec3> {
        let sources = self.sources.get(self.index[block_index(voxel)] as usize)?;
        let at = voxel & (BLOCK - 1);
        sources[(at.x + (at.y + at.z * BLOCK) * BLOCK) as usize]
    }
}

/// What a lay writes, found.
#[derive(Debug, Default)]
pub(super) struct Found {
    bricks: FxHashMap<BrickCoord, Traced>,
}

impl Found {
    /// The brick at `coord` if copy `owner` writes any of it.
    pub fn of(&self, owner: usize, coord: BrickCoord) -> Option<&Traced> {
        self.bricks.get(&coord).filter(|brick| brick.owner == owner)
    }

    /// See [`Traced::source`].
    #[inline]
    pub fn source(&self, voxel: IVec3) -> Option<Vec3> {
        self.bricks.get(&BrickCoord::containing(voxel))?.source(voxel)
    }

    pub fn coords(&self) -> impl Iterator<Item = BrickCoord> {
        self.bricks.keys().copied()
    }
}

/// What is asked of the bricks that some steps reach.
pub(super) struct Survey<'a> {
    pub past: Past<'a>,
    pub volume: &'a Volume,
    pub layers: Vec<&'a PaintField>,
    /// The first of the steps to be laid.
    pub until: usize,
    pub grids: Grids,
    pub skipping: Skipping,
    /// How much further than what a voxel comes from has to hold one value.
    pub margin: i32,
}

impl Survey<'_> {
    /// Go over the bricks of `boxes`, one for each copy of the brush.
    pub fn find(&self, boxes: &[(IVec3, IVec3)]) -> Found {
        let mut owners: FxHashMap<BrickCoord, usize> = FxHashMap::default();
        for (owner, (lo, hi)) in boxes.iter().enumerate() {
            let all = bricks_between(BrickCoord::containing(*lo).0, BrickCoord::containing(*hi).0);
            all.for_each(|coord| {
                owners.entry(coord).or_insert(owner);
            });
        }
        let bricks = owners.into_par_iter().filter_map(|(coord, owner)| {
            let mut out = Traced {
                owner,
                written: vec![[0; _]; 1 + self.grids.each().last()?.0],
                index: Box::new([NONE; _]),
                sources: Vec::new(),
            };
            self.cube(coord.origin(), BRICK_DIM as i32, self.grids, &mut out);
            (!out.sources.is_empty()).then_some((coord, out))
        });
        Found { bricks: bricks.collect() }
    }

    /// Find what is written of the cube of `side` voxels from `lo`, of those
    /// grids that a larger cube round it did not leave out.
    fn cube(&self, lo: IVec3, side: i32, mut open: Grids, out: &mut Traced) {
        let mut free = None;
        if self.skipping == Skipping::On {
            let Some((from, share)) = self.comes_from(lo, side) else {
                return;
            };
            open.0 = open
                .each()
                .filter(|&which| !self.holds_what_comes(which, from, lo, side))
                .fold(0, |open, which| open | 1 << which.0);
            if open.0 == 0 {
                return;
            }
            free = (share.0 == share.1).then_some(share.0);
        }
        if side > BLOCK {
            let half = side / 2;
            for index in 0..8 {
                let at = IVec3::new(index & 1, index >> 1 & 1, index >> 2);
                self.cube(lo + at * half, half, open, out);
            }
            return;
        }
        let mut sources = [None; BLOCK_VOXELS];
        let mut any = false;
        for (index, source) in sources.iter_mut().enumerate() {
            let index = index as i32;
            let voxel = lo + IVec3::new(index % 4, index / 4 % 4, index / 16);
            let at = voxel.as_vec3();
            *source = self.past.of_free(at, self.until, free).map(|source| source.at);
            #[cfg(test)]
            super::probe::add(if free.is_some() { 4 } else { 5 }, 1);
            if self.skipping == Skipping::Off {
                // From where it is, which is what the lock has of it.
                *source = source.or(Some(at));
            }
            any |= source.is_some();
        }
        if any {
            let block = block_index(lo);
            out.index[block] = out.sources.len() as u16;
            out.sources.push(sources);
            for which in open.each() {
                out.written[which.0][block / 64] |= 1 << (block % 64);
            }
        }
    }

    /// A box that holds where every voxel of a cube comes from, and between
    /// what shares the mask left them. `None` for a cube that is left whole.
    fn comes_from(&self, lo: IVec3, side: i32) -> Option<((Vec3, Vec3), (f32, f32))> {
        let Past { course, kept } = self.past;
        let cube = (lo.as_vec3(), (lo + side - 1).as_vec3());
        if !kept.is_masked() {
            return Some((course.back_from(cube, (1.0, 1.0), self.until)?, (1.0, 1.0)));
        }
        // How far back they come from hangs on what the mask left them, and
        // that on where they come from: each says a little more of the other.
        let mut free = (0.0, 1.0);
        let mut from = course.back_from(cube, free, self.until)?;
        for _ in 0..3 {
            let share = kept.free_in(from.0, from.1);
            if share.1 <= 0.0 {
                return None;
            }
            if share == free {
                break;
            }
            free = share;
            from = course.back_from(cube, free, self.until)?;
        }
        Some((from, free))
    }

    /// Whether a cube holds now the one value that a grid held all over the
    /// box it comes from.
    fn holds_what_comes(&self, which: Which, from: (Vec3, Vec3), lo: IVec3, side: i32) -> bool {
        let (from_lo, from_hi) = cells(from.0 - self.margin as f32, from.1 + self.margin as f32);
        let coord = BrickCoord::containing(lo);
        let kept = self.past.kept;
        let at = lo - coord.origin();
        match which {
            Which::FIELD => kept
                .field
                .one_value(from_lo, from_hi)
                .is_some_and(|value| all_hold(Held::of(self.volume.brick(coord)), at, side, value)),
            Which::MASK => kept.one_byte(from_lo, from_hi).is_some_and(|value| {
                let brick = self.volume.mask().brick(coord);
                let held = brick.map_or(Held::Uniform(UNMASKED), GridBrick::held);
                all_hold(held, at, side, value)
            }),
            Which(layer) => kept.paint.as_ref().is_some_and(|paint| {
                let (index, layer) = &paint.layers[layer - 2];
                let stray = paint.stray();
                layer
                    .one_value(from_lo - stray, from_hi + stray)
                    .is_some_and(|value| all_hold(self.layers[*index].held(coord), at, side, value))
            }),
        }
    }
}

/// Whether every voxel of a cube of a brick holds `value`.
fn all_hold<V: Copy + PartialEq>(held: Held<'_, V>, lo: IVec3, side: i32, value: V) -> bool {
    match held {
        Held::Uniform(held) => held == value,
        Held::Dense(data) => (0..side * side).all(|row| {
            let at = lo + IVec3::new(0, row % side, row / side);
            let from = brick_index(at.x as usize, at.y as usize, at.z as usize);
            data[from..from + side as usize].iter().all(|held| *held == value)
        }),
    }
}
