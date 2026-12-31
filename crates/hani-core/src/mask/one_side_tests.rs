// SPDX-License-Identifier: AGPL-3.0-only

//! The mask's brush on one side of the model (issue 695).

use glam::{IVec3, Vec3};
use proptest::prelude::*;

use super::*;
use crate::brush::{Brush, BrushDirection, BrushKind, BrushScratch, MirrorAxis, Symmetry};
use crate::mask::stroke::{MaskOp, MaskReach, MaskStroke};
use crate::mask::{PROTECTED, UNMASKED};
use crate::testing::float_in;

const VOXEL: f32 = 0.5;

/// Half the side of the box the shapes are made in, in voxels.
const OUT: i32 = 26;

/// A solid by its distance, all of it in voxels.
fn solid(distance: impl Fn(Vec3) -> f32 + Sync) -> Volume {
    let mut volume = Volume::new(VOXEL);
    let out = Vec3::splat(OUT as f32 * VOXEL);
    volume.edit_box(-out, out, |at, _| distance(at / VOXEL).clamp(INSIDE, OUTSIDE));
    volume
}

/// The distance to a box of these half sides.
fn slab(at: Vec3, half: Vec3) -> f32 {
    let out = at.abs() - half;
    out.max(Vec3::ZERO).length() + out.max_element().min(0.0)
}

/// A wall of `thick` voxels across z, wider than any brush here.
fn wall(thick: f32) -> Volume {
    solid(|at| slab(at, Vec3::new(22.0, 22.0, thick * 0.5)))
}

fn voxels() -> impl Iterator<Item = IVec3> {
    let side = || -OUT..=OUT;
    side().flat_map(move |z| side().flat_map(move |y| side().map(move |x| IVec3::new(x, y, z))))
}

/// A stamp at `at`, in voxels.
fn on(at: Vec3, normal: Vec3) -> Stamp {
    Stamp::new(at * VOXEL, normal.normalize(), BrushDirection::Add)
}

fn brush(voxels: f32) -> Brush {
    Brush { radius: voxels * VOXEL, strength: 1.0, ..Brush::default() }
}

fn stroke(volume: &mut Volume, op: MaskOp, reach: MaskReach, radius: f32, stamps: &[Stamp]) {
    let mut scratch = BrushScratch::new();
    let mut stroke = MaskStroke::new(op).reaching(reach);
    for stamp in stamps {
        stroke.stamp(&brush(radius), volume, stamp, Symmetry::OFF, Vec3::ZERO, &mut scratch);
    }
}

/// Four strokes of one stamp of 20 voxels, so that all of it but the rim is
/// the whole of what `op` lays.
fn full(volume: &mut Volume, op: MaskOp, reach: MaskReach, stamp: &Stamp) {
    let wide = Brush { falloff: crate::FalloffCurve::Wide, ..brush(20.0) };
    let mut scratch = BrushScratch::new();
    for _ in 0..4 {
        let mut stroke = MaskStroke::new(op).reaching(reach);
        stroke.stamp(&wide, volume, stamp, Symmetry::OFF, Vec3::ZERO, &mut scratch);
    }
}

/// Which places of a shape a test is about.
type Where = fn(Vec3) -> bool;

/// Whether the voxel is of the band, where the surface and its slope are.
fn on_a_surface(volume: &Volume, voxel: IVec3) -> bool {
    !is_saturated(volume.sample_voxel(voxel))
}

/// On walls of two voxels and up, one stamp masks the near half and nothing
/// of the far one, in the air before it and the inside of it too, whichever
/// way along whichever axis the wall faces; and through, both.
#[test]
fn a_stamp_masks_the_near_half_of_a_wall() {
    for thick in [2.0_f32, 3.0, 8.0, 14.0] {
        for (axis, way) in [Vec3::X, Vec3::Y, Vec3::Z].into_iter().zip([1.0_f32, -1.0, 1.0]) {
            let up = axis * way;
            let half = Vec3::splat(22.0) - axis * (22.0 - thick * 0.5);
            let bare = solid(|at| slab(at, half));
            let stamp = on(up * thick * 0.5, up);
            let mut one = bare.duplicated(IVec3::ZERO);
            stroke(&mut one, MaskOp::Raise, MaskReach::OneSide, 16.0, &[stamp]);
            let mut through = bare;
            stroke(&mut through, MaskOp::Raise, MaskReach::Through, 16.0, &[stamp]);
            let mut behind = 0;
            for voxel in voxels() {
                let above = voxel.as_vec3().dot(up);
                let (is, all) = (one.mask().at(voxel), through.mask().at(voxel));
                let what = format!("a wall of {thick}, up {up}, {voxel}");
                if above > 0.0 {
                    assert_eq!(is, all, "{what}: the near side");
                } else if above < 0.0 {
                    assert_eq!(is, UNMASKED, "{what}: the far side");
                    behind += usize::from(all > 0);
                }
            }
            assert!(behind > 1000, "through masked {behind} behind");
        }
    }
}

