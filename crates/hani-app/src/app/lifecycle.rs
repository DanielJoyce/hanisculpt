// SPDX-License-Identifier: AGPL-3.0-only

//! The application's own life: the window title, what it listens to, the
//! actions that would discard work and the prompt that guards them, and what is
//! said of an update. Its install and restart are in `app/restart.rs`. Moved
//! out of `app.rs` (issue 189).

use super::let_go::LetGoFor;
use super::*;

/// What the user answered to the unsaved-work prompt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfirmChoice {
    /// Write the file first, then go on with whatever was asked for.
    Save,
    /// Throw the changes away and go on.
    Discard,
    /// Stay where we are and do nothing.
    Cancel,
}

impl Hani {
    /// What the sculpt is called, for the window title and the header.
    ///
    /// One function so the two cannot drift: the header used to derive this
    /// itself. Clean, as a status line shows a file's name: a line break in
    /// one is no part of a title.
    pub(crate) fn document_name(&self) -> String {
        // What a browser keeps goes by its name. The workbench's piece has none.
        if let Some(kept) = &self.shelf.kept
            && !self.on_the_bench()
        {
            return crate::files::shown(format!("{}.{PROJECT_EXTENSION}", kept.name));
        }
        match &self.project_path {
            Some(path) => {
                crate::files::shown(path.file_name().unwrap_or(path.as_os_str()).to_string_lossy())
            }
            None => "untitled".to_string(),
        }
    }

    /// The window title, which is where the unsaved marker is most visible.
    ///
    /// iced re-evaluates this after every message through
    /// `program::with_title`, so the star appears the moment a stroke lands
    /// with nothing else to wire. The spaced hyphen is a title bar's
    /// separator, as Windows writes it, and not a dash in prose (issue 530).
    pub fn title(&self) -> String {
        let star = if self.marked_unsaved() { "*" } else { "" };
        format!("{}{star} - HaniSculpt", self.document_name())
    }

    pub fn subscription(&self) -> Subscription<Message> {
        Subscription::batch([
            // Frames while something moves or is owed one, and otherwise
            // what wakes a window that draws nothing. The list is
            // `why_frames`: see `app/redraw.rs` (issue 50).
            self.redraw_subscription(),
            // The window manager's close button. `main` sets
            // `exit_on_close_request(false)`, so this is the ONLY thing that
            // ends the application -- if this subscription is ever dropped the
            // window becomes unclosable.
            iced::window::close_requests()
                .map(|value| Message::TitleBar(TitleBarMessage::CloseRequested(value))),
            // Keyboard shortcuts, on events the widget tree IGNORED. They
            // lived in the shader widget for a year, captured window-wide,
            // "because the shader already receives every event" -- and that
            // capture stole 1-7, s, u, x, y and z from every text field in
            // the application, because the shader traverses before the panel.
            // Filtering on Ignored is what makes them focus-aware: a focused
            // text input consumes its keystrokes, and a shortcut fires only
            // when nothing else wanted the key.
            //
            // What that callback must NOT do is decide what a key means.
            // `listen_with` takes a bare `fn` pointer, not a closure, so there
            // is no `self` there and no way to get one: whether a modal is up,
            // whether a gesture is in flight, whether the document can even
            // take the change are all invisible from inside it. It forwards
            // the key and `on_key` decides. Reaching for a static or a global
            // to dodge that is how the two halves drift apart.
            //
            // It is `key_event`, a named function rather than an inline
            // closure, purely so the tests can call it -- see the tests on it
            // for what silently breaks when it is wrong.
            iced::event::listen_with(key_event),
        ])
    }

