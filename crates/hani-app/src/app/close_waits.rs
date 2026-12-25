// SPDX-License-Identifier: AGPL-3.0-only

//! A close that waits for a save, on a disk that does not answer (issue
//! 747).
//!
//! What closes the window waits for the saves under way
//! ([`Hani::held_for_a_save`]), and a save is never given up. A disk that
//! never answers, a network folder that is gone say, then left no way out
//! but ending the application from outside. So once a close has waited
//! [`PATIENCE`], a card names what is not written and offers to close
//! without it. The window's timer raises it (`Hani::next_due`,
//! [`Hani::woken`]), and the save's answer takes it away: the close then goes
//! on as it would have.
//!
//! The card comes up where the unsaved-work prompt was, and its *Close
//! without waiting* may be where the prompt's *Save* is pressed again on a
//! slow disk. So that button is greyed for [`READING`] first.
//!
//! *Keep waiting* puts the card away until the window is asked to close
//! again. *Close without waiting* asks nothing more, waits for no thread and
//! touches no autosave: the crash net of before the save stands, and the
//! next start offers it. If the disk answers before the process is gone, the
//! file is written all the same.

use std::time::Duration;

use iced::window::Id;
use iced::{Element, Task};
use web_time::Instant;

use super::panel::{Reply, question_card};
use super::{Hani, saving};
use crate::message::{CloseChoice, ConfirmChoice, Message};
use crate::theme;

/// How long a close waits for the disk before it asks, or, where nothing
/// anybody wants is still to be written, before it goes on.
pub(super) const PATIENCE: Duration = Duration::from_secs(5);

/// How long the card is up before it can close the window: a press meant for
/// what was there before it is over, and the card can have been read.
pub(super) const READING: Duration = Duration::from_millis(1500);

/// How far a close that waits for a save has come.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(super) enum CloseWaits {
    /// None waits.
    #[default]
    Not,
    Since(Instant),
    /// It has waited long, and the card is up since then, *Close without
    /// waiting* greyed.
    Offered(Instant),
    /// The card has been up for [`READING`], and that button is live.
    Answerable,
    /// The card was answered with *Keep waiting*.
    AsTold,
}

impl Hani {
    /// The window that is to close once the saves under way are answered,
    /// asked for by itself or by the answer to the unsaved-work prompt.
    fn window_waiting_to_close(&self) -> Option<Id> {
        if !self.saves.under_way() {
            return None;
        }
        let held = self.saves.held().iter().find_map(|message| self.window_closed_by(message));
        held.or_else(|| self.saves.go_on().then(|| self.window_the_prompt_closes()).flatten())
    }

    /// The window that `message` closes once no save is under way.
    pub(super) fn window_closed_by(&self, message: &Message) -> Option<Id> {
        match message {
            Message::CloseRequested(id)
            | Message::UpdateInstallRequested(id)
            | Message::UpdateInstalled(id, _) => Some(*id),
            Message::ConfirmAnswered(ConfirmChoice::Discard) => self.window_the_prompt_closes(),
            _ => None,
        }
    }

    /// The window that closes as what the unsaved-work prompt asks about is
    /// done.
    pub(super) fn window_the_prompt_closes(&self) -> Option<Id> {
        self.confirm.as_ref().and_then(super::PendingAction::closes)
    }

    /// Something was asked for that waits for the saves, and `closes` that
    /// window, if any. The wait of a close begins, whatever was asked: a
    /// browser's close may have been held before its store was begun. Asked
    /// again after a long one, the card is up at once; one that was put away
    /// comes back only for what closes a window, not for *New* or *Open*.
    pub(super) fn note_a_close_that_waits(&mut self, closes: Option<Id>) {
        if self.window_waiting_to_close().is_none() {
            return;
        }
        self.saves.close = match self.saves.close {
            CloseWaits::Not => CloseWaits::Since(Instant::now()),
            CloseWaits::Since(since) if since.elapsed() >= PATIENCE => {
                CloseWaits::Offered(Instant::now())
            }
            CloseWaits::AsTold if closes.is_some() => CloseWaits::Offered(Instant::now()),
            as_it_is => as_it_is,
        };
    }

    /// When the card is to come up, or once it is up when its button is to
    /// come alive, for the window's timer.
    pub(super) fn close_offered_at(&self) -> Option<Instant> {
        let due = match self.saves.close {
            CloseWaits::Since(since) => since + PATIENCE,
            CloseWaits::Offered(up) => up + READING,
            CloseWaits::Not | CloseWaits::Answerable | CloseWaits::AsTold => return None,
        };
        self.window_waiting_to_close().map(|_| due)
    }

    /// Put the card up if a close has waited long at `now`, or make its
    /// button live if it has been up long enough.
    pub(super) fn offer_to_close(&mut self, now: Instant) {
        if self.close_offered_at().is_some_and(|due| due <= now) {
            self.saves.close = match self.saves.close {
                CloseWaits::Since(_) => CloseWaits::Offered(now),
                _ => CloseWaits::Answerable,
            };
        }
    }

    /// Whether the card is up.
    pub(super) fn offers_to_close(&self) -> bool {
        matches!(self.saves.close, CloseWaits::Offered(_) | CloseWaits::Answerable)
            && self.window_waiting_to_close().is_some()
    }

    /// Escape: keep waiting, if the card is up.
    pub(super) fn close_offer_escaped(&mut self) -> bool {
        let up = self.offers_to_close();
        if up {
            self.saves.close = CloseWaits::AsTold;
        }
        up
    }

    /// The card, answered.
    pub(super) fn close_answered(&mut self, choice: CloseChoice) -> Task<Message> {
        if self.window_waiting_to_close().is_none() {
            return Task::none();
        }
        match choice {
            CloseChoice::Wait => {
                self.saves.close = CloseWaits::AsTold;
                Task::none()
            }
            CloseChoice::Close => {
                log::warn!("closed with {} not written", self.saves.not_written());
                // Nobody hears of the saves any more, nor waits for them:
                // what the flush ends may ask for room beside their copies.
                self.saves = saving::Saves::default();
                self.confirm = None;
                let flushed = self.flush_settings();
                if cfg!(target_arch = "wasm32") {
                    self.leave_to_the_host();
                    return flushed;
                }
                flushed.chain(super::lifecycle::close_the_window())
            }
        }
    }

    pub(super) fn close_offer_card(&self) -> Option<Element<'_, Message>> {
        self.offers_to_close().then(|| {
            let live = self.saves.close == CloseWaits::Answerable;
            // Lowered at the press of Save, so it is what came after.
            let since = if self.unsaved { " Changes made since are not saved." } else { "" };
            question_card(
                "Still saving",
                format!(
                    "Not written yet: {}. Closing now may lose that work.{since}",
                    self.saves.not_written()
                ),
                [
                    Reply {
                        label: "Keep waiting",
                        what: "Close once it is written",
                        sends: Some(Message::CloseAnswered(CloseChoice::Wait)),
                        style: theme::tool_button_active,
                    },
                    Reply {
                        label: "Close without waiting",
                        what: "Close now, written or not",
                        sends: live.then_some(Message::CloseAnswered(CloseChoice::Close)),
                        style: theme::danger_button,
                    },
                ],
            )
        })
    }
}
