// SPDX-License-Identifier: AGPL-3.0-only

//! With a mirror on, both sides take the same paint to the bit (issue 701).

use std::sync::LazyLock;

use glam::{IVec3, Vec3};

use super::mirror::{Alike, Asks, VoxelFlip};
use crate::brick::{BrickCoord, INSIDE, OUTSIDE};
use crate::brush::{Brush, BrushDirection, BrushKind, Flip, MirrorAxis, Stamp, Symmetry};
use crate::paint::Finish;
use crate::paint::ball::field_read_within;
use crate::paint::catch::{Drybrush, Foam, Sponge};
use crate::paint::spray::{Puff, Spray};
use crate::paint::stroke::{Catch, Lay, Mode, PaintStroke, Pigment};
use crate::testing::painted_cells;
use crate::volume::Volume;

/// Millimetres a voxel, where a test does not say another.
const VOXEL: f32 = 0.25;

/// Further from the middle than any voxel of [`rough`] holds paint.
const OUT: i32 = 44;

/// A rough block in two paints, of `voxel` mm a voxel, the mirror image of itself to the bit
/// across the planes through `about`, in voxels, on every axis `mirrored` is
/// not nought on.
pub(super) fn rough(voxel: f32, about: Vec3, mirrored: Vec3) -> Volume {
    // In whole and half voxels, which a reflection does not round.
    let beside = move |position: Vec3| {
        let from = (position / voxel).round() - about;
        Vec3::select(mirrored.cmpgt(Vec3::ZERO), from.abs(), from)
    };
    let mut volume = Volume::new(voxel);
    volume.edit_box(Vec3::splat(-11.0), Vec3::splat(11.0), |position, _| {
        let at = beside(position) * voxel;
        let bumps = (at.x * 2.3 + 0.4).sin() * (at.y * 1.9).cos()
            + (at.y * 3.7 + at.z * 1.3).sin() * 0.6
            + (at.z * 2.9 - at.x * 4.1).cos() * 0.5;
        let block = (at.abs() - Vec3::new(7.0, 6.0, 5.0)).max_element();
        ((block + bumps * 0.6) * 0.5 / voxel).clamp(INSIDE, OUTSIDE)
    });
    volume.edit_paint(IVec3::splat(-OUT), IVec3::splat(OUT), |_, position, _, _| {
        let at = beside(position);
        let first = (at.x + at.y * 2.0 + at.z).rem_euclid(9.0) < 4.0;
        if first { [200, 60, 20, 255] } else { [20, 90, 180, 160] }
    });
    volume.take_dirty(&mut Vec::new());
    volume
}

/// Every touch that lays paint by a stamp and its mirrors; `None` is Smooth.
fn touches() -> Vec<(&'static str, Option<Lay>)> {
    let red = |mode| Pigment { colour: [200, 30, 20], opacity: 0.8, mode, ..Pigment::PLAIN };
    let varnish =
        Pigment { finish: Finish::Gloss, opacity: 1.0, mode: Mode::Paint, ..Pigment::PLAIN };
    let lay = |pigment, catch| Some(Lay { catch, seed: 7, ..Lay::loaded(pigment) });
    let foam = |foam| Catch::Specks(Sponge { foam, ..Sponge::default() });
    vec![
        ("loaded", lay(red(Mode::Paint), Catch::All)),
        ("the eraser", lay(red(Mode::Erase), Catch::All)),
        ("a varnish", lay(varnish, Catch::All)),
        ("smooth", None),
        ("a drybrush", lay(red(Mode::Paint), Catch::Raised(Drybrush::default()))),
        ("a sponge", lay(red(Mode::Paint), foam(Foam::Fine))),
        ("a torn sponge", lay(red(Mode::Paint), foam(Foam::Torn))),
        ("a smooth sponge", lay(red(Mode::Paint), foam(Foam::Smooth))),
    ]
}

