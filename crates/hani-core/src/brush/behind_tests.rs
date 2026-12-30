// SPDX-License-Identifier: AGPL-3.0-only

//! What a stamp paints of a form that turns away from it and is still in
//! plain sight, and what it leaves of one behind it (issue 706). The far sides
//! of walls and balls are `facing_tests.rs`'s.

use glam::{IVec3, Quat, Vec2, Vec3};

use super::super::facing::tests::{BLUE, RED, Touch, covered, on, paint_of, slab, solid};
use super::*;
use crate::brush::{Flip, MirrorAxis, Stamp, Symmetry};
use crate::paint::field::BARE;

const VOXEL: f32 = 0.25;

/// A ridge along y whose flanks rise at `degrees`, its crest at 2 mm, on a
/// flat at nought.
fn ridge(degrees: f32) -> impl Fn(Vec3) -> f32 + Sync + Copy {
    ridge_on(0.0, degrees)
}

/// The same on a flat at `foot`.
fn ridge_on(foot: f32, degrees: f32) -> impl Fn(Vec3) -> f32 + Sync + Copy {
    let (sin, cos) = degrees.to_radians().sin_cos();
    move |at: Vec3| {
        (at.x.abs() * sin + (at.z - 2.0) * cos)
            .max(at.y.abs() - 9.0)
            .min(at.z - foot)
            .max(-9.0 - at.z)
    }
}

/// Each voxel of the same box.
fn each(coord: BrickCoord, lo: IVec3, hi: IVec3) -> impl Iterator<Item = (IVec3, usize)> {
    rows(coord, lo, hi).flat_map(move |(first, row)| {
        (0..=hi.x - lo.x).map(move |along| (first + IVec3::X * along, row + along as usize))
    })
}

/// A stroke down the middle of its flank at +x, turned by `turn` with it.
fn along_a_flank(degrees: f32, turn: Quat) -> Vec<Stamp> {
    let (sin, cos) = degrees.to_radians().sin_cos();
    (0..9)
        .map(|step| {
            let at = Vec3::Z * 2.0 + Vec3::new(cos, 0.0, -sin) * 0.4;
            let along = Vec3::Y * (step as f32 - 4.0) * 0.5;
            on(turn * (at + along), turn * Vec3::new(sin, 0.0, cos))
        })
        .collect()
}

/// A stroke along one flank of a ridge covers the other, in plain sight across
/// the crest, whichever way the crest lies to the lattice. Until issue 706, 91
/// to 112 of some 120 vertices of a low ridge of 60 degrees were left bare. A
/// tall one, all of whose near flank the brush is on, is a leaf's edge from 60.
#[test]
fn the_far_flank_of_a_ridge_is_covered() {
    for (foot, degrees) in
        [(0.0_f32, 45.0_f32), (0.0, 60.0), (0.0, 66.0), (-6.0, 50.0), (-6.0, 55.0)]
    {
        for turned in [0.0_f32, 17.0, 30.0, 45.0] {
            let turn = Quat::from_rotation_z(turned.to_radians());
            let shape = ridge_on(foot, degrees);
            let mut volume = solid(VOXEL, false, |at| shape(turn.inverse() * at), |_| BARE);
            Touch::Loaded.stroke(&mut volume, 3.0, &along_a_flank(degrees, turn), Symmetry::OFF);
            let (_, least) = covered(&volume, |at, normal| {
                let (at, normal) = (turn.inverse() * at, turn.inverse() * normal);
                at.y.abs() < 1.5 && at.z > 0.8 && normal.x < -0.3
            });
            assert!(least > 0.5, "{degrees} on {foot} turned {turned}: {least}");
        }
    }
}

/// The ground of a rough body, by its height over a place.
fn rough(x: f32, y: f32) -> f32 {
    let turn = std::f32::consts::PI;
    0.4 * ((x * turn).sin() * (y * turn * 0.9 + 1.0).cos()
        + (x * turn * 0.6 + y * turn * 0.7).sin() * 0.9)
}

/// The distance to a ground of this height, near enough close to it.
fn over(height: impl Fn(f32, f32) -> f32, at: Vec3) -> f32 {
    let step = 0.02;
    let slope = Vec2::new(
        height(at.x + step, at.y) - height(at.x - step, at.y),
        height(at.x, at.y + step) - height(at.x, at.y - step),
    ) / (2.0 * step);
    (at.z - height(at.x, at.y)) / (1.0 + slope.length_squared()).sqrt()
}

/// One dab on rough ground leaves nothing bare near its middle, wherever it is
/// set down: 40 of 7,607 vertices were until issue 706.
#[test]
fn a_dab_on_rough_ground_leaves_no_bare_spots() {
    let bare = solid(VOXEL, false, |at| over(rough, at).max(-5.0 - at.z), |_| BARE);
    for place in 0..49 {
        let across = |step: i32| step as f32 * 0.93 - 2.8;
        let (x, y) = (across(place % 7), across(place / 7));
        let at = Vec3::new(x, y, rough(x, y));
        let mut volume = bare.duplicated(IVec3::ZERO);
        Touch::Loaded.stroke(&mut volume, 3.0, &[on(at, bare.gradient_world(at))], Symmetry::OFF);
        let (_, least) =
            covered(&volume, |to, _| to.z > -3.0 && (to - at).truncate().length() < 1.0);
        assert!(least > 0.25, "at {at}: {least} at the least");
    }
}

/// A crumpled sheet, by its middle's height over a place.
fn crumpled(x: f32, y: f32) -> f32 {
    0.8 * ((x * 1.1).sin() * (y * 0.9 + 1.0).cos() + (x * 0.7 + y * 1.2).sin() * 0.7)
}

/// A dab on a crumpled sheet, a cloak in folds, covers its near side and
/// leaves its back, though parts of the back lean toward the stamp: 233 of
/// 5,286 vertices of the back were painted until issue 706.
#[test]
fn the_back_of_a_fold_stays_bare() {
    const HALF: f32 = 0.4;
    let bare = solid(VOXEL, false, |at| over(crumpled, at).abs() - HALF, |_| BARE);
    for place in 0..16 {
        let across = |step: i32| step as f32 * 1.7 - 2.6;
        let (x, y) = (across(place % 4), across(place / 4));
        let from = Vec3::new(x, y, 9.0);
        let at = crate::raycast(&bare, from, -Vec3::Z, 20.0).expect("the sheet").position;
        let mut volume = bare.duplicated(IVec3::ZERO);
        Touch::Loaded.stroke(&mut volume, 3.0, &[on(at, bare.gradient_world(at))], Symmetry::OFF);
        let near = |to: Vec3| (to - at).length() < 2.0;
        let (_, least) = covered(&volume, |to, _| near(to) && over(crumpled, to) > HALF * 0.3);
        assert!(least > 0.25, "at {at}: {least} at the least of the near side");
        let (back, _) = covered(&volume, |to, _| near(to) && over(crumpled, to) < -HALF * 0.3);
        assert!(back < 0.01, "at {at}: {back} of the back");
    }
}

