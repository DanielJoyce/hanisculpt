// SPDX-License-Identifier: AGPL-3.0-only

//! The grids beside the field, the mask and each layer of the paint, made
//! anew where a body goes (issue 667): what [`super`] is to the field.
//!
//! Every maker is one operation with a different map in the middle. The
//! bricks of the new lattice that the old ones reach are found, and each
//! voxel of them takes the one old voxel nearest to where it came from. None
//! blends: protection and paint are what somebody put there, and a blend
//! would soften an edge at every pass.
//!
//! What is stored is always the least that says it: nothing for a brick that
//! holds what an absent one reads as, a tile for one value, and an array for
//! more than one.

use glam::{IVec3, Vec3};
use rayon::prelude::*;
use rustc_hash::{FxHashMap, FxHashSet};

use super::{MAX_GATHERED_SAMPLES, Placed, blocks};
use crate::brick::{BRICK_DIM, BRICK_VOXELS, BrickCoord, brick_index, gather_pad};
use crate::orientation::AxisRotation;
use crate::paint::field::bricks_between;
use crate::progress::{Shared, Steps};
use crate::region::{FieldRegion, nearest, nearest_voxel};
use crate::shell::voxel_of;
use crate::similarity::Similarity;
use crate::tally;
use crate::transform::{Moved, forward_bounds};
use crate::volume::Held;
use crate::volume::side_write::SideBrick;

type Bricks<B> = FxHashMap<BrickCoord, B>;

/// What the brick at `coord` holds, one that is not there among them.
#[inline]
fn look<B: SideBrick>(old: &Bricks<B>, coord: BrickCoord) -> Held<'_, B::Value> {
    old.get(&coord).map_or(Held::Uniform(B::ABSENT), B::held)
}

/// Every brick moved by whole bricks, which moves no voxel within one.
pub(crate) fn translated<B: SideBrick>(old: &Bricks<B>, by_bricks: IVec3) -> Bricks<B> {
    old.iter().map(|(coord, brick)| (BrickCoord(coord.0 + by_bricks), brick.clone())).collect()
}

/// Turned by quarter turns, which take the lattice onto itself: a brick turns
/// into a brick and a tile stays one.
pub(crate) fn turned<B: SideBrick>(old: &Bricks<B>, rotation: AxisRotation) -> Bricks<B> {
    let map = rotation.axis_map();
    let last = BRICK_DIM - 1;
    old.par_iter()
        .map(|(coord, brick)| {
            let turned = match brick.held() {
                Held::Uniform(value) => B::tile(value),
                Held::Dense(data) => {
                    tally::visited(B::GRID, || data.len());
                    let mut turned = B::tile(B::ABSENT);
                    let out = turned.open();
                    for z in 0..BRICK_DIM {
                        for y in 0..BRICK_DIM {
                            for x in 0..BRICK_DIM {
                                let from = [x, y, z];
                                let mut to = [0usize; 3];
                                for (axis, (into, flipped)) in map.into_iter().enumerate() {
                                    to[into] = if flipped { last - from[axis] } else { from[axis] };
                                }
                                out[brick_index(to[0], to[1], to[2])] = data[brick_index(x, y, z)];
                            }
                        }
                    }
                    turned
                }
            };
            (BrickCoord(rotation.apply_voxel(coord.0)), turned)
        })
        .collect()
}

/// Moved by whole voxels. Each new voxel is one old one, so nothing is lost.
pub(crate) fn shifted<B: SideBrick>(old: &Bricks<B>, by_voxels: IVec3) -> Bricks<B> {
    let dim = IVec3::splat(BRICK_DIM as i32);
    if by_voxels.rem_euclid(dim) == IVec3::ZERO {
        return translated(old, by_voxels / dim);
    }
    let wanted = reached(old, |lo, hi| (lo + by_voxels, hi + by_voxels));
    gathered(old, &wanted, |coord| by_axes(old, coord, |axis, at| at - by_voxels[axis]), None)
}