/// Four stamps from above along y, `beside` mm from `centre` along x.
fn along_y(volume: &Volume, centre: Vec3, beside: f32) -> Vec<Stamp> {
    (0..4)
        .filter_map(|step| {
            let from = centre + Vec3::new(beside, step as f32 * 1.4 - 2.0, 12.0);
            let at = crate::raycast(volume, from, -Vec3::Z, 30.0)?.position;
            let stamp = Stamp::new(at, volume.gradient_world(at), BrushDirection::Add);
            Some(stamp.with_tangent(Vec3::Y))
        })
        .collect()
}

fn stroke(
    volume: &mut Volume,
    radius: f32,
    lay: Option<&Lay>,
    stamps: &[Stamp],
    symmetry: Symmetry,
    centre: Vec3,
) {
    stroke_by(&mut PaintStroke::new(), volume, radius, lay, stamps, symmetry, centre);
}

/// [`stroke`] by a `PaintStroke` that may have laid others.
fn stroke_by(
    stroke: &mut PaintStroke,
    volume: &mut Volume,
    radius: f32,
    lay: Option<&Lay>,
    stamps: &[Stamp],
    symmetry: Symmetry,
    centre: Vec3,
) {
    let brush = Brush { kind: BrushKind::Paint, radius, ..Brush::default() };
    stroke.begin();
    volume.begin_stroke();
    for stamp in stamps {
        match lay {
            Some(lay) => stroke.stamp_symmetric(volume, &brush, stamp, lay, symmetry, centre),
            None => stroke.smooth_symmetric(volume, &brush, stamp, symmetry, centre),
        }
    }
    let _ = volume.end_stroke();
}

/// The stamp a hand presses where `flip` carries `stamp`: one of its own.
fn pressed_at(flip: Flip, stamp: &Stamp) -> Stamp {
    Stamp { twin: Flip::IDENTITY, ..flip.carry(stamp) }
}

fn voxels() -> impl Iterator<Item = IVec3> {
    let out = -OUT..=OUT;
    out.clone().flat_map(move |z| {
        let row = out.clone();
        out.clone().flat_map(move |y| row.clone().map(move |x| IVec3::new(x, y, z)))
    })
}

/// Two strokes of every touch over `body`, one across the plane and one
/// beside it, and every voxel held to its images. Each touch goes over what the
/// ones before it left, on the one body: its relief, which most of them read, is
/// rolled once and paint does not change it.
fn both_sides_are_the_same(
    voxel: f32,
    about: Vec3,
    mirrored: Vec3,
    symmetry: Symmetry,
    radius: f32,
) {
    let body = rough(voxel, about, mirrored);
    let centre = about * voxel;
    let flips: Vec<VoxelFlip> = symmetry
        .twins(centre)
        .copies()
        .iter()
        .map(|flip| VoxelFlip::of(*flip, voxel).expect("voxels to voxels"))
        .collect();
    let mut volume = body;
    for (touch, lay) in touches() {
        let before = volume.paint().clone();
        for beside in [0.3, 4.0] {
            let stamps = along_y(&volume, centre, beside);
            assert_eq!(stamps.len(), 4);
            stroke(&mut volume, radius, lay.as_ref(), &stamps, symmetry, centre);
        }
        // A bare voxel whose image is painted is found from its image.
        let painted = painted_cells(&volume, volume.paint());
        for (at, paint) in &painted {
            for flip in &flips {
                let image = flip.image(*at);
                assert_eq!(
                    *paint,
                    volume.paint().at(image),
                    "{touch}, {radius} mm, about {about}: {at} and its image {image}"
                );
            }
        }
        let changed = painted.iter().filter(|(at, paint)| before.at(*at) != *paint).count();
        assert!(changed > 1000, "{touch}: {changed} voxels changed");
    }
}

/// Across a plane of voxels, where every node of the ball's lattice on the
/// plane has two points as near, one the image of the other.
#[test]
fn both_sides_of_a_plane_through_voxels_take_the_same_paint() {
    both_sides_are_the_same(VOXEL, Vec3::ZERO, Vec3::X, Symmetry::X, 3.0);
}