/// The same of a sheet in sharp folds of 45 degrees, 4 mm high: the next flank
/// is side on to the stamp and so is its back, and only the stamp's own back is
/// turned further. That is enough to ask of (`Under::anything_to_ask`).
#[test]
fn the_back_of_the_next_flank_of_a_fold_stays_bare() {
    const HALF: f32 = 0.3;
    let fold = |at: Vec3| {
        let along = at.x.rem_euclid(8.0);
        (at.z + 2.0 - along.min(8.0 - along)) * std::f32::consts::FRAC_1_SQRT_2
    };
    let bare = solid(VOXEL, false, |at| fold(at).abs() - HALF, |_| BARE);
    let mut backs = 0.0;
    for step in 0..8 {
        let from = Vec3::new(0.2 + 0.45 * step as f32, 0.1 * step as f32, 9.0);
        let at = crate::raycast(&bare, from, -Vec3::Z, 20.0).expect("the sheet").position;
        let mut volume = bare.duplicated(IVec3::ZERO);
        Touch::Loaded.stroke(&mut volume, 3.0, &[on(at, bare.gradient_world(at))], Symmetry::OFF);
        let near = |to: Vec3, _: Vec3| (to - at).length() < 2.0 && fold(to) < -HALF * 0.3;
        backs += covered(&volume, near).0 / 8.0;
    }
    assert!(backs < 0.03, "{backs} of the backs");
}

/// The underside of a limb narrower than the brush is behind it, though the
/// stamp gets there round both its sides and nowhere is it flat against the
/// top: by one threshold on the angle it was painted.
#[test]
fn the_underside_of_a_limb_stays_bare() {
    for (wide, tall) in [(2.0_f32, 2.0_f32), (3.0, 2.0), (4.0, 2.0), (2.0, 4.0)] {
        let limb = move |at: Vec3| {
            let out = Vec2::new(at.x / wide, at.z / tall).length();
            let slope =
                Vec2::new(at.x / (wide * wide), at.z / (tall * tall)).length() / out.max(1e-3);
            if out < 0.05 { -1.0 } else { (out - 1.0) / slope }
        };
        let mut volume = solid(VOXEL, false, limb, |_| BARE);
        let stamps: Vec<Stamp> =
            (0..9).map(|step| on(Vec3::new(0.0, step as f32 * 0.5 - 2.0, tall), Vec3::Z)).collect();
        Touch::Loaded.stroke(&mut volume, 6.0, &stamps, Symmetry::OFF);
        let (under, _) = covered(&volume, |at, normal| normal.z < -0.17 && at.y.abs() < 1.5);
        assert!(under < 0.01, "{wide} by {tall}: {under} of its underside");
    }
}

/// How far from the middle of a leaf 12 by 7 mm a place is, one at its rim.
fn out_on_a_leaf(at: Vec3) -> f32 {
    (at.x / 6.0).powi(2) + (at.y / 3.5).powi(2)
}

/// Such a leaf, `half` as thick from its middle, thinning to its rim.
fn leaf(half: f32) -> impl Fn(Vec3) -> f32 + Sync + Copy {
    move |at: Vec3| {
        let slope = Vec2::new(at.x / 18.0, at.y / 6.125) * half;
        (at.z.abs() - half * (1.0 - out_on_a_leaf(at))) / (1.0 + slope.length_squared()).sqrt()
    }
}

/// A stamp set down on a body from above.
fn from_above(volume: &Volume, x: f32, y: f32) -> Stamp {
    let hit = crate::raycast(volume, Vec3::new(x, y, 9.0), -Vec3::Z, 20.0).expect("the leaf");
    on(hit.position, volume.gradient_world(hit.position))
}

/// What the way it faces alone keeps off the back of a leaf stays off it, though
/// its rim is as blunt as a ridge the paint goes over: however thick, whatever
/// the brush, in the middle and toward the rim. It is asked of each stamp, so it
/// holds for any number of strokes.
#[test]
fn the_back_of_a_leaf_takes_no_more_than_the_way_it_faces_says() {
    for (half, from_the_middle) in [(0.4_f32, 2.4_f32), (0.8, 2.4), (1.2, 1.5)] {
        let volume = solid(VOXEL, false, leaf(half), |_| BARE);
        for radius in [2.0_f32, 4.0, 6.0] {
            for (x, y) in [(0.0, 0.0), (3.3, 0.0), (0.0, from_the_middle), (-2.0, from_the_middle)]
            {
                let stamp = from_above(&volume, x, y);
                let Some(behind) = asked(&volume, &stamp, radius) else {
                    continue;
                };
                let side = super::super::facing::on_its_side(&volume, &stamp, radius).surface;
                let (lo, hi) = volume.voxel_bounds(stamp.centre - radius, stamp.centre + radius);
                for coord in crate::paint::field::bricks_between(
                    BrickCoord::containing(lo).0,
                    BrickCoord::containing(hi).0,
                ) {
                    let (lo, hi) = (lo.max(coord.origin()), hi.min(coord.max_voxel()));
                    for (voxel, _) in each(coord, lo, hi) {
                        let at = voxel.as_vec3() * VOXEL;
                        let slope = surface::gradient(|voxel| volume.sample_voxel(voxel), voxel);
                        if at.z >= 0.0 || slope.z >= -0.5 || out_on_a_leaf(at) > 0.85 {
                            continue;
                        }
                        let (now, faces) =
                            (takes(Some(&behind), [&side], voxel, slope)[0], side.takes(slope));
                        assert!(
                            now <= faces + 0.02,
                            "{half} thick, {radius} mm at {x}, {y}: {now} at {at}, not {faces}"
                        );
                    }
                }
            }
        }
    }
}

