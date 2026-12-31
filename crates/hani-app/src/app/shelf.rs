// SPDX-License-Identifier: AGPL-3.0-only

//! Saving in a browser: the sculpts kept there, and a sculpt to the computer.
//!
//! A browser has no folders the application can write in, so on the web
//! **Save keeps the sculpt in the browser's own storage** (IndexedDB, through
//! `web.rs`) under the sculpt's name, and *Save to computer* hands the same
//! `.hani` bytes over as a download. The card this module draws lists what is
//! kept, with Open, Download and Delete for each, and names a sculpt to save.
//! Opening from the computer is the ordinary Open, through `files.rs`.
//!
//! The storage is asked and answers later, so every change here is two
//! messages: the ask, which returns a task, and the answer. A save is one of
//! the application's saves (`app/saving.rs`), written one after another: the
//! sculpt counts as unsaved until the browser says it has the bytes, what
//! would put another in its place waits for that, and a save asked for by
//! the unsaved-work prompt goes on to what was asked if nothing has changed
//! since. A kept sculpt goes in as a file chosen does (`app/let_go.rs`).
//!
//! **A save goes unasked only over what this sculpt is kept as** (issue
//! 696): [`Kept`], set by an open from here and by a save that went through,
//! ended with the document. A deletion leaves it: what is kept under the
//! name after one has another stamp. Under any other name the browser is
//! told to write only if the name is free, and says so if it is not
//! (`web::store`); then the question is up ([`Hani::taken_card`]). The store
//! is what is asked, and not the list last drawn, so a name freed or taken
//! meanwhile, by another tab too, is answered as it is.
//!
//! On the desktop none of this is offered: the menu has its own Save. The
//! messages still run there, for the tests, and the storage answers that
//! there is none. See `docs/WEB.md`.

use std::collections::{HashMap, VecDeque};
use std::sync::Arc;

use iced::widget::{button, column, container, row, scrollable, space, text, text_input};
use iced::{Alignment, Element, Length, Task};

use super::cards::{Reply, question_card};
use super::let_go::LetGoFor;
use super::saving::SaveTo;
use super::status::Status;
use super::tool_own::Comes;
use super::top_card::Page;
use super::{Hani, PROJECT_EXTENSION, PendingAction};
use crate::app::DocumentMessage;
use crate::message::Message;
use crate::theme;
use crate::web::{Found, Over, Stamp, Stored};

/// The card's state.
#[derive(Debug, Default)]
pub(crate) struct ShelfState {
    /// The name to save under, as typed.
    pub name: String,
    /// What is kept, newest first, as last listed.
    pub stored: Vec<Stored>,
    /// A delete asked for once, which a second press carries out.
    pub armed: Option<String>,
    /// Whether the browser has been asked to warn before the page is left.
    pub warning: bool,
    /// The host was told to close the page, with the warning taken down. It
    /// may not: a change made after it is warned about again.
    pub leaving: bool,
    /// What the document is kept as here. A file from the computer is kept
    /// as nothing yet.
    pub kept: Option<Kept>,
    /// How often what a name has here was changed by this application: a
    /// save that went through, a deletion asked for. A copy read before one
    /// is not what the store has when it is opened.
    changed: HashMap<String, u64>,
    /// The names found taken, the first of which the question is up about.
    pub taken: VecDeque<String>,
}

/// The kept sculpt a document is: its name, and which of those that have had
/// the name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Kept {
    pub name: String,
    pub stamp: Stamp,
}

/// What a save does to another kept sculpt of its name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum IfTaken {
    Ask,
    Replace,
}

impl ShelfState {
    /// Whether the document is the sculpt kept as `name`.
    pub(super) fn is_kept_as(&self, name: &str) -> bool {
        self.kept.as_ref().is_some_and(|kept| kept.name == name)
    }

    /// What a save to `name` may write over. The store knows whether it has
    /// that one still.
    pub(super) fn over(&self, name: &str, if_taken: IfTaken) -> Over {
        match (&self.kept, if_taken) {
            (_, IfTaken::Replace) => Over::Anything,
            (Some(kept), IfTaken::Ask) if kept.name == name => Over::Only(kept.stamp),
            (_, IfTaken::Ask) => Over::Nothing,
        }
    }

