// SPDX-License-Identifier: AGPL-3.0-only

//! PLACE and MODELS (issue 270, piece 3b), and the strength and falloff
//! that a part in hand does not read (issue 333).

use glam::Vec2;

use super::super::folds::Panel;
use super::super::takes::State;
use super::super::test_support::app_of_its_own;
use super::super::{Hani, Insert, SizingTarget};
use crate::app::{
    AddMessage, BrushMessage, DockTab, KeysMessage, ModelsMessage, PanelSection, Rail,
    StudioMessage, Workspace, WorkspaceMessage,
};
use crate::message::{Message, PointerEvent};

/// In folders of its own: a test here builds a window for each part, and
/// keeps a brush under one name in two of them.
fn app() -> Hani {
    let mut app = app_of_its_own();
    app.page = None;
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
        let mut messages = vec![Message::Workspace(WorkspaceMessage::Chosen(now))];
        if now == Workspace::Sculpt {
            messages.push(Message::Keys(KeysMessage::Library(0)));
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
        (
            "a map changed",
            opened(vec![chosen("Stud"), Message::Brush(BrushMessage::Radius(3.75))]),
            false,
        ),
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
            update(&mut app, Message::Workspace(WorkspaceMessage::TabChosen(DockTab::Tool)));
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
            // and a cable's thickness and the Stroke strip besides (issues
            // 443 and 592);
            // and the size, the greyed strength and falloff, the mirror
            // planes and the greyed Stroke strip in Sculpt.
            let bar = app.context_bar_items().len();
            let cable = app.inserts.what.is_some_and(|what| what.is_cable());
            let want = if now == Workspace::Transform { 2 + 2 * usize::from(cable) } else { 6 };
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
    update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Sculpt)));
    update(&mut app, Message::Keys(KeysMessage::Library(0)));
    let weight = |app: &Hani| app.takes().weight.number.on;
    assert_eq!(weight(&app).bar, State::Live, "greyed with a brush in hand");
    assert_eq!(app.takes().falloff.on.bar, State::Live);
    update(&mut app, Message::Studio(StudioMessage::PresetChosen(palette_place("Simple shapes"))));
    assert!(app.holding_a_part());
    assert_eq!(weight(&app).bar, State::Greyed, "Strength with a shape in hand");
    assert_eq!(app.takes().falloff.on.bar, State::Greyed, "the falloff with a shape in hand");
    assert_eq!(app.takes().radius.number.on.bar, State::Live, "the size with a shape in hand");
    // Size, the greyed strength and falloff, the name, the mirror planes
    // and the greyed Stroke strip.
    assert_eq!(app.context_bar_items().len(), 6);
    // The Space card, which Space and the pen's Menu button both open,
    // offers them as the bar does: as `Hani::takes` says, so greyed.
    assert_eq!(weight(&app).card, State::Greyed, "the card's strength in Sculpt");
    // The mask taken up over the part: the mask's strength is its own.
    update(&mut app, Message::RailChosen(Rail::Mask));
    assert!(app.inserting());
    assert_eq!(weight(&app).bar, State::Live, "the mask's strength is greyed");
    update(&mut app, Message::RailChosen(Rail::Mask));
    assert_eq!(weight(&app).bar, State::Greyed);
    // Transform: Place in hand, and neither is on the bar or the card.
    update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Transform)));
    update(&mut app, Message::Studio(StudioMessage::PresetChosen(palette_place("Simple shapes"))));
    assert_eq!(app.rail_lit(), Rail::Place);
    assert_eq!(app.context_bar_items().len(), 2, "strength or falloff on the bar in Transform");
    assert_eq!(weight(&app).card, State::Absent, "strength on the Space card in Transform");
}

/// The pointer over the view, somewhere in its middle.
const MIDDLE: Vec2 = Vec2::new(320.0, 300.0);

/// The viewport's size, as the pointer's events carry it.
const SIZE: iced::Vector = iced::Vector::new(640.0, 620.0);

/// The pointer moved to `at` over the view.
fn moved(at: Vec2) -> Message {
    Message::Pointer(PointerEvent::Moved { position: iced::Vector::new(at.x, at.y), size: SIZE })
}

