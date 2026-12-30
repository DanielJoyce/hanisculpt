// SPDX-License-Identifier: AGPL-3.0-only

//! Rebuilding the volume at a different voxel size.
//!
//! Resolution is uniform and fixed across the whole volume, which is what keeps
//! the sculpt loop simple and its cost predictable. The price is that getting
//! finer detail is not something a brush can do: the entire field has to be
//! resampled onto a finer lattice. That is a deliberate, explicit operation, the
//! same model Nomad's voxel remesher uses.
//!
//! # Two things that are easy to get wrong
//!
//! Distance values are stored in voxels, not world units, so they have to be
//! rescaled by the ratio of the two voxel sizes. Copying them across unchanged
//! would move the surface.
//!
//! Sampling every voxel of every brick in the new bounding box would take
//! minutes on a large model. Only what has surface in it is worked out, which
//! is `crate::rebuild`'s, for this and for [`Volume::warped`]. What is here is
//! where a voxel comes from and what its value becomes.

use glam::{IVec3, Vec3};

use crate::brick::BRICK_VOXELS;
use crate::progress::{Progress, Steps};
use crate::rebuild::{Along, Gathered, Placed, by_rows};
use crate::region::floor_parts;
use crate::tally::{self, Grid, Part};
use crate::volume::Volume;

/// The coarsest voxel a document is offered, in millimetres.
pub const COARSEST_VOXEL_MM: f32 = 2.0;

/// A field on a lattice of another size, each voxel where it was.
pub(crate) struct Resized {
    pub from: f32,
    pub to: f32,
}

impl Placed for Resized {
    #[inline(always)]
    fn from(&self, voxel: IVec3) -> Vec3 {
        voxel.as_vec3() * self.to
    }

    fn bounds(&self, lo: IVec3, hi: IVec3) -> (Vec3, Vec3) {
        (self.from(lo), self.from(hi))
    }

    /// Exactly: where a voxel is read rises with the voxel, rounding and all,
    /// so the first and the last are read furthest out.
    fn reads(&self, lo: IVec3, hi: IVec3) -> (IVec3, IVec3) {
        let voxel = |new| (self.from(new) / self.from).floor().as_ivec3();
        (voxel(lo), voxel(hi) + IVec3::ONE)
    }

    /// Values are in voxels, so shrinking the voxel size stretches them.
    #[inline(always)]
    fn becomes(&self, read: f32) -> f32 {
        read * (self.from / self.to)
    }

    fn fill(&self, origin: IVec3, old: &Gathered<'_>, data: &mut [f32; BRICK_VOXELS]) {
        let along: [Along; 3] = std::array::from_fn(|axis| {
            std::array::from_fn(|step| {
                let at = self.from(origin + IVec3::splat(step as i32)) / old.voxel_size;
                let (whole, floored) = floor_parts(at[axis]);
                (whole, at[axis] - floored)
            })
        });
        by_rows(self, &along, old.region, data);
    }
}

/// What a full brick of the old field, of its mask and of a layer's paint is
/// counted as in a resample.
///
/// About how long each takes to half the voxel, which is what "finer" asks for
/// and the only one long enough to be watched: 54, 37 and 33 microseconds, by
/// timers round the three in `what_the_operations_take` (`docs/PERFORMANCE.md`).
/// Coarser, the field costs the most of the three too, and all of it is soon
/// over.
const FIELD_BRICK: usize = 3;
const MASK_BRICK: usize = 2;
const PAINT_BRICK: usize = 2;

/// What one body's resample is counted as. Each part is told a brick at a time.
#[derive(Debug, Clone, Copy)]
struct Weights {
    field: usize,
    mask: usize,
    paint: usize,
}

impl Weights {
    fn of(volume: &Volume) -> Self {
        let stats = volume.stats();
        Self {
            // One more, so that an empty body is still a step.
            field: stats.dense_bricks * FIELD_BRICK + 1,
            mask: stats.mask_dense_bricks * MASK_BRICK,
            paint: stats.paint_dense_bricks * PAINT_BRICK,
        }
    }

    fn total(self) -> usize {
        self.field + self.mask + self.paint
    }
}

