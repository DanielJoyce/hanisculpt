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

/// A box that ends two voxels short of a brick's face, from below,
/// changes the creases of the brick past the face and marks it.
///
/// The bricks of the ball meet at 0 on every axis. The box ends at `x = -2`,
/// which the creases of the cells at `x = -1`, brick 0's lowest, read; its
/// last row crosses the surface of the ball at `y` near 20. Marked one voxel
/// past the box, as they were, brick 0 was not marked.
#[test]
fn a_box_ending_two_voxels_below_a_face_marks_the_brick_above_it() {
    pushed_in(20.0, IVec3::new(-12, 12, -6), IVec3::new(-2, 22, 6), 0.4, "ending below the face");
}

/// The same from above: a box that starts at `x = 1`, which the creases of
/// the cells at `x = -1` read, the highest of brick -1, marks brick -1.
#[test]
fn a_box_starting_two_voxels_above_a_face_marks_the_brick_below_it() {
    pushed_in(20.0, IVec3::new(1, 12, -6), IVec3::new(10, 22, 6), 0.4, "starting above the face");
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(48))]

    /// Any box written on a ball whose last row on one axis is two voxels
    /// short of the face where its bricks meet, from below or from above,
    /// of any size and either sign: every brick drawn differently after it,
    /// its creases with the rest, is marked.
    ///
    /// A box placed at random seldom ends there with the surface crossing
    /// its last row, so one axis of each is put there.
    #[test]
    fn a_box_ending_short_of_a_face_marks_every_brick_drawn_differently(
        radius in 14.0f32..24.0,
        lo in prop::array::uniform3(-26i32..=20),
        size in prop::array::uniform3(0i32..=9),
        axis in 0usize..3,
        below in any::<bool>(),
        by in prop_oneof![-0.9f32..-0.1, 0.1f32..0.9],
    ) {
        let mut lo = IVec3::from_array(lo);
        let mut hi = lo + IVec3::from_array(size);
        // Where the crease stencil reads past the face at 0, written out
        // and not asked of `MESH_REACH`, so that a reach set short moves
        // the marks and not the boxes.
        if below {
            hi[axis] = -2;
            lo[axis] = hi[axis] - size[axis];
        } else {
            lo[axis] = 1;
            hi[axis] = lo[axis] + size[axis];
        }
        pushed_in(radius, lo, hi, by, &format!("{lo} to {hi} by {by} on a ball of {radius}"));
    }
}

// PROBE, NOT KEPT: bricks marked by a stamp at a brick boundary.
#[test]
fn probe_marks_at_a_face() {
    use crate::brush::{Brush, BrushDirection, BrushKind, BrushScratch, Stamp};
    for kind in [BrushKind::Draw, BrushKind::Smooth] {
        for radius in [3.0f32, 8.0] {
            let mut total = 0usize;
            let mut stamps = 0usize;
            for offset in [-1.5f32, -0.5, 0.0, 0.5, 1.5] {
                let mut volume = ball(20.0);
                let mut scratch = BrushScratch::new();
                let brush = Brush { kind, radius, strength: 0.5, ..Brush::default() };
                // At x = 0, where bricks -1 and 0 meet, on the ball's surface.
                let at = Vec3::new(offset, 12.0, 16.0).normalize() * 20.0;
                let normal = volume.gradient_world(at);
                volume.begin_stroke();
                brush.apply(&mut volume, &Stamp::new(at, normal, BrushDirection::Add).with_tangent(Vec3::X), &mut scratch);
                volume.end_stroke();
                let mut marked = Vec::new();
                volume.take_dirty(&mut marked);
                total += marked.len();
                stamps += 1;
            }
            eprintln!("PROBE MARKS {kind} r{radius}: {:.1} bricks a stamp", total as f32 / stamps as f32);
        }
    }
}
