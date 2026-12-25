// SPDX-License-Identifier: AGPL-3.0-only

//! Where a Move leaves the paint, over many gestures (issue 503). Every voxel
//! is painted with its own place, so that afterwards the paint says where it
//! came from, and that is held to where the material came from, worked out
//! exactly.

use glam::{IVec3, Vec3};

use super::*;
use crate::paint::field::{BARE, Rgba};
use crate::testing::same_grids;

const TOP: f32 = 40.0;
const RADIUS: f32 = 20.0;

/// A flat top at `TOP`, each voxel by it painted with its own place. It ends
/// farther down than any brush here reaches: a Move over a cut end brings up
/// clay that never had paint.
fn plain() -> Volume {
    let mut volume = Volume::new(1.0);
    let (lo, hi) = (IVec3::new(0, 24, 0), IVec3::new(127, 63, 95));
    volume.edit_voxels(lo.with_y(0), hi, |_, at, _| (at.y - TOP).clamp(-3.0, 3.0));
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
        stroke.carry_paint(BrushScratch::new().settle(volume));
        stroke.end(volume);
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
    stroke.end(&mut volume);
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

const LINE: Rgba = [0, 0, 0, 255];

/// Paint laid after a Move goes with the next as it would on a body that was
/// never moved, whatever the clay under it was stretched by: a line one voxel
/// wide is not looked for where the paint under it had drifted to. By one
/// stroke in the active layer, and by one in a layer over it.
#[test]
fn paint_laid_after_a_move_goes_with_the_next() {
    let from = Vec3::new(45.0, TOP, 48.0);
    let mut start = plain();
    move_by(&mut start, from, [Vec3::X * 9.0; 4]);
    let (lo, hi) = (IVec3::new(0, 24, 0), IVec3::new(127, 63, 95));
    for (what, over, wanted) in [
        ("lines", false, (|at: IVec3| at.x % 6 == 0) as fn(IVec3) -> bool),
        ("lines in a layer over it", true, |at: IVec3| at.x % 6 == 0),
        ("all of it", false, |_| true),
    ] {
        let mut volume = start.duplicated(IVec3::ZERO);
        if over {
            volume.add_layer("over", Default::default()).expect("room for a layer");
        }
        let before = volume.duplicated(IVec3::ZERO);
        volume.begin_stroke();
        volume.edit_paint(lo, hi, |at, _, held, _| if wanted(at) { LINE } else { held });
        let edit = volume.end_stroke().expect("it was painted");
        let mut unmoved = volume.duplicated(IVec3::ZERO);
        unmoved.drift = Default::default();
        if what == "all of it" {
            assert!(volume.drift.same_as(&unmoved.drift), "no drift is left, and no brick of it");
        }
        for body in [&mut volume, &mut unmoved] {
            move_by(body, Vec3::new(75.0, TOP, 48.0), [Vec3::X]);
        }
        let mut lines = 0;
        for voxel in (40..100).flat_map(|x| (30..80).map(move |z| (x, z))) {
            for y in 37..44 {
                let at = IVec3::new(voxel.0, y, voxel.1);
                let [here, there] = [&volume, &unmoved].map(|body| body.paint().at(at) == LINE);
                assert_eq!(here, there, "{what}, at {at}");
                lines += usize::from(here);
            }
        }
        assert!(lines > 1000, "{what}: {lines}");

        // And what the painting put back is what undo brings.
        let mut painted = before.duplicated(IVec3::ZERO);
        painted.begin_stroke();
        painted.edit_paint(lo, hi, |at, _, held, _| if wanted(at) { LINE } else { held });
        painted.end_stroke();
        painted.apply_edit(edit);
        assert_eq!(same_grids(&painted, &before), Ok(()), "{what}, undone");
    }
}

/// What is left over at a voxel is where its paint belongs: the place that the
/// warp brings the middle of the voxel the paint came from to.
#[test]
fn what_is_left_over_is_where_the_paint_belongs() {
    let mut volume = plain();
    let step = Vec3::new(4.3, 0.0, 2.6);
    let gestures = move_by(&mut volume, Vec3::new(45.0, TOP, 48.0), [step]);
    let (lo, hi) = (IVec3::new(27, 39, 30), IVec3::new(63, 41, 66));
    let mut held = Default::default();
    volume.drift.lock(lo, hi, &mut held);
    let (mut most, mut seen) = (0.0_f32, 0);
    for voxel in (lo.x..=hi.x).flat_map(|x| (lo.z..=hi.z).map(move |z| IVec3::new(x, 40, z))) {
        let [x, y, z, _] = volume.paint().at(voxel);
        let came = Vec3::new(f32::from(x), f32::from(y), f32::from(z));
        let belongs = voxel.as_vec3() + held.at(voxel);
        if came != voxel.as_vec3() {
            most = most.max(came_from(&gestures, belongs).distance(came));
            seen += 1;
        }
    }
    assert!(seen > 500, "{seen} voxels moved");
    assert!(most < 0.1, "one is {most} from where it belongs");
}

/// Painting over a part that was moved lets its drift go, and so does taking
/// the paint off. That is so of clay drawn out and pushed back as well, whose
/// drift is in part where there is no surface now, farther from any paint
/// than a lookup goes.
#[test]
fn drift_is_let_go_where_the_paint_is_laid_anew_or_taken_off() {
    let along = [Vec3::X * 9.3, Vec3::Z * 4.4];
    let out_and_back = [Vec3::Y * 9.3, Vec3::Y * -9.6];
    for (steps, laid) in [(along, LINE), (along, BARE), (out_and_back, LINE)] {
        let mut volume = plain();
        move_by(&mut volume, Vec3::new(45.0, TOP, 48.0), steps);
        assert!(!volume.drift.same_as(&Default::default()), "there is drift to let go");
        volume.begin_stroke();
        volume.edit_paint(IVec3::new(0, 24, 0), IVec3::new(127, 63, 95), |_, _, _, _| laid);
        volume.end_stroke();
        assert!(volume.drift.same_as(&Default::default()), "{steps:?} leaves some under {laid:?}");
    }
}

/// The voxels in the band where a brush over the middle reaches, and what each
/// is painted. Not one that is in it by a rounding alone, as solid clay warped
/// can be: it has no surface near it to take paint from.
fn band(volume: &Volume) -> Vec<(IVec3, f32, Rgba)> {
    let cells =
        (40..=88).flat_map(|x| (10..=70).flat_map(move |y| (24..=72).map(move |z| (x, y, z))));
    cells
        .map(IVec3::from)
        .map(|at| (at, volume.sample_voxel(at).abs(), volume.paint().at(at)))
        .filter(|(_, distance, _)| *distance < 2.99)
        .collect()
}

const MIDDLE: Vec3 = Vec3::new(64.0, TOP, 48.0);

/// What a Move brings into the band has paint, on a body painted all over: of
/// one gesture, in every layer, with a mask and its mirror in reach too. And
/// the undo puts it all back.
#[test]
fn a_move_leaves_no_clay_at_the_edge_of_the_band() {
    let step = Vec3::new(3.3, 5.2, 2.1);
    for (what, masked, symmetry) in [
        ("by itself", false, Symmetry::OFF),
        ("over a mask", true, Symmetry::OFF),
        ("beside its mirror", false, Symmetry::OFF.with_axis(MirrorAxis::X, true)),
    ] {
        let mut volume = plain();
        let (lo, hi) = (IVec3::new(0, 24, 0), IVec3::new(127, 63, 95));
        volume.add_layer("over", Default::default()).expect("room for a layer");
        // In a stroke, whose end folds what is one value.
        volume.begin_stroke();
        volume.edit_paint(lo, hi, |voxel, _, _, _| painted(voxel));
        if masked {
            volume.edit_mask(lo, hi, |voxel, _, _| ((voxel.x - 44).clamp(0, 40) * 6) as u8);
        }
        volume.end_stroke();
        let before = volume.duplicated(IVec3::ZERO);
        volume.begin_stroke();
        let mut stroke = MoveStroke::new();
        let mut scratch = BrushScratch::new();
        let centre = MIDDLE + Vec3::X * 8.0;
        stroke.begin(scratch.settle(&mut volume), &brush(), MIDDLE, symmetry, centre);
        stroke.drag_to(scratch.settle(&mut volume), MIDDLE + step, 1.0);
        let carried = stroke.carry_paint(scratch.settle(&mut volume));
        stroke.end(&mut volume);
        let edit = volume.end_stroke().expect("it moved");
        assert!(carried > 500, "{what}: {carried}");
        for (index, layer) in volume.layer_fields().into_iter().enumerate() {
            let bare = band(&volume).iter().filter(|(at, ..)| layer.at(*at) == BARE).count();
            assert_eq!(bare, 0, "{what}, layer {index}");
        }
        volume.apply_edit(edit);
        assert_eq!(same_grids(&volume, &before), Ok(()), "{what}, undone");
    }
}

/// Fifty large moves over one place leave no clay in its paint (issue 754),
/// and where the paint ends it still ends where its material went: a voxel
/// from its edge, no more than one in fifty is on the wrong side.
#[test]
fn many_large_moves_leave_the_paint_whole_and_its_edge_where_it_was() {
    // Eight voxels each, every way in turn.
    let steps = (0..50).map(|n| n as f32).map(|n| {
        let (turn, up) = (n * 2.4, ((n * 0.618).fract() * 2.0 - 1.0) * 0.9);
        Vec3::new(turn.cos() * (1.0 - up * up).sqrt(), up, turn.sin() * (1.0 - up * up).sqrt())
    });
    let edge = 63.5;
    for ends in [false, true] {
        let mut volume = plain();
        if ends {
            let (lo, hi) = (IVec3::new(64, 24, 0), IVec3::new(127, 63, 95));
            volume.edit_paint(lo, hi, |_, _, _, _| BARE);
        }
        let mut gestures = Vec::new();
        for step in steps.clone() {
            gestures.extend(move_by(&mut volume, MIDDLE, [step * 8.0]));
        }
        let (mut wrong, mut judged) = (0, 0);
        for (at, distance, paint) in band(&volume) {
            let from = came_from(&gestures, at.as_vec3());
            if distance > 0.75 || (ends && (from.x - edge).abs() < 1.0) {
                continue;
            }
            judged += 1;
            wrong += usize::from((paint != BARE) != (!ends || from.x < edge));
        }
        assert!(judged > 2500, "{judged}");
        let most = if ends { judged / 50 } else { 0 };
        assert!(wrong <= most, "the paint ends: {ends}, {wrong} of {judged} are wrong");
    }
}

/// What the paint is out by is written once, as a lock is let go: by the end
/// of the gesture, and by the lock that follows one. By the surface it is, in
/// this gesture, what writing it at every event left. It need not be in all: a
/// voxel that an event took out of the band kept what that event wrote, and the
/// locks after it could read that and bring it to the surface.
#[test]
fn what_is_left_over_is_written_once_a_lock() {
    let at = Vec3::new(45.0, TOP, 48.0);
    let gesture = |at_every_event: bool| {
        let mut volume = plain();
        volume.begin_stroke();
        let (mut stroke, mut scratch) = (MoveStroke::new(), BrushScratch::new());
        let second = at + Vec3::new(4.3, 1.6, 0.0);
        for (from, by) in [(at, Vec3::new(4.3, 1.6, 0.0)), (second, Vec3::new(-1.2, 0.7, 2.4))] {
            stroke.begin(scratch.settle(&mut volume), &brush(), from, Symmetry::OFF, Vec3::ZERO);
            for share in [0.4, 1.3, 1.0] {
                stroke.drag_to(scratch.settle(&mut volume), from + by * share, 1.0);
                if at_every_event {
                    stroke.leave_the_drift(&mut volume);
                }
            }
        }
        stroke.end(&mut volume);
        volume.end_stroke();
        volume
    };
    let (once, often) = (gesture(false), gesture(true));
    let (lo, hi) = (IVec3::new(20, 34, 24), IVec3::new(75, 48, 72));
    let held = [&once, &often].map(|volume| {
        let mut held = crate::paint::drift::DriftRegion::default();
        volume.drift.lock(lo, hi, &mut held);
        held
    });
    let mut drifted = 0;
    for z in lo.z..=hi.z {
        for y in lo.y..=hi.y {
            for voxel in (lo.x..=hi.x).map(|x| IVec3::new(x, y, z)) {
                if once.sample_voxel(voxel).abs() < 2.0 {
                    let paints = [&once, &often].map(|volume| volume.paint().at(voxel));
                    assert_eq!(paints[0], paints[1], "the paint at {voxel}");
                    let [one, other] = held.each_ref().map(|held| held.at(voxel));
                    assert_eq!(one, other, "what is left over at {voxel}");
                    drifted += usize::from(one != Vec3::ZERO);
                }
            }
        }
    }
    assert!(drifted > 500, "{drifted} drifted");
}
