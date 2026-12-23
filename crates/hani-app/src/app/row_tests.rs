// SPDX-License-Identifier: AGPL-3.0-only

//! A row of stamps through the application, as a hand lays one: that each
//! stamp is on the screen in the frame it is laid in, that what a frame has
//! no time for is laid in the frames after it and none of it dropped, and
//! that the row is the row it was before any of that (issue 279). See
//! `app/rows.rs`.

use glam::IVec3;
use hani_core::MirrorAxis;
use hani_core::brush::alpha::BuiltIn;
use iced::Vector;

use super::Hani;
use crate::message::{Message, PointerButton, PointerEvent, StudioMessage};

pub(super) const SIZE: Vector = Vector { x: 800.0, y: 600.0 };
pub(super) const CENTRE: [f32; 2] = [400.0, 300.0];

pub(super) fn update(app: &mut Hani, message: Message) {
    drop(app.update(message));
}

pub(super) fn set(app: &mut Hani, message: StudioMessage) {
    update(app, Message::Studio(message));
}

pub(super) fn app() -> Hani {
    Hani::with_tablet(crate::tablet::Tablet::inert())
}

/// A stamp in hand, laid along the stroke: a brush of `radius` millimetres
/// every `along` widths.
pub(super) fn row_brush(app: &mut Hani, radius: f32, along: f32) {
    set(app, StudioMessage::StampToggled(true));
    set(app, StudioMessage::StampAlongChanged(along));
    update(app, Message::BrushRadiusChanged(radius));
}

pub(super) fn moved(to: [f32; 2]) -> Message {
    Message::Pointer(PointerEvent::Moved { position: Vector::new(to[0], to[1]), size: SIZE })
}

pub(super) fn pressed(at: [f32; 2]) -> Message {
    Message::Pointer(PointerEvent::Pressed {
        button: PointerButton::Left,
        position: Vector::new(at[0], at[1]),
        size: SIZE,
    })
}

pub(super) fn released() -> Message {
    Message::Pointer(PointerEvent::Released { button: PointerButton::Left })
}

/// A drag through `points` as the window gives one, [`held`], and then its
/// release, and frames until nothing is left to do.
pub(super) fn drag(app: &mut Hani, points: &[[f32; 2]], per_frame: usize) {
    held(app, points, per_frame);
    update(app, released());
    for _ in 0..4 {
        update(app, Message::Frame);
    }
}

/// The press and the moves of a drag through `points`, its button left
/// down: the press at the first, then the moves, `per_frame` of them
/// between two frames.
pub(super) fn held(app: &mut Hani, points: &[[f32; 2]], per_frame: usize) {
    let (first, rest) = points.split_first().expect("a press");
    update(app, moved(*first));
    update(app, Message::Frame);
    update(app, pressed(*first));
    update(app, Message::Frame);
    for moves in rest.chunks(per_frame.max(1)) {
        for to in moves {
            update(app, moved(*to));
        }
        update(app, Message::Frame);
    }
}

/// `count` points in a straight line from `from` to `to`, the first a step
/// on from `from` and the last at `to`, after `from` itself.
pub(super) fn line(from: [f32; 2], to: [f32; 2], count: usize) -> Vec<[f32; 2]> {
    std::iter::once(from)
        .chain((1..=count).map(|step| {
            let along = step as f32 / count as f32;
            [from[0] + (to[0] - from[0]) * along, from[1] + (to[1] - from[1]) * along]
        }))
        .collect()
}

/// A ring of points about the middle of the viewport, over the ball.
pub(super) fn ring(points: usize, radius: f32) -> Vec<[f32; 2]> {
    (0..=points)
        .map(|index| {
            let turn = index as f32 / points as f32 * std::f32::consts::TAU;
            [CENTRE[0] + radius * turn.cos(), CENTRE[1] + radius * turn.sin()]
        })
        .collect()
}

/// Every bit of the active body's field in one number: each brick it
/// stores, in order, and each voxel of it. FNV-1a, 64 bits.
pub(super) fn digest(app: &Hani) -> u64 {
    let volume = app.doc.active_volume();
    let mut coords: Vec<_> = volume.brick_coords().collect();
    coords.sort_by_key(|coord| (coord.0.z, coord.0.y, coord.0.x));
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    let mut take = |word: u32| {
        for byte in word.to_le_bytes() {
            hash = (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3);
        }
    };
    for coord in coords {
        for part in coord.0.to_array() {
            take(part as u32);
        }
        let origin = coord.origin();
        for z in 0..32 {
            for y in 0..32 {
                for x in 0..32 {
                    take(volume.sample_voxel(origin + IVec3::new(x, y, z)).to_bits());
                }
            }
        }
    }
    hash
}

