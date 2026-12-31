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
//! [`crate::split`] joins them and counts them, **that the cut made**: one with
//! a voxel that touches one the cut took. A cut only takes, so a piece that is
//! by itself now and was not before had what joined it taken from beside it,
//! and a piece no cut reached touches nothing that was taken. A rivet that lay
//! loose already stays. The largest piece of a body stays whatever its size,
//! so that a cut leaves nothing only where it took everything, and so does a
//! piece with a voxel the mask protects: it is there because the mask kept it.
//!
//! # Not the whole body
//!
//! The bricks the cut changed are walked and the ones beside them
//! ([`crate::split::Walk`]), and from there only what a piece that is still
//! small goes on into. A piece that small ends within a few bricks, so what is
//! walked goes by the cut and not by the body, and nothing gives up on a large
//! one.
//!
//! # Where a cut makes two bodies
//!
//! A parting and a ring cut drop a crumb from both: handed to the other body
//! it would be a bump past the face that is to lie flat against this one. A
//! split along the mask takes nothing away, and there a crumb is a speck of
//! mask, so it goes to the body round it ([`give`]).

use glam::IVec3;
use rayon::prelude::*;
use rustc_hash::{FxHashMap, FxHashSet};

use crate::brick::{BRICK_DIM, Brick, BrickCoord, OUTSIDE};
use crate::cavity::DIRECTIONS;
use crate::clip::cut_voxel;
use crate::mask::{MaskField, masked};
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

/// What a body held before the cut.
#[derive(Clone, Copy)]
pub(super) enum Before<'a> {
    /// What the open stroke found.
    Stroke,
    /// What this body holds, which it was cut from.
    Body(&'a Volume),
}

