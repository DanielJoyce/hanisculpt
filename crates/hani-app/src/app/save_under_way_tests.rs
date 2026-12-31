// SPDX-License-Identifier: AGPL-3.0-only

//! What may be done while a save is written (`app/saving.rs`, issue 518):
//! every one of these holds the writing thread back with [`HeldBack`], does
//! something, and lets it go. No test here waits on a clock.

use iced_runtime::Action;
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::time::Duration;

use super::test_support::*;
use super::*;

/// The same of a save in a browser's own storage (issue 660).
#[cfg(test)]
mod in_browser;

/// A close, on a disk that does not answer (issue 747).
#[cfg(test)]
mod closing;

/// *New* and *Open*, on one.
#[cfg(test)]
mod going_on;

/// A disk that does not even say where a file is.
#[cfg(test)]
mod silent_disk;

/// Saves that come down in another order than they were asked for.
#[cfg(test)]
mod any_order;

/// An application with its tasks run, as the window's runtime runs them:
/// what a task answers is sent back, and a window asked to close is noted.
struct Running {
    app: Hani,
    tasks: VecDeque<Task<Message>>,
    closed: bool,
    /// The file the document is saved to, in a folder of the test's own.
    path: PathBuf,
    folder: Scratch,
}

impl Running {
    /// One with a stroke in its document, a net of its own, and no file.
    fn new(name: &str) -> Self {
        let folder = Scratch::new(name);
        let mut app = app_with_unsaved_work();
        app.net = crate::app::net::Net::at(folder.join("autosave.hani"));
        app.recent = crate::recent::Recent::load_from(Some(folder.join("recent")));
        with_an_update(&mut app, &folder);
        let path = folder.join("sculpt.hani");
        Self { app, tasks: VecDeque::new(), closed: false, path, folder }
    }

    /// Send a message, and keep the task it gives back for [`Self::run`].
    fn send(&mut self, message: Message) {
        let task = self.app.update(message);
        self.tasks.push_back(task);
    }

    fn save_to(&mut self, path: &Path) {
        self.send(Message::Save(SaveMessage::Chosen(Some(path.to_path_buf()))));
    }

    /// Run every task there is, and those of the messages they answer with.
    /// The writer must have been let go, or this fails.
    fn run(&mut self) {
        while let Some(task) = self.tasks.pop_front() {
            for action in answers_of(task) {
                match action {
                    Action::Output(message) => self.send(message),
                    Action::Window(iced_runtime::window::Action::Close(_)) => self.closed = true,
                    _ => {}
                }
            }
        }
    }

    /// Another stroke, beside the last.
    fn change(&mut self) {
        let before = digest(&self.app);
        press(&mut self.app, centre_of_viewport() + iced::Vector::new(24.0, 0.0));
        release(&mut self.app);
        assert_ne!(digest(&self.app), before, "the second stroke changed nothing");
        assert!(self.app.unsaved, "the second stroke is not marked");
    }

    fn starred(&self) -> bool {
        self.app.title().contains('*')
    }
}

/// The digest of the document in the file at `path`.
fn in_file(path: &Path) -> u64 {
    let mut opened = app();
    opened.open_project(path);
    assert_eq!(opened.project_path.as_deref(), Some(path), "it did not open: {}", opened.status);
    digest(&opened)
}

/// Put a folder with something in it where the file a save is writing is to
/// go: the write goes through and the rename does not, which is a save that
/// fails as late as one can.
fn block_the_rename(path: &Path) {
    let _ = std::fs::remove_file(path);
    std::fs::create_dir_all(path.join("in the way")).expect("a folder in the file's place");
}

/// The file is what the document was at the press, and what is done while it
/// is written is still to be saved.
#[test]
fn a_save_is_of_the_document_as_it_was_at_the_press() {
    let mut it = Running::new("save-at-the-press");
    let path = it.path.clone();
    let at_the_press = digest(&it.app);
    let held = HeldBack::of(&it.app);
    it.save_to(&path);
    it.change();
    drop(held);
    it.run();

    assert!(it.app.status.starts_with("saved "), "{}", it.app.status);
    assert_eq!(in_file(&path), at_the_press, "the file has what was done after the press");
    assert!(it.app.unsaved && it.starred(), "the later stroke was taken for saved");
}

