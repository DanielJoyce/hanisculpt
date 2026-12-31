// SPDX-License-Identifier: AGPL-3.0-only

//! What a frame has no time for of a row, through the application: laid in
//! the frames after and none of it dropped, the release waiting for it,
//! anything else finishing it first, and the row the row it was.

use super::super::redraw::Why;
use super::super::replay::Recording;
use super::super::row_tests::{
    CENTRE, SIZE, app, drag, fixtures, line, moved, pressed, released, ring, row_brush, set, update,
};
use super::super::test_support::digest;
use super::*;
use crate::app::{BrushMessage, StudioMessage};
use crate::message::{PointerButton, PointerEvent};
use crate::spacemouse::ButtonAction;
use hani_core::brush::alpha::BuiltIn;
use hani_core::testing::same_bricks_and_field;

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
    assert_eq!(whole.history.stats().undo_entries, 1);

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
    assert_eq!(app.history.stats().undo_entries, 0);
    assert!(app.frames_for(Why::Rows), "no frames are asked for to lay the rest in");
    frames_until_laid(&mut app, &mut laid);
    assert!(
        laid.iter().all(|stamps| *stamps <= 1),
        "a frame laid more than its time allows: {laid:?}"
    );
    assert_eq!(laid.iter().sum::<u32>(), all, "{laid:?}: not every stamp owed was laid");
    // The frame that laid the last ended the stroke: one entry.
    assert!(!app.doc.active_volume().is_recording(), "the stroke was never ended");
    assert_eq!(app.history.stats().undo_entries, 1);
    assert!(app.unsaved, "a row laid over several frames did not dirty the document");
    assert_eq!(digest(&app), digest(&whole), "laid over several frames, another row");
    update(&mut app, Message::Frame);
    assert!(!app.frames_for(Why::Rows), "frames are asked for with nothing owed");

    // One undo takes the whole row off.
    update(&mut app, Message::Undo);
    assert_eq!(digest(&app), fresh, "a row laid over several frames was not one undo");
}

