// SPDX-License-Identifier: AGPL-3.0-only

//! What `Hani::takes` greys is unread, to the bit (issue 443): each case
//! sets a control the tool in hand is said not to read, makes the same
//! gesture with it set one way and the other, and finds the body the same
//! bit for bit. Each also makes the gesture with a tool that does read the
//! control and finds the two differ, so that the fixture could tell.
//!
//! And what is greyed keeps its value, is drawn with it, and is live again
//! under the next tool that reads it; and a key that would change it is
//! refused.

use hani_core::brush::BrushKind;
use hani_core::{MirrorAxis, PatternKind};
use iced::Vector;

use super::super::test_support::{
    SIZE, app, centre_of_viewport, key_down, mask_bytes, painted_cells, same_field, update,
};
use super::super::{Hani, Tool};
use super::{Heeds, State};
use crate::app::{
    BrushMessage, LayersMessage, MeasureMessage, PaintTouch, PaintTouchMessage, PaintingMessage,
    StudioMessage, Workspace, WorkspaceMessage,
};
use crate::message::{Message, PointerButton, PointerEvent};
use crate::tablet::PenState;

/// A short stroke from `aside` pixels right of the middle, by the
/// pointer's messages, through `update`'s guards as a person's goes.
fn stroke(app: &mut Hani, aside: f32) {
    stroke_held(app, aside, None);
}

/// [`stroke`], with the pen held as `pen` says before each move where it
/// is given, as the tablet's reader sends it.
fn stroke_held(app: &mut Hani, aside: f32, pen: Option<PenState>) {
    let from = centre_of_viewport() + Vector::new(aside, 0.0);
    let moved = |at: Vector| Message::Pointer(PointerEvent::Moved { position: at, size: SIZE });
    let held = |app: &mut Hani| {
        if let Some(pen) = pen {
            update(app, Message::PenSample(pen));
        }
    };
    held(app);
    update(app, moved(from));
    held(app);
    update(
        app,
        Message::Pointer(PointerEvent::Pressed {
            button: PointerButton::Left,
            position: from,
            size: SIZE,
        }),
    );
    for step in 1..=4 {
        held(app);
        update(app, moved(from + Vector::new(6.0 * step as f32, -2.0 * step as f32)));
    }
    update(app, Message::Pointer(PointerEvent::Released { button: PointerButton::Left }));
}

/// A press and a release where the pointer is, `aside` pixels right of
/// the middle: a stamp, a Fill, or the airbrush's first sixtieth of a
/// second.
fn press_once(app: &mut Hani, aside: f32) {
    let at = centre_of_viewport() + Vector::new(aside, 0.0);
    update(app, Message::Pointer(PointerEvent::Moved { position: at, size: SIZE }));
    update(
        app,
        Message::Pointer(PointerEvent::Pressed {
            button: PointerButton::Left,
            position: at,
            size: SIZE,
        }),
    );
    update(app, Message::Pointer(PointerEvent::Released { button: PointerButton::Left }));
}

fn sculpting(kind: BrushKind) -> Hani {
    let mut app = app();
    app.page = None;
    update(&mut app, Message::Brush(BrushMessage::Kind(kind)));
    app
}

fn painting(touch: PaintTouch) -> Hani {
    let mut app = app();
    app.page = None;
    update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Paint)));
    update(&mut app, Message::PaintTouch(PaintTouchMessage::Chosen(touch)));
    app
}

/// A brush that levels to a plane, Flatten and Clay, stroked with the pen
/// upright and leaning, gives the same body to the bit: it takes no lean
/// (`Hani::stroke_lean`), as `reads` says. Draw, which the lean steers,
/// does not.
#[test]
fn a_brush_that_levels_reads_no_tilt() {
    let stroked = |kind: BrushKind, tilt: glam::Vec2| {
        let mut app = sculpting(kind);
        let pen = PenState { in_proximity: true, pressure: 1.0, eraser: false, tilt };
        stroke_held(&mut app, 0.0, Some(pen));
        app
    };
    let leaning = glam::Vec2::new(0.8, 0.0);
    for kind in [BrushKind::Flatten, BrushKind::Clay] {
        assert_eq!(sculpting(kind).takes().tilt.heeds, Heeds::Refused, "{kind:?}'s tilt");
        let upright = stroked(kind, glam::Vec2::ZERO);
        let leant = stroked(kind, leaning);
        assert!(same_field(&upright, &leant), "{kind:?} read the tilt");
    }
    let upright = stroked(BrushKind::Draw, glam::Vec2::ZERO);
    let leant = stroked(BrushKind::Draw, leaning);
    assert!(!same_field(&upright, &leant), "the fixture cannot see a tilt");
}

