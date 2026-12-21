// SPDX-License-Identifier: AGPL-3.0-only

//! The memory ceiling as a Preference, and every road of paint held to it
//! at the time (issue 557), by the messages a person sends.
//!
//! A road is refused with the ceiling at what the document is charged, so
//! that anything it would add takes it past, and goes through with the
//! ceiling at the shipped one. A refusal says both numbers, writes nothing
//! and makes no undo entry.

use super::ceiling::{FLOOR, SHIPPED, bytes, machine};
use super::*;
use crate::app::test_support::*;
use crate::message::{
    CeilingMessage, CoatsMessage, LayersMessage, PaintTouch, PaintingMessage, PointerButton,
    PointerEvent,
};
use crate::settings::MEMORY_CEILING;
use hani_core::BrushKind;
use hani_core::paint::layers::Blend;
use iced::Vector;

/// What the viewport of a test is.
const SIZE: Vector = Vector { x: 800.0, y: 600.0 };

/// A 10 mm ball coated in red on its one layer, a stack of one plain layer,
/// so that a layer added or settled makes it one that is put together.
fn coated() -> Hani {
    coat(with_ball(10.0))
}

/// `app`'s document a 10 mm ball, coated as [`coated`]'s is.
fn coat(mut app: Hani) -> Hani {
    app.reset_sculpt_to(10.0);
    app.welcome = false;
    update(&mut app, Message::BrushKindChanged(BrushKind::Paint));
    update(&mut app, Message::Painting(PaintingMessage::Colour([200, 0, 0])));
    update(&mut app, Message::Painting(PaintingMessage::Coated));
    assert!(!app.doc.active_volume().paint().is_empty(), "the coat laid nothing");
    app
}

/// [`coated`], with a second layer over the coat, empty and in hand, so
/// that paint laid on it is paint in new bricks.
fn coated_and_a_layer() -> Hani {
    let mut app = coated();
    update(&mut app, Message::Layers(LayersMessage::Added));
    assert_eq!(app.doc.active_volume().layers().len(), 2, "the layer was not added");
    app
}

/// Hold `app` to a ceiling `less` bytes under what it is charged.
fn under_the_charge(app: &mut Hani, less: u64) {
    let charge = charged(app);
    with_ceiling(app, charge - less);
}

/// What a person can see of the paint, and what can be undone: all a
/// refusal must leave as it was.
#[derive(Debug, PartialEq)]
struct Kept {
    metas: Vec<hani_core::paint::layers::LayerMeta>,
    paint: Vec<hani_core::paint::field::Rgba>,
    revision: u64,
    charged: u64,
}

fn kept(app: &Hani) -> Kept {
    Kept {
        metas: app.doc.active_volume().layers().metas(),
        paint: painted(app),
        revision: app.history.revision(),
        charged: charged(app),
    }
}

/// Send `messages` to `app` held to a ceiling of what it is charged, and
/// see them refused: the status line starts "no room for `what`" and has
/// both numbers, and nothing of the paint, the layers or the history moved.
fn refused_at_the_charge(mut app: Hani, what: &str, messages: &[Message]) {
    under_the_charge(&mut app, 0);
    let before = kept(&app);
    for message in messages {
        update(&mut app, message.clone());
    }
    assert!(
        app.status.starts_with(&format!("no room for {what}: the document would come to about "))
            && app.status.ends_with(" GB memory ceiling"),
        "refused, {what} said: {}",
        app.status
    );
    assert_eq!(kept(&app), before, "{what} was refused and something changed");
}

/// Send `messages` to `app` under the shipped ceiling, and see them make
/// one undo entry and grow the charge: the road a refusal stood in.
fn goes_through(mut app: Hani, what: &str, messages: &[Message]) {
    with_ceiling(&mut app, hani_core::project::MAX_DOCUMENT_BYTES);
    let before = kept(&app);
    for message in messages {
        update(&mut app, message.clone());
    }
    let after = kept(&app);
    assert!(!app.status.starts_with("no room"), "{what} was refused: {}", app.status);
    assert_eq!(after.revision, before.revision + 1, "{what} was not one undo entry");
    assert!(after.charged > before.charged, "{what} added nothing to the charge");
}

