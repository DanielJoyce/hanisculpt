// SPDX-License-Identifier: AGPL-3.0-only

//! A region laid onto a body's mask: protection added over it, or taken
//! away (issue 388, stage K3 of `docs/SKETCH.md`).
//!
//! The mask tool's sketched shapes make their region the way the cut's Ctrl
//! does, through [`crate::Volume::cutters_mask`]: a fresh mask holding the
//! region and nothing else, feathered at its edge. Ctrl with the cut swaps
//! that in for the whole mask. The mask tool does not: what was painted
//! before is kept, and the region is laid over it the way the mask brush
//! lays a stroke.
//!
//! - **Add** takes the greater of the two: `max(protection, region)`.
//! - **Erase** takes away what the region holds: `min(protection, 255 -
//!   region)`.
//! - **Soften** blurs the mask under the region, as Shift does under the
//!   mask brush: one pass of the mask card's Blur
//!   ([`crate::MaskFilter::Blur`] at full amount), blended in by the
//!   region, so that where the region is full the voxel is the mean of
//!   the 27 round it and where it is nought nothing changes.
//!
//! Both read and write protection, polarity applied, so they mean the same
//! under Invert or Mask All as without it. Both keep the region's feather:
//! where the region is part way, the result is part way to it, and where it
//! is nought nothing changes, which is why only the region's own bricks are
//! visited.
//!
//! One gesture is one stroke: the bricks it changed are recorded as a
//! stroke's are, and only those, so its undo entry weighs what it changed
//! and not the whole mask.

use glam::IVec3;

use super::{Altered, Volume};
use crate::brick::{BrickCoord, brick_index};
use crate::mask::{MaskBrick, MaskEdit, MaskField, MaskFilter, PROTECTED, UNMASKED};
use crate::undo::StrokeEdit;

/// What a region does to the mask it is laid on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegionOp {
    /// The region's protection is added.
    Add,
    /// The region's protection is taken away.
    Erase,
    /// The mask under the region is blurred.
    Soften,
}

impl RegionOp {
    /// What a voxel at `protection` comes to under a region of `region`,
    /// where one pass of blur makes `blurred` of it. Only
    /// [`RegionOp::Soften`] reads `blurred`.
    #[inline]
    #[must_use]
    pub fn lay(self, protection: u8, region: u8, blurred: u8) -> u8 {
        match self {
            RegionOp::Add => protection.max(region),
            RegionOp::Erase => protection.min(PROTECTED - region),
            RegionOp::Soften => {
                let t = f32::from(region) / f32::from(PROTECTED);
                let (from, to) = (f32::from(protection), f32::from(blurred));
                (from + (to - from) * t).round().clamp(0.0, 255.0) as u8
            }
        }
    }
}

