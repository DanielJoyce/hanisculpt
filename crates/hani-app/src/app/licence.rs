// SPDX-License-Identifier: AGPL-3.0-only

//! The licence, read from the About card.
//!
//! Asked for by the maintainer on 2026-12-30 (issue 494): *"Embed the
//! license text and make it part of the about/help or whatever menu"*, and
//! of the crates' own texts: *"the binary only needs the top level license
//! in it. Have it link to the repo if they need or want to review all the
//! others for each crate."* So `LICENSE` is compiled in, as Help's pages
//! are, and drawn in Help's reader; the link beside it on the card is
//! `links::NOTICES`.
//!
//! It is a step in from About, so its close button and Escape go back there.

use iced::widget::{row, space, text};
use iced::{Alignment, Element, Length};

use super::Hani;
use super::top_card::Page;
use crate::message::Message;
use crate::theme;

const LICENCE: &str = include_str!("../../../../LICENSE");

/// The card, over everything below it.
pub(super) fn licence_card<'a>() -> Element<'a, Message> {
    let head = row![
        text("Licence").size(theme::TITLE_SIZE).color(theme::TEXT),
        space().width(Length::Fill),
        crate::ui::close_button(Message::Licence(false)),
    ]
    .spacing(theme::S3)
    .align_y(Alignment::Center);
    // The file is laid out by spaces, its headings centred with them.
    let page = text(LICENCE).size(theme::LABEL_SIZE).font(theme::MONO).color(theme::TEXT);
    super::help::reader(head, page)
}

impl Hani {
    /// The licence opened, or closed back to About.
    pub(super) fn licence_changed(&mut self, open: bool) {
        if open {
            self.open_page(Page::Licence);
        } else if self.page == Some(Page::Licence) {
            self.open_page(Page::About);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::LinkMessage;
    use crate::app::pressing::{Screen, stands_down};
    use crate::app::test_support::{app, escape, update};

    fn about() -> Hani {
        let mut app = app();
        app.page = None;
        update(&mut app, Message::About(true));
        app
    }

    fn drawn(app: &Hani) -> Screen<'_> {
        Screen::of(app.top_card_drawn().expect("no card is drawn").1)
    }

    /// About's licence opens the whole of the project's own, and its close
    /// button gives About again.
    #[test]
    fn the_licence_is_read_from_about() {
        if stands_down("About's licence") {
            return;
        }
        let mut app = about();
        let said = drawn(&app).press("AGPL-3.0-only");
        assert!(matches!(said[..], [Message::Licence(true)]), "{said:?}");
        update(&mut app, Message::Licence(true));
        assert!(LICENCE.contains("GNU AFFERO GENERAL PUBLIC LICENSE"));
        assert!(LICENCE.contains("END OF TERMS AND CONDITIONS"));
        assert!(drawn(&app).shows(LICENCE), "the card does not show the whole licence");
        let said = drawn(&app).press("Close");
        assert!(matches!(said[..], [Message::Licence(false)]), "{said:?}");
        update(&mut app, Message::Licence(false));
        assert_eq!(app.page, Some(Page::About));
    }

    /// The link beside it gives the opener the notices' page, and the card
    /// stays.
    #[test]
    fn the_crates_licences_are_a_link_beside_it() {
        if stands_down("About's third-party notices") {
            return;
        }
        let mut app = about();
        drop(crate::links::opened());
        let said = drawn(&app).press("Third-party notices");
        let [Message::Link(LinkMessage::Opened(link))] = &said[..] else { panic!("{said:?}") };
        update(&mut app, Message::Link(LinkMessage::Opened(link.clone())));
        assert_eq!(crate::links::opened(), [crate::links::NOTICES], "{}", app.status);
        assert_eq!(app.page, Some(Page::About));
    }

    /// Escape goes back to About, and from there out. A close that comes when
    /// the licence is not open opens nothing.
    #[test]
    fn escape_goes_back_to_about() {
        let mut app = about();
        update(&mut app, Message::Licence(true));
        assert_eq!(app.page, Some(Page::Licence));
        escape(&mut app);
        assert_eq!(app.page, Some(Page::About));
        escape(&mut app);
        assert_eq!(app.page, None);
        update(&mut app, Message::Licence(false));
        assert_eq!(app.page, None);
    }
}
