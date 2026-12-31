// SPDX-License-Identifier: AGPL-3.0-only

//! What a frame has no time for of a drag of the Move brush, through the
//! application (issue 440, and the review of pull request 848): the material
//! ends where the pointer did in however many events and frames it went
//! there; whatever ends the gesture early finds it there, but for an undo,
//! which takes it back; and none of them waits for more than a few locks,
//! however far behind the hand the material is.

use hani_core::MirrorAxis;
use hani_core::brush::compound::{Profile, Shape};

use super::super::cross_section_tests::{DRAGGED, VOXEL, bump, pixels, pulled};
use super::super::row_tests::{CENTRE, SIZE, line, moved, pressed, released};
use super::super::test_support::{Scratch, digest, press_the_puck, resampled_to, update};
use super::*;
use crate::app::LensMessage;
use crate::app::{
    ConfirmChoice, DocumentMessage, LayersMessage, RadialMessage, Rail, SaveMessage, StudioMessage,
    TitleBarMessage,
};
use crate::message::{PointerButton, PointerEvent};
use crate::spacemouse::ButtonAction;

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

/// What ends a drag early finds the whole of it: another tool, a number set,
/// a press, a save and the window closed. Let go or not.
#[test]
fn what_ends_a_drag_early_finds_the_whole_of_it() {
    for let_go in [false, true] {
        for (what, message) in [
            ("another tool", Message::RailChosen(Rail::Brush)),
            ("a flat middle set", Message::Studio(StudioMessage::PlateauChanged(0.1))),
            ("a save", Message::Save(SaveMessage::AsRequested)),
            (
                "quitting",
                Message::TitleBar(TitleBarMessage::CloseRequested(iced::window::Id::unique())),
            ),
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

/// How far behind the hand the material is left, and by what.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Behind {
    /// To and fro, 3 mm to a side, and off to one side at the end.
    Scribble,
    /// One quick drag of 9 mm.
    OneWay,
}

/// The slowest brush there is, 40 voxels at the widest flat middle over a
/// mask, with a drag of it owed in frames of one lock: 90 locks of half a
/// voxel each for the quick drag, and 250 for the scribble. Laid whole, 9 mm
/// was 1.7 s, and a scribble of a second 37 s (the review of pull request
/// 848). With the field as it was before it, and the last place the pointer
/// was at.
fn far_behind(behind: Behind, let_go: bool) -> (Hani, u64, [f32; 2]) {
    let mut app = pulled(flat_to(0.95), 8.0, true);
    resampled_to(&mut app, 0.2);
    let fresh = digest(&app);
    app.studio.rows.budget = NO_TIME;
    let from = [CENTRE[0] - pixels(&app, 4.5), CENTRE[1]];
    let far = pixels(&app, 3.0);
    let places: Vec<[f32; 2]> = match behind {
        Behind::Scribble => (0..8)
            .map(|event| from[0] + if event % 2 == 0 { far } else { -far })
            .chain([from[0] + 0.5 * far])
            .map(|across| [across, CENTRE[1]])
            .collect(),
        Behind::OneWay => line(from, [CENTRE[0] + pixels(&app, 4.5), CENTRE[1]], 3)[1..].to_vec(),
    };
    update(&mut app, moved(from));
    update(&mut app, pressed(from));
    update(&mut app, Message::Frame);
    for &at in &places {
        update(&mut app, moved(at));
        update(&mut app, Message::Frame);
    }
    if let_go {
        update(&mut app, released());
    }
    assert!(app.rows_owed(), "{behind:?}: the fixture owes nothing");
    (app, fresh, *places.last().expect("a place"))
}

const BEHIND: [Behind; 2] = [Behind::Scribble, Behind::OneWay];

/// The most locks anything may have to wait for with the brush of
/// [`far_behind`]: the seven the limit allows, and one either side of them,
/// for the frame that is counted with them and a stroke a press begins.
const A_FEW: u32 = 9;

/// The locks laid since the last frame, that of the frame that ends the
/// count among them.
fn locks_laid(app: &mut Hani) -> u32 {
    update(app, Message::Frame);
    app.phases.last().stamps
}

/// Whatever cannot wait for a drag has a few locks to wait for, however far
/// behind the hand the material is, and finds it where the hand is; and so do
/// the frames after the pen is up.
#[test]
fn what_cannot_wait_for_a_drag_waits_for_a_few_locks() {
    type Deed = (&'static str, fn() -> Message);
    let deeds: [Deed; 7] = [
        ("a press", || pressed([CENTRE[0], CENTRE[1] + 60.0])),
        ("another tool", || Message::RailChosen(Rail::Brush)),
        ("a flat middle set", || Message::Studio(StudioMessage::PlateauChanged(0.1))),
        ("a layer", || Message::Layers(LayersMessage::Added)),
        ("a new sculpt", || Message::Document(DocumentMessage::NewSculpt)),
        ("a save", || Message::Save(SaveMessage::AsRequested)),
        ("quitting", || {
            Message::TitleBar(TitleBarMessage::CloseRequested(iced::window::Id::unique()))
        }),
    ];
    for (behind, let_go) in [(Behind::OneWay, false), (Behind::Scribble, true)] {
        let (mut app, _, last) = far_behind(behind, false);
        app.finish_owed_rows();
        let holds = app.move_grab.expect("the button is down");
        let wants = app.view_plane_point(Vec2::from(last), holds);
        // What is too short to lay: a quarter of a voxel.
        let short = (holds + app.move_stroke.applied()).distance(wants);
        assert!(short <= 0.25 * 0.2 + 1.0e-3, "{behind:?}: ends {short} mm from the pointer");

        let (mut app, ..) = far_behind(behind, let_go);
        app.finish_owed_rows();
        let laid = digest(&app);
        // The rest is the same limit by the same door: two of them for the
        // scribble.
        let asked = if behind == Behind::OneWay { &deeds[..] } else { &deeds[..2] };
        for &(what, message) in asked {
            let case = format!("{what} after {behind:?}, let go {let_go}");
            let (mut app, ..) = far_behind(behind, let_go);
            update(&mut app, message());
            assert_eq!(digest(&app), laid, "{case}: not where the pointer was");
            let locks = locks_laid(&mut app);
            assert!(locks <= A_FEW, "{case}: {locks} locks to wait for");
        }

        let (mut app, ..) = far_behind(behind, true);
        let mut frames = 0;
        while app.rows_owed() {
            update(&mut app, Message::Frame);
            frames += 1;
            assert!(frames <= A_FEW, "{behind:?}: the model goes on moving after the pen is up");
        }
    }
}

/// What only moves the view has none of a drag laid for it, and the rest,
/// laid over the frames after, is the same to the bit as with the view left
/// alone: the wheel with the button down or up, and once it is up the view
/// turned and panned, by a button and by the cube, and its lens.
///
/// The wheel had all of it laid as it came, and with eight copies over a mask
/// that was 1.2 s (the third review of pull request 848).
#[test]
fn what_moves_the_view_lets_the_drag_wait_and_leaves_it_the_same() {
    // An edge of the cube, as its middle is the front the view is at.
    let edge = |app: &Hani| {
        let (corner, size) = crate::navcube::corner_rect(app.viewport_size);
        let across = (0..size.x as u32).map(|out| corner + Vec2::new(out as f32, 0.5 * size.y));
        let on = |at: &Vec2| crate::navcube::pick(&app.camera, app.viewport_size, *at).is_some();
        across.into_iter().find(on).expect("the cube is in its corner").to_array()
    };
    let turned = |app: &mut Hani, button: PointerButton, from: [f32; 2]| {
        let at = |to: [f32; 2]| iced::Vector::new(to[0], to[1]);
        let to = [from[0] - 40.0, from[1] + 25.0];
        for event in [
            PointerEvent::Pressed { button, position: at(from), size: SIZE },
            PointerEvent::Moved { position: at(to), size: SIZE },
            PointerEvent::Released { button },
        ] {
            update(app, Message::Pointer(event));
        }
    };
    let wheel = |app: &mut Hani| {
        update(
            app,
            Message::Pointer(PointerEvent::Scrolled {
                amount: 1.0,
                position: iced::Vector::new(CENTRE[0], CENTRE[1]),
                size: SIZE,
            }),
        );
    };
    type Deed<'a> = (&'static str, bool, &'a dyn Fn(&mut Hani));
    let deeds: [Deed; 6] = [
        ("the wheel in the drag", false, &wheel),
        ("the wheel", true, &wheel),
        ("a turn", true, &|app| turned(app, PointerButton::Right, CENTRE)),
        ("a pan", true, &|app| turned(app, PointerButton::Middle, CENTRE)),
        ("the cube", true, &|app| turned(app, PointerButton::Left, edge(app))),
        ("the lens", true, &|app| update(app, Message::Lens(LensMessage::Flipped))),
    ];
    for (what, let_go, deed) in deeds {
        let (mut app, ..) = far_behind(Behind::OneWay, let_go);
        frames_until_laid(&mut app);
        let whole = digest(&app);

        let (mut app, fresh, _) = far_behind(Behind::OneWay, let_go);
        let (had, saw) = (digest(&app), app.camera);
        deed(&mut app);
        // The cube's click flies there over the frames.
        assert!(app.camera != saw || app.flight.is_some(), "{what}: the view did not move");
        assert!(app.rows_owed(), "{what}: the rest was laid for it");
        assert_eq!(digest(&app), had, "{what}: some of it was laid for it");
        // One lock a frame, the first with the way that is over the limit.
        frames_until_laid(&mut app);
        assert_eq!(digest(&app), whole, "{what}: the drag is another for it");
        if !let_go {
            update(&mut app, released());
        }
        assert_eq!(app.move_grab, None, "{what}: the stroke is not ended");
        update(&mut app, Message::Undo);
        assert_eq!(digest(&app), fresh, "{what}: not one undo");
    }
}

/// The ring is not put back at what Move holds by the frames that lay the
/// rest, once the button that is down turns the view.
#[test]
fn a_view_turned_after_a_drag_has_no_ring_at_the_material() {
    let (mut app, ..) = owing(true);
    let at = |to: [f32; 2]| iced::Vector::new(to[0], to[1]);
    let button = PointerButton::Right;
    let press = PointerEvent::Pressed { button, position: at(CENTRE), size: SIZE };
    update(&mut app, Message::Pointer(press));
    update(&mut app, moved([CENTRE[0] + 60.0, CENTRE[1] + 25.0]));
    update(&mut app, Message::Frame);
    // And one in which the pointer is still, which finds no hover anew.
    update(&mut app, Message::Frame);
    assert!(app.rows_owed() && app.move_grab.is_some(), "the fixture owes nothing");
    assert_ne!(app.hover, app.move_grab, "the ring is at the material");
}

/// Eight copies of the brush of [`far_behind`] over a mask, of which one lock
/// is past the limit by itself. What is promised of them: every copy is
/// counted; the way is not cut short, so the material ends where the hand is;
/// it takes a lock for each fifth of the radius and no more; and an undo lays
/// none of it.
///
/// Not that the wait is short: 0.3 s for 18 mm in release on all threads, and
/// 0.7 s on the one thread a test has (`docs/PERFORMANCE.md`, issue 860).
#[test]
fn eight_copies_over_a_mask_end_where_the_hand_is_in_a_lock_a_fifth() {
    let behind = || {
        let mut app = pulled(flat_to(0.95), 8.0, true);
        resampled_to(&mut app, 0.2);
        // Round the axis the ball stands on, so that they are side by side
        // and not one over another.
        update(&mut app, Message::Radial(RadialMessage::Copies(8.0)));
        update(&mut app, Message::Radial(RadialMessage::Axis(MirrorAxis::Y)));
        let fresh = digest(&app);
        app.studio.rows.budget = NO_TIME;
        let across = pixels(&app, 4.5);
        let (from, to) = ([CENTRE[0] - across, CENTRE[1]], [CENTRE[0] + across, CENTRE[1]]);
        update(&mut app, moved(from));
        update(&mut app, pressed(from));
        update(&mut app, Message::Frame);
        for &at in &line(from, to, 3)[1..] {
            update(&mut app, moved(at));
            update(&mut app, Message::Frame);
        }
        assert!(app.rows_owed(), "the fixture owes nothing");
        (app, fresh, to)
    };
    let (mut app, fresh, to) = behind();
    assert_eq!(app.most_locks(), Some(1), "one lock is past the limit: a copy is not counted");
    let from_the_pointer = |app: &Hani| {
        let holds = app.move_grab.expect("the button is down");
        let wants = app.view_plane_point(Vec2::from(to), holds);
        (holds + app.move_stroke.applied()).distance(wants)
    };
    let way = from_the_pointer(&app);
    app.finish_owed_rows();
    let short = from_the_pointer(&app);
    assert!(short <= 0.25 * 0.2 + 1.0e-3, "the way was cut short: {short} mm from the pointer");
    let whole = digest(&app);

    let (mut app, ..) = behind();
    update(&mut app, Message::RailChosen(Rail::Brush));
    assert_eq!(digest(&app), whole, "another tool finds it elsewhere");
    // The frame that is counted with them, and one for the ends of the way.
    let most = (way / (0.2 * 8.0)).ceil() as u32 + 2;
    let locks = locks_laid(&mut app);
    assert!(locks <= most, "{locks} locks for {way} mm, and not {most}");

    let (mut app, ..) = behind();
    update(&mut app, Message::Undo);
    assert!(!app.rows_owed(), "some of it is owed after an undo");
    assert_eq!(digest(&app), fresh, "not the document before the drag");
    let locks = locks_laid(&mut app);
    assert!(locks <= 2, "{locks} locks laid to be taken back");
}

/// A brush of 5 voxels goes next to no way in a lock, which costs next to
/// nothing: what such a drag is owed is held by the count of its locks, 823 of
/// which were 0.35 s. However many sides of a scribble it is behind by.
#[test]
fn a_small_brush_owes_no_more_locks_than_a_count_of_them() {
    let mut most = 0;
    for sides in [1, 2, 3, 12] {
        let mut app = pulled(flat_to(0.95), 1.0, true);
        resampled_to(&mut app, 0.2);
        app.studio.rows.budget = NO_TIME;
        update(&mut app, moved(CENTRE));
        update(&mut app, pressed(CENTRE));
        update(&mut app, Message::Frame);
        for side in 0..sides {
            let far = pixels(&app, if side % 2 == 0 { 1.5 } else { -1.5 });
            update(&mut app, moved([CENTRE[0] + far, CENTRE[1]]));
            update(&mut app, Message::Frame);
        }
        app.finish_owed_rows();
        most = most.max(locks_laid(&mut app) as usize);
    }
    assert!(most > MOST_LOCKS / 2, "{most} locks: the fixture is not far behind");
    assert!(most <= MOST_LOCKS + 2, "{most} locks to wait for");
}

/// An undo does not lay what a drag still owes: the document is the one from
/// before the drag, and redo gives what had been laid. By the key and by a
/// button of the SpaceMouse, let go or not; and of a drag of which nothing had
/// been laid yet the undo takes back that one, and not the stroke before it.
#[test]
fn an_undo_drops_what_a_drag_owes() {
    for by_puck in [false, true] {
        let undo = |app: &mut Hani| {
            if by_puck {
                press_the_puck(app, ButtonAction::Undo);
            } else {
                update(app, Message::Undo);
            }
        };
        for (behind, let_go) in BEHIND.into_iter().flat_map(|at| [(at, false), (at, true)]) {
            let case = format!("{behind:?}, let go {let_go}, by the puck {by_puck}");
            let (mut app, fresh, _) = far_behind(behind, let_go);
            let had = digest(&app);
            undo(&mut app);
            assert!(!app.rows_owed(), "{case}: some of it is owed");
            assert_eq!(digest(&app), fresh, "{case}: not the document before the drag");
            // The puck's button is run by a frame, which has counted them.
            let ran = if by_puck { app.phases.last().stamps } else { 0 };
            let locks = ran + locks_laid(&mut app);
            assert!(locks <= 2, "{case}: {locks} locks laid to be taken back");
            update(&mut app, Message::Redo);
            // The puck's button is run by a frame, which lays its one lock.
            if !by_puck {
                assert_eq!(digest(&app), had, "{case}: redo is not what had been laid");
            }
            assert_ne!(digest(&app), fresh, "{case}: there is nothing to redo");
        }

        let mut app = pulled(flat_to(0.95), 6.0, true);
        let fresh = digest(&app);
        app.studio.rows.budget = NO_TIME;
        update(&mut app, moved(CENTRE));
        update(&mut app, pressed(CENTRE));
        let far = CENTRE[0] + pixels(&app, DRAGGED);
        update(&mut app, moved([far, CENTRE[1]]));
        undo(&mut app);
        assert_eq!(digest(&app), fresh, "by the puck {by_puck}: the stroke before it went");
    }
}

/// A sculpt saved with locks owed holds the drag to where the pointer was,
/// and the crash net waits until none are.
#[test]
fn a_save_and_the_crash_net_have_the_drag_whole() {
    let folder = Scratch::new("drag-owed-saved");
    let path = folder.join("dragged.hani");
    let save_to = |app: &mut Hani, path: &std::path::Path| {
        update(app, Message::Save(SaveMessage::Chosen(Some(path.to_path_buf()))));
        let _ = app.settle_saves();
        assert!(path.exists(), "{}", app.status);
    };
    let (mut app, fresh, whole) = owing(true);
    app.net = crate::app::net::Net::at(folder.join("autosave.hani"));
    app.unsaved = true;
    assert!(app.autosave_due().is_none(), "a net of half a drag");
    save_to(&mut app, &path);
    assert_eq!(digest(&app), whole, "{}: the save cut the drag short", app.status);
    let opened = |path: &std::path::Path| {
        let mut app = super::super::test_support::app();
        update(&mut app, Message::Document(DocumentMessage::OpenRecent(path.to_path_buf())));
        assert!(app.status.starts_with("opened"), "{}", app.status);
        digest(&app)
    };
    // A file keeps the field to a rounding of its own: against one saved with
    // nothing owed.
    let at_rest = folder.join("at-rest.hani");
    save_to(&mut app, &at_rest);
    assert_eq!(opened(&path), opened(&at_rest), "the file has part of the drag");
    update(&mut app, Message::Undo);
    assert_eq!(digest(&app), fresh);
}

/// A document that goes takes what a drag owes with it, and none of it is
/// laid first: a new sculpt, said yes to with the button still down.
#[test]
fn a_new_sculpt_has_nothing_of_a_drag_owed() {
    for let_go in [false, true] {
        let (mut app, ..) = far_behind(Behind::OneWay, let_go);
        app.reset_sculpt_to(8.0);
        assert!(!app.rows_owed(), "let go {let_go}: the new document owes the old one's drag");
        let locks = locks_laid(&mut app);
        assert!(locks <= 2, "let go {let_go}: {locks} locks laid on a document that goes");

        let (mut app, ..) = far_behind(Behind::OneWay, let_go);
        update(&mut app, Message::Document(DocumentMessage::NewSculpt));
        if app.confirm.is_some() {
            update(&mut app, Message::Save(SaveMessage::ConfirmAnswered(ConfirmChoice::Discard)));
        }
        assert!(!app.rows_owed() && app.move_grab.is_none(), "let go {let_go}");
        let fresh = digest(&app);
        for _ in 0..3 {
            update(&mut app, Message::Frame);
        }
        assert_eq!(digest(&app), fresh, "let go {let_go}: the old drag is on the new document");
    }
}
