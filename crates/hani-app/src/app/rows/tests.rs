// SPDX-License-Identifier: AGPL-3.0-only

//! What a frame has no time for of a row, through the application: laid in
//! the frames after and none of it dropped, the release waiting for it,
//! anything else finishing it first, and the row the row it was.

use super::super::redraw::Why;
use super::super::row_tests::{
    CENTRE, app, digest, drag, fixtures, moved, pressed, released, row_brush, update,
};
use super::*;

/// No time at all: a frame lays the one stamp every frame lays, which is
/// what a test can count on whatever the machine is doing.
const NO_TIME: Option<Duration> = Some(Duration::ZERO);

/// Frames until nothing is owed, and how many stamps each laid.
fn frames_until_laid(app: &mut Hani, stamps: &mut Vec<u32>) {
    let mut frames = 0;
    while app.rows_owed() {
        update(app, Message::Frame);
        stamps.push(app.phases.last().stamps);
        frames += 1;
        assert!(frames < 500, "a row's owed stamps were never laid");
    }
}

/// A long fast move, more than a frame has time for, is laid over the
/// frames after it: each frame lays what its time allows and meshes it,
/// the release waits for the last, nothing is dropped, and the row is the
/// row laid with all the time there is, to the bit, in one undo.
#[test]
fn a_long_fast_move_is_laid_over_the_frames_after_it_and_none_of_it_is_dropped() {
    let far = [CENTRE[0] + 220.0, CENTRE[1]];
    // A stamp every millimetre, so that one move across the ball owes a
    // score of them. And the same drag with all the time there is: the
    // whole row in the frame of the move.
    let mut whole = app();
    row_brush(&mut whole, 0.5, 1.0);
    let fresh = digest(&whole);
    update(&mut whole, moved(CENTRE));
    update(&mut whole, pressed(CENTRE));
    update(&mut whole, moved(far));
    update(&mut whole, Message::Frame);
    let all = whole.phases.last().stamps;
    assert!(all >= 8, "the fixture's move laid {all} stamps: not a long one");
    assert!(!whole.rows_owed(), "with no limit on a frame's time a move was left owed");
    update(&mut whole, released());
    assert_eq!(whole.history_stats.undo_entries, 1);

    let mut app = app();
    row_brush(&mut app, 0.5, 1.0);
    app.studio.rows.budget = NO_TIME;
    update(&mut app, moved(CENTRE));
    update(&mut app, pressed(CENTRE));
    update(&mut app, moved(far));
    // The frame the move is handled in: one stamp, meshed, and the rest
    // owed, with frames asked for.
    update(&mut app, Message::Frame);
    let mut laid = vec![app.phases.last().stamps];
    assert_eq!(laid, [1], "the frame of the move laid more than its time allows");
    assert!(app.phases.last().meshed > 0, "the stamp was laid and not meshed");
    assert!(app.rows_owed() && app.frames_for(Why::Rows));
    // A few frames on, each its one stamp, the button still down.
    for _ in 0..3 {
        update(&mut app, Message::Frame);
        laid.push(app.phases.last().stamps);
        assert!(app.phases.last().meshed > 0, "a stamp was laid and not meshed");
    }
    // Let go with stamps owed: the stroke is not ended, nothing is on the
    // undo stack yet, and frames are still asked for though no button is
    // down.
    update(&mut app, released());
    assert!(app.drag.is_none() && app.rows_owed());
    assert!(app.doc.active_volume().is_recording(), "the stroke ended with stamps owed");
    assert_eq!(app.history_stats.undo_entries, 0);
    assert!(app.frames_for(Why::Rows), "no frames are asked for to lay the rest in");
    frames_until_laid(&mut app, &mut laid);
    assert!(
        laid.iter().all(|stamps| *stamps <= 1),
        "a frame laid more than its time allows: {laid:?}"
    );
    assert_eq!(laid.iter().sum::<u32>(), all, "{laid:?}: not every stamp owed was laid");
    // The frame that laid the last ended the stroke: one entry.
    assert!(!app.doc.active_volume().is_recording(), "the stroke was never ended");
    assert_eq!(app.history_stats.undo_entries, 1);
    assert!(app.unsaved, "a row laid over several frames did not dirty the document");
    assert_eq!(digest(&app), digest(&whole), "laid over several frames, another row");
    update(&mut app, Message::Frame);
    assert!(!app.frames_for(Why::Rows), "frames are asked for with nothing owed");

    // One undo takes the whole row off.
    update(&mut app, Message::Undo);
    assert_eq!(digest(&app), fresh, "a row laid over several frames was not one undo");
}

