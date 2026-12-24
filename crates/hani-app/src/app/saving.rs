// SPDX-License-Identifier: AGPL-3.0-only

//! A save of the project, off the thread that draws (issue 518).
//!
//! The save used to be one call on the thread that draws: encoding, writing,
//! reading back, syncing and renaming, 222 ms for a file of 350 MB. What that
//! thread pays now is a copy of the document ([`Document::snapshot`]), which
//! shares every brick of the field, the mask and the paint until one is
//! written: 2 ms for that file, which is painted all over, and the disk no
//! longer counts (`docs/PERFORMANCE.md`). So the file is what the document was at the
//! press whatever is done to it afterwards; the rest is the writing thread's
//! (`app/writer.rs`).
//!
//! What follows a save follows its answer ([`Hani::save_answered`]) and not
//! the press:
//!
//! - **The unsaved marker** goes with the answer, if nothing has changed
//!   since the press. `Hani::unsaved` is lowered at the press, so that it
//!   says whether anything changed after it; what the save has taken counts
//!   as unsaved until the answer all the same
//!   ([`Hani::document_unsaved`]), and is put back by a save that fails.
//! - **The crash net** goes when the file is in its place, and not before.
//! - **What puts another document in this one's place, or closes the
//!   window,** waits for the answer: `Class::waits_for_a_save`, asked of
//!   every message in one place ([`Hani::held_for_a_save`]).
//!
//! Saves are written one after another in the order they were pressed. One
//! that has not begun when the same file is asked for again is left out for
//! the later one, which has everything it had.
//!
//! **A browser's save is one of these saves** (issue 660). What differs is
//! who writes it ([`What`]): the browser's own storage, handed the bytes of
//! the file, whose answer is a message of the shelf's
//! ([`Hani::stored_in_browser`]), since a page has no thread to wait on.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, TryRecvError, channel};

use contracts::debug_requires;
use hani_core::ProjectState;
use hani_core::project::Outline;

use super::shelf::IfTaken;
#[cfg(test)]
use super::writer::reads_back_as;
use super::writer::{Unsaved, nobody_answered, write_checked};
use super::*;
use crate::files::{Links, Replacement};
use crate::message::ShelfMessage;
use crate::web::NotStored;

/// Whether a message lets the document go or puts another in its place, and
/// so waits until the saves under way are answered.
pub(super) fn waits_for_a_save(message: &Message) -> bool {
    message.class().waits_for_a_save
}

/// Where a save goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum SaveTo {
    File(PathBuf),
    /// A browser's own storage, under this name. See `app/shelf.rs`.
    Browser(String),
}

impl SaveTo {
    /// The file this is, if it is one.
    #[cfg(not(target_arch = "wasm32"))]
    fn path(&self) -> Option<PathBuf> {
        match self {
            SaveTo::File(path) => Some(path.clone()),
            SaveTo::Browser(_) => None,
        }
    }

    /// What the status line calls it.
    fn shown(&self) -> String {
        match self {
            SaveTo::File(path) => crate::files::shown_path(path),
            SaveTo::Browser(name) => crate::files::shown(name),
        }
    }

    fn saving_words(&self) -> String {
        format!("saving {}…", self.shown())
    }

    fn saved_words(&self) -> String {
        match self {
            SaveTo::File(_) => format!("saved {}", self.shown()),
            SaveTo::Browser(_) => format!("saved {} in this browser", self.shown()),
        }
    }

    fn failed_words(&self, why: Unsaved) -> String {
        let shown = self.shown();
        match (self, why) {
            (SaveTo::Browser(_), Unsaved::Written(why)) => {
                format!("could not save {shown} in this browser: {why}")
            }
            (_, Unsaved::Replaced(why)) => format!("could not replace {shown}: {why}"),
            (_, Unsaved::Written(why)) => format!("could not write {shown}: {why}"),
            // Nothing gives a save up.
            (_, Unsaved::GivenUp) => format!("could not write {shown}"),
        }
    }
}

/// What a save writes, and who writes it.
enum What {
    /// A copy of the document, by the writing thread.
    File(Box<AtThePress>),
    /// The bytes of a `.hani` file, by the browser.
    Browser { name: String, bytes: Vec<u8>, if_taken: IfTaken },
}

/// The document as it was at the press, and the file it goes to.
struct AtThePress {
    path: PathBuf,
    doc: Document,
    state: ProjectState,
    ceiling: u64,
}