/// The marker, the title, the document's file, the net and the status line
/// all follow the answer and not the press.
#[test]
fn nothing_is_said_to_be_saved_before_it_is() {
    let mut it = Running::new("save-says");
    let path = it.path.clone();
    it.app.write_autosave();
    let held = HeldBack::of(&it.app);
    it.save_to(&path);

    assert!(it.app.status.starts_with("saving "), "{}", it.app.status);
    assert!(it.app.document_unsaved() && it.starred(), "marked saved while it is written");
    assert!(it.app.project_path.is_none(), "the document has a file that is not written");
    assert!(!path.exists() && wrote_a_net(&it.app), "the net went before the save was down");
    drop(held);
    it.run();

    assert!(it.app.status.starts_with("saved "), "{}", it.app.status);
    assert!(!it.app.document_unsaved() && !it.starred(), "still marked after the save");
    assert_eq!(it.app.project_path.as_deref(), Some(path.as_path()));
    assert!(path.is_file() && !wrote_a_net(&it.app), "the net outlived the save");
}

/// A save that fails at its last step leaves the net, puts the marker back
/// and says so, with nothing changed since the press and with something.
#[test]
fn a_save_that_fails_late_puts_the_marker_back() {
    for changed in [false, true] {
        let mut it = Running::new("save-fails-late");
        let path = it.path.clone();
        it.app.write_autosave();
        let held = HeldBack::of(&it.app);
        it.save_to(&path);
        if changed {
            it.change();
        }
        block_the_rename(&path);
        drop(held);
        it.run();

        assert!(it.app.status.starts_with("could not replace "), "{}", it.app.status);
        assert!(it.app.unsaved && it.starred(), "a failed save cleared the marker");
        assert!(it.app.project_path.is_none(), "a failed save adopted the path");
        assert!(wrote_a_net(&it.app), "a failed save took the net");
        assert!(crate::files::parts_in(&it.folder).is_empty(), "a failed save left its part");
    }
}

/// What lets the document go waits for the save, and then is done.
#[test]
fn a_quit_and_an_open_wait_for_the_save() {
    let other = Running::new("save-then-open-other");
    let mut other_app = other.app;
    other_app.save_project(&other.path);

    let id = iced::window::Id::unique();
    for message in [
        Message::TitleBar(TitleBarMessage::CloseRequested(id)),
        Message::Update(UpdateMessage::Installed(id, Ok(2))),
        Message::Document(DocumentMessage::OpenRecent(other.path.clone())),
        Message::Document(DocumentMessage::OpenChosen(Some(other.path.clone()))),
        Message::Document(DocumentMessage::NewSculpt),
    ] {
        let mut it = Running::new("save-then-go");
        let path = it.path.clone();
        it.change();
        let work = digest(&it.app);
        let held = HeldBack::of(&it.app);
        it.save_to(&path);
        it.send(message.clone());

        assert!(it.app.confirm.is_none(), "{message:?} asked about work being saved");
        assert_eq!(digest(&it.app), work, "{message:?} let the document go");
        assert!(it.app.status.starts_with("waiting for "), "{message:?}: {}", it.app.status);
        drop(held);
        it.run();

        assert_eq!(in_file(&path), work, "{message:?} lost the work");
        assert!(it.app.confirm.is_none(), "{message:?} asked about work that is saved");
        let closes = matches!(
            message,
            Message::TitleBar(TitleBarMessage::CloseRequested(_))
                | Message::Update(UpdateMessage::Installed(..))
        );
        assert_eq!(it.closed, closes, "{message:?}");
        assert_eq!(digest(&it.app) == work, closes, "{message:?} was forgotten");
    }
}