/// Five strokes down a leaf leave its back bare but by the rim: down its middle
/// under a brush as wide as it is, and by its rim under a small one. There 0.07 of
/// it is covered, and with `ABOUT` (`facing.rs`) from 0.5 to 0.65 it is 0.94.
#[test]
fn strokes_down_a_leaf_leave_its_back_bare() {
    for (y, radius, out) in [(0.0, 4.0, 0.7), (2.4, 2.0, 0.85)] {
        let mut volume = solid(VOXEL, false, leaf(1.2), |_| BARE);
        let stamps: Vec<Stamp> =
            (0..12).map(|step| from_above(&volume, step as f32 * 0.6 - 3.3, y)).collect();
        for _ in 0..5 {
            Touch::Loaded.stroke(&mut volume, radius, &stamps, Symmetry::OFF);
            let _ = volume.end_stroke();
        }
        let back = |at: Vec3, normal: Vec3| {
            normal.z < -0.5 && at.z < 0.0 && at.y >= y && out_on_a_leaf(at) < out
        };
        let (back, _) = covered(&volume, back);
        assert!(back < 0.2, "{back} of its back");
    }
}

/// A plate the stamp does not get to and that is behind nothing takes what it
/// always did: the one beside the plate the stamp is on.
#[test]
fn a_plate_beside_another_is_painted_with_it() {
    let plates = |at: Vec3| slab(Vec3::new(at.x.abs() - 3.0, at.y, at.z), Vec3::new(2.5, 6.0, 0.5));
    let mut volume = solid(VOXEL, false, plates, |_| BARE);
    Touch::Loaded.stroke(&mut volume, 5.0, &[on(Vec3::new(1.5, 0.0, 0.5), Vec3::Z)], Symmetry::OFF);
    let beside = |at: Vec3| at.y.abs() < 1.0 && at.x < -0.8 && at.x > -1.6;
    let (_, least) = covered(&volume, |at, normal| beside(at) && normal.z > 0.9);
    assert!(least > 0.3, "{least} of the plate beside");
    let (back, _) = covered(&volume, |at, normal| beside(at) && normal.z < -0.9);
    assert!(back < 0.01, "{back} of its back");
}

fn under<'a, W>(
    volume: &'a Volume,
    bricks: &'a [(BrickCoord, IVec3, IVec3)],
    at: Vec3,
    (lo, hi): (IVec3, IVec3),
    within: W,
) -> Under<'a, W> {
    Under { volume, flip: None, bricks, from: [at; 2], lo, hi, within }
}

/// What is behind a stamp of `radius` at `at`, asked by itself.
fn asked(volume: &Volume, stamp: &Stamp, radius: f32) -> Option<Behind> {
    let at = stamp.centre;
    let (lo, hi) = volume.voxel_bounds(at - radius, at + radius);
    let (first, last) = (BrickCoord::containing(lo).0, BrickCoord::containing(hi).0);
    let bricks: Vec<_> = crate::paint::field::bricks_between(first, last)
        .map(|coord| (coord, lo.max(coord.origin()), hi.min(coord.max_voxel())))
        .collect();
    let within = |to: Vec3, times: f32| to.distance(at) <= radius * times;
    let stamp = super::super::facing::on_its_side(volume, stamp, radius);
    under(volume, &bricks, at, (lo, hi), within).behind(&[stamp.surface], &mut Twins::default())
}

/// Ground with nothing turned away from the stamp is not asked about, nor is a
/// flat wall, whose back is turned right about, so the paint is to the bit what
/// the way each faces says.
#[test]
fn open_ground_is_not_asked_about() {
    let ball = solid(VOXEL, false, |at| at.length() - 10.0, |_| BARE);
    let flat = solid(VOXEL, false, |at| at.z, |_| BARE);
    let gentle = solid(VOXEL, false, ridge(40.0), |_| BARE);
    for way in [Vec3::Z, Vec3::new(1.0, 2.0, -0.7), Vec3::new(-0.3, 0.1, 0.9)] {
        let way = way.normalize();
        assert!(asked(&ball, &on(way * 10.0, way), 4.0).is_none(), "{way}");
    }
    assert!(asked(&flat, &on(Vec3::ZERO, Vec3::Z), 4.0).is_none());
    assert!(asked(&gentle, &on(Vec3::Z * 2.0, Vec3::Z), 4.0).is_none());
    let wall = solid(VOXEL, false, |at| at.z.abs() - 0.5, |_| BARE);
    assert!(asked(&wall, &on(Vec3::Z * 0.5, Vec3::Z), 4.0).is_none());
    let steep = solid(VOXEL, false, ridge(66.0), |_| BARE);
    assert!(asked(&steep, &along_a_flank(66.0, Quat::IDENTITY)[4], 3.0).is_some());
}

/// Where the bricks end has no say: the same fold wherever it lies among them
/// takes the same paint to the bit, under as few bricks as one core takes and
/// as many as are shared out.
#[test]
fn it_is_the_same_wherever_the_bricks_end() {
    let painted = |by: IVec3| {
        let by_mm = by.as_vec3() * VOXEL;
        let shape = ridge(66.0);
        let sheet = move |at: Vec3| {
            let at = at - by_mm;
            shape(at).abs().max(at.abs().max_element() - 5.0) - 0.4
        };
        let mut volume = solid(VOXEL, false, sheet, |_| BARE);
        let at = Vec3::new(0.6, 0.1, 1.0);
        let stamp = on(at + by_mm, Vec3::new(0.91, 0.0, 0.41));
        Touch::Loaded.stroke(&mut volume, 3.0, &[stamp], Symmetry::OFF);
        let mut painted: Vec<_> = paint_of(&volume)
            .into_iter()
            .filter(|(_, rgba)| *rgba != BARE)
            .map(|(voxel, rgba)| ((voxel - by).to_array(), rgba))
            .collect();
        painted.sort_unstable();
        painted
    };
    let here = painted(IVec3::ZERO);
    assert!(here.len() > 1000, "{} voxels", here.len());
    for by in [IVec3::new(16, 16, 16), IVec3::new(5, -9, 13), IVec3::new(-15, 1, -8)] {
        assert_eq!(painted(by), here, "moved by {by}");
    }
}

