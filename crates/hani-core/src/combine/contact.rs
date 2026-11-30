// SPDX-License-Identifier: AGPL-3.0-only

//! A soft join rounds the crease where two surfaces meet, and nothing else.
//!
//! Found by the maintainer (issue 240): "When using the insert brush to
//! insert something next to something else ( the regular brush that
//! modifies an existing object ), the inserted mesh will become distorted
//! by any already inserted meshes near them, like the other meshes have a
//! force field. Doesn't even have to touch."
//!
//! # Why the join has to know where the two meet
//!
//! The soft join was a polynomial smooth minimum of the two values at each
//! voxel ([`BoolOp::apply_soft`]): it lowers the result wherever the two
//! are within `soft` of each other, whether the shapes touch or not.
//! Midway between two shapes a gap `g` apart both values are `g / 2`, and
//! the result is `g / 2 - soft / 4`: at the default 3 voxels, shapes closer
//! than one and a half voxels were bridged and shapes up to three apart
//! bulged toward each other. Measured through the pointer
//! (`app/join_tests.rs`), two balls 1 voxel apart moved 0.93 of a voxel
//! and were bridged; 2 apart, 0.27, their normals turned by 6 degrees.
//!
//! **No function of the two values at a voxel alone can tell the two
//! cases apart.** On the bisector of a crease where two surfaces cross,
//! a point `d` from both has the values `(d, d)`; so has the point midway
//! between two shapes `2 d` apart. The first is to be lowered, to round
//! the crease; the second is not. So the join is told where the two meet.
//!
//! # Where they meet
//!
//! A voxel is where the two meet when `|a| + |b|`, its distances to the
//! two surfaces in voxels, is under [`CONTACT`]: within a voxel of both.
//! The sum is never less than the distance between the two surfaces (the
//! triangle inequality), so two shapes a voxel or more apart have no such
//! voxel, and the join is hard there: bit for bit what `min` and `max`
//! give. Where two surfaces cross, the voxels along the crossing have a sum
//! near nought.
//!
//! Each such voxel gives the softening a weight round it: full within
//! `soft + 1` voxels and smoothly to nothing by `2 soft + 1`
//! ([`reach`]), and the weight of a voxel is the most any of them gives
//! it. A meeting comes in by how near the sum is to nought: none at
//! [`CONTACT`], full at [`FULL_CONTACT`], so that a shape dragged up to
//! another is joined as it comes within the last voxel, growing, and not
//! all at once. The weight changes across a voxel by no more than
//! `1.5 / soft` (the steepest of the smooth step), so the softening it
//! scales, at most `soft / 4`, changes by no more than three eighths of a
//! voxel from one voxel to the next: no step where it fades.
//!
//! # And the fillet is a distance again
//!
//! A smooth minimum leaves values lowered with no surface there and
//! gradients off one. The box round the voxels of a brick the join
//! softened is solved for distances to the surface the join made
//! (`redistance::redistance_free`), and each softened voxel takes the
//! distance in proportion to how far the softening moved it, all of it from
//! [`SOLVED_FROM`]. No sign changes; no voxel the softening did not move
//! changes at all.
//!
//! # A brick at a time
//!
//! A brick of a soft join now depends on the bricks round it: on where the
//! two meet within [`READ_MARGIN`] voxels of it. Each brick is worked out
//! from a window of both fields that far round it, the same window
//! whether the folder is being shown or baked, so what is shown is what is
//! baked, to the bit.

use glam::{IVec3, Vec3};

use super::{BoolOp, Tile, TileView};
use crate::brick::{BRICK_DIM, BRICK_VOXELS, BrickCoord, OUTSIDE, brick_index};

/// Under this, `|a| + |b|` in voxels, a voxel is where the two meet.
pub(crate) const CONTACT: f32 = 1.0;

/// At or under this the meeting is full.
pub(crate) const FULL_CONTACT: f32 = 0.5;

/// How far from where the two meet a join of `soft` voxels is full, and
/// how far until it is gone, in voxels.
pub(crate) fn reach(soft: f32) -> (f32, f32) {
    (soft + 1.0, 2.0 * soft + 1.0)
}

/// The furthest any join reaches: the softest's [`reach`], rounded up.
const MOST_REACH: i32 = 2 * crate::brick::NARROW_BAND as i32 + 1;

/// How far round a brick its fillet is solved for distances: past the
/// band, so that a voxel of the brick reads every voxel its distance can
/// come from.
const SOLVE_MARGIN: i32 = crate::brick::NARROW_BAND as i32 + 1;

/// How far round a brick both fields are read: the solve's margin and the
/// weight's reach beyond it.
pub(crate) const READ_MARGIN: i32 = SOLVE_MARGIN + MOST_REACH;