/// A save asked for and not begun.
struct Save {
    to: SaveTo,
    what: What,
    /// Whether the document had a change in it that no save had taken.
    was_unsaved: bool,
}

/// The save being written.
struct Running {
    to: SaveTo,
    was_unsaved: bool,
    answer: Answer,
}

/// Where the answer to a save comes from.
enum Answer {
    Thread(Receiver<Result<(), Unsaved>>),
    /// A message, which cannot be waited for ([`Hani::stored_in_browser`]).
    Browser,
}

/// The saves under way, and what waits for them.
#[derive(Default)]
pub(super) struct Saves {
    running: Option<Running>,
    waiting: VecDeque<Save>,
    /// The unsaved-work prompt was answered with Save: what it asked about is
    /// done once the document is down.
    go_on: bool,
    /// What was asked for and waits for the document to be down, in order.
    held: Vec<Message>,
    /// The saves of this run that failed, and what the status line says of
    /// each. One saved to the same file since is taken out.
    failed: Vec<(SaveTo, String)>,
    /// Whether the last store begun may write over another sculpt, which
    /// the browser is told and nothing else shows, for a test to look at.
    #[cfg(test)]
    pub(super) writes_over: Option<bool>,
}

impl Saves {
    /// Whether a save has been asked for and not answered.
    pub(super) fn under_way(&self) -> bool {
        self.running.is_some()
    }

    /// Whether a change is in a save not answered, and so in no file yet.
    pub(super) fn hold_a_change(&self) -> bool {
        self.running.as_ref().is_some_and(|save| save.was_unsaved)
            || self.waiting.iter().any(|save| save.was_unsaved)
    }

    /// Where the last save not answered goes.
    pub(super) fn last_to(&self) -> Option<&SaveTo> {
        let waiting = self.waiting.back().map(|save| &save.to);
        waiting.or(self.running.as_ref().map(|save| &save.to))
    }

    /// Whether the unsaved-work prompt was answered with a save to `to`,
    /// which is under way: a second press is the first again.
    pub(super) fn go_on_after(&self, to: &SaveTo) -> bool {
        self.go_on && self.last_to() == Some(to)
    }

    /// Whether a save not answered goes to `to`.
    pub(super) fn go_to(&self, to: &SaveTo) -> bool {
        self.running.as_ref().is_some_and(|save| save.to == *to)
            || self.waiting.iter().any(|save| save.to == *to)
    }

    /// How many saves have not begun, for a test to count.
    #[cfg(test)]
    pub(super) fn waiting(&self) -> usize {
        self.waiting.len()
    }
}

/// The part a save of the file at `path` is written to.
fn save_part(path: &Path) -> Result<Replacement, Unsaved> {
    Replacement::begin(path, Links::Follow).map_err(Unsaved::written)
}

/// Write `doc` to `part` and put it in place of its file, whole or not at
/// all, on whatever thread this is called on.
fn write_project(
    part: Result<Replacement, Unsaved>,
    doc: &Document,
    state: &ProjectState,
    ceiling: u64,
) -> Result<(), Unsaved> {
    write_checked(part?, &Outline::of(doc), |out| {
        hani_core::project::write_under(out, doc, state, ceiling)
            .map_err(|error| Unsaved::Written(refused_project::words(&error)))
    })
}

impl Hani {
    /// The file a plain Save goes to: the one the last save under way is
    /// going to, or the one the document is in. A browser's Save goes by
    /// the sculpt's name (`Hani::sculpt_name`).
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn save_target(&self) -> Option<PathBuf> {
        self.saves.last_to().and_then(SaveTo::path).or_else(|| self.project_path.clone())
    }

    /// Save the document as it is now to `path`, and return at once with it
    /// being written. What it comes to is said when it is known
    /// ([`Hani::save_answered`]).
    ///
    /// An autosave whose pieces are still being made has been given up by
    /// the message that asked for this ([`Hani::give_up_autosave`]): the
    /// save waits for its writer, which would wait for the pieces.
    #[debug_requires(!self.autosave.in_flight())]
    pub(super) fn begin_save(&mut self, path: PathBuf) -> Task<Message> {
        if !self.has_room_for_a_copy() {
            return self.save_in_place(path);
        }
        let copy = AtThePress {
            path: path.clone(),
            doc: self.doc.snapshot(),
            state: self.project_state(),
            ceiling: self.ceiling,
        };
        self.queue_a_save(SaveTo::File(path), What::File(Box::new(copy)))
    }

