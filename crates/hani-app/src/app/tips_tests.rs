// SPDX-License-Identifier: AGPL-3.0-only

//! What the tips say beside what their controls say (issue 206), asked of
//! every screen a test can put up.

use std::collections::BTreeMap;

use super::booleans::BooleanMessage;
use super::lighting::LightingMessage;
use super::pressing::{Control, Screen, stands_down};
use super::takes::takes_tests::{every_row, set_up_in};
use super::test_support::*;
use super::top_card::TopCard;
use super::*;

/// Every screen: each tool with each tab of its dock, either card at the
/// pointer, each menu of the bar and each card over the interface. Not every
/// state of each: *Still saving* is up for a close and not for a file.
fn on_every_screen(mut look: impl FnMut(&str, &Hani)) {
    let new = || {
        let mut app = app();
        app.page = None;
        app.expanded = [true; PanelSection::ALL.len()];
        app
    };
    for row in every_row() {
        let mut app = set_up_in(new(), row);
        for tab in DockTab::ALL {
            update(&mut app, Message::Workspace(WorkspaceMessage::TabChosen(tab)));
            look(&format!("{row:?}, {tab:?}"), &app);
        }
        let at = Vec2::new(400.0, 300.0);
        app.menu = Some(OpenMenu::Tool(at));
        look(&format!("{row:?}, the card"), &app);
        app.menu = None;
        app.menu = Some(OpenMenu::Palette(at));
        look(&format!("{row:?}, the palette"), &app);
    }
    for menu in TopMenu::ALL {
        let mut app = new();
        app.menu = Some(OpenMenu::Title(menu));
        look(&format!("{menu:?}"), &app);
    }
    for &card in TopCard::ALL {
        let mut app = new();
        if super::top_card_tests::open(&mut app, card) {
            look(&format!("{card:?}"), &app);
        }
    }
    let mut app = new();
    app.confirm = Some(PendingAction::NewSculpt);
    look("Confirm", &app);
    // The two that `open` leaves out: a name taken in the browser's store, and
    // a close that has waited long for an export.
    let mut app = new();
    app.shelf.taken.push_back("a sculpt".to_string());
    assert_eq!(app.top_card_drawn().map(|(card, _)| card), Some(TopCard::NameTaken));
    look("NameTaken", &app);
    let folder = Scratch::new("tips-still-saving");
    let mut app = app_of_its_own_over(6.0);
    app.page = None;
    let hold = super::exporting::exporting_tests::held_export(&mut app, ExportFormat::Stl, &folder);
    update(&mut app, Message::TitleBar(TitleBarMessage::CloseRequested(the_window())));
    app.offer_to_go_on(web_time::Instant::now() + super::save_waits::PATIENCE);
    assert_eq!(app.top_card_drawn().map(|(card, _)| card), Some(TopCard::StillSaving));
    look("StillSaving", &app);
    drop((app, hold));
    // What wants more than a new window: two bodies in a combining folder with
    // its joins shown, more than one light, a paint looked for, a piece on
    // the workbench, a ring round a part, the revolve's axis.
    let combined = |app: &mut Hani| {
        let workspace = app.desk.now;
        update(app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Transform)));
        update(
            app,
            Message::Outliner(OutlinerMessage::PrimitiveAdded(hani_core::PrimitiveKind::Cube)),
        );
        update(app, Message::Outliner(OutlinerMessage::Selected(app.doc.nodes()[0].id)));
        let below = Message::Boolean(BooleanMessage::WithBelow(hani_core::combine::BoolOp::Add));
        update(app, below);
        let folder = app.doc.nodes().iter().find(|node| !node.is_body()).expect(&app.status).id;
        update(app, Message::Boolean(BooleanMessage::Joins(folder)));
        update(app, Message::Workspace(WorkspaceMessage::Chosen(workspace)));
    };
    type State<'a> = (&'a str, &'a dyn Fn(&mut Hani));
    let states: [State; 7] = [
        ("two bodies combined", &combined),
        ("another light", &|app| {
            update(app, Message::Lighting(LightingMessage::Added));
        }),
        ("a paint looked for", &|app| {
            update(app, Message::Rack(RackMessage::Searching));
        }),
        ("a brush's key", &|app| {
            update(app, Message::Keys(KeysMessage::MenuOpened(0)));
            app.stats_open = true;
        }),
        ("a brush to add", &|app| {
            update(app, Message::Studio(StudioMessage::AddToggled));
        }),
        ("the workbench", &|app| {
            update(app, Message::Workbench(WorkbenchMessage::Opened(Piece::Ball)));
        }),
        ("the revolve's axis", &|app| {
            update(app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Transform)));
            update(app, Message::Revolve(RevolveMessage::Armed(true)));
        }),
    ];
    for (name, state) in states {
        for workspace in Workspace::ALL {
            let mut app = new();
            update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(workspace)));
            state(&mut app);
            for tab in DockTab::ALL {
                update(&mut app, Message::Workspace(WorkspaceMessage::TabChosen(tab)));
                look(&format!("{name}, {workspace:?}, {tab:?}"), &app);
            }
        }
    }
}

