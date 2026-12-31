// SPDX-License-Identifier: AGPL-3.0-only

//! What waits for a save, on a disk that does not answer (issue 747), or for an
//! export at the window's closing.
//!
//! What closes the window or puts another document in this one's place waits
//! for the saves under way ([`Hani::held_for_a_save`]), and a save is never
//! given up. A disk that never answers, a network folder that is gone say,
//! then left no way on but ending the application from outside. So once
//! something has waited [`PATIENCE`], a card names what is not written and
//! offers to go on without it. The window's timer raises it
//! (`Hani::next_due`, [`Hani::woken`]), and the save's answer takes it away:
//! what waited then goes on as it would have.
//!
//! The card comes up where the unsaved-work prompt was, and its second button
//! may be where the prompt's *Save* is pressed again on a slow disk. So that
//! button is greyed for [`READING`] first. *Keep waiting* puts the card away
//! until the same is asked for again.
//!
//! What going on without the disk is depends on what waits ([`Waits`]):
//!
//! - **A close** asks nothing more, waits for no thread and touches no
//!   autosave: the crash net of before the save stands, and the next start
//!   offers it. If the disk answers before the process is gone, the file is
//!   written all the same. An export is what else only a close waits for
//!   (`app/exporting.rs`): gone on without, it is stopped.
//! - **New, Open, Recover, an import** go ahead, and the saves are left to
//!   themselves ([`Hani::leave_the_saves`]). The window lives on, so what they
//!   come to is still said. Nothing written after them waits for them, but a
//!   save to what the disk has said is the same file, and the window's
//!   closing, for which the card comes up again. This is offered where every save is to a file. A browser's store
//!   answers by the sculpt's name, and what it answers is the document's.
//! - **An Open of the very file that a save has still to reach** is not gone on
//!   with: what is there is what was there before the save. The card has *Keep
//!   waiting* alone, and asking for anything else puts the Open aside
//!   ([`Hani::held_for_a_save`]). Until the Open's own disk has said which file
//!   it is it may be that one, and it is that disk that the card names.

use std::time::Duration;

use iced::window::Id;
use iced::{Element, Task};
use web_time::Instant;

use super::Hani;
use super::cards::{Reply, question_card};
use super::saving::{self, WaitedFor};
use crate::app::{ConfirmChoice, SaveMessage, TitleBarMessage, UpdateMessage};
use crate::message::Message;
use crate::theme;

/// How long what waits for the disk waits before it asks, or, where nothing
/// anybody wants is still to be written, before it goes on.
pub(super) const PATIENCE: Duration = Duration::from_secs(5);

/// How long the card is up before it can be told to go on: a press meant for
/// what was there before it is over, and the card can have been read.
pub(super) const READING: Duration = Duration::from_millis(1500);

/// How far the wait for a save has come.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(super) enum SaveWaits {
    /// Nothing waits.
    #[default]
    Not,
    Since(Instant),
    /// It has waited long, and the card is up since then, its second button
    /// greyed.
    Offered(Instant),
    /// The card has been up for [`READING`], and that button is live.
    Answerable,
    /// The card was answered with *Keep waiting*.
    AsTold,
}

/// What is offered to go on without the saves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Waits {
    /// The window's closing, whatever else waits.
    AClose,
    /// Another document in this one's place.
    AnotherDocument,
    /// The very file that is to be opened, which a save has still to reach, or
    /// may have, its own disk not having said which file it is:
    /// going on without that is reading what was there before it. So there is
    /// nothing to offer but to wait.
    ItsFile,
}

/// What the user answered to the card of something that waits long for a save
/// (`app/save_waits.rs`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WaitChoice {
    /// Go on with what waits now, whether or not it is ever written.
    GoOn,
    /// Go on with it once it is written.
    Wait,
}

impl Hani {
    /// What waits for the saves and can be told to go on without them.
    fn what_waits(&self) -> Option<Waits> {
        if self.window_waiting_to_close().is_some() {
            return Some(Waits::AClose);
        }
        if self.saves.file_waited_for().is_some() {
            return Some(Waits::ItsFile);
        }
        let waits = self.saves.go_on() || !self.saves.held().is_empty();
        (waits && self.saves.can_be_left()).then_some(Waits::AnotherDocument)
    }

