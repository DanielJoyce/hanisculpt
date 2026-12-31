// SPDX-License-Identifier: AGPL-3.0-only

//! The sketch through the application, by its messages and pointer events:
//! the settings kept, the bar, the clicks and keys of a sketch, the state
//! machine taken out of order, and Part's Line with Edit. What a cut takes
//! is `app/cut_tests.rs`'s and `app/sketch_cut_tests.rs`'s.

use super::*;
use crate::app::takes::why;
use crate::app::test_support::*;
use crate::app::{PreferencesMessage, RingMessage, Workspace, WorkspaceMessage};
use crate::message::{PointerButton, PointerEvent};
use iced::Vector;
use iced::keyboard::key::Named;
use std::time::Duration;

/// The cut taken up drawing `shape`, looking straight down -Z at the ball.
fn cut_with(shape: Shape) -> Hani {
    let mut app = app();
    app.camera.yaw = 0.0;
    app.camera.pitch = 0.0;
    app.publish_camera();
    update(&mut app, Message::ToolChanged(Tool::Cut));
    update(&mut app, Message::Sketch(SketchMessage::Shape(shape)));
    assert_eq!(app.tool, Tool::Cut, "the cut was not taken up");
    assert_eq!(app.sketch_settings().cut_shape, shape, "the shape was not chosen");
    app
}

/// A point of the viewport, as fractions of it.
fn at(x: f32, y: f32) -> Vector {
    Vector::new(SIZE.x * x, SIZE.y * y)
}

/// A press and a release where the pointer is.
fn click(app: &mut Hani, point: Vector) {
    app.on_pointer(PointerEvent::Moved { position: point, size: SIZE });
    press(app, point);
    release(app);
}

/// A left drag from `from` to `to`.
fn drag(app: &mut Hani, from: Vector, to: Vector) {
    press(app, from);
    app.on_pointer(PointerEvent::Moved { position: to, size: SIZE });
    release(app);
}

/// The pointer moved, whatever is held.
fn move_to(app: &mut Hani, to: Vector) {
    app.on_pointer(PointerEvent::Moved { position: to, size: SIZE });
}

/// A named key, with nothing held.
fn key(app: &mut Hani, named: Named) {
    update(
        app,
        Message::KeyPressed {
            key: iced::keyboard::Key::Named(named),
            modifiers: iced::keyboard::Modifiers::empty(),
        },
    );
    land_what_was_begun(app);
}

/// Whether the ball is solid above and below its middle: a Line drawn left
/// to right across the middle takes the top.
fn top_and_bottom(app: &Hani) -> (bool, bool) {
    let volume = app.doc.active_volume();
    (
        volume.sample_world(Vec3::new(0.0, 12.0, 0.0)) < 0.0,
        volume.sample_world(Vec3::new(0.0, -12.0, 0.0)) < 0.0,
    )
}

// --- kept -----------------------------------------------------------------

/// Each control of the bar that is kept changes its own setting and no other,
/// and it is there at the next start. What a start has with nothing kept is as
/// it was decided (issues 387 to 390).
#[test]
fn every_control_of_the_bar_is_kept_and_changes_its_own_setting_alone() {
    let mut app = app_of_its_own();
    let mut wanted = SketchSettings {
        cut_shape: Shape::Line,
        cut_edit: false,
        cut_through: true,
        part_edit: false,
        mask_shape: None,
        mask_edit: false,
        mask_through: true,
        revolve_shape: Shape::Freehand,
        revolve_edit: true,
        stroke_edit: false,
    };
    assert_eq!(app.sketch_settings(), wanted, "with nothing kept");
    type Sent = (SketchMessage, fn(&mut SketchSettings));
    let sent: [Sent; 13] = [
        (SketchMessage::Shape(Shape::Curve), |kept| kept.cut_shape = Shape::Curve),
        (SketchMessage::Edit(true), |kept| kept.cut_edit = true),
        (SketchMessage::Through(false), |kept| kept.cut_through = false),
        (SketchMessage::PartEdit(true), |kept| kept.part_edit = true),
        (SketchMessage::MaskEdit(true), |kept| kept.mask_edit = true),
        (SketchMessage::MaskThrough(false), |kept| kept.mask_through = false),
        (SketchMessage::RevolveShape(Shape::Line), |kept| kept.revolve_shape = Shape::Line),
        (SketchMessage::RevolveEdit(false), |kept| kept.revolve_edit = false),
        (SketchMessage::StrokeEdit(true), |kept| kept.stroke_edit = true),
        (SketchMessage::MaskShape(Some(Shape::Line)), |kept| kept.mask_shape = Some(Shape::Line)),
        // Its brush again.
        (SketchMessage::MaskShape(None), |kept| kept.mask_shape = None),
        (SketchMessage::MaskShape(Some(Shape::Curve)), |kept| kept.mask_shape = Some(Shape::Curve)),
        // The strip is not kept.
        (SketchMessage::StrokeShape(Some(Shape::Polyline)), |_| {}),
    ];
    for (message, changed) in sent {
        let said = format!("{message:?}");
        update(&mut app, Message::Sketch(message));
        changed(&mut wanted);
        assert_eq!(app.sketch_settings(), wanted, "after {said}");
        let again = Settings::load(&app.places);
        assert_eq!(SketchSettings::of(&again), wanted, "at the next start, after {said}");
    }
    assert_eq!(app_over(app.places.clone()).sketch.stroke_shape, None, "a start is not Drawn");
}