    /// Have the browser keep `bytes`, which are the document as it is now,
    /// under `name`. With `go_on`, the unsaved-work prompt asked for it, and
    /// what it asked about is done when they are kept.
    pub(super) fn begin_store(
        &mut self,
        name: String,
        bytes: Vec<u8>,
        if_taken: IfTaken,
        go_on: bool,
    ) -> Task<Message> {
        self.saves.go_on |= go_on;
        self.queue_a_save(SaveTo::Browser(name.clone()), What::Browser { name, bytes, if_taken })
    }

    /// Put a save of the document as it is now after those under way.
    fn queue_a_save(&mut self, to: SaveTo, what: What) -> Task<Message> {
        let mut save = Save { to, what, was_unsaved: self.take_the_changes() };
        if let Some(at) = self.saves.waiting.iter().position(|waiting| waiting.to == save.to)
            && let Some(earlier) = self.saves.waiting.remove(at)
        {
            save.was_unsaved |= earlier.was_unsaved;
            // What was answered of the name was answered of the later one.
            if let What::Browser { if_taken: IfTaken::Replace, .. } = earlier.what
                && let What::Browser { if_taken, .. } = &mut save.what
            {
                *if_taken = IfTaken::Replace;
            }
        }
        self.status = save.to.saving_words();
        self.saves.waiting.push_back(save);
        self.start_the_next_save()
    }

    /// The unsaved-work prompt answered with Save: what it asked about is
    /// done when the document is down, and the prompt stays up until then. A
    /// second press is the first again.
    pub(super) fn save_and_go_on(&mut self, path: PathBuf) -> Task<Message> {
        if self.saves.go_on_after(&SaveTo::File(path.clone())) {
            return Task::none();
        }
        self.saves.go_on = true;
        self.begin_save(path)
    }

    /// Whether the memory ceiling has room for one more copy of the document
    /// beside it and the copies being written, each counted at its full size.
    /// That is what one comes to if every brick is changed while it is written;
    /// one that is not changed shares its bricks and takes much less (issue
    /// 661).
    fn has_room_for_a_copy(&self) -> bool {
        let copies = 1 + self.saves.waiting.len() as u64 + u64::from(self.saves.under_way());
        let charged = hani_core::project::charged(&self.doc);
        charged.saturating_mul(1 + copies) <= self.ceiling
    }

    /// Save with no copy made, on the thread that draws: for a document past
    /// half the memory ceiling, where a copy could go past the ceiling.
    fn save_in_place(&mut self, path: PathBuf) -> Task<Message> {
        self.take_every_answer();
        self.autosave.settle();
        let was_unsaved = self.take_the_changes();
        let saved = write_project(save_part(&path), &self.doc, &self.project_state(), self.ceiling);
        if saved.is_ok() {
            self.clear_autosave();
        }
        self.save_answered(&SaveTo::File(path), was_unsaved, saved);
        self.after_the_saves()
    }

    /// Hand the next save waiting to whoever writes it, if none is written.
    fn start_the_next_save(&mut self) -> Task<Message> {
        if self.saves.under_way() {
            return Task::none();
        }
        let Some(save) = self.saves.waiting.pop_front() else {
            return Task::none();
        };
        let Save { to, what, was_unsaved } = save;
        let copy = match what {
            What::File(copy) => copy,
            What::Browser { name, bytes, if_taken } => {
                // Asked now and not at the press: a save before this one may
                // have made the name the document's own.
                let over = if_taken == IfTaken::Replace || self.shelf.is_kept_as(&name);
                #[cfg(test)]
                {
                    self.saves.writes_over = Some(over);
                }
                self.saves.running = Some(Running { to, was_unsaved, answer: Answer::Browser });
                let kept = name.clone();
                return Task::perform(crate::web::store(name, bytes, over), move |result| {
                    Message::Shelf(ShelfMessage::Saved { name: kept.clone(), result })
                });
            }
        };
        let (answer_out, answer) = channel();
        let (nudge, nudged) = iced::futures::channel::oneshot::channel::<()>();
        self.saves.running = Some(Running { to, was_unsaved, answer: Answer::Thread(answer) });
        // The net this session writes, and never one that stands, offered and
        // not dealt with (issue 558).
        let net = self.net.written().map(Path::to_path_buf);
        // Begun here, as an autosave's is, and refused by the same answer.
        let part = save_part(&copy.path);
        let started = self.autosave.writer.start("save", move || {
            let saved = write_project(part, &copy.doc, &copy.state, copy.ceiling);
            // The work is in a file the person chose, so the net has nothing
            // left to protect, and one left would only offer to bring back
            // something older. Here and not with the answer: no autosave
            // begins while a save is under way, and a large file is not
            // removed at no cost.
            if saved.is_ok()
                && let Some(net) = net
            {
                std::fs::remove_file(net).ok();
            }
            let _ = answer_out.send(saved);
            let _ = nudge.send(());
            // `copy` is let go here and not by the drawing thread.
        });
        // With no thread the answer's other end is gone, which is taken for a
        // save that failed, by the same road.
        if let Err(error) = started {
            log::error!("could not start the thread a save is written on: {error}");
        }
        Task::perform(nudged, |_| Message::SaveAnswered)
    }

