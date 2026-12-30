// SPDX-License-Identifier: AGPL-3.0-only

//! What a frame has no time for of a drag of the Move brush, through the
//! application (issue 440, and the review of pull request 848): the material
//! ends where the pointer did in however many events and frames it went
//! there, and whatever ends the gesture early finds the whole of it.

use hani_core::brush::compound::{Profile, Shape};

use super::super::cross_section_tests::{DRAGGED, VOXEL, bump, pixels, pulled};
use super::super::row_tests::{CENTRE, line, moved, pressed, released};
use super::super::test_support::{digest, update};
use super::*;
use crate::message::{PointerEvent, Rail, StudioMessage};

/// No time at all: a frame lays the one lock every frame lays.
const NO_TIME: Option<Duration> = Some(Duration::ZERO);

/// The plain curve of most brushes, and flat middles as wide as they go.
const FLATS: [f32; 4] = [0.0, 0.6, 0.8, 0.95];

fn flat_to(plateau: f32) -> Profile {
    Profile { shape: Shape::Smooth, plateau }
}

/// Frames until nothing is owed, and the most locks one of them laid.
fn frames_until_laid(app: &mut Hani) -> u32 {
    let mut most = 0;
    for _ in 0..500 {
        if !app.rows_owed() {
            return most;
        }
        update(app, Message::Frame);
        most = most.max(app.phases.last().stamps);
    }
    panic!("a drag's owed locks were never laid");
}

/// Press at the bump and drag it [`DRAGGED`] along X in `events` moves,
/// `per_frame` of them to a frame, and let go.
fn pull(app: &mut Hani, events: usize, per_frame: usize) {
    let to = [CENTRE[0] + pixels(app, DRAGGED), CENTRE[1]];
    update(app, moved(CENTRE));
    update(app, pressed(CENTRE));
    update(app, Message::Frame);
    for moves in line(CENTRE, to, events)[1..].chunks(per_frame) {
        for &at in moves {
            update(app, moved(at));
        }
        update(app, Message::Frame);
    }
    update(app, released());
}

/// A drag of 4 mm ends in the same place in 1, 2, 4 and 10 events, one to a
/// frame or four, with all the time there is and with a frame's time of one
/// lock; with every width of flat middle, over a mask and free, and with a
/// brush of four voxels.
///
/// The same within a quarter of a voxel: each lock is used up whole before
/// the next, so all are taken at the same places, and what is left to differ
/// is the end of the last, where a warp that much longer than the one that
/// stands is not laid (`MOVE_SETTLE_VOXELS`).
///
/// The bump goes 2.9 to 3.4 mm of the 4 with the plain curve, which holds the
/// middle alone and leaves the bump's sides behind; and the small brush is as
/// large as the bump, and takes the top of it along.
///
/// At two locks an event the widest middle over a mask carried it 0.36 mm in
/// one event, 0.74 in two, 1.48 in four and 3.71 in ten; and with locks given
/// up a little short of the cap the small brush over a mask took it 2.35 mm
/// in two events and 1.33 in twenty.
#[test]
fn a_drag_ends_in_the_same_place_in_however_many_events() {
    let mut wrong = Vec::new();
    let of_12_voxels = FLATS.map(|plateau| (6.0, plateau, 0.7));
    for masked in [false, true] {
        for (radius, plateau, goes) in of_12_voxels.into_iter().chain([(2.0, 0.0, 0.3)]) {
            let mut app = pulled(flat_to(plateau), radius, masked);
            let (before, fresh) = (bump(&app), digest(&app));
            let mut ends = Vec::new();
            for budget in [None, NO_TIME] {
                app.studio.rows.budget = budget;
                for (events, per_frame) in [(1, 1), (2, 1), (4, 1), (10, 1), (10, 4)] {
                    pull(&mut app, events, per_frame);
                    let most = frames_until_laid(&mut app);
                    assert!(most <= 1, "a frame with time for one lock laid {most}");
                    ends.push(bump(&app) - before);
                    update(&mut app, Message::Undo);
                    assert_eq!(digest(&app), fresh, "a drag was not one undo entry");
                }
            }
            let (least, most) = ends
                .iter()
                .fold((f32::INFINITY, 0.0_f32), |(least, most), &at| (least.min(at), most.max(at)));
            if most - least > 0.25 * VOXEL || least < goes * DRAGGED {
                wrong.push(format!("{radius} mm, flat to {plateau}, masked {masked}: {ends:.2?}"));
            }
        }
    }
    assert!(wrong.is_empty(), "of {DRAGGED} mm:\n{}", wrong.join("\n"));
}

