// SPDX-License-Identifier: AGPL-3.0-only

//! What a frame has no time for of a drag of the Move brush, through the
//! application (issues 440 and 860, and the review of pull request 848): the
//! material ends where the pointer did in however many events and frames it
//! went there; whatever ends the gesture early finds it there; and none of
//! them waits for more than a pass or two, however far the hand went.

use hani_core::MirrorAxis;
use hani_core::brush::compound::{Profile, Shape};

use super::super::cross_section_tests::{DRAGGED, VOXEL, bump, pixels, pulled};
use super::super::row_tests::{CENTRE, SIZE, line, moved, pressed, released};
use super::super::test_support::{Scratch, digest, press_the_puck, resampled_to, update};
use super::*;
use crate::app::RadialMessage;
use crate::message::{
    ConfirmChoice, LayersMessage, LensMessage, PointerButton, PointerEvent, Rail, StudioMessage,
};
use crate::spacemouse::ButtonAction;

/// No time at all: a frame lays the one pass every frame lays.
const NO_TIME: Option<Duration> = Some(Duration::ZERO);

/// The plain curve of most brushes, and flat middles as wide as they go.
const FLATS: [f32; 4] = [0.0, 0.6, 0.8, 0.95];

fn flat_to(plateau: f32) -> Profile {
    Profile { shape: Shape::Smooth, plateau }
}