impl Volume {
    /// Lay `region` onto this body's mask by `op`, and hand back the undo
    /// entry, or `None` when no voxel changed: an erase where nothing was
    /// masked, an add where everything already was, or a soften of a mask
    /// that is the same all round.
    ///
    /// `region` is a mask of normal polarity, as
    /// [`crate::Volume::cutters_mask`] makes one. What it changes is marked
    /// for the remesh, since the mask is drawn from a vertex attribute.
    #[contracts::debug_requires(!self.is_recording(), "a region is a gesture of its own")]
    #[contracts::debug_requires(!region.inverted(), "a region is read as protection")]
    #[contracts::debug_ensures(!self.is_recording())]
    pub fn lay_mask_region(&mut self, region: &MaskField, op: RegionOp) -> Option<StrokeEdit> {
        self.begin_stroke();
        let voxel_size = self.voxel_size;
        // Off `self` for the loop, as `edit_mask` takes it: the recorder and
        // the dirty set are fields of the same struct.
        let mut mask = std::mem::take(&mut self.mask);
        // What one pass of blur makes of the mask in the region's own bricks,
        // read before any of it is changed: a voxel of them reads the bricks
        // next to them and no further. Add and Erase read none of it.
        let blurred = match op {
            RegionOp::Soften => {
                let coords: Vec<BrickCoord> = region.brick_coords().collect();
                mask.filtered_at(&coords, MaskFilter::Blur, 1.0)
            }
            RegionOp::Add | RegionOp::Erase => MaskField::default(),
        };
        let blurred_fill = |coord: BrickCoord, protection: u8| match op {
            RegionOp::Soften => blurred.protection_fill(coord),
            RegionOp::Add | RegionOp::Erase => Some(protection),
        };
        let mut changed: Vec<Altered> = Vec::new();
        for coord in region.brick_coords() {
            let slab = region.slab(coord);
            let tiles = match (slab.fill(), mask.protection_fill(coord)) {
                (Some(laid), Some(protection)) => {
                    blurred_fill(coord, protection).map(|soft| (laid, protection, soft))
                }
                _ => None,
            };
            let prior = match tiles {
                // A tile laid on a tile is a tile: no voxel loop. Most of a
                // region is tiles, all of it but the band its edge crosses.
                Some((laid, protection, soft)) => {
                    let next = op.lay(protection, laid, soft);
                    if next == protection {
                        continue;
                    }
                    let stored = mask.resolve(next);
                    let prior = mask.brick(coord).cloned();
                    mask.restore_brick(
                        coord,
                        (stored != UNMASKED).then_some(MaskBrick::Uniform(stored)),
                    );
                    prior
                }
                None => {
                    let origin = coord.origin();
                    let soft = blurred.slab(coord);
                    let edit = |voxel: IVec3, _, protection: u8| {
                        let local = voxel - origin;
                        let index =
                            brick_index(local.x as usize, local.y as usize, local.z as usize);
                        let blurred_here = match op {
                            RegionOp::Soften => blurred.resolve(soft.byte_at(index)),
                            RegionOp::Add | RegionOp::Erase => protection,
                        };
                        op.lay(protection, slab.byte_at(index), blurred_here)
                    };
                    match mask.edit_brick(coord, origin, coord.max_voxel(), voxel_size, &edit) {
                        MaskEdit::Changed(prior) => prior,
                        MaskEdit::Unchanged => continue,
                    }
                }
            };
            changed.push(Altered::of_side(coord, prior.as_ref(), mask.brick(coord)));
            if let Some(recorder) = self.mask_recorder.as_mut() {
                recorder.entry(coord).or_insert(prior);
            }
        }
        self.mask = mask;
        for altered in changed {
            self.mask_altered(altered);
        }
        self.end_stroke()
    }
}

#[cfg(test)]
mod tests {
    use glam::Vec3;
    use proptest::prelude::*;

    use super::*;
    use crate::clip::ClipPlane;
    use crate::testing::Marks;

    const VOXEL: f32 = 0.5;

    fn cell(at: Vec3) -> IVec3 {
        (at / VOXEL).round().as_ivec3()
    }

    /// A ball of 10 mm, and the region on the +X side of x = 2 mm with the
    /// feather Ctrl with the cut has always had, two voxels.
    fn fixture() -> (Volume, MaskField) {
        let mut volume = Volume::new(VOXEL);
        volume.seed_sphere(Vec3::ZERO, 10.0);
        let plane = ClipPlane::new(Vec3::new(2.0, 0.0, 0.0), Vec3::X).unwrap();
        let region = volume.cutter_mask(&[plane], 2.0 * VOXEL);
        (volume, region)
    }