/// The mask's stroke with the pen upright and leaning: the same mask to the
/// bit with no pattern chosen, when the description refuses the tilt, and
/// not the same with one, which the lean turns, when it heeds it.
#[test]
fn the_mask_reads_the_tilt_for_its_pattern_alone() {
    let masked = |pattern: PatternKind, tilt: glam::Vec2| {
        let mut app = sculpting(BrushKind::Draw);
        update(&mut app, Message::ToolChanged(Tool::Mask));
        update(&mut app, Message::Brush(BrushMessage::Radius(6.0)));
        update(&mut app, Message::Brush(BrushMessage::Pattern(pattern)));
        let heeds = if pattern == PatternKind::None { Heeds::Refused } else { Heeds::Heeded };
        assert_eq!(app.takes().tilt.heeds, heeds, "the mask's tilt with {pattern:?}");
        let pen = PenState { in_proximity: true, pressure: 1.0, eraser: false, tilt };
        stroke_held(&mut app, 0.0, Some(pen));
        mask_bytes(&app)
    };
    let leaning = glam::Vec2::new(0.8, 0.0);
    let [plain, scales] = [PatternKind::None, PatternKind::Scales]
        .map(|pattern| [glam::Vec2::ZERO, leaning].map(|tilt| masked(pattern, tilt)));
    assert!(plain[0] == plain[1], "the mask read the tilt with no pattern");
    assert!(scales[0] != scales[1], "the fixture cannot see a tilt");
}

/// The eyedropper armed: the brush's controls are greyed on every surface
/// and say that the next press takes a colour, S and `]` are refused, and
/// after that press all is live as it was. Shift, which would make the
/// press a Smooth stroke, leaves it the eyedropper's.
#[test]
fn an_armed_eyedropper_has_the_press_until_it_takes_a_colour() {
    use super::super::test_support::drag_holding;
    use super::{Greyable, ToolInHand, why};
    let mut app = painting(PaintTouch::Loaded);
    let (before, radius) = (app.takes(), app.brush.radius);
    update(&mut app, Message::Painting(PaintingMessage::PickArmed));
    for shift in [true, false] {
        let held = PointerEvent::Modifiers { shift, control: false, alt: false };
        update(&mut app, Message::Pointer(held));
        assert_eq!(app.tool_in_hand(), ToolInHand::Picking, "Shift {shift}");
    }
    for control in Greyable::ALL {
        // The colour is the eyedropper's to set, and Through no brush's.
        if !matches!(control, Greyable::Colour | Greyable::Through) {
            assert_eq!(app.why_greyed(control), why::PICKS_A_COLOUR, "{control:?}");
        }
    }
    let on = app.takes().radius.number.on;
    assert_eq!([on.bar, on.card, on.dock], [State::Greyed; 3], "the radius");
    key_down(&mut app, "]");
    drag_holding(&mut app, "s");
    assert_eq!(app.brush.radius, radius, "a key sized the brush under the eyedropper");
    press_once(&mut app, 0.0);
    assert!(painted_cells(&app).is_empty(), "the press painted");
    assert!(app.takes() == before, "the brush did not come back as it was");
}

/// Move, with a pattern chosen and with none: the pattern is greyed on the
/// card and in the dock, and a stroke moves the body the same, to the bit.
/// Draw with the same pattern does not.
#[test]
fn move_reads_no_pattern() {
    let stroked = |kind: BrushKind, pattern: PatternKind| {
        let mut app = sculpting(kind);
        update(&mut app, Message::Brush(BrushMessage::Pattern(pattern)));
        if kind == BrushKind::Move {
            let on = app.takes().pattern.choice.on;
            assert_eq!((on.card, on.dock), (State::Greyed, State::Greyed), "Move's pattern");
        }
        stroke(&mut app, 0.0);
        app
    };
    let plain = stroked(BrushKind::Move, PatternKind::None);
    let patterned = stroked(BrushKind::Move, PatternKind::Scales);
    assert!(same_field(&plain, &patterned), "Move read the pattern");
    let drawn = stroked(BrushKind::Draw, PatternKind::None);
    let drawn_scales = stroked(BrushKind::Draw, PatternKind::Scales);
    assert!(!same_field(&drawn, &drawn_scales), "the fixture cannot see a pattern");
}