    /// Run an action that discards the document, now that it has been allowed.
    pub(super) fn run_pending(&mut self, action: PendingAction) -> Task<Message> {
        match action {
            PendingAction::NewSculpt => {
                self.reset_sculpt();
                Task::none()
            }
            // These three replace the document when there is a file to
            // replace it with: see `app/let_go.rs`.
            PendingAction::Open => {
                self.let_the_document_go(LetGoFor::AFile);
                Task::perform(pick_project_to_open(self.last_folder.clone()), |path| {
                    Message::Document(DocumentMessage::OpenChosen(path))
                })
            }
            PendingAction::OpenRecent(path) => {
                self.open_project(&path);
                self.say_what_did_not_reach(&path);
                Task::none()
            }
            PendingAction::RecoverAutosave => {
                self.recover_autosave();
                Task::none()
            }
            PendingAction::OpenStored(name) => {
                self.let_the_document_go(LetGoFor::AFile);
                let changes = self.shelf.changes(&name);
                self.fetch_kept(name, crate::app::AfterFetch::Open { changes })
            }
            PendingAction::OpenFetched { name, changes, found } => {
                self.open_fetched(name, changes, found);
                Task::none()
            }
            PendingAction::Import => {
                self.let_the_document_go(LetGoFor::AFile);
                Task::perform(pick_mesh_to_import(self.last_folder.clone()), |path| {
                    Message::Document(DocumentMessage::ImportChosen(path))
                })
            }
            PendingAction::ImportRead(read) => {
                if let Some(Ok(imported)) = read.take() {
                    self.adopt_import(imported);
                }
                Task::none()
            }
            // Destroying the last window is what ends a non-daemon iced
            // application (`iced_winit` sends `Control::Exit` once the window
            // manager is empty), so this really does quit.
            // In a browser there is nothing to quit to: closing the drawing
            // surface leaves a dead page. A tab closes itself; a hosting
            // webview is told, with the leave warning taken down, since what
            // was not saved has just been saved or let go. See
            // `web::tell_host`.
            PendingAction::Quit(_) if cfg!(target_arch = "wasm32") => {
                self.leave_to_the_host();
                Task::none()
            }
            PendingAction::Quit(_) => self.close_for_good(),
            PendingAction::Restart(id) => self.go_on_with_the_restart(id),
        }
    }

    /// Close the window, which ends the application, and take this
    /// session's own crash net away (issue 558): left, it would stand and
    /// be offered at the next start, and nine such closes would turn the
    /// autosave off. Only where the person has answered for everything in
    /// the document. A quit comes by [`Hani::run_pending`], in the same
    /// call to `update` as the answer (nothing unsaved, Discard in the
    /// prompt, or a save that is down with nothing changed since its press,
    /// `app/saving.rs`), so nothing can change between. A restart for an
    /// update does not come here: it takes the net away before it starts the
    /// new build, and only with nothing in no file (`app/restart.rs`). A crash
    /// or a kill does not either, and leaves the net.
    pub(super) fn close_for_good(&mut self) -> Task<Message> {
        self.clear_autosave();
        self.leave()
    }

    /// Do `action`, or ask first if there is work to lose.
    ///
    /// An action that closes the window first pays what a close owes
    /// (`app/flush.rs`), before the question is asked: a release paid can
    /// make an undo entry, which is work to lose.
    pub(super) fn guard(&mut self, action: PendingAction) -> Task<Message> {
        let flushed = if action.closes().is_some() { self.flush_settings() } else { Task::none() };
        if self.would_lose_work(&action) {
            // The welcome screen has answered what it asked, and a menu is done
            // with: neither is there again once the question is answered.
            self.close_page(Page::Welcome);
            self.menu = None;
            self.confirm = Some(action);
            return flushed;
        }
        Task::batch([flushed, self.run_pending(action)])
    }