/// Half a ball far smaller than the brush.
#[test]
fn the_back_of_a_small_ball_is_free() {
    let mut volume = solid(|at| at.length() - 4.0);
    stroke(&mut volume, MaskOp::Raise, MaskReach::OneSide, 12.0, &[on(Vec3::Z * 4.0, Vec3::Z)]);
    let (mut front, mut back) = (0, 0);
    for voxel in voxels().filter(|voxel| on_a_surface(&volume, *voxel)) {
        let count = if voxel.z < 0 { &mut back } else { &mut front };
        *count += usize::from(volume.mask().at(voxel) > 0);
    }
    assert!(back == 0 && front > 200, "{front} in front, {back} behind");
}

/// Round a cube's edge, down a groove, and on a flat and a large ball, the
/// surface under the brush is masked as it is through: one side is no less
/// than the side.
#[test]
fn one_side_goes_round_an_edge_and_into_a_groove() {
    let block = |at: Vec3| slab(at, Vec3::splat(18.0));
    let shapes: [(&str, Volume, Stamp, Where); 4] = [
        ("a flat", solid(block), on(Vec3::Z * 18.0, Vec3::Z), |at| at.z > 14.0),
        ("a ball", solid(|at| at.length() - 20.0), on(Vec3::Z * 20.0, Vec3::Z), |_| true),
        (
            "a cube's edge",
            solid(|at| slab(at, Vec3::splat(12.0))),
            on(Vec3::new(8.0, 0.0, 12.0), Vec3::Z),
            |at| at.z > 3.0,
        ),
        (
            "a groove",
            solid(|at| at.z.max(-(at.x.abs() - 2.4).max(-6.0 - at.z)).max(block(at))),
            on(Vec3::ZERO, Vec3::Z),
            |at| at.z > -9.0,
        ),
    ];
    for (name, bare, stamp, within) in shapes {
        let mut one = bare.duplicated(IVec3::ZERO);
        stroke(&mut one, MaskOp::Raise, MaskReach::OneSide, 11.0, &[stamp]);
        let mut through = bare;
        stroke(&mut through, MaskOp::Raise, MaskReach::Through, 11.0, &[stamp]);
        let mut masked = 0;
        for voxel in voxels().filter(|voxel| within(voxel.as_vec3())) {
            if on_a_surface(&one, voxel) {
                let (is, all) = (one.mask().at(voxel), through.mask().at(voxel));
                assert_eq!(is, all, "{name} at {voxel}");
                masked += usize::from(is > 0);
            }
        }
        assert!(masked > 300, "{name}: {masked} masked");
    }
}

/// Blur, stamp after stamp, neither carries the mask to the far side of a
/// wall nor washes it out of the near one; and it does soften an edge there.
#[test]
fn blur_on_one_side_leaves_the_wall_between() {
    for thick in [2.0_f32, 4.0, 9.0] {
        let mut volume = wall(thick);
        let near = Vec3::Z * thick * 0.5;
        volume.edit_mask(IVec3::splat(-OUT), IVec3::splat(OUT), |voxel, _, _| {
            if voxel.z >= 0 && voxel.x <= 4 { PROTECTED } else { UNMASKED }
        });
        stroke(&mut volume, MaskOp::Blur, MaskReach::OneSide, 12.0, &[on(near, Vec3::Z); 60]);
        let mut softened = 0;
        for voxel in voxels() {
            let held = volume.mask().at(voxel);
            if voxel.z < 0 {
                assert_eq!(held, UNMASKED, "a wall of {thick}: the far side at {voxel}");
            } else if on_a_surface(&volume, voxel) && voxel.x < -11 {
                assert_eq!(held, PROTECTED, "a wall of {thick}: the near side at {voxel}");
            }
            softened += usize::from(held != UNMASKED && held != PROTECTED);
        }
        // The middle row of the near face, along the way the mask ends.
        let row: Vec<u8> =
            (-12..=12).map(|x| volume.mask().at(IVec3::new(x, 0, (thick * 0.5) as i32))).collect();
        assert!(softened > 100 && row.is_sorted_by(|one, next| one >= next), "{row:?}");
    }
}