    /// The window that is to close once the saves are answered, those left to
    /// themselves too, and an export is over: asked for by itself or by the
    /// answer to the unsaved-work prompt.
    pub(super) fn window_waiting_to_close(&self) -> Option<Id> {
        let exporting = self.exports.on_its_way().is_some();
        if !self.saves.under_way() && !self.saves.any_left() && !exporting {
            return None;
        }
        let held = self.saves.held().iter().find_map(|message| self.window_closed_by(message));
        held.or_else(|| self.saves.go_on().then(|| self.window_the_prompt_closes()).flatten())
    }

    /// What is still being written, saves first, for a person to read.
    fn not_written(&self) -> String {
        let export = self.exports.on_its_way().map(crate::files::shown_path);
        let saves = Some(self.saves.not_written()).filter(|saves| !saves.is_empty());
        saves.into_iter().chain(export).collect::<Vec<_>>().join(", ")
    }

    /// The window that `message` closes once no save is under way.
    pub(super) fn window_closed_by(&self, message: &Message) -> Option<Id> {
        match message {
            Message::TitleBar(TitleBarMessage::CloseRequested(id))
            | Message::Update(UpdateMessage::InstallRequested(id))
            | Message::Update(UpdateMessage::Installed(id, _)) => Some(*id),
            Message::Save(SaveMessage::ConfirmAnswered(ConfirmChoice::Discard)) => {
                self.window_the_prompt_closes()
            }
            _ => None,
        }
    }

    /// The window that closes as what the unsaved-work prompt asks about is
    /// done.
    pub(super) fn window_the_prompt_closes(&self) -> Option<Id> {
        self.confirm.as_ref().and_then(super::PendingAction::closes)
    }

    /// Something was asked for that waits for the saves, and `closes` that
    /// window, if any. The wait begins, whatever was asked: a browser's close
    /// may have been held before its store was begun. Asked again after a long
    /// one, the card is up at once; one that was put away with a close waiting
    /// comes back only for what closes a window, not for *New* or *Open*.
    pub(super) fn note_what_waits(&mut self, closes: Option<Id>) {
        let Some(waits) = self.what_waits() else {
            return;
        };
        self.saves.waits = match self.saves.waits {
            SaveWaits::Not => SaveWaits::Since(Instant::now()),
            SaveWaits::Since(since) if since.elapsed() >= PATIENCE => {
                SaveWaits::Offered(Instant::now())
            }
            SaveWaits::AsTold if closes.is_some() || waits != Waits::AClose => {
                SaveWaits::Offered(Instant::now())
            }
            as_it_is => as_it_is,
        };
    }

    /// When the card is to come up, or once it is up when its button is to
    /// come alive, for the window's timer.
    pub(super) fn offer_due_at(&self) -> Option<Instant> {
        let due = match self.saves.waits {
            SaveWaits::Since(since) => since + PATIENCE,
            SaveWaits::Offered(up) => up + READING,
            SaveWaits::Not | SaveWaits::Answerable | SaveWaits::AsTold => return None,
        };
        self.what_waits().map(|_| due)
    }

    /// Put the card up if something has waited long at `now`, or make its
    /// button live if it has been up long enough.
    pub(super) fn offer_to_go_on(&mut self, now: Instant) {
        if self.offer_due_at().is_some_and(|due| due <= now) {
            self.saves.waits = match self.saves.waits {
                SaveWaits::Since(_) => SaveWaits::Offered(now),
                _ => SaveWaits::Answerable,
            };
        }
    }

    /// Whether the card is up.
    pub(super) fn offers_to_go_on(&self) -> bool {
        matches!(self.saves.waits, SaveWaits::Offered(_) | SaveWaits::Answerable)
            && self.what_waits().is_some()
    }