    /// A save may have been answered: take the answer if there is one.
    pub(super) fn save_may_be_done(&mut self) -> Task<Message> {
        let Some(Running { answer: Answer::Thread(answer), .. }) = &self.saves.running else {
            return Task::none();
        };
        match answer.try_recv() {
            // Told of one whose answer was taken already, and another runs.
            Err(TryRecvError::Empty) => Task::none(),
            Err(TryRecvError::Disconnected) => self.take_the_answer(Err(nobody_answered())),
            Ok(saved) => self.take_the_answer(saved),
        }
    }

    /// The browser has kept what it was handed under `name`, or refused it.
    /// An answer to no store under way is nobody's.
    pub(super) fn stored_in_browser(
        &mut self,
        name: String,
        result: Result<(), NotStored>,
    ) -> Task<Message> {
        let to = SaveTo::Browser(name.clone());
        let Some(running) = self.saves.running.as_mut().filter(|running| running.to == to) else {
            return Task::none();
        };
        let saved = result.map_err(|why| match why {
            NotStored::Refused(why) => Unsaved::Written(why),
            NotStored::Taken => {
                // Another save to the name would be told the same: the one
                // question is about both.
                self.saves.waiting.retain(|save| {
                    let same = save.to == to;
                    running.was_unsaved |= same && save.was_unsaved;
                    !same
                });
                self.shelf.ask_about(name, self.saves.go_on && self.confirm.is_some());
                Unsaved::Written("another sculpt has that name".to_string())
            }
        });
        self.take_the_answer(saved)
    }

    /// The browser is asked to delete what it keeps as `name`. If that is
    /// what the document is in, or is being stored in, the document is in no
    /// store until one that outlasts the deletion has it: the one under way,
    /// if it is under another name, or the first that has not begun, which
    /// the browser takes up after the deletion. With neither it is unsaved.
    pub(super) fn deleting_in_browser(&mut self, name: &str) {
        let of_that_name = |to: &SaveTo| matches!(to, SaveTo::Browser(to) if to == name);
        let under_way = self.saves.running.as_mut();
        let stored_there = under_way.as_ref().is_some_and(|running| of_that_name(&running.to));
        if !stored_there && !self.shelf.is_kept_as(name) {
            return;
        }
        // Whatever has the name after this is another sculpt.
        self.shelf.deleted(name, true);
        if let Some(running) = under_way.filter(|running| !of_that_name(&running.to)) {
            running.was_unsaved = true;
        } else if let Some(next) = self.saves.waiting.front_mut() {
            next.was_unsaved = true;
        } else {
            *self.document_marker() = true;
        }
    }

    fn take_the_answer(&mut self, saved: Result<(), Unsaved>) -> Task<Message> {
        if let Some(running) = self.saves.running.take() {
            self.save_answered(&running.to, running.was_unsaved, saved);
        }
        let next = self.start_the_next_save();
        Task::batch([next, self.after_the_saves()])
    }

    /// Wait for every save under way, on this thread, and take the answers.
    /// One a browser is keeping cannot be waited for, and stays under way.
    fn take_every_answer(&mut self) {
        while let Some(Running { to, was_unsaved, answer: Answer::Thread(answer) }) =
            self.saves.running.take_if(|running| matches!(running.answer, Answer::Thread(_)))
        {
            let saved = answer.recv().unwrap_or_else(|_| Err(nobody_answered()));
            self.save_answered(&to, was_unsaved, saved);
            // Its answer is waited for here, so nobody need be told of it.
            let _ = self.start_the_next_save();
        }
    }