/// The view moved while a row is owed: the wheel in it, and the wheel and a
/// turn once it is let go. Nothing is laid for them, and each stamp left goes
/// where it would have gone with the view the hand saw when it drew it.
#[test]
fn a_view_moved_leaves_a_row_owed_the_row_it_was() {
    let far = [CENTRE[0] + 220.0, CENTRE[1]];
    let mut whole = app();
    row_brush(&mut whole, 1.0, 1.5);
    drag(&mut whole, &[CENTRE, far], 1);
    let at = |to: [f32; 2]| iced::Vector::new(to[0], to[1]);
    let wheel = PointerEvent::Scrolled { amount: 2.0, position: at(CENTRE), size: SIZE };
    let button = PointerButton::Right;
    let turn = [
        PointerEvent::Pressed { button, position: at(CENTRE), size: SIZE },
        PointerEvent::Moved { position: at([CENTRE[0] + 60.0, CENTRE[1] - 30.0]), size: SIZE },
        PointerEvent::Released { button },
    ];
    for (let_go, events) in [(false, &[wheel][..]), (true, &[wheel][..]), (true, &turn[..])] {
        let mut app = app();
        row_brush(&mut app, 1.0, 1.5);
        app.studio.rows.budget = NO_TIME;
        for message in [moved(CENTRE), pressed(CENTRE), moved(far), Message::Frame] {
            update(&mut app, message);
        }
        if let_go {
            update(&mut app, released());
        }
        let (had, saw) = (digest(&app), app.camera);
        for &event in events {
            update(&mut app, Message::Pointer(event));
        }
        let case = format!("let go {let_go}, {events:?}");
        assert_ne!(app.camera, saw, "{case}: the view did not move");
        assert!(app.rows_owed(), "{case}: the row was laid for it");
        assert_eq!(digest(&app), had, "{case}: some of the row was laid for it");
        frames_until_laid(&mut app, &mut Vec::new());
        if !let_go {
            update(&mut app, released());
        }
        assert_eq!(digest(&app), digest(&whole), "{case}: another row for it");
        assert_eq!(app.history.stats().undo_entries, 1, "{case}: not one undo entry");
    }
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
    assert_eq!(pressed_again.history.stats().undo_entries, 1, "the row before was not ended");
    assert_eq!(digest(&pressed_again), whole, "the row before was cut short by a press");

    // A number set, with the button still down: laid, and the stroke
    // goes on.
    let mut set = begun(false);
    update(&mut set, Message::Brush(BrushMessage::Strength(0.5)));
    assert!(!set.rows_owed());
    assert!(set.doc.active_volume().is_recording(), "a stroke still down was ended");
    update(&mut set, released());
    assert_eq!(digest(&set), whole, "a row was cut short by a number set");

    // And the pointer moving or its keys changing does not.
    // (what else does not: `what_reads_nothing_leaves_a_row_waiting`).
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
                app.brush_scratch.settle(app.doc.active_volume_mut()),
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
/// its own tests' to hold
/// (`passing_over_bricks_changes_nothing_of_a_press` and those by it), and
/// the two together against the fields of `fb60a0f` itself is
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
        let fresh = was.doc.active_volume().duplicated(glam::IVec3::ZERO);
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
        // The balls every case is laid on are one ball, so that a row laid
        // and held to `was` below is a row laid.
        assert!(
            !same_bricks_and_field(was.doc.active_volume(), &fresh),
            "{name}: the drag laid nothing"
        );

        for (at, (budget, a_frame)) in
            [(None, per_frame), (None, 1), (NO_TIME, per_frame), (NO_TIME, 5)]
                .into_iter()
                .enumerate()
        {
            if at == 1 && per_frame == 1 {
                // The run before, over again.
                continue;
            }
            let mut now = app();
            configure(&mut now);
            now.studio.rows.budget = budget;
            drag(&mut now, &points, a_frame);
            let mut laid = Vec::new();
            frames_until_laid(&mut now, &mut laid);
            // The bricks each stores and every bit of them: what the digest
            // of each would say, without making one (issue 195).
            assert!(
                same_bricks_and_field(now.doc.active_volume(), was.doc.active_volume()),
                "{name}, {a_frame} moves a frame, a frame's time {budget:?}: not the row it was"
            );
        }
    }
}

/// Where the long move of these fixtures ends: across the ball from the
/// middle of the view.
const FAR: [f32; 2] = [CENTRE[0] + 220.0, CENTRE[1]];

/// A row begun with one long move and a frame's time of nothing, a frame
/// on: one stamp laid and the rest owed, the button still down or let go.
fn owing(let_go: bool) -> Hani {
    let mut app = app();
    row_brush(&mut app, 1.0, 1.5);
    app.studio.rows.budget = NO_TIME;
    update(&mut app, moved(CENTRE));
    update(&mut app, pressed(CENTRE));
    update(&mut app, moved(FAR));
    update(&mut app, Message::Frame);
    if let_go {
        update(&mut app, released());
    }
    assert!(app.rows_owed(), "the fixture owes nothing");
    app
}

/// The fields of that row not begun and laid whole.
fn fresh_and_whole() -> (u64, u64) {
    let mut whole = app();
    row_brush(&mut whole, 1.0, 1.5);
    let fresh = digest(&whole);
    drag(&mut whole, &[CENTRE, FAR], 1);
    (fresh, digest(&whole))
}

