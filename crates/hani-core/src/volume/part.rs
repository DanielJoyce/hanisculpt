// SPDX-License-Identifier: AGPL-3.0-only

//! A copy of part of a body, to be read on another thread.
//!
//! What the drybrush's and the sponge's preview asks (`paint/touch.rs`,
//! `Volume::drybrush_would_catch`) reads the field, the mask and the
//! relief worked out for paint under the ring, and nothing else. On the
//! figure 30 mm tall at 0.1 mm a voxel it took 200 ms for a 10 mm brush on
//! the window's thread (issue 240, measured with `what_the_catch_costs_on_a_figure`
//! in the application). So the application asks it of a copy of the part
//! under the ring, on another thread, while the window goes on drawing.
//!
//! The copy holds the field's bricks and the mask's over the box asked for
//! and a brick round it, the mask's polarity, and the relief as this body
//! keeps it: the same relief and not one worked out again, which is what
//! makes what the copy answers what the body would. It is the body's at
//! the moment it was made; the body may change after.

use glam::IVec3;

use super::Volume;
use crate::brick::BrickCoord;

impl Volume {
    /// A copy of the part of this body from voxel `lo` to voxel `hi`, and a
    /// brick round it, that reads as this body does there: its field, its
    /// mask and the relief it keeps for paint. For a question asked of the
    /// box on another thread; anything outside the box and its brick of
    /// margin reads as empty space and no relief.
    pub fn part_to_read(&self, lo: IVec3, hi: IVec3) -> Volume {
        let mut part = Volume::new(self.voxel_size);
        let first = BrickCoord::containing(lo).0 - IVec3::ONE;
        let last = BrickCoord::containing(hi).0 + IVec3::ONE;
        for coord in crate::paint::field::bricks_between(first, last) {
            if let Some(brick) = self.bricks.get(&coord) {
                part.bricks.insert(coord, brick.clone());
            }
            if let Some(brick) = self.mask.brick(coord) {
                part.mask.restore_brick(coord, Some(brick.clone()));
            }
        }
        part.mask.set_inverted(self.mask.inverted());
        // The relief is kept against how many writes the field has had: the
        // copy has had as many, so the relief it is lent reads as current.
        part.field_generation = self.field_generation;
        part.relief_cache().lend_from(self.relief_cache());
        part
    }
}

#[cfg(test)]
mod tests {
    use glam::Vec3;

    use super::*;
    use crate::paint::touch::{Dab, Drybrush, Sponge, TouchScratch};

    /// A box with an edge to catch on, half of it under a mask that thins.
    fn boxed() -> Volume {
        let voxel = 0.25;
        let mut volume = Volume::new(voxel);
        let half = 8.0;
        let reach = Vec3::splat(half + 3.0);
        volume.edit_box(-reach, reach, move |position, _| {
            let outside = position.abs() - Vec3::splat(half);
            let distance = outside.max(Vec3::ZERO).length() + outside.max_element().min(0.0);
            (distance / voxel).clamp(crate::brick::INSIDE, crate::brick::OUTSIDE)
        });
        let (lo, hi) = (IVec3::splat(-60), IVec3::splat(60));
        volume.edit_mask(lo, hi, |_, at, _| if at.z > 1.0 { crate::PROTECTED / 3 } else { 0 });
        volume.take_dirty(&mut Vec::new());
        volume
    }

    /// What the drybrush and the sponge would catch, asked of the part
    /// under the ring, is what they would catch asked of the body: the
    /// same triangles, points and amounts, to the bit, at the edge of a box
    /// under a mask and with its polarity turned.
    #[test]
    fn the_part_under_the_ring_catches_what_the_body_does() {
        let mut volume = boxed();
        for inverted in [false, true] {
            volume.mask_mut().set_inverted(inverted);
            for radius in [1.0_f32, 3.5] {
                let dab = Dab::plain(&volume, Vec3::new(8.0, 8.0, 0.5), radius);
                let (lo, hi) = volume.voxel_bounds(
                    dab.stamp.centre - Vec3::splat(radius),
                    dab.stamp.centre + Vec3::splat(radius),
                );
                let dry = Drybrush::default();
                let sponge = Sponge::default();
                let whole = volume.drybrush_would_catch(&dab, dry, &mut TouchScratch::new());
                let part = volume.part_to_read(lo, hi);
                let parted = part.drybrush_would_catch(&dab, dry, &mut TouchScratch::new());
                assert!(!whole.is_empty(), "the fixture catches nothing at {radius}");
                assert_eq!(whole, parted, "the drybrush at {radius}, inverted {inverted}");
                let whole = volume.sponge_would_catch(&dab, sponge, &mut TouchScratch::new());
                let parted = part.sponge_would_catch(&dab, sponge, &mut TouchScratch::new());
                assert!(!whole.is_empty(), "the sponge catches nothing at {radius}");
                assert_eq!(whole, parted, "the sponge at {radius}, inverted {inverted}");
            }
        }
    }
}