    /// **What a soften reads is the region's bricks** (issue 405): the blur
    /// asked for in some bricks is the whole mask's there, to the bit, a brick
    /// at the edge of the mask and one that holds nothing among them, and
    /// there is none of it elsewhere. Under either polarity.
    #[test]
    fn a_blur_asked_for_in_some_bricks_is_the_whole_ones_there_and_nothing_elsewhere() {
        let (mut volume, region) = fixture();
        volume.lay_mask_region(&region, RegionOp::Add).expect("a mask");
        for inverted in [false, true] {
            volume.mask_mut_unrecorded().set_inverted(inverted);
            let mask = volume.mask();
            let whole = mask.filtered(MaskFilter::Blur, 1.0);
            let mut held: Vec<BrickCoord> = mask.brick_coords().collect();
            held.sort_unstable();
            let mut some: Vec<BrickCoord> = held.iter().copied().step_by(3).collect();
            let beside = BrickCoord(held[0].0 - IVec3::X);
            some.push(beside);
            let part = mask.filtered_at(&some, MaskFilter::Blur, 1.0);
            for &coord in &some {
                let (low, high) = (coord.origin(), coord.max_voxel());
                for z in low.z..=high.z {
                    for y in low.y..=high.y {
                        for x in low.x..=high.x {
                            let at = IVec3::new(x, y, z);
                            assert_eq!(part.at(at), whole.at(at), "{at}, {inverted}");
                        }
                    }
                }
            }
            assert!(part.brick_coords().all(|coord| some.contains(&coord)), "{inverted}");
        }
    }

    /// Every voxel of every brick either mask holds, resolved, in a fixed
    /// order: what the two are, compared whole.
    fn every_voxel(mask: &MaskField, also: &MaskField) -> Vec<(IVec3, u8)> {
        let mut coords: Vec<BrickCoord> = mask.brick_coords().chain(also.brick_coords()).collect();
        coords.sort_by_key(|coord| (coord.0.x, coord.0.y, coord.0.z));
        coords.dedup();
        let mut out = Vec::new();
        for coord in coords {
            let (low, high) = (coord.origin(), coord.max_voxel());
            for z in low.z..=high.z {
                for y in low.y..=high.y {
                    for x in low.x..=high.x {
                        let at = IVec3::new(x, y, z);
                        out.push((at, mask.at(at)));
                    }
                }
            }
        }
        out
    }

    /// Paint a band of half protection across the middle, so that the
    /// region's edge crosses painted and unpainted voxels both.
    fn paint_a_band(volume: &mut Volume) {
        let (low, high) = (cell(Vec3::new(-4.0, -12.0, -12.0)), cell(Vec3::new(4.0, 12.0, 12.0)));
        volume.edit_mask(low, high, |_, _, _| 128);
        volume.mask_mut_unrecorded().collapse();
    }

    /// A soften goes to the mean where the region is full and nowhere where it
    /// is nought, and between the two to the nearest step of the way.
    #[test]
    fn a_soften_goes_all_the_way_under_a_full_region_and_to_the_nearest_step_under_part() {
        let soften = |from, region, mean| RegionOp::Soften.lay(from, region, mean);
        for (from, mean) in [(0, 255), (255, 0), (17, 200), (200, 17)] {
            assert_eq!(soften(from, PROTECTED, mean), mean, "{from} to {mean}, full");
            assert_eq!(soften(from, 0, mean), from, "{from} to {mean}, nought");
        }
        // A fifth of the way, both ways: 0.4 of a step and 0.6 of one.
        assert_eq!((soften(0, 51, 2), soften(0, 51, 3)), (0, 1));
        assert_eq!((soften(3, 51, 1), soften(3, 51, 0)), (3, 2));
    }

    const OPS: [RegionOp; 3] = [RegionOp::Add, RegionOp::Erase, RegionOp::Soften];