/// The messages of a press of the brush at the middle of the viewport, a
/// short drag and the release.
fn a_stroke() -> Vec<Message> {
    let at = Vector::new(SIZE.x / 2.0, SIZE.y / 2.0);
    let moved = |at: Vector| Message::Pointer(PointerEvent::Moved { position: at, size: SIZE });
    vec![
        moved(at),
        Message::Pointer(PointerEvent::Pressed {
            button: PointerButton::Left,
            position: at,
            size: SIZE,
        }),
        moved(at + Vector::new(12.0, 0.0)),
        moved(at + Vector::new(24.0, 4.0)),
        Message::Pointer(PointerEvent::Released { button: PointerButton::Left }),
    ]
}

// --- the Preference ------------------------------------------------------

/// The ceiling starts at the shipped six gibibytes, held to what the
/// machine has; the number set is the application's ceiling at once, is
/// kept when let go, and is the ceiling of the next start over the same
/// folders. Set under the floor or over the machine it is held to them,
/// and so is a number a person wrote in the file by hand.
#[test]
fn the_ceiling_is_set_kept_read_back_and_held_to_its_range() {
    let mut app = app_of_its_own();
    assert_eq!(app.ceiling, bytes(SHIPPED.min(machine())), "the ceiling a fresh start has");

    let two = 2.min(machine());
    update(&mut app, Message::Ceiling(CeilingMessage::Set(two as f32)));
    assert_eq!(app.ceiling, bytes(two), "the number set was not the ceiling");
    update(&mut app, Message::Ceiling(CeilingMessage::Kept));
    let file = app.places.config_file("settings.conf").expect("a test's settings folder");
    let written = std::fs::read_to_string(&file).expect("the ceiling was not kept");
    assert!(written.contains(&format!("\nmemory.ceiling = {two}\n")), "{written}");
    let places = app.places.clone();
    drop(app);
    let mut again = app_over(places.clone());
    assert_eq!(again.ceiling, bytes(two), "the next start did not have the ceiling kept");

    update(&mut again, Message::Ceiling(CeilingMessage::Set(0.0)));
    assert_eq!(again.ceiling, bytes(FLOOR), "under the floor");
    update(&mut again, Message::Ceiling(CeilingMessage::Set(1.0e6)));
    assert_eq!(again.ceiling, bytes(machine()), "over what the machine has");
    drop(again);

    for (written, held) in [("0", FLOOR), ("999999", machine())] {
        let text = format!("format = 1\nmemory.ceiling = {written}\n");
        crate::files::write_replacing(&file, text.as_bytes())
            .expect("the file as a person left it");
        assert_eq!(app_over(places.clone()).ceiling, bytes(held), "{written} in the file");
    }
}

/// The range is from the floor to what the machine has, and the shipped
/// ceiling is in it wherever the machine has as much.
#[test]
fn the_range_is_from_the_floor_to_the_machine() {
    let counts = MEMORY_CEILING.range().counts();
    assert_eq!(*counts.start(), FLOOR);
    assert_eq!(*counts.end(), machine().max(FLOOR));
    const { assert!(FLOOR <= SHIPPED, "the floor is over the shipped ceiling") };
}

/// A ceiling let go under the document in hand loses nothing: the status
/// line says the document is past it, with both numbers, the document is
/// as it was, and the next road that grows it is refused. (A test ball is
/// far under the floor of one gibibyte, so the ceiling under it is given
/// by `with_ceiling`, as the number let go.)
#[test]
fn a_ceiling_let_go_under_the_document_keeps_it_and_refuses_the_next_growth() {
    let mut app = coat(app_of_its_own());
    update(&mut app, Message::Ceiling(CeilingMessage::Set(FLOOR as f32)));
    under_the_charge(&mut app, 1);
    let before = kept(&app);
    update(&mut app, Message::Ceiling(CeilingMessage::Kept));
    assert!(
        app.status.starts_with("the document comes to about ")
            && app.status.contains(" GB memory ceiling: nothing more is added or saved"),
        "the ceiling let go under the document said: {}",
        app.status
    );
    assert_eq!(kept(&app), before, "the document changed as the ceiling was let go");

    update(&mut app, Message::Layers(LayersMessage::Added));
    assert!(app.status.starts_with("no room for a new layer: "), "{}", app.status);
    assert_eq!(kept(&app), before, "a layer was added past the ceiling");
}