/// A drag of S or U by its key's message and ten moves of the pointer to
/// the right, each taken in by a frame as on screen: whether the key took
/// the pointer, as well as what the drag moved. A sizing under way owns
/// the pointer, so a press with U held would size and not set the part
/// down (`DragKind::Sizing`).
fn drag(app: &mut Hani, what: SizingTarget) -> bool {
    update(app, moved(MIDDLE));
    update(app, Message::Frame);
    update(app, Message::Brush(BrushMessage::SizingStarted(what)));
    let owned = app.sizing.is_some();
    for step in 1..=10 {
        let at = MIDDLE + Vec2::new(step as f32 * 12.0, 0.0);
        update(app, moved(at));
        update(app, Message::Frame);
        assert_eq!(app.cursor, Some(at), "the move was not taken in");
    }
    update(app, Message::Brush(BrushMessage::SizingEnded(what)));
    owned
}

/// The U drag, by its key's message and the pointer's moves, with a part
/// in hand in Sculpt: the strength is where it was, and the S drag still
/// sizes. With a brush in hand the same drag moves the strength.
#[test]
fn the_u_drag_does_nothing_over_a_part() {
    let mut app = app();
    update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Sculpt)));
    update(&mut app, Message::Keys(KeysMessage::Library(0)));
    let strength = app.brush.strength;
    assert!(drag(&mut app, SizingTarget::Weight), "U did not take the pointer over a brush");
    assert_ne!(app.brush.strength, strength, "the U drag did not move a brush's strength");

    update(&mut app, Message::Studio(StudioMessage::PresetChosen(palette_place("Simple shapes"))));
    assert!(app.holding_a_part());
    let strength = app.brush.strength;
    assert!(!drag(&mut app, SizingTarget::Weight), "U took the pointer over a part");
    assert_eq!(app.brush.strength, strength, "the U drag moved a part's strength");
    let radius = app.brush.radius;
    assert!(drag(&mut app, SizingTarget::Radius), "S did not take the pointer over a part");
    assert_ne!(app.brush.radius, radius, "the S drag did not size the part");

    // In Transform, with Place in hand, the same.
    update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Transform)));
    update(&mut app, Message::Studio(StudioMessage::PresetChosen(palette_place("Simple shapes"))));
    let strength = app.brush.strength;
    drag(&mut app, SizingTarget::Weight);
    assert_eq!(app.brush.strength, strength, "the U drag moved a part's strength in Transform");
}

/// U held, and a part taken up while it is: the drag goes on moving
/// nothing. (The guard at the drag's start does not see it.)
#[test]
fn a_part_taken_up_under_the_u_drag_is_not_weighed() {
    let mut app = app();
    update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Sculpt)));
    update(&mut app, Message::Keys(KeysMessage::Library(0)));
    update(&mut app, moved(MIDDLE));
    update(&mut app, Message::Brush(BrushMessage::SizingStarted(SizingTarget::Weight)));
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

/// What can be lit in Transform, from a new window: Place in hand, Measure
/// taken up over it, Measure with nothing in hand, and the gizmo. With
/// whether a part is in hand in each.
fn every_rail_of_transform() -> Vec<(&'static str, Hani, Rail, bool)> {
    let opened = |also: &[Message]| {
        let mut app = app();
        update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Transform)));
        for message in also {
            update(&mut app, message.clone());
        }
        app
    };
    let take = || Message::Studio(StudioMessage::PresetChosen(palette_place("Simple shapes")));
    vec![
        ("Place", opened(&[take()]), Rail::Place, true),
        (
            "Measure over a part",
            opened(&[take(), Message::RailChosen(Rail::Measure)]),
            Rail::Measure,
            true,
        ),
        ("Measure", opened(&[Message::RailChosen(Rail::Measure)]), Rail::Measure, false),
        ("the gizmo", opened(&[Message::RailChosen(Rail::Transform)]), Rail::Transform, false),
    ]
}