/// Of a wall masked through, one side taken off leaves the other, and the
/// near half has nothing left in it for a carve to stop at. Whichever face is
/// pressed, the voxels half way are its own.
#[test]
fn a_mask_through_is_taken_off_one_side() {
    for (thick, up) in [2.0_f32, 3.0, 12.0].into_iter().flat_map(|thick| [(thick, 1), (thick, -1)])
    {
        let mut volume = wall(thick);
        let way = Vec3::Z * up as f32;
        let near = on(way * thick * 0.5, way);
        volume.edit_mask(IVec3::splat(-OUT), IVec3::splat(OUT), |_, _, _| PROTECTED);
        full(&mut volume, MaskOp::Lower, MaskReach::OneSide, &near);
        for voxel in voxels().filter(|voxel| voxel.truncate().as_vec2().length() < 1.5) {
            let held = volume.mask().at(voxel);
            let above = voxel.z * up;
            if above < 0 {
                assert_eq!(held, PROTECTED, "a wall of {thick}, up {up}: the far side at {voxel}");
            } else if above as f32 <= thick * 0.5 {
                assert!(held < 20, "a wall of {thick}, up {up}: {held} left at {voxel}");
            }
        }
    }
}

/// Where a surface has just turned away from the stamp, what is laid and what
/// is taken off fades with the voxel's share of it, and does not end at once.
#[test]
fn a_mask_fades_where_the_surface_turns_away() {
    let bare = solid(|at| at.length() - 18.0);
    let stamp = on(Vec3::Z * 18.0, Vec3::Z);
    let radius = 40.0;
    let side = OneSide::found(&bare, &stamp, radius * VOXEL);
    let one = OneSide::of(&bare, &side, &side, radius * VOXEL, &mut Default::default());
    let bricks: Vec<BrickCoord> =
        crate::paint::field::bricks_between(IVec3::splat(-1), IVec3::splat(0)).collect();
    let shares = one.of_bricks(&bare, &bricks);
    for (op, first) in [(MaskOp::Raise, UNMASKED), (MaskOp::Lower, PROTECTED)] {
        let [through, one] = [MaskReach::Through, MaskReach::OneSide].map(|reach| {
            let mut volume = bare.duplicated(IVec3::ZERO);
            volume.edit_mask(IVec3::splat(-OUT), IVec3::splat(OUT), |_, _, _| first);
            stroke(&mut volume, op, reach, radius, &[stamp]);
            volume
        });
        let laid = |volume: &Volume, voxel| f32::from(volume.mask().at(voxel).abs_diff(first));
        let mut faded = 0;
        for (coord, share) in bricks.iter().zip(&shares) {
            for index in 0..BRICK_VOXELS {
                let share = f32::from(share.at(index)) / 255.0;
                let voxel = coord.origin() + crate::paint::field::local_of(index);
                let all = laid(&through, voxel);
                if !(0.1..=0.9).contains(&share) || all < 40.0 {
                    continue;
                }
                let (is, want) = (laid(&one, voxel), all * share);
                assert!((is - want).abs() <= 2.0, "{op:?} at {voxel}: {is}, not {want}");
                faded += 1;
            }
        }
        assert!(faded > 100, "{op:?}: {faded} voxels in the fade");
    }
}

/// Every vertex of the wall drawn within `reach` voxels of its middle, on
/// the near face or the far one, by how far it is from the middle plane.
fn face(volume: &Volume, near: bool, reach: f32) -> Vec<(i32, i32, f32)> {
    let mut scratch = crate::mesh::MeshScratch::new();
    let mut mesh = crate::mesh::BrickMesh::default();
    let mut all = Vec::new();
    for coord in volume.brick_coords() {
        volume.mesh_brick(coord, &mut scratch, &mut mesh);
        for vertex in &mesh.vertices {
            let at = Vec3::from(vertex.position) / VOXEL;
            if (vertex.normal[2] > 0.0) == near && at.truncate().length() < reach {
                all.push(((at.x * 1e3) as i32, (at.y * 1e3) as i32, at.z));
            }
        }
    }
    all.sort_by_key(|(x, y, _)| (*y, *x));
    all
}

/// How far the middle of a face has gone from the middle plane, on average.
fn stands(volume: &Volume, near: bool) -> f32 {
    let all = face(volume, near, 4.0);
    assert!(all.len() > 10, "{} vertices", all.len());
    all.iter().map(|(_, _, z)| z).sum::<f32>() / all.len() as f32
}

