// SPDX-License-Identifier: AGPL-3.0-only

//! The crumbs a cut leaves, taken off with it.
//!
//! Issue 400. Where a cut runs almost along the surface, what it leaves is a
//! sliver thinner than a voxel, and a sliver thinner than a voxel is held as
//! the few voxels whose centres happen to lie in it: pieces of 1 to 49 voxels
//! beside a body of hundreds of thousands, which nobody drew and which a
//! slicer is handed as parts. Nothing is wrong with the cut's field there. It
//! is what the lattice makes of a sliver, so it is mended by taking them off.
//!
//! # Which pieces
//!
//! A piece of [`CRUMB_VOXELS`] or fewer, joined through faces as
//! [`crate::split`] joins them and counts them, **cut from a large one**: the
//! piece it was a part of before had more than [`SMALL_VOXELS`]. A rivet or a
//! bead that lay loose is a thing of its own, and what a cut leaves of it
//! stays, on either side; so does one the cut did not reach, which is cut from
//! nothing. The largest piece of a body stays whatever its size, so that a cut
//! leaves nothing only where it took everything, and so does a piece with a
//! voxel the mask protects: a line's or a shape's because the mask kept it, and
//! a half of a parting or a ring cut, which has no mask of its own, by the mask
//! of the body it was cut from. And so does one a key is in: gone, it would
//! leave a peg that stands in nothing, or a socket that nothing fills.
//!
//! # Not the whole body
//!
//! The bricks the cut changed are walked and the ones beside them
//! ([`crate::split::Walk`]), and from there only what a piece that is still
//! small goes on into. A piece that small ends within a few bricks, so what is
//! walked goes by the cut and not by the body, and nothing gives up on a large
//! one. What a small piece was cut from is walked the same way, in the body as
//! it was, from the bricks the small piece is in, and only where there is one.
//!
//! The exception is a crumb of a body in which the walk met nothing larger: it
//! may be the largest there is. One brick that holds a larger piece by itself
//! says not, and nearly every body has one, so they are asked until one does. A
//! body with none, wires throughout or crumbs alone, is walked whole.
//!
//! # Where a cut makes two bodies
//!
//! A parting and a ring cut drop a crumb from both: handed to the other body
//! it would be a bump past the face that is to lie flat against this one. A
//! split along the mask takes nothing away, and there a crumb is a speck of
//! mask, so it goes to the body round it ([`give`]), whatever it was cut from
//! and whatever protects it: the mask is what divides them.

use glam::IVec3;
use rayon::prelude::*;
use rustc_hash::{FxHashMap, FxHashSet};

use crate::brick::{BRICK_DIM, BRICK_VOXELS, Brick, BrickCoord, OUTSIDE};
use crate::cavity::DIRECTIONS;
use crate::clip::cut_voxel;
use crate::mask::{MaskField, masked};
use crate::part::Key;
use crate::progress::{Told, goes_on};
use crate::shell::settled;
use crate::solid::loose::{Lines, around, none, solid, with_band};
use crate::split::{NO_LABEL, Scratch, Walk, label_dense};
use crate::volume::{Freedom, Volume};

/// The most voxels a crumb has: a cube of 4.
///
/// The band a surface is told by is 3 voxels wide, so nothing this small holds
/// a shape anyone could have drawn, and the crumbs of the ticket are of 1 to
/// 49. In voxels and not in millimetres, unlike the split's own threshold,
/// because it is the lattice that makes them, the same ones at any size.
pub(super) const CRUMB_VOXELS: u64 = 64;

/// The most voxels of a piece that is small itself, so that nothing cut from it
/// is a crumb: a cube of 8.
const SMALL_VOXELS: u64 = 8 * CRUMB_VOXELS;

/// What a body held before the cut.
#[derive(Clone, Copy)]
pub(super) enum Before<'a> {
    /// What the open stroke found.
    Stroke,
    /// What this body holds, which it was cut from, and the keys put in it and
    /// the body it was cut from it with.
    Body(&'a Volume, &'a [Key]),
    /// What this body holds, which it is one half of, split along the mask.
    Masked(&'a Volume),
}

impl Before<'_> {
    /// The mask that keeps a crumb where it is.
    fn mask<'b>(&'b self, volume: &'b Volume) -> Option<&'b MaskField> {
        let mask = match self {
            Before::Stroke => volume.mask(),
            Before::Body(body, _) => body.mask(),
            Before::Masked(_) => return None,
        };
        (!mask.is_free()).then_some(mask)
    }

    /// The keys that keep a crumb they are in.
    fn keys(&self) -> &[Key] {
        match self {
            Before::Body(_, keys) => keys,
            Before::Stroke | Before::Masked(_) => &[],
        }
    }

    /// The most voxels of a piece that a piece of `now` voxels, cut from it, is
    /// no crumb of.
    fn too_small(&self, now: u64) -> u64 {
        match self {
            Before::Stroke | Before::Body(..) => SMALL_VOXELS,
            // Nothing is lost. All of a piece that was loose before is no
            // speck of the mask, and what is less than all of one is.
            Before::Masked(_) => now,
        }
    }

    fn brick<'b>(&'b self, volume: &'b Volume, coord: BrickCoord) -> Option<&'b Brick> {
        match self {
            Before::Stroke => volume.brick_before_stroke(coord),
            Before::Body(body, _) | Before::Masked(body) => body.brick(coord),
        }
    }

    /// The bricks the cut changed, those it emptied with them.
    fn changed(&self, volume: &Volume) -> Vec<BrickCoord> {
        match self {
            Before::Stroke => volume.stroke_bricks(),
            Before::Body(body, _) | Before::Masked(body) => (body.brick_coords())
                .chain(volume.brick_coords().filter(|coord| body.brick(*coord).is_none()))
                .filter(|coord| !Brick::is_the_very(body.brick(*coord), volume.brick(*coord)))
                .collect(),
        }
    }
}

/// Some of the voxels of a body, by brick.
pub(super) type Voxels = FxHashMap<BrickCoord, Lines>;