// The window is the brick and its neighbours, no further.
const _: () = assert!(READ_MARGIN < BRICK_DIM as i32);

/// How far a change to one brick of an operand can carry through one soft
/// step, in voxels: as far as a meeting's weight reaches, and the solve
/// round the brick it lands in.
pub(crate) const INFLUENCE: i32 = MOST_REACH + SOLVE_MARGIN;

/// How far, in voxels, a soft join has to move a voxel for the distance
/// solved for there to be taken whole; less, and that share of it.
const SOLVED_FROM: f32 = 0.1;

/// The smooth step: 0 at 0, 1 at 1, flat at both.
fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// How much a voxel whose distances to the two surfaces sum to `sum` is a
/// place where they meet.
pub(crate) fn strength(sum: f32) -> f32 {
    if sum >= CONTACT {
        return 0.0;
    }
    smooth((CONTACT - sum) / (CONTACT - FULL_CONTACT))
}

/// How much of a join is given `distance` voxels from where the two meet.
pub(crate) fn falloff(distance: f32, soft: f32) -> f32 {
    let (full, gone) = reach(soft);
    if distance >= gone {
        return 0.0;
    }
    smooth((gone - distance) / (gone - full))
}

/// A box of values, x the fastest.
struct Window {
    low: IVec3,
    size: i32,
    values: Vec<f32>,
}

impl Window {
    /// The box `size` voxels across from `low`, read from bricks.
    fn read<'a>(low: IVec3, size: i32, read: &dyn Fn(BrickCoord) -> TileView<'a>) -> Self {
        let mut values = vec![OUTSIDE; (size * size * size) as usize];
        let high = low + IVec3::splat(size - 1);
        let (first, last) = (BrickCoord::containing(low).0, BrickCoord::containing(high).0);
        for bz in first.z..=last.z {
            for by in first.y..=last.y {
                for bx in first.x..=last.x {
                    let coord = BrickCoord::new(bx, by, bz);
                    let origin = coord.origin();
                    let (from, to) = (low.max(origin), high.min(coord.max_voxel()));
                    let view = read(coord);
                    let run = (to.x - from.x + 1) as usize;
                    for z in from.z..=to.z {
                        for y in from.y..=to.y {
                            let out =
                                ((from.x - low.x) + (y - low.y) * size + (z - low.z) * size * size)
                                    as usize;
                            let out = &mut values[out..out + run];
                            match view {
                                TileView::Uniform(value) => out.fill(value),
                                TileView::Dense(data) => {
                                    let local = from - origin;
                                    let start = brick_index(
                                        local.x as usize,
                                        (y - origin.y) as usize,
                                        (z - origin.z) as usize,
                                    );
                                    out.copy_from_slice(&data[start..start + run]);
                                }
                            }
                        }
                    }
                }
            }
        }
        Self { low, size, values }
    }

    #[inline]
    fn index(&self, voxel: IVec3) -> usize {
        let local = voxel - self.low;
        (local.x + local.y * self.size + local.z * self.size * self.size) as usize
    }
}

/// Whether a cell with a corner in this brick can be crossed by its
/// surface: not where the brick holds one value further from nought than
/// the field can change across a cell.
fn may_be_near(view: TileView<'_>) -> bool {
    match view {
        TileView::Uniform(value) => value.abs() < crate::solid::STEEPEST,
        TileView::Dense(_) => true,
    }
}

/// The hard join of one brick.
pub(super) fn hard<'a, 'b>(
    coord: BrickCoord,
    op: BoolOp,
    so_far: &dyn Fn(BrickCoord) -> TileView<'a>,
    operand: &dyn Fn(BrickCoord) -> TileView<'b>,
) -> Tile {
    let mut tile = Tile::owned(so_far(coord));
    tile.apply(op, operand(coord));
    tile
}

/// A soft join worked out over a brick and the margin round it it is solved
/// over, before the solve: the box's corner and size, and for each voxel the
/// weight where the two meet gives it, the softened value, and how far the
/// softening moved it from the hard join.
pub(super) struct Softened {
    pub(super) low: IVec3,
    pub(super) size: i32,
    pub(super) weight: Vec<f32>,
    pub(super) joined: Vec<f32>,
    pub(super) moved: Vec<f32>,
}

impl Softened {
    #[inline]
    pub(super) fn index(&self, voxel: IVec3) -> usize {
        let local = voxel - self.low;
        (local.x + local.y * self.size + local.z * self.size * self.size) as usize
    }
}

/// A place where the two meet: the voxel, how much of a meeting it is, and
/// the way each surface faces there (its field's gradient, made a unit).
#[derive(Debug, Clone, Copy)]
pub(super) struct Seed {
    at: IVec3,
    strength: f32,
    faces_a: Vec3,
    faces_b: Vec3,
}