/// Both sides of a mirror take the same of a fold to the bit, across a plane
/// through voxels and one half way between them.
#[test]
fn a_mirror_paints_a_fold_alike() {
    for about in [0.0_f32, 3.5] {
        let middle = Vec3::X * about * VOXEL;
        let shape = ridge(66.0);
        let sheet = move |at: Vec3| {
            // In half voxels, which the reflection does not round.
            let across = ((at.x / VOXEL).round() - about).abs() * VOXEL;
            shape(Vec3::new(across - 3.0, at.y, at.z)).abs().max(across - 8.0) - 0.4
        };
        let mut volume = solid(VOXEL, false, sheet, |_| BARE);
        let at = Vec3::new(3.6, 0.1, 1.0) + middle;
        let stamps = [on(at, Vec3::new(0.91, 0.0, 0.41)), on(at + Vec3::Y, Vec3::X)];
        let flip = Flip::mirror(Vec3::new(-1.0, 1.0, 1.0), middle);
        let flip = VoxelFlip::of(flip, VOXEL).expect("voxels to voxels");
        assert_eq!(flip.image(IVec3::ZERO).x as f32, about * 2.0, "the fixture's plane");
        Touch::Loaded.stroke_about(&mut volume, 3.0, &stamps, Symmetry::X, middle);
        let painted: Vec<_> =
            paint_of(&volume).into_iter().filter(|(_, rgba)| *rgba != BARE).collect();
        assert!(painted.len() > 1000, "{} voxels", painted.len());
        for (voxel, rgba) in painted {
            let image = flip.image(voxel);
            assert_eq!(volume.paint().at(image), rgba, "{voxel} and {image} about {about}");
        }
    }
}

/// The marks a twin has from another are those it would work out for itself, on
/// a body the same on all eight sides; and round one that is not, it does.
#[test]
fn a_twin_has_the_marks_it_would_work_out() {
    let symmetry = Symmetry::X.with_axis(MirrorAxis::Y, true).with_axis(MirrorAxis::Z, true);
    let radius = 3.0;
    for dented in [false, true] {
        // Pleats of 4 mm across x, above and below.
        let shape = move |at: Vec3| {
            let along = at.x.abs().rem_euclid(4.0);
            let body = (at.z.abs() - 1.0 - 1.25 * along.min(4.0 - along)) / 1.6;
            if dented && at.x < -2.0 && at.y < 0.0 { body + 0.3 } else { body }
        };
        let volume = solid(VOXEL, false, shape, |_| BARE);
        let from = crate::raycast(&volume, Vec3::new(1.2, 0.8, 9.0), -Vec3::Z, 20.0);
        let at = from.expect("the body").position;
        let stamp =
            super::super::facing::on_its_side(&volume, &on(at, volume.gradient_world(at)), radius);
        let (lo, hi) = volume.voxel_bounds(at - radius, at + radius);
        let mut twins = Twins::default();
        for (flip, _) in symmetry.twins(Vec3::ZERO).stamps(&stamp) {
            let flip = VoxelFlip::of(flip, VOXEL);
            let image = |voxel: IVec3| flip.map_or(voxel, |flip| flip.image(voxel));
            let (one, other) = (image(lo), image(hi));
            let (first, last) = (one.min(other), one.max(other));
            let (from, to) = (BrickCoord::containing(first).0, BrickCoord::containing(last).0);
            let bricks: Vec<_> = crate::paint::field::bricks_between(from, to)
                .map(|coord| (coord, first.max(coord.origin()), last.min(coord.max_voxel())))
                .collect();
            let within = |to: Vec3, times: f32| to.distance(at) <= radius * times;
            let asked = Under { flip, ..under(&volume, &bricks, at, (lo, hi), within) };
            let given = asked.behind(&[stamp.surface], &mut twins).expect("something to ask");
            let own = asked.behind(&[stamp.surface], &mut Twins::default()).expect("the same");
            assert!(!own.marks.bricks.is_empty(), "the fixture");
            for (coord, lo, hi) in &bricks {
                for (voxel, _) in each(*coord, *lo, *hi) {
                    assert_eq!(given.mark(voxel), own.mark(voxel), "{voxel} by {flip:?}");
                }
            }
        }
        let worked_out = twins.known.len();
        assert!(if dented { worked_out > 1 } else { worked_out == 1 }, "{worked_out} times");
    }
}

/// What a twin asks of another stamp's marks is not the same question from
/// somewhere else, of another side, or of the same place by a later stamp: each
/// is worked out for itself, though the body is the same on both sides of x.
#[test]
fn marks_are_shared_of_one_question_alone() {
    let pleats = |at: Vec3| {
        let along = at.x.abs().rem_euclid(4.0);
        (at.z.abs() - 1.0 - 1.25 * along.min(4.0 - along)) / 1.6
    };
    let volume = solid(VOXEL, false, pleats, |_| BARE);
    let at = Vec3::new(1.2, 0.8, 2.5);
    let side = |way: Vec3| {
        super::super::facing::on_its_side(&volume, &on(at, way.normalize()), 0.5).surface
    };
    let (one, other) = (side(Vec3::new(-1.25, 0.0, 1.0)), side(Vec3::new(1.25, 0.0, 1.0)));
    let across = VoxelFlip::of(Flip::mirror(Vec3::new(-1.0, 1.0, 1.0), Vec3::ZERO), VOXEL)
        .expect("voxels to voxels");
    // What a twin finds that follows one of `radius` over the plane of x.
    let marks = |before: Option<f32>, at: Vec3, side: Side, again: bool| {
        let mut twins = Twins::default();
        let ask =
            |twins: &mut Twins, flip: Option<VoxelFlip>, at: Vec3, side: Side, radius: f32| {
                let (lo, hi) = volume.voxel_bounds(at - radius, at + radius);
                let (a, b) = flip.map_or((lo, hi), |flip| (flip.image(lo), flip.image(hi)));
                let (first, last) = (a.min(b), a.max(b));
                let (from, to) = (BrickCoord::containing(first).0, BrickCoord::containing(last).0);
                let bricks: Vec<_> = crate::paint::field::bricks_between(from, to)
                    .map(|coord| (coord, first.max(coord.origin()), last.min(coord.max_voxel())))
                    .collect();
                let within = |to: Vec3, times: f32| to.distance(at) <= radius * times;
                let found = Under { flip, ..under(&volume, &bricks, at, (lo, hi), within) }
                    .behind(&[side], twins);
                let mark = |voxel| found.as_ref().map(|behind| behind.mark(voxel));
                bricks
                    .iter()
                    .flat_map(|(coord, lo, hi)| each(*coord, *lo, *hi))
                    .map(|(voxel, _)| (voxel, mark(voxel)))
                    .collect::<Vec<_>>()
            };
        if let Some(radius) = before {
            ask(&mut twins, Some(across), Vec3::new(1.2, 0.8, 2.5), one, radius);
        }
        if again {
            twins.start();
        }
        ask(&mut twins, None, at, side, 3.0)
    };
    let own = |at, side| marks(None, at, side, false);
    let asked = |found: &[(IVec3, Option<Mark>)]| found.iter().any(|(_, mark)| mark.is_some());
    assert!(asked(&own(at, one)) && own(at, one) != own(at, other), "the fixture");
    // A plane between voxels: its twin is asked in the room, from its own place.
    let beside = at + Vec3::Y * 5.0;
    assert_eq!(marks(Some(3.0), beside, one, false), own(beside, one), "from another place");
    assert_eq!(marks(Some(3.0), at, other, false), own(at, other), "of another side");
    assert_eq!(marks(Some(1.0), at, one, true), own(at, one), "of an earlier stamp");
}

