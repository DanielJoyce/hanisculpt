// SPDX-License-Identifier: AGPL-3.0-only

//! PLACE and MODELS (issue 270, piece 3b), and the strength and falloff
//! that a part in hand does not read (issue 333).

use glam::Vec2;

use super::super::folds::Panel;
use super::super::{Hani, Insert, SizingTarget};
use crate::message::{
    AddMessage, DockTab, Message, ModelsMessage, PanelSection, PointerEvent, Rail, StudioMessage,
    Workspace,
};

fn app() -> Hani {
    let mut app = Hani::with_tablet(crate::tablet::Tablet::inert());
    app.welcome = false;
    app
}

fn update(app: &mut Hani, message: Message) {
    drop(app.update(message));
}

/// Where a preset that came with the application stands on the palette.
fn palette_place(name: &str) -> usize {
    super::super::presets::core()
        .iter()
        .position(|preset| preset.name == name)
        .unwrap_or_else(|| panic!("no {name} came with the application"))
}

/// Each sort of part, how it is taken up in `now` from a new window, and
/// whether it is one of an insert brush's.
fn every_part(now: Workspace) -> Vec<(&'static str, Vec<Message>, bool)> {
    let opened = |also: Vec<Message>| {
        let mut messages = vec![Message::WorkspaceChosen(now)];
        if now == Workspace::Sculpt {
            messages.push(Message::LibraryKey(0));
        }
        messages.extend(also);
        messages
    };
    let chosen = |name: &str| Message::Studio(StudioMessage::PresetChosen(palette_place(name)));
    let body = app().doc.active();
    let own = |name: &str| {
        vec![
            Message::Studio(StudioMessage::PresetNamed(format!("{name}, {now:?}"))),
            Message::Models(ModelsMessage::NewBrush),
        ]
    };
    // Taken in from a file and not by *Add body*: the library is the
    // process's, and bytes it already has keep the name they came under,
    // so the new window's ball kept here as "Body 1" was what
    // `a_body_added_to_a_new_insert_brush_is_set_down_in_a_new_document`
    // got back, by that name, whenever this ran first. A gear of its own
    // size is bytes no other test keeps.
    let gear = super::super::models::tests::gear_obj(17, 7.0, 11.0, 3.5);
    let model = super::super::models::keep("Gear of PLACE's tests", gear.as_bytes(), "obj")
        .expect("the gear kept");
    let mut taken_in = own("A model taken in of PLACE");
    taken_in.push(Message::Models(ModelsMessage::FileTaken(Some(Ok(model)))));
    vec![
        ("a shape", opened(vec![chosen("Simple shapes")]), true),
        ("a cable", opened(vec![chosen("Cable")]), false),
        ("a hung cable", opened(vec![chosen("Hung cable")]), false),
        ("a map", opened(vec![chosen("Stud")]), false),
        // A map changed, so that its keeping row's Save and Revert are live.
        ("a map changed", opened(vec![chosen("Stud"), Message::BrushRadiusChanged(3.75)]), false),
        (
            "a copy of a body",
            opened(vec![Message::Add(AddMessage::Chosen(Some(Insert::Body(body))))]),
            false,
        ),
        ("a brush of the user's own", opened(own("Own brush of PLACE")), true),
        ("a model taken in", opened(taken_in), true),
    ]
}

/// The panel called `which` on the Tool tab, if it is drawn.
fn panel(app: &Hani, which: PanelSection) -> Option<Panel<'_>> {
    app.tool_tab(app.desk.now).into_iter().find_map(|block| match block {
        super::super::folds::Block::Panel(panel) if panel.which == which => Some(panel),
        _ => None,
    })
}