/// Across a plane that is none of the ball's lattice's, whose nodes are two
/// voxels apart for a brush this large. At 0.3 mm a voxel, where a place
/// carried across the plane in millimetres is rounded.
#[test]
fn both_sides_of_a_plane_between_nodes_take_the_same_paint() {
    both_sides_are_the_same(0.3, Vec3::X * 3.0, Vec3::X, Symmetry::X, 6.0);
}

/// Across a plane half way between voxels, which the stroke crosses.
#[test]
fn both_sides_of_a_plane_between_voxels_take_the_same_paint() {
    let y = Symmetry::OFF.with_axis(MirrorAxis::Y, true);
    both_sides_are_the_same(VOXEL, Vec3::Y * 3.5, Vec3::Y, y, 3.0);
}

/// The airbrush across each of those planes, beside it and over it (issue
/// 448). On a block and not a ball, whose own symmetries would hide a spray
/// that went the wrong way about.
#[test]
fn both_sides_take_the_same_spray() {
    let y = Symmetry::OFF.with_axis(MirrorAxis::Y, true);
    let xz = Symmetry::X.with_axis(MirrorAxis::Z, true);
    for (voxel, about, mirrored, symmetry) in [
        (VOXEL, Vec3::ZERO, Vec3::X, Symmetry::X),
        (0.3, Vec3::X * 3.0, Vec3::X, Symmetry::X),
        (VOXEL, Vec3::Y * 3.5, Vec3::Y, y),
        (VOXEL, Vec3::Z, Vec3::new(1.0, 0.0, 1.0), xz),
    ] {
        let mut volume = rough(voxel, about, mirrored);
        let bare = volume.paint().clone();
        let centre = about * voxel;
        let flips: Vec<VoxelFlip> = symmetry
            .twins(centre)
            .copies()
            .iter()
            .map(|flip| VoxelFlip::of(*flip, voxel).expect("voxels to voxels"))
            .collect();
        let red = Pigment { colour: [200, 30, 20], opacity: 0.8, ..Pigment::PLAIN };
        let spray = Spray { pigment: red, radius: 2.0, overspray: true };
        let along = Vec3::new(0.2, -0.1, -1.0).normalize();
        for beside in [0.3, 4.0] {
            let from = centre + Vec3::new(beside, beside, 0.0) - along * 14.0;
            let at = crate::raycast(&volume, from, along, 30.0).expect("the block").position;
            let puff = Puff { at, direction: along, spread: 1.0, amount: 0.7 };
            volume.spray(&[puff], &spray, symmetry, centre);
        }
        let mut changed = 0;
        for (at, paint) in painted_cells(&volume, volume.paint()) {
            for flip in &flips {
                let image = flip.image(at);
                assert_eq!(paint, volume.paint().at(image), "about {about}: {at} and {image}");
            }
            changed += usize::from(bare.at(at) != paint);
        }
        assert!(changed > 500, "about {about}: {changed} voxels changed");
    }
}

/// A spray held on the plane is one spray and not two: it lays what it lays
/// with no mirror. And radial copies are sprayed as well, each like the first.
#[test]
fn a_spray_and_its_twins_lay_the_strongest_and_not_the_sum() {
    let sprayed = |at: Vec3, symmetry: Symmetry| {
        let mut volume = Volume::new(0.5);
        volume.seed_sphere(Vec3::ZERO, 10.0);
        let red = Pigment { colour: [200, 30, 20], ..Pigment::PLAIN };
        let spray = Spray { pigment: red, radius: 3.0, overspray: true };
        let puff = Puff { at: at * 10.0, direction: -at, spread: 1.0, amount: 0.5 };
        volume.spray(&[puff], &spray, symmetry, Vec3::ZERO);
        volume
    };
    let (alone, mirrored) = (sprayed(Vec3::Z, Symmetry::OFF), sprayed(Vec3::Z, Symmetry::X));
    let cells = painted_cells(&alone, alone.paint());
    assert!(!cells.is_empty());
    assert_eq!(cells, painted_cells(&mirrored, mirrored.paint()));

    let round = sprayed(Vec3::Z, Symmetry::OFF.with_radial(4, MirrorAxis::Y));
    let four = [IVec3::Z, IVec3::X, IVec3::NEG_Z, IVec3::NEG_X].map(|at| round.paint().at(at * 20));
    assert!(four[0][3] > 0 && four.iter().all(|paint| *paint == four[0]), "{four:?}");
}