/// With Dynamic on, the brush is not resized to the model under the
/// stamps a row still owes: the row laid a stamp a frame is as many stamps
/// as the row laid at once, the brush is the size it was until the last
/// is laid, and is resized then, once, as after any stroke.
///
/// The remesh asked whether a stroke was under way of the button, which
/// is up while a row let go is still laid, so the first frame after the
/// release measured the document and resized the brush: the review of
/// pull request 289 laid this row as eight stamps at once and seven over
/// frames, the brush gone from 2.5 mm to 2.61 between them.
#[test]
fn a_dynamic_brush_is_not_resized_under_the_stamps_a_row_still_owes() {
    let (pole, far) = ([216.0, 390.0], [584.0, 210.0]);
    let lay = |budget: Option<Duration>| {
        let mut app = app();
        row_brush(&mut app, 2.5, 1.0);
        set(&mut app, StudioMessage::StampHeightChanged(1.0));
        update(&mut app, Message::Brush(BrushMessage::DynamicRadius(true)));
        app.studio.rows.budget = budget;
        update(&mut app, moved(pole));
        update(&mut app, Message::Frame);
        update(&mut app, pressed(pole));
        update(&mut app, moved(far));
        update(&mut app, Message::Frame);
        let mut stamps = app.phases.last().stamps;
        update(&mut app, released());
        let mut frames = 0;
        while app.rows_owed() {
            assert_eq!(app.brush.radius, 2.5, "the brush was resized with stamps owed");
            update(&mut app, Message::Frame);
            stamps += app.phases.last().stamps;
            frames += 1;
            assert!(frames < 500, "a row's owed stamps were never laid");
        }
        (app, stamps)
    };
    let (once, all) = lay(None);
    let (over, laid) = lay(NO_TIME);
    assert!(all >= 6, "the fixture's row is {all} stamps");
    assert_eq!(laid, all, "laid a stamp a frame, another row");
    assert!(
        once.brush.radius > 2.5 && (once.brush.radius - over.brush.radius).abs() < 1.0e-3,
        "the brush after the row: {} mm laid at once, {} laid over frames",
        once.brush.radius,
        over.brush.radius
    );
    assert_eq!(over.history.stats().undo_entries, 1);
}

/// A move is laid from under the view it was made in. The view turned and
/// the window resized while stamps are owed, as the puck and a window's
/// edge do on a frame: the row is the row laid at once.
#[test]
fn a_move_is_laid_from_under_the_view_it_was_made_in() {
    let (_, whole) = fresh_and_whole();
    let mut app = owing(true);
    app.camera.orbit(Vec2::new(140.0, 60.0));
    app.viewport_size = Vec2::new(1024.0, 300.0);
    frames_until_laid(&mut app, &mut Vec::new());
    assert_eq!(app.history.stats().undo_entries, 1);
    assert_eq!(digest(&app), whole, "the view turned with stamps owed, and the row with it");
}

/// A button of the puck is taken on a frame and passes the guard every
/// message meets: it has what a row owes laid first all the same. An undo
/// from the puck takes the whole row off, and not nothing while the rest
/// of the row goes on being laid.
#[test]
fn a_button_of_the_puck_finishes_a_row_first() {
    let (fresh, whole) = fresh_and_whole();
    let mut app = owing(true);
    app.run_puck_button(ButtonAction::Undo);
    assert!(!app.rows_owed(), "an undo from the puck left stamps owed");
    assert_eq!(digest(&app), fresh, "an undo from the puck did not take the row off");
    app.run_puck_button(ButtonAction::Redo);
    assert_eq!(digest(&app), whole, "what the puck's undo took off was not the whole row");
}

/// A document put aside with the button down and stamps owed, as a replay
/// puts one aside, takes them with it: none is owed to the new document,
/// and none is laid on it in the frames after.
#[test]
fn a_document_put_aside_takes_the_stamps_owed_with_it() {
    let mut app = owing(false);
    app.reset_sculpt_to(8.0);
    assert!(!app.rows_owed(), "the new document owes the old one's stamps");
    let fresh = digest(&app);
    for _ in 0..12 {
        update(&mut app, Message::Frame);
    }
    assert_eq!(digest(&app), fresh, "a stamp of the old row was laid on the new document");
    assert_eq!(app.history.stats().undo_entries, 0);
}