/// With each sort of part in hand, in Transform and in Sculpt's bake-in,
/// PLACE lays out exactly what `place_controls` builds and MODELS is drawn
/// exactly for a part of an insert brush: each of ADD's controls has one
/// home, never two and never none. ADD laid out the keeping row, MODELS's
/// block, the turn, the two numbers and a cable's or a hung cable's own;
/// PLACE and MODELS together are that, and the bar over the view has none
/// of it.
#[test]
fn each_of_add_s_controls_has_one_home() {
    for now in [Workspace::Transform, Workspace::Sculpt] {
        for (what, messages, of_a_brush) in every_part(now) {
            let mut app = app();
            for message in messages {
                update(&mut app, message);
            }
            assert!(app.holding_a_part(), "{what} in {now:?} is not in hand: {}", app.status);
            update(&mut app, Message::DockTabChosen(DockTab::Tool));
            let controls = app.place_controls().len();
            let place = panel(&app, PanelSection::Place)
                .unwrap_or_else(|| panic!("no PLACE with {what} in {now:?}"));
            assert!(controls > 0, "PLACE is empty with {what} in {now:?}");
            assert_eq!(place.listed, Some(controls), "PLACE with {what} in {now:?}");
            assert!(place.open, "PLACE starts open");
            let models = panel(&app, PanelSection::Models);
            assert_eq!(models.is_some(), of_a_brush, "MODELS with {what} in {now:?}");
            assert_eq!(app.inserts.group_in_hand().is_some(), of_a_brush, "{what}");
            if let Some(models) = models {
                assert!(models.open, "MODELS starts open");
            }
            // ADD's count: the keeping row, MODELS's block when there is a
            // brush, the turn and the rest. PLACE is it less MODELS.
            let keeping = app.keeping_bar().is_some() as usize;
            let mapped = matches!(app.inserts.what, Some(Insert::Map(_)));
            let rest = if mapped {
                0
            } else {
                let turn = app.turn_block().is_some() as usize;
                let cable = match app.inserts.what {
                    Some(Insert::Laid) => 4,
                    Some(Insert::Hung) => 5,
                    _ => 0,
                };
                turn + 2 + cable
            };
            assert_eq!(controls, keeping + rest, "PLACE with {what} in {now:?}");
        }
    }
}

/// *Soft join* and *Held off* are in PLACE for exactly what the bar over
/// the view showed them for in Transform (`placing_numbers`, before piece
/// 3b): any part but a map. On the bar they are not, whatever is in hand.
#[test]
fn soft_join_and_held_off_are_place_s_alone() {
    for now in [Workspace::Transform, Workspace::Sculpt] {
        for (what, messages, _) in every_part(now) {
            let mut app = app();
            for message in messages {
                update(&mut app, message);
            }
            let mapped = matches!(app.inserts.what, Some(Insert::Map(_)));
            assert_eq!(app.placing_numbers().len(), if mapped { 0 } else { 2 }, "{what}");
            if now == Workspace::Transform {
                assert_eq!(app.rail_lit(), Rail::Place, "{what}");
            }
            // The bar is the name and the mirror planes with Place in hand,
            // and the size, the greyed strength and falloff and the mirror
            // planes in Sculpt.
            let bar = app.context_bar_items().len();
            let want = if now == Workspace::Transform { 2 } else { 5 };
            assert_eq!(bar, want, "the bar with {what} in {now:?}");
        }
    }
}

/// In Sculpt with a part in hand, Strength and the falloff's shapes are
/// shown greyed, on the bar and on the Space card, and the size is live;
/// in Transform they are not shown at all. Without a part they are live.
#[test]
fn strength_and_falloff_are_greyed_over_a_part_in_sculpt() {
    let mut app = app();
    update(&mut app, Message::WorkspaceChosen(Workspace::Sculpt));
    update(&mut app, Message::LibraryKey(0));
    assert!(!app.weight().is_greyed(), "greyed with a brush in hand");
    assert!(!app.weight_greyed());
    update(&mut app, Message::Studio(StudioMessage::PresetChosen(palette_place("Simple shapes"))));
    assert!(app.holding_a_part());
    assert!(app.weight().is_greyed(), "Strength is live with a shape in hand");
    assert!(app.weight_greyed(), "the falloff is live with a shape in hand");
    assert!(app.sized_now(), "the bar has no size with a shape in hand");
    // Size, the greyed strength and falloff, the name and the mirror planes.
    assert_eq!(app.context_bar_items().len(), 5);
    // The Space card, which Space and the pen's Menu button both open,
    // offers them as the bar does: by `weight_number` and
    // `falloff_choice`, so greyed.
    assert!(app.card_weighs(), "the card has no strength in Sculpt");
    // The mask taken up over the part: the mask's strength is its own.
    update(&mut app, Message::RailChosen(Rail::Mask));
    assert!(app.inserting() && !app.weight().is_greyed(), "the mask's strength is greyed");
    update(&mut app, Message::RailChosen(Rail::Mask));
    assert!(app.weight().is_greyed());
    // Transform: Place in hand, and neither is on the bar or the card.
    update(&mut app, Message::WorkspaceChosen(Workspace::Transform));
    update(&mut app, Message::Studio(StudioMessage::PresetChosen(palette_place("Simple shapes"))));
    assert_eq!(app.rail_lit(), Rail::Place);
    assert_eq!(app.context_bar_items().len(), 2, "strength or falloff on the bar in Transform");
    assert!(!app.card_weighs(), "strength or falloff on the Space card in Transform");
}