/// The puffs of a line laid together lay what they lay one after another, to
/// the rounding of each: over one another, over the plane, and of two sizes.
#[test]
fn a_line_of_puffs_lays_what_they_lay_one_by_one() {
    let xy = Symmetry::X.with_axis(MirrorAxis::Y, true);
    for (symmetry, opacity) in [(Symmetry::OFF, 1.0), (Symmetry::X, 1.0), (xy, 0.4)] {
        let puffs: Vec<Puff> = (0..8)
            .map(|step| {
                let at = Vec3::new(step as f32 - 2.0, 1.0, 10.0).normalize() * 10.0;
                let spread = 1.0 + 0.05 * step as f32;
                Puff { at, direction: -Vec3::Z, spread, amount: 0.3 }
            })
            .collect();
        let red = Pigment { colour: [200, 30, 20], opacity, ..Pigment::PLAIN };
        let spray = Spray { pigment: red, radius: 2.0, overspray: true };
        let laid = |at_once: usize| {
            let mut volume = Volume::new(0.5);
            volume.seed_sphere(Vec3::ZERO, 10.0);
            for some in puffs.chunks(at_once) {
                volume.spray(some, &spray, symmetry, Vec3::ZERO);
            }
            volume
        };
        let (line, singly) = (laid(puffs.len()), laid(1));
        let cells = painted_cells(&line, line.paint());
        assert!(cells.iter().any(|(_, paint)| paint[3] > 100), "next to nothing laid");
        for (at, paint) in cells {
            let alone = singly.paint().at(at);
            // Each of the eight rounds to a 255th.
            assert!(paint[3].abs_diff(alone[3]) <= 4, "{at}: {paint:?} and {alone:?}");
        }
    }
}

/// Across two planes at once.
#[test]
fn all_four_sides_of_two_planes_take_the_same_paint() {
    let xz = Symmetry::X.with_axis(MirrorAxis::Z, true);
    both_sides_are_the_same(VOXEL, Vec3::Z, Vec3::new(1.0, 0.0, 1.0), xz, 6.0);
}

/// A block that is its own mirror image but for a shallow pit in the side at
/// -x.
static PITTED: LazyLock<Volume> = LazyLock::new(|| {
    let mut volume = rough(VOXEL, Vec3::ZERO, Vec3::X);
    let pit = Vec3::new(-4.0, 0.0, 6.0);
    volume.edit_box(pit - Vec3::splat(2.0), pit + Vec3::splat(2.0), |at, held| {
        held.max(((1.6 - at.distance(pit)) / VOXEL).clamp(INSIDE, OUTSIDE))
    });
    volume
});

/// Where the two sides are not the same model, a twin reads the shape of its
/// own side: what it leaves is what the same stroke leaves there by itself.
/// With touches that have no pattern, which is the stamp's side's, and on what
/// plainly faces up: of what is side on, a twin takes as much as its stamp's
/// footprint says (`facing.rs`), and by itself as much as its own.
#[test]
fn a_twin_over_another_shape_reads_its_own() {
    let stamps = along_y(&PITTED, Vec3::ZERO, 4.0);
    let flip = Flip::mirror(Vec3::new(-1.0, 1.0, 1.0), Vec3::ZERO);
    let images: Vec<Stamp> = stamps.iter().map(|stamp| pressed_at(flip, stamp)).collect();
    // The second touch goes over the first, on bodies whose relief is rolled.
    let mut mirrored = PITTED.duplicated(IVec3::ZERO);
    let mut alone = PITTED.duplicated(IVec3::ZERO);
    for lay in plain_catches() {
        let catch = lay.catch;
        stroke(&mut mirrored, 1.5, Some(&lay), &stamps, Symmetry::X, Vec3::ZERO);
        stroke(&mut alone, 1.5, Some(&lay), &images, Symmetry::OFF, Vec3::ZERO);
        let mut unlike = 0;
        let up = |at: IVec3| {
            let slope = crate::surface::gradient(|voxel| PITTED.sample_voxel(voxel), at);
            slope.normalize_or_zero().z > 0.5
        };
        for at in voxels().filter(|at| at.x < 0) {
            let paint = mirrored.paint().at(at);
            let by_itself = alone.paint().at(at);
            let stamped = mirrored.paint().at(at * IVec3::new(-1, 1, 1));
            // The way a voxel faces is asked only where it settles something.
            if (paint != by_itself || paint != stamped) && up(at) {
                assert_eq!(paint, by_itself, "{catch:?} at {at}");
                unlike += usize::from(paint != stamped);
            }
        }
        assert!(unlike > 100, "{catch:?}: the pit made no difference, {unlike}");
    }
}

