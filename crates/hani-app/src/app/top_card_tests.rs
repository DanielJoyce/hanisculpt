// SPDX-License-Identifier: AGPL-3.0-only

//! The question about the work is on top of whatever else is open, and Escape
//! answers the card that is drawn (issue 823).

use super::test_support::*;
use super::top_card::TopCard;
use super::*;
use crate::pen::DeviceButtons;

/// The window, frozen for a snip.
fn frozen() -> iced::window::Screenshot {
    let size = iced::Size::new(80, 60);
    iced::window::Screenshot { rgba: vec![0; 80 * 60 * 4].into(), size, scale_factor: 1.0 }
}

impl Hani {
    pub(super) fn asked_to_delete(&self) -> Option<&PendingDelete> {
        self.question.as_ref().and_then(|asked| match asked {
            Question::Delete(it) => Some(it),
            _ => None,
        })
    }

    pub(super) fn asked_to_merge(&self) -> Option<&PendingMerge> {
        self.question.as_ref().and_then(|asked| match asked {
            Question::Merge(it) => Some(it),
            _ => None,
        })
    }

    pub(super) fn asked_to_split(&self) -> Option<&PendingSplit> {
        self.question.as_ref().and_then(|asked| match asked {
            Question::Split(it) => Some(it),
            _ => None,
        })
    }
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
        TopCard::Welcome => update(app, Message::Welcome(WelcomeMessage::Opened)),
        TopCard::Shortcuts => app.page = Some(Page::Shortcuts),
        TopCard::Help => app.page = Some(Page::Help),
        TopCard::About => app.page = Some(Page::About),
        TopCard::Licence => app.page = Some(Page::Licence),
        TopCard::Shelf => app.page = Some(Page::Shelf),
        TopCard::Preferences => app.page = Some(Page::Preferences),
        TopCard::Designer => update(app, Message::Designer(DesignerMessage::New)),
        TopCard::Delete => {
            update(
                app,
                Message::Outliner(OutlinerMessage::PrimitiveAdded(hani_core::PrimitiveKind::Cube)),
            );
            app.delete_prompt_bytes = 0;
            update(app, Message::Outliner(OutlinerMessage::Deleted));
        }
        TopCard::Merge | TopCard::Split => {
            update(
                app,
                Message::Outliner(OutlinerMessage::PrimitiveAdded(hani_core::PrimitiveKind::Cube)),
            );
            let upper = app.doc.nodes()[0].id;
            update(app, Message::Outliner(OutlinerMessage::Selected(upper)));
            if card == TopCard::Merge {
                app.merge_prompt_bytes = 0;
                merge_down(app);
            } else {
                merge_down(app);
                look_for_parts(app);
            }
        }
        TopCard::BugReport => update(app, Message::BugReport(BugReportMessage::Opened)),
        TopCard::Orient => app.question = Some(Question::Orient(hani_core::Facing::Up)),
    }
    assert_eq!(app.top_card(), Some(card), "the fixture did not open it: {}", app.status);
    assert_eq!(drawn(app), Some(card), "it is not drawn");
    true
}

#[test]
fn the_question_of_a_quit_or_a_restart_is_over_every_other_card() {
    let mut opened = 0;
    for &card in TopCard::ALL {
        for restart in [false, true] {
            let scratch = Scratch::new("top-card");
            let mut app = app_over(scratch.places());
            app.page = None;
            with_an_update(&mut app, &scratch);
            press(&mut app, centre_of_viewport());
            release(&mut app);
            let id = iced::window::Id::unique();
            if restart {
                update(&mut app, Message::Update(UpdateMessage::InstallRequested(id)));
                update(
                    &mut app,
                    Message::Save(SaveMessage::ConfirmAnswered(ConfirmChoice::Discard)),
                );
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
                    true => Message::Update(UpdateMessage::Installed(id, Ok(2))),
                    false => Message::TitleBar(TitleBarMessage::CloseRequested(id)),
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
    assert_eq!(opened, 28, "cards that were opened");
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
    app.page = None;
    for (at, stage) in stages.into_iter().enumerate() {
        update(&mut app, Message::Snip(stage));
        // The first has no picture yet, so there is nothing of it to draw.
        let snip = (at > 0).then_some(TopCard::Snip);
        assert_eq!((app.top_card(), drawn(&app)), (Some(TopCard::Snip), snip), "stage {at}");
        update(
            &mut app,
            Message::TitleBar(TitleBarMessage::CloseRequested(iced::window::Id::unique())),
        );
        let question = Some(TopCard::Confirm);
        assert_eq!((app.top_card(), drawn(&app)), (question, question), "stage {at}");
        escape(&mut app);
        assert_eq!((app.top_card(), drawn(&app)), (Some(TopCard::Snip), snip), "stage {at}");
    }
}

/// A file may be read in while a bug report is written: the question about it
/// comes after the report, and does not take the window from it.
#[test]
fn which_way_up_is_asked_after_a_bug_report() {
    let mut app = app();
    app.page = None;
    assert!(open(&mut app, TopCard::Orient) && open(&mut app, TopCard::BugReport));
    assert_eq!(app.top_card(), Some(TopCard::BugReport));
    update(&mut app, Message::BugReport(BugReportMessage::Dismissed));
    assert_eq!(app.top_card(), Some(TopCard::Orient));
}

/// The question about unsaved work ends the menu it was asked from: it is not
/// there again once the question is answered.
#[test]
fn the_question_about_unsaved_work_leaves_no_menu() {
    let mut app = app_with_unsaved_work();
    app.page = None;
    app.menu = Some(OpenMenu::Title(crate::app::TopMenu::File));
    update(
        &mut app,
        Message::TitleBar(TitleBarMessage::CloseRequested(iced::window::Id::unique())),
    );
    assert_eq!((app.top_card(), app.menu), (Some(TopCard::Confirm), None));
}

/// Escape at a card is for the card, whether it goes or stays: what is in
/// hand under it is there afterwards.
#[test]
fn escape_at_a_card_puts_nothing_down_under_it() {
    for (card, stays) in
        [(TopCard::Designer, true), (TopCard::BugReport, true), (TopCard::Orient, false)]
    {
        let mut app = app();
        app.page = None;
        update(&mut app, Message::Measure(crate::app::MeasureMessage::Armed(true)));
        assert!(open(&mut app, card));
        escape(&mut app);
        assert!(app.measure.armed, "{card:?}: Escape put Measure down under it");
        assert_eq!(app.top_card(), stays.then_some(card), "{card:?} after Escape");
    }
}