/// The rows and the single stamps whose fields are held to what the
/// commit before this work laid: a name, how the application is set up,
/// the drag, and how many moves come between two frames.
#[allow(clippy::type_complexity)]
pub(super) fn fixtures() -> Vec<(&'static str, Box<dyn Fn(&mut Hani)>, Vec<[f32; 2]>, usize)> {
    let across = |pixels: f32, moves: usize| line(CENTRE, [CENTRE[0] + pixels, CENTRE[1]], moves);
    vec![
        ("a row across", Box::new(|app| row_brush(app, 1.0, 1.5)), across(150.0, 5), 1),
        (
            "a row up the view",
            Box::new(|app| row_brush(app, 1.0, 1.5)),
            line(CENTRE, [CENTRE[0], CENTRE[1] - 150.0], 5),
            1,
        ),
        ("a larger brush", Box::new(|app| row_brush(app, 2.5, 1.5)), across(200.0, 8), 2),
        (
            "engraved",
            Box::new(|app| {
                row_brush(app, 1.0, 1.5);
                app.control = true;
            }),
            across(150.0, 5),
            1,
        ),
        (
            "scales, close together",
            Box::new(|app| {
                row_brush(app, 2.0, 0.5);
                set(app, StudioMessage::StampChosen(BuiltIn::Scale));
            }),
            across(200.0, 20),
            4,
        ),
        (
            "mirrored, across the plane",
            Box::new(|app| {
                row_brush(app, 1.5, 1.0);
                update(app, Message::SymmetryAxisToggled(MirrorAxis::X));
            }),
            line([CENTRE[0] - 90.0, CENTRE[1] + 20.0], [CENTRE[0] + 90.0, CENTRE[1] - 30.0], 12),
            3,
        ),
        (
            "at half the voxel",
            Box::new(|app| {
                update(app, Message::Resample(super::VOXEL_SIZE_MM / 2.0));
                row_brush(app, 1.0, 1.5);
            }),
            across(150.0, 5),
            1,
        ),
        (
            "the whole drag in one move",
            Box::new(|app| row_brush(app, 1.0, 1.5)),
            across(220.0, 1),
            1,
        ),
        (
            "a ring, eight moves a frame",
            Box::new(|app| row_brush(app, 1.0, 1.0)),
            ring(96, 100.0),
            8,
        ),
        (
            "a brush past the largest",
            Box::new(|app| {
                row_brush(app, 19.0, 0.5);
                set(app, StudioMessage::StampHeightChanged(0.35));
            }),
            across(250.0, 10),
            2,
        ),
        (
            "on a lead",
            Box::new(|app| {
                row_brush(app, 1.0, 1.5);
                set(app, StudioMessage::LazyChanged(40.0));
            }),
            across(200.0, 10),
            2,
        ),
        (
            "tall",
            Box::new(|app| {
                row_brush(app, 2.0, 1.5);
                set(app, StudioMessage::StampHeightChanged(1.0));
            }),
            across(200.0, 8),
            2,
        ),
        (
            "one stamp, dragged out and back",
            Box::new(|app| set(app, StudioMessage::StampToggled(true))),
            [0.0, 10.0, 30.0, 70.0, 45.0, 20.0]
                .iter()
                .map(|pixels| [CENTRE[0] + pixels, CENTRE[1] + pixels * 0.25])
                .collect(),
            1,
        ),
        (
            "one stamp, mirrored, dragged out and back",
            Box::new(|app| {
                set(app, StudioMessage::StampToggled(true));
                update(app, Message::SymmetryAxisToggled(MirrorAxis::X));
            }),
            [0.0, 10.0, 30.0, 70.0, 45.0, 20.0]
                .iter()
                .map(|pixels| [CENTRE[0] + 6.0 + pixels, CENTRE[1] - pixels * 0.5])
                .collect(),
            1,
        ),
    ]
}

/// What each fixture's field comes to, for setting against the commit
/// before: printed, not asserted, since the numbers are of this machine's
/// arithmetic library and a test that held them would hold every machine
/// to it. Run at both commits and compared by eye, or by `diff`.
///
/// ```text
/// cargo test -p hani-app -- --ignored --nocapture what_the_rows_come_to
/// ```
#[test]
#[ignore = "a comparison between two commits, not a test"]
fn what_the_rows_come_to() {
    for (name, configure, points, per_frame) in fixtures() {
        let mut app = app();
        configure(&mut app);
        let fresh = digest(&app);
        drag(&mut app, &points, per_frame);
        let laid = digest(&app);
        assert_ne!(fresh, laid, "{name}: the drag laid nothing");
        println!("{laid:016x}  {} undo  {name}", app.history_stats.undo_entries);
    }
}

/// Each stamp of a row is on the screen in the frame it is laid in,
/// however many moves of the pointer came between two frames: after a
/// frame, nothing a stamp changed is left to mesh.
///
/// What the maintainer saw (issue 279): "nothing is shown for several
/// seconds". A move that laid a stamp asked for the remesh, and of the
/// moves handled together only the last may mesh; so a stamp laid by any
/// other waited, changed and not drawn, for a later one laid by the last
/// move of a frame. At one move a frame every move is the last, which is
/// what every test of a row drove, and why none of them found it.
#[test]
fn every_stamp_of_a_row_is_meshed_in_the_frame_it_is_laid_in() {
    for per_frame in [1, 3, 8, 24] {
        let mut app = app();
        row_brush(&mut app, 1.0, 1.0);
        let points = ring(96, 100.0);
        let (first, rest) = points.split_first().expect("a press");
        update(&mut app, moved(*first));
        update(&mut app, Message::Frame);
        update(&mut app, pressed(*first));
        update(&mut app, Message::Frame);
        let mut unmeshed = Vec::new();
        let (mut frames, mut left) = (0, 0);
        for moves in rest.chunks(per_frame) {
            for to in moves {
                update(&mut app, moved(*to));
            }
            update(&mut app, Message::Frame);
            // What the frame left changed and not meshed. Taking it is the
            // only way to ask, and takes nothing from a frame that meshed
            // what it laid.
            app.doc.take_dirty(&mut unmeshed);
            frames += 1;
            left += usize::from(!unmeshed.is_empty());
        }
        update(&mut app, released());
        for _ in 0..4 {
            update(&mut app, Message::Frame);
        }
        assert_eq!(app.history_stats.undo_entries, 1, "{per_frame} moves a frame laid no row");
        assert_eq!(
            left, 0,
            "{per_frame} moves a frame: {left} frames of {frames} left a stamp laid and not \
             meshed"
        );
    }
}