// --- the bar --------------------------------------------------------------

/// Every control of the cut's bar has a tip, Apply and Drop are there only
/// while a sketch is up in Edit, and a tool that draws no sketch has none
/// of it.
#[test]
fn the_bar_has_a_tip_for_every_control_and_apply_only_while_a_sketch_is_up() {
    let mut app = cut_with(Shape::Line);
    let tips = tips_of(|| app.sketch_bar());
    for shape in Shape::ALL {
        assert!(tips.contains(&shape_tip(shape).to_string()), "no tip for {}", shape.name());
    }
    assert_eq!(tips.len(), Shape::ALL.len() + 3, "Edit, Flip and Through: {tips:?}");
    assert!(!tips.iter().any(|tip| tip.starts_with("Enter")), "Apply with nothing up: {tips:?}");

    update(&mut app, Message::Sketch(SketchMessage::Edit(true)));
    drag(&mut app, at(0.1, 0.5), at(0.9, 0.5));
    assert!(app.sketch.sketcher.editing(), "the line did not stay up in Edit");
    let tips = tips_of(|| app.sketch_bar());
    assert_eq!(tips.len(), Shape::ALL.len() + 5, "Apply and Drop: {tips:?}");
    assert!(tips.iter().any(|tip| tip.starts_with("Enter")), "{tips:?}");
    assert!(tips.iter().any(|tip| tip == "Escape"), "{tips:?}");

    // The sculpt brush's bar is its Stroke strip alone, Drawn and the three
    // lines, and none of the cut's (issue 390, `app/sketch_stroke.rs`).
    update(&mut app, Message::ToolChanged(Tool::Sculpt));
    let tips = tips_of(|| app.sketch_bar());
    assert_eq!(tips.len(), 1 + sketch::STROKE.shapes.len(), "the brush's bar: {tips:?}");
    assert!(!tips.iter().any(|tip| tip.starts_with("Enter")), "the cut's Apply: {tips:?}");
}

#[test]
fn part_s_line_has_edit_on_its_bar_and_the_ring_has_none() {
    let mut app = app();
    crate::app::cut_tests::take_up_part_with_a_line(&mut app);
    let tips = tips_of(|| app.sketch_bar());
    assert_eq!(tips.len(), 1, "Part's Line has Edit only: {tips:?}");
    update(&mut app, Message::Ring(RingMessage::Way(crate::app::CutWay::Ring)));
    assert!(app.rings(), "Part was not set to Ring");
    assert!(tips_of(|| app.sketch_bar()).is_empty(), "the ring drew the Line's bar");
}

/// Through is greyed, not hidden, where it does nothing and can do
/// something again: for a Line, and with Flip on.
#[test]
fn through_is_greyed_for_a_line_and_with_flip_on() {
    let mut app = cut_with(Shape::Line);
    // Greyed, it says which of the two it is greyed for.
    let said = |app: &Hani| {
        crate::ui::greyed_tips_drawn_by(|| app.sketch_bar())
            .into_iter()
            .map(|greyed| greyed.why)
            .collect::<Vec<_>>()
    };
    assert!(!app.through_is_live(), "Through is live for a Line");
    assert_eq!(said(&app), [why::A_LINE_GOES_THROUGH]);
    update(&mut app, Message::Sketch(SketchMessage::Shape(Shape::Freehand)));
    assert!(app.through_is_live(), "Through is greyed for Freehand");
    assert!(said(&app).is_empty());
    update(&mut app, Message::Sketch(SketchMessage::Flip(true)));
    assert!(!app.through_is_live(), "Through is live with Flip on");
    assert_eq!(said(&app), [why::THE_OUTSIDE_GOES_THROUGH]);
    // Flip is not kept: put the cut down and take it up, and it is off.
    update(&mut app, Message::ToolChanged(Tool::Sculpt));
    update(&mut app, Message::ToolChanged(Tool::Cut));
    assert!(!app.sketch.flip, "Flip outlived the cut");
    assert!(app.through_is_live());
}