/// Under this, `v . n` for a voxel's way to a surface `v` and the way the
/// surface faced where the two met `n`, the meeting licenses nothing there.
const LICENCE_NONE: f32 = 0.5;

/// At or over this it licenses the whole of its weight.
const LICENCE_FULL: f32 = 0.9;

/// How far a voxel faces the surface the way a meeting does: nothing
/// under [`LICENCE_NONE`], all of it from [`LICENCE_FULL`], smoothly.
fn licence(along: f32) -> f32 {
    smooth((along - LICENCE_NONE) / (LICENCE_FULL - LICENCE_NONE))
}

/// The gradient of a window's field at one of its voxels, by central
/// differences, in voxels.
fn gradient(window: &Window, voxel: IVec3) -> Vec3 {
    let at = |step: IVec3| window.values[window.index(voxel + step)];
    Vec3::new(
        at(IVec3::X) - at(-IVec3::X),
        at(IVec3::Y) - at(-IVec3::Y),
        at(IVec3::Z) - at(-IVec3::Z),
    ) * 0.5
}

/// Where the two meet within one brick: each cell of the lattice (the
/// cube on eight voxels, named by its lowest) that both surfaces cross and
/// that makes the joined surface. In the maintainer's words, on
/// 2026-11-29: "Can't we join hard by default and then mark the cells
/// touched by both that also generate the surface and if soft join is
/// true then blend there?"
///
/// `a` changes sign among the cell's corners, so does `b`, and so does the
/// hard join of the two: the mesher's own test of a cell that holds the
/// surface, made of all three. It does not lean on either field being a
/// distance, so a field squashed by a scale or a brush's drift is no
/// nearer for it (the review of pull request 246 found the sum of the two
/// values, the test before this, let fields with a gradient of 0.8 a voxel
/// apart meet). Two shapes whose surfaces do not cross have no such cell,
/// and are the hard join to the bit. Two faces set flush on one another
/// cross in every cell along the face, and make no surface there: no
/// meeting, so the face of a plate set on a block is not worked over.
pub(super) fn seeds_of<'a, 'b>(
    coord: BrickCoord,
    op: BoolOp,
    so_far: &dyn Fn(BrickCoord) -> TileView<'a>,
    operand: &dyn Fn(BrickCoord) -> TileView<'b>,
) -> Vec<Seed> {
    if !(may_be_near(so_far(coord)) && may_be_near(operand(coord))) {
        return Vec::new();
    }
    let low = coord.origin();
    let size = BRICK_DIM as i32 + 1;
    let a = Window::read(low, size, so_far);
    let b = Window::read(low, size, operand);
    let corners = [
        IVec3::new(0, 0, 0),
        IVec3::new(1, 0, 0),
        IVec3::new(0, 1, 0),
        IVec3::new(1, 1, 0),
        IVec3::new(0, 0, 1),
        IVec3::new(1, 0, 1),
        IVec3::new(0, 1, 1),
        IVec3::new(1, 1, 1),
    ];
    let mut seeds = Vec::new();
    for z in 0..BRICK_DIM as i32 {
        for y in 0..BRICK_DIM as i32 {
            for x in 0..BRICK_DIM as i32 {
                let cell = low + IVec3::new(x, y, z);
                let (mut values_a, mut values_b) = ([0.0f32; 8], [0.0f32; 8]);
                for (index, corner) in corners.iter().enumerate() {
                    values_a[index] = a.values[a.index(cell + *corner)];
                    values_b[index] = b.values[b.index(cell + *corner)];
                }
                let crosses = |values: &[f32; 8]| {
                    let inside = values.iter().filter(|value| **value < 0.0).count();
                    inside > 0 && inside < 8
                };
                if !crosses(&values_a) || !crosses(&values_b) {
                    continue;
                }
                let mut joined = [0.0f32; 8];
                for index in 0..8 {
                    joined[index] = op.apply(values_a[index], values_b[index]);
                }
                if !crosses(&joined) {
                    continue;
                }
                // The way each face faces in the cell: the mean of the
                // differences along its edges.
                let slope = |values: &[f32; 8]| {
                    Vec3::new(
                        (values[1] - values[0])
                            + (values[3] - values[2])
                            + (values[5] - values[4])
                            + (values[7] - values[6]),
                        (values[2] - values[0])
                            + (values[3] - values[1])
                            + (values[6] - values[4])
                            + (values[7] - values[5]),
                        (values[4] - values[0])
                            + (values[5] - values[1])
                            + (values[6] - values[2])
                            + (values[7] - values[3]),
                    )
                };
                let (Some(faces_a), Some(faces_b)) =
                    (slope(&values_a).try_normalize(), slope(&values_b).try_normalize())
                else {
                    continue;
                };
                seeds.push(Seed { at: cell, strength: 1.0, faces_a, faces_b });
            }
        }
    }
    seeds
}