/// Take the crumbs a cut left off `volume`, which held `before` until then,
/// each with the band round it that no solid that stays is in reach of. What
/// was taken.
///
/// Recorded by the stroke that is open, if one is, and the mask has its say as
/// it has in the cut. The mask itself and the paint stay as they are, as they
/// do wherever a cut takes material.
///
/// `told` is the cut's. Its steps are all the cut's own and none is told here,
/// but a stop is heard, and nothing is taken then.
pub(super) fn drop_crumbs(volume: &mut Volume, before: Before<'_>, told: Told<'_>) -> Voxels {
    let told = told.map(|(steps, _)| (steps, 0));
    let Some(crumbs) = crumbs_of(volume, before, told).filter(|crumbs| !crumbs.is_empty()) else {
        return Voxels::default();
    };
    let mut near: Vec<BrickCoord> = crumbs.keys().flat_map(|coord| around(*coord)).collect();
    near.sort_unstable();
    near.dedup();
    let mut in_reach: Vec<BrickCoord> = near.iter().flat_map(|coord| around(*coord)).collect();
    in_reach.sort_unstable();
    in_reach.dedup();
    let stays: Voxels = in_reach
        .into_par_iter()
        .filter(|coord| volume.brick(*coord).is_some())
        .map(|coord| {
            let mut lines = solid(volume.brick(coord));
            if let Some(crumbs) = crumbs.get(&coord) {
                for (line, crumbs) in lines.iter_mut().zip(crumbs.iter()) {
                    *line &= !crumbs;
                }
            }
            (coord, lines)
        })
        .collect();
    let taken: Voxels = near
        .into_par_iter()
        .filter(|coord| volume.brick(*coord).is_some())
        .map(|coord| (coord, with_band(coord, &crumbs, |coord| stays.get(&coord))))
        .filter(|(_, lines)| lines.iter().any(|line| *line != 0))
        .collect();
    volume.with_mask_lifted(|volume, mask| {
        write(volume, &taken, |coord, index, old| {
            cut_voxel(old, OUTSIDE, Freedom::resolve(mask, coord).at(index))
        });
    });
    taken
}

/// Give `voxels`, taken off one of two bodies made of `source`, to the other.
pub(super) fn give(volume: &mut Volume, voxels: &Voxels, source: &Volume) {
    write(volume, voxels, |coord, index, _| match source.brick(coord) {
        None => OUTSIDE,
        Some(Brick::Uniform(value)) => *value,
        Some(Brick::Dense(values)) => values[index],
    });
}

/// Write `value` of each of `voxels`, told its brick, its place in it and what
/// it holds.
fn write(
    volume: &mut Volume,
    voxels: &Voxels,
    value: impl Fn(BrickCoord, usize, f32) -> f32 + Sync,
) {
    let mut bricks: Vec<(BrickCoord, Option<Brick>)> = voxels
        .par_iter()
        .map(|(&coord, lines)| {
            let mut brick = volume.brick(coord).cloned().unwrap_or(Brick::Uniform(OUTSIDE));
            let values = brick.make_dense();
            for index in set_in(lines) {
                values[index] = value(coord, index, values[index]);
            }
            (coord, settled(brick))
        })
        .collect();
    bricks.sort_unstable_by_key(|(coord, _)| *coord);
    for (coord, brick) in bricks {
        volume.put_brick_recording(coord, brick);
    }
}

/// The voxels that are set, by their place in the brick.
fn set_in(lines: &Lines) -> impl Iterator<Item = usize> {
    lines.iter().enumerate().flat_map(|(at, line)| {
        (0..BRICK_DIM).filter(move |x| line >> x & 1 == 1).map(move |x| at * BRICK_DIM + x)
    })
}

/// Where in its brick a voxel is.
fn place(index: usize) -> IVec3 {
    let along = |index: usize| (index % BRICK_DIM) as i32;
    IVec3::new(along(index), along(index / BRICK_DIM), along(index / BRICK_DIM / BRICK_DIM))
}

/// The voxels of the small pieces in one brick, each with its piece.
struct Found {
    coord: BrickCoord,
    voxels: Vec<(u32, usize)>,
}