// --- clicks and keys ------------------------------------------------------

/// A Polyline across the middle, ended by a double click on its last
/// point: it cuts, and takes its left, the top.
#[test]
fn a_polyline_ends_on_a_double_click_and_takes_its_left() {
    let mut app = cut_with(Shape::Polyline);
    let entries = app.history.stats().undo_entries;
    for point in [at(0.1, 0.5), at(0.5, 0.52), at(0.9, 0.5)] {
        click(&mut app, point);
    }
    assert!(app.sketch.sketcher.is_up(), "a click ended the polyline");
    assert!(!app.unsaved, "the polyline cut before it was ended");
    // The test build's clock stands still, so this is within the time.
    click(&mut app, at(0.9, 0.5) + Vector::new(2.0, 1.0));
    assert!(!app.sketch.sketcher.is_up(), "a double click did not end it: {}", app.status);
    assert_eq!(top_and_bottom(&app), (false, true), "{}", app.status);
    assert_eq!(app.history.stats().undo_entries, entries + 1, "one cut, one undo");
    assert!(app.status.contains("beside the Polyline"), "{}", app.status);
}

/// The same second click, later than a double click is: a point, and the
/// polyline stays up until Enter.
#[test]
fn a_slow_second_click_is_another_point() {
    let mut app = cut_with(Shape::Polyline);
    let then = web_time::Instant::now();
    app.sketch.clock = Some(then);
    for point in [at(0.1, 0.5), at(0.9, 0.5)] {
        click(&mut app, point);
    }
    app.sketch.clock = Some(then + sketch::DOUBLE_CLICK + Duration::from_millis(1));
    click(&mut app, at(0.9, 0.5));
    assert!(app.sketch.sketcher.is_up(), "a slow second click ended it");
    assert!(!app.unsaved);
    key(&mut app, Named::Enter);
    assert!(!app.sketch.sketcher.is_up(), "Enter did not end it");
    assert_eq!(top_and_bottom(&app), (false, true), "{}", app.status);
}

/// And one farther away than a double click is: another point.
#[test]
fn a_second_click_farther_than_the_slop_is_another_point() {
    let mut app = cut_with(Shape::Polyline);
    click(&mut app, at(0.1, 0.5));
    click(&mut app, at(0.5, 0.5));
    click(&mut app, at(0.5, 0.5) + Vector::new(sketch::DOUBLE_CLICK_PX + 1.0, 0.0));
    assert!(app.sketch.sketcher.is_up(), "a click past the slop ended it");
}

#[test]
fn backspace_takes_the_last_point_back() {
    let mut app = cut_with(Shape::Polyline);
    for point in [at(0.1, 0.5), at(0.5, 0.4), at(0.9, 0.5)] {
        click(&mut app, point);
    }
    // Away from the last point, so that the point following the pointer is
    // drawn before Backspace as well as after it.
    app.on_pointer(PointerEvent::Moved { position: at(0.7, 0.8), size: SIZE });
    let knots = app.sketch_drawing().expect("a polyline drawn").knots.len();
    key(&mut app, Named::Backspace);
    let after = app.sketch_drawing().expect("a polyline still drawn").knots.len();
    assert_eq!(after + 1, knots, "Backspace did not take a point back");
}

/// With Edit on, a Line stays up after its release, and Apply cuts it.
#[test]
fn with_edit_on_the_line_stays_up_until_it_is_applied() {
    let mut app = cut_with(Shape::Line);
    update(&mut app, Message::Sketch(SketchMessage::Edit(true)));
    drag(&mut app, at(0.1, 0.5), at(0.9, 0.5));
    assert!(app.sketch.sketcher.editing(), "the line did not stay up");
    assert!(!app.unsaved, "the line cut on its release with Edit on");
    assert_eq!(top_and_bottom(&app), (true, true));

    update(&mut app, Message::Sketch(SketchMessage::Apply));
    land_what_was_begun(&mut app);
    assert!(!app.sketch.sketcher.is_up(), "Apply left the line up");
    assert_eq!(top_and_bottom(&app), (false, true), "{}", app.status);
}

#[test]
fn enter_applies_the_line_up() {
    let mut app = cut_with(Shape::Line);
    update(&mut app, Message::Sketch(SketchMessage::Edit(true)));
    drag(&mut app, at(0.1, 0.5), at(0.9, 0.5));
    key(&mut app, Named::Enter);
    assert_eq!(top_and_bottom(&app), (false, true), "{}", app.status);
}