/// Whether any of a brick's own voxels can be where two meet: what a brick
/// is asked first, before its seeds are worked out.
pub(super) fn may_meet<'a, 'b>(
    coord: BrickCoord,
    so_far: &dyn Fn(BrickCoord) -> TileView<'a>,
    operand: &dyn Fn(BrickCoord) -> TileView<'b>,
) -> bool {
    may_be_near(so_far(coord)) && may_be_near(operand(coord))
}

/// The soft join of one brick and the margin round it, before the solve;
/// nothing where it is the hard join throughout: no place where the two
/// meet is within reach, or the softening moves no voxel. `seeds` gives
/// the places where they meet in a brick ([`seeds_of`]), asked of the brick
/// and the 26 round it.
///
/// **A meeting rounds the crease it belongs to and does not reach across
/// to a neighbour.** Being near a place where two meet was not enough:
/// found by the review of pull request 246, a ball set down beside one
/// already joined to the body meets the BODY, and the gap to its neighbour
/// lay within that meeting's reach and was rounded as before. So a meeting
/// gives a voxel its weight only where the voxel sees the same two faces
/// it did: each field's gradient at the voxel against the way that face
/// faced at the meeting ([`licence`]). Between two neighbours on a floor
/// the nearest meeting is the new one's crease with the floor, which faced
/// up, and the gap faces the old neighbour, across: nothing.
pub(super) fn soften_with<'a, 'b, 's>(
    coord: BrickCoord,
    op: BoolOp,
    soft: f32,
    so_far: &dyn Fn(BrickCoord) -> TileView<'a>,
    operand: &dyn Fn(BrickCoord) -> TileView<'b>,
    seeds: &dyn Fn(BrickCoord) -> &'s [Seed],
) -> Option<Softened> {
    if soft <= 0.0 {
        return None;
    }
    let solve_size = BRICK_DIM as i32 + 2 * SOLVE_MARGIN;
    let solve_low = coord.origin() - IVec3::splat(SOLVE_MARGIN);
    let solve_high = solve_low + IVec3::splat(solve_size - 1);
    let (_, gone) = reach(soft);
    // The meetings within reach of the box.
    let mut near: Vec<Seed> = Vec::new();
    for z in -1..=1 {
        for y in -1..=1 {
            for x in -1..=1 {
                for seed in seeds(BrickCoord(coord.0 + IVec3::new(x, y, z))) {
                    let off = (solve_low - seed.at - IVec3::ONE)
                        .max(seed.at - solve_high)
                        .max(IVec3::ZERO);
                    if off.as_vec3().length() < gone {
                        near.push(*seed);
                    }
                }
            }
        }
    }
    if near.is_empty() {
        return None;
    }
    // Both fields over the box and a voxel round it, for their gradients.
    let low = solve_low - IVec3::ONE;
    let size = solve_size + 2;
    let a = Window::read(low, size, so_far);
    let b = Window::read(low, size, operand);
    let count = (solve_size * solve_size * solve_size) as usize;
    let mut out = Softened {
        low: solve_low,
        size: solve_size,
        weight: vec![0.0f32; count],
        joined: vec![0.0f32; count],
        moved: vec![0.0f32; count],
    };
    // Which way each face is from each voxel, worked out where a meeting
    // first reaches it.
    let mut faces: Vec<Option<(Vec3, Vec3)>> = vec![None; count];
    let span = gone.ceil() as i32;
    for seed in near {
        let from = (seed.at - IVec3::splat(span)).max(solve_low);
        let to = (seed.at + IVec3::splat(span + 1)).min(solve_high);
        for z in from.z..=to.z {
            for y in from.y..=to.y {
                for x in from.x..=to.x {
                    let voxel = IVec3::new(x, y, z);
                    let distance =
                        (voxel.as_vec3() - seed.at.as_vec3() - Vec3::splat(0.5)).length();
                    if distance >= gone {
                        continue;
                    }
                    let index = out.index(voxel);
                    let most = seed.strength * falloff(distance, soft);
                    if most <= out.weight[index] {
                        continue;
                    }
                    let (way_a, way_b) = *faces[index].get_or_insert_with(|| {
                        let unit = |slope: Vec3| slope.try_normalize().unwrap_or(Vec3::ZERO);
                        (unit(gradient(&a, voxel)), unit(gradient(&b, voxel)))
                    });
                    let given =
                        most * licence(way_a.dot(seed.faces_a)) * licence(way_b.dot(seed.faces_b));
                    if given > out.weight[index] {
                        out.weight[index] = given;
                    }
                }
            }
        }
    }
    // The join over that box, and how far the softening moved each voxel.
    let mut any = false;
    for z in solve_low.z..=solve_high.z {
        for y in solve_low.y..=solve_high.y {
            for x in solve_low.x..=solve_high.x {
                let voxel = IVec3::new(x, y, z);
                let index = out.index(voxel);
                let (here_a, here_b) = (a.values[a.index(voxel)], b.values[b.index(voxel)]);
                let plain = op.apply(here_a, here_b);
                let softened = op.apply_soft(here_a, here_b, soft, out.weight[index]);
                out.joined[index] = softened;
                if softened.to_bits() != plain.to_bits() {
                    out.moved[index] = (plain - softened).abs();
                    any = true;
                }
            }
        }
    }
    any.then_some(out)
}