    /// Under either polarity, for the ball's middle is the corner of eight
    /// bricks: with the mask inverted, no other test reads across a Y or a Z
    /// face of one.
    #[test]
    fn every_voxel_is_what_the_op_makes_of_it_with_the_region_and_the_blur() {
        for (op, inverted) in OPS.into_iter().flat_map(|op| [(op, false), (op, true)]) {
            let (mut volume, region) = fixture();
            paint_a_band(&mut volume);
            volume.mask_mut_unrecorded().set_inverted(inverted);
            let blurred = volume.mask().filtered(crate::MaskFilter::Blur, 1.0);
            let before = every_voxel(volume.mask(), &region);
            let edit = volume.lay_mask_region(&region, op);
            assert!(edit.is_some(), "{op:?} changed nothing, inverted: {inverted}");
            for (at, was) in before {
                let laid = region.at(at);
                let want = op.lay(was, laid, blurred.at(at));
                assert_eq!(volume.mask().at(at), want, "{op:?} at {at}, inverted: {inverted}");
            }
        }
    }

    /// Soften blurs the band's edge where the region is full, and leaves it
    /// sharp where the region does not reach: the band's edge at x = -4 mm
    /// is outside the region, the one at x = +4 mm inside it.
    #[test]
    fn soften_blurs_the_edge_inside_the_region_and_not_outside() {
        let (mut volume, region) = fixture();
        paint_a_band(&mut volume);
        let edge = |volume: &Volume, x: f32| -> Vec<u8> {
            (-2..=2)
                .map(|step| volume.mask().at(cell(Vec3::new(x, 0.0, 0.0)) + IVec3::X * step))
                .collect()
        };
        let (inside, outside) = (edge(&volume, 4.0), edge(&volume, -4.0));
        volume.lay_mask_region(&region, RegionOp::Soften).expect("the soften changed nothing");
        assert_eq!(edge(&volume, -4.0), outside, "the edge outside the region was softened");
        let softened = edge(&volume, 4.0);
        assert_ne!(softened, inside, "the edge inside the region is as sharp as it was");
        assert!(
            softened.iter().any(|&p| p > UNMASKED && p < 128),
            "nothing between the band and the free side: {softened:?}"
        );
    }

    /// A mask the same all round has nothing to soften: free, a band the
    /// region does not reach the edge of, or Mask All.
    #[test]
    fn soften_of_a_mask_the_same_all_round_changes_nothing() {
        let (mut volume, region) = fixture();
        assert!(volume.lay_mask_region(&region, RegionOp::Soften).is_none(), "free");
        let (mut volume, region) = fixture();
        volume.mask_mut_unrecorded().set_inverted(true);
        assert!(volume.lay_mask_region(&region, RegionOp::Soften).is_none(), "Mask All");
        assert!(volume.mask().protects_everything());
    }

    /// The feather is the region's: across its edge an add rises from what
    /// was painted to the full in the region's own steps, and an erase falls.
    #[test]
    fn the_edge_is_feathered_both_ways() {
        let (mut volume, region) = fixture();
        volume.lay_mask_region(&region, RegionOp::Add);
        let row: Vec<u8> = (0..=12).map(|x| volume.mask().at(IVec3::new(x, 0, 0))).collect();
        assert!(row.windows(2).all(|pair| pair[0] <= pair[1]), "the add is not a ramp: {row:?}");
        assert!(row.iter().any(|&p| p > UNMASKED && p < PROTECTED), "the add is a step: {row:?}");

        let (mut volume, region) = fixture();
        volume.mask_mut_unrecorded().set_inverted(true);
        volume.lay_mask_region(&region, RegionOp::Erase);
        let row: Vec<u8> = (0..=12).map(|x| volume.mask().at(IVec3::new(x, 0, 0))).collect();
        assert!(row.windows(2).all(|pair| pair[0] >= pair[1]), "the erase is not a ramp: {row:?}");
        assert!(row.iter().any(|&p| p > UNMASKED && p < PROTECTED), "the erase is a step: {row:?}");
    }

