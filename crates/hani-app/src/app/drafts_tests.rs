// SPDX-License-Identifier: AGPL-3.0-only

//! What is typed into a number and not entered, by the messages and views
//! the application makes (`ui/drafts.rs`; issues 459, 365 and 348).

use iced::keyboard::key::Named;
use iced::keyboard::{Key, Modifiers};

use super::context::RADIUS_KEY;
use super::lighting::{LampNumber, LightingMessage, Preset};
use super::pressing::Screen;
use super::takes::takes_tests::{every_row, set_up_in};
use super::test_support::{app, typed_in, update};
use super::*;
use crate::ui::{Drawn, Field, Surface, numbers_drawn_by};

const GLOBAL: &str = "lighting.global";
const STRENGTH: &str = LampNumber::Strength.key();

fn light(app: &mut Hani, message: LightingMessage) {
    update(app, Message::Lighting(message));
}

/// `app` with every panel open.
fn all_open(mut app: Hani) -> Hani {
    app.page = None;
    app.expanded = [true; PanelSection::ALL.len()];
    app
}

/// The numbers the whole interface draws.
fn seen(app: &Hani) -> Vec<Drawn> {
    numbers_drawn_by(|| drop(app.view()))
}

/// No two numbers on the screen at once share a field, with every tool in
/// hand and either card at the pointer: with two that did, what was typed in
/// one showed in the other (issue 348).
#[test]
fn no_two_numbers_on_the_screen_share_a_draft() {
    let mut twice = Vec::new();
    let mut in_two_places = false;
    for row in every_row() {
        let mut app = all_open(set_up_in(app(), row));
        for card in ["none", "menu", "palette"] {
            let at = Vec2::new(400.0, 300.0);
            app.menu = match card {
                "menu" => Some(OpenMenu::Tool(at)),
                "palette" => Some(OpenMenu::Palette(at)),
                _ => None,
            };
            for tab in DockTab::ALL {
                update(&mut app, Message::Workspace(WorkspaceMessage::TabChosen(tab)));
                let mut fields: Vec<Field> = seen(&app).iter().map(|drawn| drawn.field).collect();
                fields.sort();
                for pair in fields.windows(2) {
                    if pair[0] == pair[1] {
                        twice.push(format!("{row:?}, {card}, {tab:?}: {:?}", pair[0]));
                    }
                    in_two_places |= pair[0].name == pair[1].name;
                }
            }
        }
    }
    assert!(in_two_places, "no number was drawn in two places: the fixture tries nothing");
    assert!(twice.is_empty(), "{}", twice.join("\n"));
}

/// Typed on the bar, the radius is the bar's draft: *Enter* there sets it,
/// and the card's field shows the radius until then and after.
#[test]
fn a_number_typed_in_one_place_is_not_typed_in_the_other() {
    let mut app = all_open(app());
    let radius = app.brush.radius;
    let [bar, card] = [Surface::Bar, Surface::Pointer].map(|on| Field::from(RADIUS_KEY).on(on));
    update(&mut app, typed_in(bar, "4", radius));
    assert_eq!(app.drafts.over(bar, radius), Some("4"));
    assert_eq!(app.drafts.over(card, radius), None);
    // Set from the card, it is not the number typed over on the bar.
    let set = Box::new(Message::Brush(BrushMessage::Radius(radius + 1.0)));
    update(&mut app, Message::Field(FieldMessage::Set(card, set, crate::ui::Release::Nothing)));
    assert_eq!(app.drafts.over(bar, app.brush.radius), None, "a draft of a radius that is gone");
}

