// SPDX-License-Identifier: AGPL-3.0-only

//! A stroke keeps the layer it was pressed on (issue 684): whatever is
//! pressed in LAYERS while one is held ends it first, as one undo entry,
//! and then does what it says. Driven by the application's messages and
//! pointer events, and by a click in the window as drawn, on a small ball
//! with three layers.
//!
//! Were the layers changed under a stroke still open, its record of the one
//! layer would be put back into the other by undo. The engine's doors to
//! the stack refuse that by a contract (`Volume::layers_may_change`), which
//! is live in these tests.

use super::pressing::press_in_passes;
use super::row_tests::{CENTRE, drag, held, line, moved, released};
use super::test_support::{update, with_ball};
use super::*;
use crate::message::{LayersMessage, PaintTouch, PaintingMessage, RackMessage, Workspace};
use hani_core::paint::layers::{Blend, LayerId, LayerMeta};
use hani_core::testing::painted_cells;

/// The stack whole: what each layer is and the paint it holds, and which
/// one is in hand. And the mask, which a stroke may be of.
#[derive(Debug, Clone, PartialEq)]
struct Stack {
    metas: Vec<LayerMeta>,
    active: LayerId,
    paint: Vec<Vec<(glam::IVec3, [u8; 4])>>,
    mask: Vec<(glam::IVec3, u8)>,
}

fn stack(app: &Hani) -> Stack {
    let volume = app.doc.active_volume();
    let (low, high) = volume.world_bounds().expect("a ball");
    let (lo, hi) = volume.voxel_bounds(low, high);
    let mask = (lo.z..=hi.z)
        .flat_map(|z| (lo.y..=hi.y).map(move |y| (y, z)))
        .flat_map(|(y, z)| (lo.x..=hi.x).map(move |x| glam::IVec3::new(x, y, z)))
        .map(|voxel| (voxel, volume.mask().at(voxel)))
        .filter(|(_, protection)| *protection > 0)
        .collect();
    Stack {
        mask,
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

/// A stroke's name, and what is set before its press.
type Stroke = (&'static str, fn(&mut Hani));

/// The strokes LAYERS may be pressed in the middle of, each by what is set
/// before its press: paint, Shift's smoothing of the paint, and the mask.
fn strokes() -> [Stroke; 3] {
    [
        ("paint", |_| {}),
        ("a smoothing of the paint", |app| {
            drag(app, &line([430.0, 260.0], [430.0, 350.0], 5), 1);
            shift(app, true);
        }),
        ("the mask", |app| update(app, Message::ToolChanged(Tool::Mask))),
    ]
}

/// **Whatever is pressed in LAYERS in the middle of a stroke ends it, as its
/// release would, and then does what it says**: the stroke is one entry and
/// the change what it is after a release, the pen still down lays nothing
/// more, and the undos walk back through the stroke to the press, whole.
#[test]
fn whatever_is_pressed_in_the_panel_ends_the_stroke_first() {
    for (stroke, set) in strokes() {
        for message in every_message() {
            let case = format!("{stroke}, {message:?}");
            let begun = || {
                let mut app = with_metal_under();
                set(&mut app);
                let (before, entries) = (stack(&app), app.history.stats().undo_entries);
                held(&mut app, &across()[..4], 1);
                assert!(app.drag.is_some(), "{case}: no stroke is held");
                (app, before, entries)
            };
            // The same with the pen lifted first.
            let (mut lifted, before, entries) = begun();
            update(&mut lifted, released());
            let laid = stack(&lifted);
            assert_ne!(laid, before, "{case}: the stroke laid nothing");
            assert_eq!(lifted.history.stats().undo_entries, entries + 1, "{case}");
            update(&mut lifted, Message::Layers(message.clone()));

            let (mut app, ..) = begun();
            let panel = shown(&app);
            update(&mut app, Message::Layers(message.clone()));
            assert!(app.drag.is_none(), "{case}: the stroke went on");
            assert_ne!(shown(&app), panel, "{case}: the press was lost");
            go_on(&mut app);
            assert!(stack(&app) == stack(&lifted), "{case}: not what it is after a release");
            let after = app.history.stats().undo_entries;
            assert_eq!(after, lifted.history.stats().undo_entries, "{case}: the entries");

            // A layer chosen is no entry, and stays chosen.
            if matches!(message, LayersMessage::Chosen(_)) {
                assert_eq!(after, entries + 1, "{case}");
                update(&mut app, Message::Undo);
                let back = stack(&app);
                assert!(back.paint == before.paint, "{case}: the undo put back other paint");
                assert!(back.mask == before.mask, "{case}: the undo put back another mask");
                continue;
            }
            assert_eq!(after, entries + 2, "{case}: not one entry each");
            update(&mut app, Message::Undo);
            assert!(stack(&app) == laid, "{case}: the undo of the change");
            update(&mut app, Message::Undo);
            assert!(stack(&app) == before, "{case}: the undo of the stroke");
        }
    }
}

/// A mouse's click on a layer's row in the window as drawn, a pen's stroke
/// held: the row sends at the press, before the click's own release is
/// heard by the viewport. One click ends the stroke and chooses the layer.
#[test]
fn a_click_on_a_row_ends_the_stroke_and_chooses_the_layer() {
    let mut app = three_layers();
    update(&mut app, Message::DockTabChosen(crate::message::DockTab::Model));
    let (before, entries) = (stack(&app), app.history.stats().undo_entries);
    held(&mut app, &across()[..4], 1);
    let size = iced::Size::new(1400.0, 900.0);
    let said = press_in_passes(&mut app, |app| app.view(), update, size, "Layer 3");
    let chosen = |message: &Message| matches!(message, Message::Layers(LayersMessage::Chosen(2)));
    let let_go =
        |message: &Message| matches!(message, Message::Pointer(PointerEvent::Released { .. }));
    let (row, release) = (said.iter().position(chosen), said.iter().position(let_go));
    assert!(row.is_some() && row < release, "not the order of a click on a row: {said:?}");
    assert!(app.drag.is_none(), "the stroke went on");
    assert_eq!(app.doc.active_volume().layers().active(), 2, "the click was lost");
    assert_eq!(app.history.stats().undo_entries, entries + 1, "not one entry");
    assert!(stack(&app).paint != before.paint, "the stroke laid nothing");
    update(&mut app, Message::Undo);
    assert!(stack(&app).paint == before.paint, "the undo put back other paint");
}

/// A layer's opacity being dragged as a stroke begins, and on past it: the
/// next step of the slider ends the stroke and is taken, and what was
/// dragged before the stroke, the stroke, and what was dragged after it are
/// an entry each, taken back in turn.
#[test]
fn an_opacity_dragged_across_a_stroke_ends_it() {
    let to = |app: &mut Hani, opacity: f32| {
        let set = Box::new(Message::Layers(LayersMessage::Opacity(1, opacity)));
        update(app, Message::FieldSet("layer.opacity", set, crate::ui::Release::Nothing));
        assert_eq!(app.doc.active_volume().layers().metas()[1].opacity, opacity);
    };
    let mut app = three_layers();
    let entries = app.history.stats().undo_entries;
    let first = stack(&app);
    to(&mut app, 0.9);
    let second = stack(&app);
    held(&mut app, &across()[..4], 1);
    to(&mut app, 0.8);
    assert!(app.drag.is_none(), "the stroke went on");
    to(&mut app, 0.7);
    assert_eq!(app.history.stats().undo_entries, entries + 3);
    update(&mut app, Message::Undo);
    let third = stack(&app);
    assert!(third.metas == second.metas && third.paint != second.paint, "not the stroke alone");
    for before in [second, first] {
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