/// The touches with no pattern that read the rolling ball.
fn plain_catches() -> [Lay; 2] {
    let red = Pigment { colour: [200, 30, 20], opacity: 0.8, mode: Mode::Paint, ..Pigment::PLAIN };
    let even = Sponge { foam: Foam::Smooth, ..Sponge::default() };
    let dry = Drybrush { streak: 0.0, ..Drybrush::default() };
    [Catch::Raised(dry), Catch::Specks(even)].map(|catch| Lay { catch, ..Lay::loaded(red) })
}

/// The same where the two sides differ beside the bricks the twin paints and
/// not in them: the ball reads across the brick's face.
#[test]
fn a_twin_reads_its_own_beside_a_shape_that_is_not_the_stamps() {
    let mut body = rough(VOXEL, Vec3::ZERO, Vec3::X);
    // Cut away up to the last voxel before the brick that begins at y = 0.
    let (lo, hi) = (Vec3::new(-6.5, -3.0, 3.5), Vec3::new(-1.0, -VOXEL, 8.0));
    body.edit_box(lo, hi, |_, _| OUTSIDE);
    let radius = 3.0;
    let stamps: Vec<Stamp> = along_y(&body, Vec3::Y * (radius + 2.0 + VOXEL), 4.0);
    let flip = Flip::mirror(Vec3::new(-1.0, 1.0, 1.0), Vec3::ZERO);
    let images: Vec<Stamp> = stamps[..1].iter().map(|stamp| pressed_at(flip, stamp)).collect();
    let (mut mirrored, mut alone) = (body.duplicated(IVec3::ZERO), body.duplicated(IVec3::ZERO));
    for lay in plain_catches() {
        stroke(&mut mirrored, radius, Some(&lay), &stamps[..1], Symmetry::X, Vec3::ZERO);
        stroke(&mut alone, radius, Some(&lay), &images, Symmetry::OFF, Vec3::ZERO);
        let mut unlike = 0;
        for at in voxels().filter(|at| at.x < 0) {
            let paint = mirrored.paint().at(at);
            assert!(at.y >= 0 || paint == body.paint().at(at), "painted in the brick cut away");
            let by_itself = alone.paint().at(at);
            let stamped = mirrored.paint().at(at * IVec3::new(-1, 1, 1));
            if paint == by_itself && paint == stamped {
                continue;
            }
            let slope = crate::surface::gradient(|voxel| body.sample_voxel(voxel), at);
            if slope.normalize_or_zero().z > 0.5 {
                assert_eq!(paint, by_itself, "{:?} at {at}", lay.catch);
                unlike += usize::from(paint != stamped);
            }
        }
        assert!(unlike > 20, "{:?}: the cut made no difference, {unlike}", lay.catch);
    }
}

