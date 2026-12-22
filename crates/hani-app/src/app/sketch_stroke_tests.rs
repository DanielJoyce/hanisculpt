// SPDX-License-Identifier: AGPL-3.0-only

//! A brush laid along a sketch (issue 390, stage K5 of `docs/SKETCH.md`),
//! driven by the application's messages and pointer events, looking
//! straight down -Z at the ball of a new document.
//!
//! * A sketched stroke is, bit for bit, the stroke a pointer makes pressed
//!   at the line's first pixel, moved through the same pixels and let go,
//!   with the lazy lead off and full pressure: the field, the paint and the
//!   mask. With a sculpt brush, Smooth by Shift, Ctrl's inverse, the paint
//!   brush, the mirror, a masked patch and a row of stamps; for a Line drawn
//!   and released, and for lines up in Edit.
//! * One undo entry, for a line that leaves the model and comes back and
//!   for a closed loop, which ends where it began.
//! * The pointer as it was after: the lead, the pressure, the lean, the
//!   recorder, and the next drawn stroke what it would have been.
//! * The state machine: the brush changed while a line is up, the strip back
//!   to Drawn, the workspace, a new document, undo, the navigation cube.
//! * The strip where the user reaches it, in Sculpt and in Paint, greyed for
//!   the brushes that lay no run of stamps; Edit kept.
//! * The pixels a line is walked through, for any line.

use super::part_tool::CutDrag;
use super::sketch_cut_tests::v;
use super::sketch_stroke::{STEP_PX, stroke_pixels};
use super::test_support::{app, update};
use super::*;
use crate::message::{PaintTouch, SketchMessage, StudioMessage, Workspace};
use crate::sketch::Shape;
use glam::IVec3;
use hani_core::MirrorAxis;
use iced::Vector;
use iced::keyboard::key::Named;
use proptest::prelude::*;

const SIZE: Vector = super::test_support::SIZE;

fn vector(at: Vec2) -> Vector {
    Vector::new(at.x, at.y)
}

pub(super) fn pressed(app: &mut Hani, at: Vec2) {
    update(
        app,
        Message::Pointer(PointerEvent::Pressed {
            button: PointerButton::Left,
            position: vector(at),
            size: SIZE,
        }),
    );
}

pub(super) fn moved(app: &mut Hani, at: Vec2) {
    update(app, Message::Pointer(PointerEvent::Moved { position: vector(at), size: SIZE }));
}

pub(super) fn released(app: &mut Hani) {
    update(app, Message::Pointer(PointerEvent::Released { button: PointerButton::Left }));
}

/// A click where the pointer is, as the window gives one.
pub(super) fn clicked(app: &mut Hani, at: Vec2) {
    moved(app, at);
    pressed(app, at);
    released(app);
}

fn modifiers(app: &mut Hani, shift: bool, control: bool) {
    update(app, Message::Pointer(PointerEvent::Modifiers { shift, control, alt: false }));
}

pub(super) fn key(app: &mut Hani, named: Named) {
    update(
        app,
        Message::KeyPressed {
            key: iced::keyboard::Key::Named(named),
            modifiers: iced::keyboard::Modifiers::empty(),
        },
    );
}

/// A new document in `workspace`, its brush in hand, looking straight down
/// -Z at the ball.
pub(super) fn brushing(workspace: Workspace) -> Hani {
    let mut app = app();
    app.camera.yaw = 0.0;
    app.camera.pitch = 0.0;
    app.publish_camera();
    if workspace != Workspace::Sculpt {
        update(&mut app, Message::WorkspaceChosen(workspace));
    }
    assert_eq!(app.tool, Tool::Sculpt, "no brush in hand in {workspace:?}");
    app
}

/// As [`brushing`], with `shape` chosen on the Stroke strip.
fn stroking(workspace: Workspace, shape: Shape) -> Hani {
    let mut app = brushing(workspace);
    update(&mut app, Message::Sketch(SketchMessage::StrokeShape(Some(shape))));
    assert_eq!(app.sketch.stroke_shape, Some(shape), "the shape was not chosen");
    assert!(app.stroke_sketches(), "the shape was chosen and a press would not sketch");
    app
}

/// The ball's middle on the screen and its radius there, in pixels.
pub(super) fn ball(app: &Hani) -> (Vec2, f32) {
    let size = Vec2::new(SIZE.x, SIZE.y);
    let middle = super::measure::to_pixels(&app.camera, Vec3::ZERO, size).expect("off the view");
    let edge = super::measure::to_pixels(&app.camera, Vec3::X * MODEL_RADIUS_MM, size)
        .expect("off the view");
    (middle, middle.distance(edge))
}

/// A line across the ball, inside its edge at both ends, a little aslant
/// so that it lies on no row of pixels.
fn across(app: &Hani) -> (Vec2, Vec2) {
    let (middle, radius) = ball(app);
    (middle + v(-0.7 * radius, -0.1 * radius), middle + v(0.7 * radius, 0.15 * radius))
}

/// A pointer pressed at `pixels[0]`, moved through the rest and let go, as
/// the window gives them, with nothing between: the drawn stroke a
/// sketched one is to be the same as.
fn drawn_along(app: &mut Hani, pixels: &[Vec2]) {
    pressed(app, pixels[0]);
    for at in &pixels[1..] {
        moved(app, *at);
    }
    released(app);
    app.finish_owed_rows();
    app.finish_waiting_stamps();
}

/// What a stroke can change, in order, over every brick of the body: a
/// digest of every distance, every byte of the paint and every byte of the
/// mask.
#[derive(Debug, PartialEq)]
struct Bytes {
    field: u64,
    paint: Vec<u8>,
    mask: Vec<u8>,
}