/// A twin follows its stamp's marks past a change to one side of the body that
/// they were not read from, and works out its own round one that they were: to
/// the voxel, a slope being read a voxel past the box.
#[test]
fn marks_are_followed_round_what_they_are_read_from() {
    let pleats = |at: Vec3| {
        let along = at.x.abs().rem_euclid(4.0);
        (at.z.abs() - 1.0 - 1.25 * along.min(4.0 - along)) / 1.6
    };
    let (at, way, radius) = (Vec3::new(1.2, 0.8, 2.5), Vec3::new(-1.25, 0.0, 1.0), 3.0);
    let across = VoxelFlip::of(Flip::mirror(Vec3::new(-1.0, 1.0, 1.0), Vec3::ZERO), VOXEL)
        .expect("voxels to voxels");
    for (past, followed) in [(ROUND, false), (ROUND + 1, false), (ROUND + 2, true)] {
        let mut volume = solid(VOXEL, false, pleats, |_| BARE);
        let (lo, hi) = volume.voxel_bounds(at - radius, at + radius);
        // In the body beside the twin's box, along y, which the mirror keeps.
        let changed = across.image(IVec3::new((lo.x + hi.x) / 2, hi.y + past, 0));
        let place = changed.as_vec3() * VOXEL;
        volume.edit_box(place - VOXEL * 0.1, place + VOXEL * 0.1, |at, held| {
            if at.distance(place) < VOXEL * 0.5 { held + 0.25 } else { held }
        });
        let stamp = super::super::facing::on_its_side(&volume, &on(at, way.normalize()), radius);
        let mut twins = Twins::default();
        for flip in [None, Some(across)] {
            let (one, other) = flip.map_or((lo, hi), |flip| (flip.image(lo), flip.image(hi)));
            let (first, last) = (one.min(other), one.max(other));
            let (from, to) = (BrickCoord::containing(first).0, BrickCoord::containing(last).0);
            let bricks: Vec<_> = crate::paint::field::bricks_between(from, to)
                .map(|coord| (coord, first.max(coord.origin()), last.min(coord.max_voxel())))
                .collect();
            let within = |to: Vec3, times: f32| to.distance(at) <= radius * times;
            let found = Under { flip, ..under(&volume, &bricks, at, (lo, hi), within) }
                .behind(&[stamp.surface], &mut twins);
            assert!(found.is_some(), "the fixture");
        }
        assert_eq!(twins.known.len() == 1, followed, "changed {past} voxels past the stamp's box");
    }
}

/// Smooth on the near side of a fold mixes no paint of its back in and leaves
/// it as it was.
#[test]
fn smooth_neither_reads_nor_writes_the_back_of_a_fold() {
    let front = |at: Vec3| over(crumpled, at) > 0.0;
    let two = |voxel: IVec3| if front(voxel.as_vec3() * VOXEL) { RED } else { BLUE };
    let bare = solid(VOXEL, false, |at| over(crumpled, at).abs() - 0.4, two);
    let from = Vec3::new(-0.9, 0.8, 9.0);
    let at = crate::raycast(&bare, from, -Vec3::Z, 20.0).expect("the sheet").position;
    let mut volume = bare.duplicated(IVec3::ZERO);
    Touch::Smooth.stroke(&mut volume, 3.0, &[on(at, bare.gradient_world(at))], Symmetry::OFF);
    // The middle of the sheet is both sides'.
    let off = |voxel: IVec3| over(crumpled, voxel.as_vec3() * VOXEL).abs() > 0.3;
    let mut most = [0; 2];
    for ((voxel, was), (_, is)) in paint_of(&bare).into_iter().zip(paint_of(&volume)) {
        if off(voxel) {
            let by = was.iter().zip(is).map(|(was, is)| was.abs_diff(is)).max().expect("four");
            let side = &mut most[usize::from(was == RED)];
            *side = by.max(*side);
        }
    }
    // Of 210 and 180 that a mean of the two halves would move them by. What is
    // left is of the voxels in the middle of the sheet, and at the brush's rim.
    assert!(
        most[0] < 30 && most[1] < 15,
        "the back changed by {}, the front by {}",
        most[0],
        most[1]
    );
}

/// A voxel's marks are read as they were made: where the stamp gets to, what
/// is clear is taken whatever way it faces; where it does not, what is behind
/// is left.
#[test]
fn a_mark_is_what_it_says() {
    let mut marks = Box::new([CLEAR; BRICK_VOXELS]);
    marks[0] = REACHED | CLEAR;
    marks[1] = REACHED;
    marks[2] = 0;
    let marks: Marks = [(BrickCoord(IVec3::ZERO), marks)].into_iter().collect();
    let behind = Behind { marks: Arc::new(marks), of: None };
    let share = |x: i32, faces: f32| behind.share(IVec3::new(x, 0, 0), faces);
    assert_eq!([share(0, 0.0), share(1, 0.0), share(1, 0.4)], [1.0, 0.0, 0.4]);
    assert_eq!([share(2, 1.0), share(3, 0.3), share(-1, 0.3)], [0.0, 0.3, 0.3]);
}

/// Ridges along y whose flanks rise at `degrees`, `high` mm from the foot of
/// one to its crest, on a deep block with its crests at nought.
fn ridges(high: f32, degrees: f32) -> impl Fn(Vec3) -> f32 + Sync + Copy {
    let (sin, cos) = degrees.to_radians().sin_cos();
    let half = high * cos / sin;
    move |at: Vec3| {
        // Off the nearest crest.
        let x = (at.x + half).rem_euclid(half * 2.0) - half;
        (x.abs() * sin + at.z * cos).max(-high - 2.0 - at.z)
    }
}