/// The voxels of every crumb. `None` if it was stopped.
fn crumbs_of(volume: &Volume, before: Before<'_>, told: Told<'_>) -> Option<Voxels> {
    let changed = before.changed(volume);
    // A crumb may lie across the face of a brick the cut changed, in one it
    // did not. Not in one that is solid throughout.
    let mut more: Vec<BrickCoord> = changed
        .iter()
        .flat_map(|coord| DIRECTIONS.map(|step| BrickCoord(coord.0 + step)))
        .filter(|coord| matches!(volume.brick(*coord), Some(Brick::Dense(_))))
        .chain(changed.iter().copied().filter(|coord| volume.brick(*coord).is_some()))
        .collect();
    more.sort_unstable();
    more.dedup();

    let mut walk = Walk::new();
    let held = |coord| volume.brick(coord);
    let (piece_of, voxels) = walk_on(&mut walk, held, more, CRUMB_VOXELS, told)?;
    let small = |label: usize| voxels[piece_of[label] as usize] <= CRUMB_VOXELS;
    let found: Vec<Found> = (0..walk.coords.len())
        .into_par_iter()
        .filter(|index| walk.labels_of(*index).any(small))
        .map_init(Scratch::default, |scratch, index| {
            let (coord, first) = (walk.coords[index], walk.labels_of(index).start);
            let label_at = labels_in(volume.brick(coord), scratch);
            let voxels = (0..BRICK_VOXELS)
                .filter_map(|index| Some((first + usize::from(label_at(index)?), index)))
                .filter(|(label, _)| small(*label))
                .map(|(label, index)| (piece_of[label], index))
                .collect();
            Found { coord, voxels }
        })
        .collect();
    let mut crumbs: FxHashSet<u32> =
        found.iter().flat_map(|found| &found.voxels).map(|(piece, _)| *piece).collect();
    if let Some(mask) = before.mask(volume) {
        for Found { coord, voxels } in &found {
            let slab = mask.slab(*coord);
            for (piece, index) in voxels {
                if masked(mask.resolve(slab.byte_at(*index))) {
                    crumbs.remove(piece);
                }
            }
        }
    }
    let (keys, voxel) = (before.keys(), volume.voxel_size());
    if !keys.is_empty() {
        for Found { coord, voxels } in &found {
            for (piece, index) in voxels {
                let at = (coord.origin() + place(*index)).as_vec3() * voxel;
                if crumbs.contains(piece) && keys.iter().any(|key| key.is_beside(at, voxel)) {
                    crumbs.remove(piece);
                }
            }
        }
    }
    if crumbs.is_empty() {
        return Some(Voxels::default());
    }
    let cut_from = cut_from(volume, before, &found, &crumbs, told)?;
    crumbs.retain(|piece| {
        let too_small = before.too_small(voxels[*piece as usize]);
        cut_from.get(piece).is_some_and(|voxels| *voxels > too_small)
    });
    if crumbs.is_empty() {
        return Some(Voxels::default());
    }

    let large =
        voxels.iter().any(|voxels| *voxels > CRUMB_VOXELS) || has_a_large_brick(volume, told);
    if !large && let Some(largest) = largest_of(walk, volume, told)? {
        // The labels of what was walked first stand.
        crumbs.remove(&largest);
    }
    let crumbs = found
        .into_iter()
        .filter_map(|Found { coord, voxels }| {
            let mut lines = none();
            for (_, index) in voxels.iter().filter(|(piece, _)| crumbs.contains(piece)) {
                lines[index / BRICK_DIM] |= 1 << (index % BRICK_DIM);
            }
            lines.iter().any(|line| *line != 0).then_some((coord, lines))
        })
        .collect();
    goes_on(told).then_some(crumbs)
}

/// The label of each voxel of a brick, as [`Walk`] has them, and none of one
/// that is not solid.
fn labels_in<'a>(
    brick: Option<&'a Brick>,
    scratch: &'a mut Scratch,
) -> impl Fn(usize) -> Option<u16> + 'a {
    if let Some(Brick::Dense(values)) = brick {
        label_dense(values, scratch);
    }
    move |index| match brick? {
        Brick::Uniform(value) => (*value < 0.0).then_some(0),
        Brick::Dense(_) => Some(scratch.labels[index]).filter(|label| *label != NO_LABEL),
    }
}

/// Take in `more` of the body whose bricks `held` finds, and then what the
/// pieces of `most` voxels or fewer so far go on into, until each is whole or
/// has more. See [`Walk::pieces`]. `None` if it was stopped.
fn walk_on<'a>(
    walk: &mut Walk,
    held: impl Fn(BrickCoord) -> Option<&'a Brick> + Sync,
    mut more: Vec<BrickCoord>,
    most: u64,
    told: Told<'_>,
) -> Option<(Vec<u32>, Vec<u64>)> {
    loop {
        walk.take_in(&held, more, told);
        if !goes_on(told) {
            return None;
        }
        let (piece_of, voxels) = walk.pieces();
        more = walk.goes_on_into(&held, |label| voxels[piece_of[label] as usize] <= most);
        if more.is_empty() {
            return Some((piece_of, voxels));
        }
    }
}

/// How many voxels the piece had that each of `crumbs` was a part of before the
/// cut, counted no further than says that it was large. Of more than one, which
/// a key joined, the smallest; and nothing of a crumb that is all key. `None`
/// if it was stopped.
fn cut_from(
    volume: &Volume,
    before: Before<'_>,
    found: &[Found],
    crumbs: &FxHashSet<u32>,
    told: Told<'_>,
) -> Option<FxHashMap<u32, u64>> {
    let held = |coord| before.brick(volume, coord);
    let mut found: Vec<&Found> = found
        .iter()
        .filter(|found| found.voxels.iter().any(|(piece, _)| crumbs.contains(piece)))
        .filter(|found| held(found.coord).is_some())
        .collect();
    found.sort_unstable_by_key(|found| found.coord);
    let coords = found.iter().map(|found| found.coord).collect();
    let mut walk = Walk::new();
    let (piece_of, voxels) = walk_on(&mut walk, held, coords, SMALL_VOXELS, told)?;
    let parts: Vec<Vec<(u32, u64)>> = found
        .par_iter()
        .enumerate()
        .map_init(Scratch::default, |scratch, (index, found)| {
            // The first bricks taken in are these, in this order.
            let first = walk.labels_of(index).start;
            let label_at = labels_in(held(found.coord), scratch);
            let mut parts: Vec<(u32, u64)> = (found.voxels.iter())
                .filter(|(piece, _)| crumbs.contains(piece))
                .filter_map(|(piece, index)| {
                    let was = piece_of[first + usize::from(label_at(*index)?)];
                    Some((*piece, voxels[was as usize]))
                })
                .collect();
            parts.sort_unstable();
            parts.dedup();
            parts
        })
        .collect();
    let mut least = FxHashMap::default();
    for (piece, voxels) in parts.into_iter().flatten() {
        least
            .entry(piece)
            .and_modify(|least: &mut u64| *least = voxels.min(*least))
            .or_insert(voxels);
    }
    Some(least)
}

/// Whether a brick by itself holds a piece that is no crumb.
fn has_a_large_brick(volume: &Volume, told: Told<'_>) -> bool {
    let throughout = |coord| matches!(volume.brick(coord), Some(Brick::Uniform(d)) if *d < 0.0);
    if volume.brick_coords().any(throughout) {
        return true;
    }
    let coords: Vec<BrickCoord> = volume.brick_coords().collect();
    coords
        .par_iter()
        .filter(|_| goes_on(told))
        .map_init(Scratch::default, |scratch, coord| match volume.brick(*coord) {
            Some(Brick::Dense(values)) => {
                label_dense(values, scratch).iter().any(|size| u64::from(*size) > CRUMB_VOXELS)
            }
            _ => false,
        })
        .any(|large| large)
}