/// Where the two meet in each of some bricks, the bricks with none left
/// out: worked out once a row, on every core, and read by each brick
/// round them.
pub(super) fn meetings<'a, 'b, A, B>(
    coords: &[BrickCoord],
    op: BoolOp,
    so_far: &A,
    operand: &B,
) -> rustc_hash::FxHashMap<BrickCoord, Vec<Seed>>
where
    A: Fn(BrickCoord) -> TileView<'a> + Sync,
    B: Fn(BrickCoord) -> TileView<'b> + Sync,
{
    use rayon::prelude::*;
    coords
        .par_iter()
        .filter(|coord| may_meet(**coord, so_far, operand))
        .map(|coord| (*coord, seeds_of(*coord, op, so_far, operand)))
        .filter(|(_, seeds)| !seeds.is_empty())
        .collect()
}

/// [`soften_with`], the meetings worked out here: for a test, or a single
/// brick.
#[cfg(test)]
pub(super) fn soften<'a, 'b>(
    coord: BrickCoord,
    op: BoolOp,
    soft: f32,
    so_far: &dyn Fn(BrickCoord) -> TileView<'a>,
    operand: &dyn Fn(BrickCoord) -> TileView<'b>,
) -> Option<Softened> {
    let around: Vec<(BrickCoord, Vec<Seed>)> = (-1..=1)
        .flat_map(|z| (-1..=1).flat_map(move |y| (-1..=1).map(move |x| IVec3::new(x, y, z))))
        .map(|step| {
            let near = BrickCoord(coord.0 + step);
            (near, seeds_of(near, op, so_far, operand))
        })
        .collect();
    let seeds = |near: BrickCoord| {
        around.iter().find(|(at, _)| *at == near).map_or(&[][..], |(_, seeds)| &seeds[..])
    };
    soften_with(coord, op, soft, so_far, operand, &seeds)
}