/// If the save fails, what waited for it is not done: no work goes with it.
#[test]
fn a_quit_and_an_open_do_not_follow_a_save_that_fails() {
    let id = iced::window::Id::unique();
    let other = Scratch::new("save-fails-then-open");
    let other = other.join("other.hani");
    app().save_project(&other);
    for message in [
        Message::TitleBar(TitleBarMessage::CloseRequested(id)),
        Message::Document(DocumentMessage::NewSculpt),
    ] {
        let mut it = Running::new("save-fails-then-go");
        let path = it.path.clone();
        let work = digest(&it.app);
        let held = HeldBack::of(&it.app);
        it.save_to(&path);
        it.send(message.clone());
        // A file chosen waits as well.
        it.send(Message::Document(DocumentMessage::OpenChosen(Some(other.clone()))));
        block_the_rename(&path);
        drop(held);
        it.run();

        assert!(!it.closed, "{message:?} closed the window on a failed save");
        assert_eq!(digest(&it.app), work, "{message:?} let the document go");
        assert!(it.app.status.starts_with("could not"), "{}", it.app.status);
        // Asked again, it asks, as it does of any unsaved work.
        it.send(message.clone());
        assert!(it.app.confirm.is_some(), "{message:?} did not ask");
    }
}

/// An update that has put the new build in place is not asked for twice:
/// where the save before it fails, the restart asks about the work.
#[test]
fn an_update_in_place_asks_when_the_save_before_it_fails() {
    let mut it = Running::new("save-fails-then-update");
    let path = it.path.clone();
    let id = iced::window::Id::unique();
    let held = HeldBack::of(&it.app);
    it.save_to(&path);
    // As the press of Install does.
    it.app.let_the_document_go(super::let_go::LetGoFor::ARestart);
    it.app.restart.install = super::restart::Install::UnderWay { name: "build 2".to_string() };
    it.send(Message::Update(UpdateMessage::Installed(id, Ok(2))));
    block_the_rename(&path);
    drop(held);
    it.run();

    assert!(!it.closed, "the window closed on work in no file");
    assert_eq!(it.app.confirm, Some(PendingAction::Restart(id)));
    assert_eq!(it.app.update_in_place(), Some("build 2"), "the install is still said to run");
    assert!(it.app.status.starts_with("could not"), "{}", it.app.status);
    assert!(it.app.let_go.is_none(), "the document is still taken for one let go");
}

/// A quit after a change made while the save was written asks about that
/// change once the save is down.
#[test]
fn a_quit_asks_about_what_was_done_after_the_press() {
    let mut it = Running::new("save-change-quit");
    let path = it.path.clone();
    let id = iced::window::Id::unique();
    let held = HeldBack::of(&it.app);
    it.save_to(&path);
    it.change();
    it.send(Message::TitleBar(TitleBarMessage::CloseRequested(id)));
    drop(held);
    it.run();

    assert!(!it.closed, "the later stroke went with the window");
    assert_eq!(it.app.confirm, Some(PendingAction::Quit(id)));
}

/// "Save and close" closes when the save is down, and a second press of it
/// is the first again.
#[test]
fn save_and_close_closes_after_the_save() {
    let mut it = Running::new("save-and-close");
    let path = it.path.clone();
    it.app.save_project(&path);
    it.change();
    let work = digest(&it.app);
    let id = iced::window::Id::unique();
    it.send(Message::TitleBar(TitleBarMessage::CloseRequested(id)));
    let held = HeldBack::of(&it.app);
    it.send(Message::Save(SaveMessage::ConfirmAnswered(ConfirmChoice::Save)));
    it.send(Message::Save(SaveMessage::ConfirmAnswered(ConfirmChoice::Save)));

    assert_eq!(it.app.confirm, Some(PendingAction::Quit(id)), "it went on before the save");
    assert_eq!(it.app.saves.waiting(), 0, "the second press asked for a second save");
    drop(held);
    it.run();
    assert!(it.closed && it.app.confirm.is_none(), "it did not go on after the save");
    assert_eq!(in_file(&path), work);
}

/// It does not close on what was done to the document since the press: the
/// prompt stays up, and asks about that.
#[test]
fn save_and_close_asks_about_what_came_after_the_press() {
    let mut it = Running::new("save-and-asked-again");
    let path = it.path.clone();
    let id = iced::window::Id::unique();
    it.send(Message::TitleBar(TitleBarMessage::CloseRequested(id)));
    let held = HeldBack::of(&it.app);
    it.send(Message::Save(SaveMessage::ThenContinue(Some(path.clone()))));
    // As work begun before the prompt and landing under it leaves it.
    it.app.unsaved = true;
    drop(held);
    it.run();

    assert!(path.is_file(), "{}", it.app.status);
    assert!(!it.closed, "it closed on a change in no file");
    assert_eq!(it.app.confirm, Some(PendingAction::Quit(id)));
}