/// The pointer over the view, somewhere in its middle.
const MIDDLE: Vec2 = Vec2::new(320.0, 300.0);

/// The viewport's size, as the pointer's events carry it.
const SIZE: iced::Vector = iced::Vector::new(640.0, 620.0);

/// The pointer moved to `at` over the view.
fn moved(at: Vec2) -> Message {
    Message::Pointer(PointerEvent::Moved { position: iced::Vector::new(at.x, at.y), size: SIZE })
}

/// The U drag, by its key's message and the pointer's moves, with a part
/// in hand in Sculpt: the strength is where it was, and the S drag still
/// sizes. With a brush in hand the same drag moves the strength.
#[test]
fn the_u_drag_does_nothing_over_a_part() {
    // Whether the key took the pointer, as well as what the drag moved: a
    // sizing under way owns the pointer, so a press with U held would size
    // and not set the part down (`DragKind::Sizing`).
    let drag = |app: &mut Hani, what: SizingTarget| -> bool {
        update(app, moved(MIDDLE));
        update(app, Message::SizingStarted(what));
        let owned = app.sizing.is_some();
        for step in 1..=10 {
            let at = MIDDLE + Vec2::new(step as f32 * 12.0, 0.0);
            update(app, moved(at));
        }
        update(app, Message::SizingEnded);
        owned
    };
    let mut app = app();
    update(&mut app, Message::WorkspaceChosen(Workspace::Sculpt));
    update(&mut app, Message::LibraryKey(0));
    let strength = app.brush.strength;
    assert!(drag(&mut app, SizingTarget::Strength), "U did not take the pointer over a brush");
    assert_ne!(app.brush.strength, strength, "the U drag did not move a brush's strength");

    update(&mut app, Message::Studio(StudioMessage::PresetChosen(palette_place("Simple shapes"))));
    assert!(app.holding_a_part());
    let strength = app.brush.strength;
    assert!(!drag(&mut app, SizingTarget::Strength), "U took the pointer over a part");
    assert_eq!(app.brush.strength, strength, "the U drag moved a part's strength");
    let radius = app.brush.radius;
    assert!(drag(&mut app, SizingTarget::Radius), "S did not take the pointer over a part");
    assert_ne!(app.brush.radius, radius, "the S drag did not size the part");

    // In Transform, with Place in hand, the same.
    update(&mut app, Message::WorkspaceChosen(Workspace::Transform));
    update(&mut app, Message::Studio(StudioMessage::PresetChosen(palette_place("Simple shapes"))));
    let strength = app.brush.strength;
    drag(&mut app, SizingTarget::Strength);
    assert_eq!(app.brush.strength, strength, "the U drag moved a part's strength in Transform");
}

/// U held, and a part taken up while it is: the drag goes on moving
/// nothing. (The guard at the drag's start does not see it.)
#[test]
fn a_part_taken_up_under_the_u_drag_is_not_weighed() {
    let mut app = app();
    update(&mut app, Message::WorkspaceChosen(Workspace::Sculpt));
    update(&mut app, Message::LibraryKey(0));
    update(&mut app, moved(MIDDLE));
    update(&mut app, Message::SizingStarted(SizingTarget::Strength));
    assert!(app.sizing.is_some());
    update(&mut app, Message::Studio(StudioMessage::PresetChosen(palette_place("Simple shapes"))));
    assert!(app.holding_a_part());
    let strength = app.brush.strength;
    // Out to the left and then to the right, the strength looked at after
    // each move. A move is kept until the next frame or the next message
    // (`Hani::pointer_in`), so each is followed by a frame, as on screen.
    // Without the frames no move was taken in, the cursor stayed where the
    // drag began, and this passed with its guard taken out.
    for step in (-10..=0).rev().chain(1..=10) {
        let at = MIDDLE + Vec2::new(step as f32 * 12.0, 0.0);
        update(&mut app, moved(at));
        update(&mut app, Message::Frame);
        assert_eq!(app.cursor, Some(at), "the move was not taken in");
        assert!(app.sizing.is_some(), "the U drag ended");
        assert_eq!(app.brush.strength, strength, "the drag moved a part's strength, at {step}");
    }
}