/// One brick of `so_far` joined softly to `operand`: hard wherever the two
/// do not meet nearby, softened by [`BoolOp::apply_soft`] with the weight
/// where they meet gives, and the softened voxels solved for distances
/// again. See the module's documentation.
pub(super) fn soft_step_with<'a, 'b, 's>(
    coord: BrickCoord,
    op: BoolOp,
    soft: f32,
    so_far: &dyn Fn(BrickCoord) -> TileView<'a>,
    operand: &dyn Fn(BrickCoord) -> TileView<'b>,
    seeds: &dyn Fn(BrickCoord) -> &'s [Seed],
) -> Tile {
    let Some(mut softened) = soften_with(coord, op, soft, so_far, operand, seeds) else {
        return hard(coord, op, so_far, operand);
    };
    // Only the brick's own voxels are kept, so the solve is over the box
    // round those of them the join moved, and the margin their distances
    // can come from.
    let origin = coord.origin();
    let (mut low, mut high) = (IVec3::MAX, IVec3::MIN);
    for z in 0..BRICK_DIM as i32 {
        for y in 0..BRICK_DIM as i32 {
            for x in 0..BRICK_DIM as i32 {
                let voxel = origin + IVec3::new(x, y, z);
                if softened.moved[softened.index(voxel)] > 0.0 {
                    low = low.min(voxel);
                    high = high.max(voxel);
                }
            }
        }
    }
    if low.x <= high.x {
        let box_low = (low - IVec3::splat(SOLVE_MARGIN)).max(softened.low);
        let box_high =
            (high + IVec3::splat(SOLVE_MARGIN)).min(softened.low + IVec3::splat(softened.size - 1));
        let across = box_high - box_low + IVec3::ONE;
        let at = |voxel: IVec3| {
            let local = voxel - box_low;
            (local.x + local.y * across.x + local.z * across.x * across.y) as usize
        };
        let mut solved = vec![0.0f32; (across.x * across.y * across.z) as usize];
        for z in box_low.z..=box_high.z {
            for y in box_low.y..=box_high.y {
                for x in box_low.x..=box_high.x {
                    let voxel = IVec3::new(x, y, z);
                    solved[at(voxel)] = softened.joined[softened.index(voxel)];
                }
            }
        }
        // Every voxel of that box is solved for its distance to the surface
        // the join made, from that surface alone; only what the join moved
        // takes it. Solving only what it moved, from the rest held as it
        // was, made each voxel's answer hang on which of its neighbours the
        // softening had just reached: a step as a shape was dragged.
        let free = vec![true; solved.len()];
        let size = [across.x as usize, across.y as usize, across.z as usize];
        crate::redistance::redistance_free(&mut solved, size, &free);
        // The distance solved for is taken in proportion to how far the
        // join moved the voxel, all of it from [`SOLVED_FROM`]: so that a
        // voxel the join barely touches is barely changed, and there is no
        // step where the softening runs out.
        for z in low.z..=high.z {
            for y in low.y..=high.y {
                for x in low.x..=high.x {
                    let voxel = IVec3::new(x, y, z);
                    let index = softened.index(voxel);
                    let share = (softened.moved[index] / SOLVED_FROM).min(1.0);
                    let joined = &mut softened.joined[index];
                    *joined += (solved[at(voxel)] - *joined) * share;
                }
            }
        }
    }
    let mut out = Box::new([0.0f32; BRICK_VOXELS]);
    for z in 0..BRICK_DIM {
        for y in 0..BRICK_DIM {
            for x in 0..BRICK_DIM {
                let voxel = origin + IVec3::new(x as i32, y as i32, z as i32);
                out[brick_index(x, y, z)] = softened.joined[softened.index(voxel)];
            }
        }
    }
    let mut tile = Tile::Dense(out);
    tile.settle();
    tile
}

/// [`soft_step_with`], the meetings worked out here: for a test, or a
/// single brick.
#[cfg(test)]
pub(super) fn soft_step<'a, 'b>(
    coord: BrickCoord,
    op: BoolOp,
    soft: f32,
    so_far: &dyn Fn(BrickCoord) -> TileView<'a>,
    operand: &dyn Fn(BrickCoord) -> TileView<'b>,
) -> Tile {
    let around: Vec<(BrickCoord, Vec<Seed>)> = (-1..=1)
        .flat_map(|z| (-1..=1).flat_map(move |y| (-1..=1).map(move |x| IVec3::new(x, y, z))))
        .map(|step| {
            let near = BrickCoord(coord.0 + step);
            (near, seeds_of(near, op, so_far, operand))
        })
        .collect();
    let seeds = |near: BrickCoord| {
        around.iter().find(|(at, _)| *at == near).map_or(&[][..], |(_, seeds)| &seeds[..])
    };
    soft_step_with(coord, op, soft, so_far, operand, &seeds)
}

#[cfg(test)]
mod tests {
    use glam::Vec3;
    use proptest::prelude::*;

    use super::*;
    use crate::brick::INSIDE;
    use crate::volume::Volume;

    const VOXEL: f32 = 0.5;

    /// A ball of radius `radius` about `centre`.
    fn ball(centre: Vec3, radius: f32) -> Volume {
        let mut volume = Volume::new(VOXEL);
        let reach = Vec3::splat(radius + 2.0);
        volume.edit_box(centre - reach, centre + reach, move |position, _| {
            ((position.distance(centre) - radius) / VOXEL).clamp(INSIDE, OUTSIDE)
        });
        volume
    }

    /// Every brick either holds, and the bricks beside them.
    fn bricks_of(a: &Volume, b: &Volume) -> Vec<BrickCoord> {
        let held: Vec<BrickCoord> = a.brick_coords().chain(b.brick_coords()).collect();
        super::super::around(&held)
    }