/// The rule a voxel at a time, with nothing kept or passed over: what
/// [`Under::behind`] is to say of every voxel it is asked of. It asks the same
/// functions of a voxel, so what it holds is that keeping an answer and passing
/// voxels over change none, and not what those functions say.
fn plainly<W: Within>(under: &Under<'_, W>, sides: &[Side]) -> Vec<(IVec3, Mark)> {
    let volume = under.volume;
    let field = Field::over(volume, under.flip, under.lo, under.hi);
    let reached = under.reached(&field, &mut Kept::default());
    let mark = |voxel: IVec3, value: f32, slope: Vec3| {
        let opposed = opposed(sides, slope, slope.length());
        let at = under.asked(voxel);
        let within = under.within.within(at.as_vec3() * volume.voxel_size(), 1.0);
        if slope.length() < A_SLOPE || opposed >= 1.0 || !within {
            return None;
        }
        let foot = surface::foot_of(at, value, slope)?;
        let (cell, there) = field.which(foot.at, foot.normal).of(&reached)?;
        let takes: Vec<_> = sides.iter().map(|side| side.takes(slope)).collect();
        let all = takes.iter().all(|takes| *takes >= 1.0);
        let none = takes.iter().all(|takes| *takes <= 0.0);
        if if there { all } else { none } {
            return None;
        }
        let behind = Backs::default().behind(&field, &reached, &kept::By::Itself(cell, foot));
        let clear = ((1.0 - behind) * (1.0 - opposed) * f32::from(CLEAR)).round() as Mark;
        Some(if there { clear | REACHED } else { clear })
    };
    let mut marks = Vec::new();
    for (coord, lo, hi) in under.bricks {
        for (voxel, index) in each(*coord, *lo, *hi) {
            let own = volume.brick(*coord).filter(|own| can_hold_paint(own));
            let said = own.and_then(|own| {
                let value = own_value(own, index);
                let slope = under.asked_slope(volume.slope_in(own, voxel, index));
                PaintField::paintable(value).then(|| mark(voxel, value, slope)).flatten()
            });
            marks.push((voxel, said.unwrap_or(CLEAR)));
        }
    }
    marks
}

/// A ball that says of many points at once what it can, or the paint's own way
/// to a surface: a radius across it, and so many `times` one up and down.
#[derive(Debug, Clone, Copy)]
struct Reach {
    at: Vec3,
    axis: Vec3,
    radius: f32,
    ball: bool,
}

impl Within for Reach {
    fn within(&self, at: Vec3, times: f32) -> bool {
        let (gap, radius) = (at - self.at, self.radius);
        if self.ball {
            return gap.length() <= radius * times;
        }
        let up = gap.dot(self.axis);
        up.abs() <= radius * times && (gap - self.axis * up).length() <= radius
    }

    fn within_all(&self, at: Vec3, round: f32, times: f32) -> Option<bool> {
        let (gap, radius) = (at.distance(self.at), self.radius * times);
        let all = gap + round < radius - 1e-3;
        (self.ball && (all || gap - round > radius + 1e-3)).then_some(all)
    }
}

/// The boxes a stamp of this reach asks in: the bricks it is over and the box of
/// what it reads.
type Boxes = (Vec<(BrickCoord, IVec3, IVec3)>, (IVec3, IVec3));

impl Reach {
    /// As the paint has them.
    fn boxes(&self, volume: &Volume, flip: Option<VoxelFlip>) -> Boxes {
        let (at, radius) = (self.at, self.radius);
        let (lo, hi) = volume.voxel_bounds(at - radius, at + radius);
        let (one, other) = flip.map_or((lo, hi), |flip| (flip.image(lo), flip.image(hi)));
        let (first, last) = (one.min(other), one.max(other));
        let (from, to) = (BrickCoord::containing(first).0, BrickCoord::containing(last).0);
        let bricks = bricks_between(from, to)
            .map(|coord| (coord, first.max(coord.origin()), last.min(coord.max_voxel())))
            .collect();
        (bricks, volume.voxel_bounds(at - radius * BEYOND, at + radius * BEYOND))
    }
}

/// The copies a stamp is asked by here: itself, over two planes, and a quarter
/// turn.
fn copies() -> [Option<VoxelFlip>; 4] {
    let over = |signs| Flip::mirror(signs, Vec3::Y * 0.5 * VOXEL);
    let turned =
        Flip { linear: glam::Mat3::from_cols(Vec3::Y, Vec3::NEG_X, Vec3::Z), offset: Vec3::ZERO };
    let (x, y) = (Vec3::new(-1.0, 1.0, 1.0), Vec3::new(1.0, -1.0, 1.0));
    [Flip::IDENTITY, over(x), over(y), turned].map(|flip| VoxelFlip::of(flip, VOXEL))
}

/// Ridges across the lattice, tipped as well as turned.
fn tipped(at: Vec3) -> f32 {
    let turn = Quat::from_rotation_z(0.8) * Quat::from_rotation_x(0.25);
    ridges(3.4, 60.0)(turn.inverse() * at)
}