/// The largest piece of a body none of whose bricks holds a large one, the
/// first of those that are as large, if there is any. It is all walked. `None`
/// if it was stopped.
fn largest_of(mut walk: Walk, volume: &Volume, told: Told<'_>) -> Option<Option<u32>> {
    let mut rest: Vec<BrickCoord> =
        volume.brick_coords().filter(|coord| !walk.has(*coord)).collect();
    rest.sort_unstable();
    walk.take_in(|coord| volume.brick(coord), rest, told);
    if !goes_on(told) {
        return None;
    }
    let (_, voxels) = walk.pieces();
    let largest = voxels.iter().copied().max().filter(|most| *most > 0);
    Some(largest.and_then(|largest| {
        voxels.iter().position(|voxels| *voxels == largest).map(|piece| piece as u32)
    }))
}

#[cfg(test)]
mod tests {
    use glam::{Vec2, Vec3};
    use proptest::prelude::*;

    use super::*;
    use crate::body::Document;
    use crate::brick::INSIDE;
    use crate::clip::ClipPlane;
    use crate::part::{KeyKind, KeySpec, PartPlan};
    use crate::progress::{Progress, Steps};
    use crate::sever::Disc;
    use crate::sweep::{Cutter, Frame, Projection, Side, Sweep};
    use crate::testing::{assert_same_bits, solid_voxels};

    /// A box of voxels, from the first to the one past the last.
    type Block = ([i32; 3], [i32; 3]);

    /// How far a voxel stands from the face of a box, below nought inside it.
    fn from_the_face(at: Vec3, (first, past): Block) -> f32 {
        let (first, past) = (IVec3::from(first).as_vec3(), IVec3::from(past).as_vec3());
        (first - 0.5 - at).max(at - past + 0.5).max_element()
    }

    /// A body of boxes, a voxel to a millimetre.
    fn body_of(blocks: &[Block]) -> Volume {
        let mut volume = Volume::new(1.0);
        for block in blocks {
            let (first, past) = (IVec3::from(block.0).as_vec3(), IVec3::from(block.1).as_vec3());
            volume.edit_box(first - 4.0, past + 4.0, |at, value| {
                value.min(from_the_face(at, *block).clamp(INSIDE, OUTSIDE))
            });
        }
        volume
    }

    /// The planes that take a box, and it alone.
    fn taking((first, past): Block) -> [ClipPlane; 6] {
        let (first, past) = (IVec3::from(first).as_vec3() - 0.5, IVec3::from(past).as_vec3() - 0.5);
        let plane = |point, normal| ClipPlane { point, normal };
        [
            plane(first, Vec3::X),
            plane(first, Vec3::Y),
            plane(first, Vec3::Z),
            plane(past, Vec3::NEG_X),
            plane(past, Vec3::NEG_Y),
            plane(past, Vec3::NEG_Z),
        ]
    }

    /// The pieces of a body, largest first: found a voxel at a time, by
    /// nothing the walk under test has.
    fn pieces_of(volume: &Volume) -> Vec<FxHashSet<IVec3>> {
        let mut left: FxHashSet<IVec3> = (volume.brick_coords())
            .flat_map(|coord| {
                (0..BRICK_DIM.pow(3) as i32).map(move |index| {
                    let dim = BRICK_DIM as i32;
                    coord.origin() + IVec3::new(index % dim, index / dim % dim, index / dim / dim)
                })
            })
            .filter(|voxel| volume.sample_voxel(*voxel) < 0.0)
            .collect();
        let mut pieces = Vec::new();
        while let Some(voxel) = left.iter().next().copied() {
            left.remove(&voxel);
            let (mut piece, mut waiting) = (FxHashSet::default(), vec![voxel]);
            while let Some(voxel) = waiting.pop() {
                piece.insert(voxel);
                waiting.extend(
                    DIRECTIONS.map(|step| voxel + step).iter().filter(|at| left.remove(*at)),
                );
            }
            pieces.push(piece);
        }
        pieces.sort_by_key(|piece| std::cmp::Reverse(piece.len()));
        pieces
    }

    fn sizes_of(volume: &Volume) -> Vec<usize> {
        pieces_of(volume).iter().map(FxHashSet::len).collect()
    }

    /// `blocks` with `cut` taken out of them, by the volume's own cut: the
    /// sizes before the crumbs go, and after.
    fn cut_from(blocks: &[Block], cut: Block) -> (Vec<usize>, Vec<usize>) {
        let mut volume = body_of(blocks);
        volume.begin_stroke();
        volume.clip_convex(&taking(cut));
        let left = sizes_of(&volume);
        drop_crumbs(&mut volume, Before::Stroke, None);
        (left, sizes_of(&volume))
    }

    /// A block with an arm of 3 by 3 out of its side.
    const BLOCK: Block = ([0, 0, 0], [20, 20, 20]);
    const ARM: Block = ([20, 4, 4], [28, 7, 7]);

    /// **What the cut made goes, and what lay loose stays**, though it is as
    /// small and in the very brick the cut went through.
    #[test]
    fn the_end_of_an_arm_goes_and_a_rivet_beside_it_stays() {
        let rivet = ([24, 12, 4], [27, 15, 7]);
        let far = ([90, 90, 90], [93, 93, 93]);
        let (left, stays) = cut_from(&[BLOCK, ARM, rivet, far], ([22, 0, 0], [25, 10, 10]));
        let whole = 8000 + 2 * 9;
        assert_eq!(left, [whole, 27, 27, 27], "the cut is not the one meant");
        assert_eq!(stays, [whole, 27, 27]);
        let mut volume = body_of(&[BLOCK, ARM, rivet, far]);
        volume.begin_stroke();
        volume.clip_convex(&taking(([22, 0, 0], [25, 10, 10])));
        drop_crumbs(&mut volume, Before::Stroke, None);
        assert!(volume.sample_voxel(IVec3::new(25, 13, 5)) < 0.0, "the rivet went");
        assert!(volume.sample_voxel(IVec3::new(91, 91, 91)) < 0.0, "the far rivet went");
    }