/// No crash net is begun of a row half laid: with work unsaved and a row
/// let go with stamps owed, none is due until the last is laid.
#[test]
fn no_crash_net_is_begun_while_a_row_is_owed() {
    let mut app = app();
    row_brush(&mut app, 1.0, 1.5);
    // A row laid and ended: unsaved work, and a crash net due some time.
    drag(&mut app, &[[CENTRE[0], CENTRE[1] - 60.0], [CENTRE[0] + 60.0, CENTRE[1] - 60.0]], 1);
    assert!(app.unsaved && app.autosave_due().is_some(), "the fixture has nothing to save");
    app.studio.rows.budget = NO_TIME;
    update(&mut app, pressed(CENTRE));
    update(&mut app, moved(FAR));
    update(&mut app, Message::Frame);
    update(&mut app, released());
    assert!(app.rows_owed() && app.drag.is_none(), "the fixture owes nothing");
    assert!(app.autosave_due().is_none(), "a crash net is due of a row half laid");
    frames_until_laid(&mut app, &mut Vec::new());
    assert!(app.autosave_due().is_some(), "no crash net is due once the row is laid");
}

/// A replay is not over while a row is owed stamps: they are laid a frame
/// at a time before it ends, so that its document holds the whole row and
/// its table every stamp of it, none in a frame of more than its time
/// allows.
#[test]
fn a_replay_ends_with_the_whole_row_laid() {
    let (_, whole) = fresh_and_whole();
    let mut app = app();
    row_brush(&mut app, 1.0, 1.5);
    app.studio.rows.budget = NO_TIME;
    let frames = app.replay_now(Recording::drag(&[CENTRE, FAR], [SIZE.x, SIZE.y], 1));
    assert!(!app.rows_owed(), "the replay ended with stamps owed");
    assert_eq!(app.history.stats().undo_entries, 1, "the replay's stroke was not ended");
    assert_eq!(digest(&app), whole, "the replay's row is not the whole row");
    let stamps: u32 = frames.iter().map(|frame| frame.stamps).sum();
    assert!(stamps >= 5, "the replay's table has {stamps} stamps: not the row's");
    assert!(
        frames.iter().all(|frame| frame.stamps <= 1),
        "a frame of the replay laid more than its time allows"
    );
}

/// A press that does not come as a message, as a finger held still makes
/// one on a frame (`app/touch.rs`), has the row before laid and ended
/// before its own begins.
#[test]
fn a_press_made_on_a_frame_finishes_the_row_before() {
    let (_, whole) = fresh_and_whole();
    let mut app = owing(true);
    app.on_pointer(PointerEvent::Pressed {
        button: PointerButton::Left,
        position: iced::Vector::new(CENTRE[0], CENTRE[1] + 60.0),
        size: SIZE,
    });
    assert!(!app.rows_owed(), "a press left the row before owed");
    assert_eq!(app.history.stats().undo_entries, 1, "the row before was not ended");
    assert_eq!(digest(&app), whole, "the row before was cut short, or carried on from the press");
    update(&mut app, released());
}

/// Moves are not kept owed without limit where no frame comes to lay them
/// in, as none comes to a window nothing is shown of: past the most kept,
/// everything owed is laid. And the row is the row all the same.
#[test]
fn moves_are_not_kept_owed_without_limit() {
    let points = ring(600, 100.0);
    let mut whole = app();
    row_brush(&mut whole, 1.0, 1.0);
    drag(&mut whole, &points, 64);
    let whole = digest(&whole);

    let mut app = app();
    row_brush(&mut app, 1.0, 1.0);
    app.studio.rows.budget = NO_TIME;
    update(&mut app, moved(points[0]));
    update(&mut app, Message::Frame);
    update(&mut app, pressed(points[0]));
    update(&mut app, Message::Frame);
    let mut most = 0;
    for to in &points[1..] {
        // And no frame.
        update(&mut app, moved(*to));
        most = most.max(app.studio.rows.owed.len());
    }
    assert!(most > MOST_OWED / 2, "the fixture kept {most} moves owed at the most: no test");
    assert!(most <= MOST_OWED, "{most} moves were kept owed");
    update(&mut app, released());
    frames_until_laid(&mut app, &mut Vec::new());
    assert_eq!(digest(&app), whole, "laid past the limit, another row");
}

fn key(key: iced::keyboard::Key, modifiers: iced::keyboard::Modifiers) -> Message {
    Message::KeyPressed { key, modifiers }
}

