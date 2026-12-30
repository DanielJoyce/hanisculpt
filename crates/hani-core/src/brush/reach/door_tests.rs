// SPDX-License-Identifier: AGPL-3.0-only

//! The door every writer of the field goes through before it writes
//! (issue 430): a frame's kept stamps of Smooth have their wider move made
//! first, whatever writes next, so a stroke with another writer among its
//! stamps of Smooth is what it is with the frame ended before that writer,
//! to the bit. And a stamp of a brush that does more than smooth leaves no
//! copy for the next to take as current (issue 272).

use super::frame_tests::{ball, differ, out_along, round_top, smooth};
use super::*;
use crate::brush::alpha::{Alpha, BuiltIn};
use crate::brush::compound::{Actions, Compound, Layer, Profile};
use crate::brush::stamp::{Placement, StampGesture};
use crate::brush::{
    Brush, BrushDirection, BrushKind, BrushScratch, MaskOp, MoveStroke, Stamp, Symmetry,
};
use crate::mask::stroke::MaskStroke;
use crate::pattern::Pattern;

/// Thirteen stamps of Smooth by frames over the top of the ball, one stroke,
/// with `write` in place of the stamps at 3 and at -2, where a frame holds
/// kept stamps; `ended` ends the frame by hand before each. What `write` is
/// given: the body, the point on the surface, its normal, the ball's
/// centre and the scratch the stamps of Smooth use.
fn among_smooth(
    ended: bool,
    write: &dyn Fn(&mut Volume, Vec3, Vec3, Vec3, &mut BrushScratch),
) -> Volume {
    let (start, centre) = ball(60.0, Some(10.0));
    let brush = smooth(15.0, 0.8);
    let mut volume = start.shape_only();
    let mut scratch = BrushScratch::new();
    scratch.smooth_by_frames(true);
    volume.begin_stroke();
    for step in -6_i32..=6 {
        let towards = Vec3::new(0.0, 1.0, step as f32 * 0.04).normalize();
        let point = centre + towards * out_along(&volume, centre, towards);
        let normal = volume.gradient_world(point);
        if step.rem_euclid(5) == 3 {
            assert!(scratch.frame_open(), "the frame holds kept stamps at {step}");
            if ended {
                scratch.finish_frame(&mut volume);
            }
            write(&mut volume, point, normal, centre, &mut scratch);
        } else {
            brush.apply(&mut volume, &Stamp::new(point, normal, BrushDirection::Add), &mut scratch);
        }
    }
    scratch.finish_frame(&mut volume);
    drop(volume.end_stroke());
    volume
}

/// `among_smooth` with the frame ended by hand and without: the same field,
/// to the bit.
fn ends_the_frame_first(
    what: &str,
    write: &dyn Fn(&mut Volume, Vec3, Vec3, Vec3, &mut BrushScratch),
) {
    let (_, centre) = ball(60.0, None);
    let (lo, hi) = round_top(centre, 50.0);
    let (count, most) = differ(&among_smooth(true, write), &among_smooth(false, write), lo, hi);
    assert_eq!(count, 0, "{what}: {count} voxels differ, by up to {most}");
}

fn layered() -> Compound {
    Compound {
        actions: Actions::DRAW,
        radius: 8.0,
        strength: 0.8,
        profile: Profile::default(),
        pattern: Pattern::default(),
    }
}

/// (a) A stamp of a layer, build-up off (`Compound::lay`).
#[test]
fn a_layered_stamp_among_smooth_ends_the_frame_first() {
    ends_the_frame_first("a layered stamp", &|volume, point, normal, _, scratch| {
        let mut layer = Layer::new();
        layer.begin(false);
        let stamp = Stamp::new(point, normal, BrushDirection::Add);
        layered().lay(volume, &stamp, None, &mut layer, scratch);
    });
}

/// (b) A drag of Move.
#[test]
fn a_move_among_smooth_ends_the_frame_first() {
    ends_the_frame_first("a move", &|volume, point, normal, centre, scratch| {
        let mover = Brush { kind: BrushKind::Move, radius: 9.0, strength: 0.8, ..Brush::default() };
        let mut drag = MoveStroke::new();
        drag.begin(scratch.settle(volume), &mover, point, Symmetry::OFF, centre);
        drag.drag_to(scratch.settle(volume), point + normal.any_orthonormal_vector() * 3.0, 1.0);
        drag.end(BrushScratch::new().settle(volume));
    });
}