/// On a lattice of another voxel, at the same places in the world. `told` as
/// in [`crate::Volume::rebuild_into`], and nothing is told of an empty grid.
pub(crate) fn resampled<B: SideBrick>(
    old: &Bricks<B>,
    from_voxel: f32,
    to_voxel: f32,
    told: Option<(&Steps, usize)>,
) -> Bricks<B> {
    let ratio = from_voxel / to_voxel;
    let inverse = to_voxel / from_voxel;
    // Half the ratio and not one voxel; see `gather_pad`, which names the
    // bytes a pad of one dropped past a 2x refinement.
    let pad = IVec3::splat(gather_pad(ratio));
    let wanted = reached(old, |lo, hi| {
        (
            (lo.as_vec3() * ratio).floor().as_ivec3() - pad,
            (hi.as_vec3() * ratio).ceil().as_ivec3() + pad,
        )
    });
    let from = |_, at: i32| nearest(at as f32 * inverse);
    gathered(old, &wanted, |coord| by_axes(old, coord, from), told)
}

/// Put through a similarity, onto the same lattice.
///
/// Where it goes is found by pushing each old brick's own box forward, and
/// not from the field's bounds: protection over empty space is real, since it
/// is what stops Draw growing material there, and a walk of the field would
/// not see it.
pub(crate) fn warped<B: SideBrick>(old: &Bricks<B>, by: Similarity, voxel_size: f32) -> Bricks<B> {
    let pad = IVec3::splat(gather_pad(by.scale.max_element()));
    let wanted = reached(old, |lo, hi| {
        let (low, high) = forward_bounds(by, lo.as_vec3() * voxel_size, hi.as_vec3() * voxel_size);
        ((low / voxel_size).floor().as_ivec3() - pad, (high / voxel_size).ceil().as_ivec3() + pad)
    });
    let moved = Moved { by, voxel_size };
    gathered(old, &wanted, |coord| by_halves(old, coord, &moved), None)
}

/// Through any map onto the same lattice: each voxel of the `wanted` bricks
/// takes the one `source_of` names. For a map that bends (`crate::deform`).
pub(crate) fn through<B: SideBrick>(
    old: &Bricks<B>,
    wanted: &[BrickCoord],
    source_of: impl Fn(IVec3) -> IVec3 + Sync,
) -> Bricks<B> {
    gathered(old, wanted, |coord| by_voxels(old, coord, &source_of), None)
}

/// The one value `old` holds everywhere from voxel `low` to `high`, or `None`
/// where it holds more than one, or may.
///
/// A box that with a voxel round it is no bigger than a brick is looked
/// through, and so answered to the voxel. Of a larger one only the tiles and
/// the bricks that are not there are asked, and an array in it is a `None`:
/// to look through all of that would cost what it is there to spare.
pub(crate) fn one_over<B: SideBrick>(old: &Bricks<B>, low: IVec3, high: IVec3) -> Option<B::Value> {
    let small = FieldRegion::samples(low, high).is_some_and(|count| count <= BRICK_VOXELS as i64);
    let mut found = None;
    for coord in bricks_between(BrickCoord::containing(low).0, BrickCoord::containing(high).0) {
        let value = match look(old, coord) {
            Held::Uniform(value) => value,
            Held::Dense(data) if small => {
                let origin = coord.origin();
                one_within(data, low.max(origin) - origin, high.min(coord.max_voxel()) - origin)?
            }
            Held::Dense(_) => return None,
        };
        if *found.get_or_insert(value) != value {
            return None;
        }
    }
    found
}

/// The one value of the voxels from `low` to `high` of an array, both local to
/// its brick.
fn one_within<T: Copy + PartialEq>(data: &[T; BRICK_VOXELS], low: IVec3, high: IVec3) -> Option<T> {
    let (low, high) = (low.as_usizevec3(), high.as_usizevec3());
    let first = data[brick_index(low.x, low.y, low.z)];
    for z in low.z..=high.z {
        for y in low.y..=high.y {
            let row = &data[brick_index(low.x, y, z)..=brick_index(high.x, y, z)];
            // Every voxel of the row, with no way out part of the way along:
            // that is what lets several be compared at once.
            if !row.iter().fold(true, |one, value| one & (*value == first)) {
                return None;
            }
        }
    }
    Some(first)
}

