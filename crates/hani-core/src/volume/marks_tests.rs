// SPDX-License-Identifier: AGPL-3.0-only

//! The marks for the remesh reach as far as a mesh reads (issue 508).
//!
//! A brick's crease shading reads two voxels past its faces
//! ([`crate::mesh::MESH_REACH`]), one further than the rest of its mesh.
//! When the marks went one voxel past what a writer visited, a box that
//! ended two voxels short of a brick's face changed that brick's creases and
//! left it unmarked, drawn as it was. A brush never showed it: its box is
//! padded past where its falloff reaches nothing, so the outermost row of a
//! box it writes is never changed. A box written tight, as `edit_box` and
//! the importer write one, does.

use glam::{IVec3, Vec3};
use proptest::prelude::*;

use crate::brick::BRICK_DIM;
use crate::testing::{assert_marked_where_drawn_differently, meshes};
use crate::volume::Volume;

/// A ball of `radius` voxels round the corner where eight bricks meet, so
/// that its surface crosses every face between them, meshed and its marks
/// taken.
fn ball(radius: f32) -> Volume {
    let mut volume = Volume::new(1.0);
    volume.seed_sphere(Vec3::ZERO, radius);
    volume.mark_everything_dirty();
    volume.take_dirty(&mut Vec::new());
    volume
}

/// `ball` with the voxels from `lo` to `hi` pushed in by `by`, as
/// [`Volume::edit_box`] writes them: every brick drawn differently after it
/// is marked.
fn pushed_in(radius: f32, lo: IVec3, hi: IVec3, by: f32, what: &str) {
    let mut volume = ball(radius);
    let before = meshes(&volume);
    volume.edit_box(lo.as_vec3(), hi.as_vec3(), |_, value| value + by);
    let mut marked = Vec::new();
    volume.take_dirty(&mut marked);
    assert_marked_where_drawn_differently(&before, &meshes(&volume), &marked, what);
}

/// A box that ends two voxels short of a brick's face, from either side,
/// changes the creases of the brick past the face and marks it.
///
/// The bricks of the ball meet at 0 on every axis. The box below ends at
/// `x = -2`, whose voxels the creases of the cells at `x = -1`, brick 0's
/// lowest, read; the box above starts at `x = 1`, which those of the cells
/// at `x = -1` of brick -1, its highest, read. Both rows cross the surface
/// of the ball at `y` near 20. Marked one voxel past the box, as they were,
/// neither brick past the face was marked.
#[test]
fn a_box_two_voxels_short_of_a_face_marks_the_brick_past_it() {
    pushed_in(20.0, IVec3::new(-12, 12, -6), IVec3::new(-2, 22, 6), 0.4, "ending below the face");
    pushed_in(20.0, IVec3::new(1, 12, -6), IVec3::new(10, 22, 6), 0.4, "starting above the face");
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(48))]

    /// Any box written on a ball, of any size and either sign, near the
    /// faces where its bricks meet: every brick drawn differently after it,
    /// its creases with the rest, is marked.
    #[test]
    fn any_box_written_marks_every_brick_drawn_differently(
        radius in 14.0f32..24.0,
        lo in prop::array::uniform3(-26i32..=26),
        size in prop::array::uniform3(0i32..=9),
        by in prop_oneof![-0.9f32..-0.1, 0.1f32..0.9],
    ) {
        let lo = IVec3::from_array(lo);
        let hi = lo + IVec3::from_array(size);
        debug_assert!(hi.max_element() < BRICK_DIM as i32, "the ball's eight bricks");
        pushed_in(radius, lo, hi, by, &format!("{lo} to {hi} by {by} on a ball of {radius}"));
    }
}

// PROBE, NOT KEPT: strokes of every brush across the faces.
#[test]
fn probe_strokes_across_faces() {
    use crate::brush::{Brush, BrushDirection, BrushKind, BrushScratch, Stamp};
    let mut stale_runs = Vec::new();
    let mut steps = 0;
    for kind in BrushKind::ALL.into_iter().filter(|kind| *kind != BrushKind::Paint) {
        for direction in [BrushDirection::Add, BrushDirection::Subtract] {
            for radius in [2.0f32, 2.5, 3.0, 3.7, 5.0, 6.5] {
                let mut volume = ball(20.0);
                let mut scratch = BrushScratch::new();
                let brush = Brush { kind, radius, strength: 0.8, ..Brush::default() };
                volume.begin_stroke();
                let mut before = meshes(&volume);
                for step in 0..40 {
                    let t = step as f32 * 0.31 - 6.0;
                    let at = Vec3::new(t, 16.0, 6.0 + 0.1 * t).normalize() * 20.0;
                    let normal = volume.gradient_world(at);
                    brush.apply(
                        &mut volume,
                        &Stamp::new(at, normal, direction).with_tangent(Vec3::X),
                        &mut scratch,
                    );
                    let mut marked = Vec::new();
                    volume.take_dirty(&mut marked);
                    let now = meshes(&volume);
                    let marked: std::collections::BTreeSet<_> = marked.into_iter().collect();
                    let stale: Vec<_> = crate::testing::bricks_drawn_differently(&before, &now)
                        .into_iter()
                        .filter(|coord| !marked.contains(coord))
                        .collect();
                    if !stale.is_empty() {
                        stale_runs.push(format!("{kind} {direction:?} r{radius} step {step}: {stale:?}"));
                    }
                    before = now;
                    steps += 1;
                }
                volume.end_stroke();
            }
        }
    }
    eprintln!("PROBE: {steps} stamps, {} stale: {:#?}", stale_runs.len(), stale_runs);
}
