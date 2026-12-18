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

use crate::brick::APRON_HALO;
use crate::signals::CAVITY_STENCIL_REACH;
use crate::testing::{assert_marked_where_drawn_differently, meshes};
use crate::volume::Volume;

// Where the boxes end is worked out from the halo and the stencil, and not
// asked of `MESH_REACH`, their sum, which the marks ask: so that a reach set
// short moves the marks and not the boxes, and a stencil made wider moves
// the boxes with it. Seen to fail with the stencil at 2 and the marks held
// at 2. At 3 they passed: those reads lie 3.5 voxels along an axis from a
// cell's centre, so where the surface faces within about 31 degrees of an
// axis, as it does at these boxes, one is at the edge of `NARROW_BAND` and
// the cell measures no crease (arithmetic, for a plane: 3.5 cos 31 = 3).

/// The lowest voxel the creases of brick 0 read, below the face at 0
/// (-2 today): its lowest cells start [`APRON_HALO`] below it, and the
/// stencil reads [`CAVITY_STENCIL_REACH`] below a cell's base.
const LOWEST_READ_BELOW: i32 = -((APRON_HALO + CAVITY_STENCIL_REACH) as i32);

/// The highest voxel the creases of brick -1 read, above the face at 0
/// (1 today): its highest cells' base is its last voxel, -1, plus
/// [`APRON_HALO`] less one, and the stencil reads [`CAVITY_STENCIL_REACH`]
/// past the cell's far corner, one above its base.
const HIGHEST_READ_ABOVE: i32 = (APRON_HALO + CAVITY_STENCIL_REACH) as i32 - 1;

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
/// The bricks of the ball meet at 0 on every axis. The box ends at
/// [`LOWEST_READ_BELOW`] in `x`, which the creases of brick 0's lowest
/// cells read; its last row crosses the surface of the ball at `y` near 20.
/// Marked one voxel past the box, as they were, brick 0 was not marked.
#[test]
fn a_box_ending_two_voxels_below_a_face_marks_the_brick_above_it() {
    let (lo, hi) = (IVec3::new(-12, 12, -6), IVec3::new(LOWEST_READ_BELOW, 22, 6));
    pushed_in(20.0, lo, hi, 0.4, "ending below the face");
}

/// The same from above: a box that starts at [`HIGHEST_READ_ABOVE`] in
/// `x`, which the creases of brick -1's highest cells read, marks brick -1.
#[test]
fn a_box_starting_two_voxels_above_a_face_marks_the_brick_below_it() {
    let (lo, hi) = (IVec3::new(HIGHEST_READ_ABOVE, 12, -6), IVec3::new(10, 22, 6));
    pushed_in(20.0, lo, hi, 0.4, "starting above the face");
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
        by in prop_oneof![-0.9f32..-0.1, crate::testing::float_in(0.1..0.9)],
    ) {
        ending_short_of_a_face(radius, lo, size, axis, below, by);
    }
}

/// [`a_box_ending_short_of_a_face_marks_every_brick_drawn_differently`] for
/// one ball and box: `lo` and `size` with the box's `axis` put two voxels
/// short of the face, from `below` or above.
fn ending_short_of_a_face(
    radius: f32,
    lo: [i32; 3],
    size: [i32; 3],
    axis: usize,
    below: bool,
    by: f32,
) {
    let mut lo = IVec3::from_array(lo);
    let mut hi = lo + IVec3::from_array(size);
    if below {
        hi[axis] = LOWEST_READ_BELOW;
        lo[axis] = hi[axis] - size[axis];
    } else {
        lo[axis] = HIGHEST_READ_ABOVE;
        hi[axis] = lo[axis] + size[axis];
    }
    pushed_in(radius, lo, hi, by, &format!("{lo} to {hi} by {by} on a ball of {radius}"));
}

/// The box the property failed on while the marks were put back to
/// `MESH_REACH`, in pull request 520, as it shrank: one voxel, starting at
/// [`HIGHEST_READ_ABOVE`] in `x`, its field lowered by a tenth. Its seed drew it
/// from the strategy before `float_in`, which draws another from the same
/// seed (issue 534).
#[test]
fn a_one_voxel_box_starting_above_a_face_marks_every_brick_drawn_differently() {
    ending_short_of_a_face(23.443855, [0, -12, -19], [0, 0, 0], 0, false, -0.1);
}