/// Every new brick that some old one reaches, `goes` being the box of new
/// voxels that an old brick's box comes to lie in.
fn reached<B>(old: &Bricks<B>, goes: impl Fn(IVec3, IVec3) -> (IVec3, IVec3)) -> Vec<BrickCoord> {
    let mut reached: FxHashSet<BrickCoord> = FxHashSet::default();
    for coord in old.keys() {
        let (low, high) = goes(coord.origin(), coord.max_voxel());
        reached
            .extend(bricks_between(BrickCoord::containing(low).0, BrickCoord::containing(high).0));
    }
    reached.into_iter().collect()
}

/// The `wanted` bricks, each worked out by `make`, across the cores.
fn gathered<B: SideBrick>(
    old: &Bricks<B>,
    wanted: &[BrickCoord],
    make: impl Fn(BrickCoord) -> Option<B> + Sync,
    told: Option<(&Steps, usize)>,
) -> Bricks<B> {
    if old.is_empty() {
        return Bricks::default();
    }
    let shared = told.map(|(steps, of)| Shared::new(steps, of, wanted.len()));
    let built: Vec<(BrickCoord, B)> = wanted
        .par_iter()
        // A stopped one goes through the rest with nothing done, and what it
        // has is thrown away by whoever asked.
        .filter(|_| shared.as_ref().is_none_or(Shared::goes_on))
        .map(|coord| make(*coord).map(|brick| (*coord, brick)))
        // One passed over is done as well.
        .inspect(|_| shared.iter().for_each(Shared::piece_done))
        .flatten()
        .collect();
    built.into_iter().collect()
}

