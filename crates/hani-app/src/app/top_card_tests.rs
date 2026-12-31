// SPDX-License-Identifier: AGPL-3.0-only

//! The question about the work is on top of whatever else is open, and Escape
//! answers the card that is drawn (issue 823).

use super::test_support::*;
use super::top_card::TopCard;
use super::*;
use crate::message::{DesignerMessage, SnipMessage};
use crate::pen::DeviceButtons;

fn escape(app: &mut Hani) {
    let key = iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape);
    update(app, Message::KeyPressed { key, modifiers: iced::keyboard::Modifiers::empty() });
}

/// The window, frozen for a snip.
fn frozen() -> iced::window::Screenshot {
    let size = iced::Size::new(80, 60);
    iced::window::Screenshot { rgba: vec![0; 80 * 60 * 4].into(), size, scale_factor: 1.0 }
}

/// The card that is drawn.
fn drawn(app: &Hani) -> Option<TopCard> {
    app.top_card_drawn().map(|(card, _)| card)
}

/// Open `card`, if a person may have it open when the window is closed or an
/// install ends.
pub(super) fn open(app: &mut Hani, card: TopCard) -> bool {
    match card {
        // Over the question by design, and the question itself.
        TopCard::StillSaving | TopCard::NameTaken | TopCard::Confirm => return false,
        TopCard::Snip => {
            update(app, Message::Snip(SnipMessage::Started));
            update(app, Message::Snip(SnipMessage::Captured(frozen())));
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
        TopCard::Merge | TopCard::Split => {
            update(app, Message::PrimitiveAdded(hani_core::PrimitiveKind::Cube));
            let upper = app.doc.nodes()[0].id;
            update(app, Message::BodySelected(upper));
            if card == TopCard::Merge {
                app.merge_prompt_bytes = 0;
                merge_down(app);
            } else {
                merge_down(app);
                look_for_parts(app);
            }
        }
        TopCard::BugReport => update(app, Message::BugReportOpened),
        TopCard::Orient => app.orient_prompt = Some(hani_core::Facing::Up),
    }
    assert_eq!(app.top_card(), Some(card), "the fixture did not open it: {}", app.status);
    assert_eq!(drawn(app), Some(card), "it is not drawn");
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
            assert_eq!(drawn(&app), Some(TopCard::Confirm), "{case}: the question is not drawn");
            assert_eq!(app.device_buttons(), DeviceButtons::Nothing, "{case}: a button acts");
            // Escape answers the question, and the card is there again. The
            // welcome screen went as the question came.
            escape(&mut app);
            assert!(app.confirm.is_none(), "{case}: Escape did not reach the question");
            let under = (card != TopCard::Welcome).then_some(card);
            assert_eq!(app.top_card(), under, "{case}: Escape took more than the question");
            let does = match under {
                Some(TopCard::Preferences) => DeviceButtons::Light,
                Some(_) => DeviceButtons::Nothing,
                None => DeviceButtons::Act,
            };
            assert_eq!(app.device_buttons(), does, "{case}: a button under the card");
        }
    }
    assert_eq!(opened, 26, "cards that were opened");
}

/// So it is over a snip, however far that has come, and the snip is there
/// again after it.
#[test]
fn the_question_is_over_a_snip_at_every_stage() {
    let to = |x, y| iced::Point::new(x, y);
    let stages = [
        SnipMessage::Started,
        SnipMessage::Captured(frozen()),
        SnipMessage::Corner(to(5.0, 5.0)),
        SnipMessage::Dragged(to(60.0, 50.0)),
        SnipMessage::Chosen,
    ];
    let mut app = app_with_unsaved_work();
    app.welcome = false;
    for (at, stage) in stages.into_iter().enumerate() {
        update(&mut app, Message::Snip(stage));
        // The first has no picture yet, so there is nothing of it to draw.
        let snip = (at > 0).then_some(TopCard::Snip);
        assert_eq!((app.top_card(), drawn(&app)), (Some(TopCard::Snip), snip), "stage {at}");
        update(&mut app, Message::CloseRequested(iced::window::Id::unique()));
        let question = Some(TopCard::Confirm);
        assert_eq!((app.top_card(), drawn(&app)), (question, question), "stage {at}");
        escape(&mut app);
        assert_eq!((app.top_card(), drawn(&app)), (Some(TopCard::Snip), snip), "stage {at}");
    }
}

/// Escape at a card is for the card, whether it goes or stays: what is in
/// hand under it is there afterwards.
#[test]
fn escape_at_a_card_puts_nothing_down_under_it() {
    for (card, stays) in
        [(TopCard::Designer, true), (TopCard::BugReport, true), (TopCard::Orient, false)]
    {
        let mut app = app();
        app.welcome = false;
        update(&mut app, Message::Measure(crate::message::MeasureMessage::Armed(true)));
        assert!(open(&mut app, card));
        escape(&mut app);
        assert!(app.measure.armed, "{card:?}: Escape put Measure down under it");
        assert_eq!(app.top_card(), stays.then_some(card), "{card:?} after Escape");
    }
}
