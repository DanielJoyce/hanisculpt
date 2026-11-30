// SPDX-License-Identifier: AGPL-3.0-only

//! A soft join, once baked, is made a distance again.
//!
//! A smooth minimum ([`BoolOp::apply_soft`]) leaves values lowered where no
//! surface is, and gradients off one: a field a brush, a paint stroke or the
//! mesher reads afterwards as a distance. Once a soft join is baked into a
//! body those values would stay there. So, after the bake, the voxels the
//! softening moved are given their distance to the surface the join made,
//! by the narrow band's sweep over a box round them
//! (`redistance::redistance_free`): the brick's moved voxels and four
//! voxels more, past the band, so that a voxel reads every voxel its
//! distance can come from. Each takes the solved distance in proportion to
//! how far the softening moved it, all of it from [`SOLVED_FROM`] of a
//! voxel, so that a voxel the join barely touched is barely changed. No
//! sign changes, and no voxel the softening did not move changes at all.
//! A join of a voxel or narrower is left as it was shown ([`SOLVED_OVER`]).
//!
//! **The surface is held.** A voxel with a neighbour on the other side is
//! an end of an edge the mesher puts the surface on, at a place worked out
//! from the two values; those voxels are not solved but solved from. So
//! the bake has the surface the folder showed, every crossing to the bit:
//! measured on two balls from crossing two voxels deep to two apart, and
//! on the shapes the second review of pull request 246 found it moving
//! (`fold_tests.rs`). Solved too, they had moved a crossing by up to 0.61
//! of a voxel on a cut leaving a thin wall. What holding them leaves is
//! the smooth minimum's gradient beside the surface: `| |grad| - 1 |` on
//! the voxels there, the mean, 0.564 baked against 0.575 shown on the
//! thin wall, where solving every voxel made it 0.323, and 0.209 against
//! 0.296 (0.108) for a soft add across a wall cut thin. And the box is the
//! brick's own: the same fields shifted against the bricks bake to values
//! up to 0.002 apart, in no sign and on no crossing.

use glam::IVec3;
use rayon::prelude::*;

use super::{BoolOp, Tile, TileView};
use crate::brick::{BRICK_DIM, BRICK_VOXELS, Brick, BrickCoord, OUTSIDE, brick_index};
use crate::volume::Volume;

/// A soft join this many voxels wide or narrower is baked as the folder
/// showed it, its values not solved for.
///
/// A join of one voxel takes at most a quarter of a voxel off any value
/// (`soft * h * h / 4`, `h` at most one: arithmetic), and the voxels beside
/// the surface are held whatever the width. Solving the rest made the bake
/// of an insert at the brush's default, one voxel since 2026-11-29, cost
/// two to three times what main's bake of the old default of three voxels
/// costs, which was the budget set for it: 99 to 121 ms against 46 to 49
/// for a 4 mm ball on a 30 mm figure at 0.1 mm, 208 to 213 against 71 to
/// 92 for a flush plate (`examples/soft_join_costs.rs`, docs/PERFORMANCE.md).
/// What it leaves is counted in `fold_tests.rs`,
/// `a_join_of_one_voxel_is_baked_as_shown`.
pub(super) const SOLVED_OVER: f32 = 1.0;

/// How far, in voxels, a soft join has to move a voxel for its distance to
/// be taken whole; less, and that share of it.
const SOLVED_FROM: f32 = 0.1;

/// How far round a brick's moved voxels the solve reads: past the band.
const SOLVE_MARGIN: i32 = crate::brick::NARROW_BAND as i32 + 1;

/// How far a soft join of `held` and `with` moves each voxel of a brick from
/// the hard join; nothing where it moves none.
pub(super) fn moved_by(
    held: Option<&Brick>,
    with: Option<&Brick>,
    op: BoolOp,
    soft: f32,
) -> Option<Box<[f32; BRICK_VOXELS]>> {
    let (held, with) = (Tile::of(held), Tile::of(with));
    let at = |view: TileView<'_>, index: usize| match view {
        TileView::Uniform(value) => value,
        TileView::Dense(data) => data[index],
    };
    let mut by = Box::new([0.0f32; BRICK_VOXELS]);
    let mut any = false;
    for (index, by) in by.iter_mut().enumerate() {
        let (a, b) = (at(held, index), at(with, index));
        let moved = (op.apply(a, b) - op.apply_soft(a, b, soft)).abs();
        if moved > 0.0 {
            *by = moved;
            any = true;
        }
    }
    any.then_some(by)
}