/// A new brick of a map that keeps each axis to itself and in order, `from`
/// saying which old voxel a new one takes along an axis. So where a row's
/// voxels come from is worked out once for all the rows, and the voxels that
/// come from one old brick are copied out of it after one look at the map.
fn by_axes<B: SideBrick>(
    old: &Bricks<B>,
    coord: BrickCoord,
    from: impl Fn(usize, i32) -> i32,
) -> Option<B> {
    let origin = coord.origin();
    let cells: [[i32; BRICK_DIM]; 3] = std::array::from_fn(|axis| {
        std::array::from_fn(|step| from(axis, origin[axis] + step as i32))
    });
    let corner = |step: usize| IVec3::from_array(cells.map(|along| along[step]));
    if let Some(value) = one_over(old, corner(0), corner(BRICK_DIM - 1)) {
        return tile(value);
    }

    tally::visited(B::GRID, || BRICK_VOXELS);
    let mut brick = B::tile(B::ABSENT);
    let data = brick.open();
    let [across, up, deep] = &cells;
    let within = |cell: i32| cell as usize % BRICK_DIM;
    for (z, deep) in runs(deep) {
        for (y, up) in runs(up) {
            for (x, across) in runs(across) {
                let source = BrickCoord::containing(IVec3::new(across[0], up[0], deep[0]));
                let held = look(old, source);
                if matches!(held, Held::Uniform(value) if value == B::ABSENT) {
                    continue;
                }
                for (z, deep) in (z..).zip(deep) {
                    for (y, up) in (y..).zip(up) {
                        let start = brick_index(x, y, z);
                        let out = &mut data[start..start + across.len()];
                        match held {
                            Held::Uniform(value) => out.fill(value),
                            Held::Dense(from) => {
                                let row = &from.as_chunks::<BRICK_DIM>().0
                                    [within(*deep) * BRICK_DIM + within(*up)];
                                for (out, cell) in out.iter_mut().zip(across) {
                                    *out = row[within(*cell)];
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    settled(brick)
}

/// The old voxels along one axis, parted where they pass from one old brick
/// into the next, each part with the step it begins at.
fn runs(cells: &[i32; BRICK_DIM]) -> impl Iterator<Item = (usize, &[i32])> {
    let brick = |cell: &i32| cell.div_euclid(BRICK_DIM as i32);
    let mut start = 0;
    cells.chunk_by(move |a, b| brick(a) == brick(b)).map(move |run| {
        let at = start;
        start += run.len();
        (at, run)
    })
}

/// A new brick of a map that may turn: what of it comes from one value alone
/// is filled, a half of a half at a time ([`blocks`]), and the rest is read
/// voxel by voxel.
fn by_halves<B: SideBrick>(old: &Bricks<B>, coord: BrickCoord, moved: &Moved) -> Option<B> {
    let voxel_size = moved.voxel_size;
    let source_of = |voxel: IVec3| nearest_voxel(moved.from(voxel) / voxel_size);
    let (lo, hi) = (coord.origin(), coord.max_voxel());
    if !says_where(moved, lo, hi) {
        return by_voxels(old, coord, source_of);
    }
    let one = |lo: IVec3, hi: IVec3| {
        let (from, to) = moved.reads(lo, hi);
        one_over(old, from, to)
    };
    if let Some(value) = one(lo, hi) {
        return tile(value);
    }
    let mut brick = B::tile(B::ABSENT);
    let mut nearest = Nearest { old, kept: None };
    blocks(B::GRID, lo, brick.open(), &one, &mut |voxel| nearest.at(source_of(voxel)));
    settled(brick)
}

/// Whether the box a brick comes from says anything of its voxels, and is
/// worth asking about: not under a scale that is nought or no number, or below
/// nought, where what [`Moved`] grows its box by is taken off it. A mask and a
/// paint are put through such a scale before the field turns it away. Not one
/// that lies where an `i32` ends. And not one so large that asking what is in
/// it costs more than reading the brick.
fn says_where(moved: &Moved, lo: IVec3, hi: IVec3) -> bool {
    // As it is asked about, grown: a corner that is no number, or an endless
    // one, is not below this either.
    const FURTHEST: Vec3 = Vec3::splat((1 << 30) as f32);
    let (low, high) = moved.grown(lo, hi);
    moved.by.scale.cmpgt(Vec3::ZERO).all()
        && low.abs().cmplt(FURTHEST).all()
        && high.abs().cmplt(FURTHEST).all()
        && FieldRegion::samples(low.floor().as_ivec3(), high.floor().as_ivec3())
            .is_some_and(|samples| samples <= MAX_GATHERED_SAMPLES)
}

/// A new brick of any map, each voxel looked for by itself.
fn by_voxels<B: SideBrick>(
    old: &Bricks<B>,
    coord: BrickCoord,
    source_of: impl Fn(IVec3) -> IVec3,
) -> Option<B> {
    tally::visited(B::GRID, || BRICK_VOXELS);
    let origin = coord.origin();
    let mut nearest = Nearest { old, kept: None };
    let mut brick = B::tile(B::ABSENT);
    let data = brick.open();
    for z in 0..BRICK_DIM {
        for y in 0..BRICK_DIM {
            for x in 0..BRICK_DIM {
                data[brick_index(x, y, z)] = nearest.at(source_of(voxel_of(origin, x, y, z)));
            }
        }
    }
    settled(brick)
}

/// Reads old voxels one at a time, and keeps the brick the last was in: a
/// look at the map for a run of them and not for each.
struct Nearest<'a, B: SideBrick> {
    old: &'a Bricks<B>,
    kept: Option<(BrickCoord, Held<'a, B::Value>)>,
}

impl<B: SideBrick> Nearest<'_, B> {
    #[inline(always)]
    fn at(&mut self, cell: IVec3) -> B::Value {
        let source = BrickCoord::containing(cell);
        let held = match self.kept {
            Some((coord, held)) if coord == source => held,
            _ => {
                let held = look(self.old, source);
                self.kept = Some((source, held));
                held
            }
        };
        held.at(cell - source.origin())
    }
}

/// A brick of one value as it is stored, which one of what an absent brick
/// reads as is not.
fn tile<B: SideBrick>(value: B::Value) -> Option<B> {
    (value != B::ABSENT).then(|| B::tile(value))
}

/// A brick worked out, as it is stored.
fn settled<B: SideBrick>(brick: B) -> Option<B> {
    let one = match brick.held() {
        Held::Uniform(value) => Some(value),
        Held::Dense(data) => data.iter().all(|value| *value == data[0]).then_some(data[0]),
    };
    one.map_or(Some(brick), tile)
}

#[cfg(test)]
mod tests;