/// Cancel while that save is written takes back the close and not the save;
/// a save that fails leaves the prompt up and the window open.
#[test]
fn save_and_close_can_be_cancelled_and_can_fail() {
    for fails in [false, true] {
        let mut it = Running::new("save-and-not-close");
        let path = it.path.clone();
        let id = iced::window::Id::unique();
        it.send(Message::TitleBar(TitleBarMessage::CloseRequested(id)));
        let held = HeldBack::of(&it.app);
        it.send(Message::Save(SaveMessage::ThenContinue(Some(path.clone()))));
        if fails {
            block_the_rename(&path);
        } else {
            it.send(Message::Save(SaveMessage::ConfirmAnswered(ConfirmChoice::Cancel)));
        }
        drop(held);
        it.run();

        assert!(!it.closed, "it closed (the save failed: {fails})");
        assert_eq!(it.app.confirm.is_some(), fails, "the prompt (the save failed: {fails})");
        assert_eq!(it.app.document_unsaved(), fails);
        assert_eq!(path.is_file(), !fails);
    }
}

/// Of saves of one file the last is what is in it, and one overtaken before
/// it began is left out. A plain Save goes where the last one went.
#[test]
fn the_last_save_of_a_file_is_what_it_holds() {
    let mut it = Running::new("save-twice");
    let path = it.path.clone();
    let held = HeldBack::of(&it.app);
    it.save_to(&path);
    it.change();
    it.send(Message::Save(SaveMessage::Requested));
    it.send(Message::Save(SaveMessage::Requested));
    assert_eq!(it.app.saves.waiting(), 1, "one save of the file is enough to wait");
    let last = digest(&it.app);
    drop(held);
    it.run();

    assert_eq!(in_file(&path), last, "the earlier save was the last to be written");
    assert!(!it.app.document_unsaved(), "{}", it.app.status);
    assert!(it.app.status.starts_with("saved "), "{}", it.app.status);
}

/// Save As while a save runs writes both files, each as it was at its own
/// press, and the document is then in the second.
#[test]
fn a_save_as_while_a_save_runs_writes_both() {
    let mut it = Running::new("save-then-save-as");
    let (path, second) = (it.path.clone(), it.folder.join("second.hani"));
    let first = digest(&it.app);
    let held = HeldBack::of(&it.app);
    it.save_to(&path);
    it.change();
    it.save_to(&second);
    let last = digest(&it.app);
    drop(held);
    it.run();

    assert_eq!(in_file(&path), first);
    assert_eq!(in_file(&second), last);
    assert_eq!(it.app.project_path.as_deref(), Some(second.as_path()));
    assert!(!it.app.document_unsaved());
}

/// A save that fails with another after it: the later one has the work, so
/// the marker goes with it, and the failure is still said at the end.
#[test]
fn a_failure_is_said_though_a_later_save_goes_through() {
    let mut it = Running::new("save-fails-then-save-as");
    let (path, second) = (it.path.clone(), it.folder.join("second.hani"));
    let held = HeldBack::of(&it.app);
    it.save_to(&path);
    it.save_to(&second);
    block_the_rename(&path);
    drop(held);
    it.run();

    assert!(second.is_file() && !it.app.document_unsaved());
    let said = &it.app.status;
    assert!(said.starts_with("saved ") && said.contains("; could not replace "), "{said}");

    // And the other way about: what the one that failed had is in no file.
    let mut it = Running::new("save-as-fails-after-a-save");
    let (path, second) = (it.path.clone(), it.folder.join("second.hani"));
    let held = HeldBack::of(&it.app);
    it.save_to(&path);
    it.change();
    it.save_to(&second);
    block_the_rename(&second);
    drop(held);
    it.run();
    assert!(it.app.unsaved, "the stroke after the first save is marked saved");
    assert_eq!(it.app.project_path.as_deref(), Some(path.as_path()));
    assert!(it.app.status.starts_with("could not replace "), "{}", it.app.status);
}