/// A change elsewhere leaves what is half typed in LIGHTING: the unpainted
/// material chosen, and its Reset (issue 365), another light's number, and
/// the lights' own checkbox. A change of the number itself does not.
#[test]
fn a_change_elsewhere_leaves_a_half_typed_number() {
    use super::lighting::Unpainted;
    let strength = |at| Field::of(STRENGTH, at);
    let mut app = app();
    light(&mut app, LightingMessage::Preset(Preset::Lightbox));
    let was = app.lighting.setting.lamps[0].number(LampNumber::Strength);
    update(&mut app, typed_in(strength(0), "1.", was));
    for elsewhere in [
        LightingMessage::Material(Unpainted::Resin),
        LightingMessage::MaterialReset,
        LightingMessage::Lamp(0, LampNumber::Round, 12.0),
        LightingMessage::Lamp(1, LampNumber::Strength, 0.4),
        LightingMessage::Global(0.9),
        LightingMessage::On(0, false),
    ] {
        light(&mut app, elsewhere.clone());
        assert_eq!(app.drafts.over(strength(0), was), Some("1."), "{elsewhere:?}");
    }
    light(&mut app, LightingMessage::Lamp(0, LampNumber::Strength, was + 0.1));
    let now = app.lighting.setting.lamps[0].number(LampNumber::Strength);
    assert_eq!(app.drafts.over(strength(0), now), None);
}

/// A number typed for one light is not shown under another with the same
/// number, nor under the one that takes its place when it is removed.
#[test]
fn a_number_typed_for_a_light_is_that_light_s() {
    let strength = |at| Field::of(STRENGTH, at);
    let mut app = app();
    light(&mut app, LightingMessage::Preset(Preset::Lightbox));
    for at in 0..2 {
        light(&mut app, LightingMessage::Lamp(at, LampNumber::Strength, 0.5));
    }
    update(&mut app, typed_in(strength(0), "1.", 0.5));
    assert_eq!(app.drafts.over(strength(1), 0.5), None);
    for at in 0..2 {
        light(&mut app, LightingMessage::Chosen(at));
        let drawn = numbers_drawn_by(|| drop(app.lighting_block()));
        let fields: Vec<Field> =
            drawn.iter().map(|drawn| drawn.field).filter(|field| field.name == STRENGTH).collect();
        assert_eq!(fields, [strength(at as u64)], "light {at} is drawn as another");
    }
    light(&mut app, LightingMessage::Removed(0));
    assert_eq!(app.drafts.over(strength(0), 0.5), None, "typed for the light removed");
}

/// What is typed in a field that has gone from the screen goes with it, and
/// one still on it stays through any number of views.
#[test]
fn a_draft_goes_with_its_field() {
    let mut app = all_open(app());
    let bar = Field::from(RADIUS_KEY).on(Surface::Bar);
    let radius = app.brush.radius;
    update(&mut app, typed_in(bar, "4", radius));
    let global = app.lighting.setting.global;
    update(&mut app, typed_in(GLOBAL, "1.", global + 1.0));
    for _ in 0..3 {
        assert!(seen(&app).iter().any(|drawn| drawn.field == bar), "no radius on the bar");
        update(&mut app, Message::Frame);
    }
    assert_eq!(app.drafts.get(bar), Some("4"));
    assert_eq!(app.drafts.get(GLOBAL), None, "typed over a value that is gone, and kept");
    update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Print)));
    assert!(!seen(&app).iter().any(|drawn| drawn.field == bar), "the fixture: it is still there");
    update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Sculpt)));
    assert_eq!(app.drafts.get(bar), None);
}

/// The radius alone on a screen, pressed so that its field has the keyboard,
/// with what is in it chosen.
fn in_the_field(app: &Hani) -> Screen<'_> {
    let mut screen =
        Screen::of(app.radius_number(false, super::takes::State::Live).expect("a radius"));
    screen.press_at(iced::Point::new(super::pressing::WIDTH - 20.0, 12.0));
    screen.type_keys(&[Key::Character("a".into())], Modifiers::COMMAND);
    screen
}