/// (c) A picture pressed in.
#[test]
fn a_picture_pressed_among_smooth_ends_the_frame_first() {
    let dome = Alpha::built_in(BuiltIn::Dome);
    ends_the_frame_first("a press", &|volume, point, normal, centre, scratch| {
        let placement = Placement { centre: point, normal, up: Vec3::Z, radius: 6.0, height: 2.0 };
        let mut gesture = StampGesture::new();
        gesture.begin();
        gesture
            .apply(scratch.settle(volume), &dome, &placement, Symmetry::OFF, centre)
            .expect("a press");
        gesture.end();
    });
}

/// (d) A stamp of the mask over the kept stamps: they are let through by
/// the mask they were laid under, as a frame ended before it would.
#[test]
fn a_stamp_of_the_mask_among_smooth_ends_the_frame_first() {
    ends_the_frame_first("a stamp of the mask", &|volume, point, normal, _, scratch| {
        let brush = Brush { radius: 12.0, strength: 1.0, ..Brush::default() };
        let stamp = Stamp::new(point, normal, BrushDirection::Add);
        let mut stroke = MaskStroke::new(MaskOp::Raise);
        stroke.stamp(&brush, volume, &stamp, Symmetry::OFF, Vec3::ZERO, scratch);
    });
}

/// Issue 272: a stroke of a brush that smooths and inflates, build-up on
/// (`Compound::apply`), is what it is with a fresh scratch at every stamp,
/// to the bit. Its stamp makes a copy of the field and then inflates the
/// field beside it: the copy is of a field that is no longer there, and a
/// copy kept for the next stamp takes the surface back toward it.
#[test]
fn a_brush_that_smooths_and_inflates_leaves_no_copy_for_the_next_stamp() {
    let (start, centre) = ball(60.0, Some(10.0));
    let brush = Compound {
        actions: Actions { smooth: 0.5, inflate: 0.5, ..Actions::default() },
        radius: 15.0,
        strength: 0.8,
        profile: Profile::default(),
        pattern: Pattern::default(),
    };
    let run = |shared: bool| {
        let mut volume = start.shape_only();
        let mut scratch = BrushScratch::new();
        volume.begin_stroke();
        for step in -8_i32..=8 {
            let towards = Vec3::new(0.0, 1.0, step as f32 * 0.03).normalize();
            let point = centre + towards * out_along(&volume, centre, towards);
            let stamp = Stamp::new(point, volume.gradient_world(point), BrushDirection::Add);
            let mut fresh = BrushScratch::new();
            let scratch = if shared { &mut scratch } else { &mut fresh };
            brush.apply(&mut volume, &stamp, None, scratch);
        }
        drop(volume.end_stroke());
        volume
    };
    let (lo, hi) = round_top(centre, 50.0);
    let (count, most) = differ(&run(true), &run(false), lo, hi);
    assert_eq!(count, 0, "{count} voxels differ, by up to {most}");
}

/// A writer that did not end the frame (here a stamp given a scratch of
/// its own) leaves kept stamps of a field that is no longer there: a debug
/// build stops at them, where they were once forgotten without a word.
#[test]
#[cfg(debug_assertions)]
#[should_panic(expected = "a writer, or the stroke's end, did not end the frame")]
fn a_writer_that_does_not_end_the_frame_stops_a_debug_build() {
    among_smooth(false, &|volume, point, normal, _, _| {
        let draw = Brush { kind: BrushKind::Draw, radius: 8.0, strength: 0.8, ..Brush::default() };
        let stamp = Stamp::new(point, normal, BrushDirection::Add);
        draw.apply(volume, &stamp, &mut BrushScratch::new());
    });
}

/// Kept stamps left at a stroke's end are not the next stroke's to make.
#[test]
#[cfg(debug_assertions)]
#[should_panic(expected = "a writer, or the stroke's end, did not end the frame")]
fn kept_stamps_carried_into_the_next_stroke_stop_a_debug_build() {
    let (start, centre) = ball(60.0, Some(10.0));
    let brush = smooth(15.0, 0.8);
    let mut volume = start.shape_only();
    let mut scratch = BrushScratch::new();
    scratch.smooth_by_frames(true);
    let towards = Vec3::Y;
    for _ in 0..2 {
        volume.begin_stroke();
        for _ in 0..2 {
            let point = centre + towards * out_along(&volume, centre, towards);
            let normal = volume.gradient_world(point);
            brush.apply(&mut volume, &Stamp::new(point, normal, BrushDirection::Add), &mut scratch);
        }
        drop(volume.end_stroke());
    }
}