    /// Whether carrying `action` out would cost the user something they cannot
    /// get back with one gesture.
    ///
    /// `unsaved` for everything, and for an import **the body count as well,
    /// whether or not anything is unsaved**. Import replaces every body with
    /// the mesh it reads. With a saved five-body project open, `unsaved` is
    /// false, so it used to discard all five having asked nothing: no dialog,
    /// no prompt, nothing in the status line. The file on disk survives, which
    /// is the only reason this is a prompt and not a refusal. Reassembling
    /// five bodies by hand is not a recovery a user should have to make because
    /// a menu item did more than its name said.
    ///
    /// Open is deliberately NOT guarded the same way: it puts a document the
    /// user picked in place of this one, which is what its name promises.
    ///
    /// What the card of a save that does not come down has just been answered
    /// about is not asked about again (`app/save_waits.rs`).
    fn would_lose_work(&self, action: &PendingAction) -> bool {
        (self.document_unsaved() && !self.saves.told_to_go_on())
            || (matches!(action, PendingAction::Import | PendingAction::ImportRead(_))
                && self.doc.body_count() > 1)
    }

    /// Act on the answer to the unsaved-work prompt.
    pub(super) fn answer_confirm(&mut self, choice: ConfirmChoice) -> Task<Message> {
        match choice {
            ConfirmChoice::Cancel => {
                match self.confirm.take() {
                    // In place of "importing ...", which was up till now.
                    Some(PendingAction::ImportRead(_)) => {
                        self.status = Status::told("the mesh was not imported");
                    }
                    Some(PendingAction::Restart(_)) => self.say_it_is_in_place(),
                    _ => {}
                }
                Task::none()
            }
            ConfirmChoice::Discard => match self.confirm.take() {
                Some(action) => self.run_pending(action),
                None => Task::none(),
            },
            // In a browser, kept there. See `app/shelf.rs`.
            #[cfg(target_arch = "wasm32")]
            ConfirmChoice::Save => self.shelf_save_and_go_on(),
            #[cfg(not(target_arch = "wasm32"))]
            ConfirmChoice::Save => match self.save_target() {
                // It has a file already, so this is a plain write. The
                // prompt stays up until it is down, and if it fails, when
                // `status` says why: the user can still choose to discard or
                // cancel rather than lose the work to a write that did not
                // happen.
                Some(path) => self.save_and_go_on(path),
                // No file yet, so ask for one. The prompt stays up until the
                // dialog comes back, which is what `SaveMessage::ThenContinue` settles.
                None => Task::perform(pick_project_to_save(self.last_folder.clone()), |path| {
                    Message::Save(SaveMessage::ThenContinue(path))
                }),
            },
        }
    }

    /// Report an update refusal to BOTH places a user might be looking, and
    /// write it down where it survives the window closing.
    ///
    /// **One writer, so a new update outcome cannot reach one surface and miss
    /// the others.** The status line is the general one and is enough whenever
    /// the welcome screen is down; `update_failure` is what the welcome card
    /// draws, because that card covers the status line and carries an install
    /// button of its own; the journal is what is still there tomorrow, and the
    /// only thing a Windows release build leaves behind at all. Anything that
    /// assigns `self.status` directly for an update outcome is a bug of the
    /// shape this exists to prevent.
    pub(super) fn update_says(&mut self, step: crate::update::journal::Step, why: String) {
        let build = self.offer.as_ref().map(|offer| offer.build);
        self.update_says_of(step, build, why);
    }

    /// [`Hani::update_says`] about a stated build.
    ///
    /// The revert path needs this: the build it is about comes from
    /// `crash_revert` -- the build being rolled back FROM -- and not from
    /// `self.offer`, which is whatever an update check last advertised and is
    /// an unrelated number. Recording the offer there put a failed revert and
    /// the successful revert beside it under two different builds.
    pub(super) fn update_says_of(
        &mut self,
        step: crate::update::journal::Step,
        build: Option<u64>,
        why: String,
    ) {
        crate::update::journal::failed(step, build, &why);
        self.update_shows(why);
    }

    /// Show an update outcome that has ALREADY been written down.
    ///
    /// Separate from [`Hani::update_says`] because the refusals raised inside
    /// the install task record themselves, where they are raised, and one of
    /// the start after it is about the build in place and not the one on offer
    /// (`app/restart.rs`).
    pub(super) fn update_shows(&mut self, why: String) {
        self.update_failure = Some(why.clone());
        self.status = Status::refused(why);
    }
}
