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

use super::super::test_support::{SIZE, app, centre_of_viewport, key_down, same_field, update};
use super::super::{Hani, Tool};
use super::{Heeds, State};
use crate::message::{
    MeasureMessage, Message, PaintTouch, PointerButton, PointerEvent, StudioMessage, Workspace,
};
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

/// Every voxel of the active body that holds paint, with where it is.
fn paint_bits(app: &Hani) -> Vec<(glam::IVec3, hani_core::paint::field::Rgba)> {
    let volume = app.doc.active_volume();
    let mut coords: Vec<hani_core::BrickCoord> = volume.brick_coords().collect();
    coords.sort_by_key(|coord| (coord.0.z, coord.0.y, coord.0.x));
    let dim = hani_core::BRICK_DIM as i32;
    let mut paint = Vec::new();
    for coord in coords {
        let origin = coord.origin();
        for index in 0..dim * dim * dim {
            let cell =
                origin + glam::IVec3::new(index % dim, (index / dim) % dim, index / (dim * dim));
            let rgba = volume.paint().at(cell);
            if rgba != hani_core::paint::field::BARE {
                paint.push((cell, rgba));
            }
        }
    }
    paint
}

fn sculpting(kind: BrushKind) -> Hani {
    let mut app = app();
    app.welcome = false;
    update(&mut app, Message::BrushKindChanged(kind));
    app
}

fn painting(touch: PaintTouch) -> Hani {
    let mut app = app();
    app.welcome = false;
    update(&mut app, Message::WorkspaceChosen(Workspace::Paint));
    update(&mut app, Message::PaintTouchChosen(touch));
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

/// Move, with a pattern chosen and with none: the pattern is greyed on the
/// card and in the dock, and a stroke moves the body the same, to the bit.
/// Draw with the same pattern does not.
#[test]
fn move_reads_no_pattern() {
    let stroked = |kind: BrushKind, pattern: PatternKind| {
        let mut app = sculpting(kind);
        update(&mut app, Message::PatternChanged(pattern));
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

/// The airbrush with the X mirror on and off: the mirror planes are greyed
/// on the bar, X is refused, and a press lays the same paint, to the bit.
/// The loaded brush's stroke with the same mirror does not.
#[test]
fn the_airbrush_reads_no_mirror() {
    let sprayed = |touch: PaintTouch, mirrored: bool| {
        let mut app = painting(PaintTouch::Loaded);
        if mirrored {
            update(&mut app, Message::SymmetryAxisToggled(MirrorAxis::X));
            assert!(app.symmetry_settings().axis(MirrorAxis::X), "X did not go on");
        }
        update(&mut app, Message::PaintTouchChosen(touch));
        if touch == PaintTouch::Airbrush {
            assert_eq!(app.takes().symmetry.on.bar, State::Greyed, "the airbrush's mirrors");
            key_down(&mut app, "x");
            assert_eq!(app.symmetry_settings().axis(MirrorAxis::X), mirrored, "X was heeded");
            press_once(&mut app, 60.0);
        } else {
            stroke(&mut app, 60.0);
        }
        paint_bits(&app)
    };
    let alone = sprayed(PaintTouch::Airbrush, false);
    assert!(!alone.is_empty(), "the airbrush laid nothing");
    assert_eq!(alone, sprayed(PaintTouch::Airbrush, true), "the airbrush was mirrored");
    let loaded = sprayed(PaintTouch::Loaded, false);
    assert_ne!(loaded, sprayed(PaintTouch::Loaded, true), "the fixture cannot see a mirror");
}

/// A Fill at two radii: the radius is greyed on every surface, `]` is
/// refused, and the flood lays the same paint, to the bit. The loaded
/// brush's stroke at the two radii does not.
#[test]
fn a_fill_reads_no_radius() {
    let laid = |touch: PaintTouch, radius: f32| {
        let mut app = painting(PaintTouch::Loaded);
        update(&mut app, Message::BrushRadiusChanged(radius));
        update(&mut app, Message::PaintTouchChosen(touch));
        if touch == PaintTouch::Fill {
            let on = app.takes().radius.number.on;
            assert_eq!([on.bar, on.card, on.dock], [State::Greyed; 3], "a Fill's radius");
            key_down(&mut app, "]");
            assert_eq!(app.brush.radius, radius, "] was heeded under a Fill");
            press_once(&mut app, 0.0);
        } else {
            stroke(&mut app, 0.0);
        }
        paint_bits(&app)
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
        update(&mut app, Message::BrushStrengthChanged(strength));
        update(&mut app, Message::BrushRadiusChanged(radius));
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
    assert!(same_field(&light, &dragged(true, 0.9, 2.0)), "the stamp read the strength");
    assert!(same_field(&light, &dragged(true, 0.2, 4.0)), "the stamp read the radius");
    assert!(!same_field(&dragged(false, 0.2, 2.0), &dragged(false, 0.9, 2.0)), "blind to strength");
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
    update(&mut app, Message::BrushStrengthChanged(0.05));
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
