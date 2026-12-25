// SPDX-License-Identifier: AGPL-3.0-only

//! Where a Move leaves the paint, over many gestures (issue 503). Every voxel
//! is painted with its own place, so that afterwards the paint says where it
//! came from, and that is held to where the material came from, worked out
//! exactly.

use glam::{IVec3, Vec3};

use super::*;
use crate::paint::field::Rgba;
use crate::testing::same_grids;

const TOP: f32 = 40.0;
const RADIUS: f32 = 20.0;

/// A flat top at `TOP`, each voxel by it painted with its own place.
fn plain() -> Volume {
    let mut volume = Volume::new(1.0);
    let (lo, hi) = (IVec3::new(0, 24, 0), IVec3::new(127, 63, 95));
    volume.edit_voxels(lo, hi, |_, at, _| (at.y - TOP).clamp(-3.0, 3.0));
    volume.edit_paint(lo, hi, |voxel, _, _, _| painted(voxel));
    volume
}

fn painted(voxel: IVec3) -> Rgba {
    [voxel.x as u8, voxel.y as u8, voxel.z as u8, 255]
}

fn brush() -> Brush {
    Brush { kind: BrushKind::Move, radius: RADIUS, strength: 1.0, ..Brush::default() }
}

/// A gesture as it was made: where it began, and how far it dragged.
type Gesture = (Vec3, Vec3);

/// A gesture for each of `steps`, each begun where the last left what it
/// held, and each a stroke of its own.
fn move_by(volume: &mut Volume, from: Vec3, steps: impl IntoIterator<Item = Vec3>) -> Vec<Gesture> {
    let mut at = from;
    let mut done = Vec::new();
    for step in steps {
        volume.begin_stroke();
        let mut stroke = MoveStroke::new();
        stroke.begin(BrushScratch::new().settle(volume), &brush(), at, Symmetry::OFF, Vec3::ZERO);
        stroke.drag_to(BrushScratch::new().settle(volume), at + step, 1.0);
        done.push((at, stroke.applied()));
        at += stroke.applied();
        stroke.end();
        volume.end_stroke();
    }
    done
}

/// Where the material now at `at` was before `gestures`.
fn came_from(gestures: &[Gesture], at: Vec3) -> Vec3 {
    let falloff = brush().falloff;
    gestures
        .iter()
        .rev()
        .fold(at, |at, (origin, drag)| at - *drag * falloff.weight(at.distance(*origin) / RADIUS))
}

/// Where `gestures` took the material that was at `at`.
fn went_to(gestures: &[Gesture], at: Vec3) -> Vec3 {
    gestures.iter().fold(at, |at, gesture| {
        // What the warp reads `at` from, found by going again and again.
        (0..40).fold(at, |to, _| at + (to - came_from(&[*gesture], to)))
    })
}

/// How far the paint of each voxel by the surface that `gestures` moved is
/// from its material, in order. Where the material is stretched one voxel's
/// paint is on several, and where it is squeezed several want one: so it is
/// the less of how far off it is now and how far off it was before.
fn astray(volume: &Volume, gestures: &[Gesture]) -> Vec<f32> {
    let mut off = Vec::new();
    let cells = (8..120).flat_map(|x| (25..63).flat_map(move |y| (8..88).map(move |z| (x, y, z))));
    for voxel in cells.map(IVec3::from) {
        let (now, before) = (voxel.as_vec3(), came_from(gestures, voxel.as_vec3()));
        if volume.sample_voxel(voxel).abs() > 0.75 || before.distance(now) < 0.05 {
            continue;
        }
        let [x, y, z, coverage] = volume.paint().at(voxel);
        assert_eq!(coverage, 255, "the surface came away bare at {voxel}");
        let worn = Vec3::new(f32::from(x), f32::from(y), f32::from(z));
        off.push(worn.distance(before).min(went_to(gestures, worn).distance(now)));
    }
    off.sort_by(f32::total_cmp);
    off
}

/// A hundred small moves leave the paint where a few large ones to the same
/// place do: on the material, to within a voxel. Each of the small ones is
/// less than the half voxel a copy from the nearest would round away.
#[test]
fn a_hundred_small_moves_leave_the_paint_on_its_material() {
    let along = |by: Vec3| (vec![by / 100.0; 100], vec![by / 5.0; 5]);
    let across = Vec3::new(21.0, 0.0, 21.0);
    for (name, (small, large)) in [
        ("along the surface", along(Vec3::X * 30.0)),
        ("across the grid", along(across)),
        ("outward", (vec![Vec3::Y * 0.3; 40], vec![Vec3::Y * 6.0; 2])),
    ] {
        for (which, steps) in [("small", small), ("large", large)] {
            let mut volume = plain();
            let gestures = move_by(&mut volume, Vec3::new(45.0, TOP, 48.0), steps);
            let off = astray(&volume, &gestures);
            let (nine_in_ten, most) = (off[off.len() * 9 / 10], off[off.len() - 1]);
            assert!(off.len() > 1500, "{name}, {which}: {} voxels judged", off.len());
            assert!(nine_in_ten < 1.0, "{name}, {which}: nine in ten within {nine_in_ten}");
            assert!(most < 2.0, "{name}, {which}: one is {most} away");
        }
    }
}

/// What is left over goes with a copy of the body, and back and forth with
/// undo and redo: the next move takes the paint where it would have gone.
#[test]
fn what_is_left_over_goes_with_the_body_and_its_undo() {
    let from = Vec3::new(45.0, TOP, 48.0);
    let step = Vec3::new(0.3, 0.2, 0.1);
    let mut volume = plain();
    move_by(&mut volume, from, [step]);
    assert!(volume.drift.same_as(&volume.duplicated(IVec3::ZERO).drift));
    assert!(!volume.drift.same_as(&plain().drift), "nothing was left over");

    let before = volume.duplicated(IVec3::ZERO);
    volume.begin_stroke();
    let mut stroke = MoveStroke::new();
    stroke.begin(
        BrushScratch::new().settle(&mut volume),
        &brush(),
        from,
        Symmetry::OFF,
        Vec3::ZERO,
    );
    stroke.drag_to(BrushScratch::new().settle(&mut volume), from + step * 9.0, 1.0);
    stroke.end();
    let edit = volume.end_stroke().expect("it moved");
    let after = volume.duplicated(IVec3::ZERO);
    let redo = volume.apply_edit(edit);
    assert_eq!(same_grids(&volume, &before), Ok(()), "undone");
    volume.apply_edit(redo);
    assert_eq!(same_grids(&volume, &after), Ok(()), "redone");
}

/// A move with no paint in reach keeps nothing of this: it is four bytes a
/// voxel.
#[test]
fn a_move_away_from_the_paint_leaves_nothing_over() {
    let mut volume = plain();
    volume.edit_paint(IVec3::new(32, 24, 0), IVec3::new(127, 63, 95), |_, _, _, _| [0; 4]);
    volume.paint_mut().collapse();
    assert!(!volume.paint().is_empty());
    move_by(&mut volume, Vec3::new(90.0, TOP, 48.0), [Vec3::new(4.3, 2.2, 0.0)]);
    assert!(volume.drift.same_as(&plain().drift));
}