/// The widest flat middle over a mask, dragged the whole way in one event and
/// a frame on: one lock laid and the rest owed, the button down or let go.
/// With the fields not begun and laid whole.
fn owing(let_go: bool) -> (Hani, u64, u64) {
    let mut app = pulled(flat_to(0.95), 6.0, true);
    let fresh = digest(&app);
    pull(&mut app, 1, 1);
    let whole = digest(&app);
    assert_ne!(whole, fresh, "the fixture's drag moved nothing");
    update(&mut app, Message::Undo);
    assert_eq!(digest(&app), fresh);

    app.studio.rows.budget = NO_TIME;
    let to = [CENTRE[0] + pixels(&app, DRAGGED), CENTRE[1]];
    update(&mut app, moved(CENTRE));
    update(&mut app, pressed(CENTRE));
    update(&mut app, Message::Frame);
    update(&mut app, moved(to));
    update(&mut app, Message::Frame);
    if let_go {
        update(&mut app, released());
    }
    assert!(app.rows_owed(), "the fixture owes nothing");
    (app, fresh, whole)
}

/// The release waits for what is owed: the stroke is open until the frames
/// after have laid the last of it, each drawn, and then it is one undo entry
/// and the field a drag laid at once leaves, to the bit.
#[test]
fn a_drag_let_go_is_finished_a_lock_a_frame() {
    let (mut app, fresh, whole) = owing(true);
    let entries = app.history.stats().undo_entries;
    assert!(app.drag.is_none() && app.doc.active_volume().is_recording(), "the stroke is over");
    update(&mut app, Message::Frame);
    assert_eq!(app.phases.last().stamps, 1, "a frame of no time laid no lock, or several");
    let mut left = Vec::new();
    app.doc.take_dirty(&mut left);
    assert!(left.is_empty(), "a lock was laid and not drawn");
    frames_until_laid(&mut app);
    assert_eq!(app.history.stats().undo_entries, entries + 1);
    assert!(!app.doc.active_volume().is_recording(), "the stroke was not ended");
    assert_eq!(digest(&app), whole, "the drag is not the one laid at once");
    update(&mut app, Message::Undo);
    assert_eq!(digest(&app), fresh, "the drag was not one undo entry");
}

/// What ends a drag early finds the whole of it: an undo takes all of it
/// back, and another tool, a number set, a press, the pointer leaving the
/// window, a save and the window closed find it laid. Let go or not.
#[test]
fn what_ends_a_drag_early_finds_the_whole_of_it() {
    for let_go in [false, true] {
        let (mut app, fresh, whole) = owing(let_go);
        update(&mut app, Message::Undo);
        assert!(!app.rows_owed());
        assert_eq!(digest(&app), fresh, "an undo took back part of a drag, let go {let_go}");
        update(&mut app, Message::Redo);
        assert_eq!(digest(&app), whole, "the undo took back part of a drag, let go {let_go}");

        for (what, message) in [
            ("another tool", Message::RailChosen(Rail::Brush)),
            ("a flat middle set", Message::Studio(StudioMessage::PlateauChanged(0.1))),
            ("a save", Message::SaveAsRequested),
            ("quitting", Message::CloseRequested(iced::window::Id::unique())),
        ] {
            let (mut app, _, whole) = owing(let_go);
            update(&mut app, message);
            assert!(!app.rows_owed(), "{what}, let go {let_go}: some of it is owed");
            assert_eq!(digest(&app), whole, "{what}, let go {let_go}: the drag was cut short");
        }
    }
    let (mut app, _, whole) = owing(true);
    update(&mut app, pressed([CENTRE[0], CENTRE[1] + 60.0]));
    assert_eq!(digest(&app), whole, "a press cut the drag before it short");
}