/// A knot of the line up, dragged: the line moves with it, and nothing is
/// cut until it is applied.
#[test]
fn a_knot_dragged_in_edit_moves_the_line() {
    let mut app = cut_with(Shape::Line);
    update(&mut app, Message::Sketch(SketchMessage::Edit(true)));
    drag(&mut app, at(0.1, 0.5), at(0.9, 0.5));
    let before = app.sketch_drawing().expect("the line up").line;
    drag(&mut app, at(0.9, 0.5), at(0.9, 0.3));
    let after = app.sketch_drawing().expect("the line still up").line;
    assert_ne!(before, after, "dragging the end moved nothing");
    assert!(app.sketch.sketcher.editing(), "dragging a knot applied the line");
    assert!(!app.unsaved);
}

/// Drop puts the line away and leaves the cut in hand.
#[test]
fn drop_puts_the_line_away_and_the_cut_stays_in_hand() {
    let mut app = cut_with(Shape::Line);
    update(&mut app, Message::Sketch(SketchMessage::Edit(true)));
    drag(&mut app, at(0.1, 0.5), at(0.9, 0.5));
    update(&mut app, Message::Sketch(SketchMessage::Drop));
    assert!(!app.sketch.sketcher.is_up(), "Drop left the line up");
    assert_eq!(app.tool, Tool::Cut, "Drop put the cut down");
    assert!(!app.unsaved, "Drop cut");
    assert_eq!(app.status, "cancelled the cut");
}

/// Escape drops what is up, then puts the tool down.
#[test]
fn escape_drops_the_sketch_and_then_puts_the_cut_down() {
    let mut app = cut_with(Shape::Polyline);
    click(&mut app, at(0.1, 0.5));
    click(&mut app, at(0.5, 0.5));
    escape(&mut app);
    assert!(!app.sketch.sketcher.is_up(), "Escape left the polyline");
    assert_eq!(app.tool, Tool::Cut, "the first Escape put the cut down");
    escape(&mut app);
    assert_ne!(app.tool, Tool::Cut, "the second Escape left the cut in hand");
    assert!(!app.unsaved);
}

/// Shift steps the Line's angle by 15 degrees: a drag a few degrees off
/// level is drawn level.
#[test]
fn shift_steps_the_line_level() {
    let mut app = cut_with(Shape::Line);
    press(&mut app, at(0.1, 0.5));
    app.shift = true;
    app.on_pointer(PointerEvent::Moved { position: at(0.9, 0.55), size: SIZE });
    let line = app.sketch_drawing().expect("a line drawn").line;
    let (first, last) = (line[0], line[line.len() - 1]);
    assert!((first.y - last.y).abs() < 1e-3, "Shift did not step it level: {first} to {last}");
    release(&mut app);
    app.shift = false;
    assert_eq!(top_and_bottom(&app), (false, true), "{}", app.status);
}

// --- out of order ---------------------------------------------------------

#[test]
fn a_release_with_no_press_does_nothing() {
    let mut app = cut_with(Shape::Polyline);
    release(&mut app);
    assert!(!app.sketch.sketcher.is_up());
    assert!(!app.unsaved);
    assert_eq!(app.tool, Tool::Cut);
}

/// A right press between the clicks of a polyline is the view's, and no
/// point of the polyline.
#[test]
fn a_right_press_mid_polyline_is_not_a_point() {
    let mut app = cut_with(Shape::Polyline);
    click(&mut app, at(0.1, 0.5));
    click(&mut app, at(0.5, 0.5));
    let knots = app.sketch_drawing().expect("a polyline drawn").knots.len();
    app.on_pointer(PointerEvent::Pressed {
        button: PointerButton::Right,
        position: at(0.8, 0.2),
        size: SIZE,
    });
    app.on_pointer(PointerEvent::Released { button: PointerButton::Right });
    assert!(app.sketch.sketcher.is_up(), "a right press dropped the polyline");
    let after = app.sketch_drawing().expect("a polyline still drawn").knots.len();
    assert!(after <= knots, "a right press placed a point: {knots} then {after}");
    assert!(!app.unsaved, "a right press cut");
}