/// Softening one side takes nothing from the other: a wall masked from
/// behind, softened from in front, is as bare in front as it was. Half a
/// voxel off the lattice, so that no voxel is half way.
#[test]
fn blur_on_one_side_does_not_draw_the_other_s_mask_in() {
    for thick in [4.0_f32, 12.0] {
        let half = Vec3::new(22.0, 22.0, thick * 0.5);
        let mut volume = solid(|at| slab(at - Vec3::Z * 0.5, half));
        let face = |way: Vec3| on(way * thick * 0.5 + Vec3::Z * 0.5, way);
        full(&mut volume, MaskOp::Raise, MaskReach::OneSide, &face(Vec3::NEG_Z));
        let was = volume.duplicated(IVec3::ZERO);
        assert_eq!(was.mask().at(IVec3::ZERO), PROTECTED);
        let near = vec![face(Vec3::Z); 30];
        stroke(&mut volume, MaskOp::Blur, MaskReach::OneSide, 12.0, &near);
        for voxel in voxels() {
            let (was, is) = (was.mask().at(voxel), volume.mask().at(voxel));
            assert_eq!(is, was, "a wall of {thick}, {voxel}");
        }
    }
}

/// Pressed on the flank of a rivet the brush is wider than, it masks the
/// other flank too, which is in plain sight: the side is that of the whole
/// footprint and not of the one point.
#[test]
fn a_rivet_s_far_flank_is_on_the_side_of_the_brush_on_its_near_one() {
    let bare =
        solid(|at| slab(at + Vec3::Z * 10.0, Vec3::new(22.0, 22.0, 10.0)).min(at.length() - 4.0));
    let way = Vec3::new(1.0, 0.0, 0.2).normalize();
    let laid = [MaskReach::OneSide, MaskReach::Through].map(|reach| {
        let mut volume = bare.duplicated(IVec3::ZERO);
        stroke(&mut volume, MaskOp::Raise, reach, 12.0, &[on(way * 4.0, way)]);
        volume
    });
    let mut far = 0;
    for voxel in voxels().filter(|voxel| voxel.z > 0 && on_a_surface(&bare, *voxel)) {
        let [one, through] = laid.each_ref().map(|volume| volume.mask().at(voxel));
        assert_eq!(one, through, "{voxel}");
        far += usize::from(voxel.x < -2 && one > 0);
    }
    assert!(far > 20, "{far} voxels of the far flank");
}

/// One side of a pleated sheet: the next flank, turned away from the stamp and
/// in plain sight over the crest, is masked with the one it is on, and the back
/// of it, which leans toward the stamp, is left free (`brush/behind.rs`).
#[test]
fn a_pleat_is_masked_on_the_side_the_brush_is_on() {
    // Pleats of 24 voxels, their flanks at 51 degrees, 4 voxels through.
    let middle = |at: Vec3| {
        let along = (at.x + 6.0).rem_euclid(24.0);
        (at.z - 1.25 * (along.min(24.0 - along) - 6.0)) / 2.5625_f32.sqrt()
    };
    let mut volume = solid(|at| (middle(at).abs() - 2.0).max(at.abs().max_element() - 22.0));
    let bare = volume.duplicated(IVec3::ZERO);
    let (from, way) = (Vec3::new(4.0, 0.0, 5.0), Vec3::new(-1.25, 0.0, 1.0).normalize());
    stroke(&mut volume, MaskOp::Raise, MaskReach::OneSide, 12.0, &[on(from + way * 2.0, way)]);
    let (mut next, mut back) = ((0, 0), (0, 0));
    for voxel in voxels().filter(|voxel| on_a_surface(&bare, *voxel)) {
        let at = voxel.as_vec3();
        // Off the middle of the sheet, which is both sides', and the rims.
        if at.y.abs() > 6.0 || at.distance(from) > 9.0 || middle(at).abs() < 1.5 {
            continue;
        }
        let masked = usize::from(volume.mask().at(voxel) > 0);
        if middle(at) < 0.0 {
            back = (back.0 + masked, back.1 + 1);
        } else if (6.5..11.0).contains(&at.x) {
            next = (next.0 + masked, next.1 + 1);
        }
    }
    assert!(next.1 > 100 && next.0 == next.1, "{next:?} of the next flank");
    assert!(back.1 > 300 && back.0 * 100 < back.1, "{back:?} of the back");
}