/// What is kept from stamp to stamp, and what is passed over many voxels at a
/// time, is only for speed: a stroke's stamps have the marks the plain rule
/// gives, by every copy, with cells as near as each other (ridges along the
/// lattice have many), at the edge of what a stamp reads, and after the shape has
/// changed in the middle of the stroke (issue 839).
#[test]
fn a_stroke_has_the_marks_of_the_plain_rule() {
    type Shape = (&'static str, fn(Vec3) -> f32);
    let shapes: [Shape; 5] = [
        ("saw", |at| ridges(3.4, 60.0)(at)),
        ("ridges", |at| ridges(1.4, 66.0)(at)),
        ("tipped", tipped),
        ("crumpled", |at| over(crumpled, at).abs() - 0.3),
        ("thin", |at| at.z.abs().max(at.x.abs() - 2.0) - 0.12),
    ];
    for (name, shape) in shapes {
        let mut volume = solid(VOXEL, false, shape, |_| BARE);
        let mut asked = 0;
        for (radius, ball) in [(0.7_f32, false), (1.5, true), (3.0, false), (4.5, true)] {
            let mut twins = Twins::default();
            for step in 0..5 {
                let over = Vec3::new(0.7 + step as f32 * 0.1, step as f32 * 0.3 - 0.8, 0.0);
                let from = over * radius.max(1.0) + Vec3::Z * 11.0;
                let Some(hit) = crate::raycast(&volume, from, -Vec3::Z, 22.0) else {
                    continue;
                };
                if step == 3 {
                    let dent = hit.position + Vec3::X;
                    volume.edit_box(dent - 1.5, dent + 1.5, |at, held| {
                        held.max((0.6 - at.distance(dent)) / VOXEL).min(OUTSIDE)
                    });
                }
                let normal = volume.gradient_world(hit.position).normalize_or(Vec3::Z);
                let stamp = on(hit.position, normal);
                let stamp = super::super::facing::on_its_side(&volume, &stamp, radius);
                let within = Reach { at: stamp.centre, axis: normal, radius, ball };
                let sides = [stamp.surface];
                // A stroke that waits keeps nothing meanwhile, and goes on the same.
                if step == 2 {
                    twins.rest();
                    assert_eq!(twins.held(), 0);
                }
                twins.start();
                for flip in copies() {
                    let (bricks, (lo, hi)) = within.boxes(&volume, flip);
                    let from = [stamp.centre; 2];
                    let under =
                        Under { volume: &volume, flip, bricks: &bricks, from, lo, hi, within };
                    let Some(behind) = under.behind(&sides, &mut twins) else {
                        continue;
                    };
                    for (voxel, mark) in plainly(&under, &sides) {
                        asked += usize::from(mark != CLEAR);
                        let said = behind.mark(voxel);
                        assert_eq!(said, mark, "{name}, {within:?}, {step} by {flip:?}: {voxel}");
                    }
                }
            }
        }
        assert!(asked > 1000, "{name}: only {asked}");
    }
}

/// So too where what a stamp reads ends in the middle of the form, wherever that is:
/// a line kept from a stamp that read less, or more, is asked again.
#[test]
fn what_is_kept_is_not_of_another_stamps_box() {
    let bar = |at: Vec3| {
        let lean = Quat::from_rotation_y(0.3) * at;
        slab(lean, Vec3::new(1.5, 6.0, 2.0))
    };
    // The last says less than how far off it is, as a stretched form does: a voxel's
    // foot is further from it, and more often past the box.
    let shapes: [&(dyn Fn(Vec3) -> f32 + Sync); 4] =
        [&bar, &tipped, &|at| over(crumpled, at).abs() - 0.6, &|at| tipped(at) * 0.6];
    let mut seed = 5_u32;
    let mut roll = |most: i32| {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 16) as i32 % most
    };
    for (place, shape) in shapes.into_iter().enumerate() {
        let volume = solid(VOXEL, false, shape, |_| BARE);
        let mut twins = Twins::default();
        let mut asked = 0;
        for round in 0..60 {
            let middle = IVec3::new(roll(12) - 6, roll(12) - 6, roll(12) - 6);
            let half = IVec3::new(roll(10) + 3, roll(10) + 3, roll(10) + 3);
            let (lo, hi) = (middle - half, middle + half);
            let bricks: Vec<_> =
                bricks_between(BrickCoord::containing(lo).0, BrickCoord::containing(hi).0)
                    .map(|coord| (coord, lo.max(coord.origin()), hi.min(coord.max_voxel())))
                    .collect();
            let way = Vec3::new(roll(9) as f32 - 4.0, roll(9) as f32 - 4.0, 3.0).normalize();
            let sides = [Side::at(way)];
            // From the surface nearest the middle, with a brush that gets to all.
            let from = middle.as_vec3() * VOXEL;
            let Some(hit) = crate::raycast(&volume, from + way * 14.0, -way, 28.0) else {
                continue;
            };
            let everywhere = |_: Vec3, _: f32| true;
            let under = under(&volume, &bricks, hit.position, (lo, hi), everywhere);
            twins.start();
            let Some(behind) = under.behind(&sides, &mut twins) else {
                continue;
            };
            for (voxel, mark) in plainly(&under, &sides) {
                asked += usize::from(mark != CLEAR);
                assert_eq!(behind.mark(voxel), mark, "shape {place}, {round}: {voxel}");
            }
        }
        assert!(asked > 500, "shape {place}: only {asked}");
    }
}

/// How a form bends is read half as far to the side of a line in as the form is
/// thick. Where that is past the stamp's box and the rest is not, the answer is for
/// that stamp alone: the next, whose box goes further, reads the form there. Two flat
/// faces that meet at 40 degrees, some 25 voxels apart, are back to back by a box that
/// ends too soon and not by the whole of it.
#[test]
fn what_is_read_past_a_stamps_box_is_not_kept() {
    let wedge = |at: Vec3| {
        let (sin, cos) = 20.0_f32.to_radians().sin_cos();
        (at.x.abs() * cos - (at.z + 8.5) * sin).max(at.z - 5.0)
    };
    let volume = solid(VOXEL, false, wedge, |_| BARE);
    let everywhere = |_: Vec3, _: f32| true;
    let (mut asked, mut unlike) = (0, 0);
    for (lean, foot) in [0.45_f32, 0.6, 0.8].into_iter().flat_map(|x| [-8, 0].map(|z| (x, z))) {
        let sides = [Side::at(Vec3::new(lean, 0.0, 1.0).normalize())];
        let mut twins = Twins::default();
        let mut marks_to = |foot: i32| {
            let (lo, hi) = (IVec3::new(-36, -10, foot), IVec3::new(36, 10, 26));
            let bricks: Vec<_> =
                bricks_between(BrickCoord::containing(lo).0, BrickCoord::containing(hi).0)
                    .map(|coord| (coord, lo.max(coord.origin()), hi.min(coord.max_voxel())))
                    .collect();
            let under = under(&volume, &bricks, Vec3::Z * 5.0, (lo, hi), everywhere);
            twins.start();
            let behind = under.behind(&sides, &mut twins).expect("something to ask");
            let plain = plainly(&under, &sides);
            for (voxel, mark) in &plain {
                assert_eq!(behind.mark(*voxel), *mark, "{lean}, to {foot}: {voxel}");
            }
            plain
        };
        let (short, whole) = (marks_to(foot), marks_to(foot - 20));
        let whole: std::collections::HashMap<_, _> = whole.into_iter().collect();
        asked += short.iter().filter(|(_, mark)| *mark != CLEAR).count();
        unlike += short.iter().filter(|(voxel, mark)| whole[voxel] != *mark).count();
    }
    assert!(asked > 500 && unlike > 20, "the fixture: {asked} asked, {unlike} by where it ends");
}