/// Digits and *Enter* that come between two frames are all heard: *Enter*
/// sends the number typed and not the one the field was drawn with. Seen on
/// a screen drawn slowly, where "30 mm" and *Enter* changed nothing.
#[test]
fn enter_sends_what_was_typed_since_the_field_was_drawn() {
    if super::pressing::stands_down("a number typed") {
        return;
    }
    let mut app = app();
    let typed = ["4", ".", "5"].map(|key| Key::Character(key.into()));
    let keys = [&typed[..], &[Key::Named(Named::Enter)]].concat();
    let said = in_the_field(&app).type_keys(&keys, Modifiers::empty());
    for message in said {
        update(&mut app, message);
    }
    assert_eq!(app.brush.radius, 4.5);
    assert!(app.drafts.is_empty());
}

/// *Enter* on its own, frames after the digits, sends what is typed: the
/// ordinary road, where the field was drawn with the draft in it.
#[test]
fn enter_sends_what_the_field_was_drawn_with() {
    if super::pressing::stands_down("a number typed") {
        return;
    }
    let mut app = app();
    let radius = app.brush.radius;
    update(&mut app, typed_in(RADIUS_KEY, "4", radius));
    let enter = [Key::Named(Named::Enter)];
    let said = in_the_field(&app).type_keys(&enter, Modifiers::empty());
    for message in said {
        update(&mut app, message);
    }
    assert_eq!(app.brush.radius, 4.0);
    assert!(app.drafts.is_empty());
}

/// *Escape* in the field: what was typed in it goes, and what was typed in
/// another stays, though it was typed later. A second *Escape* is not the
/// field's, which gave the keyboard up at the first.
#[test]
fn escape_lets_go_of_what_was_typed_in_the_field() {
    if super::pressing::stands_down("a number typed") {
        return;
    }
    let mut app = app();
    let (radius, global) = (app.brush.radius, app.lighting.setting.global);
    update(&mut app, typed_in(RADIUS_KEY, "4", radius));
    update(&mut app, typed_in(GLOBAL, "1.", global));
    let escape = [Key::Named(Named::Escape)];
    let (first, second) = {
        let mut screen = in_the_field(&app);
        let first = screen.type_keys(&escape, Modifiers::empty());
        (first, screen.type_keys(&escape, Modifiers::empty()))
    };
    assert!(second.is_empty(), "{second:?}");
    for message in first {
        update(&mut app, message);
    }
    assert_eq!(app.drafts.get(RADIUS_KEY), None);
    assert_eq!(app.drafts.get(GLOBAL), Some("1."), "Escape in one field dropped another's");
    assert_eq!(app.brush.radius, radius);
}

/// *Enter* again, with nothing typed since, sends nothing again: a number
/// whose release makes an undo entry would make two.
#[test]
fn a_second_enter_sends_nothing_again() {
    if super::pressing::stands_down("a number typed") {
        return;
    }
    let app = app();
    let enter = Key::Named(Named::Enter);
    let keys = [Key::Character("4".into()), enter.clone(), enter];
    let said = in_the_field(&app).type_keys(&keys, Modifiers::empty());
    let sets = said.iter().filter(|message| {
        let Message::Field(FieldMessage::Set(_, carried, _)) = message else { return false };
        !matches!(**carried, Message::Field(FieldMessage::Dropped(_)))
    });
    assert_eq!(sets.count(), 1, "{said:?}");
}

/// The fields named `name` that the whole interface draws.
fn fields_named(app: &Hani, name: &str) -> Vec<Field> {
    seen(app).iter().map(|drawn| drawn.field).filter(|field| field.name == name).collect()
}

