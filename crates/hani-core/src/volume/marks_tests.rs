// SPDX-License-Identifier: AGPL-3.0-only

//! The marks for the remesh are what an edit changed and as far round it as
//! a mesh reads, no less and no more (issue 508).
//!
//! A brick's crease shading reads two voxels past its faces
//! ([`crate::mesh::MESH_REACH`]), one further than the rest of its mesh.
//! When the marks went one voxel past a writer's box, a box that ended two
//! voxels short of a brick's face changed that brick's creases and left it
//! unmarked, drawn as it was. A brush never showed it: its box is padded past
//! where its falloff reaches nothing, so the outermost row of a box it writes
//! is never changed. A box written tight, as `edit_box` and the importer
//! write one, does.

use glam::{IVec3, Vec3};
use proptest::prelude::*;

use crate::brick::{APRON_HALO, Brick, BrickCoord, INSIDE};
use crate::mask::PROTECTED;
use crate::signals::CAVITY_STENCIL_REACH;
use crate::testing::{Marks, assert_marked_where_drawn_differently, meshes};
use crate::volume::Volume;

// Where the boxes end is worked out from the halo and the stencil, and not
// asked of `MESH_REACH`, their sum, which the marks ask: so that a reach set
// short moves the marks and not the boxes, and a stencil made wider moves
// the boxes with it. Seen to fail with the stencil at 2 and the marks held
// at 2. A stencil of 3 lies 3.5 voxels along an axis from a cell's centre, so
// where the surface faces within about 31 degrees of an axis a read is at the
// edge of `NARROW_BAND` and the cell measures no crease (arithmetic, for a
// plane: 3.5 cos 31 = 3): the boxes on a slope below are for that one.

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
/// [`Volume::edit_box`] writes them, held to [`Marks`].
fn pushed_in(radius: f32, lo: IVec3, hi: IVec3, by: f32, what: &str) {
    let mut volume = ball(radius);
    let mut marks = Marks::of(&mut volume);
    volume.edit_box(lo.as_vec3(), hi.as_vec3(), |_, value| value + by);
    marks.hold(&mut volume, what);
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

/// The two again where the surface is on a slope to both other axes, at `y`
/// and `z` near 14, so that no read of a wider stencil is out of the band.
#[test]
fn a_box_by_a_face_on_a_slope_marks_the_brick_past_the_face() {
    let (lo, hi) = (IVec3::new(-12, 11, 11), IVec3::new(LOWEST_READ_BELOW, 17, 17));
    pushed_in(20.0, lo, hi, 0.4, "ending below the face, on a slope");
    let (lo, hi) = (IVec3::new(HIGHEST_READ_ABOVE, 11, 11), IVec3::new(10, 17, 17));
    pushed_in(20.0, lo, hi, 0.4, "starting above the face, on a slope");
}

/// One voxel written in the middle of a brick, at a face, at an edge and in
/// a corner marks the one, two, four and eight bricks that read it, in each
/// of the three grids, and so does putting it back. Written as it was, in a
/// box over them all, it marks none and undo has nothing.
#[test]
fn a_voxel_marks_the_bricks_that_read_it() {
    type Write = fn(&mut Volume, IVec3, IVec3, bool);
    let grids: [(&str, Write); 3] = [
        ("field", |volume, lo, hi, change| {
            volume.edit_voxels(lo, hi, |_, _, held| if change { held - 0.25 } else { held });
        }),
        ("mask", |volume, lo, hi, change| {
            volume.edit_mask(lo, hi, |_, _, held| if change { PROTECTED } else { held });
        }),
        ("paint", |volume, lo, hi, change| {
            let red = [200, 30, 20, 255];
            volume.edit_paint(lo, hi, |_, _, held, _| if change { red } else { held });
        }),
    ];
    let marked = |volume: &mut Volume| {
        let mut marked = Vec::new();
        volume.take_dirty(&mut marked);
        marked.len()
    };
    for (grid, write) in grids {
        // Material in the band everywhere, which paint asks for.
        let mut volume = Volume::new(1.0);
        volume.edit_voxels(IVec3::splat(-32), IVec3::splat(31), |_, _, _| -0.5);
        marked(&mut volume);
        for (at, bricks) in [
            (IVec3::new(16, 16, 16), 1),
            (IVec3::new(2, 29, 16), 1),
            (IVec3::new(1, 16, 16), 2),
            (IVec3::new(-2, 16, 16), 2),
            (IVec3::new(0, -1, 16), 4),
            (IVec3::new(-1, 0, -1), 8),
        ] {
            volume.begin_stroke();
            write(&mut volume, at, at, true);
            let edit = volume.end_stroke().expect("a voxel was changed");
            assert_eq!(marked(&mut volume), bricks, "{grid} at {at}");
            volume.apply_edit(edit);
            assert_eq!(marked(&mut volume), bricks, "{grid} at {at}, undone");
        }
        volume.begin_stroke();
        write(&mut volume, IVec3::splat(-32), IVec3::splat(31), false);
        assert_eq!(marked(&mut volume), 0, "{grid}, written as it was");
        assert!(volume.end_stroke().is_none(), "{grid}: something to undo");
    }
}

/// A body that goes leaves meshes in the bricks beside its own, which read
/// its faces: whoever takes it away marks those as well (issue 508). A solid
/// brick alone has its surface in the bricks beside it on three sides.
#[test]
fn where_a_body_was_is_marked_with_the_bricks_that_read_it() {
    let mut was = Volume::new(1.0);
    was.insert_brick(BrickCoord::new(0, 0, 0), Brick::Uniform(INSIDE));
    was.mark_everything_dirty();
    let drawn = meshes(&was);
    assert!(drawn.len() > 1, "every mesh is in the brick itself");

    let mut now = Volume::new(1.0);
    now.mark_where_it_was(was.brick_coords());
    let mut marked = Vec::new();
    now.take_dirty(&mut marked);
    assert_marked_where_drawn_differently(&drawn, &meshes(&now), &marked, "a body gone");
}

/// Two edits before one remesh mark what both changed, and one that takes
/// back the other's leaves its marks: the mesh in between may be drawn.
#[test]
fn the_marks_of_two_edits_are_both_there_at_the_remesh() {
    let mut volume = ball(20.0);
    let mut marks = Marks::of(&mut volume);
    for x in [-20, 19] {
        let at = IVec3::new(x, 0, 0);
        volume.edit_voxels(at - 1, at + 1, |_, _, held| held + 0.4);
    }
    let (marked, _) = marks.hold(&mut volume, "two edits");
    assert_eq!(marked, 8, "the four bricks at each end of the ball");
}

/// A gesture that puts back what its last step laid and lays it elsewhere
/// ([`Volume::restore_before`], as a shape being dragged does) marks both
/// places, and no brick round either that reads neither: what the last step
/// changed and this one does not is drawn differently too.
#[test]
fn a_gesture_set_down_again_marks_where_it_was_too() {
    let mut volume = ball(20.0);
    let mut marks = Marks::of(&mut volume);
    volume.begin_stroke();
    let mut last = None;
    // Well inside a brick, in the one opposite, across a face, and nowhere.
    let places = [Some([11, 11, 11]), Some([-12, -12, -12]), Some([19, 0, 11]), None];
    for (step, place) in places.into_iter().enumerate() {
        if let Some(at) = last {
            volume.restore_before(at - 1, at + 1);
        }
        last = place.map(IVec3::from_array);
        if let Some(at) = last {
            volume.edit_voxels(at - 1, at + 1, |_, _, held| held + 0.4);
        }
        let (_, differently) = marks.hold_step(&mut volume, &format!("step {step}"));
        assert!(differently > 0, "step {step} changed nothing drawn");
    }
}

/// One edit of any grid, or a shape changed a whole brick at a time.
#[derive(Debug, Clone)]
enum Edit {
    Field(f32),
    Mask(u8),
    Paint(u8),
    /// Wholly outside, or solid: bricks go and come.
    Fill(f32),
    Clip,
    Merge,
}

fn edit() -> impl Strategy<Value = Edit> {
    prop_oneof![
        3 => crate::testing::float_in(-0.9..0.9).prop_map(Edit::Field),
        2 => any::<u8>().prop_map(Edit::Mask),
        2 => any::<u8>().prop_map(Edit::Paint),
        1 => prop_oneof![Just(-3.0), Just(3.0)].prop_map(Edit::Fill),
        1 => Just(Edit::Clip),
        1 => Just(Edit::Merge),
    ]
}

fn done(volume: &mut Volume, edit: &Edit, lo: IVec3, hi: IVec3) {
    match *edit {
        Edit::Field(by) => volume.edit_voxels(lo, hi, |_, _, held| held + by),
        Edit::Mask(byte) => volume.edit_mask(lo, hi, |_, _, _| byte),
        Edit::Paint(red) => volume.edit_paint(lo, hi, |_, _, _, _| [red, 40, 200, 255]),
        Edit::Fill(value) => volume.edit_voxels(lo, hi, |_, _, _| value),
        Edit::Clip => {
            let at = lo.as_vec3();
            volume.clip(crate::ClipPlane::new(at, at - Vec3::splat(0.5)).expect("a direction"));
        }
        Edit::Merge => {
            let mut other = Volume::new(1.0);
            other.seed_sphere(lo.as_vec3(), 6.0);
            other.edit_mask(lo, hi, |_, _, _| PROTECTED);
            other.edit_paint(lo, hi, |_, _, _, _| [9, 200, 40, 255]);
            volume.union_from(&other);
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(24))]

    /// Any edits of any grids, one after another, each undone and redone:
    /// after each step the marks are held from both ends.
    #[test]
    fn any_edit_and_its_undo_mark_what_they_change_and_no_more(
        radius in 14.0f32..24.0,
        edits in prop::collection::vec(
            (edit(), prop::array::uniform3(-22i32..=18), prop::array::uniform3(0i32..=12)),
            1..4,
        ),
    ) {
        let mut volume = ball(radius);
        let mut marks = Marks::of(&mut volume);
        for (index, (edit, lo, size)) in edits.iter().enumerate() {
            let lo = IVec3::from_array(*lo);
            volume.begin_stroke();
            done(&mut volume, edit, lo, lo + IVec3::from_array(*size));
            let what = format!("edit {index}");
            let undo = volume.end_stroke();
            marks.hold(&mut volume, &what);
            if let Some(undo) = undo {
                let redo = volume.apply_edit(undo);
                marks.hold(&mut volume, &format!("{what}, undone"));
                volume.apply_edit(redo);
                marks.hold(&mut volume, &format!("{what}, redone"));
            }
        }
    }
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