/// Of two cells as near, one the stamp reaches has a point before one it does not,
/// whichever comes first: a mirror finds them the other way round. A nearer one has
/// it before either.
#[test]
fn of_cells_as_near_the_one_that_is_reached_has_a_point() {
    // A slit a voxel and most of another wide, its faces as far from the middle of
    // the cell between them.
    let slit = |at: Vec3| 0.9 * VOXEL - (at.z - 0.5 * VOXEL).abs();
    let volume = solid(VOXEL, false, slit, |_| BARE);
    let point = Vec3::new(0.5, 0.5, 0.5);
    let (lo, hi) = (IVec3::splat(-8), IVec3::splat(8));
    let bricks = [(BrickCoord(IVec3::ZERO), IVec3::ZERO, hi)];
    for (z, from) in [(-1, -0.4), (1, 1.4)] {
        let at = Vec3::new(0.5, 0.5, from) * VOXEL;
        let under = under(&volume, &bricks, at, (lo, hi), |_: Vec3, _: f32| true);
        let field = Field::over(&volume, None, lo, hi);
        let reached = under.reached(&field, &mut Kept::default());
        let found = field.which(point, Vec3::Z).of(&reached);
        assert_eq!(found, Some((IVec3::new(0, 0, z), true)), "from the face at {from}");
        let nearer = field.which(point - Vec3::Z * 0.1 * z as f32, Vec3::Z).of(&reached);
        assert_eq!(nearer, Some((IVec3::new(0, 0, -z), false)), "nearer the other");
    }
}

/// The rows of cells a stamp gets to are those one gets to from cell to cell, by
/// what the stamp reads and no further: a wide brush that leans gets past the
/// corners of its box, and by whole bricks it went on there (issue 839).
#[test]
fn rows_of_cells_are_got_to_as_one_by_one() {
    // Leaning so that its rim, a radius and a half up, is the furthest it gets
    // along y, or along z.
    let leans = [Vec3::new(0.0, 0.83, 0.55), Vec3::new(0.4, 0.0, 1.0)];
    for (shape, radius, lean) in [
        (tipped as fn(Vec3) -> f32, 6.0, leans[0]),
        (|at| ridges(1.4, 66.0)(at), 6.0, leans[0]),
        (|at| ridges(1.4, 66.0)(at), 2.0, leans[1]),
    ] {
        let volume = solid(VOXEL, false, shape, |_| BARE);
        let at = crate::raycast(&volume, Vec3::new(0.7, -0.4, 11.0), -Vec3::Z, 22.0);
        let at = at.expect("the form").position;
        let axis = lean.normalize();
        let within = Reach { at, axis, radius, ball: false };
        let mut past = 0;
        for flip in copies() {
            let (bricks, (lo, hi)) = within.boxes(&volume, flip);
            let under =
                Under { volume: &volume, flip, bricks: &bricks, from: [at; 2], lo, hi, within };
            let field = Field::over(&volume, flip, lo, hi);
            let rows = under.reached(&field, &mut Kept::default());
            let mut next = field.nearest_cells(at / VOXEL);
            let mut one_by_one: std::collections::HashSet<_> = next.iter().copied().collect();
            while let Some(cell) = next.pop() {
                let corners = CORNERS.map(|corner| surface::inside(field.at(cell + corner)));
                for step in [IVec3::X, IVec3::Y, IVec3::Z].into_iter().flat_map(|on| [on, -on]) {
                    let face: Vec<_> = (0..8)
                        .filter(|corner| CORNERS[*corner].dot(step) == step.max_element())
                        .map(|corner| corners[corner])
                        .collect();
                    let beside = cell + step;
                    let middle = (beside.as_vec3() + 0.5) * VOXEL;
                    if face.contains(&true)
                        && face.contains(&false)
                        && within.within(middle, BEYOND)
                        && one_by_one.insert(beside)
                    {
                        next.push(beside);
                    }
                }
            }
            for x in field.lo.x - 2..=field.hi.x + 1 {
                for y in field.lo.y - 2..=field.hi.y + 1 {
                    for z in field.lo.z - 2..=field.hi.z + 1 {
                        let cell = IVec3::new(x, y, z);
                        let there = one_by_one.contains(&cell);
                        assert_eq!(rows.has(cell), there, "{cell} by {flip:?} at {radius}");
                    }
                }
            }
            past += one_by_one.iter().filter(|cell| !field.holds(**cell, **cell)).count();
        }
        assert!(lean == leans[1] || past > 0, "the fixture: none of it was at the edge of its box");
    }
}

/// `cargo test --release -p hani-core what_ridges_cost -- --ignored --nocapture`:
/// the first stamp of a stroke and the ones after it, over ridges and over open
/// ground.
#[test]
#[ignore = "a measurement, not a claim: run by hand, in release"]
fn what_ridges_cost() {
    const FINE: f32 = 0.1;
    let median = |mut of: Vec<f64>| {
        of.sort_by(f64::total_cmp);
        of[of.len() / 2]
    };
    // How high a ridge is, in mm, and how steep.
    let forms = [("flat", 3.4, 0.0_f32), ("ridges of 66", 1.37, 66.0), ("saw", 3.4, 60.0)];
    for (name, high, degrees) in forms {
        let mut volume = Volume::new(FINE);
        let (lo, hi) = (Vec3::new(-24.0, -24.0, -9.0), Vec3::new(24.0, 24.0, 1.0));
        let shape = ridges(high, degrees);
        volume.edit_box(lo, hi, |at, _| {
            let held = if degrees > 0.0 { shape(at) } else { at.z.max(-5.4 - at.z) };
            (held / FINE).clamp(INSIDE, OUTSIDE)
        });
        // Part of the way down a flank.
        let (sin, cos) = degrees.to_radians().sin_cos();
        let down = high * 0.4;
        let at = if degrees > 0.0 { Vec3::new(down * cos / sin, 0.0, -down) } else { Vec3::ZERO };
        for (touch, symmetry) in [
            (Touch::Loaded, Symmetry::OFF),
            (Touch::Loaded, Symmetry::X.with_axis(MirrorAxis::Y, true)),
            (Touch::Smooth, Symmetry::OFF),
            (Touch::Drybrush, Symmetry::OFF),
        ] {
            for radius in [12.0_f32, 48.0, 100.0] {
                let radius = radius * FINE;
                let stamps: Vec<_> = (0..8)
                    .map(|step| {
                        let along = Vec3::Y * (step as f32 - 4.0) * radius * 0.15;
                        on(at + along, Vec3::new(sin, 0.0, cos))
                    })
                    .collect();
                let (mut first, mut later) = (Vec::new(), Vec::new());
                for _ in 0..5 {
                    let took =
                        touch.stroke_timed(&mut volume, radius, &stamps, symmetry, Vec3::ZERO);
                    let _ = volume.end_stroke();
                    first.push(took[0]);
                    later.extend_from_slice(&took[1..]);
                }
                let (first, later) = (median(first), median(later));
                let mirrored = if symmetry == Symmetry::OFF { "" } else { ", X and Y" };
                eprintln!("{name}, {touch:?}{mirrored}, {radius} mm: {first:.1}, then {later:.1}");
            }
        }
    }
}
