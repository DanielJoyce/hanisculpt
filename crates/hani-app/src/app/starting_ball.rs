// SPDX-License-Identifier: AGPL-3.0-only

//! The ball there is to begin with: the one the application opens with, the
//! one New sculpt puts back, and the brush workbench's test piece.
//!
//! The application makes it anew each time. **The tests keep one** and hand
//! out copies, which share its dense bricks until they are written
//! (`hani_core::Voxels`): thousands of them each start the application, and a
//! copy costs its map and not its 40 MB of voxels (issue 649). A user would
//! have 16 ms for it at New sculpt, and up to 40 MB held for as long as the
//! application runs that no figure counts, so there it is not kept.

use glam::Vec3;
use hani_core::Volume;

/// A ball about the origin, every brick of it to be meshed.
pub(super) fn ball(voxel_size: f32, radius_mm: f32) -> Volume {
    #[cfg(test)]
    if let Some(copy) = tests::copy_of_the_kept(voxel_size, radius_mm) {
        return copy;
    }
    seeded(voxel_size, radius_mm)
}

fn seeded(voxel_size: f32, radius_mm: f32) -> Volume {
    let mut volume = Volume::new(voxel_size);
    volume.seed_sphere(Vec3::ZERO, radius_mm);
    // Everything the sphere touches plus a one brick margin, because bricks
    // with no voxels of their own still own the quads on their low faces.
    volume.mark_everything_dirty();
    volume
}

#[cfg(test)]
mod tests {
    use std::sync::OnceLock;

    use glam::IVec3;
    use hani_core::testing::assert_same_field;

    use super::super::{MODEL_RADIUS_MM, VOXEL_SIZE_MM};
    use super::*;

    /// A copy of the usual ball, if that is the one asked for. The one kept is
    /// a body of its own that nothing can write: every caller has a copy.
    pub(super) fn copy_of_the_kept(voxel_size: f32, radius_mm: f32) -> Option<Volume> {
        static USUAL: OnceLock<Volume> = OnceLock::new();
        ((voxel_size, radius_mm) == (VOXEL_SIZE_MM, MODEL_RADIUS_MM))
            .then(|| USUAL.get_or_init(|| seeded(voxel_size, radius_mm)).duplicated(IVec3::ZERO))
    }

    /// Two starts are two bodies. A stroke on the first is not in the second,
    /// nor in the ball that is kept, which a third start is a copy of.
    #[test]
    fn a_stroke_on_one_ball_is_on_no_other() {
        let mut sculpted = ball(VOXEL_SIZE_MM, MODEL_RADIUS_MM);
        let beside = ball(VOXEL_SIZE_MM, MODEL_RADIUS_MM);
        let at = Vec3::new(0.0, 0.0, MODEL_RADIUS_MM);
        sculpted.edit_box(at - 2.0, at + 2.0, |_, value| value - 1.0);

        let anew = seeded(VOXEL_SIZE_MM, MODEL_RADIUS_MM);
        assert!(sculpted.sample_world(at) < anew.sample_world(at), "the stroke did nothing");
        assert_same_field(&beside, &anew, "the ball beside it");
        assert_same_field(&ball(VOXEL_SIZE_MM, MODEL_RADIUS_MM), &anew, "the next one");
    }

    /// A copy comes to be drawn exactly as a ball made anew does.
    #[test]
    fn a_ball_that_was_kept_is_drawn_like_one_made_anew() {
        let dirty = |mut volume: Volume| {
            let mut bricks = Vec::new();
            volume.take_dirty(&mut bricks);
            bricks.sort_by_key(|coord| coord.0.to_array());
            bricks
        };
        let kept = dirty(ball(VOXEL_SIZE_MM, MODEL_RADIUS_MM));
        assert!(!kept.is_empty());
        assert_eq!(kept, dirty(seeded(VOXEL_SIZE_MM, MODEL_RADIUS_MM)));
    }
}