/// What was found of one plane is not taken for another: a stroke mirrored
/// across a plane the model is not alike across, laid after one across a plane
/// it is, leaves what it leaves by itself. Both twins are over the same place.
#[test]
fn a_comparison_is_kept_for_its_own_plane() {
    let body = rough(VOXEL, Vec3::ZERO, Vec3::X);
    let y = Symmetry::OFF.with_axis(MirrorAxis::Y, true);
    let across_x = along_y(&body, Vec3::Y * -3.0, 3.0);
    let across_y = along_y(&body, Vec3::Y * 3.0, -3.0);
    for lay in plain_catches() {
        let (mut after, mut alone) = (body.duplicated(IVec3::ZERO), body.duplicated(IVec3::ZERO));
        let mut one = PaintStroke::new();
        stroke_by(&mut one, &mut after, 1.5, Some(&lay), &across_x, Symmetry::X, Vec3::ZERO);
        stroke(&mut alone, 1.5, Some(&lay), &across_x, Symmetry::X, Vec3::ZERO);
        stroke_by(&mut one, &mut after, 1.5, Some(&lay), &across_y, y, Vec3::ZERO);
        stroke(&mut alone, 1.5, Some(&lay), &across_y, y, Vec3::ZERO);
        for at in voxels() {
            let (one, other) = (after.paint().at(at), alone.paint().at(at));
            assert_eq!(one, other, "{:?} at {at}", lay.catch);
        }
    }
}

/// The light stays where it is in the room: a sponge that prefers it leaves
/// on the far side of the mirror what it leaves by itself under the light's
/// own image.
#[test]
fn a_twin_is_lit_by_the_light_of_the_room() {
    let body = rough(VOXEL, Vec3::ZERO, Vec3::X);
    let stamps = along_y(&body, Vec3::ZERO, 4.0);
    let across = Vec3::new(-1.0, 1.0, 1.0);
    let light = Vec3::new(0.8, 0.0, 0.6);
    let lit = |light| {
        let sponge = Sponge { foam: Foam::Smooth, toward_light: 1.0, light, ..Sponge::default() };
        let [_, lay] = plain_catches();
        Lay { catch: Catch::Specks(sponge), ..lay }
    };
    let mut mirrored = body.duplicated(IVec3::ZERO);
    stroke(&mut mirrored, 1.5, Some(&lit(light)), &stamps, Symmetry::X, Vec3::ZERO);
    let mut alone = body.duplicated(IVec3::ZERO);
    stroke(&mut alone, 1.5, Some(&lit(light * across)), &stamps, Symmetry::OFF, Vec3::ZERO);
    let mut unlike = 0;
    for at in voxels().filter(|at| at.x > 0) {
        let twin = mirrored.paint().at(at * IVec3::new(-1, 1, 1));
        assert_eq!(twin, alone.paint().at(at), "the image of {at}");
        unlike += usize::from(twin != mirrored.paint().at(at));
    }
    assert!(unlike > 100, "the light made no difference, {unlike}");
}

/// A brick is an image only where the field all round it is one, as far as
/// it is asked, and a change to the field is seen.
#[test]
fn what_is_not_the_image_is_found_as_far_as_it_is_asked() {
    let flip = Flip::mirror(Vec3::new(-1.0, 1.0, 1.0), Vec3::ZERO);
    let flip = VoxelFlip::of(flip, VOXEL).expect("voxels to voxels");
    let mut volume = Volume::new(VOXEL);
    volume.seed_sphere(Vec3::ZERO, 24.0);
    let bricks: Vec<(IVec3, IVec3)> = (0..3)
        .map(|x| BrickCoord::new(-1 - x, 0, 0))
        .map(|coord| (coord.origin(), coord.max_voxel()))
        .collect();
    let mut alike = Alike::default();
    assert_eq!(alike.round(&volume, flip, &bricks, 8.0), [true; 3]);
    // One voxel in the last of them, 26 from the next and 58 from the first.
    let changed = Vec3::new(-90.0, 5.0, 5.0) * VOXEL;
    volume.edit_box(changed, changed, |_, _| 0.25);
    assert_eq!(alike.round(&volume, flip, &bricks, 25.9), [true, true, false]);
    assert_eq!(alike.round(&volume, flip, &bricks, 26.0), [true, false, false]);
    assert_eq!(alike.round(&volume, flip, &bricks, 58.0), [false; 3]);
}