/// A soft join typed for one row is that row's while the list moves under
/// it: hidden, the row after it stands in its place, and *Enter* there set
/// the join of that one. Past sixteen rows they shared a field besides.
#[test]
fn a_join_typed_for_a_row_is_that_row_s() {
    use super::booleans::{BooleanMessage, soft_field};
    let mut app = all_open(super::test_support::with_ball(6.0));
    for _ in 0..19 {
        update(&mut app, Message::Outliner(OutlinerMessage::Duplicated));
    }
    let first = app.doc.nodes()[0].id;
    update(&mut app, Message::Outliner(OutlinerMessage::Selected(first)));
    let below = BooleanMessage::WithBelow(hani_core::combine::BoolOp::Cut);
    update(&mut app, Message::Boolean(below));
    let folder = app.doc.nodes()[0].id;
    let bodies = app.doc.nodes().iter().filter(|node| node.is_body());
    for body in bodies.map(|node| node.id).collect::<Vec<_>>() {
        app.doc.move_to_folder(body, Some(folder));
    }
    update(&mut app, Message::Boolean(BooleanMessage::Joins(folder)));
    let joins = |app: &Hani| -> Vec<Field> {
        app.doc.operands(folder).iter().skip(1).map(|(row, _)| soft_field(*row)).collect()
    };
    let before = joins(&app);
    assert!(before.len() > 16, "{} rows", before.len());
    assert_eq!(fields_named(&app, "boolean.soft"), before);
    let row = app.doc.operands(folder)[1].0;
    update(&mut app, typed_in(before[0], "3", 0.0));
    update(&mut app, Message::Outliner(OutlinerMessage::VisibilityToggled(row)));
    assert_eq!(fields_named(&app, "boolean.soft"), before[1..]);
    update(&mut app, Message::Frame);
    assert!(app.drafts.is_empty(), "typed for a row that is not drawn");
}

/// An opacity typed for one body's layer is not shown under another body's,
/// whose layers have the same numbers, nor under another layer.
#[test]
fn an_opacity_typed_for_a_layer_is_that_layer_s() {
    let mut app = all_open(app());
    let ball = app.doc.active();
    update(
        &mut app,
        Message::Outliner(OutlinerMessage::PrimitiveAdded(hani_core::PrimitiveKind::Cube)),
    );
    let cube = app.doc.active();
    update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Paint)));
    let mut fields = Vec::new();
    for body in [ball, cube] {
        update(&mut app, Message::Outliner(OutlinerMessage::Selected(body)));
        for _ in 0..2 {
            update(&mut app, Message::Layers(LayersMessage::Added));
            let mut drawn = Vec::new();
            for tab in DockTab::ALL {
                update(&mut app, Message::Workspace(WorkspaceMessage::TabChosen(tab)));
                drawn.extend(fields_named(&app, "layer.opacity"));
            }
            assert!(!drawn.is_empty(), "no layer's opacity is drawn");
            fields.push(drawn[0]);
        }
    }
    let all = fields.len();
    fields.sort();
    fields.dedup();
    assert_eq!(fields.len(), all, "two layers share a field: {fields:?}");
}

/// Driven through the application: typing holds a draft and changes
/// nothing, and the message a submit or a slider sends sets the value
/// and lets the draft go.
#[test]
fn a_draft_lasts_until_its_number_is_set() {
    let mut app = Hani::with_tablet(crate::tablet::Tablet::inert());
    let before = app.brush.radius;
    drop(app.update(crate::app::test_support::typed_in("brush.radius", "4.", before)));
    assert_eq!(app.drafts.get("brush.radius"), Some("4."));
    assert_eq!(app.brush.radius, before, "typing alone set the radius");
    drop(app.update(Message::Field(FieldMessage::Set(
        "brush.radius".into(),
        Box::new(Message::Brush(BrushMessage::Radius(4.0))),
        crate::ui::Release::Nothing,
    ))));
    assert_eq!(app.brush.radius, 4.0);
    assert!(app.drafts.is_empty(), "the draft outlived the value it was typed against");
    drop(app.update(crate::app::test_support::typed_in("brush.radius", "nonsense", 4.0)));
    drop(app.update(Message::Field(FieldMessage::Set(
        "brush.radius".into(),
        Box::new(Message::Field(FieldMessage::Dropped("brush.radius".into()))),
        crate::ui::Release::Nothing,
    ))));
    assert_eq!(app.brush.radius, 4.0);
    assert!(app.drafts.is_empty());
}