/// The pointer leaving the window ends nothing by itself: what was owed when
/// it left is laid by the frames after, and none is lost.
#[test]
fn a_pointer_that_leaves_the_window_leaves_the_drag_whole() {
    for let_go in [false, true] {
        let (mut app, _, whole) = owing(let_go);
        update(&mut app, Message::Pointer(PointerEvent::Left));
        frames_until_laid(&mut app);
        assert_eq!(digest(&app), whole, "let go {let_go}: the drag was cut short");
    }
}

/// The view turned in the middle of a drag, as a SpaceMouse turns it, with
/// some of the drag owed: each move goes in the plane of the screen through
/// where the last one ends, and not through where the material has got to.
#[test]
fn a_view_turned_in_a_drag_leaves_it_the_same_whatever_is_owed() {
    let mut ends = Vec::new();
    for budget in [None, NO_TIME] {
        let mut app = pulled(flat_to(0.95), 6.0, true);
        app.studio.rows.budget = budget;
        let far = pixels(&app, DRAGGED);
        update(&mut app, moved(CENTRE));
        update(&mut app, pressed(CENTRE));
        update(&mut app, Message::Frame);
        update(&mut app, moved([CENTRE[0] + far, CENTRE[1]]));
        update(&mut app, Message::Frame);
        assert_eq!(app.rows_owed(), budget.is_some());
        app.camera.yaw += 0.6;
        app.publish_camera();
        update(&mut app, moved([CENTRE[0] + 1.25 * far, CENTRE[1]]));
        update(&mut app, Message::Frame);
        frames_until_laid(&mut app);
        ends.push(app.move_grab.expect("the button is down") + app.move_stroke.applied());
    }
    let apart = ends[0].distance(ends[1]);
    assert!(apart <= 0.25 * VOXEL, "{ends:?}: {apart} mm apart");
}

/// Shift held while a drag let go is still being laid makes another brush of
/// the one in hand, and not of the one the drag was made with.
#[test]
fn a_key_held_after_the_release_leaves_the_drag_the_brush_it_had() {
    let (mut app, _, whole) = owing(true);
    update(
        &mut app,
        Message::Pointer(PointerEvent::Modifiers { shift: true, control: false, alt: false }),
    );
    assert!(app.rows_owed(), "a key held had the drag laid whole");
    assert_ne!(app.effective_brush().kind, hani_core::BrushKind::Move, "Shift changes nothing");
    frames_until_laid(&mut app);
    assert_eq!(digest(&app), whole, "the rest was laid with another brush");
}

/// A document put aside takes what a drag owes with it.
#[test]
fn a_document_put_aside_takes_the_locks_owed_with_it() {
    let (mut app, ..) = owing(false);
    app.reset_sculpt_to(8.0);
    assert!(!app.rows_owed(), "the new document owes the old one's drag");
    let fresh = digest(&app);
    for _ in 0..3 {
        update(&mut app, Message::Frame);
    }
    assert_eq!(digest(&app), fresh, "the old drag was laid on the new document");
}

/// Moves are not kept without limit where no frame comes to lay them in, nor
/// laid all at once for it; and the last of them is where the drag ends.
#[test]
fn a_drags_moves_are_not_kept_without_limit() {
    let mut app = pulled(flat_to(0.95), 6.0, false);
    app.studio.rows.budget = NO_TIME;
    let to = [CENTRE[0] + pixels(&app, DRAGGED), CENTRE[1]];
    update(&mut app, moved(CENTRE));
    update(&mut app, pressed(CENTRE));
    for step in 0..2 * MOST_OWED {
        // Handled one by one: moves are gathered for a frame that is to come.
        let there = if step + 1 == 2 * MOST_OWED || step % 2 == 0 { to } else { CENTRE };
        update(&mut app, moved(there));
        app.handle_moves();
        assert!(app.studio.rows.owed.len() <= MOST_OWED);
    }
    assert!(app.rows_owed(), "all of it was laid with no frame to lay it in");
    app.finish_owed_rows();
    let holds = app.move_grab.expect("the button is down");
    let wants = app.view_plane_point(Vec2::from(to), holds);
    // What is too short to lay: a quarter of a voxel.
    let short = (holds + app.move_stroke.applied()).distance(wants);
    assert!(short <= 0.25 * VOXEL + 1.0e-3, "the drag ends {short} mm from the pointer");
}
