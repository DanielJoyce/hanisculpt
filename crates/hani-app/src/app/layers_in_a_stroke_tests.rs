// SPDX-License-Identifier: AGPL-3.0-only

//! A stroke keeps the layer it was pressed on (issue 684): while one is
//! held, LAYERS changes nothing and says so, and the stroke goes on to its
//! release as one undo entry. Driven by the application's messages and
//! pointer events, on a small ball with three layers.
//!
//! Before it, a message of LAYERS ended the stroke under the pen and then
//! changed the layers; and the handler itself, reached past that guard,
//! moved the paint out from under the stroke's record, so that an undo put
//! the bricks of one layer into another.

use super::layers::IN_A_STROKE;
use super::row_tests::{CENTRE, drag, held, line, moved, released};
use super::test_support::{update, with_ball};
use super::*;
use crate::message::{LayersMessage, PaintTouch, PaintingMessage, RackMessage, Workspace};
use hani_core::paint::layers::{Blend, LayerId, LayerMeta};
use hani_core::testing::painted_cells;

/// The stack whole: what each layer is and the paint it holds, and which
/// one is in hand.
#[derive(Debug, Clone, PartialEq)]
struct Stack {
    metas: Vec<LayerMeta>,
    active: LayerId,
    paint: Vec<Vec<(glam::IVec3, [u8; 4])>>,
}

fn stack(app: &Hani) -> Stack {
    let volume = app.doc.active_volume();
    Stack {
        metas: volume.layers().metas(),
        active: volume.layers().active_id(),
        paint: volume.layer_fields().iter().map(|field| painted_cells(volume, field)).collect(),
    }
}

/// Which layers there are, how each is set and which is in hand: what
/// LAYERS shows.
fn shown(app: &Hani) -> (Vec<LayerMeta>, LayerId) {
    let layers = app.doc.active_volume().layers();
    (layers.metas(), layers.active_id())
}

fn colour(app: &mut Hani, colour: [u8; 3]) {
    update(app, Message::Painting(PaintingMessage::Colour(colour)));
}

fn shift(app: &mut Hani, down: bool) {
    let event = PointerEvent::Modifiers { shift: down, control: false, alt: false };
    update(app, Message::Pointer(event));
}

/// Three layers, each coated in a colour of its own, the middle one in hand
/// and the paint brush with a fourth colour on it.
fn three_layers() -> Hani {
    let mut app = with_ball(8.0);
    update(&mut app, Message::WorkspaceChosen(Workspace::Paint));
    update(&mut app, Message::BrushRadiusChanged(1.0));
    for (at, paint) in [[200, 30, 20], [20, 40, 210], [230, 200, 40]].into_iter().enumerate() {
        if at > 0 {
            update(&mut app, Message::Layers(LayersMessage::Added));
        }
        colour(&mut app, paint);
        update(&mut app, Message::Painting(PaintingMessage::Coated));
    }
    update(&mut app, Message::Layers(LayersMessage::Chosen(1)));
    colour(&mut app, [10, 180, 60]);
    assert_eq!(app.doc.active_volume().layers().len(), 3);
    app
}

fn across() -> Vec<[f32; 2]> {
    line(CENTRE, [CENTRE[0] + 60.0, CENTRE[1] + 10.0], 6)
}

/// The rest of the stroke whose first half is held: back over what it laid,
/// and on.
fn go_on(app: &mut Hani) {
    let path = across();
    for at in path[..3].iter().rev().chain(&path[1..]) {
        update(app, moved(*at));
        update(app, Message::Frame);
    }
    update(app, released());
    for _ in 0..4 {
        update(app, Message::Frame);
    }
}