/// Two saves that both fail, with nothing done between them: the stroke was
/// in the first of them alone, and is in no file.
#[test]
fn what_a_failed_save_had_is_the_next_ones_to_lose() {
    let mut it = Running::new("save-fails-twice");
    let (path, second) = (it.path.clone(), it.folder.join("second.hani"));
    let held = HeldBack::of(&it.app);
    it.save_to(&path);
    it.save_to(&second);
    block_the_rename(&path);
    block_the_rename(&second);
    drop(held);
    it.run();
    assert!(it.app.unsaved && it.starred(), "work in no file is marked saved");
}

/// A save overtaken by another of the same file had a stroke the other did
/// not count as its own. If that one fails the stroke is in no file.
#[test]
fn what_an_overtaken_save_had_goes_with_the_one_that_overtook_it() {
    let mut it = Running::new("save-overtaken-fails");
    let (path, second) = (it.path.clone(), it.folder.join("second.hani"));
    let held = HeldBack::of(&it.app);
    it.save_to(&path);
    it.change();
    it.save_to(&second);
    it.save_to(&second);
    assert_eq!(it.app.saves.waiting(), 1, "the fixture needs one overtaken");
    block_the_rename(&second);
    drop(held);
    it.run();
    assert_eq!(it.app.project_path.as_deref(), Some(path.as_path()));
    assert!(it.app.unsaved && it.starred(), "the later stroke is marked saved");
}

/// A file that could not be written and then was: the status line has no
/// failure left to say, and what waited for the saves is done.
#[test]
fn a_file_saved_after_all_is_not_said_to_have_failed() {
    let mut it = Running::new("save-fails-then-saves");
    let path = it.path.clone();
    let held = HeldBack::of(&it.app);
    it.save_to(&path);
    it.save_to(&path);
    let id = iced::window::Id::unique();
    it.send(Message::TitleBar(TitleBarMessage::CloseRequested(id)));
    block_the_rename(&path);
    drop(held);
    // The first is written, and the second not begun before it is answered.
    it.app.autosave.writer.settle_or_fail();
    std::fs::remove_dir_all(&path).expect("the folder in the file's place");
    it.run();
    let said = &it.app.status;
    assert!(said.starts_with("saved ") && !said.contains("could not"), "{said}");
    assert!(it.closed, "the close did not follow a save that went through");
}

/// What was done after a file was chosen, while the save the choice waits
/// for is written, is in no answer and in no file. It is asked about.
#[test]
fn a_choice_that_waited_for_a_save_asks_about_what_was_done_since() {
    let folder = Scratch::new("save-then-choice-other");
    let other = folder.join("other.hani");
    app().save_project(&other);
    for changed in [false, true] {
        let mesh = crate::app::ImportPayload::new(Ok(imported_with(None)));
        let roads = [
            (
                Message::Document(DocumentMessage::OpenRequested),
                Message::Document(DocumentMessage::OpenChosen(Some(other.clone()))),
            ),
            (
                Message::Document(DocumentMessage::ImportRequested),
                Message::Document(DocumentMessage::ImportLoaded(mesh)),
            ),
        ];
        for (ask, choice) in roads {
            let mut it = Running::new("save-then-choice");
            let path = it.path.clone();
            // Not `send`, which would put up the chooser.
            update(&mut it.app, ask);
            update(
                &mut it.app,
                Message::Save(SaveMessage::ConfirmAnswered(ConfirmChoice::Discard)),
            );
            let documents = it.app.documents;
            let held = HeldBack::of(&it.app);
            it.save_to(&path);
            it.send(choice.clone());
            if changed {
                it.change();
            }
            drop(held);
            it.run();
            assert_eq!(it.app.confirm.is_some(), changed, "{choice:?}, {changed}");
            assert_eq!(it.app.documents == documents, changed, "{choice:?}, {changed}");
        }
    }
}

/// An autosave under way is given up for a save, which waits for none of it at
/// the press, and does not land after it: with the save down there is no net.
#[test]
fn an_autosave_under_way_does_not_outlive_a_save() {
    let mut it = Running::new("autosave-then-save");
    let path = it.path.clone();
    let held = HeldBack::of(&it.app);
    let _ = it.app.begin_autosave();
    assert!(it.app.autosave.in_flight(), "the fixture needs an autosave under way");
    it.save_to(&path);
    assert!(!it.app.autosave.in_flight(), "the autosave went on beside the save");
    drop(held);
    it.run();

    assert!(path.is_file(), "{}", it.app.status);
    assert!(!wrote_a_net(&it.app), "the autosave landed after the save");
    assert!(crate::files::parts_in(&it.folder).is_empty(), "the autosave left its part");
}

