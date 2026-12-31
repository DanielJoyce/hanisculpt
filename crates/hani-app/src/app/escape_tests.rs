// SPDX-License-Identifier: AGPL-3.0-only

//! What Escape puts away, a press at a time: a card, then the menu that is
//! up, then what is in hand under them (issue 455).

use super::test_support::*;
use super::*;
use crate::message::{MeasureMessage, RevolveMessage, TopMenu, Workspace};

const MENUS: [&str; 4] = ["the title bar's", "the tool's card", "the cube's", "the palette"];

/// Bring a menu up over whatever is in hand.
fn bring_up(app: &mut Hani, menu: &str) {
    let at = Vec2::new(300.0, 200.0);
    match menu {
        "the title bar's" => app.menu = Some(OpenMenu::Title(TopMenu::Edit)),
        "the tool's card" => app.menu = Some(OpenMenu::Tool(at)),
        "the cube's" => {
            let facing = hani_core::Facing::Front;
            app.menu = Some(OpenMenu::Cube(CubeMenu { at, facing }));
        }
        _ => app.menu = Some(OpenMenu::Palette(at)),
    }
    assert!(app.menu.is_some(), "{menu} is not up");
}

/// What a person may be in the middle of, by the messages that begin it.
const UNDER: [&str; 12] = [
    "a rename",
    "the shapes to add",
    "the row of keys",
    "measure",
    "revolve",
    "the bodies apart",
    "solo",
    "see-through",
    "the gizmo",
    "the cut",
    "a line being drawn",
    "part",
];

fn begin(app: &mut Hani, what: &str) {
    let body = app.doc.active();
    match what {
        "a rename" => update(app, Message::Outliner(OutlinerMessage::RenameBegan(body))),
        "the shapes to add" => {
            update(app, Message::Outliner(OutlinerMessage::PrimitiveMenuToggled))
        }
        "the row of keys" => update(app, Message::KeyMenuOpened(0)),
        "measure" => update(app, Message::Measure(MeasureMessage::Armed(true))),
        "revolve" => update(app, Message::Revolve(RevolveMessage::Armed(true))),
        "the bodies apart" => app.toggle_explode(),
        "solo" => update(app, Message::Outliner(OutlinerMessage::SoloEntered(body))),
        "see-through" => update(app, Message::Explode(ExplodeMessage::OthersSeeThroughToggled)),
        "the gizmo" => update(app, Message::ToolChanged(Tool::Transform)),
        "the cut" => update(app, Message::ToolChanged(Tool::Cut)),
        "a line being drawn" => {
            // Taken up again, it is put down.
            if app.tool != Tool::Cut {
                update(app, Message::ToolChanged(Tool::Cut));
            }
            press(app, iced::Vector::new(SIZE.x * 0.2, SIZE.y * 0.5));
            let position = iced::Vector::new(SIZE.x * 0.5, SIZE.y * 0.4);
            app.on_pointer(crate::message::PointerEvent::Moved { position, size: SIZE });
        }
        _ => {
            update(app, Message::WorkspaceChosen(Workspace::Transform));
            update(app, Message::ToolChanged(Tool::Part));
        }
    }
}

/// Which of [`UNDER`] is so now.
fn is_so(app: &Hani, what: &str) -> bool {
    match what {
        "a rename" => app.renaming.is_some(),
        "the shapes to add" => app.adding,
        "the row of keys" => app.key_menu.is_some(),
        "measure" => app.measure.armed,
        "revolve" => app.revolve.armed,
        "the bodies apart" => app.exploded(),
        "solo" => app.solo.is_some(),
        "see-through" => app.explode.see_through,
        "the gizmo" => app.tool == Tool::Transform,
        "the cut" => app.tool == Tool::Cut,
        "a line being drawn" => app.sketch.sketcher.is_up(),
        _ => app.tool == Tool::Part,
    }
}

fn two_bodies() -> Hani {
    let mut app = with_ball(10.0);
    app.page = None;
    update(
        &mut app,
        Message::Outliner(OutlinerMessage::PrimitiveAdded(hani_core::PrimitiveKind::Cube)),
    );
    app
}

/// A menu is drawn over what is in hand, so Escape is for the menu, and the
/// next for what is under it. With the gizmo in hand it threw the placement
/// away and left the menu.
#[test]
fn escape_puts_a_menu_away_and_nothing_under_it() {
    let mut wrong = Vec::new();
    for what in UNDER {
        for menu in MENUS {
            let mut app = two_bodies();
            begin(&mut app, what);
            assert!(is_so(&app, what), "{what} was not begun: {}", app.status);
            bring_up(&mut app, menu);
            escape(&mut app);
            if app.menu.is_some() || !is_so(&app, what) {
                wrong.push(format!(
                    "{menu} over {what}: menu up {}, still in hand {}",
                    app.menu.is_some(),
                    is_so(&app, what)
                ));
                continue;
            }
            escape(&mut app);
            if is_so(&app, what) {
                wrong.push(format!("{what} is there after its own Escape"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}:\n{}", wrong.len(), wrong.join("\n"));
}

/// With two things in hand, one Escape puts away one of them.
#[test]
fn an_escape_puts_one_thing_away() {
    let mut wrong = Vec::new();
    for (at, one) in UNDER.into_iter().enumerate() {
        for two in UNDER.into_iter().skip(at + 1) {
            let mut app = two_bodies();
            begin(&mut app, one);
            begin(&mut app, two);
            // One may put the other down as it begins, and Transform takes the
            // gizmo up as a part is put down.
            let begun: Vec<_> = UNDER.into_iter().filter(|what| is_so(&app, what)).collect();
            escape(&mut app);
            let left = begun.iter().filter(|what| is_so(&app, what)).count();
            if left + 1 != begun.len() {
                wrong.push(format!("{one} and {two}: {begun:?}, and then {left}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}:\n{}", wrong.len(), wrong.join("\n"));
}