/// Anything but the frame and the pointer has what a row owes laid first,
/// and its stroke ended if it was let go: an undo takes off the whole row
/// and not the part of it laid so far, and a press begins its own row
/// after the last one's last stamp.
#[test]
fn anything_but_the_frame_and_the_pointer_finishes_a_row_first() {
    let far = [CENTRE[0] + 220.0, CENTRE[1]];
    let begun = |let_go: bool| {
        let mut app = app();
        row_brush(&mut app, 1.0, 1.5);
        app.studio.rows.budget = NO_TIME;
        update(&mut app, moved(CENTRE));
        update(&mut app, pressed(CENTRE));
        update(&mut app, moved(far));
        update(&mut app, Message::Frame);
        if let_go {
            update(&mut app, released());
        }
        assert!(app.rows_owed(), "the fixture owes nothing");
        app
    };
    let mut whole = app();
    row_brush(&mut whole, 1.0, 1.5);
    let fresh = digest(&whole);
    drag(&mut whole, &[CENTRE, far], 1);
    let whole = digest(&whole);

    // An undo, with the row let go and most of it still owed.
    let mut undone = begun(true);
    update(&mut undone, Message::Undo);
    assert!(!undone.rows_owed());
    assert_eq!(digest(&undone), fresh, "an undo took off part of a row");
    update(&mut undone, Message::Redo);
    assert_eq!(digest(&undone), whole, "what the undo took off was not the whole row");

    // Another press: the row before is whole and ended before it.
    let mut pressed_again = begun(true);
    update(&mut pressed_again, pressed([CENTRE[0], CENTRE[1] + 60.0]));
    assert!(!pressed_again.rows_owed());
    assert_eq!(pressed_again.history_stats.undo_entries, 1, "the row before was not ended");
    assert_eq!(digest(&pressed_again), whole, "the row before was cut short by a press");

    // A number set, with the button still down: laid, and the stroke
    // goes on.
    let mut set = begun(false);
    update(&mut set, Message::BrushStrengthChanged(0.5));
    assert!(!set.rows_owed());
    assert!(set.doc.active_volume().is_recording(), "a stroke still down was ended");
    update(&mut set, released());
    assert_eq!(digest(&set), whole, "a row was cut short by a number set");

    // And the pointer moving or its keys changing does not.
    let mut waiting = begun(true);
    update(&mut waiting, moved([far[0], far[1] + 5.0]));
    update(
        &mut waiting,
        Message::Pointer(PointerEvent::Modifiers { shift: true, control: false, alt: false }),
    );
    assert!(waiting.rows_owed(), "a move of the pointer had a row laid whole");
}

/// `stamp_along` as it stood at `fb60a0f`, before any move was kept or any
/// frame given a time: word for word, but that it keeps its place in
/// `trail` and not in the application. What a row was.
fn stamp_along_as_it_was(
    app: &mut Hani,
    trail: &mut Option<(Vec3, Vec2)>,
    pixel: Vec2,
    direction: BrushDirection,
    start: bool,
) {
    let pixel = app.studio.follow(pixel, start);
    if start {
        *trail = None;
        let Some(point) = app.surface_under(pixel) else {
            return;
        };
        app.arm_recorder();
        *trail = Some((point, pixel));
        return;
    }
    let (Some((mut anchor, mut under)), Some(pointer)) = (*trail, app.surface_under(pixel)) else {
        return;
    };
    let largest =
        hani_core::brush::stamp::largest_radius(app.doc.voxel_size(), app.studio.stamp_height);
    let radius = app.brush.radius.min(largest);
    let step = radius * 2.0 * app.studio.stamp_along;
    let height = radius * app.studio.stamp_height * direction.outward_sign();
    for _ in 0..MOST_A_MOVE {
        if (pointer - anchor).length() < step {
            break;
        }
        let (mut near, mut far) = (0.0_f32, 1.0_f32);
        for _ in 0..HALVINGS {
            let middle = (near + far) / 2.0;
            match app.surface_under(under.lerp(pixel, middle)) {
                Some(at) if (at - anchor).length() < step => near = middle,
                _ => far = middle,
            }
        }
        let next_under = under.lerp(pixel, near);
        let next = app.surface_under(next_under).filter(|_| near > 0.0);
        let Some(next) = next else {
            (anchor, under) = (pointer, pixel);
            break;
        };
        let normal = app.doc.active_volume().gradient_world(anchor).try_normalize();
        if let Some(normal) = normal {
            let placement = Placement { centre: anchor, normal, up: next - anchor, radius, height };
            let symmetry = app.framed_symmetry();
            let studio = &mut app.studio;
            studio.gesture.begin();
            let pressed = studio.gesture.apply(
                app.doc.active_volume_mut(),
                &studio.alpha,
                &placement,
                symmetry,
                super::super::MIRROR_CENTRE,
            );
            studio.gesture.end();
            if pressed == Err(StampError::TooBig) {
                break;
            }
        }
        (anchor, under) = (next, next_under);
    }
    *trail = Some((anchor, under));
}

/// The row is the row it was: each fixture laid by the application as it
/// is now, with all the time there is and with none, its moves one to a
/// frame and several, is to the bit the field the loop of `fb60a0f`
/// leaves, called a move at a time as it was.
///
/// Held here on any machine. That the core's stamp is the stamp it was is
/// its own test's to hold
/// (`a_press_that_passes_over_bricks_is_the_press_that_visits_them_all`),
/// and the two together against the fields of `fb60a0f` itself is
/// `what_the_rows_come_to`, run at both commits.
#[test]
fn a_row_is_the_row_it_was() {
    for (name, configure, points, per_frame) in fixtures() {
        let mut was = app();
        configure(&mut was);
        if was.studio.stamp_along <= 0.0 {
            // One stamp sized by the drag: not a row.
            continue;
        }
        // The viewport's size, as the first move of a drag tells it once
        // a frame has it handled.
        update(&mut was, moved(points[0]));
        update(&mut was, Message::Frame);
        let direction = was.stroke_direction();
        let mut trail = None;
        for (index, point) in points.iter().enumerate() {
            let pixel = Vec2::new(point[0], point[1]);
            stamp_along_as_it_was(&mut was, &mut trail, pixel, direction, index == 0);
        }
        let was = digest(&was);

        for (budget, a_frame) in [(None, per_frame), (None, 1), (NO_TIME, per_frame), (NO_TIME, 5)]
        {
            let mut now = app();
            configure(&mut now);
            let fresh = digest(&now);
            now.studio.rows.budget = budget;
            drag(&mut now, &points, a_frame);
            let mut laid = Vec::new();
            frames_until_laid(&mut now, &mut laid);
            assert_ne!(digest(&now), fresh, "{name}: the drag laid nothing");
            assert_eq!(
                digest(&now),
                was,
                "{name}, {a_frame} moves a frame, a frame's time {budget:?}: not the row it was"
            );
        }
    }
}