    #[test]
    fn under_mask_all_an_erase_frees_the_region_and_nothing_else() {
        let (mut volume, region) = fixture();
        volume.mask_mut_unrecorded().set_inverted(true);
        volume.lay_mask_region(&region, RegionOp::Erase).expect("the erase changed nothing");
        assert_eq!(volume.mask().at(cell(Vec3::new(8.0, 0.0, 0.0))), UNMASKED, "in the region");
        assert_eq!(volume.mask().at(cell(Vec3::new(-8.0, 0.0, 0.0))), PROTECTED, "outside it");
        assert!(volume.mask().inverted(), "the polarity was changed");
    }

    #[test]
    fn an_erase_where_nothing_is_masked_and_an_add_where_all_is_change_nothing() {
        let (mut volume, region) = fixture();
        assert!(volume.lay_mask_region(&region, RegionOp::Erase).is_none());
        assert!(volume.mask().is_free(), "an erase of nothing left something behind");

        let (mut volume, region) = fixture();
        volume.mask_mut_unrecorded().set_inverted(true);
        let revision = volume.mask().revision();
        assert!(volume.lay_mask_region(&region, RegionOp::Add).is_none());
        assert!(volume.mask().protects_everything(), "an add onto Mask All undid it");
        assert_eq!(volume.mask().revision(), revision, "an add of nothing was counted");
    }

    /// One entry puts the whole mask back, and putting it back again lays
    /// the region again; the field is not touched by either.
    #[test]
    fn undo_puts_the_mask_back_bit_for_bit_and_leaves_the_field() {
        for op in OPS {
            let (mut volume, region) = fixture();
            paint_a_band(&mut volume);
            let before = every_voxel(volume.mask(), &region);
            let edit = volume.lay_mask_region(&region, op).expect("changed nothing");
            assert_eq!(edit.len(), 0, "{op:?} recorded field bricks");
            assert!(edit.mask_len() > 0);
            let after = every_voxel(volume.mask(), &region);
            let redo = volume.apply_edit(edit);
            assert!(every_voxel(volume.mask(), &region) == before, "{op:?} undone");
            volume.apply_edit(redo);
            assert!(every_voxel(volume.mask(), &region) == after, "{op:?} redone");
        }
    }

    /// Only the bricks the region changed are recorded, so an entry weighs
    /// what it changed: a region laid over a mask that already holds it
    /// records none.
    #[test]
    fn only_changed_bricks_are_recorded() {
        let (mut volume, region) = fixture();
        let first = volume.lay_mask_region(&region, RegionOp::Add).expect("changed nothing");
        assert!(first.mask_len() <= region.brick_coords().count());
        assert!(volume.lay_mask_region(&region, RegionOp::Add).is_none(), "laid twice");
    }