/// In Transform the Space card has no strength and no falloff, whatever is
/// lit. Measure taken up over a part leaves the part in hand, and the card
/// was keyed on Place being lit, so it showed both there, greyed (review
/// of pull request 349).
#[test]
fn the_space_card_has_no_strength_in_transform() {
    for (what, app, lit, holding) in every_rail_of_transform() {
        assert_eq!(app.rail_lit(), lit, "{what}");
        assert_eq!(app.holding_a_part(), holding, "{what}");
        let card = app.takes().weight.number.on.card;
        assert_eq!(card, State::Absent, "strength on the Space card under {what}");
    }
    // In Sculpt, with Measure up and nothing in hand, the card has both.
    let mut app = app();
    update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Sculpt)));
    update(&mut app, Message::Keys(KeysMessage::Library(0)));
    update(&mut app, Message::RailChosen(Rail::Measure));
    assert_eq!(app.rail_lit(), Rail::Measure);
    let card = app.takes().weight.number.on.card;
    assert_ne!(card, State::Absent, "no strength on the Space card under Measure in Sculpt");
}

/// The Space card as drawn: in Transform no Strength and no Falloff under
/// whatever is lit, and in Sculpt both, with a brush in hand and with a
/// part (issue 345: what `Hani::takes` decides, read off the card and not
/// off the description).
#[test]
fn the_space_card_as_drawn_weighs_only_outside_transform() {
    if super::super::pressing::stands_down("Space card as drawn") {
        return;
    }
    use super::super::pressing::Screen;
    for (what, app, _, _) in every_rail_of_transform() {
        let label = app.live_tool_label();
        let mut card = Screen::of(app.tool_menu(MIDDLE));
        assert!(card.shows(&label), "no card drawn under {what}");
        // No size either, as on the bar (issue 443): none of these is a cable.
        assert!(!card.shows("Radius"), "Radius on the Space card under {what}");
        assert!(!card.shows("Strength"), "Strength on the Space card under {what}");
        assert!(!card.shows("Falloff"), "Falloff on the Space card under {what}");
    }
    let mut app = app();
    update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Sculpt)));
    update(&mut app, Message::Keys(KeysMessage::Library(0)));
    for holding in [false, true] {
        if holding {
            let shapes = palette_place("Simple shapes");
            update(&mut app, Message::Studio(StudioMessage::PresetChosen(shapes)));
        }
        assert_eq!(app.holding_a_part(), holding);
        let mut card = Screen::of(app.tool_menu(MIDDLE));
        assert!(card.shows("Strength"), "no Strength on the card in Sculpt, part {holding}");
        assert!(card.shows("Falloff"), "no Falloff on the card in Sculpt, part {holding}");
    }
}

/// The falloff's shapes, pressed on the bar and on the Space card as
/// drawn: in Sculpt with a brush in hand each sends its own, and with a
/// part in hand they are drawn and send nothing (issue 333's greying,
/// pressed for issue 345).
#[test]
fn the_falloff_pressed_over_a_part_sends_nothing() {
    if super::super::pressing::stands_down("falloff over a part") {
        return;
    }
    use super::super::pressing::Screen;
    use hani_core::brush::compound::Shape;
    let mut app = app();
    update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Sculpt)));
    update(&mut app, Message::Keys(KeysMessage::Library(0)));
    let live = app.profile_in_hand().shape;
    let other = Shape::ALL.into_iter().find(|shape| *shape != live && shape.curve().is_some());
    let other = other.expect("a shape with a curve that is not the live one");
    let sends_its_own = |said: &[Message]| matches!(said, [Message::Brush(BrushMessage::Falloff(curve))] if Some(*curve) == other.curve());
    let said = Screen::of(app.context_bar()).press(other.label());
    assert!(sends_its_own(&said), "the bar's {} sent {said:?}", other.label());
    let said = Screen::of(app.tool_menu(MIDDLE)).press(other.label());
    assert!(sends_its_own(&said), "the card's {} sent {said:?}", other.label());

    update(&mut app, Message::Studio(StudioMessage::PresetChosen(palette_place("Simple shapes"))));
    assert!(app.holding_a_part());
    // The bar first presses a control that is live over a part, so
    // that "sent nothing" below is the shape's greying and not a press
    // that reached nothing (the review of pull request 362, T2).
    for shape in Shape::ALL {
        let mut bar = Screen::of(app.context_bar());
        let live = bar.press_tip("Mirror across X  X");
        assert!(matches!(live[..], [Message::SymmetryAxisToggled(_)]), "the bar's X: {live:?}");
        assert!(bar.shows(shape.label()), "the bar's {} is not drawn", shape.label());
        let said = bar.press(shape.label());
        assert!(said.is_empty(), "the bar's {} sent {said:?} over a part", shape.label());
        drop(bar);
        let mut card = Screen::of(app.tool_menu(MIDDLE));
        // Nothing on the card is a button live over a part since the
        // pattern is greyed there too (issue 443): the card's shapes sent
        // above with a brush in hand, and `press` refuses a shape drawn
        // where no press can reach it.
        let said = card.press(shape.label());
        assert!(said.is_empty(), "the card's {} sent {said:?} over a part", shape.label());
    }
}

