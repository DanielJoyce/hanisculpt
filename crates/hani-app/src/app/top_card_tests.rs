// SPDX-License-Identifier: AGPL-3.0-only

//! The question about the work is on top of whatever else is open, and Escape
//! answers the card that is drawn (issue 823).

use super::test_support::*;
use super::top_card::TopCard;
use super::*;
use crate::message::{DesignerMessage, SnipMessage};

fn escape(app: &mut Hani) {
    let key = iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape);
    update(app, Message::KeyPressed { key, modifiers: iced::keyboard::Modifiers::empty() });
}

/// Open `card`, if a person may have it open when the window is closed or an
/// install ends.
fn open(app: &mut Hani, card: TopCard) -> bool {
    match card {
        // Over the question by design, and the question itself.
        TopCard::StillSaving | TopCard::NameTaken | TopCard::Confirm => return false,
        TopCard::Snip => {
            let screenshot = iced::window::Screenshot {
                rgba: vec![0; 16].into(),
                size: iced::Size::new(2, 2),
                scale_factor: 1.0,
            };
            update(app, Message::Snip(SnipMessage::Started));
            update(app, Message::Snip(SnipMessage::Captured(screenshot)));
        }
        TopCard::Welcome => update(app, Message::WelcomeOpened),
        TopCard::Shortcuts => app.shortcuts = true,
        TopCard::Help => app.help.open = true,
        TopCard::About => app.about_open = true,
        TopCard::Shelf => app.shelf.open = true,
        TopCard::Preferences => app.preferences = true,
        TopCard::Designer => update(app, Message::Designer(DesignerMessage::New)),
        TopCard::Delete => {
            update(app, Message::PrimitiveAdded(hani_core::PrimitiveKind::Cube));
            app.delete_prompt_bytes = 0;
            update(app, Message::BodyDeleted);
        }
        // Raised as that one is, and drawn after it.
        TopCard::Merge | TopCard::Split => return false,
        TopCard::BugReport => update(app, Message::BugReportOpened),
        TopCard::Orient => app.orient_prompt = Some(hani_core::Facing::Up),
    }
    assert_eq!(app.top_card(), Some(card), "the fixture did not open it");
    true
}

#[test]
fn the_question_of_a_quit_or_a_restart_is_over_every_other_card() {
    let mut opened = 0;
    for card in TopCard::ALL {
        for restart in [false, true] {
            let scratch = Scratch::new("top-card");
            let mut app = app_over(scratch.places());
            app.welcome = false;
            with_an_update(&mut app, &scratch);
            press(&mut app, centre_of_viewport());
            release(&mut app);
            let id = iced::window::Id::unique();
            if restart {
                update(&mut app, Message::UpdateInstallRequested(id));
                update(&mut app, Message::ConfirmAnswered(ConfirmChoice::Discard));
                press(&mut app, centre_of_viewport());
                release(&mut app);
            }
            if !open(&mut app, card) {
                continue;
            }
            opened += 1;
            update(
                &mut app,
                match restart {
                    true => Message::UpdateInstalled(id, Ok(2)),
                    false => Message::CloseRequested(id),
                },
            );
            let case = format!("{card:?}, restart {restart}");
            assert_eq!(app.top_card(), Some(TopCard::Confirm), "{case}: the question is under it");
            // Escape answers the question, and the card is there again. The
            // welcome screen went as the question came.
            escape(&mut app);
            assert!(app.confirm.is_none(), "{case}: Escape did not reach the question");
            let under = (card != TopCard::Welcome).then_some(card);
            assert_eq!(app.top_card(), under, "{case}: Escape took more than the question");
        }
    }
    assert_eq!(opened, 22, "cards that were opened");
}