/// A twin asks which side of a thin wall it is on as its stamp does: of two
/// walls either side of the plane, stroked on the faces turned away from it,
/// both take the paint there and neither on the face behind, voxel for voxel.
#[test]
fn a_twin_is_on_the_side_of_a_wall_its_stamp_is_on() {
    let mut walls = Volume::new(VOXEL);
    walls.edit_box(Vec3::splat(-9.0), Vec3::splat(9.0), |at, _| {
        // With bumps, or a drybrush has nothing to catch on.
        let bumps = (at.y * 2.3).sin() * (at.z * 1.9).cos() * 0.4;
        let out = Vec3::new(at.x.abs() - 5.0, at.y, at.z).abs() - Vec3::new(0.8, 7.0, 7.0);
        ((out.max_element() + bumps) * 0.7 / VOXEL).clamp(INSIDE, OUTSIDE)
    });
    walls.edit_paint(IVec3::splat(-36), IVec3::splat(36), |at, _, _, _| {
        if at.y.rem_euclid(5) < 2 { [200, 60, 20, 255] } else { [20, 90, 180, 160] }
    });
    let stamps: Vec<Stamp> = (0..3)
        .map(|step| {
            let at = Vec3::new(5.8, step as f32 * 1.4 - 2.0, 0.4);
            Stamp::new(at, Vec3::X, BrushDirection::Add).with_tangent(Vec3::Y)
        })
        .collect();
    let flip = VoxelFlip::of(Flip::mirror(Vec3::new(-1.0, 1.0, 1.0), Vec3::ZERO), VOXEL)
        .expect("voxels to voxels");
    let mut volume = walls;
    for (touch, lay) in touches() {
        let before = volume.paint().clone();
        stroke(&mut volume, 3.0, lay.as_ref(), &stamps, Symmetry::X, Vec3::ZERO);
        let mut changed = [0, 0];
        for (at, paint) in painted_cells(&volume, volume.paint()) {
            assert_eq!(paint, volume.paint().at(flip.image(at)), "{touch}: {at} and its image");
            if paint != before.at(at) {
                assert!(at.x.abs() >= 20, "{touch}: {at} is on the face behind");
                changed[usize::from(at.x > 0)] += 1;
            }
        }
        assert!(changed[0] > 100 && changed[0] == changed[1], "{touch}: {changed:?} changed");
    }
}

/// A twin asks at the very place the stamp does, to the bit, on a lattice
/// whose places are rounded; carried back in millimetres they are not that.
#[test]
fn a_twin_asks_at_the_very_place_the_stamp_does() {
    let voxel = 0.3;
    let flip = Flip::mirror(Vec3::new(-1.0, 1.0, 1.0), Vec3::X * 3.0 * voxel);
    let stamp = Stamp::new(Vec3::ONE, Vec3::Z, BrushDirection::Add);
    let asks = Asks::of(&stamp, &flip.carry(&stamp), voxel);
    let image = asks.flip.expect("voxels to voxels");
    let mut rounded = 0;
    for at in (0..200).map(|x| IVec3::new(x, 7, -x)) {
        let twin = image.image(at).as_vec3() * voxel;
        let asked = asks.position(image.image(at), twin, voxel);
        assert_eq!(asked, at.as_vec3() * voxel);
        rounded += usize::from(flip.inverse().point(twin) != asked);
    }
    assert!(rounded > 20, "{rounded} places are rounded on the way back");
}