/// What neither reads the body nor changes it leaves what is owed for the
/// frames: a key held for the next one, one that stands for nothing, a wake
/// of the clock. A shortcut's letter does what it stands for to a finished
/// row: the undo it asks for (Cmd+Z on macOS, Ctrl+Z elsewhere) takes off
/// the whole of it.
#[test]
fn what_reads_nothing_leaves_a_row_waiting() {
    use iced::keyboard::{Key, Modifiers, key::Named};
    let (fresh, whole) = fresh_and_whole();
    let mut app = owing(true);
    let owed = app.studio.rows.owed.len();
    for message in [
        key(Key::Named(Named::Shift), Modifiers::SHIFT),
        key(Key::Named(Named::Control), Modifiers::CTRL),
        key(Key::Unidentified, Modifiers::empty()),
        key(Key::Named(Named::F9), Modifiers::empty()),
        key(Key::Character("\u{e6}".into()), Modifiers::empty()),
        Message::Wake,
    ] {
        update(&mut app, message.clone());
        assert_eq!(app.studio.rows.owed.len(), owed, "{message:?} had what is owed laid");
    }
    update(&mut app, key(Key::Character("z".into()), Modifiers::COMMAND));
    assert!(!app.rows_owed(), "an undo by its key left a row owed");
    assert_eq!(digest(&app), fresh, "an undo by its key took off part of a row");
    update(&mut app, Message::Redo);
    assert_eq!(digest(&app), whole, "what the undo took off was not the whole row");
}

/// A finger draws a row as the mouse does: its moves lay what the frame has
/// time for and the rest waits, and its lift is the button's. With a frame
/// of no time, a finger's next move laid all that was owed.
#[test]
fn a_finger_leaves_a_row_waiting_as_the_mouse_does() {
    use crate::message::TouchPhase;
    let touch = |app: &mut Hani, phase, at: [f32; 2]| {
        let position = iced::Vector::new(at[0], at[1]);
        update(
            app,
            Message::Pointer(PointerEvent::Touch { finger: 1, phase, position, size: SIZE }),
        );
    };
    let mut app = app();
    row_brush(&mut app, 1.0, 1.5);
    app.studio.rows.budget = NO_TIME;
    touch(&mut app, TouchPhase::Down, CENTRE);
    touch(&mut app, TouchPhase::Moved, FAR);
    update(&mut app, Message::Frame);
    assert!(app.rows_owed(), "the fixture owes nothing");
    let laid = app.doc.active_volume().is_recording();
    assert!(laid, "no stroke is under way");
    touch(&mut app, TouchPhase::Moved, [FAR[0], FAR[1] + 1.0]);
    assert!(app.rows_owed(), "a finger's move had the row laid whole");
    touch(&mut app, TouchPhase::Up, [FAR[0], FAR[1] + 1.0]);
    assert!(app.rows_owed(), "a finger's lift had the row laid whole");
    assert_eq!(app.history.stats().undo_entries, 0, "a row still owed was ended");
    frames_until_laid(&mut app, &mut Vec::new());
    assert_eq!(app.history.stats().undo_entries, 1, "a finger's row is not one undo entry");
}