/// A card opened mid-drag drops a line half drawn: nothing cut, nothing
/// left on the screen, and the release after it cuts nothing (issue 583).
/// What was placed before the drag stays: the points of a Polyline, which
/// Enter then cuts with, and a line up in Edit with the knot in hand.
#[test]
fn a_card_drops_a_drag_of_the_sketch_and_keeps_what_was_placed() {
    let pointer = |app: &mut Hani, event| update(app, Message::Pointer(event));
    let button = PointerButton::Left;
    let under_a_card = |app: &mut Hani| {
        update(app, Message::Preferences(PreferencesMessage::Opened));
        assert!(app.drag.is_none(), "a drag is still held under the card");
        pointer(app, PointerEvent::Released { button });
        update(app, Message::Preferences(PreferencesMessage::Closed));
        assert_eq!(top_and_bottom(app), (true, true), "the drag was applied: {}", app.status);
        assert_eq!(app.history.stats().undo_entries, 0);
    };
    let pressed = |x, y| PointerEvent::Pressed { button, position: at(x, y), size: SIZE };
    let to = |x, y| PointerEvent::Moved { position: at(x, y), size: SIZE };

    for shape in [Shape::Line, Shape::Freehand, Shape::Polyline] {
        let mut app = cut_with(shape);
        pointer(&mut app, pressed(0.1, 0.5));
        pointer(&mut app, to(0.5, 0.5));
        pointer(&mut app, to(0.9, 0.5));
        under_a_card(&mut app);
        assert!(app.sketch.sketcher.picture().is_none() || shape == Shape::Polyline);
        // And the next line is one of its own.
        update(&mut app, Message::Sketch(SketchMessage::Shape(Shape::Line)));
        drag(&mut app, at(0.1, 0.5), at(0.9, 0.5));
        assert_eq!(top_and_bottom(&app), (false, true), "{shape:?}: {}", app.status);
    }

    let mut app = cut_with(Shape::Polyline);
    click(&mut app, at(0.1, 0.5));
    click(&mut app, at(0.9, 0.5));
    pointer(&mut app, pressed(0.95, 0.9));
    pointer(&mut app, to(0.5, 0.9));
    under_a_card(&mut app);
    assert!(app.sketch.sketcher.picture().is_some(), "the points placed before were lost");

    let mut app = cut_with(Shape::Line);
    update(&mut app, Message::Sketch(SketchMessage::Edit(true)));
    drag(&mut app, at(0.1, 0.5), at(0.9, 0.5));
    assert!(app.sketch.sketcher.is_up(), "no line up in Edit");
    pointer(&mut app, pressed(0.9, 0.5));
    pointer(&mut app, to(0.9, 0.52));
    under_a_card(&mut app);
    assert!(app.sketch.sketcher.is_up(), "the line in Edit was lost with its knot");
    key(&mut app, Named::Enter);
    assert_eq!(top_and_bottom(&app), (false, true), "{}", app.status);
}

/// The projection switched mid-drag drops a sketch being drawn whole, the
/// points a Polyline has already with it: they were placed through the
/// projection that went.
#[test]
fn the_lens_thrown_mid_drag_drops_the_whole_sketch() {
    let mut app = cut_with(Shape::Polyline);
    click(&mut app, at(0.1, 0.5));
    click(&mut app, at(0.9, 0.5));
    let position = at(0.95, 0.9);
    let button = PointerButton::Left;
    let pressed = PointerEvent::Pressed { button, position, size: SIZE };
    update(&mut app, Message::Pointer(pressed));
    assert!(app.drag.is_some());
    update(&mut app, Message::Lens(crate::app::LensMessage::Perspective(false)));
    assert!(app.drag.is_none() && !app.sketch.sketcher.is_up(), "a sketch outlived its lens");
    update(&mut app, Message::Pointer(PointerEvent::Released { button }));
    assert!(!app.sketch.sketcher.is_up() && !app.unsaved);
}

/// A right press during the drag of a Line is ignored, and the release of
/// the left button cuts as it would have.
#[test]
fn a_right_press_mid_drag_is_ignored() {
    let mut app = cut_with(Shape::Line);
    press(&mut app, at(0.1, 0.5));
    app.on_pointer(PointerEvent::Moved { position: at(0.9, 0.5), size: SIZE });
    app.on_pointer(PointerEvent::Pressed {
        button: PointerButton::Right,
        position: at(0.9, 0.5),
        size: SIZE,
    });
    app.on_pointer(PointerEvent::Released { button: PointerButton::Right });
    release(&mut app);
    assert_eq!(top_and_bottom(&app), (false, true), "{}", app.status);
}

#[test]
fn another_tool_drops_the_sketch_up() {
    let mut app = cut_with(Shape::Line);
    update(&mut app, Message::Sketch(SketchMessage::Edit(true)));
    drag(&mut app, at(0.1, 0.5), at(0.9, 0.5));
    update(&mut app, Message::ToolChanged(Tool::Sculpt));
    assert!(!app.sketch.sketcher.is_up(), "the sketch outlived its tool");
    update(&mut app, Message::ToolChanged(Tool::Cut));
    assert!(!app.sketch.sketcher.is_up(), "the sketch came back with the tool");
    key(&mut app, Named::Enter);
    assert!(!app.unsaved, "a dropped sketch was applied");
}

#[test]
fn another_workspace_drops_the_sketch_up() {
    let mut app = cut_with(Shape::Line);
    update(&mut app, Message::Sketch(SketchMessage::Edit(true)));
    drag(&mut app, at(0.1, 0.5), at(0.9, 0.5));
    update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Transform)));
    assert!(!app.sketch.sketcher.is_up(), "the sketch outlived its workspace");
}