    /// Escape: keep waiting, if the card is up.
    pub(super) fn offer_escaped(&mut self) -> bool {
        let up = self.offers_to_go_on();
        if up {
            self.saves.waits = SaveWaits::AsTold;
        }
        up
    }

    /// The card, answered.
    pub(super) fn wait_answered(&mut self, choice: WaitChoice) -> Task<Message> {
        let Some(waits) = self.what_waits() else {
            return Task::none();
        };
        match (choice, waits) {
            (WaitChoice::Wait, _) => {
                self.saves.waits = SaveWaits::AsTold;
                Task::none()
            }
            // Not offered.
            (WaitChoice::GoOn, Waits::ItsFile) => Task::none(),
            (WaitChoice::GoOn, Waits::AnotherDocument) => self.leave_the_saves(),
            (WaitChoice::GoOn, Waits::AClose) => {
                log::warn!("closed with {} not written", self.not_written());
                // Nobody hears of the saves any more, nor waits for them:
                // what the flush ends may ask for room beside their copies.
                self.saves = saving::Saves::default();
                self.confirm = None;
                let flushed = self.flush_settings();
                if cfg!(target_arch = "wasm32") {
                    self.leave_to_the_host();
                    return flushed;
                }
                flushed.chain(self.leave())
            }
        }
    }

    pub(super) fn wait_card(&self) -> Option<Element<'_, Message>> {
        let waits = self.what_waits().filter(|_| self.offers_to_go_on())?;
        let keep_waiting = |what| Reply {
            label: "Keep waiting",
            what: Some(what),
            sends: Some(Message::Save(SaveMessage::WaitAnswered(WaitChoice::Wait))),
            style: theme::tool_button_active,
        };
        let live = self.saves.waits == SaveWaits::Answerable;
        let go_on = |label| Reply {
            label,
            what: None,
            sends: live.then_some(Message::Save(SaveMessage::WaitAnswered(WaitChoice::GoOn))),
            style: theme::danger_button,
        };
        let (doing, wait, go_on) = match waits {
            Waits::AClose => (
                "Closing",
                keep_waiting("Closes once it is written"),
                go_on("Close without waiting"),
            ),
            Waits::AnotherDocument => (
                "Going on",
                keep_waiting("Goes on once it is written"),
                go_on("Go on without waiting"),
            ),
            Waits::ItsFile => {
                let shown = crate::files::shown_path;
                let (title, text, wait) = match self.saves.file_waited_for()? {
                    WaitedFor::ASave(file) => (
                        "Still saving",
                        format!("Not written yet: {}. It opens once it is written.", shown(file)),
                        "Opens it once it is written",
                    ),
                    WaitedFor::ItsDisk(file) => (
                        "Still opening",
                        format!("No answer yet from the disk of {}.", shown(file)),
                        "Opens it once its disk answers",
                    ),
                };
                return Some(question_card(title, text, [keep_waiting(wait)]));
            }
        };
        let (title, text) = self.what_going_on_does(doing);
        Some(question_card(title, text, [wait, go_on]))
    }

    /// The card's title, and what it says of `doing` it now, "Closing" or
    /// "Going on".
    fn what_going_on_does(&self, doing: &str) -> (&'static str, String) {
        // An export is waited for by nothing but a close.
        let exporting = !self.saves.under_way() && !self.saves.any_left();
        let (title, now) = if !exporting {
            ("Still saving", "may lose that work")
        } else if self.long_work.may_be_stopped().is_some() {
            ("Still exporting", "stops that")
        } else {
            // `Hani::leave_the_export` waits for it.
            ("Still exporting", "waits a few seconds more for it")
        };
        // Lowered at the press of Save, so it is what came after.
        let since = if self.document_marked() && !exporting {
            " Changes made since are not saved."
        } else {
            ""
        };
        (title, format!("Not written yet: {}. {doing} now {now}.{since}", self.not_written()))
    }

    /// What the card over a close says.
    #[cfg(test)]
    pub(super) fn close_card_says(&self) -> String {
        self.what_going_on_does("Closing").1
    }
}
