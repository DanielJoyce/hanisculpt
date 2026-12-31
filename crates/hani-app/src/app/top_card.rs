// SPDX-License-Identifier: AGPL-3.0-only

//! Which card is on top, where several are open (issue 823).
//!
//! One order, asked for by what draws the card (`app/panel.rs`), by Escape,
//! which answers the one that is drawn ([`Hani::escaped`]), by a device's
//! buttons (`Hani::device_buttons`), and by whether any is up
//! ([`Hani::modal_open`]).
//!
//! **A question about the work is under nothing but a question it waits
//! for.** It may come by itself, with any other card open: an update ends its
//! install while Help is read, or the window is closed over Preferences.
//! Under that card it could be neither seen nor answered, and the window
//! would seem not to close. What it covers is there again once it is
//! answered.

use iced::Element;

use super::*;

/// A page over the whole window that a person opens and closes. One at a time:
/// each takes the whole of the input, and one opened from another, as a browser's
/// welcome opens the shelf, takes its place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Page {
    /// See [`super::welcome_card`].
    Welcome,
    Shortcuts,
    /// See `app/help.rs`.
    Help,
    /// See `app/about.rs`.
    About,
    /// Opened from About, and closed back to it. See `app/licence.rs`.
    Licence,
    /// The sculpts a browser keeps. See `app/shelf.rs`.
    Shelf,
    /// The pen, the SpaceMouse and how the application behaves. See
    /// `app/preferences.rs`.
    Preferences,
}

/// What is asked about a body, or about what was read in, before it is done.
/// One at a time: raised by a press that none of them lets through, or by an
/// import, whose document is another than the one the last was about.
pub(crate) enum Question {
    /// A delete large enough that undo may not be able to hold it.
    Delete(PendingDelete),
    /// A merge whose one entry is.
    Merge(PendingMerge),
    /// **Always asked, and never on a size threshold**, which is the one place
    /// this differs from the two above. A split's headline is how many loose
    /// parts there turn out to be, and that number is not something anybody can
    /// predict from looking at the model -- an imported scan is one row in the
    /// panel whether it is one shell or four thousand. So the card reports the
    /// count, says which parts become bodies and which are swept up, and only
    /// then does anything happen.
    Split(PendingSplit),
    /// An imported model whose own up is not up, and which way it points.
    ///
    /// Offered rather than applied: nothing in a mesh file states which axis is
    /// up, so this is a guess, and a guess that silently turned the model would
    /// be worse than one the user waves away.
    Orient(hani_core::Facing),
}