    /// How often what `name` has was changed.
    pub(super) fn changes(&self, name: &str) -> u64 {
        self.changed.get(name).copied().unwrap_or(0)
    }

    pub(super) fn change(&mut self, name: &str) {
        *self.changed.entry(name.to_string()).or_default() += 1;
    }

    /// The document was stored as `name`.
    pub(super) fn stored_as(&mut self, name: String, stamp: Stamp) {
        self.change(&name);
        self.kept = Some(Kept { name, stamp });
    }

    /// Put the question up, under any that is up already.
    pub(super) fn ask_about(&mut self, name: String) {
        if !self.taken.contains(&name) {
            self.taken.push_back(name);
        }
    }

    /// Whether the question is up. What waits for a save waits for it too.
    pub(super) fn asks(&self) -> bool {
        !self.taken.is_empty()
    }

    /// Another document is in place. What puts one there waits for the
    /// question, so none is up.
    pub(super) fn another_document(&mut self) {
        debug_assert!(!self.asks(), "a question passed to the next document");
        self.kept = None;
    }
}

/// A name as typed, made fit to keep: trimmed, without the extension, not
/// too long and not empty. What is fit is left as it is, a slash in it too,
/// so a name is the same each time it comes round.
pub(crate) fn fit_name(typed: &str) -> Option<String> {
    let extension = format!(".{PROJECT_EXTENSION}");
    let mut name = typed.to_string();
    loop {
        let bare = name.trim();
        let bare = bare.strip_suffix(&extension).unwrap_or(bare).trim();
        let bare = bare.chars().take(120).collect::<String>();
        if bare == name {
            return (!name.is_empty()).then_some(name);
        }
        name = bare;
    }
}

/// Saving in a browser: the card of what it keeps, a save, an open, a
/// download, a delete, and the browser's answers.
#[derive(Debug, Clone)]
pub enum ShelfMessage {
    Opened,
    Closed,
    Listed(Result<Vec<crate::web::Stored>, String>),
    NameTyped(String),
    /// Keep the sculpt under the name typed.
    SaveHere,
    Saved {
        name: String,
        result: Result<crate::web::Stamp, crate::web::NotStored>,
    },
    /// The name was taken: write over the sculpt that has it.
    ReplaceTaken,
    /// The name was taken: back to the name, and nothing is written.
    NameAgain,
    /// Open a kept sculpt, asking first if there is work to lose.
    Open(String),
    /// A kept sculpt to the computer.
    Download(String),
    Fetched {
        name: String,
        result: Result<Option<crate::web::Found>, String>,
        then: AfterFetch,
    },
    /// Asked once, which arms it; asked again, which carries it out.
    Delete(String),
    Deleted {
        name: String,
        result: Result<(), String>,
    },
    /// The sculpt open now, to the computer as a `.hani` download.
    ToComputer,
}

/// What a kept sculpt was fetched for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AfterFetch {
    /// With how often the name had changed in the store when it was asked
    /// for (`ShelfState::changes`).
    Open {
        changes: u64,
    },
    Download,
}

impl Hani {
    /// The sculpt's name: the one the browser is keeping it under now, the
    /// one it is kept as, or that of the file it came from.
    fn sculpt_name(&self) -> Option<String> {
        if let Some(SaveTo::Browser(name)) = self.saves.last_to() {
            return Some(name.clone());
        }
        if let Some(kept) = &self.shelf.kept {
            return Some(kept.name.clone());
        }
        // The workbench has the document, and its file, aside.
        let path = match &self.bench {
            Some(bench) => bench.project_path.as_ref()?,
            None => self.project_path.as_ref()?,
        };
        path.file_stem().and_then(|stem| fit_name(&stem.to_string_lossy()))
    }

    /// The document as the bytes of a `.hani` file, read back far enough to
    /// know it is this document, as a save on the desktop is.
    pub(super) fn project_bytes(&self) -> Result<Vec<u8>, String> {
        let state = self.project_state();
        let mut bytes = Vec::new();
        hani_core::project::write_under(&mut bytes, &self.doc, &state, self.ceiling)
            .map_err(|error| super::refused_project::words(&error))?;
        let meant = hani_core::project::Outline::of(&self.doc);
        super::writer::reads_back_as(&mut bytes.as_slice(), &meant)?;
        Ok(bytes)
    }