/// The near side of a wall masked and the wall sculpted from behind, by a
/// stamp of Draw and of Smooth and a drag of Move: every voxel of the far side
/// holds what it holds with no mask, every one of the near side what it held,
/// and the near face is drawn where it was however many stamps there are.
/// Masked through, the far side does not move at all. Smooth's far side is so
/// to a tenth of a voxel: since issue 274 its wider move reads the slope of
/// the field its own blend left, and beside the masked side that has stayed
/// (0.026 off at the most, in the wall of 6, 2026-12-25).
#[test]
fn a_masked_side_stays_while_the_other_is_sculpted() {
    for thick in [2.0_f32, 3.0, 6.0, 12.0] {
        // Rough behind, and nowhere thinner, for Smooth to have something to do.
        let bare = solid(|at| {
            let bump = 0.5 + 0.5 * (at.x * 0.7).sin() * (at.y * 0.6).cos();
            slab(at, Vec3::new(22.0, 22.0, thick * 0.5 + if at.z < 0.0 { bump } else { 0.0 }))
        });
        let mut masked = bare.duplicated(IVec3::ZERO);
        let near = on(Vec3::Z * thick * 0.5, Vec3::Z);
        full(&mut masked, MaskOp::Raise, MaskReach::OneSide, &near);
        let mut through = bare.duplicated(IVec3::ZERO);
        full(&mut through, MaskOp::Raise, MaskReach::Through, &near);
        // Move goes by the tangent, once.
        let behind =
            on(Vec3::NEG_Z * thick * 0.5, Vec3::NEG_Z).with_tangent(Vec3::NEG_Z * 1.5 * VOXEL);
        for kind in [BrushKind::Draw, BrushKind::Smooth, BrushKind::Move] {
            let sculpt = |body: &Volume, stamps: usize| {
                let mut volume = body.duplicated(IVec3::ZERO);
                let brush = Brush { kind, ..brush(9.0) };
                let mut scratch = BrushScratch::new();
                for _ in 0..stamps {
                    brush.stamp_or_drag(&mut volume, &behind, &mut scratch);
                }
                volume
            };
            let what = format!("{kind:?}, a wall of {thick}");
            let (free, held, stuck) = (sculpt(&bare, 1), sculpt(&masked, 1), sculpt(&through, 1));
            let mut went = 0;
            for voxel in voxels().filter(|voxel| voxel.truncate().as_vec2().length() < 9.0) {
                let [was, free, held, stuck] =
                    [&bare, &free, &held, &stuck].map(|volume| volume.sample_voxel(voxel));
                if through.mask().at(voxel) == PROTECTED {
                    assert_eq!(stuck, was, "{what}, through: {voxel}");
                }
                match masked.mask().at(voxel) {
                    PROTECTED => assert_eq!(held, was, "{what}: the near side at {voxel}"),
                    UNMASKED => {
                        let most = if kind == BrushKind::Smooth { 0.1 } else { 0.0 };
                        let off = (held - free).abs();
                        assert!(off <= most, "{what}: the far side at {voxel} is {off} off");
                        went += usize::from(held != was);
                    }
                    // The rim of the mask, out in the air, short of all.
                    _ => assert!(voxel.as_vec3().z.abs() > thick, "{what}: half at {voxel}"),
                }
            }
            assert!(went > 100, "{what}: {went} voxels changed");

            let (was, is) = (face(&bare, true, 9.0), face(&sculpt(&masked, 4), true, 9.0));
            assert_eq!(was.len(), is.len(), "{what}: the near face");
            for (was, is) in was.iter().zip(&is) {
                assert!((was.2 - is.2).abs() < 0.02, "{what}: {was:?} went to {is:?}");
            }
        }
    }
}

/// A softly masked face goes on being held as it grows past where the band
/// was: the air before it is masked with it.
#[test]
fn a_softly_masked_side_is_held_however_far_it_grows() {
    let grown = |reach: Option<MaskReach>| {
        let mut volume = wall(12.0);
        let near = on(Vec3::Z * 6.0, Vec3::Z);
        if let Some(reach) = reach {
            let half = Brush { strength: 0.5, falloff: crate::FalloffCurve::Wide, ..brush(20.0) };
            let mut scratch = BrushScratch::new();
            let mut stroke = MaskStroke::new(MaskOp::Raise).reaching(reach);
            stroke.stamp(&half, &mut volume, &near, Symmetry::OFF, Vec3::ZERO, &mut scratch);
        }
        let mut scratch = BrushScratch::new();
        for _ in 0..14 {
            let at = Vec3::Z * stands(&volume, true);
            brush(9.0).apply(&mut volume, &on(at, Vec3::Z), &mut scratch);
        }
        stands(&volume, true) - 6.0
    };
    let [free, through, one] =
        [None, Some(MaskReach::Through), Some(MaskReach::OneSide)].map(grown);
    assert!(free > 6.0 && through < 0.75 * free, "{free} free, {through} masked");
    assert!((one - through).abs() < 0.05, "{one} on one side, {through} through");
}