    /// Each voxel of some bricks.
    fn voxels_of(coords: &[BrickCoord]) -> impl Iterator<Item = IVec3> + '_ {
        coords.iter().flat_map(|coord| {
            let origin = coord.origin();
            (0..BRICK_VOXELS).map(move |index| {
                origin
                    + IVec3::new(
                        (index % BRICK_DIM) as i32,
                        (index / BRICK_DIM % BRICK_DIM) as i32,
                        (index / (BRICK_DIM * BRICK_DIM)) as i32,
                    )
            })
        })
    }

    /// `a` joined softly to `b`, voxel by voxel, as the fold and the bake
    /// work it out.
    fn soft_join(a: &Volume, b: &Volume, op: BoolOp, soft: f32) -> Volume {
        let mut out = Volume::new(VOXEL);
        let so_far = |coord: BrickCoord| Tile::of(a.brick(coord));
        let operand = |coord: BrickCoord| Tile::of(b.brick(coord));
        for coord in bricks_of(a, b) {
            if let Some(brick) = soft_step(coord, op, soft, &so_far, &operand).into_brick() {
                out.insert_brick(coord, brick);
            }
        }
        out
    }

    /// A ball about the middle of brick 0, and one beside it whose surface is
    /// `gap` voxels from it along a slant, so that the lattice does not line
    /// up with either.
    fn pair(first: f32, second: f32, gap: f32) -> (Volume, Volume) {
        let centre = Vec3::splat(7.9);
        let along = Vec3::new(1.0, 0.31, -0.17).normalize();
        let other = centre + along * (first + second + gap * VOXEL);
        (ball(centre, first), ball(other, second))
    }

    /// Two balls a voxel or more apart are joined hard, to the bit, for any
    /// softness and each operation.
    #[test]
    fn shapes_a_voxel_apart_are_joined_hard() {
        for gap in [1.0, 1.5, 2.0, 4.0] {
            let (a, b) = pair(3.0, 2.0, gap);
            for op in BoolOp::ALL {
                for halves in [1, 3, crate::combine::MOST_BLEND_HALVES] {
                    let soft = f32::from(halves) * 0.5;
                    let joined = soft_join(&a, &b, op, soft);
                    for voxel in voxels_of(&bricks_of(&a, &b)) {
                        let want = op.apply(a.sample_voxel(voxel), b.sample_voxel(voxel));
                        assert_eq!(
                            joined.sample_voxel(voxel).to_bits(),
                            want.to_bits(),
                            "{op:?} soft {soft}, {gap} voxels apart, at {voxel}"
                        );
                    }
                }
            }
        }
    }

    /// Where two cross, the crease is filled about as the smooth minimum at
    /// every voxel filled it: most of what that filled, and no more.
    #[test]
    fn where_two_cross_the_crease_is_filled() {
        let (a, b) = pair(3.0, 2.0, -2.0);
        let soft = 3.0;
        let joined = soft_join(&a, &b, BoolOp::Add, soft);
        let (mut filled, mut filled_before) = (0, 0);
        for voxel in voxels_of(&bricks_of(&a, &b)) {
            let (here_a, here_b) = (a.sample_voxel(voxel), b.sample_voxel(voxel));
            let hard = here_a.min(here_b);
            let everywhere = BoolOp::Add.apply_soft(here_a, here_b, soft, 1.0);
            filled += usize::from(hard >= 0.0 && joined.sample_voxel(voxel) < 0.0);
            filled_before += usize::from(hard >= 0.0 && everywhere < 0.0);
        }
        eprintln!(
            "crease filled: {filled} voxels, {filled_before} by the smooth minimum everywhere"
        );
        assert!(filled > 0, "nothing filled");
        assert!(
            filled * 10 >= filled_before * 9 && filled <= filled_before,
            "{filled} filled against {filled_before}"
        );
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(24))]

        /// The weight a meeting gives has no step: from one voxel to the
        /// next it changes by no more than the steepest of the smooth step
        /// over the width it fades across, so the softening it scales, at
        /// most a quarter of the softness, changes by no more than three
        /// eighths of a voxel.
        #[test]
        fn the_weight_fades_without_a_step(
            first in 2.0f32..3.0,
            second in 1.0f32..2.5,
            gap in -2.0f32..1.0,
            halves in 1u8..=crate::combine::MOST_BLEND_HALVES,
        ) {
            let soft = f32::from(halves) * 0.5;
            let (a, b) = pair(first, second, gap);
            let so_far = |coord: BrickCoord| Tile::of(a.brick(coord));
            let operand = |coord: BrickCoord| Tile::of(b.brick(coord));
            let steepest = 1.5 / soft + 1e-4;
            for coord in bricks_of(&a, &b) {
                let Some(softened) = soften(coord, BoolOp::Add, soft, &so_far, &operand) else {
                    continue;
                };
                let high = softened.low + IVec3::splat(softened.size - 1);
                for z in softened.low.z..high.z {
                    for y in softened.low.y..high.y {
                        for x in softened.low.x..high.x {
                            let voxel = IVec3::new(x, y, z);
                            let here = softened.weight[softened.index(voxel)];
                            prop_assert!((0.0..=1.0).contains(&here));
                            for step in [IVec3::X, IVec3::Y, IVec3::Z] {
                                let there = softened.weight[softened.index(voxel + step)];
                                prop_assert!(
                                    (here - there).abs() <= steepest,
                                    "{} to {} at {}, soft {}", here, there, voxel, soft
                                );
                            }
                        }
                    }
                }
            }
        }

        /// A shape dragged up to another is joined as it comes: a
        /// hundredth of a voxel's move changes no voxel of the softened
        /// join by much more than that, through the last voxel before they
        /// touch, the touch, and on into each other. And the solve for
        /// distances that follows changes no voxel's sign, so the surface
        /// is the softened join's.
        ///
        /// The solved distances themselves are not held to this: where a
        /// neck first appears between the two, a voxel beside it was some
        /// way from any surface and is now beside one. That is what a
        /// distance is. `how_the_join_comes_in` measures it.
        #[test]
        fn a_shape_dragged_up_to_another_is_joined_without_a_jump(
            first in 2.0f32..3.0,
            second in 1.0f32..2.5,
            gap in -1.0f32..1.5,
            halves in 1u8..=crate::combine::MOST_BLEND_HALVES,
        ) {
            let soft = f32::from(halves) * 0.5;
            let (a, b) = pair(first, second, gap);
            let (_, nudged) = pair(first, second, gap - 0.01);
            let before = softened(&a, &b, BoolOp::Add, soft);
            let after = softened(&a, &nudged, BoolOp::Add, soft);
            let solved = soft_join(&a, &b, BoolOp::Add, soft);
            let mut most = 0.0f32;
            for voxel in voxels_of(&bricks_of(&a, &b)) {
                let here = before.sample_voxel(voxel);
                most = most.max((here - after.sample_voxel(voxel)).abs());
                prop_assert_eq!(solved.sample_voxel(voxel) < 0.0, here < 0.0, "a sign changed at {}", voxel);
            }
            prop_assert!(most <= 0.05, "moved {} for a hundredth of a voxel, soft {}, gap {}", most, soft, gap);
        }
    }

    /// `a` joined softly to `b` before the solve for distances.
    fn softened(a: &Volume, b: &Volume, op: BoolOp, soft: f32) -> Volume {
        let mut out = Volume::new(VOXEL);
        let so_far = |coord: BrickCoord| Tile::of(a.brick(coord));
        let operand = |coord: BrickCoord| Tile::of(b.brick(coord));
        for coord in bricks_of(a, b) {
            let tile = match soften(coord, op, soft, &so_far, &operand) {
                None => hard(coord, op, &so_far, &operand),
                Some(softened) => {
                    let mut out = Box::new([0.0f32; BRICK_VOXELS]);
                    for (index, voxel) in voxels_of(&[coord]).enumerate() {
                        out[index] = softened.joined[softened.index(voxel)];
                    }
                    Tile::Dense(out)
                }
            };
            if let Some(brick) = tile.into_brick() {
                out.insert_brick(coord, brick);
            }
        }
        out
    }

    /// How the join comes in as one ball is brought up to another, at the
    /// default softness of the insert brush: for each gap, how far into
    /// what was outside both the join reaches (the most a voxel the hard
    /// join has outside is inside now, in voxels), and the most any voxel
    /// changed against the gap a twentieth of a voxel wider, before the
    /// solve and after it. Printed for the pull request.
    #[test]
    #[ignore = "a measurement: cargo test --release -p hani-core how_the_join_comes_in -- --ignored --nocapture"]
    fn how_the_join_comes_in() {
        let soft = 3.0;
        let mut last: Option<(Volume, Volume)> = None;
        for step in 0..=50 {
            let gap = 1.5 - step as f32 * 0.05;
            let (a, b) = pair(3.0, 2.0, gap);
            let before = softened(&a, &b, BoolOp::Add, soft);
            let solved = soft_join(&a, &b, BoolOp::Add, soft);
            let mut reach = 0.0f32;
            let (mut jump_before, mut jump_solved) = (0.0f32, 0.0f32);
            for voxel in voxels_of(&bricks_of(&a, &b)) {
                let hard = a.sample_voxel(voxel).min(b.sample_voxel(voxel));
                if hard >= 0.0 && solved.sample_voxel(voxel) < 0.0 {
                    reach = reach.max(hard);
                }
                if let Some((was_before, was_solved)) = &last {
                    jump_before = jump_before
                        .max((before.sample_voxel(voxel) - was_before.sample_voxel(voxel)).abs());
                    jump_solved = jump_solved
                        .max((solved.sample_voxel(voxel) - was_solved.sample_voxel(voxel)).abs());
                }
            }
            eprintln!(
                "gap {gap:.2}: new solid reaches {reach:.3} voxels out; \
                 the most a voxel changed from the last gap: {jump_before:.3} softened, \
                 {jump_solved:.3} solved"
            );
            last = Some((before, solved));
        }
    }
}
