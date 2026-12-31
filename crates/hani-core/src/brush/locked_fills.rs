// SPDX-License-Identifier: AGPL-3.0-only

//! What a Move knows of the copies it locked: which bricks and which blocks
//! of them held one value, so that an event passes over what it cannot change.

use glam::IVec3;
use rayon::prelude::*;

use crate::brick::{BRICK_DIM, BRICK_VOXELS, BrickCoord};
use crate::paint::field::bricks_between;
use crate::volume::{Bits, Held};

/// Voxels along a side of a block, and blocks along a side of a brick.
pub(super) const BLOCK: usize = 4;
pub(super) const BLOCKS: usize = BRICK_DIM / BLOCK;

/// What each block of a brick held everywhere, if one value, X fastest.
type Blocks<V> = [Option<V>; BLOCKS * BLOCKS * BLOCKS];

/// Each line of a block of a dense brick.
#[inline]
fn lines_of<V>(voxels: &[V; BRICK_VOXELS], block: IVec3) -> impl Iterator<Item = &[V; BLOCK]> {
    let at = block.as_usizevec3() * BLOCK;
    (0..BLOCK * BLOCK).map(move |line| {
        let row = at.y + line % BLOCK + (at.z + line / BLOCK) * BRICK_DIM;
        let from = at.x + row * BRICK_DIM;
        voxels[from..from + BLOCK].first_chunk().expect("a block is that wide")
    })
}

fn blocks_of<V: Copy + PartialEq>(voxels: &[V; BRICK_VOXELS], read: impl Fn(V) -> V) -> Blocks<V> {
    let side = BLOCKS as i32;
    std::array::from_fn(|index| {
        let index = index as i32;
        let block = IVec3::new(index % side, index / side % side, index / (side * side));
        let first = voxels[block.as_usizevec3().dot(glam::USizeVec3::new(
            BLOCK,
            BLOCK * BRICK_DIM,
            BLOCK * BRICK_DIM * BRICK_DIM,
        ))];
        lines_of(voxels, block).all(|line| *line == [first; BLOCK]).then(|| read(first))
    })
}

/// Which bricks of one locked copy hold a single value everywhere: of the
/// field, of the mask (its resolved protection) or of a layer of the paint.
///
/// The warp resamples from the copy, so what a voxel ends up holding is decided
/// by the copy and not by the volume being written. Answering "was everything
/// this brick could pull from already the same value" needs the copy classified
/// the way [`crate::Volume::edit_voxels_where`] classifies the volume, and it is
/// classified once per lock rather than once per pointer event.
///
/// And of a brick that held more than one, which of its blocks did not. The
/// surface's band is six voxels of a brick's thirty-two, so in the bricks an
/// event has to visit most voxels came from one end of the band and still
/// hold it ([`LockedFills::leave_blocks`]). That was 26 of every 27 voxels of
/// the field a Move visited (issue 503).
#[derive(Debug)]
pub(super) struct LockedFills<V> {
    /// Inclusive voxel box the copy stores, taken from it rather than
    /// reconstructed, because a read outside it is answered otherwise.
    lo: IVec3,
    hi: IVec3,
    /// What a read outside that box is answered with, or `None` where it is
    /// answered by the box's own rim.
    outside: Option<V>,
    /// Minimum brick of the grid, and its extent in bricks.
    min: IVec3,
    size: IVec3,
    /// `Some(v)` when every voxel of that brick held `v` at the lock, laid out
    /// with X fastest from `min`.
    fills: Vec<Option<V>>,
    /// For each brick that held more than one, laid out alike, where its
    /// blocks are in `blocks`.
    finer: Vec<u32>,
    blocks: Vec<Blocks<V>>,
}

impl<V> Default for LockedFills<V> {
    fn default() -> Self {
        Self {
            lo: IVec3::ZERO,
            hi: IVec3::ZERO,
            outside: None,
            min: IVec3::ZERO,
            size: IVec3::ZERO,
            fills: Vec::new(),
            finer: Vec::new(),
            blocks: Vec::new(),
        }
    }
}

