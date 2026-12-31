// SPDX-License-Identifier: AGPL-3.0-only

//! The doors an edit of the mask goes through: planned by [`super::plan`],
//! written by [`super::side_write`], recorded for undo and marked for the
//! remesh here. The paint's are in `paint/field.rs`, and are the same.

use crate::brick::BRICK_DIM as DIM;
use glam::{IVec3, Vec3};

use crate::brick::BrickCoord;
use crate::tally::{self, Grid, Part};

use super::plan::{BrickPreview, BrickVerdict, Plan, Visit};
use super::settled::{Ball, Bits};
use super::{Held, Leave, Volume};

impl Volume {
    /// Apply `edit` to the protection of every voxel in an inclusive voxel box.
    ///
    /// `edit` receives each voxel, its world position, and the protection that
    /// voxel currently resolves to, and returns the protection it should resolve
    /// to. **Polarity is applied on both sides**, so a caller painting
    /// protection paints protection whichever way Invert is pointing.
    ///
    /// The bricks of the box are written across the cores when there is enough
    /// of it to be worth sending to them. A brick the edit leaves as it was is
    /// not made dense, recorded or marked; the ones it changes are recorded for
    /// undo once a stroke, before the first write, and marked with those whose
    /// mesh reads them.
    pub fn edit_mask(&mut self, lo: IVec3, hi: IVec3, edit: impl Fn(IVec3, Vec3, u8) -> u8 + Sync) {
        self.edit_mask_where(lo, hi, None, |_| BrickVerdict::Whole, edit);
    }

    /// [`Volume::edit_mask`] for an edit that can say, a brick at a time, what
    /// it cannot change: the mask twin of [`Volume::edit_voxels_where`].
    ///
    /// `reach` is how many voxels round a voxel the edit reads the mask, for
    /// one that answers [`BrickVerdict::OnlyNearDifferentNeighbours`], and
    /// `None` for one that does not. In the preview, `uniform` and `mask` are
    /// the same thing: the RESOLVED protection of a brick that holds one.
    pub fn edit_mask_where(
        &mut self,
        lo: IVec3,
        hi: IVec3,
        reach: Option<i32>,
        decide: impl Fn(&BrickPreview<u8>) -> BrickVerdict,
        edit: impl Fn(IVec3, Vec3, u8) -> u8 + Sync,
    ) {
        self.edit_mask_leaving(lo, hi, reach, decide, None, edit);
    }

    /// [`Volume::edit_mask_where`], for an edit that can say for itself which
    /// voxels of a brick it would leave as they are, as
    /// [`Volume::edit_voxels_leaving`] is of the field.
    pub(crate) fn edit_mask_leaving(
        &mut self,
        lo: IVec3,
        hi: IVec3,
        reach: Option<i32>,
        decide: impl Fn(&BrickPreview<u8>) -> BrickVerdict,
        leave: Option<&Leave<'_, u8>>,
        edit: impl Fn(IVec3, Vec3, u8) -> u8 + Sync,
    ) {
        let mut visits = self.plan_mask(lo, hi, reach, decide);
        self.write_mask(&mut visits, leave, |(), voxel, _, position, protection| {
            edit(voxel, position, protection)
        });
    }

    /// The bricks [`Volume::edit_mask_where`] visits, for an edit that keeps
    /// something of its own for each and goes on to
    /// [`Volume::edit_mask_bricks`].
    pub(crate) fn plan_mask(
        &self,
        lo: IVec3,
        hi: IVec3,
        reach: Option<i32>,
        decide: impl Fn(&BrickPreview<u8>) -> BrickVerdict,
    ) -> Vec<Visit> {
        let fill = |coord: BrickCoord| self.mask.protection_fill(coord);
        let every = super::shortcuts_off();
        let mut plan = Plan::default();
        plan.make(lo, hi, reach, fill, fill, |preview| {
            if every { BrickVerdict::Whole } else { decide(preview) }
        });
        plan.visits
    }

    /// Edit the protection of the bricks of `visits`, each at most once, over
    /// the box it gives inside each: what every other edit of the mask is.
    ///
    /// `edit` is handed the state the visit carries, which is that brick's
    /// alone and so may be written, the voxel, its index in its brick, its
    /// world position and its resolved protection. It changes nothing outside
    /// the ball `within`, by its centre and radius in world units, and is not
    /// asked about what is.
    pub(crate) fn edit_mask_bricks<T: Send>(
        &mut self,
        visits: &mut [Visit<T>],
        (centre, radius): (Vec3, f32),
        edit: impl Fn(&mut T, IVec3, usize, Vec3, u8) -> u8 + Sync,
    ) {
        let ball = Ball::new(centre, radius, self.voxel_size);
        let leave = |coord: BrickCoord, _: Held<'_, u8>, lines: &mut Bits| {
            ball.leave_outside(coord, lines);
        };
        // Working out a brick's thousand lines costs what asking about as many
        // voxels does: a small stamp is quicker asked about each it has.
        let voxels: i64 = visits.iter().map(Visit::voxels).sum();
        let worth = voxels > visits.len() as i64 * (DIM * DIM) as i64;
        self.write_mask(visits, worth.then_some(&leave as &Leave<'_, u8>), edit);
    }

    fn write_mask<T: Send>(
        &mut self,
        visits: &mut [Visit<T>],
        leave: Option<&Leave<'_, u8>>,
        edit: impl Fn(&mut T, IVec3, usize, Vec3, u8) -> u8 + Sync,
    ) {
        // What a test compares it against: the same edit, asked about all.
        #[cfg(test)]
        let leave = leave.filter(|_| !super::settled::off());
        let _visiting = tally::during(Part::Visiting(Grid::Mask));
        let voxel_size = self.voxel_size;
        let recorder = &mut self.mask_recorder;
        for altered in self.mask.edit_bricks(recorder, visits, voxel_size, leave, edit) {
            self.mask_altered(altered);
        }
    }
}