/// A sketch is never up with its tool out of hand, whatever is sent: the
/// cut's key twice, Part taken up, the cut taken up again.
#[test]
fn a_sketch_is_up_only_while_its_tool_is_in_hand() {
    let mut app = cut_with(Shape::Polyline);
    click(&mut app, at(0.1, 0.5));
    click(&mut app, at(0.5, 0.5));
    for message in [
        Message::ToolChanged(Tool::Cut),
        Message::ToolChanged(Tool::Cut),
        Message::Workspace(WorkspaceMessage::Chosen(Workspace::Transform)),
        Message::RailChosen(crate::app::Rail::Part),
        Message::ToolChanged(Tool::Cut),
    ] {
        update(&mut app, message);
        if app.sketch.sketcher.is_up() {
            let what = app.sketch.purpose.expect("a sketch up for nobody");
            assert!(app.sketch_fits(what), "a sketch for {what:?} up with {:?} in hand", app.tool);
        }
    }
}

/// Undo with a sketch up undoes the cut before it and leaves the sketch,
/// which is on the glass and not on the model.
#[test]
fn undo_leaves_the_sketch_up() {
    let mut app = cut_with(Shape::Line);
    drag(&mut app, at(0.1, 0.5), at(0.9, 0.5));
    assert_eq!(top_and_bottom(&app), (false, true));
    update(&mut app, Message::ToolChanged(Tool::Cut));
    update(&mut app, Message::Sketch(SketchMessage::Edit(true)));
    drag(&mut app, at(0.5, 0.1), at(0.5, 0.9));
    update(&mut app, Message::Undo);
    assert_eq!(top_and_bottom(&app), (true, true), "undo did not put the top back");
    assert!(app.sketch.sketcher.editing(), "undo dropped the sketch");
}

/// The sketch is kept in widget pixels, so turning the view with Edit on
/// leaves it where it was drawn.
#[test]
fn turning_the_view_leaves_the_sketch_where_it_was_drawn() {
    let mut app = cut_with(Shape::Line);
    update(&mut app, Message::Sketch(SketchMessage::Edit(true)));
    drag(&mut app, at(0.1, 0.5), at(0.9, 0.5));
    let before = app.sketch_drawing().expect("the line up").line;
    app.camera.yaw = 0.7;
    app.camera.distance *= 1.5;
    app.publish_camera();
    let after = app.sketch_drawing().expect("the line still up").line;
    assert_eq!(before, after, "the line moved with the view");
    key(&mut app, Named::Enter);
    assert!(app.unsaved, "the line up did not cut in the turned view: {}", app.status);
}

/// In a window that is not 800 by 600, a Line across the middle still
/// takes the top.
#[test]
fn a_line_in_another_window_takes_the_same_side() {
    let size = Vector::new(1280.0, 720.0);
    let mut app = cut_with(Shape::Line);
    app.on_pointer(PointerEvent::Moved { position: Vector::new(10.0, 10.0), size });
    app.on_pointer(PointerEvent::Pressed {
        button: PointerButton::Left,
        position: Vector::new(size.x * 0.1, size.y * 0.5),
        size,
    });
    app.on_pointer(PointerEvent::Moved { position: Vector::new(size.x * 0.9, size.y * 0.5), size });
    release(&mut app);
    assert_eq!(top_and_bottom(&app), (false, true), "{}", app.status);
}

// --- open lines that turn on themselves -----------------------------------

/// A drag through `points`, with the cut's shape Freehand.
fn freehand(app: &mut Hani, points: &[Vector]) {
    press(app, points[0]);
    for point in &points[1..] {
        app.on_pointer(PointerEvent::Moved { position: *point, size: SIZE });
    }
    release(app);
}

/// A closed Polyline that encloses less than 4 square voxels where it lies
/// is refused, with its own sentence, and nothing changes. The triangle is
/// 8 by 5 px, 20 square px (arithmetic). Looking straight down at the ball
/// its front is 60 mm from the eye, where a pixel is 2 * 60 * tan 22.5 /
/// 600 = 0.083 mm: 0.14 square mm, 2.2 square voxels of 0.25 mm. No two
/// clicks in a row are within the 6 px of a double click.
#[test]
fn a_closed_shape_smaller_than_the_voxel_grid_is_refused() {
    let mut app = cut_with(Shape::Polyline);
    let middle = Vector::new(SIZE.x / 2.0, SIZE.y / 2.0);
    let corners = [Vector::new(0.0, 0.0), Vector::new(8.0, 0.0), Vector::new(4.0, 5.0)];
    for corner in corners.iter().chain([&corners[0]]) {
        click(&mut app, middle + *corner);
    }
    assert!(!app.sketch.sketcher.is_up(), "the click on the first point did not close it");
    assert!(!app.unsaved, "a shape smaller than a voxel cut: {}", app.status);
    assert!(app.status.contains("encloses less than the voxel grid"), "{}", app.status);
}