    /// A crumb is of 64 voxels at the most, and one of 65 is a piece.
    #[test]
    fn a_crumb_has_at_most_64_voxels() {
        let cut = ([22, 0, 0], [25, 10, 10]);
        let arm = ([20, 4, 4], [29, 8, 8]);
        let (left, stays) = cut_from(&[BLOCK, arm], cut);
        assert_eq!((left[1..].to_vec(), stays.len()), (vec![64], 1));
        let (left, stays) = cut_from(&[BLOCK, arm, ([29, 4, 4], [30, 5, 5])], cut);
        assert_eq!((&left[1..], &stays), (&[65][..], &left));
    }

    /// **A crumb across the corner of eight bricks is one**, and goes; and an
    /// end that goes on past the bricks of the cut is counted to its end, and
    /// stays.
    #[test]
    fn a_crumb_is_counted_across_the_bricks_it_lies_in() {
        let block = ([0, 20, 20], [24, 44, 44]);
        let arm = ([24, 30, 30], [34, 34, 34]);
        let (left, stays) = cut_from(&[block, arm], ([26, 28, 28], [30, 36, 36]));
        assert_eq!((left[1..].to_vec(), stays.len()), (vec![64], 1));
        let long = ([24, 30, 30], [70, 33, 33]);
        let (left, stays) = cut_from(&[block, long], ([26, 28, 28], [30, 36, 36]));
        assert_eq!((&left[1..], &stays), (&[360][..], &left));
        // A wire, small in the brick of the cut and in the one beside it, with a
        // knob on its end in one past that: the cut's own band ends at 30.
        let wire = ([24, 30, 30], [64, 31, 31]);
        let knob = ([64, 28, 28], [69, 33, 33]);
        let (left, stays) = cut_from(&[block, wire, knob], ([26, 28, 28], [28, 32, 32]));
        assert_eq!((&left[1..], &stays), (&[36 + 125][..], &left));
        // As many in each of two bricks as a crumb may have in all.
        let two = ([24, 30, 30], [38, 33, 33]);
        let (left, stays) = cut_from(&[block, two], ([26, 28, 28], [29, 36, 36]));
        assert_eq!((&left[1..], &stays), (&[81][..], &left));
    }

    /// **A crumb in a brick the cut did not write goes too**: what it took lay
    /// on the other side of the face between them.
    #[test]
    fn a_crumb_across_the_face_of_the_cuts_bricks_goes() {
        let blocks = [([0, 0, 0], [20, 20, 20]), ([20, 4, 4], [33, 5, 5])];
        let mut volume = body_of(&blocks);
        volume.begin_stroke();
        volume.clip_convex(&taking(([22, 0, 0], [32, 10, 10])));
        let beyond = BrickCoord::containing(IVec3::new(32, 4, 4));
        assert!(!volume.stroke_bricks().contains(&beyond), "the cut wrote the crumb's brick");
        assert_eq!(sizes_of(&volume), [8002, 1]);
        drop_crumbs(&mut volume, Before::Stroke, None);
        assert_eq!(sizes_of(&volume), [8002]);
        assert!(volume.brick(beyond).is_none(), "the band of the crumb is still there");
    }

    /// **What a crumb was cut from is large**: of 513 voxels and more. Of what
    /// was smaller nothing goes, whether in one brick or across seventeen.
    #[test]
    fn nothing_goes_of_a_piece_that_had_at_most_512_voxels() {
        let (block, nub) = (([0, 0, 0], [8, 8, 8]), ([-1, 0, 0], [0, 1, 1]));
        let cut = ([6, 0, 0], [7, 8, 8]);
        assert_eq!(cut_from(&[block], cut), (vec![384, 64], vec![384, 64]));
        assert_eq!(cut_from(&[block, nub], cut), (vec![385, 64], vec![385]));
        let wire = |long| ([0, 0, 0], [long, 1, 1]);
        assert_eq!(cut_from(&[wire(512)], cut), (vec![505, 6], vec![505, 6]));
        assert_eq!(cut_from(&[wire(513)], cut), (vec![506, 6], vec![506]));
    }

    /// **The largest piece stays though it is a crumb**, so that a cut never
    /// leaves nothing by this, and the others go.
    #[test]
    fn the_largest_piece_stays_whatever_its_size() {
        let ends = [([0, 0, 0], [11, 8, 8]), ([11, 0, 0], [12, 8, 7])];
        let middle = ([1, 0, 0], [11, 8, 8]);
        assert_eq!(cut_from(&ends, middle), (vec![64, 56], vec![64]));
        // One that lay loose already, in a brick far from the cut's, is the
        // largest as well as any.
        let far = ([90, 0, 0], [94, 4, 4]);
        let bar = ([0, 0, 0], [12, 8, 7]);
        assert_eq!(cut_from(&[bar, far], middle), (vec![64, 56, 56], vec![64]));
    }

    /// **A thin body is told by one of its bricks**, and is not walked for its
    /// largest piece: a sheet has none that is solid throughout.
    #[test]
    fn a_brick_with_a_piece_that_is_no_crumb_says_so() {
        let large = |blocks: &[Block]| has_a_large_brick(&body_of(blocks), None);
        assert!(large(&[([0, 0, 0], [100, 100, 1])]), "a sheet");
        assert!(large(&[([-40, -40, -40], [40, 40, 40])]), "a body solid within");
        assert!(large(&[([0, 0, 0], [13, 5, 1])]), "65 voxels");
        assert!(!large(&[([0, 0, 0], [4, 4, 4]), ([10, 0, 0], [14, 4, 4])]), "two of 64");
        assert!(!large(&[([0, 0, 0], [500, 1, 1])]), "a wire of 32 a brick");
    }

