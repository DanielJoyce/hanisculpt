// SPDX-License-Identifier: AGPL-3.0-only

//! Which card is on top, where several are open (issue 823).
//!
//! One order, asked for by what draws the card (`app/panel.rs`), by Escape,
//! which answers the one that is drawn (`app/input.rs`), by a device's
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

/// The cards, the topmost first: the order of the variants is the order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum TopCard {
    /// A close that waits long for a save. See `app/close_waits.rs`.
    StillSaving,
    /// The name a sculpt is to be kept under is another's: a question of the
    /// save that the one below may be waiting for. See `app/shelf.rs`.
    NameTaken,
    /// The question about work in no file.
    Confirm,
    /// A snip, the window frozen under it. See `app/snip.rs`.
    Snip,
    Welcome,
    Shortcuts,
    /// See `app/help.rs`.
    Help,
    /// See `app/about.rs`.
    About,
    /// The sculpts a browser keeps. See `app/shelf.rs`.
    Shelf,
    Preferences,
    /// See `app/designer.rs`.
    Designer,
    // The rest are raised one at a time, by a press that none of them lets
    // through: the order among them is stated and not needed.
    Delete,
    Merge,
    Split,
    BugReport,
    /// Which way up an import goes.
    Orient,
}

impl TopCard {
    pub(super) const ALL: [Self; 16] = [
        Self::StillSaving,
        Self::NameTaken,
        Self::Confirm,
        Self::Snip,
        Self::Welcome,
        Self::Shortcuts,
        Self::Help,
        Self::About,
        Self::Shelf,
        Self::Preferences,
        Self::Designer,
        Self::Delete,
        Self::Merge,
        Self::Split,
        Self::BugReport,
        Self::Orient,
    ];
}

impl Hani {
    fn has_open(&self, card: TopCard) -> bool {
        match card {
            TopCard::StillSaving => self.offers_to_close(),
            TopCard::NameTaken => self.shelf.asks(),
            TopCard::Confirm => self.confirm.is_some(),
            TopCard::Snip => self.snipping(),
            TopCard::Welcome => self.welcome,
            TopCard::Shortcuts => self.shortcuts,
            TopCard::Help => self.help.open,
            TopCard::About => self.about_open,
            TopCard::Shelf => self.shelf.open,
            TopCard::Preferences => self.preferences,
            TopCard::Designer => self.painting.designer.is_some(),
            TopCard::Delete => self.pending_delete.is_some(),
            TopCard::Merge => self.pending_merge.is_some(),
            TopCard::Split => self.pending_split.is_some(),
            TopCard::BugReport => self.bug_report.is_some(),
            TopCard::Orient => self.orient_prompt.is_some(),
        }
    }

    /// The card that has the window, if any is open.
    pub(super) fn top_card(&self) -> Option<TopCard> {
        TopCard::ALL.into_iter().find(|card| self.has_open(*card))
    }

    /// The topmost card, drawn. A snip whose picture is still being taken
    /// draws none, and what is open under it is in the picture.
    pub(super) fn top_card_drawn(&self) -> Option<(TopCard, Element<'_, Message>)> {
        TopCard::ALL
            .into_iter()
            .filter(|card| self.has_open(*card))
            .find_map(|card| Some((card, self.drawn(card)?)))
    }

    fn drawn(&self, card: TopCard) -> Option<Element<'_, Message>> {
        match card {
            TopCard::StillSaving => self.close_offer_card(),
            TopCard::NameTaken => self.taken_card(),
            TopCard::Confirm => self.confirm.as_ref().map(|pending| self.confirm_card(pending)),
            TopCard::Snip => self.snip_overlay().or_else(|| self.snip_card()),
            TopCard::Welcome => Some(self.welcome_card()),
            TopCard::Shortcuts => Some(self.shortcuts_card()),
            TopCard::Help => Some(self.help_card()),
            TopCard::About => Some(self.about_card()),
            TopCard::Shelf => Some(self.shelf_card()),
            TopCard::Preferences => Some(self.preferences_card()),
            TopCard::Designer => self.designer_card(),
            TopCard::Delete => self.pending_delete.as_ref().map(|it| self.delete_card(it)),
            TopCard::Merge => self.pending_merge.as_ref().map(|it| self.merge_card(it)),
            TopCard::Split => self.pending_split.as_ref().map(|it| self.split_card(it)),
            TopCard::BugReport => self.bug_report.as_ref().map(|it| self.bug_report_card(it)),
            TopCard::Orient => self.orient_prompt.map(|up| self.orient_prompt_card(up)),
        }
    }

    /// Escape, with a card up or none: the harmless answer to the topmost.
    pub(super) fn escaped(&mut self) -> Task<Message> {
        match self.top_card() {
            Some(TopCard::StillSaving) => {
                self.close_offer_escaped();
            }
            // Back to the name, which writes nothing.
            Some(TopCard::NameTaken) => {
                return self.shelf_changed(crate::message::ShelfMessage::NameAgain);
            }
            Some(TopCard::Snip) => {
                self.snip_escaped();
            }
            // Unlike the bug report these go: they hold nothing that was
            // typed, and a card with no keyboard exit is worse than none.
            Some(TopCard::Welcome) => self.welcome = false,
            Some(TopCard::Shortcuts) => self.shortcuts = false,
            Some(TopCard::Help) => {
                self.help_escaped();
            }
            Some(TopCard::About) => {
                self.about_escaped();
            }
            Some(TopCard::Shelf) => {
                self.shelf_escaped();
            }
            Some(TopCard::Preferences) => self.preferences = false,
            // These hold what was typed or drawn, and stay; and what is under
            // them is not what Escape was pressed at.
            Some(TopCard::Designer | TopCard::BugReport) => {}
            Some(
                TopCard::Confirm
                | TopCard::Delete
                | TopCard::Merge
                | TopCard::Split
                | TopCard::Orient,
            )
            | None => {
                return self.update(Message::MenuClosed);
            }
        }
        Task::none()
    }
}