/// Both walls either side of a mirror's plane, each masked on the face its
/// own stamp is on; inverted, what is raised is the same; and one undo.
#[test]
fn twins_an_inverted_mask_and_undo() {
    let walls =
        solid(|at| slab(Vec3::new(at.x.abs() - 14.0, at.y, at.z), Vec3::new(1.5, 20.0, 20.0)));
    let stamp = on(Vec3::new(15.5, 0.0, 0.0), Vec3::X);
    for inverted in [false, true] {
        let mut volume = walls.duplicated(IVec3::ZERO);
        if inverted {
            // Every voxel free, by an inverted mask of all of it.
            volume.edit_mask(IVec3::splat(-OUT), IVec3::splat(OUT), |_, _, _| PROTECTED);
            volume.mask_mut_unrecorded().set_inverted(true);
        }
        let before: Vec<u8> = voxels().map(|voxel| volume.mask().at(voxel)).collect();
        volume.begin_stroke();
        let mut raises = MaskStroke::new(MaskOp::Raise).reaching(MaskReach::OneSide);
        let mut scratch = BrushScratch::new();
        raises.stamp(&brush(8.0), &mut volume, &stamp, Symmetry::X, Vec3::ZERO, &mut scratch);
        let edit = volume.end_stroke().expect("a stroke");
        let mut masked = 0;
        for (voxel, was) in voxels().zip(&before) {
            let raised = volume.mask().at(voxel) > *was;
            assert!(!raised || voxel.x.abs() >= 14, "inverted {inverted}: {voxel} is behind");
            let image = volume.mask().at(voxel * IVec3::new(-1, 1, 1));
            assert_eq!(volume.mask().at(voxel), image, "{voxel} and its image");
            masked += usize::from(raised);
        }
        assert!(masked > 500, "inverted {inverted}: {masked}");
        volume.apply_edit(edit);
        assert!(voxels().map(|voxel| volume.mask().at(voxel)).eq(before), "undone");
    }
}

/// The share of a voxel found by itself: its own slope's, or on no surface
/// the nearest's along the axis.
fn by_itself(one: &OneSide, volume: &Volume, voxel: IVec3) -> u8 {
    let slope = |at: IVec3| crate::surface::gradient(|at| volume.sample_voxel(at), at);
    if on_a_surface(volume, voxel) {
        return one.takes(voxel, slope(voxel));
    }
    let mut step = IVec3::ZERO;
    step[one.axis] = one.up;
    for gone in 1..=2 * BRICK_DIM as i32 {
        for at in [voxel + step * gone, voxel - step * gone] {
            if on_a_surface(volume, at) {
                return one.takes(at, slope(at));
            }
        }
    }
    255
}

proptest! {
    /// What the mask's brush says of all the points about one is so of each.
    #[test]
    fn a_ball_says_of_many_points_what_it_says_of_each(
        at in prop::array::uniform3(float_in(-3.0..=3.0)),
        way in prop::array::uniform3(float_in(-1.0..=1.0)),
        round in float_in(0.0..=1.5),
        times in float_in(1.0..=2.0),
    ) {
        let ball = Ball { centre: Vec3::new(0.3, 0.1, -0.2), radius: 1.5 };
        let (at, way) = (Vec3::from(at), Vec3::from(way).clamp_length_max(1.0));
        if let Some(all) = ball.within_all(at, round, times) {
            prop_assert_eq!(ball.within(at + way * round, times), all);
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(24))]

    /// A brick at a time is a voxel at a time: across the faces of bricks,
    /// through bricks of one value, whichever way the stamp faces.
    #[test]
    fn a_brick_at_a_time_is_a_voxel_at_a_time(
        way in (float_in(-1.0..=1.0), float_in(-1.0..=1.0), float_in(-1.0..=1.0)),
        thick in float_in(2.0..=20.0),
        round in float_in(3.0..=14.0),
        shift in float_in(-6.0..=6.0),
    ) {
        let way = Vec3::from(way).normalize_or(Vec3::Z);
        let volume = solid(|at| {
            let wall = (at.dot(way) - shift).abs() - thick * 0.5;
            wall.max(at.length() - 22.0).min((at - Vec3::splat(9.0)).length() - round)
        });
        let radius = 40.0 * VOXEL;
        let stamp = on(way * (shift + thick * 0.5), way);
        let found = OneSide::found(&volume, &stamp, 8.0 * VOXEL);
        let one = OneSide::of(&volume, &found, &found, radius, &mut Default::default());
        let bricks: Vec<BrickCoord> = crate::paint::field::bricks_between(
            IVec3::splat(-1), IVec3::splat(0),
        ).collect();
        for (coord, share) in bricks.iter().zip(one.of_bricks(&volume, &bricks)) {
            for index in (0..BRICK_VOXELS).step_by(7) {
                let voxel = coord.origin() + crate::paint::field::local_of(index);
                prop_assert_eq!(share.at(index), by_itself(&one, &volume, voxel), "{}", voxel);
            }
        }
    }
}