/// No autosave begins while a save is written, though one is due for what
/// was done since the press, and one begins after it.
#[test]
fn an_autosave_waits_for_the_save_under_way() {
    let mut it = Running::new("save-then-autosave");
    let path = it.path.clone();
    let held = HeldBack::of(&it.app);
    it.save_to(&path);
    it.change();
    it.app.last_autosave = hani_core::testing::ago(Duration::from_secs(600));
    it.app.last_activity = hani_core::testing::ago(Duration::from_secs(60));
    assert!(it.app.autosave_due().is_none(), "an autosave is due beside a save");
    update(&mut it.app, Message::Wake);
    assert!(!it.app.autosave.in_flight(), "an autosave began beside a save");
    drop(held);
    it.run();

    wait_out_the_interval(&mut it.app);
    assert!(wrote_a_net(&it.app), "no autosave was begun after the save");
}

/// The answer to a save reaches the document though the workbench was
/// entered meanwhile and has the test piece in its place.
#[test]
fn the_answer_reaches_a_document_put_aside_by_the_workbench() {
    use super::workbench::Piece;
    for fails in [false, true] {
        let mut it = Running::new("save-then-workbench");
        let path = it.path.clone();
        let held = HeldBack::of(&it.app);
        it.save_to(&path);
        it.send(Message::Workbench(WorkbenchMessage::Opened(Piece::Ball)));
        assert!(it.app.on_the_bench());
        if fails {
            block_the_rename(&path);
        }
        drop(held);
        it.run();
        it.send(Message::Workbench(WorkbenchMessage::Left));

        assert_eq!(it.app.unsaved, fails, "{}", it.app.status);
        assert_eq!(it.app.project_path.is_some(), !fails);
    }
}

/// With no room under the memory ceiling for a copy that does not share its
/// bricks, a save holds nobody at the press: its copy shares them all, until
/// the first change, which waits until it is let go.
#[test]
fn with_no_room_for_a_copy_a_save_is_waited_for_by_the_first_change() {
    let mut it = Running::new("save-in-place");
    let path = it.path.clone();
    let at_the_press = digest(&it.app);
    let charged = charged(&it.app);
    with_ceiling(&mut it.app, charged * 2 - 1);
    it.app.write_autosave();
    let waited_for = busy_until_waited_for(&it.app);
    it.save_to(&path);
    assert!(!waited_for.load(Ordering::Acquire), "the press waited for the save");
    assert!(it.app.saves.under_way(), "{}", it.app.status);
    it.change();
    assert!(waited_for.load(Ordering::Acquire), "a second document past the ceiling");
    it.run();
    assert!(it.app.status.starts_with("saved "), "{}", it.app.status);
    assert_eq!(in_file(&path), at_the_press, "the file has what was done after the press");
    assert!(it.app.unsaved && !wrote_a_net(&it.app));
}

/// A change that waits for room waits until the save's copy is let go, and not
/// for what the disk still has to do for the file (issue 747): the rest of the
/// save here has the change made before it.
#[test]
fn a_change_waits_for_the_copy_and_not_for_the_disk() {
    let mut it = Running::new("save-copy-let-go");
    let path = it.path.clone();
    let charged = charged(&it.app);
    let (go, held) = std::sync::mpsc::channel();
    // Not begun before the change waits for it, so the copy is there to wait
    // for.
    let waited_for = busy_until_waited_for(&it.app);
    it.app.saves.held_once_written = Some(held);
    it.save_to(&path);
    with_ceiling(&mut it.app, charged);
    it.change();
    assert!(waited_for.load(Ordering::Acquire), "the change was made beside the copy");
    assert_eq!(it.app.saves.copies_held(), 0);
    // The thread is still held with its file written: one that waited for the
    // rest of the save would have been let go by the thread's own patience.
    assert!(go.send(()).is_ok(), "the change waited for the disk: {}", it.app.status);
    assert!(it.app.saves.under_way(), "the answer was taken: {}", it.app.status);
    it.run();
    assert!(path.is_file() && !it.app.saves.under_way(), "{}", it.app.status);
}