/// A closed loop lands where it was drawn on the surface under it, not at
/// the depth of the view's target. Looking at the ball down its z axis, a
/// circle of 120 px about the middle meets the surface near z = 28 mm, 62
/// mm from the eye, where a pixel is 2 * 62 * tan 22.5 / 600 = 0.086 mm: a
/// hole about 10.3 mm round (arithmetic). Anchored at the target, 90 mm
/// away, it would be 14.9 mm. A point 8 mm off the axis goes and one 12.5
/// mm off stays, at a depth inside the ball.
#[test]
fn a_closed_loop_lands_where_it_was_drawn_on_the_surface() {
    let mut app = cut_with(Shape::Freehand);
    update(&mut app, Message::Sketch(SketchMessage::Through(true)));
    let middle = Vector::new(SIZE.x / 2.0, SIZE.y / 2.0);
    let round = |step: usize| {
        let angle = std::f32::consts::TAU * step as f32 / 64.0;
        middle + Vector::new(angle.cos(), angle.sin()) * 120.0
    };
    press(&mut app, round(0));
    for step in 1..=64 {
        app.on_pointer(PointerEvent::Moved { position: round(step), size: SIZE });
    }
    release(&mut app);
    assert!(app.unsaved, "the loop cut nothing: {}", app.status);
    let volume = app.doc.active_volume();
    for angle in [0.0_f32, 1.0, 2.0, 3.0, 4.0, 5.0] {
        let way = Vec3::new(angle.cos(), angle.sin(), 0.0);
        let (inner, outer) = (way * 8.0 + Vec3::Z * 20.0, way * 12.5 + Vec3::Z * 20.0);
        assert!(volume.sample_world(inner) > 0.0, "{inner}: inside the loop, and left");
        assert!(volume.sample_world(outer) < 0.0, "{outer}: outside the loop, and taken");
    }
}

/// A spiral, a U whose ends face each other, and a line that crosses
/// where its end is carried on: each cuts or says why, and none stops the
/// application.
#[test]
fn an_open_line_that_turns_on_itself_cuts_or_says_why() {
    let centre = centre_of_viewport();
    let spiral: Vec<Vector> = (0..=90)
        .map(|step| {
            let turn = step as f32 / 30.0 * std::f32::consts::TAU;
            let reach = 20.0 + step as f32 * 2.0;
            centre + Vector::new(turn.cos() * reach, turn.sin() * reach)
        })
        .collect();
    // Down, across and up, the ends turned in to face each other.
    let mut u: Vec<Vector> = (0..=20).map(|step| at(0.3, 0.2 + step as f32 * 0.025)).collect();
    u.extend((0..=20).map(|step| at(0.3 + step as f32 * 0.02, 0.7)));
    u.extend((0..=20).map(|step| at(0.7, 0.7 - step as f32 * 0.025)));
    u.extend((0..=8).map(|step| at(0.7 - step as f32 * 0.02, 0.2)));
    // Across, back over its own start, and on.
    let crossing: Vec<Vector> =
        [at(0.2, 0.5), at(0.6, 0.5), at(0.6, 0.3), at(0.3, 0.3), at(0.3, 0.8)]
            .windows(2)
            .flat_map(|pair| {
                (0..12).map(move |step| pair[0] + (pair[1] - pair[0]) * (step as f32 / 12.0))
            })
            .collect();
    for (name, points) in [("spiral", spiral), ("U", u), ("crossing", crossing)] {
        let mut app = cut_with(Shape::Freehand);
        freehand(&mut app, &points);
        assert!(
            app.status.starts_with("cut ") || app.status.contains("cancelled"),
            "{name}: {}",
            app.status
        );
        assert!(!app.sketch.sketcher.is_up(), "{name}: the line was left up");
    }
}

/// A closed loop round the whole ball with Through off: the cap is past
/// the ball's back, so the whole of it goes, and the cut says how deep.
#[test]
fn a_loop_round_the_whole_ball_takes_the_whole_ball() {
    let mut app = cut_with(Shape::Freehand);
    let centre = centre_of_viewport();
    let reach = SIZE.y * 0.48;
    let mut points: Vec<Vector> = (0..48)
        .map(|step| {
            let turn = step as f32 / 48.0 * std::f32::consts::TAU;
            centre + Vector::new(turn.cos() * reach, turn.sin() * reach)
        })
        .collect();
    points.push(points[0]);
    freehand(&mut app, &points);
    assert!(app.status.starts_with("cut "), "{}", app.status);
    let volume = app.doc.active_volume();
    for probe in [
        Vec3::ZERO,
        Vec3::new(0.0, 0.0, -crate::app::MODEL_RADIUS_MM + 2.0),
        Vec3::new(0.0, 20.0, 0.0),
    ] {
        assert!(volume.sample_world(probe) > 0.0, "{probe} survived: {}", app.status);
    }
}