/// Every message of LAYERS, each of which changes the stack of
/// [`three_layers`]. The match is what asks for a row for a new one.
fn every_message() -> Vec<LayersMessage> {
    use LayersMessage as Of;
    let rows = vec![
        Of::Added,
        Of::Chosen(0),
        Of::Shown(1),
        Of::Locked(1),
        Of::Blended(1, Blend::Multiply),
        Of::Opacity(1, 0.4),
        Of::Metal(1, true),
        Of::Chrome(0, true),
        Of::Renamed(1, "Shade".to_string()),
        Of::Raised(1),
        Of::Lowered(1),
        Of::Duplicated(1),
        Of::MergedDown(2),
        Of::Deleted(1),
        Of::Flattened,
    ];
    let row = |message: &LayersMessage| match message {
        Of::Added => 0,
        Of::Chosen(_) => 1,
        Of::Shown(_) => 2,
        Of::Locked(_) => 3,
        Of::Blended(..) => 4,
        Of::Opacity(..) => 5,
        Of::Metal(..) => 6,
        Of::Chrome(..) => 7,
        Of::Renamed(..) => 8,
        Of::Raised(_) => 9,
        Of::Lowered(_) => 10,
        Of::Duplicated(_) => 11,
        Of::MergedDown(_) => 12,
        Of::Deleted(_) => 13,
        Of::Flattened => 14,
    };
    assert!(rows.iter().map(row).eq(0..15), "a message of LAYERS has no row");
    rows
}

/// A bottom layer that is metal, so that *Chrome* has something to set.
fn with_metal_under() -> Hani {
    let mut app = three_layers();
    update(&mut app, Message::Layers(LayersMessage::Metal(0, true)));
    app
}

/// **Whatever is pressed in LAYERS in the middle of a stroke changes
/// nothing**, the stroke is the one with nothing pressed, and one undo puts
/// every layer back as it was before the press. The stroke over, the same
/// message does what it says.
#[test]
fn a_stroke_keeps_its_layer_whatever_is_pressed_in_the_panel() {
    let mut whole = with_metal_under();
    let before = stack(&whole);
    held(&mut whole, &across()[..4], 1);
    go_on(&mut whole);
    let whole = stack(&whole);
    assert_ne!(whole, before, "the stroke laid nothing");

    for message in every_message() {
        let case = format!("{message:?}");
        let mut app = with_metal_under();
        let entries = app.history.stats().undo_entries;
        held(&mut app, &across()[..4], 1);
        let (panel, laid) = (shown(&app), stack(&app));
        assert_ne!(laid, before, "{case}: nothing was laid before it");
        update(&mut app, Message::Layers(message.clone()));
        assert!(app.drag.is_some(), "{case}: the stroke was ended under the pen");
        assert_eq!(shown(&app), panel, "{case}: the layers changed in a stroke");
        assert_eq!(app.status, IN_A_STROKE, "{case}");
        go_on(&mut app);
        assert!(stack(&app) == whole, "{case}: not the stroke with nothing pressed");
        assert_eq!(app.history.stats().undo_entries, entries + 1, "{case}: not one entry");
        update(&mut app, Message::Undo);
        assert!(stack(&app) == before, "{case}: the undo put back other paint");
        update(&mut app, Message::Layers(message));
        assert_ne!(shown(&app), panel, "{case}: LAYERS is dead after the stroke");
    }
}

/// The handler reached past the guards of `update`, as a road not yet made
/// might reach it: refused there too.
#[test]
fn a_layer_chosen_past_the_guards_is_refused_in_a_stroke() {
    let mut app = three_layers();
    let before = stack(&app);
    held(&mut app, &across()[..4], 1);
    app.layers_changed(LayersMessage::Chosen(0));
    go_on(&mut app);
    update(&mut app, Message::Undo);
    let after = stack(&app);
    assert!(after.paint == before.paint, "the undo put back other paint");
    assert_eq!(after.active, before.active, "the layer in hand changed under the stroke");
}

/// Shift's smoothing of the paint is a stroke of the layer in hand as well.
#[test]
fn shift_s_smoothing_of_the_paint_keeps_its_layer() {
    let run = |chosen: bool| {
        let mut app = three_layers();
        drag(&mut app, &line([430.0, 260.0], [430.0, 350.0], 5), 1);
        let before = stack(&app);
        shift(&mut app, true);
        held(&mut app, &across()[..4], 1);
        assert!(app.blends_by_shift(), "not a smoothing of the paint");
        if chosen {
            update(&mut app, Message::Layers(LayersMessage::Chosen(0)));
        }
        go_on(&mut app);
        let after = stack(&app);
        assert_ne!(after, before, "nothing was smoothed");
        update(&mut app, Message::Undo);
        assert!(stack(&app).paint == before.paint, "the undo put back other paint");
        after
    };
    assert!(run(true) == run(false), "the smoothing was not the one with nothing pressed");
}