    /// Save in the browser under the sculpt's name. With no name yet, the
    /// card comes up to give it one.
    // Called only in a browser, and by the tests on every target.
    #[cfg(any(test, target_arch = "wasm32"))]
    pub(super) fn shelf_save(&mut self) -> Task<Message> {
        match self.sculpt_name() {
            Some(name) => self.keep(name, IfTaken::Ask, false),
            None => self.shelf_opened(),
        }
    }

    /// The unsaved-work prompt answered with Save, in a browser. A sculpt
    /// with no name is saved under the date and time rather than leave the
    /// prompt waiting on a second card.
    #[cfg(any(test, target_arch = "wasm32"))]
    pub(super) fn shelf_save_and_go_on(&mut self) -> Task<Message> {
        let name = self.sculpt_name().unwrap_or_else(crate::web::fresh_name);
        if self.saves.go_on_after(&SaveTo::Browser(name.clone())) {
            return Task::none();
        }
        self.keep(name, IfTaken::Ask, true)
    }

    /// Hand the document's bytes to the browser to keep under `name`, and
    /// with `go_on` do what the unsaved-work prompt asked about after it.
    fn keep(&mut self, name: String, if_taken: IfTaken, go_on: bool) -> Task<Message> {
        match self.project_bytes() {
            Ok(bytes) => self.begin_store(name, bytes, if_taken, go_on),
            Err(why) => {
                self.status = Status::refused(format!(
                    "could not save {}: {why}",
                    crate::files::shown(&name)
                ));
                Task::none()
            }
        }
    }

    /// The card up, and what is kept asked for.
    fn shelf_opened(&mut self) -> Task<Message> {
        self.open_page(Page::Shelf);
        self.shelf.armed = None;
        self.shelf.name = self.sculpt_name().unwrap_or_else(crate::web::fresh_name);
        self.shelf_listed()
    }

    fn shelf_listed(&self) -> Task<Message> {
        Task::perform(crate::web::stored(), |result| Message::Shelf(ShelfMessage::Listed(result)))
    }