    /// **A stop is heard in every walk**, and then nothing is taken.
    #[test]
    fn a_stop_is_heard_and_takes_nothing() {
        let mut volume = body_of(&[BLOCK, ARM]);
        let before = volume.duplicated(IVec3::ZERO);
        volume.begin_stroke();
        volume.clip_convex(&taking(([22, 0, 0], [25, 10, 10])));
        let cut = volume.duplicated(IVec3::ZERO);
        let progress = Progress::default();
        progress.stop();
        let steps = Steps::new(progress.whole(), 1);
        let told = Some((&steps, 0));
        assert!(largest_of(Walk::new(), &volume, told).is_none(), "the walk of it all");
        let held = |coord| before.brick(coord);
        let mut walk = Walk::new();
        let one = vec![BrickCoord::containing(IVec3::ZERO)];
        assert!(walk_on(&mut walk, held, one, SMALL_VOXELS, told).is_none(), "the walk of a piece");
        assert!(drop_crumbs(&mut volume, Before::Stroke, told).is_empty());
        assert_same_bits(&volume, &cut, "stopped");
        assert!(!drop_crumbs(&mut volume, Before::Stroke, None).is_empty(), "there was no crumb");
    }

    /// **A crumb a key joined to what lay loose stays**, and so does one that is
    /// all key.
    #[test]
    fn a_crumb_with_a_part_of_a_loose_piece_or_of_no_piece_stays() {
        let rivet = ([29, 4, 4], [32, 7, 7]);
        let key = ([28, 4, 4], [29, 5, 5]);
        let end = ([25, 4, 4], [28, 7, 7]);
        for (loose, stays) in [(Some(rivet), vec![55]), (None, vec![])] {
            let source = body_of(&[&[BLOCK, ARM][..], loose.as_slice()].concat());
            let mut half = body_of(&[BLOCK, end, key, rivet]);
            assert_eq!(sizes_of(&half)[1..], [55]);
            drop_crumbs(&mut half, Before::Body(&source, &[]), None);
            assert_eq!(sizes_of(&half)[1..], stays, "{loose:?}");
        }
        let mut half = body_of(&[BLOCK, rivet]);
        drop_crumbs(&mut half, Before::Body(&body_of(&[BLOCK]), &[]), None);
        assert_eq!(sizes_of(&half)[1..], [27], "all key");
    }

    /// **What the mask protects stays, and all of it**: the end of an arm that
    /// is there because the mask kept a part of it was kept on purpose.
    #[test]
    fn a_crumb_the_mask_protects_a_part_of_stays_whole() {
        for (byte, stays) in [(255, vec![27]), (128, vec![27]), (127, vec![]), (0, vec![])] {
            let mut volume = body_of(&[BLOCK, ARM]);
            volume.edit_mask(IVec3::new(27, 0, 0), IVec3::new(31, 31, 31), |_, _, _| byte);
            volume.begin_stroke();
            volume.clip_convex(&taking(([22, 0, 0], [25, 10, 10])));
            assert_eq!(sizes_of(&volume)[1..], [27]);
            drop_crumbs(&mut volume, Before::Stroke, None);
            assert_eq!(sizes_of(&volume)[1..], stays, "a mask of {byte}");
        }
    }

    /// Two blocks and a pillar between them. A stud hangs from the upper one
    /// past the middle, one stands on the lower past it, and a rivet floats
    /// below it. A cut across the middle has the end of each stud on the far
    /// side of it from the block it is of.
    const PILLAR: [Block; 6] = [
        ([0, -24, 0], [40, -8, 40]),
        ([0, 8, 0], [40, 24, 40]),
        ([16, -24, 16], [24, 24, 24]),
        ([4, -2, 4], [7, 8, 7]),
        ([33, -8, 4], [36, 3, 7]),
        ([10, -5, 33], [13, -2, 36]),
    ];
    const LOWER: usize = 40 * 40 * 16 + 64 * 9;
    const UPPER: usize = 40 * 40 * 16 + 64 * 7;