// --- the layers ----------------------------------------------------------

/// A layer added, one copied, and the one layer given a blend, hidden, let
/// down in opacity or made metal: each would put the stack together, and
/// is refused at the ceiling and goes through under the shipped one.
#[test]
fn a_layer_added_copied_or_settled_is_refused_at_the_ceiling() {
    let roads: [(&str, Message); 6] = [
        ("a new layer", Message::Layers(LayersMessage::Added)),
        ("a copy of the layer", Message::Layers(LayersMessage::Duplicated(0))),
        ("the layer's setting", Message::Layers(LayersMessage::Blended(0, Blend::Glaze))),
        ("the layer's setting", Message::Layers(LayersMessage::Shown(0))),
        ("the layer's setting", Message::Layers(LayersMessage::Opacity(0, 0.5))),
        ("the layer's setting", Message::Layers(LayersMessage::Metal(0, true))),
    ];
    for (what, message) in roads {
        refused_at_the_charge(coated(), what, std::slice::from_ref(&message));
        goes_through(coated(), what, &[message]);
    }
}

/// A touch chosen that wants a layer of its own blend, a wash on the
/// coated Normal layer, adds the layer through `suit_the_layer`: refused at
/// the ceiling, and added under the shipped one. Every other road to it, a
/// stroke, a paint of the rack or a varnish taken up, suits the layer by
/// the same door.
#[test]
fn a_layer_suited_to_a_touch_is_refused_at_the_ceiling() {
    let wash = Message::PaintTouchChosen(PaintTouch::Wash);
    refused_at_the_charge(coated(), "a new layer", std::slice::from_ref(&wash));
    goes_through(coated(), "a new layer", &[wash]);
}

/// What takes the charge down or keeps it is never refused: a layer
/// deleted, merged, renamed or chosen, at a ceiling under the document.
#[test]
fn what_takes_nothing_is_not_refused_past_the_ceiling() {
    let mut app = coated_and_a_layer();
    update(&mut app, Message::Painting(PaintingMessage::Coated));
    under_the_charge(&mut app, 1);
    for message in [
        LayersMessage::Renamed(1, "Blue".to_string()),
        LayersMessage::Chosen(0),
        LayersMessage::MergedDown(1),
    ] {
        let revision = app.history.revision();
        update(&mut app, Message::Layers(message.clone()));
        assert!(!app.status.starts_with("no room"), "{message:?} was refused: {}", app.status);
        assert!(
            app.history.revision() > revision || matches!(message, LayersMessage::Chosen(_)),
            "{message:?} did nothing"
        );
    }
}

// --- the coats -----------------------------------------------------------

/// The body coated on an empty layer, and each coat that adds layers of
/// its own: refused at the ceiling, through under the shipped one.
#[test]
fn every_coat_is_refused_at_the_ceiling() {
    let colour = [Message::Painting(PaintingMessage::Coated)];
    refused_at_the_charge(coated_and_a_layer(), "the coat", &colour);
    goes_through(coated_and_a_layer(), "the coat", &colour);
    for (what, message) in [
        ("the base coat", CoatsMessage::BaseCoat),
        ("the zenithal", CoatsMessage::Zenithal),
        ("the varnish", CoatsMessage::VarnishCoat),
        ("the spongechop", CoatsMessage::Spongechop),
    ] {
        let message = Message::Coats(message);
        refused_at_the_charge(coated(), what, std::slice::from_ref(&message));
        goes_through(coated(), what, &[message]);
    }
}

/// Coated again where the coat already is, a coat adds no brick, so it is
/// not refused at a ceiling of exactly what the document is charged: the
/// guard does not refuse early.
#[test]
fn a_coat_over_itself_adds_nothing_and_is_not_refused() {
    let mut app = coated();
    under_the_charge(&mut app, 0);
    let revision = app.history.revision();
    update(&mut app, Message::Painting(PaintingMessage::Colour([0, 200, 0])));
    update(&mut app, Message::Painting(PaintingMessage::Coated));
    assert!(!app.status.starts_with("no room"), "refused early: {}", app.status);
    assert_eq!(app.history.revision(), revision + 1, "the coat was not laid");
}

// --- the Fill, the strokes and the decal ---------------------------------