    pub(super) fn shelf_changed(&mut self, message: ShelfMessage) -> Task<Message> {
        match message {
            ShelfMessage::Opened => return self.shelf_opened(),
            ShelfMessage::Closed => self.close_page(Page::Shelf),
            ShelfMessage::Listed(Ok(stored)) => self.shelf.stored = stored,
            ShelfMessage::Listed(Err(why)) => {
                self.shelf.stored.clear();
                self.status =
                    Status::refused(format!("could not list what this browser keeps: {why}"));
            }
            ShelfMessage::NameTyped(name) => self.shelf.name = name,
            ShelfMessage::SaveHere => match fit_name(&self.shelf.name) {
                Some(name) => return self.keep(name, IfTaken::Ask, false),
                None => self.status = Status::refused("could not save: give the sculpt a name"),
            },
            ShelfMessage::Saved { name, result } => {
                if result.is_ok() {
                    self.close_page(Page::Shelf);
                }
                return self.stored_in_browser(name, result);
            }
            // The document as it is now, which what was refused was of.
            ShelfMessage::ReplaceTaken => {
                if let Some(name) = self.shelf.taken.pop_front() {
                    let kept = self.keep(name, IfTaken::Replace, false);
                    // It may not have begun.
                    return Task::batch([kept, self.after_the_saves()]);
                }
            }
            ShelfMessage::NameAgain => {
                let Some(name) = self.shelf.taken.pop_front() else {
                    return Task::none();
                };
                // What waited for the save does not go ahead without it.
                let dropped = Task::batch([self.drop_what_goes_on(), self.after_the_saves()]);
                // A card still up has the name as it was typed.
                if self.page == Some(Page::Shelf) {
                    return dropped;
                }
                let opened = self.shelf_opened();
                self.shelf.name = name;
                return Task::batch([dropped, opened]);
            }
            ShelfMessage::Open(name) => {
                self.close_page(Page::Shelf);
                return self.guard(PendingAction::OpenStored(name));
            }
            ShelfMessage::Download(name) => return self.fetch_kept(name, AfterFetch::Download),
            ShelfMessage::Fetched { name, result, then } => {
                let file = format!("{name}.{PROJECT_EXTENSION}");
                if matches!(then, AfterFetch::Open { .. }) && !matches!(result, Ok(Some(_))) {
                    let _ = self.replace_now(LetGoFor::AFile, None);
                }
                match result {
                    Ok(Some(found)) => match then {
                        AfterFetch::Open { changes } => {
                            let read = PendingAction::OpenFetched { name, changes, found };
                            return self.replace_now(LetGoFor::AFile, Some(read));
                        }
                        AfterFetch::Download => self.hand_over(&file, &found.bytes),
                    },
                    Ok(None) => {
                        self.status = Status::refused(format!(
                            "could not open {}: it is not kept here",
                            crate::files::shown(&name)
                        ))
                    }
                    Err(why) => {
                        self.status = Status::refused(format!(
                            "could not read {}: {why}",
                            crate::files::shown(&name)
                        ))
                    }
                }
            }
            ShelfMessage::Delete(name) => {
                if self.shelf.armed.as_ref() != Some(&name) {
                    self.shelf.armed = Some(name);
                    return Task::none();
                }
                self.shelf.armed = None;
                // Now and not at the answer: what is asked for in between
                // would take the document unasked. Refused, it stays marked.
                self.shelf.change(&name);
                self.deleting_in_browser(&name);
                let forgotten = name.clone();
                return Task::perform(crate::web::forget(name), move |result| {
                    Message::Shelf(ShelfMessage::Deleted { name: forgotten.clone(), result })
                });
            }
            ShelfMessage::Deleted { name, result } => {
                match result {
                    Ok(()) => {
                        // Again, for a store under way at the press, which
                        // made the name the document's since. A save to the
                        // name still out was asked for later.
                        if !self.saves.go_to(&SaveTo::Browser(name.clone())) {
                            self.deleting_in_browser(&name);
                        }
                        self.status = Status::told(format!(
                            "deleted {} from this browser",
                            crate::files::shown(&name)
                        ))
                    }
                    Err(why) => {
                        self.status = Status::refused(format!(
                            "could not delete {}: {why}",
                            crate::files::shown(&name)
                        ))
                    }
                }
                return self.shelf_listed();
            }
            ShelfMessage::ToComputer => {
                let name = fit_name(&self.shelf.name)
                    .filter(|_| self.page == Some(Page::Shelf))
                    .or_else(|| self.sculpt_name())
                    .unwrap_or_else(|| "sculpt".to_string());
                match self.project_bytes() {
                    Ok(bytes) => self.hand_over(&format!("{name}.{PROJECT_EXTENSION}"), &bytes),
                    Err(why) => {
                        self.status = Status::refused(format!(
                            "could not save {}: {why}",
                            crate::files::shown(&name)
                        ))
                    }
                }
            }
        }
        Task::none()
    }

    /// A kept sculpt asked for, to open or to download.
    pub(super) fn fetch_kept(&mut self, name: String, then: AfterFetch) -> Task<Message> {
        let fetched = name.clone();
        Task::perform(crate::web::fetch(name), move |result| {
            Message::Shelf(ShelfMessage::Fetched { name: fetched.clone(), result, then })
        })
    }

    /// Put a kept sculpt in the document's place, which has been let go. The
    /// store may have another by now, or none (issue 710): then this copy is
    /// in no store, and is unsaved.
    pub(super) fn open_fetched(&mut self, name: String, changes: u64, found: Found) {
        let file = format!("{name}.{PROJECT_EXTENSION}");
        let path = crate::files::hold(&file, Arc::unwrap_or_clone(found.bytes));
        if let Ok((doc, state)) = self.read_project(&path) {
            self.adopt_project(&path, doc, state, Comes::Fetched(&name));
            // It is no file, but a sculpt kept here.
            self.project_path = None;
            self.unsaved = self.shelf.changes(&name) != changes;
            self.shelf.kept = Some(Kept { name, stamp: found.stamp });
        }
    }