impl<V: Copy + PartialEq + Send + Sync + 'static> LockedFills<V> {
    /// Classify every brick the copy covers, the inclusive voxel box it
    /// stores being `bounds`, and `outside` what it answers for a voxel out of
    /// that box if not its rim. `held` is what a brick stores and `read` what a
    /// voxel that stores a value reads as. Reuses the last lock's storage.
    pub(super) fn build<'a>(
        &mut self,
        (lo, hi): (IVec3, IVec3),
        outside: Option<V>,
        held: impl Fn(BrickCoord) -> Held<'a, V>,
        read: impl Fn(V) -> V + Sync,
    ) {
        self.lo = lo;
        self.hi = hi;
        self.outside = outside;
        self.min = BrickCoord::containing(lo).0;
        self.size = BrickCoord::containing(hi).0 - self.min + IVec3::ONE;

        self.fills.clear();
        self.fills.reserve(self.size.as_i64vec3().element_product().max(0) as usize);
        self.finer.clear();
        let mut dense = Vec::new();
        for z in 0..self.size.z {
            for y in 0..self.size.y {
                for x in 0..self.size.x {
                    let coord = BrickCoord(self.min + IVec3::new(x, y, z));
                    self.finer.push(dense.len() as u32);
                    self.fills.push(match held(coord) {
                        Held::Uniform(value) => Some(read(value)),
                        Held::Dense(voxels) => {
                            dense.push(voxels);
                            None
                        }
                    });
                }
            }
        }
        dense.par_iter().map(|voxels| blocks_of(voxels, &read)).collect_into_vec(&mut self.blocks);
    }

    /// Set a bit in `lines` for each voxel of the brick at `coord` that an
    /// event would hand back what it holds, `held` being that and `stored`
    /// what a voxel that reads as a value stores.
    ///
    /// `from` says of a block's inclusive voxel box which box its voxels come
    /// from, or `None` where the event writes none of it. A block that comes
    /// from one value will hold it, so it is left where it holds it now. Now
    /// and not at the lock, as in [`super::move_stroke`]'s verdict: an
    /// earlier event may have brought something in, which this one has to
    /// take out.
    pub(super) fn leave_blocks(
        &self,
        coord: BrickCoord,
        held: Held<'_, V>,
        stored: impl Fn(V) -> V,
        lines: &mut Bits,
        from: impl Fn(IVec3, IVec3) -> Option<(IVec3, IVec3)>,
    ) {
        let origin = coord.origin();
        let across = (1_u32 << BLOCK) - 1;
        for (z, y, x) in (0..BLOCKS as i32).flat_map(|z| {
            (0..BLOCKS as i32).flat_map(move |y| (0..BLOCKS as i32).map(move |x| (z, y, x)))
        }) {
            let block = IVec3::new(x, y, z);
            let lo = origin + block * BLOCK as i32;
            let left = match from(lo, lo + IVec3::splat(BLOCK as i32 - 1)) {
                None => true,
                Some((from_lo, from_hi)) => {
                    self.one_value(from_lo, from_hi).is_some_and(|value| match held {
                        Held::Uniform(now) => now == stored(value),
                        Held::Dense(voxels) => {
                            let line = [stored(value); BLOCK];
                            lines_of(voxels, block).all(|now| *now == line)
                        }
                    })
                }
            };
            if left {
                let at = block.as_usizevec3() * BLOCK;
                for line in 0..BLOCK * BLOCK {
                    let row = at.y + line % BLOCK + (at.z + line / BLOCK) * BRICK_DIM;
                    lines[row] |= across << at.x;
                }
            }
        }
    }

    /// The one value that every voxel of the inclusive box `lo..=hi` read as
    /// at the lock, if the blocks it touches show that it was one.
    pub(super) fn one_value(&self, lo: IVec3, hi: IVec3) -> Option<V> {
        let past = lo.cmplt(self.lo).any() || hi.cmpgt(self.hi).any();
        let (lo, hi) = (lo.clamp(self.lo, self.hi), hi.clamp(self.lo, self.hi));
        let side = IVec3::splat(BLOCK as i32);
        // From the grid's low corner, which is a brick's and so a block's.
        let base = self.min * BRICK_DIM as i32;
        let (from, to) = ((lo - base) / side, (hi - base) / side);
        let mut one = if past { self.outside } else { None };
        for z in from.z..=to.z {
            for y in from.y..=to.y {
                for x in from.x..=to.x {
                    let value = self.block(IVec3::new(x, y, z))?;
                    if *one.get_or_insert(value) != value {
                        return None;
                    }
                }
            }
        }
        one
    }

    /// What a block held everywhere, if one value, counted from the grid's
    /// low corner.
    #[inline]
    fn block(&self, block: IVec3) -> Option<V> {
        let shift = BLOCKS.trailing_zeros();
        let brick = block >> shift;
        let index = brick.x + brick.y * self.size.x + brick.z * self.size.x * self.size.y;
        self.fills[index as usize].or_else(|| {
            let local = (block - (brick << shift)).as_usizevec3();
            let blocks = &self.blocks[self.finer[index as usize] as usize];
            blocks[local.x + local.y * BLOCKS + local.z * BLOCKS * BLOCKS]
        })
    }

    /// What the brick at `coord` held everywhere at the lock, if one value.
    /// `None` for a brick the copy does not cover.
    pub(super) fn at(&self, coord: BrickCoord) -> Option<V> {
        let brick = coord.0 - self.min;
        if brick.cmplt(IVec3::ZERO).any() || brick.cmpge(self.size).any() {
            return None;
        }
        let index = brick.x + brick.y * self.size.x + brick.z * self.size.x * self.size.y;
        self.fills[index as usize]
    }

    /// Whether every brick the inclusive voxel box touches, of those the copy
    /// covers, held the same one value.
    pub(super) fn one_value_in(&self, lo: IVec3, hi: IVec3) -> bool {
        let brick_at = |voxel: IVec3| BrickCoord::containing(voxel.clamp(self.lo, self.hi));
        let (from, to) = (brick_at(lo), brick_at(hi));
        let first = self.at(from);
        first.is_some() && bricks_between(from.0, to.0).all(|coord| self.at(coord) == first)
    }

    /// Which part of an inclusive voxel range could read something other than
    /// `value` out of the copy, given that the warp displaces a voxel by
    /// somewhere in the voxel box `back_min..=back_max`.
    ///
    /// `None` when everything the range can reach held `value`, so it is
    /// untouchable. Otherwise a bounding box of the part that is not, which is
    /// exact whenever the differing bricks all lie on one side -- the usual
    /// case, because what makes one differ is the surface passing through it.
    ///
    /// [`crate::Volume::edit_voxels_where`] answers the same question for the brushes
    /// that read the volume they write. This is the version for a warp, and it
    /// differs in the two ways that matter: the grid is the locked copy rather
    /// than the volume, and the reach is a box offset along the drag rather
    /// than a couple of voxels in every direction.
    pub(super) fn reachable_from_elsewhere(
        &self,
        lo: IVec3,
        hi: IVec3,
        back_min: IVec3,
        back_max: IVec3,
        value: V,
    ) -> Option<(IVec3, IVec3)> {
        let read_lo = lo - back_max;
        let read_hi = hi - back_min;
        // A read past the stored box is answered by its rim, or by one value.
        // The rim is what the clamped range takes in; the value is asked for
        // by itself.
        let past = read_lo.cmplt(self.lo).any() || read_hi.cmpgt(self.hi).any();
        if past && self.outside.is_some_and(|outside| outside != value) {
            return Some((lo, hi));
        }
        let read_lo = read_lo.clamp(self.lo, self.hi);
        let read_hi = read_hi.clamp(self.lo, self.hi);

        let dim = BRICK_DIM as i32;
        let b_min = BrickCoord::containing(read_lo).0;
        let b_max = BrickCoord::containing(read_hi).0;
        let mut bad_lo = IVec3::MAX;
        let mut bad_hi = IVec3::MIN;
        for bz in b_min.z..=b_max.z {
            for by in b_min.y..=b_max.y {
                for bx in b_min.x..=b_max.x {
                    if self.at(BrickCoord::new(bx, by, bz)) == Some(value) {
                        continue;
                    }
                    // The part of that brick the range actually reads.
                    let origin = IVec3::new(bx, by, bz) * dim;
                    bad_lo = bad_lo.min(origin.max(read_lo));
                    bad_hi = bad_hi.max((origin + IVec3::splat(dim - 1)).min(read_hi));
                }
            }
        }
        if bad_lo.cmpgt(bad_hi).any() {
            return None;
        }
        // Which voxels read the rim from beyond it is not worth working out:
        // it only arises at the outer edge of the box, so all of them are
        // resolved.
        if past {
            return Some((lo, hi));
        }

        // A voxel reads from itself minus the displacement, so the ones that
        // could have read the differing material are that material shifted
        // forward by the same box.
        let touched_lo = (bad_lo + back_min).max(lo);
        let touched_hi = (bad_hi + back_max).min(hi);
        touched_lo.cmple(touched_hi).all().then_some((touched_lo, touched_hi))
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    const SIDE: i32 = BRICK_DIM as i32;

    /// Two bricks along X, the second dense, with what a read past them gets.
    fn fills(voxels: &[u8; BRICK_VOXELS], outside: Option<u8>) -> LockedFills<u8> {
        let mut fills = LockedFills::default();
        let bounds = (IVec3::ZERO, IVec3::new(2 * SIDE - 1, SIDE - 1, SIDE - 1));
        let held = |coord: BrickCoord| match coord.0.x {
            0 => Held::Uniform(7),
            _ => Held::Dense(voxels),
        };
        fills.build(bounds, outside, held, |byte| byte);
        fills
    }

    proptest! {
        /// A box is said to be one value only where every voxel of it is that,
        /// a voxel past the copy among them; and it is said of a box of whole
        /// blocks wherever it is so.
        #[test]
        fn a_box_of_one_value_is_one(
            odd in prop::collection::vec((0..SIDE, 0..SIDE, 0..SIDE), 0..4),
            lo in prop::array::uniform3(-3..SIDE + 3),
            size in prop::array::uniform3(0..12),
            past in prop_oneof![Just(None), Just(Some(7)), Just(Some(1))],
        ) {
            let mut voxels = Box::new([7; BRICK_VOXELS]);
            for (x, y, z) in odd {
                voxels[crate::brick::brick_index(x as usize, y as usize, z as usize)] = 1;
            }
            let fills = fills(&voxels, past);
            let read = |at: IVec3| {
                let (low, high) = (IVec3::ZERO, IVec3::new(2 * SIDE - 1, SIDE - 1, SIDE - 1));
                let held = at.clamp(low, high);
                match past {
                    Some(outside) if held != at => outside,
                    _ if held.x < SIDE => 7,
                    _ => Held::Dense(&voxels).at(held - IVec3::X * SIDE),
                }
            };
            let every = |lo: IVec3, hi: IVec3, value: u8| {
                (lo.z..=hi.z).all(|z| (lo.y..=hi.y).all(|y| {
                    (lo.x..=hi.x).all(|x| read(IVec3::new(x, y, z)) == value)
                }))
            };
            let lo = IVec3::from_array(lo) + IVec3::X * (SIDE / 2);
            let hi = lo + IVec3::from_array(size);
            if let Some(value) = fills.one_value(lo, hi) {
                prop_assert!(every(lo, hi, value), "{lo} to {hi} is not all {value}");
            }
            let block = lo.clamp(IVec3::X * SIDE, IVec3::splat(SIDE - 1) + IVec3::X * SIDE)
                & !(BLOCK as i32 - 1);
            let (lo, hi) = (block, block + IVec3::splat(BLOCK as i32 - 1));
            for value in [1, 7] {
                prop_assert_eq!(fills.one_value(lo, hi) == Some(value), every(lo, hi, value));
            }
        }
    }
}