    /// Wait for every save under way, and do what waited for them. For a
    /// replay's end, and the tests.
    pub(super) fn settle_saves(&mut self) -> Task<Message> {
        if !self.saves.under_way() {
            return Task::none();
        }
        self.take_every_answer();
        self.after_the_saves()
    }

    /// What a save came to: the document's file, its marker, and what the
    /// status line says. On a failure the file that was there is untouched,
    /// and the words are "could not", which `panel.rs` colours red.
    fn save_answered(&mut self, to: &SaveTo, was_unsaved: bool, saved: Result<(), Unsaved>) {
        self.saves.failed.retain(|(failed, _)| failed != to);
        let mut said = Vec::new();
        if let Err(why) = saved {
            let why = to.failed_words(why);
            log::error!("{why}");
            // What it had of the person's work is in the next save, or in no
            // file.
            match self.saves.waiting.front_mut() {
                Some(next) => next.was_unsaved |= was_unsaved,
                None => *self.document_marker() |= was_unsaved,
            }
            self.saves.failed.push((to.clone(), why));
        } else {
            // The workbench has the document, and its file, aside.
            let file = match &mut self.bench {
                Some(bench) => &mut bench.project_path,
                None => &mut self.project_path,
            };
            match to {
                SaveTo::File(path) => {
                    *file = Some(path.clone());
                    self.recent.record(path);
                }
                // The recent list is of files; the shelf lists these.
                SaveTo::Browser(name) => {
                    *file = None;
                    self.shelf.kept_as(name.clone());
                }
            }
            self.autosave.next_failure_is_news();
            if self.saves.waiting.is_empty() {
                said.push(to.saved_words());
            }
        }
        if let Some(next) = self.saves.waiting.front() {
            said.push(next.to.saving_words());
        }
        said.extend(self.saves.failed.iter().map(|(_, why)| why.clone()));
        self.status = said.join("; ");
    }

    /// With every save answered, what waited for them. If one failed nothing
    /// goes on: the status line says why, and what was asked for is asked for
    /// again by whoever wants it with that known.
    fn after_the_saves(&mut self) -> Task<Message> {
        if self.saves.under_way() {
            return Task::none();
        }
        let go_on = std::mem::take(&mut self.saves.go_on);
        let held = std::mem::take(&mut self.saves.held);
        if !std::mem::take(&mut self.saves.failed).is_empty() {
            // All but the end of an update, which is not asked for twice: the
            // new build is in its place, and it is asked about as a quit is.
            let ends = held.into_iter().find_map(|message| match message {
                Message::UpdateInstalled(id, _) => Some(id),
                _ => None,
            });
            return match ends {
                Some(id) => {
                    self.installing_update = false;
                    self.guard(PendingAction::Quit(id))
                }
                None => Task::none(),
            };
        }
        let mut tasks = Vec::new();
        if go_on
            && !self.document_unsaved()
            && let Some(action) = self.confirm.take()
        {
            tasks.push(self.run_pending(action));
        }
        let held = held
            .into_iter()
            .fold(Task::none(), |before: Task<Message>, message| before.chain(Task::done(message)));
        tasks.push(held);
        Task::batch(tasks)
    }

    /// Keep `message` until the saves under way are answered, if it is one
    /// that waits for them; it is given back otherwise.
    pub(super) fn held_for_a_save(&mut self, message: Message) -> Option<Message> {
        if self.saves.under_way() && waits_for_a_save(&message) {
            self.saves.held.push(message);
            return None;
        }
        Some(message)
    }

    /// Read a file back far enough to know it is this document: the check a
    /// save makes of what it wrote, for a test to make of a file.
    #[cfg(test)]
    pub(super) fn verify_written(&self, path: &Path) -> Result<(), String> {
        let file = std::fs::File::open(path).map_err(|error| error.to_string())?;
        reads_back_as(&mut std::io::BufReader::new(file), &Outline::of(&self.doc))
    }

    /// Save, and wait for it: what a test of anything but the waiting wants.
    #[cfg(test)]
    pub(super) fn save_project(&mut self, path: &Path) {
        self.give_up_autosave();
        let _ = self.begin_save(path.to_path_buf());
        let _ = self.settle_saves();
    }
}