/// A change that the ceiling has no room for beside the saves' copies waits
/// until they are let go, and is made. The saves are never given up, and what
/// waited for them goes on after them, with one under way and with two.
#[test]
fn a_change_with_no_room_beside_a_save_waits_for_it() {
    for saves in [1, 2] {
        let mut it = Running::new("save-waited-for");
        let path = it.path.clone();
        let second = it.folder.join("second.hani");
        let before = charged(&it.app);
        let at_the_press = digest(&it.app);
        let waited_for = busy_until_waited_for(&it.app);
        it.save_to(&path);
        if saves == 2 {
            it.save_to(&second);
        }
        let id = iced::window::Id::unique();
        it.send(Message::TitleBar(TitleBarMessage::CloseRequested(id)));
        assert!(!waited_for.load(Ordering::Acquire), "the close waited for the save");

        // Room for a second body with none of the copies.
        with_ceiling(&mut it.app, before * 2 + before / 2);
        it.send(Message::Outliner(OutlinerMessage::Duplicated));
        assert!(waited_for.load(Ordering::Acquire), "the copy was made beside the save's");
        let copies = it.app.saves.copies_held();
        assert!(charged(&it.app) + copies <= it.app.ceiling, "{saves} saves: {copies}");
        assert!(charged(&it.app) > before, "the change was not made: {}", it.app.status);
        assert!(it.app.unsaved && !it.closed && it.app.confirm.is_none());
        it.run();
        assert!(!it.app.saves.under_way());
        assert_eq!(in_file(&path), at_the_press, "the save was given up");
        assert_eq!(second.is_file(), saves == 2);
        assert_eq!(it.app.confirm, Some(PendingAction::Quit(id)), "the close was forgotten");
    }
}

/// Nor does a change wait for the disk with a second save behind the first, or
/// one to the file that a save left to itself has still to reach: a save whose
/// turn has not come is encoded where there is room for its bytes, and goes to
/// the disk in its turn all the same.
#[test]
fn a_change_does_not_wait_for_the_disk_behind_a_second_save() {
    for left in [false, true] {
        let mut it = Running::new("save-behind-a-save");
        let path = it.path.clone();
        // Not let go, or the change would be waiting for this test.
        let (go, held) = std::sync::mpsc::channel();
        it.app.saves.held_once_written = Some(held);
        it.save_to(&path);
        it.app.saves.wait_for_the_copies();
        if left {
            it.send(Message::Document(DocumentMessage::NewSculpt));
            closing::a_long_wait(&mut it);
            it.send(Message::Save(SaveMessage::WaitAnswered(crate::app::WaitChoice::GoOn)));
        }
        it.change();
        it.save_to(&path);
        let at_the_press = digest(&it.app);
        // Room for the bytes, and not for a copy.
        let no_room = charged(&it.app) * 2 - 1;
        with_ceiling(&mut it.app, no_room);
        it.change();
        assert!(it.app.saves.under_way(), "the answer was taken: {}", it.app.status);
        let copies = it.app.saves.copies_held();
        assert!(copies > 0 && charged(&it.app) + copies <= no_room, "left {left}: {copies}");
        assert!(go.send(()).is_ok(), "the change waited for the disk: {}", it.app.status);
        it.run();
        assert_eq!(in_file(&path), at_the_press, "left {left}: {}", it.app.status);
        assert_eq!(it.app.saves.copies_held(), 0);
    }
}