/// The airbrush reads the mirrors (issue 448): they are live on the bar, X
/// is heeded, and a press on one side lays on both, each the other's image to
/// the bit.
#[test]
fn the_airbrush_is_mirrored() {
    let mut app = painting(PaintTouch::Airbrush);
    assert_eq!(app.takes().symmetry.on.bar, State::Live, "the airbrush's mirrors");
    key_down(&mut app, "x");
    assert!(app.symmetry_settings().axis(MirrorAxis::X), "X was refused");
    press_once(&mut app, 60.0);
    let laid = painted_cells(&app);
    assert!(laid.iter().any(|(at, _)| at.x > 0), "nothing was sprayed");
    let paint = app.doc.active_volume().paint();
    for (at, rgba) in laid {
        assert_eq!(paint.at(at * glam::IVec3::new(-1, 1, 1)), rgba, "the image of {at}");
    }
}

/// A layer that is locked or hidden takes no paint of any touch, and each is
/// told so in the same words (issue 448).
#[test]
fn every_touch_is_refused_by_a_locked_or_hidden_layer() {
    for touch in PaintTouch::ALL {
        for (hidden, said) in [(false, "is locked"), (true, "is hidden")] {
            let mut app = painting(PaintTouch::Loaded);
            stroke(&mut app, 0.0);
            update(&mut app, Message::PaintTouch(PaintTouchMessage::Chosen(touch)));
            // A wash has a layer of its own, and it is the active one.
            let layers = app.doc.active_volume().layers();
            let (active, many) = (layers.active(), layers.len());
            let refuse = if hidden { LayersMessage::Shown } else { LayersMessage::Locked };
            update(&mut app, Message::Layers(refuse(active)));
            let before = painted_cells(&app);
            stroke(&mut app, 10.0);
            assert!(app.status.contains(said), "{touch:?} said {}", app.status);
            assert_eq!(app.doc.active_volume().layers().len(), many, "{touch:?} made a layer");
            assert!(painted_cells(&app) == before, "{touch:?} painted a layer that {said}");
        }
    }
}

/// A Fill at two radii: the radius is greyed on every surface, `]` is
/// refused, and the flood lays the same paint, to the bit. The loaded
/// brush's stroke at the two radii does not.
#[test]
fn a_fill_reads_no_radius() {
    let laid = |touch: PaintTouch, radius: f32| {
        let mut app = painting(PaintTouch::Loaded);
        update(&mut app, Message::Brush(BrushMessage::Radius(radius)));
        update(&mut app, Message::PaintTouch(PaintTouchMessage::Chosen(touch)));
        if touch == PaintTouch::Fill {
            let on = app.takes().radius.number.on;
            assert_eq!([on.bar, on.card, on.dock], [State::Greyed; 3], "a Fill's radius");
            key_down(&mut app, "]");
            assert_eq!(app.brush.radius, radius, "] was heeded under a Fill");
            press_once(&mut app, 0.0);
        } else {
            stroke(&mut app, 0.0);
        }
        painted_cells(&app)
    };
    let small = laid(PaintTouch::Fill, 2.0);
    assert!(!small.is_empty(), "the Fill laid nothing");
    assert_eq!(small, laid(PaintTouch::Fill, 6.0), "a Fill read the radius");
    assert_ne!(
        laid(PaintTouch::Loaded, 2.0),
        laid(PaintTouch::Loaded, 6.0),
        "the fixture is blind"
    );
}