    /// A brick of one value under a brick of one value of region, which is
    /// what most of a region is and what no ball above is wide enough to
    /// have. What each voxel comes to is worked out by hand, under either
    /// polarity, and one entry puts it back.
    #[test]
    fn a_tile_laid_on_a_tile_is_laid_and_put_back() {
        // Painted 120, on its face to a free brick; the free one's side of
        // that face; and the middle of a brick painted 11 a way off.
        let places = [IVec3::splat(16), IVec3::new(31, 16, 16), IVec3::new(32, 16, 16)];
        let places = [places[0], places[1], places[2], IVec3::new(144, 16, 16)];
        let painted = [(0, 120), (4, 11)];
        let mut region = MaskField::default();
        for (x, laid) in [(0, PROTECTED), (1, 100), (4, 200)] {
            region.restore_brick(BrickCoord::new(x, 0, 0), Some(MaskBrick::Uniform(laid)));
        }
        for inverted in [false, true] {
            for (op, want) in [
                (RegionOp::Add, [255, 255, 100, 200]),
                (RegionOp::Erase, [0, 0, 0, 11]),
                // Of the 27 round a voxel on the face, 18 are on its own
                // side: 80, and 40 of which 100 parts in 255 are 15.7.
                (RegionOp::Soften, [120, 80, 16, 11]),
            ] {
                let mut volume = Volume::new(VOXEL);
                let mask = volume.mask_mut_unrecorded();
                mask.set_inverted(inverted);
                // Every brick a blur reads, as an inverted mask is
                // protected where nothing is stored.
                for index in 0..7 * 3 * 3 {
                    let at = IVec3::new(index % 7, index / 7 % 3, index / 21) - IVec3::ONE;
                    let here = painted.iter().find(|(x, _)| at == IVec3::X * *x);
                    let stored = mask.resolve(here.map_or(UNMASKED, |(_, paint)| *paint));
                    let brick = (stored != UNMASKED).then_some(MaskBrick::Uniform(stored));
                    mask.restore_brick(BrickCoord(at), brick);
                }
                let read = |volume: &Volume| places.map(|at| volume.mask().at(at));
                let was = read(&volume);
                let mut drawn_again = Vec::new();
                volume.take_dirty(&mut drawn_again);
                drawn_again.clear();
                let edit = volume.lay_mask_region(&region, op).expect("changed nothing");
                assert_eq!(read(&volume), want, "{op:?}, inverted {inverted}");
                volume.take_dirty(&mut drawn_again);
                for (index, at) in places.into_iter().enumerate() {
                    assert!(
                        was[index] == want[index]
                            || drawn_again.contains(&BrickCoord::containing(at)),
                        "{op:?}, inverted {inverted}: {at} changed and is not drawn again"
                    );
                }
                volume.apply_edit(edit);
                assert_eq!(read(&volume), [120, 120, 0, 11], "{op:?}, inverted {inverted}, undone");
            }
        }
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(96))]

        /// For any painted value, any plane and any of the three, every
        /// voxel is what [`RegionOp::lay`] makes of it, under either
        /// polarity, and the bricks that read what it changed are marked,
        /// and no others.
        ///
        /// The ball's middle is on the face between two bricks, one painted
        /// and one not, so that the blur is read across it. The eight bricks
        /// round a corner are
        /// `every_voxel_is_what_the_op_makes_of_it_with_the_region_and_the_blur`'s:
        /// here a case costs what its bricks do.
        #[test]
        fn every_voxel_is_laid_for_any_plane_and_paint(
            paint in 0u8..=255,
            inverted in any::<bool>(),
            which in 0usize..3,
            normal in (-1.0f32..1.0, -1.0f32..1.0, -1.0f32..1.0),
            offset in -6.0f32..6.0,
        ) {
            let normal = Vec3::new(normal.0, normal.1, normal.2);
            prop_assume!(normal.length() > 0.1);
            let mut volume = Volume::new(VOXEL);
            let middle = Vec3::new(0.0, 8.0, 8.0);
            volume.seed_sphere(middle, 6.0);
            let (low, high) = (Vec3::splat(-7.0), Vec3::new(0.0, 7.0, 7.0));
            let (low, high) = (cell(middle + low), cell(middle + high));
            volume.edit_mask(low, high, |_, _, _| paint);
            volume.mask_mut_unrecorded().set_inverted(inverted);
            let plane = ClipPlane::new(middle + normal.normalize() * offset, normal).unwrap();
            let region = volume.cutter_mask(&[plane], 2.0 * VOXEL);
            let op = OPS[which];
            // Add and Erase read nothing of the blur, and it is most of
            // what a case costs (issue 195).
            let blurred = (op == RegionOp::Soften)
                .then(|| volume.mask().filtered(crate::MaskFilter::Blur, 1.0));
            let before = every_voxel(volume.mask(), &region);
            let mut marks = Marks::of(&mut volume);
            volume.lay_mask_region(&region, op);
            marks.hold(&mut volume, "a region of mask");
            for (at, was) in before {
                let soft = blurred.as_ref().map_or(0, |blurred| blurred.at(at));
                let want = op.lay(was, region.at(at), soft);
                prop_assert_eq!(volume.mask().at(at), want, "{:?} at {}", op, at);
            }
        }
    }
}