    /// The sizes of what is under the middle and over it, once each of the four
    /// cuts has been made there: a line and a drawn shape that take the one and
    /// then the other, a parting and a ring.
    fn cut_across(volume: &Volume) -> [(&'static str, [Vec<usize>; 2]); 4] {
        let plane = ClipPlane { point: Vec3::new(20.0, 0.5, 20.0), normal: Vec3::Y };
        let left = |cutter: Cutter| {
            let mut document = Document::from_volume(volume.duplicated(IVec3::ZERO));
            document.clip_cutters(&[cutter], &[true]);
            sizes_of(document.active_volume())
        };
        let line = [plane, ClipPlane { normal: Vec3::NEG_Y, ..plane }]
            .map(|plane| left(Cutter::Planes(vec![plane])));
        let over = [[-99.0, 0.5], [99.0, 0.5], [99.0, 99.0], [-99.0, 99.0]].map(Vec2::from);
        let frame = Frame::new(Vec3::ZERO, [Vec3::X, Vec3::Y, Vec3::Z]).expect("a frame");
        let shape = [Side::Inside, Side::Outside].map(|side| {
            let sweep = Sweep::new(&over, frame, Projection::Swept, side, None);
            left(Cutter::Sweep(sweep.expect("a shape")))
        });

        let (first, second) =
            volume.parted(&PartPlan { plane, islands: Vec::new(), keys: Vec::new() });
        let part = [sizes_of(&first), sizes_of(&second)];

        let mut document = Document::from_volume(volume.duplicated(IVec3::ZERO));
        let disc = Disc::round(plane.point, plane.normal, 30.0);
        document.sever(document.active(), &disc).expect("severed");
        // What a ring severs in several pieces is a body of each.
        let mut ring = [Vec::new(), Vec::new()];
        for piece in document.bodies().flat_map(|(_, volume)| pieces_of(volume)) {
            ring[usize::from(piece.iter().all(|voxel| voxel.y > 0))].push(piece.len());
        }
        ring.iter_mut().for_each(|sizes| sizes.sort_unstable_by(|a, b| b.cmp(a)));
        [("line", line), ("shape", shape), ("part", part), ("ring", ring)]
    }

    /// **Neither side of a cut has crumbs**, whichever makes it: a parting and a
    /// ring cut have none in the body it was cut from nor in the other.
    #[test]
    fn a_crumb_is_on_neither_side_of_any_cut() {
        for (cut, sizes) in cut_across(&body_of(&PILLAR)) {
            // The studs up to the cut, and the rivet that lay loose.
            assert_eq!(sizes, [vec![LOWER + 9 * 9, 27], vec![UPPER + 9 * 7]], "{cut}");
        }
    }

    /// **A bead that lay loose is cut and not lost**, on either side of any cut:
    /// one of 4 by 4 by 4 and one of 5 by 5 by 5.
    #[test]
    fn nothing_is_lost_of_a_loose_bead_across_any_cut() {
        let beads = [([4, -1, 4], [8, 3, 8]), ([4, -1, 30], [9, 4, 35])];
        let volume = body_of(&[&PILLAR[..3], &beads[..]].concat());
        for (cut, sizes) in cut_across(&volume) {
            assert_eq!(sizes, [vec![LOWER, 50, 32], vec![UPPER, 75, 32]], "{cut}");
        }
    }

    /// **A stud the mask protects a voxel of stays**, in the body on its side,
    /// of a parting and a ring cut, whose halves have no mask to ask.
    #[test]
    fn a_masked_crumb_stays_on_its_side_of_a_parting_and_a_ring_cut() {
        for (byte, stays) in [(255, true), (128, true), (127, false)] {
            let mut volume = body_of(&PILLAR);
            volume.edit_mask(IVec3::new(4, -2, 4), IVec3::new(4, -2, 4), |_, _, _| byte);
            let mut lower = vec![LOWER + 9 * 9, 27];
            lower.extend(stays.then_some(27));
            let [_, _, part, ring] = cut_across(&volume);
            for (cut, sizes) in [part, ring] {
                assert_eq!(sizes, [lower.clone(), vec![UPPER + 9 * 7]], "{cut}, {byte}");
            }
        }
    }

    /// **A crumb with a key in it stays**, in a parting and a ring cut: a chip
    /// with the peg on it, whose socket is in the other body, one with the
    /// socket, and one with an end of a pin's hole. Without its key each goes.
    #[test]
    fn a_crumb_with_a_key_in_it_stays() {
        let peg = KeySpec {
            radius_mm: 1.5,
            depth_mm: 1.5,
            clearance_mm: 0.1,
            wall_mm: 0.3,
            ..KeySpec::peg()
        };
        let pin = KeySpec { kind: KeyKind::PinHole, ..peg };
        // The chip is under the cut, so in the first body where the cut faces up.
        for (spec, deep, normal) in
            [(peg, 2, Vec3::Y), (peg, 4, Vec3::NEG_Y), (pin, 4, Vec3::Y), (pin, 4, Vec3::NEG_Y)]
        {
            let volume = body_of(&[&PILLAR[..3], &[([2, 1 - deep, 2], [6, 8, 6])]].concat());
            let plane = ClipPlane { point: Vec3::new(20.0, 0.5, 20.0), normal };
            let chip = |half: &Volume| {
                let has = |piece: &&FxHashSet<IVec3>| piece.contains(&IVec3::new(2, 0, 2));
                pieces_of(half).iter().find(has).map_or(0, FxHashSet::len) as u64
            };
            let of = format!("{:?}, facing {normal}", spec.kind);

            let mut plan = volume.part_plan(plane, spec);
            assert_eq!(plan.keys.len(), 2, "{of}: the pillar's key and the chip's");
            let (first, second) = volume.parted(&plan);
            let under = if normal.y > 0.0 { &first } else { &second };
            assert!((1..=CRUMB_VOXELS).contains(&chip(under)), "{of}, a part: {}", chip(under));
            let kept = chip(under);
            plan.keys.clear();
            let (first, second) = volume.parted(&plan);
            assert_eq!(chip(if normal.y > 0.0 { &first } else { &second }), 0, "{of}, no key");

            let disc = Disc::round(plane.point, normal, 30.0);
            let keys = volume.plan_keys(&disc, spec);
            assert_eq!(keys.len(), 2, "{of}: the ring's keys");
            for (keys, stays) in [(&keys[..], kept), (&[][..], 0)] {
                let mut document = Document::from_volume(volume.duplicated(IVec3::ZERO));
                document.sever_keyed(document.active(), &disc, keys).expect("severed");
                let held = document.bodies().map(|(_, volume)| chip(volume)).max();
                assert_eq!(held, Some(stays), "{of}, a ring with {} keys", keys.len());
            }
        }
    }

    /// **A speck of mask goes to the body round it**: a split along the mask
    /// leaves no crumb in either half and loses no voxel.
    #[test]
    fn a_split_along_the_mask_gives_a_crumb_to_the_other_half() {
        let mut volume = body_of(&PILLAR);
        crate::testing::mask_where(&mut volume, |at| {
            let speck = |x: f32, y: f32| (at - Vec3::new(x, y, 10.0)).abs().max_element() < 1.5;
            (at.y < 0.5 && !speck(20.0, -16.0) && !speck(20.0, -9.0)) || speck(20.0, 16.0)
        });
        let source = volume.duplicated(IVec3::ZERO);
        let mut document = Document::from_volume(volume);
        document.split_masked(document.active()).expect("split");
        let halves: Vec<&Volume> = document.bodies().map(|(_, volume)| volume).collect();
        assert_eq!(sizes_of(halves[0]), [LOWER + 9 * 11, 27]);
        assert_eq!(sizes_of(halves[1]), [UPPER + 9 * 10]);
        for voxel in pieces_of(&source).into_iter().flatten() {
            let held = [0, 1].map(|half| halves[half].sample_voxel(voxel));
            let value = source.sample_voxel(voxel);
            assert!(
                held == [value, OUTSIDE] || held == [OUTSIDE, value],
                "{voxel} was {value} and is {held:?}"
            );
        }
        // A speck at the face of the lower block, with the band over it.
        for y in -9..-5 {
            let voxel = IVec3::new(20, y, 10);
            assert_eq!(halves[0].sample_voxel(voxel), source.sample_voxel(voxel), "{voxel}");
            assert_eq!(halves[1].sample_voxel(voxel), OUTSIDE, "{voxel}");
        }
    }

    /// **A speck of mask on a small bead goes to the bead**, which is no piece a
    /// cut makes crumbs of; and a bead masked throughout is no speck.
    #[test]
    fn a_speck_of_mask_on_a_loose_bead_goes_to_the_bead() {
        let mut volume = body_of(&[BLOCK, ([40, 0, 0], [45, 5, 5]), ([40, 20, 0], [43, 23, 3])]);
        crate::testing::mask_where(&mut volume, |at| {
            at.x < 10.0 || at.x > 30.0 && (at.x < 41.5 || at.y > 15.0)
        });
        let mut document = Document::from_volume(volume);
        document.split_masked(document.active()).expect("split");
        let halves: Vec<_> = document.bodies().map(|(_, volume)| sizes_of(volume)).collect();
        assert_eq!(halves, [[4000, 27], [4000, 125]]);
    }

    /// **A bead with nothing masked on it stays in its own half**, though it is
    /// as small as a speck and in a brick the split cuts.
    #[test]
    fn a_loose_bead_no_mask_touches_stays_where_it_was() {
        let bead = ([24, 0, 0], [27, 3, 3]);
        let mut volume = body_of(&[BLOCK, bead]);
        crate::testing::mask_where(&mut volume, |at| at.x < 10.0);
        let mut document = Document::from_volume(volume);
        document.split_masked(document.active()).expect("split");
        let halves: Vec<_> = document.bodies().map(|(_, volume)| sizes_of(volume)).collect();
        assert_eq!(halves, [vec![4000], vec![4000, 27]]);
    }

    fn a_block() -> impl Strategy<Value = Block> {
        let side = || prop_oneof![1..5_i32, 1..24_i32];
        ([0..44_i32, 0..44_i32, 0..44_i32], [side(), side(), side()])
            .prop_map(|(first, size)| (first, std::array::from_fn(|axis| first[axis] + size[axis])))
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(96))]