/// In Transform the U drag takes nothing and moves no strength, whatever is
/// lit: the strength is the Sculpt brush's, which nothing in Transform
/// reads, and the gizmo's or Measure's U drag changed it out of sight.
#[test]
fn the_u_drag_moves_no_strength_in_transform() {
    for (what, mut app, _, _) in every_rail_of_transform() {
        let strength = app.brush.strength;
        assert!(!drag(&mut app, SizingTarget::Weight), "U took the pointer under {what}");
        assert_eq!(app.brush.strength, strength, "the U drag moved the strength under {what}");
    }
    // U held in Sculpt over a brush and Transform chosen with it held: the
    // drag under way goes on moving nothing.
    let mut app = app();
    update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Sculpt)));
    update(&mut app, Message::Keys(KeysMessage::Library(0)));
    update(&mut app, moved(MIDDLE));
    update(&mut app, Message::Frame);
    update(&mut app, Message::Brush(BrushMessage::SizingStarted(SizingTarget::Weight)));
    assert!(app.sizing.is_some(), "U did not take the pointer over a brush");
    update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Transform)));
    let strength = app.brush.strength;
    for step in 1..=10 {
        let at = MIDDLE + Vec2::new(step as f32 * 12.0, 0.0);
        update(&mut app, moved(at));
        update(&mut app, Message::Frame);
        assert_eq!(app.cursor, Some(at), "the move was not taken in");
        assert_eq!(app.brush.strength, strength, "the U drag went on in Transform, at {step}");
    }
    assert!(app.sizing.is_some(), "Transform ended the U drag: this row tests nothing");
}

/// U held over a brush, a part taken up and moved with, then put away: the
/// strength goes on from where it was, by the next move's travel alone,
/// and not by all the way travelled while the part was in hand.
#[test]
fn a_part_put_away_under_the_u_drag_goes_on_from_where_it_was() {
    let mut app = app();
    update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Sculpt)));
    update(&mut app, Message::Keys(KeysMessage::Library(0)));
    let step_to = |app: &mut Hani, step: i32| {
        let at = MIDDLE + Vec2::new(step as f32 * 12.0, 0.0);
        update(app, moved(at));
        update(app, Message::Frame);
        assert_eq!(app.cursor, Some(at), "the move was not taken in");
        app.brush.strength
    };
    step_to(&mut app, 0);
    update(&mut app, Message::Brush(BrushMessage::SizingStarted(SizingTarget::Weight)));
    assert!(app.sizing.is_some());
    // One move's worth with a brush in hand.
    let before = step_to(&mut app, 1);
    let one_move = step_to(&mut app, 2) - before;
    assert!(one_move > 0.0, "the U drag did not move a brush's strength");
    update(&mut app, Message::Studio(StudioMessage::PresetChosen(palette_place("Simple shapes"))));
    assert!(app.holding_a_part());
    let held = app.brush.strength;
    for step in 3..=8 {
        assert_eq!(step_to(&mut app, step), held, "the drag moved a part's strength");
    }
    update(&mut app, Message::Add(AddMessage::Chosen(None)));
    assert!(!app.holding_a_part(), "the part was not put away");
    assert!(app.sizing.is_some(), "the U drag ended");
    let after = step_to(&mut app, 9) - held;
    assert!(
        (after - one_move).abs() < 1e-5,
        "the strength moved {after} on the first move after the part, not {one_move}"
    );
}