impl Before<'_> {
    fn brick<'b>(&'b self, volume: &'b Volume, coord: BrickCoord) -> Option<&'b Brick> {
        match self {
            Before::Stroke => volume.brick_before_stroke(coord),
            Before::Body(body) => body.brick(coord),
        }
    }

    /// The bricks the cut changed, those it emptied with them.
    fn changed(&self, volume: &Volume) -> Vec<BrickCoord> {
        match self {
            Before::Stroke => volume.stroke_bricks(),
            Before::Body(body) => (body.brick_coords())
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
pub(super) fn drop_crumbs(volume: &mut Volume, before: Before<'_>) -> Voxels {
    let crumbs = crumbs_of(volume, before);
    if crumbs.is_empty() {
        return crumbs;
    }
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

/// The voxels of the small pieces in one brick, each with its piece, and what
/// was found of the pieces there.
#[derive(Default)]
struct Found {
    voxels: Vec<(u32, usize)>,
    /// Those that touch a voxel the cut took.
    made: FxHashSet<u32>,
    /// Those the mask protects a voxel of.
    kept: FxHashSet<u32>,
}

/// The voxels of every crumb.
fn crumbs_of(volume: &Volume, before: Before<'_>) -> Voxels {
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
    let (piece_of, voxels) = walk_on(&mut walk, volume, more);
    let small = |label: usize| voxels[piece_of[label] as usize] <= CRUMB_VOXELS;
    let found: Vec<(BrickCoord, Found)> = (0..walk.coords.len())
        .into_par_iter()
        .filter(|index| walk.labels_of(*index).any(small))
        .map_init(Scratch::default, |scratch, index| {
            let (coord, first) = (walk.coords[index], walk.labels_of(index).start);
            let piece = |label: u16| {
                let label = first + usize::from(label);
                small(label).then(|| piece_of[label])
            };
            (coord, found_in(volume, before, coord, piece, scratch))
        })
        .collect();
    let mut crumbs: FxHashSet<u32> =
        found.iter().flat_map(|(_, found)| &found.made).copied().collect();
    for (_, found) in &found {
        crumbs.retain(|piece| !found.kept.contains(piece));
    }
    if crumbs.is_empty() {
        return Voxels::default();
    }

    let throughout = |coord| matches!(volume.brick(coord), Some(Brick::Uniform(d)) if *d < 0.0);
    let large =
        voxels.iter().any(|voxels| *voxels > CRUMB_VOXELS) || volume.brick_coords().any(throughout);
    if !large && let Some(largest) = largest_of(walk, volume) {
        // The labels of what was walked first stand.
        crumbs.remove(&largest);
    }
    found
        .into_iter()
        .filter_map(|(coord, found)| {
            let mut lines = none();
            for (_, index) in found.voxels.iter().filter(|(piece, _)| crumbs.contains(piece)) {
                lines[index / BRICK_DIM] |= 1 << (index % BRICK_DIM);
            }
            lines.iter().any(|line| *line != 0).then_some((coord, lines))
        })
        .collect()
}

/// Take in `more`, and then what the pieces that are still small go on into,
/// until each is whole or is no crumb. See [`Walk::pieces`].
fn walk_on(walk: &mut Walk, volume: &Volume, mut more: Vec<BrickCoord>) -> (Vec<u32>, Vec<u64>) {
    loop {
        walk.take_in(volume, more, None);
        let (piece_of, voxels) = walk.pieces();
        more = walk.goes_on_into(volume, |label| voxels[piece_of[label] as usize] <= CRUMB_VOXELS);
        if more.is_empty() {
            return (piece_of, voxels);
        }
    }
}

/// The largest piece of a body with no large one, the first of those that are
/// as large. It is all walked, and a body of crumbs is no large one.
fn largest_of(mut walk: Walk, volume: &Volume) -> Option<u32> {
    let mut rest: Vec<BrickCoord> =
        volume.brick_coords().filter(|coord| !walk.has(*coord)).collect();
    rest.sort_unstable();
    walk.take_in(volume, rest, None);
    let (_, voxels) = walk.pieces();
    let largest = voxels.iter().copied().max().filter(|most| *most > 0)?;
    voxels.iter().position(|voxels| *voxels == largest).map(|piece| piece as u32)
}

/// What there is of the small pieces in the brick at `coord`: `piece` says
/// which one a label of the brick is of, if it is small.
fn found_in(
    volume: &Volume,
    before: Before<'_>,
    coord: BrickCoord,
    piece: impl Fn(u16) -> Option<u32>,
    scratch: &mut Scratch,
) -> Found {
    let mut found = Found::default();
    let Some(Brick::Dense(values)) = volume.brick(coord) else {
        return found;
    };
    label_dense(values, scratch);
    let is_solid = |brick: Option<&Brick>, local: IVec3| {
        brick.is_some_and(|brick| {
            brick.get(local.x as usize, local.y as usize, local.z as usize) < 0.0
        })
    };
    let (was, is) = (before.brick(volume, coord), volume.brick(coord));
    let mask: Option<&MaskField> = (!volume.mask().is_free()).then(|| volume.mask());
    let protected = |index: usize| {
        mask.is_some_and(|mask| masked(mask.resolve(mask.slab(coord).byte_at(index))))
    };
    let last = BRICK_DIM as i32 - 1;
    for (index, label) in scratch.labels.iter().enumerate() {
        let Some(piece) = (*label != NO_LABEL).then(|| piece(*label)).flatten() else {
            continue;
        };
        found.voxels.push((piece, index));
        if protected(index) {
            found.kept.insert(piece);
        }
        let dim = BRICK_DIM;
        let local = IVec3::new(
            (index % dim) as i32,
            (index / dim % dim) as i32,
            (index / dim / dim) as i32,
        );
        let taken = DIRECTIONS.iter().any(|step| {
            let beside = local + step;
            if beside.min_element() >= 0 && beside.max_element() <= last {
                return is_solid(was, beside) && !is_solid(is, beside);
            }
            let other = BrickCoord(coord.0 + step);
            let beside = beside & IVec3::splat(last);
            is_solid(before.brick(volume, other), beside) && !is_solid(volume.brick(other), beside)
        });
        if taken {
            found.made.insert(piece);
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use glam::Vec3;
    use proptest::prelude::*;

    use super::*;
    use crate::body::Document;
    use crate::brick::INSIDE;
    use crate::clip::ClipPlane;
    use crate::part::PartPlan;
    use crate::sever::Disc;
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
        drop_crumbs(&mut volume, Before::Stroke);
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
        drop_crumbs(&mut volume, Before::Stroke);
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
        drop_crumbs(&mut volume, Before::Stroke);
        assert_eq!(sizes_of(&volume), [8002]);
        assert!(volume.brick(beyond).is_none(), "the band of the crumb is still there");
    }

    /// **The largest piece stays though it is a crumb**, so that a cut never
    /// leaves nothing by this, and the others go.
    #[test]
    fn the_largest_piece_stays_whatever_its_size() {
        let bar = ([0, 0, 0], [12, 3, 3]);
        assert_eq!(cut_from(&[bar], ([7, 0, 0], [8, 3, 3])), (vec![63, 36], vec![63]));
        // One that lay loose already, in a brick far from the cut's, is the
        // largest as well as any.
        let far = ([90, 0, 0], [94, 4, 4]);
        assert_eq!(cut_from(&[bar, far], ([7, 0, 0], [8, 3, 3])), (vec![64, 63, 36], vec![64]));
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
            drop_crumbs(&mut volume, Before::Stroke);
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

    /// **A parting's halves and a ring cut's bodies have no crumbs**, neither
    /// the one it was cut from nor the one it was left with.
    #[test]
    fn a_crumb_is_of_neither_body_of_a_parting_or_a_ring_cut() {
        let volume = body_of(&PILLAR);
        // The studs up to the cut, and the rivet that lay loose.
        let (lower, upper) = ([LOWER + 9 * 9, 27], [UPPER + 9 * 7]);
        let plane = ClipPlane { point: Vec3::new(20.0, 0.5, 20.0), normal: Vec3::Y };
        let (first, second) =
            volume.parted(&PartPlan { plane, islands: Vec::new(), keys: Vec::new() });
        assert_eq!((sizes_of(&first), sizes_of(&second)), (lower.to_vec(), upper.to_vec()));

        let mut document = Document::from_volume(volume);
        let disc = Disc::round(plane.point, plane.normal, 30.0);
        document.sever(document.active(), &disc).expect("severed");
        let mut sizes: Vec<_> = document.bodies().map(|(_, volume)| sizes_of(volume)).collect();
        sizes.sort_unstable();
        let mut wanted = [lower.to_vec(), upper.to_vec()];
        wanted.sort_unstable();
        assert_eq!(sizes, wanted);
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
            let taken = drop_crumbs(&mut volume, Before::Stroke);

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
            let is_crumb = |piece: &FxHashSet<IVec3>| {
                piece.len() <= 64
                    && piece.iter().all(|voxel| !masked(protection(*voxel)))
                    && piece.iter().any(|voxel| DIRECTIONS.iter().any(|step| {
                        is_solid(&before, *voxel + step) && !is_solid(&cut, *voxel + step)
                    }))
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