/// Which copies take voxels to voxels, and that the way there is undone by
/// the way back: mirrors across planes of voxels and half way between them,
/// and quarter turns; not a plane a third of the way, nor a sixth of a turn.
#[test]
fn a_copy_that_takes_voxels_to_voxels_is_known() {
    let mirror = |at: f32| Flip::mirror(Vec3::new(-1.0, 1.0, 1.0), Vec3::X * at * VOXEL);
    for (at, image) in [(0.0, -7), (3.0, -1), (-2.5, -12)] {
        let flip = VoxelFlip::of(mirror(at), VOXEL).expect("voxels to voxels");
        assert_eq!(flip.image(IVec3::new(7, 2, 5)), IVec3::new(image, 2, 5));
    }
    assert!(VoxelFlip::of(mirror(1.0 / 3.0), VOXEL).is_none());
    assert!(VoxelFlip::of(Flip::IDENTITY, VOXEL).is_none(), "nothing to carry");
    let turns = |copies: u8| Symmetry::OFF.with_radial(copies, MirrorAxis::Y).twins(Vec3::ZERO);
    for flip in turns(4).copies() {
        let held = VoxelFlip::of(*flip, VOXEL).expect("a quarter turn");
        for at in [IVec3::new(7, 2, 5), IVec3::new(-3, 40, 11)] {
            assert_eq!(held.source(held.image(at)), at);
            assert!(flip.point(at.as_vec3()).distance(held.image(at).as_vec3()) < 1e-3);
        }
    }
    assert!(turns(6).copies().iter().any(|flip| VoxelFlip::of(*flip, VOXEL).is_none()));
}

/// Nothing past [`field_read_within`] of a point moves what a ball finds there
/// by as much as paint can tell, on ground rough at the ball's own size: what a
/// twin asks before it takes its stamp's ball for its own.
#[test]
fn nothing_further_than_it_is_asked_moves_what_a_ball_finds() {
    let mut furthest = 0.0_f32;
    for radius in [0.5_f32, 1.25] {
        let body = rough(VOXEL, Vec3::ZERO, Vec3::X);
        let bound = field_read_within(VOXEL, radius);
        let points: Vec<Vec3> = (0..24)
            .filter_map(|at| {
                let (x, y) = ((at % 6) as f32 * 1.7 - 4.0, (at / 6) as f32 * 1.9 - 3.0);
                Some(crate::raycast(&body, Vec3::new(x, y, 20.0), -Vec3::Z, 40.0)?.position)
            })
            .collect();
        let found = |volume: &Volume| {
            let (lo, hi) = (Vec3::new(-5.0, -4.0, 3.0), Vec3::new(5.0, 4.0, 7.0));
            let relief = volume.relief_near(radius, lo, hi);
            let tells = |at: &Vec3| {
                let rolled = relief.rolled(*at, radius);
                (crate::paint::catch::shut(rolled), crate::paint::catch::raised(rolled))
            };
            points.iter().map(tells).collect::<Vec<_>>()
        };
        let before = found(&body);
        for cut in 0..6 {
            let way = Vec3::new((cut % 5) as f32 - 2.0, (cut % 7) as f32 - 3.0, 9.0);
            let Some(hit) = crate::raycast(&body, way + Vec3::Z * 11.0, -Vec3::Z, 40.0) else {
                continue;
            };
            let mut changed = body.duplicated(IVec3::ZERO);
            let (middle, half) = (hit.position, Vec3::splat(1.0 + (cut % 3) as f32 * 0.5));
            let fill = if cut % 2 == 0 { OUTSIDE } else { crate::brick::INSIDE };
            changed.edit_box(middle - half, middle + half, |_, _| fill);
            for ((at, was), is) in points.iter().zip(&before).zip(found(&changed)) {
                let from = (*at - middle).abs() - half;
                let from = from.max(Vec3::ZERO).length();
                let moved = (was.0 - is.0).abs().max((was.1 - is.1).abs());
                if moved > 1.0 / 255.0 {
                    furthest = furthest.max(from / radius);
                    assert!(from <= bound, "{moved} at {at} by a change {from} off, {bound} asked");
                }
            }
        }
    }
    assert!(furthest > 0.5, "the changes moved nothing: {furthest}");
}

/// A twin is asked for of the stroke's own stamp, never of another twin: the
/// copy between two twins is not the one either carries.
#[test]
#[cfg(debug_assertions)]
#[should_panic(expected = "a stamp a symmetry carried is no stroke's own")]
fn a_twin_given_as_the_stroke_s_own_stamp_is_refused() {
    let stamp = Stamp::new(Vec3::splat(2.0), Vec3::Y, BrushDirection::Add);
    let twin = Symmetry::X.twins(Vec3::ZERO).copies()[0].carry(&stamp);
    let _ = Asks::of(&twin, &twin, VOXEL);
}