/// A Fill poured on the empty layer is refused at the ceiling and pours
/// under the shipped one.
#[test]
fn a_fill_is_refused_at_the_ceiling() {
    let fill = |app: &mut Hani| {
        update(app, Message::PaintTouchChosen(PaintTouch::Fill));
        update(app, Message::Painting(PaintingMessage::FillLike(255)));
    };
    let mut refused = coated_and_a_layer();
    fill(&mut refused);
    let mut through = coated_and_a_layer();
    fill(&mut through);
    let press: Vec<Message> = a_stroke().into_iter().take(2).chain(a_stroke().pop()).collect();
    refused_at_the_charge(refused, "the fill", &press);
    goes_through(through, "the fill", &press);
}

/// A press of each touch that lays paint as it is dragged is refused on a
/// document already past the ceiling, with both numbers, and lays nothing;
/// at the ceiling it lays.
#[test]
fn a_stroke_is_refused_on_a_document_past_the_ceiling() {
    for touch in PaintTouch::ALL.into_iter().filter(|touch| *touch != PaintTouch::Fill) {
        let mut app = coated_and_a_layer();
        update(&mut app, Message::PaintTouchChosen(touch));
        under_the_charge(&mut app, 1);
        let before = kept(&app);
        for message in a_stroke() {
            update(&mut app, message);
        }
        assert!(
            app.status.starts_with("no room for more paint: the document would come to about ")
                && app.status.ends_with(" GB memory ceiling"),
            "{touch:?} past the ceiling said: {}",
            app.status
        );
        assert_eq!(kept(&app), before, "{touch:?} past the ceiling laid paint");

        let mut app = coated_and_a_layer();
        update(&mut app, Message::PaintTouchChosen(touch));
        under_the_charge(&mut app, 0);
        let revision = app.history.revision();
        for message in a_stroke() {
            update(&mut app, message);
        }
        assert!(!app.status.starts_with("no room"), "{touch:?} refused: {}", app.status);
        assert!(app.history.revision() > revision, "{touch:?} at the ceiling laid nothing");
    }
}

/// A stroke of every sculpt brush, on a coated body past the ceiling, is
/// refused at its press: it would grow the body and the mask and carry the
/// coat onto what it raises (`app/paint_carry.rs`). Nothing of the body,
/// the paint or the history moves. At the ceiling exactly it goes through.
#[test]
fn a_sculpt_stroke_is_refused_on_a_document_past_the_ceiling() {
    for kind in BrushKind::ALL.into_iter().filter(|kind| *kind != BrushKind::Paint) {
        let mut app = coated();
        update(&mut app, Message::BrushKindChanged(kind));
        under_the_charge(&mut app, 1);
        let (before, body) = (kept(&app), app.doc.active_volume().duplicated(glam::IVec3::ZERO));
        for message in a_stroke() {
            update(&mut app, message);
        }
        assert!(
            app.status.starts_with("no room for the stroke: the document would come to about ")
                && app.status.ends_with(" GB memory ceiling"),
            "{kind:?} past the ceiling said: {}",
            app.status
        );
        assert_eq!(
            kept(&app),
            before,
            "{kind:?} past the ceiling changed the paint or the history"
        );
        assert!(
            hani_core::testing::same_field(app.doc.active_volume(), &body),
            "{kind:?} past the ceiling changed the body"
        );

        let mut app = coated();
        update(&mut app, Message::BrushKindChanged(kind));
        under_the_charge(&mut app, 0);
        let revision = app.history.revision();
        for message in a_stroke() {
            update(&mut app, message);
        }
        assert!(!app.status.starts_with("no room"), "{kind:?} refused: {}", app.status);
        if kind == BrushKind::Draw {
            assert!(app.history.revision() > revision, "Draw at the ceiling made nothing");
        }
    }
}

/// A decal's dab over a coat makes a layer of its own, which would put
/// the stack together: refused at the ceiling when the button comes up,
/// with nothing laid and nothing to undo; through under the shipped one.
#[test]
fn a_decal_is_refused_at_the_ceiling() {
    let decal = || {
        let mut app = coated();
        update(&mut app, Message::PaintTouchChosen(PaintTouch::Decal));
        app
    };
    refused_at_the_charge(decal(), "the decal's layer", &a_stroke());
    goes_through(decal(), "the decal", &a_stroke());
}