/// A pointer that only moves waits for no save, though there is no room left
/// beside its copy: a mouse, and a pen over the screen, which comes as a finger
/// that is not down. A move with a stroke under way does.
#[test]
fn a_hover_waits_for_no_save_and_a_stroke_does() {
    let position = centre_of_viewport();
    let moved = PointerEvent::Moved { position, size: SIZE };
    let phase = crate::message::TouchPhase::Moved;
    let pen = PointerEvent::Touch { finger: 7, phase, position, size: SIZE };
    for (what, event, waits) in
        [("a mouse", moved, false), ("a pen", pen, false), ("a stroke", moved, true)]
    {
        let mut it = Running::new("save-hovered-over");
        if waits {
            press(&mut it.app, position);
            assert!(it.app.drag.is_some(), "the fixture needs a stroke");
        }
        let waited_for = busy_until_waited_for(&it.app);
        let waited = || waited_for.load(Ordering::Acquire);
        // Not by its message, which would end the stroke.
        let saved = it.app.begin_save(it.path.clone());
        it.tasks.push_back(saved);
        let no_room = charged(&it.app);
        with_ceiling(&mut it.app, no_room);
        update(&mut it.app, Message::Pointer(event));
        // Before the frame, which asks for a stroke under way too.
        assert_eq!(waited(), waits, "{what}: whether it waited at once");
        update(&mut it.app, Message::Frame);
        assert!(it.app.moves.is_empty(), "{what}: the move was not handled");
        assert_eq!(waited(), waits, "{what}: whether it waited");
        release(&mut it.app);
        it.app.autosave.writer.settle_or_fail();
        it.run();
        assert!(it.path.is_file(), "{what}: {}", it.app.status);
    }
}

/// A save that a change waited for and that failed says so, over whatever the
/// change said, and what waited for the save is not done, nor is what comes
/// before it was told.
#[test]
fn a_save_waited_for_by_a_change_can_fail() {
    for saves in [1, 2] {
        let mut it = Running::new("save-waited-for-fails");
        let path = it.path.clone();
        block_the_rename(&path);
        let before = charged(&it.app);
        it.save_to(&path);
        if saves == 2 {
            let second = it.folder.join("second.hani");
            it.save_to(&second);
        }
        with_ceiling(&mut it.app, before * 2 + before / 2);
        it.send(Message::Outliner(OutlinerMessage::Duplicated));
        assert!(charged(&it.app) > before, "{}", it.app.status);
        let copies = it.app.saves.copies_held();
        assert!(charged(&it.app) + copies <= it.app.ceiling, "{saves} saves: {copies}");
        let work = digest(&it.app);
        it.send(Message::Document(DocumentMessage::NewSculpt));
        assert!(it.app.confirm.is_none(), "asked before the failure was told");
        it.run();
        assert!(it.app.status.contains("could not replace "), "{}", it.app.status);
        assert_eq!(digest(&it.app), work, "the document was let go");
        assert!(it.app.unsaved);
    }
}

/// The failure of a save stays on the status line until something else is
/// said for what the person does, or a save goes through. The autosave's own
/// is not said over it, and is said after.
#[test]
fn an_autosave_that_fails_does_not_take_the_place_of_a_failed_save() {
    let mut it = Running::new("save-failure-stays");
    let path = it.path.clone();
    // In a folder of its own: what is in the way of its part is in the way of
    // any other in the folder.
    let folder = it.folder.join("state");
    std::fs::create_dir_all(&folder).unwrap();
    let net = folder.join("autosave.hani");
    it.app.net = crate::app::net::Net::at(net.clone());
    let blocked = crate::files::InTheWay::of(&net);
    block_the_rename(&path);
    it.save_to(&path);
    it.run();
    let said = it.app.status.clone();
    assert!(said.starts_with("could not replace "), "{said}");
    for _ in 0..2 {
        interval_and_pause_gone_by(&mut it.app);
        let before = it.app.last_autosave;
        it.send(Message::Wake);
        assert!(it.app.last_autosave > before, "no autosave was tried");
        assert_eq!(it.app.status, said, "the autosave took its place");
    }

    // They go on to something else.
    it.send(Message::Outliner(OutlinerMessage::Duplicated));
    assert_ne!(it.app.status, said);
    interval_and_pause_gone_by(&mut it.app);
    it.send(Message::Wake);
    assert!(it.app.status.starts_with("could not autosave: "), "{}", it.app.status);

    // And a save that goes through is said over the failure of one before.
    drop(blocked);
    it.save_to(&path);
    it.run();
    assert!(it.app.status.starts_with("could not replace "), "{}", it.app.status);
    let other = it.folder.join("other.hani");
    it.save_to(&other);
    it.run();
    assert!(it.app.status.starts_with("saved "), "{}", it.app.status);
}