fn bytes_of(app: &Hani) -> Bytes {
    let volume = app.doc.active_volume();
    let mut coords: Vec<hani_core::BrickCoord> = volume.brick_coords().collect();
    coords.sort_by_key(|coord| (coord.0.z, coord.0.y, coord.0.x));
    let dim = hani_core::BRICK_DIM as i32;
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    let (mut paint, mut mask) = (Vec::new(), Vec::new());
    for coord in coords {
        let origin = coord.origin();
        for z in 0..dim {
            for y in 0..dim {
                for x in 0..dim {
                    let cell = origin + IVec3::new(x, y, z);
                    for byte in volume.sample_voxel(cell).to_bits().to_le_bytes() {
                        hash = (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
                    }
                    paint.extend_from_slice(&volume.paint().at(cell));
                    mask.push(volume.mask().at(cell));
                }
            }
        }
    }
    Bytes { field: hash, paint, mask }
}

/// The left half of the ball protected, in both copies alike.
fn mask_the_left(app: &mut Hani) {
    let volume = app.doc.active_volume_mut();
    let (low, high) = volume.world_bounds().expect("a body");
    let (lo, hi) = volume.voxel_bounds(low, high);
    volume.edit_mask(lo, hi, |_, at, _| if at.x < 0.0 { hani_core::PROTECTED } else { 0 });
}

/// What is set up before a stroke, in both copies alike.
#[derive(Clone, Copy, Debug)]
enum Setup {
    Brush,
    Shift,
    Control,
    Paint,
    Mirror,
    Masked,
    Row,
}

const SETUPS: [Setup; 7] = [
    Setup::Brush,
    Setup::Shift,
    Setup::Control,
    Setup::Paint,
    Setup::Mirror,
    Setup::Masked,
    Setup::Row,
];

/// A new document set up for `setup`, with `shape` on the strip or Drawn.
fn set_up(setup: Setup, shape: Option<Shape>) -> Hani {
    let workspace =
        if matches!(setup, Setup::Paint) { Workspace::Paint } else { Workspace::Sculpt };
    let mut app = brushing(workspace);
    match setup {
        Setup::Brush | Setup::Paint => {}
        Setup::Shift => {
            // Something to smooth: a drawn stroke across the ball first.
            let (from, to) = across(&app);
            drawn_along(&mut app, &stroke_pixels(&[from, to], false));
            modifiers(&mut app, true, false);
        }
        Setup::Control => modifiers(&mut app, false, true),
        Setup::Mirror => update(&mut app, Message::SymmetryAxisToggled(MirrorAxis::X)),
        Setup::Masked => mask_the_left(&mut app),
        Setup::Row => {
            update(&mut app, Message::Studio(StudioMessage::StampToggled(true)));
            update(&mut app, Message::Studio(StudioMessage::StampAlongChanged(1.0)));
            assert!(app.stamping() && app.stroke_live(), "a row of stamps is not live");
        }
    }
    if let Some(shape) = shape {
        update(&mut app, Message::Sketch(SketchMessage::StrokeShape(Some(shape))));
        assert!(app.stroke_sketches(), "{setup:?}: a press would not sketch");
    }
    app
}

/// What the stroke changed, and how it is judged changed, for `setup`.
fn changed(setup: Setup, before: &Bytes, after: &Bytes) -> bool {
    match setup {
        Setup::Paint => before.paint != after.paint,
        _ => before.field != after.field,
    }
}

// --- bit for bit ------------------------------------------------------------

/// **A Line drawn and released is laid as the pointer lays it**: for every
/// setup, a Line across the ball, Edit off, is the drawn stroke through
/// the same pixels, field, paint and mask, bit for bit. The lazy lead is
/// set on the sketched copy, and is off while the line is laid.
#[test]
fn a_sketched_line_is_bit_for_bit_the_drawn_stroke() {
    for setup in SETUPS {
        let mut sketched = set_up(setup, Some(Shape::Line));
        sketched.studio.lazy_px = 30.0;
        let before = bytes_of(&sketched);
        let (from, to) = across(&sketched);
        let entries = sketched.history.stats().undo_entries;
        pressed(&mut sketched, from);
        moved(&mut sketched, to);
        assert_eq!(bytes_of(&sketched), before, "{setup:?}: the line laid before its release");
        released(&mut sketched);
        assert!(!sketched.sketch.sketcher.is_up(), "{setup:?}: the line stayed up");
        let after = bytes_of(&sketched);
        assert!(
            changed(setup, &before, &after),
            "{setup:?}: nothing was laid: {}",
            sketched.status
        );
        assert_eq!(sketched.history.stats().undo_entries, entries + 1, "{setup:?}: one undo");

        let mut drawn = set_up(setup, None);
        drawn_along(&mut drawn, &stroke_pixels(&[from, to], false));
        let reference = bytes_of(&drawn);
        assert!(reference.field == after.field, "{setup:?}: the field is not the drawn stroke's");
        assert!(reference.paint == after.paint, "{setup:?}: the paint is not the drawn stroke's");
        assert!(reference.mask == after.mask, "{setup:?}: the mask is not the drawn stroke's");
    }
}

/// The sketch up in Edit, as it would be applied.
fn the_sketch_up(app: &Hani) -> crate::sketch::Sketch {
    assert!(app.sketch.sketcher.editing(), "no line is up in Edit: {}", app.status);
    app.sketch.sketcher.picture().expect("nothing is drawn").sketch
}

/// The points of a polyline that goes from inside the ball out past its
/// right edge and back in below.
fn out_and_back(app: &Hani) -> [Vec2; 4] {
    let (middle, radius) = ball(app);
    [
        middle + v(-0.5 * radius, -0.2 * radius),
        middle + v(1.4 * radius, -0.2 * radius),
        middle + v(1.4 * radius, 0.2 * radius),
        middle + v(-0.5 * radius, 0.25 * radius),
    ]
}

/// The points of a triangle inside the ball.
fn triangle(app: &Hani) -> [Vec2; 3] {
    let (middle, radius) = ball(app);
    [
        middle + v(-0.5 * radius, 0.3 * radius),
        middle + v(0.0, -0.5 * radius),
        middle + v(0.5 * radius, 0.3 * radius),
    ]
}

/// **A line up in Edit is laid on Enter as the pointer lays it**: a
/// Polyline out off the model and back, a closed Polyline and a closed
/// Curve, each one undo entry, against a drawn stroke through the pixels of
/// the line that was up. Off the model nothing is stamped and the stroke
/// goes on when the line comes back: both sides of the excursion are
/// carved, and one undo puts the whole of it back.
#[test]
fn a_line_up_in_edit_is_laid_on_enter_as_one_drawn_stroke() {
    let cases: [(&str, Shape, bool); 3] = [
        ("out and back", Shape::Polyline, false),
        ("closed polyline", Shape::Polyline, true),
        ("closed curve", Shape::Curve, true),
    ];
    for (case, shape, closed) in cases {
        let mut sketched = stroking(Workspace::Sculpt, shape);
        update(&mut sketched, Message::Sketch(SketchMessage::StrokeEdit(true)));
        let points: Vec<Vec2> = if closed {
            let corners = triangle(&sketched);
            corners.iter().copied().chain(std::iter::once(corners[0])).collect()
        } else {
            out_and_back(&sketched).to_vec()
        };
        let untouched = bytes_of(&sketched);
        for at in &points {
            clicked(&mut sketched, *at);
        }
        if !closed {
            key(&mut sketched, Named::Enter);
        }
        let sketch = the_sketch_up(&sketched);
        assert_eq!(sketch.closed, closed, "{case}: closed is {}", sketch.closed);
        assert_eq!(bytes_of(&sketched), untouched, "{case}: Edit laid at once");
        let pixels = stroke_pixels(&sketch.line(), sketch.closed);
        if closed {
            assert_eq!(
                pixels.first(),
                pixels.last(),
                "{case}: the loop does not end where it began"
            );
        } else {
            let (middle, radius) = ball(&sketched);
            assert!(
                pixels.iter().any(|at| at.distance(middle) > radius * 1.2),
                "{case}: the line never leaves the model"
            );
            assert!(
                sketched.surface_under(points[1]).is_none(),
                "{case}: the turn is on the model"
            );
        }
        let entries = sketched.history.stats().undo_entries;
        key(&mut sketched, Named::Enter);
        assert!(!sketched.sketch.sketcher.is_up(), "{case}: Enter left the line up");
        let after = bytes_of(&sketched);
        assert_ne!(after.field, untouched.field, "{case}: nothing was laid: {}", sketched.status);
        assert_eq!(sketched.history.stats().undo_entries, entries + 1, "{case}: one undo entry");

        let mut drawn = brushing(Workspace::Sculpt);
        drawn_along(&mut drawn, &pixels);
        assert!(bytes_of(&drawn) == after, "{case}: not the drawn stroke's bytes");

        if !closed {
            // Carved on the way out and on the way back.
            let (middle, radius) = ball(&sketched);
            let volume = sketched.doc.active_volume();
            let depth_at = |pixel: Vec2| {
                let hit = sketched.surface_under(pixel).expect("off the model");
                hit.length()
            };
            let out = depth_at(middle + v(0.2 * radius, -0.2 * radius));
            let back = depth_at(middle + v(0.2 * radius, 0.225 * radius));
            let between = depth_at(middle + v(0.2 * radius, 0.0));
            assert!(
                (out - between).abs() > 0.05 && (back - between).abs() > 0.05,
                "{case}: the surface is {out} out, {back} back and {between} between ({:?})",
                volume.brick_count()
            );
        }
        update(&mut sketched, Message::Undo);
        assert!(bytes_of(&sketched) == untouched, "{case}: one undo did not put it all back");
    }
}

/// **A sketched stroke is finished in its own message**, and not over the
/// frames after it: with a row of stamps given no time a frame, which
/// leaves all but one step of each frame owed, and with a sponge whose
/// stamps wait for the shape read in the background, nothing is owed once
/// the line is let go, and what is laid is the drawn stroke laid whole.
/// Neither decides anything by the clock: a frame of no time is out of
/// time after its first step, and the shape is read on this thread when
/// it is finished.
#[test]
fn a_sketched_stroke_is_finished_in_its_own_message() {
    use hani_core::paint::ball::set_relief_in_background;
    for touch in [None, Some(PaintTouch::Sponge)] {
        let setup = if touch.is_some() { Setup::Paint } else { Setup::Row };
        let whole = |app: &mut Hani| {
            if let Some(touch) = touch {
                update(app, Message::PaintTouchChosen(touch));
            }
        };
        let mut sketched = set_up(setup, Some(Shape::Line));
        whole(&mut sketched);
        let mut drawn = set_up(setup, None);
        whole(&mut drawn);
        let (from, to) = across(&sketched);

        sketched.studio.rows.budget = Some(std::time::Duration::ZERO);
        set_relief_in_background(touch.is_some());
        pressed(&mut sketched, from);
        moved(&mut sketched, to);
        released(&mut sketched);
        set_relief_in_background(false);
        assert!(!sketched.rows_owed(), "{setup:?}: a row is owed after the line was let go");
        assert!(sketched.painting.waiting.is_empty(), "{setup:?}: stamps wait after the line");
        assert!(sketched.drag.is_none(), "{setup:?}: a drag is held");

        drawn_along(&mut drawn, &stroke_pixels(&[from, to], false));
        let laid = bytes_of(&sketched);
        assert!(changed(setup, &bytes_of(&set_up(setup, None)), &laid), "{setup:?}: nothing laid");
        assert!(laid == bytes_of(&drawn), "{setup:?}: not the drawn stroke laid whole");
    }
}

// --- the pointer after --------------------------------------------------------

/// **After a sketched stroke the pointer is as it was**: the lead, the
/// pressure and the lean as they were set, no drag held, the ring where the
/// pointer is, the stroke's recorder closed; and a stroke drawn next lays
/// what it lays after the same stroke drawn, as an undo entry of its own.
#[test]
fn after_a_sketched_stroke_the_pointer_is_as_it_was() {
    let mut sketched = stroking(Workspace::Sculpt, Shape::Line);
    sketched.studio.lazy_px = 30.0;
    sketched.pressure_enabled = true;
    sketched.tilt_enabled = true;
    // A pen held light and leant over, which the line has none of.
    let pen = crate::tablet::PenState {
        in_proximity: true,
        pressure: 0.3,
        eraser: false,
        tilt: v(0.5, 0.45),
    };
    // Fed as the compositor feeds it, which never times out by the clock.
    sketched.tablet.feed(pen);
    let (from, to) = across(&sketched);
    pressed(&mut sketched, from);
    moved(&mut sketched, to);
    released(&mut sketched);
    let laid = bytes_of(&sketched);
    assert_eq!(sketched.studio.lazy_px, 30.0, "the lead was left off");
    assert!(
        sketched.pressure_enabled && sketched.tilt_enabled,
        "the pressure or lean was left off"
    );
    assert!(sketched.drag.is_none(), "a drag was left held");
    assert_eq!(sketched.cursor, Some(to), "the pointer is not where it was let go");
    assert!(sketched.hover.is_some(), "no ring under the pointer");

    // The same stroke drawn with the three as the line is laid with them,
    // then set as the sketched copy has them.
    let mut drawn = brushing(Workspace::Sculpt);
    drawn.pressure_enabled = false;
    drawn.tilt_enabled = false;
    drawn_along(&mut drawn, &stroke_pixels(&[from, to], false));
    drawn.pressure_enabled = true;
    drawn.tilt_enabled = true;
    drawn.studio.lazy_px = 30.0;
    drawn.tablet.feed(pen);
    assert!(bytes_of(&drawn) == laid, "the sketched stroke is not the drawn one");

    // The next stroke drawn, Drawn on the strip, lead and all.
    update(&mut sketched, Message::Sketch(SketchMessage::StrokeShape(None)));
    let (middle, radius) = ball(&sketched);
    let next: Vec<Vec2> =
        (0..40).map(|step| middle + v(0.0, radius * (-0.6 + step as f32 * 0.03))).collect();
    for app in [&mut sketched, &mut drawn] {
        let entries = app.history.stats().undo_entries;
        drawn_along(app, &next);
        assert_eq!(app.history.stats().undo_entries, entries + 1, "the next stroke is no entry");
    }
    assert!(bytes_of(&sketched) == bytes_of(&drawn), "the next stroke is not what it would be");
    update(&mut sketched, Message::Undo);
    assert!(bytes_of(&sketched) == laid, "undo took more or less than the next stroke");
}

/// **The ring goes back where the pointer is**, and not where the line
/// ended: a line up in Edit, the pointer moved off it to the middle of the
/// ball, and Enter.
#[test]
fn after_enter_the_ring_is_where_the_pointer_is() {
    let mut app = stroking(Workspace::Sculpt, Shape::Line);
    update(&mut app, Message::Sketch(SketchMessage::StrokeEdit(true)));
    let (from, to) = across(&app);
    pressed(&mut app, from);
    moved(&mut app, to);
    released(&mut app);
    the_sketch_up(&app);
    let (middle, radius) = ball(&app);
    let pointer = middle + v(0.0, radius * 0.5);
    moved(&mut app, pointer);
    key(&mut app, Named::Enter);
    assert!(sketch_gone(&app), "the line was not laid");
    assert_eq!(app.cursor, Some(pointer), "the pointer is not where it is");
    let under = app.surface_under(pointer).expect("nothing under the pointer");
    let hover = app.hover.expect("no ring under the pointer");
    assert!(hover.distance(under) < 1.0e-3, "the ring is at {hover}, the pointer over {under}");
}

// --- the state machine --------------------------------------------------------

/// A Line across the ball up in Edit.
fn a_line_up(workspace: Workspace) -> Hani {
    let mut app = stroking(workspace, Shape::Line);
    update(&mut app, Message::Sketch(SketchMessage::StrokeEdit(true)));
    let (from, to) = across(&app);
    pressed(&mut app, from);
    moved(&mut app, to);
    released(&mut app);
    the_sketch_up(&app);
    app
}

fn sketch_gone(app: &Hani) -> bool {
    !app.sketch.sketcher.is_up() && app.sketch.purpose.is_none() && app.sketch_drawing().is_none()
}

/// **Drop puts the line away and lays nothing**; Escape does too, and says
/// so.
#[test]
fn drop_and_escape_lay_nothing() {
    for drop in [true, false] {
        let mut app = a_line_up(Workspace::Sculpt);
        let before = bytes_of(&app);
        if drop {
            update(&mut app, Message::Sketch(SketchMessage::Drop));
        } else {
            update(&mut app, Message::MenuClosed);
        }
        assert!(sketch_gone(&app), "drop {drop}: the line stayed up");
        assert!(bytes_of(&app) == before, "drop {drop}: something was laid");
        assert!(app.status.contains("cancelled the stroke"), "drop {drop}: {}", app.status);
        assert_eq!(app.tool, Tool::Sculpt, "drop {drop}: the brush was put down");
    }
}

/// **The line up is put down, and nothing laid, whatever takes the strip
/// away under it**: Move in hand, Drawn or another shape on the strip, the
/// other workspace, a new document, the cut taken up. After Drawn, a press is the brush's.
#[test]
fn a_line_up_is_put_down_when_the_brush_strip_workspace_or_document_changes() {
    let changes: [(&str, Message); 6] = [
        ("move", Message::BrushKindChanged(BrushKind::Move)),
        ("drawn", Message::Sketch(SketchMessage::StrokeShape(None))),
        ("polyline", Message::Sketch(SketchMessage::StrokeShape(Some(Shape::Polyline)))),
        ("workspace", Message::WorkspaceChosen(Workspace::Paint)),
        ("document", Message::NewSculpt),
        ("tool", Message::ToolChanged(Tool::Cut)),
    ];
    for (case, change) in changes {
        let mut app = a_line_up(Workspace::Sculpt);
        let before = bytes_of(&app);
        update(&mut app, change);
        assert!(sketch_gone(&app), "{case}: the line stayed up");
        if case != "document" {
            assert!(bytes_of(&app) == before, "{case}: laid as it went");
        }
        update(&mut app, Message::Sketch(SketchMessage::Apply));
        key(&mut app, Named::Enter);
        if case != "document" {
            assert!(bytes_of(&app) == before, "{case}: Apply laid after");
        }
    }
    let mut app = a_line_up(Workspace::Sculpt);
    update(&mut app, Message::Sketch(SketchMessage::StrokeShape(None)));
    let (middle, _) = ball(&app);
    pressed(&mut app, middle);
    assert!(
        app.drag.is_some_and(|drag| matches!(drag.kind, DragKind::Sculpt(..))),
        "after Drawn a press did not stroke"
    );
}

/// **Another brush that lays a run of stamps keeps the line up**, and Apply
/// lays the brush in hand then, as a drawn stroke of it would.
#[test]
fn another_stamping_brush_keeps_the_line_up_and_is_laid() {
    let mut app = a_line_up(Workspace::Sculpt);
    let sketch = the_sketch_up(&app);
    update(&mut app, Message::BrushKindChanged(BrushKind::Inflate));
    assert_eq!(app.brush.kind, BrushKind::Inflate);
    assert!(app.sketch.sketcher.editing(), "a stamping brush dropped the line");
    update(&mut app, Message::Sketch(SketchMessage::Apply));
    let mut drawn = brushing(Workspace::Sculpt);
    update(&mut drawn, Message::BrushKindChanged(BrushKind::Inflate));
    drawn_along(&mut drawn, &stroke_pixels(&sketch.line(), false));
    assert!(bytes_of(&app) == bytes_of(&drawn), "not the Inflate stroke's bytes");
}

/// **Undo leaves the line up**, as it leaves the cut's, and the line is
/// laid on the body as undo left it.
#[test]
fn undo_leaves_the_line_up() {
    let mut app = brushing(Workspace::Sculpt);
    let (middle, radius) = ball(&app);
    let first: Vec<Vec2> =
        (0..30).map(|step| middle + v(radius * (-0.5 + step as f32 * 0.03), 0.0)).collect();
    drawn_along(&mut app, &first);
    let untouched = {
        let fresh = brushing(Workspace::Sculpt);
        bytes_of(&fresh)
    };
    update(&mut app, Message::Sketch(SketchMessage::StrokeShape(Some(Shape::Line))));
    update(&mut app, Message::Sketch(SketchMessage::StrokeEdit(true)));
    let (from, to) = across(&app);
    pressed(&mut app, from);
    moved(&mut app, to);
    released(&mut app);
    let sketch = the_sketch_up(&app);
    update(&mut app, Message::Undo);
    assert!(bytes_of(&app) == untouched, "undo did not take the drawn stroke back");
    assert!(app.sketch.sketcher.editing(), "undo put the line down");
    key(&mut app, Named::Enter);
    let mut drawn = brushing(Workspace::Sculpt);
    drawn_along(&mut drawn, &stroke_pixels(&sketch.line(), false));
    assert!(bytes_of(&app) == bytes_of(&drawn), "the line was not laid on the undone body");
}

/// **No mirror twin is drawn, and no region shaded**, with the mirror on:
/// the brush mirrors what it lays, and the line is not a cut's.
#[test]
fn no_mirror_twin_is_drawn() {
    let mut app = stroking(Workspace::Sculpt, Shape::Line);
    update(&mut app, Message::Sketch(SketchMessage::StrokeEdit(true)));
    update(&mut app, Message::SymmetryAxisToggled(MirrorAxis::X));
    let (from, to) = across(&app);
    pressed(&mut app, from);
    moved(&mut app, to);
    let drawing = app.sketch.sketcher.picture().expect("no line drawn").sketch;
    assert!(app.sketch_twins(&drawing.line(), false).is_empty(), "a twin while it is drawn");
    released(&mut app);
    let up = the_sketch_up(&app);
    assert!(app.sketch_twins(&up.line(), false).is_empty(), "a twin is drawn of the line up");
    let drawn = app.sketch_drawing().expect("the line up is not drawn");
    assert!(drawn.twins.is_empty(), "the layer draws a twin");
    assert!(drawn.region.is_empty(), "the layer shades a region");
}

/// **A right press while the line's button is down is not a stroke**, nor
/// a turn of the view: the line goes on, and its release lays it.
#[test]
fn a_right_press_mid_line_is_ignored() {
    let mut app = stroking(Workspace::Sculpt, Shape::Line);
    let before = bytes_of(&app);
    let (from, to) = across(&app);
    pressed(&mut app, from);
    moved(&mut app, (from + to) * 0.5);
    let yaw = app.camera.yaw;
    update(
        &mut app,
        Message::Pointer(PointerEvent::Pressed {
            button: PointerButton::Right,
            position: vector(to),
            size: SIZE,
        }),
    );
    moved(&mut app, to);
    update(&mut app, Message::Pointer(PointerEvent::Released { button: PointerButton::Right }));
    assert_eq!(app.camera.yaw, yaw, "the right press turned the view");
    assert!(app.sketch.sketcher.is_up(), "the right press put the line down");
    released(&mut app);
    assert_ne!(bytes_of(&app).field, before.field, "the line was not laid: {}", app.status);
}

/// **A press on the navigation cube draws no line and lays nothing.**
#[test]
fn a_press_on_the_navigation_cube_draws_no_line() {
    let mut app = stroking(Workspace::Sculpt, Shape::Line);
    let before = bytes_of(&app);
    // The middle of the cube, in the view's top right corner.
    let size = Vec2::new(SIZE.x, SIZE.y);
    let cube = v(size.x - crate::navcube::MARGIN_PX - crate::navcube::SIZE_PX * 0.5, 56.0);
    assert!(crate::navcube::pick(&app.camera, size, cube).is_some(), "{cube} is not on the cube");
    pressed(&mut app, cube);
    moved(&mut app, v(400.0, 300.0));
    assert!(app.sketch_drawing().is_none(), "a press on the cube drew a line");
    released(&mut app);
    assert!(bytes_of(&app) == before, "a press on the cube laid: {}", app.status);
}

/// **Shift smooths, and does not hold the Line to steps**: a Line drawn
/// with Shift held ends where the pointer let go, at an angle no step of
/// 15 degrees is.
#[test]
fn shift_does_not_step_the_stroke_s_line() {
    let mut app = stroking(Workspace::Sculpt, Shape::Line);
    update(&mut app, Message::Sketch(SketchMessage::StrokeEdit(true)));
    modifiers(&mut app, true, false);
    let (middle, _) = ball(&app);
    let to = middle + v(100.0, 7.0);
    pressed(&mut app, middle);
    moved(&mut app, to);
    released(&mut app);
    let line = the_sketch_up(&app).line();
    assert_eq!(line.last(), Some(&to), "Shift moved the Line's end: {line:?}");
}

// --- the strip ------------------------------------------------------------------

/// What the tips `draw` makes say, in the order made.
fn tips_of<T>(draw: impl FnOnce() -> T) -> Vec<String> {
    crate::ui::DRAWN_TIPS.with(|tips| tips.borrow_mut().clear());
    drop(draw());
    crate::ui::DRAWN_TIPS.with(|tips| tips.take())
}

/// **The strip is on the bar where the user reaches it**, in Sculpt and in
/// Paint, with a tip on every button; with a shape chosen, Edit; and a
/// press then draws a line, which a release lays.
#[test]
fn the_strip_is_on_the_bar_in_sculpt_and_in_paint() {
    for workspace in [Workspace::Sculpt, Workspace::Paint] {
        let mut app = brushing(workspace);
        let tips = tips_of(|| app.context_bar_items());
        assert!(
            tips.iter().any(|tip| tip == "The brush as the pointer draws it"),
            "{workspace:?}: {tips:?}"
        );
        for shape in crate::sketch::STROKE.shapes {
            let tip = super::sketching::shape_tip(*shape);
            assert!(
                *shape == Shape::Line || tips.iter().any(|said| said == tip),
                "{workspace:?}: no tip for {}: {tips:?}",
                shape.name()
            );
        }
        assert!(
            !tips.iter().any(|tip| tip.contains("move its points")),
            "Edit with Drawn: {tips:?}"
        );
        assert!(tips.iter().all(|tip| !tip.is_empty()));
        update(&mut app, Message::Sketch(SketchMessage::StrokeShape(Some(Shape::Curve))));
        let tips = tips_of(|| app.context_bar_items());
        assert!(
            tips.iter().any(|tip| tip.contains("move its points")),
            "{workspace:?}: no Edit: {tips:?}"
        );

        update(&mut app, Message::Sketch(SketchMessage::StrokeShape(Some(Shape::Line))));
        let before = bytes_of(&app);
        let (from, to) = across(&app);
        pressed(&mut app, from);
        assert!(app.sketch.sketcher.is_up(), "{workspace:?}: the press drew no line");
        moved(&mut app, to);
        released(&mut app);
        assert!(
            changed(
                if workspace == Workspace::Paint { Setup::Paint } else { Setup::Brush },
                &before,
                &bytes_of(&app)
            ),
            "{workspace:?}: the line laid nothing: {}",
            app.status
        );
    }
}

/// **The strip is greyed for a brush that lays no run of stamps**, and with
/// a shape chosen a press is that brush's own: Move, a picture stamped
/// once, the paint brush's Fill, Decal and Airbrush, and the eyedropper
/// waiting for its press, and a shape waiting to be placed. A row of stamps
/// and the paint brush's Loaded are live.
#[test]
fn the_strip_is_greyed_for_a_brush_that_lays_no_run_of_stamps() {
    let mut app = stroking(Workspace::Sculpt, Shape::Line);
    update(&mut app, Message::BrushKindChanged(BrushKind::Move));
    assert!(!app.stroke_live() && !app.stroke_sketches(), "Move is live");
    assert!(!tips_of(|| app.context_bar_items()).is_empty());
    let (middle, _) = ball(&app);
    pressed(&mut app, middle);
    assert!(!app.sketch.sketcher.is_up(), "Move drew a line");
    assert!(
        app.drag.is_some_and(|drag| !matches!(drag.kind, DragKind::Cutting(..))),
        "Move's press is not Move's"
    );
    released(&mut app);

    let mut app = stroking(Workspace::Sculpt, Shape::Line);
    update(&mut app, Message::Studio(StudioMessage::StampToggled(true)));
    update(&mut app, Message::Studio(StudioMessage::StampAlongChanged(0.0)));
    assert!(!app.stroke_live(), "a picture stamped once is live");
    update(&mut app, Message::Studio(StudioMessage::StampAlongChanged(1.0)));
    assert!(app.stroke_live(), "a row of stamps is greyed");

    let mut app = stroking(Workspace::Paint, Shape::Line);
    for touch in PaintTouch::ALL {
        update(&mut app, Message::PaintTouchChosen(touch));
        let live = !matches!(touch, PaintTouch::Fill | PaintTouch::Decal | PaintTouch::Airbrush);
        assert_eq!(app.stroke_live(), live, "{touch:?}");
    }
    update(&mut app, Message::PaintTouchChosen(PaintTouch::Loaded));
    update(&mut app, Message::Painting(crate::message::PaintingMessage::PickArmed));
    assert!(app.painting.picking, "the eyedropper was not armed");
    assert!(!app.stroke_live(), "the strip is live while the eyedropper waits");

    // A shape waiting to be placed: the press places it, and draws nothing.
    let mut app = stroking(Workspace::Sculpt, Shape::Line);
    let insert = super::adding::Insert::Shape(hani_core::solid::Form::Ball);
    update(&mut app, Message::Add(crate::message::AddMessage::Chosen(Some(insert))));
    assert!(app.inserting(), "nothing waits to be placed");
    assert!(!app.stroke_live() && !app.stroke_sketches(), "the strip is live while placing");
    pressed(&mut app, middle);
    assert!(!app.sketch.sketcher.is_up(), "a press while placing drew a line");
}

/// **The strip is not on the bar where the left click is not the brush's**:
/// with a measurement armed, with the revolve's axis up, and in Transform.
/// A shape chosen there sketches nothing.
#[test]
fn the_strip_is_not_shown_where_the_click_is_not_the_brush_s() {
    let strip = "The brush as the pointer draws it";
    let cases: [(&str, Message); 3] = [
        ("measure", Message::Measure(crate::message::MeasureMessage::Armed(true))),
        ("revolve", Message::Revolve(crate::message::RevolveMessage::Armed(true))),
        ("transform", Message::WorkspaceChosen(Workspace::Transform)),
    ];
    for (case, message) in cases {
        let mut app = stroking(Workspace::Sculpt, Shape::Line);
        update(&mut app, message);
        // Transform takes the brush out of the hand (`keep_to_the_mode`),
        // so its case holds whichever term of the strip's rule is taken out.
        if case != "transform" {
            assert_eq!(app.tool, Tool::Sculpt, "{case}: the brush was put down");
        }
        assert!(!app.stroke_strip_shown(), "{case}: the strip is shown");
        assert!(!app.stroke_sketches(), "{case}: a press would sketch a stroke");
        let tips = tips_of(|| app.context_bar_items());
        assert!(!tips.iter().any(|tip| tip == strip), "{case}: the strip is on the bar: {tips:?}");
        let (from, to) = across(&app);
        pressed(&mut app, from);
        assert_ne!(app.sketch.purpose, Some(CutDrag::Stroke), "{case}: the press drew a stroke");
        moved(&mut app, to);
        released(&mut app);
    }
}

/// **A line whose brush went while its button was held is not laid**: Move
/// chosen by its key mid-line, the release says so and leaves the body as
/// it was.
#[test]
fn a_line_whose_brush_went_is_not_laid() {
    let mut app = stroking(Workspace::Sculpt, Shape::Line);
    let before = bytes_of(&app);
    let (from, to) = across(&app);
    pressed(&mut app, from);
    moved(&mut app, to);
    update(&mut app, Message::BrushKindChanged(BrushKind::Move));
    assert!(app.sketch.sketcher.is_up(), "the line went while its button was held");
    released(&mut app);
    assert!(bytes_of(&app) == before, "Move was laid along the line");
    assert!(app.drag.is_none(), "a drag is held");
    assert!(sketch_gone(&app), "the line stayed up");
    assert_eq!(app.status, "no stroke: the brush was put down");
}

/// **A shape chosen while the line's button is held keeps the line**, as
/// the cut's does: the release lays what was drawn.
#[test]
fn a_shape_chosen_mid_line_keeps_the_line() {
    let mut app = stroking(Workspace::Sculpt, Shape::Line);
    let before = bytes_of(&app);
    let (from, to) = across(&app);
    pressed(&mut app, from);
    moved(&mut app, from.lerp(to, 0.5));
    update(&mut app, Message::Sketch(SketchMessage::StrokeShape(Some(Shape::Polyline))));
    assert!(app.sketch.sketcher.is_up(), "the line went with the shape chosen");
    moved(&mut app, to);
    released(&mut app);
    assert!(before.field != bytes_of(&app).field, "the line was not laid: {}", app.status);
}

// --- kept -----------------------------------------------------------------------

/// **Edit is kept, the strip is not**: Edit round trips through the kept
/// file, nonsense reads as off, and a new start is Drawn.
#[test]
fn edit_is_kept_and_the_strip_is_not() {
    use super::sketching::SketchSettings;
    let default = SketchSettings::default();
    assert!(!default.stroke_edit, "Edit is on by default");
    assert_eq!(SketchSettings::from_setting("stroke_edit = maybe\n"), default);
    for on in [false, true] {
        let settings = SketchSettings { stroke_edit: on, ..default };
        assert_eq!(SketchSettings::from_setting(&settings.setting()), settings);
    }
    let mut app = stroking(Workspace::Sculpt, Shape::Polyline);
    update(&mut app, Message::Sketch(SketchMessage::StrokeEdit(true)));
    assert!(app.sketch.settings.stroke_edit);
    assert!(!app.sketch.settings.setting().contains("polyline"), "the strip was kept");
    assert_eq!(brushing(Workspace::Sculpt).sketch.stroke_shape, None, "a new start is not Drawn");
}

// --- the pixels -------------------------------------------------------------------

/// A Line 9 px long is walked in five steps of 1.8 px, and its end is its
/// end; a closed square comes back to its first corner.
#[test]
fn the_pixels_of_a_line_and_a_loop() {
    let pixels = stroke_pixels(&[v(0.0, 0.0), v(9.0, 0.0)], false);
    assert_eq!(pixels.len(), 6, "{pixels:?}");
    assert!(pixels[1].distance(v(1.8, 0.0)) < 1.0e-5, "{pixels:?}");
    assert_eq!(pixels[5], v(9.0, 0.0));
    let square = [v(0.0, 0.0), v(4.0, 0.0), v(4.0, 4.0), v(0.0, 4.0)];
    let round = stroke_pixels(&square, true);
    assert_eq!(round.len(), 9, "{round:?}");
    assert_eq!(round.last(), Some(&v(0.0, 0.0)));
    assert!(stroke_pixels(&[], true).is_empty());
    assert_eq!(stroke_pixels(&[v(3.0, 3.0)], true), vec![v(3.0, 3.0)]);
}

proptest! {
    /// **The pixels go through every point of the line, in order, in as few
    /// steps of at most [`STEP_PX`] as there can be**, and a closed line
    /// comes back to its first point.
    #[test]
    fn the_pixels_go_through_every_point_in_order(
        points in prop::collection::vec((0.0f32..800.0, 0.0f32..600.0), 1..12),
        closed in any::<bool>(),
    ) {
        let line: Vec<Vec2> = points.iter().map(|&(x, y)| v(x, y)).collect();
        let pixels = stroke_pixels(&line, closed);
        prop_assert_eq!(pixels.first(), line.first());
        for pair in pixels.windows(2) {
            prop_assert!(pair[0].distance(pair[1]) <= STEP_PX * (1.0 + 1.0e-4));
        }
        let mut corners = line.clone();
        if closed && line.len() >= 2 {
            corners.push(line[0]);
        }
        // Each corner, in order, and between two the fewest steps.
        let mut from = 0;
        let mut expected = 1;
        for pair in corners.windows(2) {
            let length = pair[0].distance(pair[1]);
            if length == 0.0 {
                continue;
            }
            expected += (length / STEP_PX).ceil().max(1.0) as usize;
            let found = pixels[from + 1..].iter().position(|at| *at == pair[1]);
            prop_assert!(found.is_some(), "{:?} is not walked through", pair[1]);
            from += 1 + found.unwrap_or(0);
        }
        prop_assert_eq!(pixels.len(), expected);
    }
}

// --- the cost -----------------------------------------------------------------------

/// What laying a sketched Line across the ball costs at Apply, in a new
/// document seen straight on: the best of three, in milliseconds, at the
/// default brush and at a large one. Not a claim: run by hand,
/// `cargo test --release -p hani-app -- --ignored what_a_sketched_stroke_costs --nocapture`.
#[test]
#[ignore = "a measurement, run by hand"]
fn what_a_sketched_stroke_costs() {
    for (name, radius) in [("default brush", None), ("radius 12 mm", Some(12.0))] {
        let mut best = f32::INFINITY;
        let mut drawn_best = f32::INFINITY;
        let mut steps = 0;
        for _ in 0..3 {
            // The same pixels drawn, all at once, for the comparison.
            let mut drawn = brushing(Workspace::Sculpt);
            if let Some(radius) = radius {
                update(&mut drawn, Message::BrushRadiusChanged(radius));
            }
            let (from, to) = across(&drawn);
            let pixels = stroke_pixels(&[from, to], false);
            let started = web_time::Instant::now();
            drawn_along(&mut drawn, &pixels);
            drawn_best = drawn_best.min(started.elapsed().as_secs_f32() * 1000.0);

            let mut app = brushing(Workspace::Sculpt);
            if let Some(radius) = radius {
                update(&mut app, Message::BrushRadiusChanged(radius));
            }
            let mut app = {
                update(&mut app, Message::Sketch(SketchMessage::StrokeShape(Some(Shape::Line))));
                update(&mut app, Message::Sketch(SketchMessage::StrokeEdit(true)));
                app
            };
            let (from, to) = across(&app);
            pressed(&mut app, from);
            moved(&mut app, to);
            released(&mut app);
            steps = stroke_pixels(&the_sketch_up(&app).line(), false).len();
            let started = web_time::Instant::now();
            update(&mut app, Message::Sketch(SketchMessage::Apply));
            best = best.min(started.elapsed().as_secs_f32() * 1000.0);
        }
        eprintln!("{name}: {best:.1} ms for {steps} pixels, drawn along them {drawn_best:.1} ms");
    }
}