    /// Bytes to the computer as a file of that name: a download. The desktop
    /// has no control for it, and its tests write in their own data folder.
    fn hand_over(&mut self, file: &str, bytes: &[u8]) {
        let to = self.places.data_file(file).unwrap_or_else(|| file.into());
        let written = crate::files::replace(&to, |out| out.write_all(bytes));
        self.status = match written {
            Ok(()) => Status::told(format!("saved {} to the computer", crate::files::shown(file))),
            Err(error) => {
                Status::refused(format!("could not save {}: {error}", crate::files::shown(file)))
            }
        };
    }

    /// Ask the browser to warn before the page is left while there is work
    /// not saved, and to stop when there is none.
    pub(super) fn warn_if_unsaved(&mut self) {
        // What was let go with the page is not warned about, and what is
        // done after it is.
        // A stroke marks nothing unsaved until it ends, and one let go may
        // still be being laid (issue 669).
        let in_hand = !self.on_the_bench() && self.has_a_body_in_hand();
        self.shelf.leaving &= !(self.unsaved || self.saves.hold_a_change() || in_hand);
        let unsaved = !self.shelf.leaving && (self.unsaved || self.document_unsaved() || in_hand);
        if self.shelf.warning != unsaved {
            self.shelf.warning = unsaved;
            crate::web::warn_on_leaving(unsaved);
        }
    }

    /// Closing, in a browser: there is nothing to quit to, so the host is
    /// told, with the warning down. The page may stay, and the sculpt with
    /// it, so what was let go counts as unsaved still (`app/let_go.rs`).
    pub(super) fn leave_to_the_host(&mut self) {
        self.let_the_document_go(LetGoFor::TheHost);
        self.shelf.leaving = true;
        self.warn_if_unsaved();
        crate::web::tell_host("close");
    }

    /// The question about a name another kept sculpt has, over everything
    /// below it, the shelf's card and the unsaved-work prompt among it.
    pub(super) fn taken_card(&self) -> Option<Element<'_, Message>> {
        let name = crate::files::shown(self.shelf.taken.front()?);
        Some(question_card(
            "Name taken",
            format!("Saving will replace the sculpt kept as {name}."),
            [
                Reply {
                    label: "Replace",
                    what: None,
                    sends: Some(Message::Shelf(ShelfMessage::ReplaceTaken)),
                    style: theme::danger_button,
                },
                Reply {
                    label: "Cancel",
                    what: None,
                    sends: Some(Message::Shelf(ShelfMessage::NameAgain)),
                    style: theme::tool_button,
                },
            ],
        ))
    }

    /// The card, over everything below it.
    pub(super) fn shelf_card(&self) -> Element<'_, Message> {
        let send = |message: ShelfMessage| Message::Shelf(message);
        let small = |label: &'static str, message: Option<Message>| {
            button(text(label).size(theme::LABEL_SIZE))
                .padding(theme::PAD_BUTTON)
                .style(theme::tool_button)
                .on_press_maybe(message)
        };
        let saving = row![
            text_input("Name", &self.shelf.name)
                .on_input(move |name| send(ShelfMessage::NameTyped(name)))
                .on_submit(send(ShelfMessage::SaveHere))
                .size(theme::LABEL_SIZE)
                .padding(theme::S2)
                .width(Length::Fill),
            small("Save", fit_name(&self.shelf.name).map(|_| send(ShelfMessage::SaveHere))),
        ]
        .spacing(theme::S2)
        .align_y(Alignment::Center);

        let kept: Element<'_, Message> = if self.shelf.stored.is_empty() {
            text("Nothing kept yet").size(theme::LABEL_SIZE).color(theme::TEXT_MUTE).into()
        } else {
            self.shelf
                .stored
                .iter()
                .fold(column![].spacing(theme::S1), |list, each| {
                    let armed = self.shelf.armed.as_ref() == Some(&each.name);
                    list.push(
                        row![
                            column![
                                text(each.name.as_str()).size(theme::LABEL_SIZE).color(theme::TEXT),
                                text(format!(
                                    "{}  {:.1} MB",
                                    each.when,
                                    each.bytes as f64 / (1024.0 * 1024.0)
                                ))
                                .size(theme::CAPTION_SIZE)
                                .color(theme::TEXT_DIM),
                            ]
                            .spacing(2)
                            .width(Length::Fill),
                            small("Open", Some(send(ShelfMessage::Open(each.name.clone())))),
                            small(
                                "Download",
                                Some(send(ShelfMessage::Download(each.name.clone())))
                            ),
                            small(
                                if armed { "Delete it" } else { "Delete" },
                                Some(send(ShelfMessage::Delete(each.name.clone())))
                            ),
                        ]
                        .spacing(theme::S2)
                        .align_y(Alignment::Center),
                    )
                })
                .into()
        };

        let card = container(
            column![
                row![
                    text("Sculpts in this browser").size(theme::TITLE_SIZE).color(theme::TEXT),
                    space().width(Length::Fill),
                    crate::ui::close_button(send(ShelfMessage::Closed)),
                ]
                .align_y(Alignment::Center),
                saving,
                scrollable(
                    container(kept)
                        .padding(iced::Padding { right: theme::S4, ..iced::Padding::ZERO })
                )
                .height(Length::Fill)
                .width(Length::Fill),
                row![
                    small(
                        "Open from computer…",
                        Some(Message::Document(DocumentMessage::OpenRequested))
                    ),
                    small("Save to computer", Some(send(ShelfMessage::ToComputer))),
                ]
                .spacing(theme::S2),
            ]
            .spacing(theme::S4),
        )
        .padding(theme::S5)
        .max_width(640.0)
        .max_height(560.0)
        .style(theme::menu_card);
        super::cards::modal_layer(card)
    }
}