/// The cards and the list of them, made of the same words: one that is not in
/// the list could be raised and would be neither drawn nor answered.
macro_rules! cards {
    ($($(#[$about:meta])* $card:ident,)+) => {
        /// The cards, the topmost first: the order of the variants is the
        /// order.
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub(super) enum TopCard { $($(#[$about])* $card,)+ }

        impl TopCard {
            pub(super) const ALL: &[Self] = &[$(Self::$card,)+];
        }
    };
}

cards! {
    /// What waits long for a save. See `app/save_waits.rs`.
    StillSaving,
    /// The name a sculpt is to be kept under is another's: a question of the
    /// save that the one below may be waiting for. See `app/shelf.rs`.
    NameTaken,
    /// The question about work in no file.
    Confirm,
    /// A snip, the window frozen under it. See `app/snip.rs`.
    Snip,
    // The pages, of which one is open: see [`Page`].
    Welcome,
    Shortcuts,
    Help,
    About,
    Licence,
    Shelf,
    Preferences,
    /// See `app/designer.rs`.
    Designer,
    // The questions, of which one is asked: see [`Question`].
    Delete,
    Merge,
    Split,
    /// Over which way up an import points: the file may be read while the
    /// report is written, and the question waits for it.
    BugReport,
    Orient,
}

impl Hani {
    fn has_open(&self, card: TopCard) -> bool {
        match card {
            TopCard::StillSaving => self.offers_to_go_on(),
            TopCard::NameTaken => self.shelf.asks(),
            TopCard::Confirm => self.confirm.is_some(),
            TopCard::Snip => self.snipping(),
            TopCard::Welcome => self.page == Some(Page::Welcome),
            TopCard::Shortcuts => self.page == Some(Page::Shortcuts),
            TopCard::Help => self.page == Some(Page::Help),
            TopCard::About => self.page == Some(Page::About),
            TopCard::Licence => self.page == Some(Page::Licence),
            TopCard::Shelf => self.page == Some(Page::Shelf),
            TopCard::Preferences => self.page == Some(Page::Preferences),
            TopCard::Designer => self.painting.designer.is_some(),
            TopCard::Delete => matches!(self.question, Some(Question::Delete(_))),
            TopCard::Merge => matches!(self.question, Some(Question::Merge(_))),
            TopCard::Split => matches!(self.question, Some(Question::Split(_))),
            TopCard::Orient => matches!(self.question, Some(Question::Orient(_))),
            TopCard::BugReport => self.bug_report.is_some(),
        }
    }

    /// The card that has the window, if any is open.
    pub(super) fn top_card(&self) -> Option<TopCard> {
        TopCard::ALL.iter().copied().find(|card| self.has_open(*card))
    }

    /// The topmost card, drawn. A snip whose picture is still being taken
    /// draws none, and what is open under it is in the picture.
    pub(super) fn top_card_drawn(&self) -> Option<(TopCard, Element<'_, Message>)> {
        TopCard::ALL
            .iter()
            .copied()
            .filter(|card| self.has_open(*card))
            .find_map(|card| Some((card, self.drawn(card)?)))
    }

    fn drawn(&self, card: TopCard) -> Option<Element<'_, Message>> {
        match card {
            TopCard::StillSaving => self.wait_card(),
            TopCard::NameTaken => self.taken_card(),
            TopCard::Confirm => self.confirm.as_ref().map(|pending| self.confirm_card(pending)),
            TopCard::Snip => self.snip_overlay().or_else(|| self.snip_card()),
            TopCard::Welcome => Some(self.welcome_card()),
            TopCard::Shortcuts => Some(self.shortcuts_card()),
            TopCard::Help => Some(self.help_card()),
            TopCard::About => Some(self.about_card()),
            TopCard::Licence => Some(licence::licence_card()),
            TopCard::Shelf => Some(self.shelf_card()),
            TopCard::Preferences => Some(self.preferences_card()),
            TopCard::Designer => self.designer_card(),
            TopCard::Delete | TopCard::Merge | TopCard::Split | TopCard::Orient => {
                self.question.as_ref().map(|asked| match asked {
                    Question::Delete(it) => self.delete_card(it),
                    Question::Merge(it) => self.merge_card(it),
                    Question::Split(it) => self.split_card(it),
                    Question::Orient(up) => self.orient_prompt_card(*up),
                })
            }
            TopCard::BugReport => self.bug_report.as_ref().map(|it| self.bug_report_card(it)),
        }
    }

    /// Open a page, and put away the menu it was chosen from.
    pub(super) fn open_page(&mut self, page: Page) {
        self.menu = None;
        self.page = Some(page);
    }

    /// Close `page`, if it is the one that is open.
    pub(super) fn close_page(&mut self, page: Page) {
        if self.page == Some(page) {
            self.page = None;
        }
    }

    /// Escape: the harmless answer to the topmost card, and with none up what
    /// is under them (`app/escaping.rs`). Of a question it is the answer that
    /// changes nothing.
    pub(super) fn escaped(&mut self) -> Task<Message> {
        let Some(card) = self.top_card() else {
            self.escaped_under_the_cards();
            return Task::none();
        };
        match card {
            TopCard::StillSaving => {
                self.offer_escaped();
            }
            // Back to the name, which writes nothing.
            TopCard::NameTaken => {
                return self.shelf_changed(crate::message::ShelfMessage::NameAgain);
            }
            TopCard::Confirm => return self.answer_confirm(ConfirmChoice::Cancel),
            TopCard::Snip => {
                self.snip_escaped();
            }
            // Unlike the bug report these go: they hold nothing that was
            // typed, and a card with no keyboard exit is worse than none.
            TopCard::Welcome
            | TopCard::Shortcuts
            | TopCard::Help
            | TopCard::About
            | TopCard::Shelf
            | TopCard::Preferences => self.page = None,
            TopCard::Licence => self.licence_changed(false),
            TopCard::Delete | TopCard::Merge | TopCard::Split | TopCard::Orient => {
                self.question = None;
            }
            // These hold what was typed or drawn, and stay; and what is under
            // them is not what Escape was pressed at.
            TopCard::Designer | TopCard::BugReport => {}
        }
        Task::none()
    }
}
