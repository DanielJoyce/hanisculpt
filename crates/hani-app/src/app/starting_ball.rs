// SPDX-License-Identifier: AGPL-3.0-only

//! The ball there is to begin with: the one the application opens with, the
//! one New sculpt puts back, and the brush workbench's test piece.
//!
//! The application makes it anew each time. **The tests keep one** and hand
//! out copies, which share its dense bricks until they are written
//! (`hani_core::Voxels`): a copy costs its map and not its 40 MB of voxels
//! (issue 649). A user would have 16 ms for it at New sculpt, and up to 40 MB
//! held for as long as the application runs that no figure counts, so there
//! it is not kept.
//!
//! **They keep its meshes too, on disk.** Each test is a process
//! (cargo-nextest), and 1,450 of them start an application over this ball. So
//! its meshes are in a file beside the test binary, which one process makes
//! and every start reads into meshes of its own (`kept_by_tests.rs`, issue 840).
//! They are not kept in memory besides: memory touched for the first time was
//! the most of what a start cost (issue 850; docs/PERFORMANCE.md, "What a
//! test's start reads"). The ball itself is seeded in each process, 16 ms,
//! some 11 of it the writing of its 40 MB, which reading them from a file
//! would write all the same.

use glam::Vec3;
use hani_core::Volume;

use super::Hani;

/// A ball about the origin, every brick of it to be meshed.
pub(super) fn ball(voxel_size: f32, radius_mm: f32) -> Volume {
    #[cfg(test)]
    if let Some(copy) = tests::copy_of_the_kept(voxel_size, radius_mm) {
        return copy;
    }
    seeded(voxel_size, radius_mm)
}

impl Hani {
    /// Hand the renderer the ball the application opens with, `ball_mm` from
    /// its middle to its surface, which nobody has written yet.
    #[cfg_attr(not(test), allow(unused_variables))]
    pub(super) fn draw_the_starting_ball(&mut self, ball_mm: f32) {
        #[cfg(test)]
        if let Some(drawn) = tests::meshes_of_the_kept(self, ball_mm) {
            self.doc.take_dirty(&mut self.dirty);
            self.publish_meshed(drawn);
        }
        self.remesh_dirty();
    }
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
    use std::cell::Cell;
    use std::sync::OnceLock;

    use glam::IVec3;
    use hani_core::mesh::MeshedAhead;
    use hani_core::progress::Progress;
    use hani_core::testing::{assert_same_field, meshes_read, meshes_written};

    use super::super::kept_by_tests::Keeping;
    use super::super::{MODEL_RADIUS_MM, VOXEL_SIZE_MM};
    use super::*;

    /// A copy of the usual ball, if that is the one asked for. The one kept is
    /// a body of its own that nothing can write: every caller has a copy.
    pub(super) fn copy_of_the_kept(voxel_size: f32, radius_mm: f32) -> Option<Volume> {
        static USUAL: OnceLock<Volume> = OnceLock::new();
        is_the_usual(voxel_size, radius_mm)
            .then(|| USUAL.get_or_init(|| seeded(voxel_size, radius_mm)).duplicated(IVec3::ZERO))
    }

    fn is_the_usual(voxel_size: f32, radius_mm: f32) -> bool {
        (voxel_size, radius_mm) == (VOXEL_SIZE_MM, MODEL_RADIUS_MM)
    }

    thread_local! {
        /// How many starts of this thread were handed the kept meshes.
        static HANDED: Cell<u32> = const { Cell::new(0) };
    }

    /// The meshes of the usual ball, if that is the one `app` opened with, as
    /// its body's: read from the file they are kept in, each start its own.
    /// `ball_mm` is what the start was given: the application has not measured
    /// its model yet.
    pub(super) fn meshes_of_the_kept(app: &Hani, ball_mm: f32) -> Option<MeshedAhead> {
        let (voxel_size, body) = (app.doc.voxel_size(), app.doc.active());
        is_the_usual(voxel_size, ball_mm).then(|| {
            HANDED.set(HANDED.get() + 1);
            let mesh = || {
                let mut ball = ball(voxel_size, MODEL_RADIUS_MM);
                MeshedAhead::of(&mut [(body, &mut ball)], false, Progress::default().whole())
                    .expect("nobody stops it")
            };
            let keeping = Keeping {
                read: |file, left| meshes_read(file, left, body),
                written: meshes_written,
            };
            keeping.of_this_build("starting-ball", mesh)
        })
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

    /// A start that is handed the kept meshes is to its renderer, its
    /// document and its figures a start that meshed the ball: the same
    /// meshes of the same bricks, and nothing left to mesh. In no order: a
    /// body gives its marked bricks in none.
    #[test]
    fn a_start_with_the_kept_meshes_is_one_that_meshed_the_ball() {
        let drawn = |app: &mut Hani| {
            let mut queued = Vec::new();
            app.shared.drain_pending_for_tests(|body, coord, mesh| {
                queued.push((body, coord, hani_core::testing::mesh_bytes(mesh)));
            });
            queued.sort_by_key(|(_, coord, _)| coord.0.to_array());
            queued
        };
        let mut app = super::super::test_support::app();
        assert_eq!(HANDED.get(), 1, "the start was not handed the kept meshes");
        let kept = drawn(&mut app);
        let (totals, radius) = (app.doc_stats, app.model_radius);
        app.remesh_dirty();
        assert!(drawn(&mut app).is_empty(), "something was left to mesh");

        app.doc.mark_everything_dirty();
        app.remesh_dirty();
        assert!(!kept.is_empty() && kept == drawn(&mut app), "the kept meshes are not the ball's");
        assert_eq!(format!("{totals:?}"), format!("{:?}", app.doc_stats));
        assert_eq!(radius, app.model_radius);

        // They are the usual ball's, and no other's.
        let other = super::super::test_support::with_ball(10.0);
        assert_eq!(HANDED.get(), 1, "a start over another ball was handed the usual one's");
        assert!(other.model_radius < radius, "the other ball is not a smaller one");
    }
}