/// A stamp set down once (Along 0), at two strengths and two radii: the
/// radius and the strength are greyed on every surface, S, U and the
/// brackets are refused, and the stamp, sized by its drag, is the same to
/// the bit. Draw dragged the same way at the two strengths, and at the two
/// radii, is not.
#[test]
fn a_single_stamp_reads_no_strength_and_no_radius() {
    let dragged = |stamp: bool, strength: f32, radius: f32| {
        let mut app = sculpting(BrushKind::Draw);
        update(&mut app, Message::Brush(BrushMessage::Strength(strength)));
        update(&mut app, Message::Brush(BrushMessage::Radius(radius)));
        if stamp {
            update(&mut app, Message::Studio(StudioMessage::StampToggled(true)));
            update(&mut app, Message::Studio(StudioMessage::StampAlongChanged(0.0)));
            assert!(app.stamping(), "no stamp in hand");
            let takes = app.takes();
            let (radius, weight) = (takes.radius.number.on, takes.weight.number.on);
            assert_eq!([radius.bar, radius.card, radius.dock], [State::Greyed; 3], "the radius");
            assert_eq!([weight.bar, weight.card, weight.dock], [State::Greyed; 3], "the strength");
            let before = app.brush.radius;
            key_down(&mut app, "]");
            key_down(&mut app, "[");
            super::super::test_support::drag_holding(&mut app, "s");
            assert_eq!(app.brush.radius, before, "a key sized a stamp set down once");
            super::super::test_support::drag_holding(&mut app, "u");
            assert_eq!(app.brush.strength, strength, "U weighed a stamp set down once");
        }
        stroke(&mut app, 0.0);
        app
    };
    let light = dragged(true, 0.2, 2.0);
    assert!(!same_field(&light, &app()), "the stamp laid nothing");
    assert!(same_field(&light, &dragged(true, 0.7, 2.0)), "the stamp read the strength");
    assert!(same_field(&light, &dragged(true, 0.2, 4.0)), "the stamp read the radius");
    assert!(!same_field(&dragged(false, 0.2, 2.0), &dragged(false, 0.7, 2.0)), "blind to strength");
    assert!(!same_field(&dragged(false, 0.2, 2.0), &dragged(false, 0.2, 4.0)), "blind to radius");
}

/// Move with Stamp set: Stamp is greyed in the dock and still on, and
/// Move's stroke is Move's, to the bit the same as with Stamp off (the
/// lead's second decision: a stroke must not become a stamp). Choosing a
/// brush puts Stamp away, so the fixture sets it after, as a message from
/// elsewhere would. Draw's stroke with Stamp on is not Draw's without.
#[test]
fn move_with_stamp_set_strokes_and_does_not_stamp() {
    let stroked = |kind: BrushKind, stamp: bool| {
        let mut app = sculpting(kind);
        update(&mut app, Message::Studio(StudioMessage::StampToggled(stamp)));
        assert_eq!(app.studio.stamp_on, stamp, "Stamp's state was not kept");
        if kind == BrushKind::Move {
            assert_eq!(app.takes().stamp.on.dock, State::Greyed, "Stamp under Move");
            assert!(!app.stamping(), "Move stamps");
        }
        stroke(&mut app, 0.0);
        app
    };
    assert!(same_field(&stroked(BrushKind::Move, true), &stroked(BrushKind::Move, false)));
    assert!(!same_field(&stroked(BrushKind::Draw, true), &stroked(BrushKind::Draw, false)));
}

/// A preset chosen while Measure greys the brush: its strength is taken
/// and kept, drawn greyed with its value, and live with it again when
/// Measure is put down.
#[test]
fn a_preset_chosen_under_a_greying_tool_is_kept_greyed_and_live_again() {
    let mut app = sculpting(BrushKind::Draw);
    let crease = super::super::presets::core()
        .iter()
        .position(|preset| preset.name == "Fine crease")
        .expect("Fine crease came with the application");
    let strength = super::super::presets::core()[crease].strength.expect("a strength of its own");
    update(&mut app, Message::Brush(BrushMessage::Strength(0.05)));
    assert_ne!(app.brush.strength, strength, "the fixture's strength is the preset's");
    update(&mut app, Message::Measure(MeasureMessage::Armed(true)));
    assert_eq!(app.takes().weight.number.on.bar, State::Greyed, "Strength under Measure");
    update(&mut app, Message::Studio(StudioMessage::PresetChosen(crease)));
    assert!(app.measure.armed, "choosing a preset put Measure down");
    assert_eq!(app.brush.strength, strength, "the preset's strength was not taken");
    let drawn = crate::ui::numbers_drawn_by(|| app.context_bar_items());
    let weight = drawn.iter().find(|number| number.key == super::super::context::STRENGTH_KEY);
    assert!(weight.is_some_and(|number| number.greyed), "Strength not drawn greyed: {drawn:?}");
    update(&mut app, Message::Measure(MeasureMessage::Armed(false)));
    assert_eq!(app.tool, Tool::Sculpt);
    assert_eq!(app.takes().weight.number.on.bar, State::Live, "Strength after Measure");
    assert_eq!(app.brush.strength, strength, "the preset's strength was lost");
}