/// What a row's fast flick costs with a key held in its tail, which the
/// window repeats: the longest the window is held for, and the whole, at a
/// voxel of 0.0625 mm, with a brush of 62 voxels and one of 16. The best of
/// three, each figure by itself. Not a claim: run by hand,
/// `cargo test --release -p hani-app -- --ignored what_a_flick_costs_with_a_key_in_its_tail --nocapture`.
#[test]
#[ignore = "a measurement, run by hand"]
fn what_a_flick_costs_with_a_key_in_its_tail() {
    use iced::keyboard::{Key, Modifiers, key::Named};
    for voxels in [62.0, 16.0] {
        let (mut longest, mut whole) = (f32::INFINITY, f32::INFINITY);
        let mut frames = 0;
        for _ in 0..3 {
            let mut app = app();
            crate::app::test_support::resampled_to(&mut app, 0.0625);
            row_brush(&mut app, voxels * 0.0625, 0.25);
            app.studio.rows.budget = Some(A_FRAMES_WORTH);
            update(&mut app, moved(CENTRE));
            update(&mut app, pressed(CENTRE));
            update(&mut app, Message::Frame);
            update(&mut app, moved([CENTRE[0] + 220.0, CENTRE[1]]));
            let mut held = Vec::new();
            loop {
                let started = web_time::Instant::now();
                update(&mut app, Message::Frame);
                if !held.is_empty() {
                    let (key, modifiers) = (Key::Named(Named::Shift), Modifiers::SHIFT);
                    update(&mut app, Message::KeyPressed { key, modifiers });
                }
                held.push(started.elapsed().as_secs_f32() * 1000.0);
                if !app.rows_owed() {
                    break;
                }
            }
            longest = longest.min(held.iter().copied().fold(0.0, f32::max));
            whole = whole.min(held.iter().sum());
            frames = held.len();
        }
        eprintln!(
            "{voxels} voxels: longest {longest:.1} ms, whole {whole:.1} ms in {frames} frames"
        );
    }
}

/// Undo in the Edit menu can be pressed while the first stroke of a new
/// document is still being laid, and takes the whole of it back (issue 669).
#[test]
fn undo_is_live_while_the_first_stroke_is_being_laid() {
    let mut app = owing(true);
    let fresh = digest(&super::super::test_support::app());
    assert!(!app.history.can_undo() && app.can_undo(), "Undo is greyed");
    update(&mut app, Message::Undo);
    assert_eq!(digest(&app), fresh, "Undo did not take the stroke back");
    assert!(!app.can_undo(), "Undo is live with nothing to take back");
}

/// A page that is hidden is given no frames, so what a stroke owes is laid
/// then, and the document marked unsaved; and while it is owed the browser is
/// asked to warn before the page is left (issue 669).
#[test]
fn a_page_that_is_hidden_finishes_the_stroke_and_is_warned_about() {
    let mut whole = owing(true);
    whole.finish_owed_rows();

    let mut app = owing(true);
    assert!(!app.document_unsaved(), "the stroke has ended, and this says nothing of one owed");
    update(&mut app, Message::Frame);
    assert!(app.rows_owed() && app.shelf.warning, "no warning over a stroke still being laid");
    update(&mut app, Message::PageHidden);
    assert!(!app.rows_owed() && app.document_unsaved(), "the stroke is not finished");
    assert!(app.shelf.warning, "no warning over unsaved work");
    assert_eq!(digest(&app), digest(&whole), "the stroke is not all there");
    assert_eq!(app.history.stats().undo_entries, 1);
}

/// Issue 293: where a stamp lands does not turn on how many the frame before
/// took. A row that grows the body is the same, to the bit, laid in one frame
/// or a stamp to a frame.
#[test]
fn a_row_that_grows_the_body_is_the_row_whatever_the_frames_were() {
    let laid = |budget: Option<Duration>| {
        // Its faces a stamp's height short of a brick's edge.
        let mut app = over_a_cube(22.0);
        update(&mut app, Message::Brush(BrushMessage::DynamicRadius(false)));
        row_brush(&mut app, 2.5, 0.5);
        set(&mut app, StudioMessage::StampHeightChanged(1.0));
        app.studio.rows.budget = budget;
        let box_before = app.doc.world_bounds();
        update(&mut app, moved([216.0, 390.0]));
        update(&mut app, pressed([216.0, 390.0]));
        update(&mut app, moved([584.0, 210.0]));
        let mut stamps = Vec::new();
        update(&mut app, Message::Frame);
        stamps.push(app.phases.last().stamps);
        update(&mut app, released());
        frames_until_laid(&mut app, &mut stamps);
        assert_ne!(app.doc.world_bounds(), box_before, "the row did not grow the body's box");
        (digest(&app), stamps)
    };
    let (whole, at_once) = laid(None);
    let (parted, frames) = laid(NO_TIME);
    assert!(at_once[0] >= 5 && frames.len() >= 5, "{at_once:?} {frames:?}");
    assert_eq!(whole, parted, "the row turned on the frames it was laid in");
}