        /// **The crumbs are what a walk of every voxel says they are**, of any
        /// body, cut and mask; nothing else changes but the band round them
        /// that no solid is in reach of; and the undo has it all back.
        #[test]
        fn what_goes_is_the_crumbs_and_their_band(
            blocks in prop::collection::vec(a_block(), 1..9),
            cuts in prop::collection::vec(a_block(), 1..4),
            masked_block in a_block(),
            byte in prop_oneof![Just(0_u8), Just(100), Just(255)],
        ) {
            let mut volume = body_of(&blocks);
            let (first, past) = masked_block;
            volume.edit_mask(first.into(), IVec3::from(past) - 1, |_, _, _| byte);
            let before = volume.duplicated(IVec3::ZERO);
            volume.begin_stroke();
            for cut in cuts {
                volume.clip_convex(&taking(cut));
            }
            let cut = volume.duplicated(IVec3::ZERO);
            let taken = drop_crumbs(&mut volume, Before::Stroke, None);

            let is_solid = |volume: &Volume, voxel| volume.sample_voxel(voxel) < 0.0;
            let protection = |voxel: IVec3| {
                let coord = BrickCoord::containing(voxel);
                let at = voxel - coord.origin();
                let mask = volume.mask();
                let index = crate::brick::brick_index(at.x as usize, at.y as usize, at.z as usize);
                mask.resolve(mask.slab(coord).byte_at(index))
            };
            let pieces = pieces_of(&cut);
            let largest = pieces.first().map_or(0, FxHashSet::len);
            // Which of two as large stays is the walk's to say.
            prop_assume!(largest > 64 || pieces.get(1).is_none_or(|next| next.len() < largest));
            let were = pieces_of(&before);
            let is_crumb = |piece: &FxHashSet<IVec3>| {
                piece.len() <= 64
                    && piece.iter().all(|voxel| !masked(protection(*voxel)))
                    && were.iter().any(|was| was.len() > 512 && !was.is_disjoint(piece))
            };
            let crumbs: FxHashSet<IVec3> =
                pieces.iter().skip(1).filter(|piece| is_crumb(piece)).flatten().copied().collect();
            let reach = |voxel: IVec3| (-4..=4).flat_map(move |z| (-4..=4).flat_map(move |y| {
                (-4..=4).map(move |x| voxel + IVec3::new(x, y, z))
            }));
            let mut wanted: FxHashSet<IVec3> = crumbs.iter().flat_map(|voxel| reach(*voxel)).collect();
            wanted.retain(|voxel| crumbs.contains(voxel)
                || !reach(*voxel).any(|at| is_solid(&cut, at) && !crumbs.contains(&at)));
            for voxel in &wanted {
                let free = crate::mask::free(protection(*voxel));
                let value = cut_voxel(cut.sample_voxel(*voxel), OUTSIDE, free);
                prop_assert_eq!(volume.sample_voxel(*voxel), value, "{} is left", voxel);
            }
            let count: u32 = taken.values().flat_map(|lines| lines.iter()).map(|line| line.count_ones()).sum();
            let stored = |voxel: &&IVec3| cut.brick(BrickCoord::containing(**voxel)).is_some();
            prop_assert_eq!(count as usize, wanted.iter().filter(stored).count());
            prop_assert_eq!(solid_voxels(&volume) + crumbs.len(), solid_voxels(&cut));
            let (differ, _) = crate::testing::voxels_that_differ(&volume, &cut);
            prop_assert!(differ <= wanted.len());

            if let Some(edit) = volume.end_stroke() {
                volume.apply_edit(edit);
            }
            assert_same_bits(&volume, &before, "undone");
        }
    }
}