/// The shares round a voxel are those of the voxels beside it, across the
/// faces of its brick too, and nought in a brick the stamp does not get to.
#[test]
fn the_shares_round_a_voxel_are_those_beside_it() {
    let coord = BrickCoord(IVec3::new(-1, 0, 2));
    let mut shares: FxHashMap<BrickCoord, Share> = FxHashMap::default();
    for (seed, step) in (0_usize..).zip([IVec3::ZERO].into_iter().chain(BESIDE)).take(6) {
        let mut each = nothing();
        for (index, share) in each.iter_mut().enumerate() {
            *share = ((index * 31 + index / 32 * 7 + seed * 101) % 251) as u8;
        }
        shares.insert(BrickCoord(coord.0 + step), Share::of(each));
    }
    let around = SharesRound::new(&shares, coord);
    for index in 0..BRICK_VOXELS {
        let local = [index % 32, index / 32 % 32, index / 1024].map(|at| at as i32);
        let voxel = coord.origin() + IVec3::from_array(local);
        let want = BESIDE.map(|step| {
            let there = BrickCoord::containing(voxel + step);
            let [x, y, z] = (voxel + step - there.origin()).as_usizevec3().to_array();
            shares.get(&there).map_or(0, |share| share.at(brick_index(x, y, z)))
        });
        assert_eq!(around.beside(index), Some(want), "{voxel}");
    }
}

/// What a stamp of the mask on one side costs beside one through: the middle
/// one of 13 of each, by turns, on a ball and on a wall of 12 voxels, at 20
/// voxels of radius and at 100. Not a claim: run by hand, `cargo test
/// --release -p hani-core --lib -- --ignored what_one_side_costs --nocapture`.
#[test]
#[ignore = "a measurement, run by hand"]
fn what_one_side_costs() {
    let mut ball = Volume::new(VOXEL);
    ball.seed_sphere(Vec3::ZERO, 240.0 * VOXEL);
    let mut wall = Volume::new(VOXEL);
    let reach = Vec3::new(160.0, 160.0, 12.0) * VOXEL;
    wall.edit_box(-reach, reach, |at, _| slab(at / VOXEL, Vec3::new(152.0, 152.0, 6.0)));
    for (name, bare, top) in [("ball", ball, 240.0), ("wall", wall, 6.0)] {
        for radius in [20.0_f32, 100.0] {
            for op in [MaskOp::Raise, MaskOp::Lower, MaskOp::Blur] {
                let mut scratch = BrushScratch::new();
                let mut bodies = [MaskReach::Through, MaskReach::OneSide].map(|reach| {
                    let mut body = bare.duplicated(IVec3::ZERO);
                    if op != MaskOp::Raise {
                        let under = on(Vec3::Z * top, Vec3::Z);
                        stroke(
                            &mut body,
                            MaskOp::Raise,
                            MaskReach::Through,
                            radius * 0.7,
                            &[under],
                        );
                    }
                    body.begin_stroke();
                    (reach, body, Vec::new())
                });
                for step in 0..13 {
                    let x = step as f32 * radius * 0.02;
                    let round = Vec3::new(x, 0.0, (top * top - x * x).max(0.0).sqrt());
                    let stamp = if name == "ball" {
                        on(round, round.normalize())
                    } else {
                        on(Vec3::new(x, 0.0, top), Vec3::Z)
                    };
                    for (reach, body, took) in &mut bodies {
                        let mut stroke = MaskStroke::new(op).reaching(*reach);
                        let from = std::time::Instant::now();
                        let brush = brush(radius);
                        stroke.stamp(&brush, body, &stamp, Symmetry::OFF, Vec3::ZERO, &mut scratch);
                        took.push(from.elapsed().as_secs_f64() * 1000.0);
                    }
                }
                let [through, one_side] = bodies.map(|(_, _, mut took)| {
                    took.sort_by(f64::total_cmp);
                    took[6]
                });
                println!("{name}, {radius} voxels, {op:?}: {through:.1} ms, {one_side:.1} ms");
            }
        }
    }
}

/// A twin is asked for of the stroke's own stamp, never of another twin.
#[test]
#[cfg(debug_assertions)]
#[should_panic(expected = "a stamp a symmetry carried is no stroke's own")]
fn a_twin_given_as_the_stroke_s_own_stamp_is_refused() {
    let stamp = Stamp::new(Vec3::splat(2.0), Vec3::Y, BrushDirection::Add);
    let twin = Symmetry::X.twins(Vec3::ZERO).copies()[0].carry(&stamp);
    let volume = Volume::new(VOXEL);
    let _ = behind(&volume, &twin, &twin, 1.0, &mut Twins::default());
}

