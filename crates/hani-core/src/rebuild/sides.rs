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

use glam::IVec3;
use rayon::prelude::*;
use rustc_hash::{FxHashMap, FxHashSet};

use crate::brick::{BRICK_DIM, BrickCoord, brick_index, gather_pad};
use crate::orientation::AxisRotation;
use crate::paint::field::bricks_between;
use crate::progress::{Shared, Steps};
use crate::shell::voxel_of;
use crate::similarity::Similarity;
use crate::tally;
use crate::transform::forward_bounds;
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
    old.iter()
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
    gathered(old, &wanted, true, |voxel| voxel - by_voxels, None)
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
    let source = |voxel: IVec3| (voxel.as_vec3() * inverse).round().as_ivec3();
    gathered(old, &wanted, true, source, told)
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
    let source = |voxel: IVec3| {
        (by.inverse_transform_point(voxel.as_vec3() * voxel_size) / voxel_size).round().as_ivec3()
    };
    gathered(old, &wanted, false, source, None)
}

/// Through any map onto the same lattice: each voxel of the `wanted` bricks
/// takes the one `source_of` names. For a map that bends (`crate::deform`).
pub(crate) fn through<B: SideBrick>(
    old: &Bricks<B>,
    wanted: &[BrickCoord],
    source_of: impl Fn(IVec3) -> IVec3 + Sync,
) -> Bricks<B> {
    gathered(old, wanted, false, source_of, None)
}

/// The one value `old` holds everywhere from voxel `low` to `high`, by its
/// bricks alone, or `None` where one of them carries detail.
pub(crate) fn one_over<B: SideBrick>(old: &Bricks<B>, low: IVec3, high: IVec3) -> Option<B::Value> {
    let mut found = None;
    for coord in bricks_between(BrickCoord::containing(low).0, BrickCoord::containing(high).0) {
        let Held::Uniform(value) = look(old, coord) else { return None };
        if *found.get_or_insert(value) != value {
            return None;
        }
    }
    found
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

/// The `wanted` bricks, each voxel of them the old one `source_of` names.
/// `in_order` is whether the map keeps each axis to itself and in order, so
/// that a brick's two corners say what box all of it comes from.
fn gathered<B: SideBrick>(
    old: &Bricks<B>,
    wanted: &[BrickCoord],
    in_order: bool,
    source_of: impl Fn(IVec3) -> IVec3 + Sync,
    told: Option<(&Steps, usize)>,
) -> Bricks<B> {
    if old.is_empty() {
        return Bricks::default();
    }
    let shared = told.map(|(steps, of)| Shared::new(steps, of, wanted.len()));
    let built: Vec<(BrickCoord, B)> = wanted
        .par_iter()
        .map(|coord| {
            let origin = coord.origin();
            if in_order
                && let Some(value) = one_over(old, source_of(origin), source_of(coord.max_voxel()))
            {
                return (value != B::ABSENT).then(|| (*coord, B::tile(value)));
            }
            tally::visited(B::GRID, || crate::brick::BRICK_VOXELS);
            let mut brick = B::tile(B::ABSENT);
            let data = brick.open();
            // One lookup for a run of new voxels that come from one old brick,
            // and not one a voxel.
            let mut kept: Option<(BrickCoord, Held<'_, B::Value>)> = None;
            for z in 0..BRICK_DIM {
                for y in 0..BRICK_DIM {
                    for x in 0..BRICK_DIM {
                        let cell = source_of(voxel_of(origin, x, y, z));
                        let source = BrickCoord::containing(cell);
                        let held = match kept {
                            Some((coord, held)) if coord == source => held,
                            _ => {
                                let held = look(old, source);
                                kept = Some((source, held));
                                held
                            }
                        };
                        data[brick_index(x, y, z)] = held.at(cell - source.origin());
                    }
                }
            }
            settled(brick).map(|brick| (*coord, brick))
        })
        // One passed over is done as well.
        .inspect(|_| shared.iter().for_each(Shared::piece_done))
        .flatten()
        .collect();
    built.into_iter().collect()
}

/// A brick worked out, as it is stored: nothing for what an absent one reads
/// as, and a tile for one value.
fn settled<B: SideBrick>(brick: B) -> Option<B> {
    let one = match brick.held() {
        Held::Uniform(value) => Some(value),
        Held::Dense(data) => data.iter().all(|value| *value == data[0]).then_some(data[0]),
    };
    match one {
        Some(value) => (value != B::ABSENT).then(|| B::tile(value)),
        None => Some(brick),
    }
}

#[cfg(test)]
mod tests;