/// Every control with what it says on hover, and every word in none, with the
/// first screen it is on. A greyed one says its reason (`crate::ui::tip_greyed`),
/// and not the name a walk finds it by.
fn every_control() -> BTreeMap<(Vec<String>, Option<String>), String> {
    let mut found = BTreeMap::new();
    on_every_screen(|screen, app| {
        let mut view = None;
        let greyed = crate::ui::greyed_tips_drawn_by(|| view = Some(app.view()));
        let mut screen_up = Screen::of(view.expect("a view"));
        for Control { words, tip, .. } in screen_up.controls() {
            let tip = tip.map(|tip| {
                let why = greyed.iter().find(|greyed| greyed.name == tip);
                why.map_or(tip, |greyed| greyed.why.to_string())
            });
            found.entry((words, tip)).or_insert_with(|| screen.to_string());
        }
    });
    found
}

/// Each control's words beside its tip, to be read. An instrument, run by
/// hand:
///
///     cargo nextest run -p hani-app --run-ignored only --no-capture every_tip_beside_its_label
#[test]
#[ignore = "a list to read, not a claim: run by hand"]
fn every_tip_beside_its_label() {
    if stands_down("the tips") {
        return;
    }
    for ((words, tip), screen) in every_control() {
        println!("{}\t{}\t{screen}", words.join(" / "), tip.unwrap_or_default());
    }
}

/// No tip says its label over again: every control that has both words and a
/// tip, on every screen.
#[test]
fn no_tip_says_its_label_again() {
    if stands_down("tips that repeat") {
        return;
    }
    let again: Vec<String> = every_control()
        .into_iter()
        .filter_map(|((words, tip), screen)| {
            let tip = tip?;
            let whole = words.join(" ");
            let repeats = words.iter().chain([&whole]).any(|label| crate::ui::repeats(label, &tip));
            repeats.then(|| format!("{whole:?} says {tip:?} ({screen})"))
        })
        .collect();
    assert!(again.is_empty(), "tips that say their label again:\n{}", again.join("\n"));
}

/// What a press at `at` sends, but for what the view hears of every press.
fn sent_from(screen: &mut Screen, at: iced::Point) -> String {
    let mut sent = screen.press_at(at);
    sent.retain(|message| !matches!(message, Message::Pointer(_) | Message::PressedElsewhere));
    format!("{sent:?}")
}

/// What takes a press and has for its word a sign, a number or an
/// abbreviation, has a tip (`crate::ui::says_nothing`).
///
/// A walk of the screen meets words and tips, so what has neither, not so much
/// as an empty text, is not met here. An icon, a picture and a swatch take
/// their tip where they are made, and a button round an empty text or a space
/// is found in the source (`a_button_with_no_word_made_by_hand_has_a_tip`). A
/// checkbox with no label, or an empty text by way of a variable, is found by
/// nobody but a reader.
///
/// A word that is in no tip's control and says nothing is pressed. If the
/// press sends something, the control is named by another word that sends the
/// same (a menu's entry by its key, a brush by the number on its tile), or not
/// at all.
#[test]
fn what_has_no_word_has_a_tip() {
    if stands_down("controls with no word") {
        return;
    }
    let mut unnamed = BTreeMap::new();
    on_every_screen(|on, app| {
        let mut screen = Screen::of(app.view());
        let bare: Vec<(String, iced::Point)> = screen
            .controls()
            .into_iter()
            .filter(|control| control.tip.is_none())
            .filter(|control| control.at.width > 0.0 && control.at.height > 0.0)
            .map(|control| (control.words.concat(), control.at.center()))
            .collect();
        for (word, at) in bare.iter().filter(|(word, _)| crate::ui::says_nothing(word)) {
            let sent = sent_from(&mut screen, *at);
            // Nothing, or a place on the picture that the words lie over (the
            // snip's).
            if sent == "[]" || sent.contains("Point {") {
                continue;
            }
            let named = bare
                .iter()
                .filter(|(other, _)| !crate::ui::says_nothing(other))
                .any(|(_, at)| sent_from(&mut screen, *at) == sent);
            if !named {
                unnamed.entry((word.clone(), sent)).or_insert_with(|| on.to_string());
            }
        }
    });
    let unnamed: Vec<String> =
        unnamed.iter().map(|((word, sent), on)| format!("{word:?} sends {sent} ({on})")).collect();
    assert!(unnamed.is_empty(), "controls with no word and no tip:\n{}", unnamed.join("\n"));
}