/// How far each voxel was moved, gathered over several joins: the most.
pub(super) fn gather(
    into: &mut rustc_hash::FxHashMap<BrickCoord, Box<[f32; BRICK_VOXELS]>>,
    moved: Vec<(BrickCoord, Box<[f32; BRICK_VOXELS]>)>,
) {
    for (coord, by) in moved {
        match into.get_mut(&coord) {
            Some(held) => {
                for (held, by) in held.iter_mut().zip(by.iter()) {
                    *held = held.max(*by);
                }
            }
            None => drop(into.insert(coord, by)),
        }
    }
}

/// The bricks a soft join moved, made distances again in `volume` as the
/// join left it: every brick worked out from the volume as it stands, and
/// only then written.
pub(super) fn put_back(volume: &mut Volume, moved: &[(BrickCoord, Box<[f32; BRICK_VOXELS]>)]) {
    let held: &Volume = volume;
    let solved: Vec<(BrickCoord, Box<[f32; BRICK_VOXELS]>)> = moved
        .par_iter()
        .filter_map(|(coord, by)| solve_brick(held, *coord, by).map(|out| (*coord, out)))
        .collect();
    for (coord, values) in solved {
        volume.record_for_undo(coord);
        volume.insert_brick(coord, Brick::Dense(values));
        volume.mark_dirty_voxel_range(coord.origin(), coord.max_voxel());
    }
}

/// One brick's moved voxels given their distances; nothing where the brick
/// is no longer dense.
fn solve_brick(
    volume: &Volume,
    coord: BrickCoord,
    by: &[f32; BRICK_VOXELS],
) -> Option<Box<[f32; BRICK_VOXELS]>> {
    let Some(Brick::Dense(values)) = volume.brick(coord) else {
        return None;
    };
    let origin = coord.origin();
    let (mut low, mut high) = (IVec3::MAX, IVec3::MIN);
    for z in 0..BRICK_DIM {
        for y in 0..BRICK_DIM {
            for x in 0..BRICK_DIM {
                if by[brick_index(x, y, z)] > 0.0 {
                    let local = IVec3::new(x as i32, y as i32, z as i32);
                    low = low.min(local);
                    high = high.max(local);
                }
            }
        }
    }
    if low.x > high.x {
        return None;
    }
    let (box_low, box_high) =
        (origin + low - IVec3::splat(SOLVE_MARGIN), origin + high + IVec3::splat(SOLVE_MARGIN));
    let across = box_high - box_low + IVec3::ONE;
    let index = |voxel: IVec3| {
        let local = voxel - box_low;
        (local.x + local.y * across.x + local.z * across.x * across.y) as usize
    };
    let mut solved = vec![OUTSIDE; (across.x * across.y * across.z) as usize];
    for z in box_low.z..=box_high.z {
        for y in box_low.y..=box_high.y {
            for x in box_low.x..=box_high.x {
                let voxel = IVec3::new(x, y, z);
                solved[index(voxel)] = volume.sample_voxel(voxel);
            }
        }
    }
    // **The voxels beside the surface are held**, and are what the rest is
    // solved from. A voxel with a neighbour on the other side is one end of
    // an edge the mesher puts the surface on, and where on the edge comes
    // from the two values; solved too, they moved the surface the folder
    // showed by up to 0.61 of a voxel on a cut leaving a thin wall, and a
    // hard cut's own face by 0.23 where an earlier soft row had touched the
    // same voxels (the second review of pull request 246, which tried this
    // and found every crossing then held).
    let (side_x, side_y) = (across.x, across.y);
    let free: Vec<bool> = (0..solved.len())
        .map(|at| {
            let at = at as i32;
            let voxel = IVec3::new(at % side_x, at / side_x % side_y, at / (side_x * side_y));
            let inside = solved[at as usize] < 0.0;
            let beside = [IVec3::X, -IVec3::X, IVec3::Y, -IVec3::Y, IVec3::Z, -IVec3::Z]
                .into_iter()
                .map(|step| voxel + step)
                .filter(|near| near.cmpge(IVec3::ZERO).all() && near.cmplt(across).all())
                .any(|near| {
                    let near = (near.x + near.y * side_x + near.z * side_x * side_y) as usize;
                    (solved[near] < 0.0) != inside
                });
            !beside
        })
        .collect();
    let size = [across.x as usize, across.y as usize, across.z as usize];
    crate::redistance::redistance_free(&mut solved, size, &free);
    let mut out = values.clone();
    for z in low.z..=high.z {
        for y in low.y..=high.y {
            for x in low.x..=high.x {
                let at = brick_index(x as usize, y as usize, z as usize);
                let share = (by[at] / SOLVED_FROM).min(1.0);
                if share > 0.0 {
                    let voxel = origin + IVec3::new(x, y, z);
                    out[at] += (solved[index(voxel)] - out[at]) * share;
                }
            }
        }
    }
    Some(out)
}