impl Volume {
    /// How many steps [`Volume::resampled_telling`] tells for this body.
    pub(crate) fn resample_steps(&self) -> usize {
        Weights::of(self).total()
    }

    /// Rebuild this volume at a different voxel size.
    ///
    /// Cost is proportional to the surface, not to the bounding box: empty and
    /// solid regions are recognised from the brick structure and cost nothing.
    /// The work that remains runs across every core.
    pub fn resampled(&self, voxel_size: f32) -> Volume {
        let progress = Progress::default();
        self.resampled_telling(voxel_size, &Steps::new(progress.whole(), self.resample_steps()))
            .expect("nobody stopped it")
    }

    /// [`Volume::resampled`], telling `steps` the body's
    /// [`Volume::resample_steps`] as it goes. `None` if it was stopped.
    pub(crate) fn resampled_telling(&self, voxel_size: f32, steps: &Steps) -> Option<Volume> {
        assert!(voxel_size > 0.0, "voxel size must be positive");
        let _visiting = tally::during(Part::Visiting(Grid::Field));

        let weights = Weights::of(self);

        let mut resampled = self.made_into(voxel_size);
        // Before the empty-field return, not after it: a mask can protect empty
        // space -- that is what stops Draw growing material there -- so a body
        // with no bricks at all can still have one to carry.
        {
            let _visiting = tally::during(Part::Visiting(Grid::Mask));
            let told = Some((steps, weights.mask));
            resampled.replace_mask(self.mask().resampled(self.voxel_size(), voxel_size, told));
        }
        {
            let _visiting = tally::during(Part::Visiting(Grid::Paint));
            resampled.carry_layers_from(self, |paint| {
                // Each layer its own part of the body's paint.
                let told = Some((steps, paint.dense_bricks() * PAINT_BRICK));
                paint.resampled(self.voxel_size(), voxel_size, told)
            });
        }
        let Some((world_min, world_max)) = self.world_bounds() else {
            steps.step(weights.field);
            return steps.goes_on().then_some(resampled);
        };

        let placed = Resized { from: self.voxel_size(), to: voxel_size };
        self.rebuild_into(
            &mut resampled,
            (world_min, world_max),
            &placed,
            Some((steps, weights.field)),
        );
        steps.goes_on().then_some(resampled)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brick::{Brick, BrickCoord, INSIDE};
    use crate::paint::field::tone;
    use crate::{Brush, BrushDirection, BrushKind, BrushScratch, Stamp};

    const RADIUS: f32 = 20.0;

    fn sphere(voxel_size: f32) -> Volume {
        let mut volume = Volume::new(voxel_size);
        volume.seed_sphere(Vec3::ZERO, RADIUS);
        volume
    }

    /// Where the surface actually sits along an axis, found by walking outward.
    fn measured_radius(volume: &Volume) -> f32 {
        let step = volume.voxel_size() * 0.1;
        let mut last = 0.0;
        for index in 0..20_000 {
            let t = index as f32 * step;
            if volume.sample_world(Vec3::new(t, 0.0, 0.0)) >= 0.0 {
                return last;
            }
            last = t;
        }
        last
    }

    /// A ball with a mask over half of it and paint on two layers.
    fn with_a_mask_and_two_layers() -> Volume {
        let mut volume = sphere(1.0);
        let coords: Vec<BrickCoord> = volume.brick_coords().collect();
        for layer in 0..2 {
            if layer == 1 {
                volume.add_layer("second", crate::paint::layers::Blend::Normal);
            }
            volume.begin_stroke();
            for coord in &coords {
                let (lo, hi) = (coord.origin(), coord.max_voxel());
                volume.edit_paint(lo, hi, |cell, _, _, _| [cell.x as u8, layer, 9, 255]);
            }
            volume.end_stroke();
        }
        volume.begin_stroke();
        for coord in &coords {
            volume.edit_mask(coord.origin(), coord.max_voxel(), |cell, _, _| {
                (cell.x * 8).clamp(0, 255) as u8
            });
        }
        volume.end_stroke();
        volume
    }

    /// Neither less nor more than its share: less would leave the reading short
    /// at the end, and more would have it done before the work is.
    #[test]
    fn each_part_of_a_resample_tells_the_whole_of_its_share() {
        let body = with_a_mask_and_two_layers();
        let weights = Weights::of(&body);
        let stats = body.stats();
        assert!(weights.mask > 0 && stats.paint_dense_bricks > stats.dense_bricks, "{stats:?}");
        // Counted against a million, a part that tells too much shows as well.
        let told = |work: &dyn Fn(&Steps)| {
            let progress = Progress::default();
            let steps = Steps::new(progress.whole(), 1_000_000);
            work(&steps);
            steps.done()
        };
        for to in [0.5, 2.0] {
            let all = told(&|steps| drop(body.resampled_telling(to, steps)));
            assert_eq!(all, weights.total(), "to {to}");
            let mask = told(&|steps| {
                body.mask().resampled(1.0, to, Some((steps, weights.mask)));
            });
            assert_eq!(mask, weights.mask, "the mask, to {to}");
        }
        // A mask may be all there is.
        let mut empty = Volume::new(1.0);
        empty.mask_mut_unrecorded().write(IVec3::ZERO, 200);
        let all = told(&|steps| drop(empty.resampled_telling(0.5, steps)));
        assert_eq!(all, Weights::of(&empty).total(), "a body with no field");
    }

    /// A stop is heard in every part, at whatever point it comes: the body is
    /// not made, and no more is done than the pieces that were in hand, one a
    /// thread. Each part begun after the stop does none of its own.
    #[test]
    fn a_stop_is_heard_in_every_part_of_a_resample() {
        const THREADS: usize = 4;
        let body = with_a_mask_and_two_layers();
        let weights = Weights::of(&body);
        for at in [1, 100, 200, 300, 450, 600, 700, 800, 900, 990] {
            let progress = Progress::that_stops_at(at);
            let steps = Steps::new(progress.whole(), weights.total());
            let stopped =
                crate::testing::on_threads(THREADS, || body.resampled_telling(0.5, &steps));
            assert!(stopped.is_none(), "stopped at {at}");
            let past = progress.told_past_the_stop();
            assert!(past <= THREADS, "stopped at {at}, and {past} pieces were told after");
        }
        let stopped = Progress::default();
        stopped.stop();
        let steps = Steps::new(stopped.whole(), weights.total());
        drop(body.mask().resampled(1.0, 0.5, Some((&steps, weights.mask))));
        drop(body.paint().resampled(1.0, 0.5, Some((&steps, weights.paint))));
        let placed = Resized { from: 1.0, to: 0.5 };
        let bounds = body.world_bounds().expect("a ball");
        body.rebuild_into(&mut Volume::new(0.5), bounds, &placed, Some((&steps, weights.field)));
        assert_eq!(steps.done(), 0, "a part went on after the stop");
    }

    /// The detail button rebuilds the field on a new lattice, and the mask has
    /// to arrive at the same WORLD point rather than the same voxel index.
    ///
    /// Dropping it there would be silent: the resample already clears the undo
    /// history, so there is nothing to press to get the protection back.
    #[test]
    fn resampling_carries_the_mask_to_the_same_world_point() {
        use crate::{PROTECTED, UNMASKED};
        use glam::IVec3;

        let mut coarse = sphere(1.0);
        let world = Vec3::new(RADIUS, 0.0, 0.0);
        let cell = (world / coarse.voxel_size()).round().as_ivec3();
        coarse.mask_mut_unrecorded().write(cell, PROTECTED);

        let fine = coarse.resampled(0.5);

        let fine_cell = (world / 0.5).round().as_ivec3();
        assert_eq!(fine.voxel_size(), 0.5, "the fixture did not resample");
        assert_eq!(
            fine.mask().at(fine_cell),
            PROTECTED,
            "the mask is not on the world point it was painted on"
        );
        assert_eq!(
            fine.mask().at(fine_cell + IVec3::new(0, 0, 40)),
            UNMASKED,
            "the mask spread across the model"
        );
    }

    #[test]
    fn resampling_carries_the_paint_to_the_same_world_point() {
        use crate::paint::field::BARE;
        use glam::IVec3;

        let mut coarse = sphere(1.0);
        let world = Vec3::new(RADIUS, 0.0, 0.0);
        let cell = (world / coarse.voxel_size()).round().as_ivec3();
        coarse.paint_mut().write(cell, tone(3));

        let fine = coarse.resampled(0.5);

        let fine_cell = (world / 0.5).round().as_ivec3();
        assert_eq!(
            fine.paint().at(fine_cell),
            tone(3),
            "the paint is not on the world point it was on"
        );
        assert_eq!(fine.paint().at(fine_cell + IVec3::new(0, 0, 40)), BARE, "the paint spread");
    }

    /// Past a 2x refinement the destination cells that round back to a
    /// brick's last source cell run half a ratio past its scaled box, and a
    /// footprint padded by one voxel dropped them -- mask and paint alike.
    #[test]
    fn a_fine_resample_keeps_the_mask_and_paint_on_a_bricks_far_face() {
        use glam::IVec3;

        let mut coarse = Volume::new(1.0);
        coarse.mask_mut_unrecorded().write(IVec3::new(63, 0, 0), 200);
        coarse.paint_mut().write(IVec3::new(63, 0, 0), tone(3));
        let fine = coarse.resampled(0.104);
        // 608 * 0.104 = 63.2, which rounds to source cell 63.
        let far = IVec3::new(608, 0, 0);
        assert_eq!(fine.mask().at(far), 200, "the mask fell off the brick's far face");
        assert_eq!(fine.paint().at(far), tone(3), "the paint fell off the brick's far face");
    }

    /// A mask over empty space is real -- it is what stops Draw growing
    /// material there -- so a body with no bricks at all can still have one to
    /// carry, and the early return for an empty field must not drop it.
    #[test]
    fn resampling_an_empty_body_still_carries_its_mask() {
        use crate::PROTECTED;

        let mut empty = Volume::new(1.0);
        empty.mask_mut_unrecorded().write(IVec3::new(4, 4, 4), PROTECTED);
        assert_eq!(empty.brick_count(), 0, "the fixture must hold no geometry");

        let fine = empty.resampled(0.5);
        assert_eq!(fine.mask().at(IVec3::new(8, 8, 8)), PROTECTED);
    }

    /// Mask All is a polarity bit over an EMPTY brick map, so for that state the
    /// bit is the entire mask and a resample that copies no bricks carries
    /// nothing else -- and the resample clears the undo history, so losing it
    /// leaves nothing to press to get the protection back.
    ///
    /// The reading assertion is the load-bearing one: `inverted()` pins the
    /// current representation, but `at()` on a cell nothing ever wrote is what
    /// still holds if the bool is ever refactored away.
    #[test]
    fn resampling_carries_mask_all_even_though_it_moves_no_brick() {
        use crate::PROTECTED;

        let mut coarse = sphere(1.0);
        coarse.mask_mut_unrecorded().set_inverted(true);
        assert_eq!(coarse.mask().map_bytes(), 0, "Mask All must store no bricks at all");

        let fine = coarse.resampled(0.5);

        assert_eq!(fine.voxel_size(), 0.5, "the fixture did not resample");
        assert!(fine.mask().inverted(), "the resample dropped the mask's polarity");
        assert_eq!(
            fine.mask().at(IVec3::new(-317, 44, 900)),
            PROTECTED,
            "a body that was fully masked came back sculptable"
        );
    }

    #[test]
    fn resampling_finer_keeps_the_surface_where_it_was() {
        // The mistake this guards against: values are stored in voxels, so
        // copying them across without rescaling moves the surface.
        let coarse = sphere(1.0);
        let before = measured_radius(&coarse);

        let fine = coarse.resampled(0.25);
        let after = measured_radius(&fine);

        assert!(
            (after - before).abs() < 1.0,
            "the surface moved from {before} to {after} when resampled"
        );
        assert!((after - RADIUS).abs() < 1.0, "and it should still be near {RADIUS}, got {after}");
        assert_eq!(fine.voxel_size(), 0.25);
    }

    #[test]
    fn resampling_finer_gives_more_detail_and_stays_watertight() {
        let coarse = sphere(1.0);
        let (_, coarse_report) = coarse.export_mesh();

        let fine = coarse.resampled(0.4);
        let (_, fine_report) = fine.export_mesh();

        assert!(
            fine_report.triangles > coarse_report.triangles * 3,
            "expected far more triangles: {} against {}",
            fine_report.triangles,
            coarse_report.triangles
        );
        assert!(
            fine_report.is_printable(),
            "a resampled model must still print: {}",
            fine_report.summary()
        );
    }

    #[test]
    fn resampling_coarser_works_too() {
        let fine = sphere(0.5);
        let coarse = fine.resampled(2.0);
        let (_, report) = coarse.export_mesh();

        assert!(report.is_printable(), "{}", report.summary());
        assert!((measured_radius(&coarse) - RADIUS).abs() < 2.5);
    }

    #[test]
    fn a_sculpted_feature_survives_the_resample() {
        // Detail that a brush put there has to come through, or the operation
        // would quietly throw away the user's work.
        let mut volume = sphere(0.5);
        let mut scratch = BrushScratch::new();
        let brush = Brush { kind: BrushKind::Draw, radius: 4.0, strength: 0.9, ..Brush::default() };
        let at = Vec3::new(0.0, RADIUS, 0.0);
        let normal = volume.gradient_world(at);
        for _ in 0..6 {
            brush.apply(&mut volume, &Stamp::new(at, normal, BrushDirection::Add), &mut scratch);
        }

        let bump_before = volume.sample_world(at);
        let resampled = volume.resampled(0.25);
        let bump_after = resampled.sample_world(at);

        // Both are inside the added material, and in the same place.
        assert!(bump_before < 0.0, "the brush should have added material: {bump_before}");
        assert!(bump_after < 0.0, "the added material did not survive the resample: {bump_after}");
    }

    #[test]
    fn the_interior_stays_tiles_rather_than_becoming_dense() {
        // Resampling a solid ball must not allocate its whole inside. Without
        // the structural shortcut this is what would blow the memory budget.
        //
        // The source has to be several bricks across for there to be an interior
        // at all: at a 1 mm voxel a 20 mm ball is barely more than one brick
        // wide, and every brick of it is shell.
        let source = sphere(0.25);
        assert!(
            source.stats().uniform_bricks > 0,
            "the test needs a source with an interior to preserve"
        );

        let fine = source.resampled(0.125);
        let stats = fine.stats();
        assert!(stats.uniform_bricks > 0, "the interior should have stayed tiles");

        // The direct statement: the brick at the centre of the ball holds no
        // detail, so it must not be carrying 128 KB of voxels.
        let centre = BrickCoord::containing(IVec3::ZERO);
        match fine.brick(centre) {
            Some(Brick::Uniform(value)) => {
                assert!(*value <= INSIDE, "the centre of a solid ball should read as inside")
            }
            Some(Brick::Dense(_)) => {
                panic!("the brick at the centre of the ball was filled in with voxels")
            }
            None => panic!("the centre of a solid ball should not be empty space"),
        }

        assert!(
            stats.dense_bricks < fine.brick_count(),
            "every brick came out dense, so nothing was recognised as solid"
        );
    }

    #[test]
    fn resampling_an_empty_volume_gives_an_empty_volume() {
        let empty = Volume::new(1.0);
        let resampled = empty.resampled(0.5);
        assert_eq!(resampled.brick_count(), 0);
        assert_eq!(resampled.voxel_size(), 0.5);
    }

    #[test]
    fn resampling_to_the_same_size_is_close_to_a_copy() {
        let original = sphere(1.0);
        let again = original.resampled(1.0);
        assert!((measured_radius(&again) - measured_radius(&original)).abs() < 0.2);
    }

    #[test]
    fn everything_is_marked_dirty_so_the_renderer_rebuilds() {
        // A resample replaces every brick. Anything left unmarked would keep
        // showing the old model's triangles.
        let mut resampled = sphere(1.0).resampled(0.5);
        assert!(resampled.dirty_count() >= resampled.brick_count());
        let mut dirty = Vec::new();
        resampled.take_dirty(&mut dirty);
        assert!(!dirty.is_empty());
    }
}