/// Frames until nothing is owed, and the most passes one of them laid.
fn frames_until_laid(app: &mut Hani) -> u32 {
    let mut most = 0;
    for _ in 0..500 {
        if !app.rows_owed() {
            return most;
        }
        update(app, Message::Frame);
        most = most.max(app.phases.last().stamps);
    }
    panic!("what a drag owes was never laid");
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
/// pass; with every width of flat middle, over a mask and free, and with a
/// brush of four voxels.
///
/// The same within a quarter of a voxel: what is left to differ is the end of
/// the way, where a step that much longer than the one laid is not taken
/// (`MOVE_SETTLE_VOXELS`).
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
                    assert!(most <= 1, "a frame with time for one pass laid {most}");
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

/// How far [`owing`] drags, in millimetres: four locks of its brush, each of
/// twice the radius.
const FOUR_LOCKS: f32 = 15.0;

/// The widest flat middle over a mask, a brush of four voxels dragged far past
/// its own size in one event and a frame on: one pass laid and more owed, the
/// button down or let go. With the fields not begun and laid whole.
fn owing(let_go: bool) -> (Hani, u64, u64) {
    let drag = |app: &mut Hani| {
        let to = [CENTRE[0] + pixels(app, FOUR_LOCKS), CENTRE[1]];
        update(app, moved(CENTRE));
        update(app, pressed(CENTRE));
        update(app, Message::Frame);
        update(app, moved(to));
        update(app, Message::Frame);
    };
    let mut app = pulled(flat_to(0.95), 2.0, true);
    let fresh = digest(&app);
    drag(&mut app);
    update(&mut app, released());
    let whole = digest(&app);
    assert_ne!(whole, fresh, "the fixture's drag moved nothing");
    update(&mut app, Message::Undo);
    assert_eq!(digest(&app), fresh);

    app.studio.rows.budget = NO_TIME;
    drag(&mut app);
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
fn a_drag_let_go_is_finished_a_pass_a_frame() {
    let (mut app, fresh, whole) = owing(true);
    let entries = app.history.stats().undo_entries;
    assert!(app.drag.is_none() && app.doc.active_volume().is_recording(), "the stroke is over");
    update(&mut app, Message::Frame);
    assert_eq!(app.phases.last().stamps, 1, "a frame of no time laid nothing, or twice");
    let mut left = Vec::new();
    app.doc.take_dirty(&mut left);
    assert!(left.is_empty(), "a pass was laid and not drawn");
    frames_until_laid(&mut app);
    assert_eq!(app.history.stats().undo_entries, entries + 1);
    assert!(!app.doc.active_volume().is_recording(), "the stroke was not ended");
    assert_eq!(digest(&app), whole, "the drag is not the one laid at once");
    update(&mut app, Message::Undo);
    assert_eq!(digest(&app), fresh, "the drag was not one undo entry");
}

/// What ends a drag early finds the whole of it: another tool, a number set,
/// a layer, a press, a save and the window closed. Let go or not.
#[test]
fn what_ends_a_drag_early_finds_the_whole_of_it() {
    for let_go in [false, true] {
        for (what, message) in [
            ("another tool", Message::RailChosen(Rail::Brush)),
            ("a flat middle set", Message::Studio(StudioMessage::PlateauChanged(0.1))),
            ("a layer", Message::Layers(LayersMessage::Added)),
            ("a new sculpt", Message::NewSculpt),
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
        let mut app = pulled(flat_to(0.95), 2.0, true);
        app.studio.rows.budget = budget;
        let far = pixels(&app, FOUR_LOCKS);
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
        ends.push(app.move_stroke.holds().expect("the button is down"));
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

/// How the brush is copied in [`quick`].
#[derive(Debug, Clone, Copy, PartialEq)]
enum Copied {
    Once,
    /// Eight times round the axis the ball stands on, so that they are side by
    /// side and not one over another.
    Eight,
    /// In all three mirrors.
    Mirrored,
}

/// The slowest brush there is, 40 voxels at the widest flat middle over a
/// mask, dragged 9 mm in three events, or to and fro over more than twice that
/// in nine, with a frame after each that has time for one pass. With where the
/// pointer ends.
///
/// The quick drag was 90 locks of half a voxel each, and eight copies held a
/// press for 0.5 to 1.2 s; the scribble was 250 (the reviews of pull request
/// 848).
fn quick(copied: Copied, scribble: bool) -> (Hani, [f32; 2]) {
    let mut app = pulled(flat_to(0.95), 8.0, true);
    resampled_to(&mut app, 0.2);
    match copied {
        Copied::Once => {}
        Copied::Eight => {
            update(&mut app, Message::Radial(RadialMessage::Copies(8.0)));
            update(&mut app, Message::Radial(RadialMessage::Axis(MirrorAxis::Y)));
        }
        Copied::Mirrored => {
            for axis in [MirrorAxis::X, MirrorAxis::Y, MirrorAxis::Z] {
                if !app.symmetry_settings().axis(axis) {
                    update(&mut app, Message::SymmetryAxisToggled(axis));
                }
            }
        }
    }
    app.studio.rows.budget = NO_TIME;
    let from = [CENTRE[0] - pixels(&app, 4.5), CENTRE[1]];
    let far = pixels(&app, 3.0);
    let places: Vec<[f32; 2]> = if scribble {
        (0..8)
            .map(|event| from[0] + if event % 2 == 0 { far } else { -far })
            .chain([from[0] + 0.5 * far])
            .map(|across| [across, CENTRE[1]])
            .collect()
    } else {
        line(from, [CENTRE[0] + pixels(&app, 4.5), CENTRE[1]], 3)[1..].to_vec()
    };
    update(&mut app, moved(from));
    update(&mut app, pressed(from));
    update(&mut app, Message::Frame);
    for &at in &places {
        update(&mut app, moved(at));
        update(&mut app, Message::Frame);
    }
    (app, *places.last().expect("a place"))
}

/// However far the hand went in a frame, the frame after has all of it: a
/// drag is a pass an event, over a mask and in every copy of the brush too,
/// but for the one event in many in which a lock is used up. So whatever
/// cannot wait for a drag waits for a pass at the most.
#[test]
fn a_quick_drag_over_a_mask_is_behind_the_hand_by_a_pass_at_the_most() {
    for (copied, scribble) in [
        (Copied::Once, false),
        (Copied::Once, true),
        (Copied::Eight, false),
        (Copied::Mirrored, false),
    ] {
        let what = format!("{copied:?}, a scribble {scribble}");
        let (mut app, last) = quick(copied, scribble);
        // One of these frames laid none, or the next will: they are counted by
        // the frame after.
        let mut passes = 0;
        while app.rows_owed() {
            update(&mut app, Message::Frame);
            passes += 1;
            assert!(passes <= 1, "{what}: the model goes on moving after the hand");
        }
        let holds = app.move_stroke.holds().expect("the button is down");
        let wants = app.view_plane_point(Vec2::from(last), holds);
        // What is too short to lay: a quarter of a voxel.
        let short = holds.distance(wants);
        assert!(short <= 0.25 * 0.2 + 1.0e-3, "{what}: ends {short} mm from the pointer");
    }
}

/// What only moves the view has none of a drag laid for it, and the rest,
/// laid over the frames after, is the same to the bit as with the view left
/// alone: the wheel with the button down or up, and once it is up the view
/// turned and panned, by a button and by the cube, and its lens.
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
        let (mut app, fresh, whole) = owing(let_go);
        let (had, saw) = (digest(&app), app.camera);
        deed(&mut app);
        // The cube's click flies there over the frames.
        assert!(app.camera != saw || app.flight.is_some(), "{what}: the view did not move");
        assert!(app.rows_owed(), "{what}: the rest was laid for it");
        assert_eq!(digest(&app), had, "{what}: some of it was laid for it");
        frames_until_laid(&mut app);
        assert_eq!(digest(&app), whole, "{what}: the drag is another for it");
        if !let_go {
            update(&mut app, released());
        }
        assert!(!app.move_stroke.is_active(), "{what}: the stroke is not ended");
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
    assert!(app.move_stroke.is_active(), "the fixture owes nothing");
    assert_ne!(app.hover, app.move_stroke.holds(), "the ring is at the material");
}

/// An undo takes a drag back whole, with some of it owed, and redo gives all
/// of it. By the key and by a button of the SpaceMouse, let go or not; and of
/// a drag of which nothing had been laid yet the undo takes back that one, and
/// not the stroke before it.
#[test]
fn an_undo_takes_back_the_whole_of_a_drag_that_is_owed() {
    for by_puck in [false, true] {
        let undo = |app: &mut Hani| {
            if by_puck {
                press_the_puck(app, ButtonAction::Undo);
            } else {
                update(app, Message::Undo);
            }
        };
        for let_go in [false, true] {
            let case = format!("let go {let_go}, by the puck {by_puck}");
            let (mut app, fresh, whole) = owing(let_go);
            undo(&mut app);
            assert!(!app.rows_owed(), "{case}: some of it is owed");
            assert_eq!(digest(&app), fresh, "{case}: not the document before the drag");
            update(&mut app, Message::Redo);
            assert_eq!(digest(&app), whole, "{case}: redo is not the drag");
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

/// A sculpt saved with some of a drag owed holds the drag to where the pointer was,
/// and the crash net waits until none are.
#[test]
fn a_save_and_the_crash_net_have_the_drag_whole() {
    let folder = Scratch::new("drag-owed-saved");
    let path = folder.join("dragged.hani");
    let save_to = |app: &mut Hani, path: &std::path::Path| {
        update(app, Message::SaveChosen(Some(path.to_path_buf())));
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
        update(&mut app, Message::OpenRecent(path.to_path_buf()));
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

/// A document that goes takes what a drag owes with it: a new sculpt, said yes
/// to with the button still down.
#[test]
fn a_new_sculpt_has_nothing_of_a_drag_owed() {
    for let_go in [false, true] {
        let (mut app, ..) = owing(let_go);
        app.reset_sculpt_to(8.0);
        assert!(!app.rows_owed(), "let go {let_go}: the new document owes the old one's drag");

        let (mut app, ..) = owing(let_go);
        update(&mut app, Message::NewSculpt);
        if app.confirm.is_some() {
            update(&mut app, Message::ConfirmAnswered(ConfirmChoice::Discard));
        }
        assert!(!app.rows_owed() && !app.move_stroke.is_active(), "let go {let_go}");
        let fresh = digest(&app);
        for _ in 0..3 {
            update(&mut app, Message::Frame);
        }
        assert_eq!(digest(&app), fresh, "let go {let_go}: the old drag is on the new document");
    }
}