// --- Part's Line ------------------------------------------------------------

/// Part's Line with Edit on stays up, and Enter parts along it.
#[test]
fn part_s_line_with_edit_parts_on_enter() {
    let mut app = app();
    crate::app::cut_tests::take_up_part_with_a_line(&mut app);
    update(&mut app, Message::Sketch(SketchMessage::PartEdit(true)));
    drag(&mut app, at(0.1, 0.5), at(0.9, 0.5));
    assert!(app.sketch.sketcher.editing(), "Part's line did not stay up");
    assert_eq!(app.doc.body_count(), 1, "Part's line parted with Edit on");
    key(&mut app, Named::Enter);
    assert!(app.status.starts_with("parted "), "{}", app.status);
    assert_eq!(app.doc.body_count(), 2);
}

/// A Part sketch is a Line, whatever the cut's shape is.
#[test]
fn part_s_line_is_a_line_whatever_the_cut_draws() {
    let mut app = app();
    update(&mut app, Message::Sketch(SketchMessage::Shape(Shape::Polyline)));
    crate::app::cut_tests::take_up_part_with_a_line(&mut app);
    drag(&mut app, at(0.1, 0.5), at(0.9, 0.5));
    assert!(app.status.starts_with("parted "), "{}", app.status);
}

/// **A tool or a shape changed in the middle of a drag drops the sketch**
/// (issue 406): nothing is cut, no drag is left, and the release and Enter
/// after it do nothing. With Edit on and off.
#[test]
fn a_change_of_tool_or_shape_mid_drag_drops_the_sketch() {
    let changes = [
        ("tool", Message::ToolChanged(Tool::Sculpt)),
        ("mask", Message::ToolChanged(Tool::Mask)),
        ("shape", Message::Sketch(SketchMessage::Shape(Shape::Freehand))),
        ("workspace", Message::Workspace(WorkspaceMessage::Chosen(Workspace::Transform))),
    ];
    for (case, change) in changes {
        for edit in [false, true] {
            let mut app = cut_with(Shape::Line);
            update(&mut app, Message::Sketch(SketchMessage::Edit(edit)));
            press(&mut app, at(0.1, 0.5));
            move_to(&mut app, at(0.6, 0.5));
            assert!(app.drag.is_some(), "{case}: no drag");
            update(&mut app, change.clone());
            assert!(app.drag.is_none(), "{case}, edit {edit}: the drag went on");
            assert!(!app.sketch.sketcher.is_up(), "{case}, edit {edit}: the sketch stayed");
            move_to(&mut app, at(0.9, 0.5));
            release(&mut app);
            key(&mut app, Named::Enter);
            assert_eq!(top_and_bottom(&app), (true, true), "{case}, edit {edit}: cut");
            assert_eq!(app.history.stats().undo_entries, 0, "{case}, edit {edit}");
        }
    }
}

/// Nor does a point of a Polyline being dragged in Edit outlive its tool.
#[test]
fn a_knot_held_as_the_tool_changes_goes_with_its_sketch() {
    let mut app = cut_with(Shape::Line);
    update(&mut app, Message::Sketch(SketchMessage::Edit(true)));
    drag(&mut app, at(0.1, 0.5), at(0.9, 0.5));
    press(&mut app, at(0.1, 0.5));
    move_to(&mut app, at(0.1, 0.3));
    update(&mut app, Message::ToolChanged(Tool::Mask));
    assert!(app.drag.is_none() && !app.sketch.sketcher.is_up());
    release(&mut app);
    assert!(!app.unsaved, "{}", app.status);
}

/// A ring being drawn goes with Part, and proposes nothing at its release.
#[test]
fn a_ring_half_drawn_goes_with_its_tool() {
    let mut app = cut_with(Shape::Line);
    update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Transform)));
    update(&mut app, Message::RailChosen(crate::app::Rail::Part));
    update(&mut app, Message::Ring(RingMessage::Way(crate::app::ring_cut::CutWay::Ring)));
    assert!(app.rings(), "Part does not ring");
    press(&mut app, at(0.5, 0.5));
    move_to(&mut app, at(0.6, 0.5));
    assert!(app.drag.is_some(), "no ring is drawn");
    update(&mut app, Message::ToolChanged(Tool::Sculpt));
    assert!(app.drag.is_none(), "the drag outlived the ring's tool");
    release(&mut app);
    assert!(app.ring_cut.proposal.is_none());
}