/// **LAYERS lives again however the stroke ends**: by a second button, a
/// card, another tool; and after a release that was never heard, by the
/// release of a click on the panel, which the viewport hears wherever it is
/// (`viewport::route_pointer`).
#[test]
fn the_panel_lives_again_after_a_stroke_with_no_release() {
    let second = Message::Pointer(PointerEvent::Pressed {
        button: PointerButton::Right,
        position: iced::Vector::new(CENTRE[0], CENTRE[1]),
        size: super::row_tests::SIZE,
    });
    let ends = [
        ("a second button", second),
        ("a card", Message::PreferencesOpened),
        ("another tool", Message::ToolChanged(Tool::Mask)),
        ("undo", Message::Undo),
        ("the click's release", released()),
    ];
    for (case, end) in ends {
        let mut app = three_layers();
        held(&mut app, &across()[..4], 1);
        update(&mut app, Message::Layers(LayersMessage::Chosen(0)));
        assert_eq!(app.doc.active_volume().layers().active(), 1, "{case}: chosen in a stroke");
        update(&mut app, end);
        update(&mut app, Message::Layers(LayersMessage::Chosen(0)));
        assert_eq!(app.doc.active_volume().layers().active(), 0, "{case}: LAYERS is dead");
    }
}

/// A layer's opacity being dragged as a stroke begins, and on past its end:
/// what is dragged before and after the stroke is taken, what is dragged in
/// it is not, and each is an entry of its own, taken back in turn.
#[test]
fn an_opacity_dragged_across_a_stroke_waits_for_no_release() {
    let to = |app: &mut Hani, opacity: f32| {
        let set = Box::new(Message::Layers(LayersMessage::Opacity(1, opacity)));
        update(app, Message::FieldSet("layer.opacity", set, crate::ui::Release::Nothing));
        app.doc.active_volume().layers().metas()[1].opacity
    };
    let mut app = three_layers();
    let entries = app.history.stats().undo_entries;
    let first = stack(&app);
    assert_eq!(to(&mut app, 0.9), 0.9);
    let second = stack(&app);
    held(&mut app, &across()[..4], 1);
    assert_eq!(to(&mut app, 0.8), 0.9, "the opacity changed under the stroke");
    go_on(&mut app);
    let third = stack(&app);
    assert_eq!(to(&mut app, 0.7), 0.7, "the slider is dead after the stroke");
    assert_eq!(app.history.stats().undo_entries, entries + 3);
    for before in [third, second, first] {
        update(&mut app, Message::Undo);
        assert!(stack(&app) == before, "an undo put back something else");
    }
}

/// **What else changes the layer in hand ends the stroke first**, and does
/// not reach the layers under it: a way of painting, a touch, a paint of
/// the rack, a colour, a coat. The undos walk back to what was there.
#[test]
fn what_else_changes_the_layers_finds_the_stroke_ended() {
    let wash = crate::paint_index::index()
        .iter()
        .position(|paint| paint.kind == crate::paint_index::Kind::Wash)
        .expect("a wash in the index");
    let roads = [
        Message::Painting(PaintingMessage::Mode(crate::message::PaintMode::Glaze)),
        Message::PaintTouchChosen(PaintTouch::Wash),
        Message::Rack(RackMessage::Tried(wash)),
        Message::Painting(PaintingMessage::Coated),
    ];
    for message in roads {
        let case = format!("{message:?}");
        let mut app = three_layers();
        let before = stack(&app);
        let entries = app.history.stats().undo_entries;
        held(&mut app, &across()[..4], 1);
        update(&mut app, message);
        assert!(app.drag.is_none(), "{case}: the stroke went on");
        go_on(&mut app);
        assert_eq!(app.history.stats().undo_entries, entries + 2, "{case}");
        update(&mut app, Message::Undo);
        update(&mut app, Message::Undo);
        assert!(stack(&app) == before, "{case}: the undos put back other paint");
    }
}
