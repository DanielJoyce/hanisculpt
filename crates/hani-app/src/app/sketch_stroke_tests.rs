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
//!   and released, and for lines up in Edit. Smooth is the drawn stroke
//!   with a fixed number of moves to a frame.
//! * Here the line is laid with all the time there is, in the message that
//!   applies it: over frames it is `app/sketch_stroke_frames_tests.rs`.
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
use super::test_support::{BodyBytes, app, body_bytes, update};
use super::*;
use crate::message::{PaintTouch, SketchMessage, StudioMessage, Workspace};
use crate::sketch::Shape;
use hani_core::MirrorAxis;
use iced::Vector;
use iced::keyboard::key::Named;
use proptest::prelude::*;

const SIZE: Vector = super::test_support::SIZE;

pub(super) fn vector(at: Vec2) -> Vector {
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

pub(super) fn modifiers(app: &mut Hani, shift: bool, control: bool) {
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
    let middle = app.camera.pixel_of(Vec3::ZERO, size).expect("off the view");
    let edge = app.camera.pixel_of(Vec3::X * MODEL_RADIUS_MM, size).expect("off the view");
    (middle, middle.distance(edge))
}

/// A line across the ball, inside its edge at both ends, a little aslant
/// so that it lies on no row of pixels.
pub(super) fn across(app: &Hani) -> (Vec2, Vec2) {
    let (middle, radius) = ball(app);
    (middle + v(-0.7 * radius, -0.1 * radius), middle + v(0.7 * radius, 0.15 * radius))
}

/// A pointer pressed at `pixels[0]`, moved through the rest and let go, as
/// the window gives them, with a frame after every fourth move, which is
/// a hand's and is what Smooth asks: the drawn stroke a sketched one is to
/// be the same as.
pub(super) fn drawn_along(app: &mut Hani, pixels: &[Vec2]) {
    pressed(app, pixels[0]);
    for frame in pixels[1..].chunks(4) {
        for at in frame {
            moved(app, *at);
        }
        update(app, Message::Frame);
    }
    released(app);
    app.finish_owed_rows();
    app.finish_waiting_stamps();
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
pub(super) enum Setup {
    Brush,
    Shift,
    Control,
    Paint,
    Mirror,
    Masked,
    Row,
}

pub(super) const SETUPS: [Setup; 7] = [
    Setup::Brush,
    Setup::Shift,
    Setup::Control,
    Setup::Paint,
    Setup::Mirror,
    Setup::Masked,
    Setup::Row,
];

/// A new document set up for `setup`, with `shape` on the strip or Drawn.
pub(super) fn set_up(setup: Setup, shape: Option<Shape>) -> Hani {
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
pub(super) fn changed(setup: Setup, before: &BodyBytes, after: &BodyBytes) -> bool {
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
        let before = body_bytes(&sketched);
        let (from, to) = across(&sketched);
        let entries = sketched.history.stats().undo_entries;
        pressed(&mut sketched, from);
        moved(&mut sketched, to);
        assert_eq!(body_bytes(&sketched), before, "{setup:?}: the line laid before its release");
        released(&mut sketched);
        assert!(!sketched.sketch.sketcher.is_up(), "{setup:?}: the line stayed up");
        let after = body_bytes(&sketched);
        assert!(
            changed(setup, &before, &after),
            "{setup:?}: nothing was laid: {}",
            sketched.status
        );
        assert_eq!(sketched.history.stats().undo_entries, entries + 1, "{setup:?}: one undo");

        let mut drawn = set_up(setup, None);
        drawn_along(&mut drawn, &stroke_pixels(&[from, to], false));
        let reference = body_bytes(&drawn);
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
        let untouched = body_bytes(&sketched);
        for at in &points {
            clicked(&mut sketched, *at);
        }
        if !closed {
            key(&mut sketched, Named::Enter);
        }
        let sketch = the_sketch_up(&sketched);
        assert_eq!(sketch.closed, closed, "{case}: closed is {}", sketch.closed);
        assert_eq!(body_bytes(&sketched), untouched, "{case}: Edit laid at once");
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
        let after = body_bytes(&sketched);
        assert_ne!(after.field, untouched.field, "{case}: nothing was laid: {}", sketched.status);
        assert_eq!(sketched.history.stats().undo_entries, entries + 1, "{case}: one undo entry");

        let mut drawn = brushing(Workspace::Sculpt);
        drawn_along(&mut drawn, &pixels);
        assert!(body_bytes(&drawn) == after, "{case}: not the drawn stroke's bytes");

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
        assert!(body_bytes(&sketched) == untouched, "{case}: one undo did not put it all back");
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
    let laid = body_bytes(&sketched);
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
    assert!(body_bytes(&drawn) == laid, "the sketched stroke is not the drawn one");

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
    assert!(body_bytes(&sketched) == body_bytes(&drawn), "the next stroke is not what it would be");
    update(&mut sketched, Message::Undo);
    assert!(body_bytes(&sketched) == laid, "undo took more or less than the next stroke");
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
        let before = body_bytes(&app);
        if drop {
            update(&mut app, Message::Sketch(SketchMessage::Drop));
        } else {
            update(&mut app, Message::MenuClosed);
        }
        assert!(sketch_gone(&app), "drop {drop}: the line stayed up");
        assert!(body_bytes(&app) == before, "drop {drop}: something was laid");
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
        let before = body_bytes(&app);
        update(&mut app, change);
        assert!(sketch_gone(&app), "{case}: the line stayed up");
        if case != "document" {
            assert!(body_bytes(&app) == before, "{case}: laid as it went");
        }
        update(&mut app, Message::Sketch(SketchMessage::Apply));
        key(&mut app, Named::Enter);
        if case != "document" {
            assert!(body_bytes(&app) == before, "{case}: Apply laid after");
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
    assert!(body_bytes(&app) == body_bytes(&drawn), "not the Inflate stroke's bytes");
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
        body_bytes(&fresh)
    };
    update(&mut app, Message::Sketch(SketchMessage::StrokeShape(Some(Shape::Line))));
    update(&mut app, Message::Sketch(SketchMessage::StrokeEdit(true)));
    let (from, to) = across(&app);
    pressed(&mut app, from);
    moved(&mut app, to);
    released(&mut app);
    let sketch = the_sketch_up(&app);
    update(&mut app, Message::Undo);
    assert!(body_bytes(&app) == untouched, "undo did not take the drawn stroke back");
    assert!(app.sketch.sketcher.editing(), "undo put the line down");
    key(&mut app, Named::Enter);
    let mut drawn = brushing(Workspace::Sculpt);
    drawn_along(&mut drawn, &stroke_pixels(&sketch.line(), false));
    assert!(body_bytes(&app) == body_bytes(&drawn), "the line was not laid on the undone body");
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
    let before = body_bytes(&app);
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
    assert_ne!(body_bytes(&app).field, before.field, "the line was not laid: {}", app.status);
}

/// **A press on the navigation cube draws no line and lays nothing.**
#[test]
fn a_press_on_the_navigation_cube_draws_no_line() {
    let mut app = stroking(Workspace::Sculpt, Shape::Line);
    let before = body_bytes(&app);
    // The middle of the cube, in the view's top right corner.
    let size = Vec2::new(SIZE.x, SIZE.y);
    let cube = v(size.x - crate::navcube::MARGIN_PX - crate::navcube::SIZE_PX * 0.5, 56.0);
    assert!(crate::navcube::pick(&app.camera, size, cube).is_some(), "{cube} is not on the cube");
    pressed(&mut app, cube);
    moved(&mut app, v(400.0, 300.0));
    assert!(app.sketch_drawing().is_none(), "a press on the cube drew a line");
    released(&mut app);
    assert!(body_bytes(&app) == before, "a press on the cube laid: {}", app.status);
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
        let before = body_bytes(&app);
        let (from, to) = across(&app);
        pressed(&mut app, from);
        assert!(app.sketch.sketcher.is_up(), "{workspace:?}: the press drew no line");
        moved(&mut app, to);
        released(&mut app);
        assert!(
            changed(
                if workspace == Workspace::Paint { Setup::Paint } else { Setup::Brush },
                &before,
                &body_bytes(&app)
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
/// chosen by its key mid-line drops the line and its drag there and then,
/// and the moves and the release after it do nothing (issue 406).
#[test]
fn a_line_whose_brush_went_is_not_laid() {
    let mut app = stroking(Workspace::Sculpt, Shape::Line);
    let before = body_bytes(&app);
    let (from, to) = across(&app);
    pressed(&mut app, from);
    moved(&mut app, from.lerp(to, 0.5));
    update(&mut app, Message::BrushKindChanged(BrushKind::Move));
    assert!(sketch_gone(&app), "the line stayed up");
    assert!(app.drag.is_none(), "a drag is held");
    moved(&mut app, to);
    released(&mut app);
    assert!(body_bytes(&app) == before, "Move was laid along the line");
    assert_eq!(app.history.stats().undo_entries, 0);
}

/// **A shape chosen while the line's button is held drops the line**, and
/// nothing is laid; the same shape chosen again is no change, and keeps it.
#[test]
fn a_shape_chosen_mid_line_drops_the_line() {
    for (shape, kept) in [(Some(Shape::Polyline), false), (None, false), (Some(Shape::Line), true)]
    {
        let mut app = stroking(Workspace::Sculpt, Shape::Line);
        let before = body_bytes(&app);
        let (from, to) = across(&app);
        pressed(&mut app, from);
        moved(&mut app, from.lerp(to, 0.5));
        update(&mut app, Message::Sketch(SketchMessage::StrokeShape(shape)));
        assert_eq!(app.sketch.sketcher.is_up(), kept, "{shape:?}");
        assert_eq!(app.drag.is_some(), kept, "{shape:?}");
        moved(&mut app, to);
        released(&mut app);
        assert_eq!(before.field != body_bytes(&app).field, kept, "{shape:?}: {}", app.status);
    }
}

/// Another brush that a line can be laid with, chosen mid-line by its key,
/// keeps the line, as it does with the button up: the line is laid with it.
#[test]
fn another_live_brush_chosen_mid_line_keeps_the_line() {
    let mut app = stroking(Workspace::Sculpt, Shape::Line);
    let (from, to) = across(&app);
    pressed(&mut app, from);
    moved(&mut app, to);
    update(&mut app, Message::BrushKindChanged(BrushKind::Clay));
    assert!(app.drag.is_some(), "the drag went with the brush");
    released(&mut app);
    assert_eq!(app.history.stats().undo_entries, 1, "not laid: {}", app.status);
}

/// A Freehand line for a cable, shorter than the reach in which its ends
/// close, is told to be longer, and not that it encloses nothing.
#[test]
fn a_short_freehand_cable_is_told_to_be_longer() {
    for length in [3.0, 5.0, 12.0] {
        let mut app = brushing(Workspace::Sculpt);
        let cable = Some(crate::app::adding::Insert::Laid);
        update(&mut app, Message::Add(crate::message::AddMessage::Chosen(cable)));
        update(&mut app, Message::Sketch(SketchMessage::StrokeShape(Some(Shape::Freehand))));
        let (middle, _) = ball(&app);
        pressed(&mut app, middle);
        for step in 1..=4 {
            moved(&mut app, middle + v(length * step as f32 / 4.0, 0.0));
        }
        released(&mut app);
        assert_eq!(app.status, "no cable: draw a longer line", "{length} px");
        assert_eq!(app.history.stats().undo_entries, 0, "{length} px");
    }
}

// --- another body (issue 415) -------------------------------------------------------

/// A second ball in front of the left of the first, the first in hand.
/// Its node, and the pixel in the middle of it.
fn beside(app: &mut Hani) -> (hani_core::NodeId, Vec2) {
    let first = app.doc.active();
    let at = Vec3::new(-0.6 * MODEL_RADIUS_MM, 0.0, 1.1 * MODEL_RADIUS_MM);
    let mut volume = hani_core::Volume::new(app.doc.voxel_size());
    volume.seed_sphere(at, 0.25 * MODEL_RADIUS_MM);
    volume.mark_everything_dirty();
    let second = app.doc.add_body("Beside", volume);
    app.publish_visibility();
    app.select_body(first);
    let size = Vec2::new(SIZE.x, SIZE.y);
    let pixel = app.camera.pixel_of(at, size).expect("off the view");
    // The view's size is known from the pointer.
    moved(app, pixel);
    update(app, Message::Frame);
    assert_eq!(app.pick(pixel).map(|(body, _)| body), Some(second), "not in front");
    assert_eq!(app.doc.active(), first);
    (second, pixel)
}

/// **A line that begins over another body is laid on the one in hand**,
/// drawn and released or applied from Edit, and as one undo entry; the
/// other is not chosen and not touched.
#[test]
fn a_line_that_begins_over_another_body_is_laid_on_the_one_in_hand() {
    for edit in [false, true] {
        let mut app = stroking(Workspace::Sculpt, Shape::Line);
        update(&mut app, Message::Sketch(SketchMessage::StrokeEdit(edit)));
        let (second, from) = beside(&mut app);
        let (first, entries) = (app.doc.active(), app.history.stats().undo_entries);
        let before = body_bytes(&app);
        let other = app.doc.volume(second).expect("a body").brick_coords().count();
        let (_, to) = across(&app);
        pressed(&mut app, from);
        moved(&mut app, to);
        released(&mut app);
        if edit {
            assert!(before == body_bytes(&app), "laid before it was applied");
            key(&mut app, Named::Enter);
        }
        assert_eq!(app.doc.active(), first, "edit {edit}: the other body was chosen");
        assert!(before.field != body_bytes(&app).field, "edit {edit}: not laid: {}", app.status);
        assert_eq!(app.history.stats().undo_entries, entries + 1, "edit {edit}");
        assert_eq!(app.doc.volume(second).expect("a body").brick_coords().count(), other);
        update(&mut app, Message::Undo);
        assert!(before.field == body_bytes(&app).field, "edit {edit}: one undo is not all of it");
    }
}

/// **A click on another body chooses it**, with a Line or Freehand on the
/// strip and Edit on or off, as with Drawn; and a click on the body in hand,
/// or beside every body, is told what to draw.
#[test]
fn a_click_on_another_body_with_a_shape_chosen_chooses_it() {
    for edit in [false, true] {
        for cable in [None, Some(crate::app::adding::Insert::Laid)] {
            for shape in [Shape::Line, Shape::Freehand] {
                let case = format!("{shape:?}, {cable:?}, edit {edit}");
                if cable.is_none() && shape == Shape::Freehand {
                    continue;
                }
                let mut app = brushing(Workspace::Sculpt);
                let (second, at) = beside(&mut app);
                if cable.is_some() {
                    update(&mut app, Message::Add(crate::message::AddMessage::Chosen(cable)));
                }
                update(&mut app, Message::Sketch(SketchMessage::StrokeShape(Some(shape))));
                update(&mut app, Message::Sketch(SketchMessage::StrokeEdit(edit)));
                let first = app.doc.active();
                let entries = app.history.stats().undo_entries;
                let (middle, radius) = ball(&app);
                let wanted = match cable {
                    Some(_) => "no cable: draw a longer line",
                    None => "no stroke: draw a longer line",
                };
                for aside in [middle, middle + v(0.0, 1.3 * radius)] {
                    clicked(&mut app, aside);
                    assert_eq!(app.doc.active(), first, "{case}");
                    assert_eq!(app.status, wanted, "{case}");
                }
                clicked(&mut app, at);
                assert_eq!(app.doc.active(), second, "{case}: {}", app.status);
                assert!(sketch_gone(&app), "{case}: a sketch is up");
                assert_eq!(app.history.stats().undo_entries, entries, "{case}: it wrote");
            }
        }
    }
}

/// **A line up in Edit is laid on the body in hand when it is applied**:
/// one drawn before another body was chosen from the list goes on that one.
#[test]
fn a_line_up_across_a_change_of_body_is_laid_on_the_one_in_hand() {
    let mut app = stroking(Workspace::Sculpt, Shape::Line);
    update(&mut app, Message::Sketch(SketchMessage::StrokeEdit(true)));
    let (second, middle) = beside(&mut app);
    let first = body_bytes(&app);
    let one = app.doc.active();
    pressed(&mut app, middle - v(20.0, 0.0));
    moved(&mut app, middle + v(20.0, 5.0));
    released(&mut app);
    app.select_body(second);
    let before = body_bytes(&app);
    key(&mut app, Named::Enter);
    assert!(before.field != body_bytes(&app).field, "not laid: {}", app.status);
    app.select_body(one);
    assert!(first == body_bytes(&app), "laid on the body it was drawn over");
}

/// **A line is not laid on a body that is not drawn**, and says why: hidden,
/// or outside the solo scope, while the line was up, with another body still
/// drawn under the line's beginning.
#[test]
fn a_line_is_not_laid_on_a_body_that_is_not_drawn() {
    for (solo, why) in [
        (false, "is hidden; show it before sculpting it"),
        (true, "is outside the solo scope; escape leaves solo"),
    ] {
        let mut app = stroking(Workspace::Sculpt, Shape::Line);
        update(&mut app, Message::Sketch(SketchMessage::StrokeEdit(true)));
        let (second, from) = beside(&mut app);
        let (_, to) = across(&app);
        pressed(&mut app, from);
        moved(&mut app, to);
        released(&mut app);
        let body = app.doc.active();
        if solo {
            update(&mut app, Message::SoloEntered(second));
        } else {
            update(&mut app, Message::BodyVisibilityToggled(body));
        }
        // Hiding a body puts another in hand: chosen again from the list.
        app.select_body(body);
        assert!(!app.active_is_drawn(), "{why}: it is drawn");
        assert!(app.sketch.sketcher.editing(), "{why}: the line went");
        let (before, entries) = (body_bytes(&app), app.history.stats().undo_entries);
        key(&mut app, Named::Enter);
        assert!(before == body_bytes(&app), "{why}: it was sculpted");
        assert_eq!(app.history.stats().undo_entries, entries, "{why}");
        assert_eq!(app.doc.active(), body, "{why}: the other body was chosen");
        assert!(app.status.ends_with(why), "{}", app.status);
    }
}

/// **A line is laid at full pressure though the pen's samples wait**: a
/// light touch and its moves, over the line's knots and not yet handled,
/// when Enter is pressed. The same bytes as with no pen, and the pen is as
/// it was last said to be after.
#[test]
fn a_line_applied_with_the_pen_s_samples_waiting_is_laid_at_full_pressure() {
    let light = crate::tablet::PenState {
        in_proximity: true,
        pressure: 0.1,
        eraser: false,
        tilt: Vec2::new(0.4, 0.2),
    };
    let laid = |pen: bool| {
        let mut app = stroking(Workspace::Sculpt, Shape::Line);
        update(&mut app, Message::PressureToggled(true));
        update(&mut app, Message::Sketch(SketchMessage::StrokeEdit(true)));
        let (from, to) = across(&app);
        pressed(&mut app, from);
        moved(&mut app, to);
        released(&mut app);
        update(&mut app, Message::Frame);
        if pen {
            for step in 0..3 {
                update(&mut app, Message::PenSample(light));
                moved(&mut app, to + v(step as f32, 30.0));
            }
            assert!(!app.moves.is_empty(), "no move waits");
        }
        key(&mut app, Named::Enter);
        app.finish_owed_rows();
        assert_eq!(app.history.stats().undo_entries, 1, "pen {pen}: {}", app.status);
        assert!(app.moves.is_empty(), "pen {pen}: a move still waits");
        if pen {
            assert_eq!(app.tablet.state().pressure, light.pressure, "the pen was forgotten");
        }
        body_bytes(&app)
    };
    assert!(laid(true) == laid(false), "the pen's touch was laid along the line");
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

/// What a stroke laid along a sketched line costs: the longest the window
/// is held for, and the whole, from Apply until nothing is owed, for a
/// Polyline round the ball and a zigzag Curve over it, with the default
/// brush, one of 12 mm and the largest there is, and Smooth. A frame has
/// the time the application gives it. The best of three, each figure by
/// itself. Not a claim: run by hand,
/// `cargo test --release -p hani-app -- --ignored what_a_sketched_stroke_costs --nocapture`.
#[test]
#[ignore = "a measurement, run by hand"]
fn what_a_sketched_stroke_costs() {
    let brushes = [
        ("the default brush", None, false),
        ("radius 12 mm", Some(12.0), false),
        ("the largest", Some(MAX_RADIUS_MM), false),
        ("Smooth, the default", None, true),
    ];
    for (name, radius, smooth) in brushes {
        for round in [true, false] {
            let (mut longest, mut whole) = (f32::INFINITY, f32::INFINITY);
            let (mut steps, mut frames) = (0, 0);
            for _ in 0..3 {
                let shape = if round { Shape::Polyline } else { Shape::Curve };
                let mut app = stroking(Workspace::Sculpt, shape);
                if smooth {
                    update(&mut app, Message::BrushKindChanged(BrushKind::Smooth));
                }
                if let Some(radius) = radius {
                    update(&mut app, Message::BrushRadiusChanged(radius));
                }
                app.studio.rows.budget = Some(super::rows::A_FRAMES_WORTH);
                update(&mut app, Message::Sketch(SketchMessage::StrokeEdit(true)));
                let (middle, r) = ball(&app);
                let points: Vec<Vec2> = if round {
                    // The last on the first, which closes it.
                    let at = |k: usize| (k % 16) as f32 * std::f32::consts::TAU / 16.0;
                    (0..=16).map(|k| middle + 0.9 * r * Vec2::from_angle(at(k))).collect()
                } else {
                    let up = |k: usize| if k.is_multiple_of(2) { -0.7 } else { 0.7 };
                    (0..12).map(|k| middle + v(k as f32 * 1.8 / 11.0 - 0.9, up(k)) * r).collect()
                };
                for at in &points {
                    clicked(&mut app, *at);
                }
                if !round {
                    key(&mut app, Named::Enter);
                }
                let sketch = the_sketch_up(&app);
                steps = stroke_pixels(&sketch.line(), sketch.closed).len();

                let mut held = Vec::new();
                let mut timed = |app: &mut Hani, message: Message| {
                    let started = web_time::Instant::now();
                    update(app, message);
                    held.push(started.elapsed().as_secs_f32() * 1000.0);
                };
                timed(&mut app, Message::Sketch(SketchMessage::Apply));
                while app.rows_owed() {
                    timed(&mut app, Message::Frame);
                }
                longest = longest.min(held.iter().copied().fold(0.0, f32::max));
                whole = whole.min(held.iter().sum());
                frames = held.len();
            }
            let line = if round { "round the ball" } else { "a zigzag" };
            eprintln!(
                "{name}, {line}, {steps} pixels: longest {longest:.1} ms, whole {whole:.1} ms \
                 in {frames}"
            );
        }
    }
}

/// A line laid with the pen pressed lightly and leaning, and *Size from
/// pressure* on, is the line laid with a mouse, bit for bit, as the
/// description says of it. The same pen drawing freehand gives a brush's
/// stroke and a paint's another shape.
#[test]
fn a_laid_line_reads_no_pen() {
    use crate::app::takes::{Heeds, State};
    let made = |setup: Setup, shape: Option<Shape>, pen: bool| {
        let mut app = set_up(setup, shape);
        update(&mut app, Message::Studio(StudioMessage::SizeFromPressureChanged(1.0)));
        if shape.is_some() {
            let takes = app.takes();
            assert_eq!(takes.tilt.heeds, Heeds::Refused, "{setup:?}'s tilt");
            assert_eq!(takes.size_from_pressure.on.dock, State::Greyed, "{setup:?}'s size");
        }
        let (from, to) = across(&app);
        let held = |app: &mut Hani| {
            let tilt = Vec2::new(0.8, 0.0);
            let sample =
                crate::tablet::PenState { in_proximity: true, pressure: 0.2, eraser: false, tilt };
            if pen {
                update(app, Message::PenSample(sample));
            }
        };
        held(&mut app);
        pressed(&mut app, from);
        held(&mut app);
        moved(&mut app, to);
        held(&mut app);
        released(&mut app);
        body_bytes(&app)
    };
    for setup in [Setup::Brush, Setup::Paint, Setup::Row] {
        let [mouse, pen] = [false, true].map(|pen| made(setup, Some(Shape::Line), pen));
        assert!(mouse.field == pen.field && mouse.paint == pen.paint, "{setup:?} read the pen");
    }
    for setup in [Setup::Brush, Setup::Paint] {
        let [mouse, pen] = [false, true].map(|pen| made(setup, None, pen));
        assert!(mouse.field != pen.field || mouse.paint != pen.paint, "{setup:?} is blind to it");
    }
}