/// The ball put aside for a cube of `half` millimetres each way from the
/// middle.
fn over_a_cube(half: f32) -> Hani {
    let mut app = app();
    let voxel = app.doc.voxel_size();
    let mut volume = hani_core::Volume::new(voxel);
    let reach = Vec3::splat(half + 4.0 * voxel);
    volume.edit_box(-reach, reach, |at, _| {
        let out = at.abs() - Vec3::splat(half);
        let distance = out.max(Vec3::ZERO).length() + out.max_element().min(0.0);
        (distance / voxel).clamp(-3.0, 3.0)
    });
    app.doc = hani_core::Document::from_volume(volume).into();
    app
}

/// Issue 294: a row over the edges of a cube presses each place once. It rises
/// no more than a stamp's height above what the same row raises on a flat
/// face (read off the body's box, a voxel out at each end), however many moves
/// come to a frame. These are rows that raised 16 to 43 mm before, found among
/// 360 single ones.
#[test]
fn a_row_across_an_edge_does_not_climb_its_own_stamps() {
    // The view tilted by `tilt`, a row `length` pixels long running `way`
    // twenty-fourths of a turn from the right, `off` pixels beside the middle.
    let grew = |tilt: f32, (way, off): (u8, f32), length: f32, frame: usize| {
        let mut app = over_a_cube(23.75);
        app.camera.orbit_radians(Vec2::new(0.0, tilt));
        row_brush(&mut app, 2.0, 0.5);
        set(&mut app, StudioMessage::StampChosen(BuiltIn::Scale));
        let before = app.doc.active_volume().surface_bounds().expect("a cube");
        let along = Vec2::from_angle(f32::from(way) * std::f32::consts::TAU / 24.0);
        let from = Vec2::from(CENTRE) + along.perp() * off;
        drag(&mut app, &line(from.into(), (from + along * length).into(), 60), frame);
        let now = app.doc.active_volume().surface_bounds().expect("a cube");
        let height = app.brush.radius * app.studio.stamp_height + 2.0 * app.doc.voxel_size();
        ((before.0 - now.0).max(now.1 - before.1).max_element(), height)
    };
    let (flat, height) = grew(0.0, (12, 0.0), 100.0, 1);
    assert!(flat > 0.0, "the fixture's row raised nothing");
    let rows = [
        (0.0, (22, -75.0)),
        (0.0, (15, 40.0)),
        (0.5, (3, 0.0)),
        (0.5, (0, 0.0)),
        (0.5, (5, -40.0)),
    ];
    for (tilt, row) in rows {
        for frame in [1, 4] {
            let (over, _) = grew(tilt, row, 330.0, frame);
            assert!(
                over <= flat + height,
                "the row {row:?}, the view tilted {tilt}, {frame} moves a frame: the body grew \
                 {over} mm, and {flat} on a flat face"
            );
        }
    }
}

/// Which way up a stamp at an edge is: along the row's next step where that
/// lies across the surface, and along the row before the edge where it runs
/// into it or there is none.
#[test]
fn a_stamp_at_an_edge_faces_the_way_the_row_was_going() {
    let (on, into, before) = (Vec3::new(2.0, 0.0, -0.3), Vec3::new(0.2, 0.0, -2.0), Vec3::X);
    let toward = Vec3::new(3.0, 4.0, -9.0);
    let up = |ahead, heading| facing(Vec3::Z, ahead, heading, toward);
    assert_eq!(up(Some(on), Some(before)), on);
    assert_eq!(up(Some(into), Some(before)), before);
    assert_eq!(up(None, Some(before)), before);
    // Neither is any use where the row before ran into this face too.
    assert_eq!(up(Some(into), Some(Vec3::NEG_Z)), into);
    assert_eq!(up(None, Some(Vec3::NEG_Z)), toward);
    assert_eq!((up(Some(into), None), up(None, None)), (into, toward));
}
