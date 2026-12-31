// SPDX-License-Identifier: AGPL-3.0-only

//! Help's *Open the issue tracker* (issue 433): it asks the opener for the
//! one address, and the status line gives the address whether it opened
//! or not. The opener under test opens nothing (`links.rs`).

use super::test_support::*;
use super::*;
use crate::links::Answer;

/// The issue message hands the opener the tracker's address, once, and
/// closes the menu.
#[test]
fn the_issue_tracker_is_handed_to_the_opener() {
    let mut app = app();
    drop(crate::links::opened());
    update(&mut app, Message::TopMenuToggled(TopMenu::Help));
    update(&mut app, Message::Link(LinkMessage::Issues));
    assert_eq!(crate::links::opened(), [crate::links::ISSUES]);
    // A pop-up blocked says nothing, so the address is given even when it
    // is opened.
    assert_eq!(app.status, format!("opened the issue tracker at {}", crate::links::ISSUES));
    assert_eq!(app.menu, None);
}

/// Where nothing opens links, the status line says so, and gives the
/// address to be typed.
#[test]
fn where_nothing_opens_it_the_address_is_said() {
    let mut app = app();
    crate::links::opener_answers(Answer::Fails("no handler"));
    update(&mut app, Message::Link(LinkMessage::Issues));
    crate::links::opener_answers(Answer::Opened);
    assert_eq!(crate::links::opened(), [crate::links::ISSUES]);
    let said = format!("nothing would open {} (no handler)", crate::links::ISSUES);
    assert_eq!(app.status, said);
}

/// Every press that opens a link says so where nothing opened it, with the
/// address, whether the opener is not there or ends later without opening
/// it. A bug report says that its text is on the clipboard besides.
#[test]
fn every_road_to_a_link_says_that_it_was_not_opened() {
    use crate::links::{ISSUES, REPOSITORY};
    type Press = fn(&mut Hani) -> Task<Message>;
    let roads: [(&str, Press, &str, &str); 5] = [
        (
            "a link",
            |app| app.update(Message::Link(LinkMessage::Opened(REPOSITORY.into()))),
            REPOSITORY,
            "",
        ),
        (
            "Help",
            |app| app.update(Message::Help(HelpMessage::Link(REPOSITORY.into()))),
            REPOSITORY,
            "",
        ),
        ("the tracker", |app| app.update(Message::Link(LinkMessage::Issues)), ISSUES, ""),
        (
            "a bug report",
            |app| {
                update(app, Message::BugReport(BugReportMessage::Opened));
                let typed = std::sync::Arc::new("It broke.".to_string());
                let paste = iced::widget::text_editor::Edit::Paste(typed);
                let typing = iced::widget::text_editor::Action::Edit(paste);
                update(app, Message::BugReport(BugReportMessage::Edited(typing)));
                app.update(Message::BugReport(BugReportMessage::Submitted))
            },
            ISSUES,
            "; the report is on the clipboard",
        ),
        (
            "a snip",
            |app| {
                let window = vec![255; 40 * 20 * 4];
                let size = iced::Size::new(40, 20);
                let window = iced::window::Screenshot::new(window, size, 1.0);
                for message in [
                    SnipMessage::Started,
                    SnipMessage::Captured(window),
                    SnipMessage::Corner(iced::Point::new(2.0, 2.0)),
                    SnipMessage::Dragged(iced::Point::new(30.0, 15.0)),
                    SnipMessage::Chosen,
                ] {
                    update(app, Message::Snip(message));
                }
                app.update(Message::Snip(SnipMessage::IssueOpened))
            },
            ISSUES,
            "",
        ),
    ];
    for (road, press, address, besides) in roads {
        let said = format!("nothing would open {address} (no handler){besides}");
        let mut app = app();
        crate::links::opener_answers(Answer::Fails("no handler"));
        drop(press(&mut app));
        assert_eq!(app.status, said, "{road}, at once");

        crate::links::opener_answers(Answer::FailsLater("no handler"));
        app.status = Status::default();
        let task = press(&mut app);
        assert_ne!(app.status, said, "{road}: said before the opener ended");
        for answer in answers_of(task) {
            if let iced_runtime::Action::Output(message) = answer {
                update(&mut app, message);
            }
        }
        assert_eq!(app.status, said, "{road}, later");
        crate::links::opener_answers(Answer::Opened);
    }
    drop(crate::links::opened());
}