/// What is kept from stamp to stamp is had again by the copy it was kept for,
/// which a carried stamp alone says (issues 605 and 839): along a stroke near
/// the middle, where the copies come over the same bricks, each twin's shares
/// are those worked out with nothing kept. The folded sheet is not its own image,
/// so that no twin has another's.
#[test]
fn a_twin_has_again_only_what_was_kept_for_its_copy() {
    // Three voxels thick, its folds as steep as 60 degrees.
    let folds = |at: Vec3| 3.0 * (at.x * 0.5 + at.y * 0.25 + 0.4).sin();
    let volume = solid(|at| {
        let sheet = (at.z - folds(at)).abs() * 0.6 - 1.5;
        sheet.max(at.abs().max_element() - 22.0)
    });
    let radius = 7.0 * VOXEL;
    let symmetry = Symmetry::X.with_radial(4, MirrorAxis::Z);
    let bricks: Vec<BrickCoord> = bricks_between(IVec3::splat(-2), IVec3::splat(1)).collect();
    let mut kept = Twins::default();
    let mut told = 0;
    for step in 0..6 {
        // On a flank, which the undersides of the folds beside it face.
        let at = Vec3::new(step as f32 * 0.4 - 2.5, 1.5, 0.0);
        let at = at + Vec3::Z * (folds(at) + 2.5);
        let stamp = on(at, volume.gradient_world(at * VOXEL));
        let stamp = OneSide::found(&volume, &stamp, radius);
        kept.start();
        for twin in symmetry.twins(Vec3::ZERO).stamps(&stamp) {
            let shares = |twins: &mut Twins| {
                let mut side = OneSide::of(&volume, &stamp, &twin, radius, twins);
                let shares = side.of_bricks(&volume, &bricks);
                side.behind = None;
                (shares, side.of_bricks(&volume, &bricks))
            };
            let (with, _) = shares(&mut kept);
            let (alone, by_the_way_it_faces) = shares(&mut Twins::default());
            told += usize::from(alone != by_the_way_it_faces);
            assert!(with == alone, "stamp {step}, by {:?}", twin.twin);
        }
    }
    // Control: what is behind is asked, and has a say.
    assert!(told > 20 && kept.held() > 0, "it had a say for {told} twins");
}

/// A twin on a body that is not its own image takes of each voxel what the
/// stamp takes of the voxel it is the image of, on the body turned round: what
/// is behind it is asked through its copy, and not where the stamp is.
#[test]
fn a_twin_takes_what_the_stamp_takes_of_the_image_of_the_body() {
    let folds = |at: Vec3| 3.0 * (at.x * 0.5 + at.y * 0.25 + 0.4).sin();
    let sheet =
        |at: Vec3| ((at.z - folds(at)).abs() * 0.6 - 1.5).max(at.abs().max_element() - 22.0);
    let radius = 7.0 * VOXEL;
    let own = solid(sheet);
    let at = Vec3::new(-2.0, 1.5, 0.0);
    let at = at + Vec3::Z * (folds(at) + 2.5);
    let stamp = OneSide::found(&own, &on(at, own.gradient_world(at * VOXEL)), radius);
    // Of a voxel, how much is taken; `plain` leaves out what is behind.
    let shares = |volume: &Volume, stamp: &Stamp, twin: &Stamp, plain: bool| {
        let mut side = OneSide::of(volume, stamp, twin, radius, &mut Twins::default());
        if plain {
            side.behind = None;
        }
        let bricks: Vec<BrickCoord> = bricks_between(IVec3::splat(-2), IVec3::splat(1)).collect();
        let shares = side.of_bricks(volume, &bricks);
        move |voxel: IVec3| {
            let coord = BrickCoord::containing(voxel);
            let [x, y, z] = (voxel - coord.origin()).to_array().map(|at| at as usize);
            let place = bricks.iter().position(|one| *one == coord).expect("one of them");
            shares[place].at(brick_index(x, y, z))
        }
    };
    let of_stamp = shares(&own, &stamp, &stamp, false);
    let symmetry = Symmetry::X.with_radial(4, MirrorAxis::Z);
    for twin in symmetry.twins(Vec3::ZERO).stamps(&stamp).skip(1) {
        let flip = VoxelFlip::of(twin.twin, VOXEL).expect("voxels to voxels");
        let back = twin.twin.inverse();
        let image = solid(|at| sheet(back.point(at)));
        let of_twin = shares(&image, &stamp, &twin, false);
        let plain = shares(&image, &stamp, &twin, true);
        let (mut told, mut wrong) = (0, 0);
        for voxel in voxels().filter(|voxel| voxel.abs().max_element() < 14) {
            let there = flip.image(voxel);
            told += usize::from(of_twin(there) != plain(there));
            wrong += usize::from(of_twin(there) != of_stamp(voxel));
        }
        assert!(told > 50, "what is behind had a say of {told} voxels");
        assert_eq!(wrong, 0, "by {:?}", twin.twin);
    }
}