use std::io::Write;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::test_support::escape;
    use crate::app::{ConfirmChoice, DocumentMessage, SaveMessage};
    use crate::web::NotStored;

    fn app() -> Hani {
        let mut app = Hani::with_tablet(crate::tablet::Tablet::inert());
        app.page = None;
        app
    }

    fn update(app: &mut Hani, message: Message) {
        drop(app.update(message));
    }

    fn shelf(app: &mut Hani, message: ShelfMessage) {
        update(app, Message::Shelf(message));
    }

    #[test]
    fn a_name_is_trimmed_loses_its_extension_and_is_not_empty() {
        assert_eq!(fit_name("  Haniko  ").as_deref(), Some("Haniko"));
        assert_eq!(fit_name("Haniko.hani").as_deref(), Some("Haniko"));
        assert_eq!(fit_name(" .hani "), None);
        assert_eq!(fit_name("   "), None);
        assert_eq!(fit_name(&"x".repeat(300)).map(|name| name.len()), Some(120));
        assert_eq!(fit_name("Haniko.hani.hani").as_deref(), Some("Haniko"));
        assert_eq!(fit_name(" a/b ").as_deref(), Some("a/b"));
    }

    proptest::proptest! {
        /// A fit name is fit already, so it is the same each time it comes
        /// round: from the store, in the card's field, at the next save.
        #[test]
        fn a_fit_name_is_left_as_it_is(typed in "[ aA/.]{0,3}(.{0,3}|x{110,125})(\\.hani| ){0,3}") {
            if let Some(name) = fit_name(&typed) {
                proptest::prop_assert_eq!(fit_name(&name), Some(name));
            }
        }
    }

    #[test]
    fn the_bytes_of_a_sculpt_open_as_the_same_sculpt() {
        let mut app = app();
        let bodies = app.doc.body_count();
        let bytes = app.project_bytes().unwrap();
        // Kept, then fetched to open: the bytes come back by name.
        shelf(
            &mut app,
            ShelfMessage::Fetched {
                name: "Kept".into(),
                result: Ok(Some(Found { bytes: Arc::new(bytes), stamp: Stamp(1) })),
                then: AfterFetch::Open { changes: 0 },
            },
        );
        assert!(app.status.starts_with("opened"), "{}", app.status);
        assert_eq!(app.doc.body_count(), bodies);
        assert!(app.shelf.is_kept_as("Kept") && app.project_path.is_none());
        assert!(!app.unsaved);
    }

    #[test]
    fn save_with_no_name_brings_the_card_up_and_a_name_saves_under_it() {
        let mut app = app();
        app.unsaved = true;
        assert!(app.project_path.is_none());
        drop(app.shelf_save());
        assert_eq!(app.page, Some(Page::Shelf), "the card did not come up to name it");
        shelf(&mut app, ShelfMessage::NameTyped("  Haniko.hani ".into()));
        shelf(&mut app, ShelfMessage::SaveHere);
        // Counted as saved once the browser says so.
        assert!(app.document_unsaved());
        shelf(&mut app, ShelfMessage::Saved { name: "Haniko".into(), result: Ok(Stamp(1)) });
        assert!(!app.document_unsaved());
        assert_eq!(app.document_name(), "Haniko.hani");
        assert_eq!(app.page, None);
        assert!(app.status.contains("saved Haniko"), "{}", app.status);
    }

    /// A name typed for the browser is kept as typed, but a status line
    /// shows it as it shows every file's name: clean and not too long.
    #[test]
    fn a_name_kept_in_the_browser_is_shown_clean() {
        let mut app = app();
        let typed = format!("Moon\u{2028}{}", "n".repeat(200));
        shelf(&mut app, ShelfMessage::NameTyped(typed.clone()));
        shelf(&mut app, ShelfMessage::SaveHere);
        let name = fit_name(&typed).unwrap();
        assert_eq!(app.status, format!("saving {}…", crate::files::shown(&name)));
        shelf(&mut app, ShelfMessage::Saved { name, result: Ok(Stamp(1)) });
        let said = app.status.strip_prefix("saved ").unwrap().strip_suffix(" in this browser");
        let said = said.unwrap();
        assert!(said.starts_with("Moonn") && said.contains('…'), "{}", app.status);
        assert!(said.chars().count() <= crate::files::MOST_SHOWN, "{}", app.status);
    }

    #[test]
    fn a_refused_save_leaves_the_work_unsaved_and_the_prompt_up() {
        let mut app = app();
        app.unsaved = true;
        update(&mut app, Message::Document(DocumentMessage::NewSculpt));
        assert_eq!(app.confirm, Some(PendingAction::NewSculpt));
        drop(app.shelf_save_and_go_on());
        assert_eq!(app.page, None, "the prompt's save asked for a name");
        shelf(
            &mut app,
            ShelfMessage::Saved {
                name: "Sculpt".into(),
                result: Err(NotStored::Refused("over quota".into())),
            },
        );
        assert!(app.unsaved);
        assert_eq!(app.confirm, Some(PendingAction::NewSculpt), "the prompt went away");
        assert!(app.status.contains("over quota"), "{}", app.status);
        // And once it is kept, the prompt's action goes ahead.
        drop(app.shelf_save_and_go_on());
        shelf(&mut app, ShelfMessage::Saved { name: "Sculpt".into(), result: Ok(Stamp(1)) });
        assert_eq!(app.confirm, None);
        update(&mut app, Message::Save(SaveMessage::ConfirmAnswered(ConfirmChoice::Cancel)));
    }

    #[test]
    fn opening_a_kept_sculpt_asks_first_when_there_is_unsaved_work() {
        let mut app = app();
        app.page = Some(Page::Shelf);
        app.unsaved = true;
        shelf(&mut app, ShelfMessage::Open("Kept".into()));
        assert_eq!(app.page, None);
        assert_eq!(app.confirm, Some(PendingAction::OpenStored("Kept".into())));
    }

    #[test]
    fn delete_wants_a_second_press_and_escape_closes_the_card() {
        let mut app = app();
        drop(app.shelf_opened());
        shelf(&mut app, ShelfMessage::Delete("Kept".into()));
        assert_eq!(app.shelf.armed.as_deref(), Some("Kept"));
        shelf(&mut app, ShelfMessage::Delete("Kept".into()));
        assert_eq!(app.shelf.armed, None);
        escape(&mut app);
        assert_eq!(app.page, None);
    }

    #[test]
    fn the_card_draws_with_and_without_sculpts_kept() {
        let mut app = app();
        drop(app.shelf_opened());
        drop(app.shelf_card());
        app.shelf.stored = vec![Stored { name: "Kept".into(), when: "today".into(), bytes: 5 }];
        app.shelf.armed = Some("Kept".into());
        drop(app.shelf_card());
    }
}
