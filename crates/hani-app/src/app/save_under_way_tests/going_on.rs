// SPDX-License-Identifier: AGPL-3.0-only

//! Another document in the place of one whose save does not come down
//! (`app/save_waits.rs`, issue 747), and what becomes of the save left to
//! itself. The disk is the writing thread held back, as in `closing.rs`.

use super::closing::{a_long_wait, until_the_card};
use super::*;
use crate::app::pressing::{Screen, stands_down};
use crate::app::save_waits::SaveWaits;

impl Running {
    /// *New*, asked for with a save stuck, and told to go on without it. What
    /// is kept back is the words of the saves left, which come with the disk.
    fn new_without_the_disk(&mut self) -> VecDeque<Task<Message>> {
        self.send(Message::Document(DocumentMessage::NewSculpt));
        self.goes_on()
    }

    /// The card's *Go on without waiting*, once it is up.
    pub(super) fn goes_on(&mut self) -> VecDeque<Task<Message>> {
        a_long_wait(self);
        assert!(self.app.saves.under_way(), "nothing is stuck");
        self.send(Message::Save(SaveMessage::WaitAnswered(WaitChoice::GoOn)));
        assert!(!self.app.saves.under_way() && !self.app.offers_to_go_on());
        assert_eq!(self.app.saves.waits, SaveWaits::Not);
        std::mem::take(&mut self.tasks)
    }
}

/// Every road to another document offers, after a while, to go on with the
/// save not down, and goes on without a second question. The window lives on:
/// what the save comes to is said, and it takes nothing that is the new
/// document's, its file or its crash net.
#[test]
fn another_document_does_not_wait_for_ever() {
    let roads: [(&str, bool); 4] =
        [("New", false), ("an open", false), ("Save at the prompt", false), ("New", true)];
    for (road, fails) in roads {
        let mut it = Running::new("go-on");
        let path = it.path.clone();
        let other = it.folder.join("other.hani");
        with_ball(6.0).save_project(&other);
        let work = digest(&it.app);
        it.app.write_autosave();
        let held = HeldBack::of(&it.app);
        match road {
            "New" => {
                it.save_to(&path);
                it.send(Message::Document(DocumentMessage::NewSculpt));
            }
            "an open" => {
                it.save_to(&path);
                it.send(Message::Document(DocumentMessage::OpenRecent(other.clone())));
            }
            _ => {
                it.app.project_path = Some(path.clone());
                it.send(Message::Document(DocumentMessage::NewSculpt));
                it.send(Message::Save(SaveMessage::ConfirmAnswered(ConfirmChoice::Save)));
            }
        }
        assert_eq!(digest(&it.app), work, "{road}: it did not wait");
        let left = it.goes_on();
        assert!(it.app.confirm.is_none(), "{road}: asked twice");
        assert_ne!(digest(&it.app), work, "{road}: it waits still");
        assert!(!it.app.unsaved && !path.exists() && !it.closed, "{road}");
        let its_file = (road == "an open").then_some(other);
        assert_eq!(it.app.project_path, its_file, "{road}");

        // The new document's own net, on a disk that does answer.
        it.change();
        it.app.write_autosave();
        assert!(wrote_a_net(&it.app), "{road}: {}", it.app.status);
        let new = digest(&it.app);
        if fails {
            block_the_rename(&path);
        }
        drop(held);
        it.tasks = left;
        it.run();
        let said = if fails { "could not replace " } else { "saved " };
        assert!(it.app.status.starts_with(said), "{road}: {}", it.app.status);
        if !fails {
            assert_eq!(in_file(&path), work, "{road}");
        }
        assert!(wrote_a_net(&it.app), "{road}: the save took the new document's net away");
        assert_eq!(it.app.project_path, its_file, "{road}: the save's file became the new one's");
        assert!(it.app.unsaved && digest(&it.app) == new, "{road}: the new document was touched");
    }
}

/// Every save under way is left, and each still written. What is saved after
/// them goes to a disk that answers without standing behind theirs.
#[test]
fn a_later_save_does_not_stand_behind_the_one_left() {
    let mut it = Running::new("go-on-and-save");
    let (path, second) = (it.path.clone(), it.folder.join("second.hani"));
    let work = digest(&it.app);
    let held = HeldBack::of(&it.app);
    it.save_to(&path);
    it.save_to(&second);
    let left = it.new_without_the_disk();
    it.change();
    let elsewhere = it.folder.join("elsewhere.hani");
    it.save_to(&elsewhere);
    it.run();
    assert!(elsewhere.is_file() && !it.app.unsaved, "{}", it.app.status);
    assert!(!path.exists() && !second.exists());
    drop(held);
    it.tasks = left;
    it.run();
    assert_eq!((in_file(&path), in_file(&second)), (work, work));
    assert_eq!(it.app.project_path, Some(elsewhere));
    assert!(!it.app.saves.any_left());
}

/// A save to the file that one left is still to land on comes after it, or
/// the older would land over the newer.
#[test]
fn a_save_to_the_same_file_comes_after_the_one_left() {
    let mut it = Running::new("go-on-same-file");
    let path = it.path.clone();
    let held = HeldBack::of(&it.app);
    it.save_to(&path);
    let left = it.new_without_the_disk();
    it.change();
    let newer = digest(&it.app);
    it.save_to(&path);
    let soon = Duration::from_millis(300);
    assert!(!it.app.autosave.writer.settle_within(soon), "it did not wait for the older one");
    drop(held);
    it.run();
    it.tasks = left;
    it.run();
    assert_eq!(in_file(&path), newer, "the older save landed over the newer");
}

/// A later save that failed does not silence the one before it: that one's file
/// is then the only one that has the work, and the document's.
#[test]
fn a_later_save_that_failed_does_not_silence_the_one_left() {
    let mut it = Running::new("go-on-later-failed");
    let (path, later) = (it.path.clone(), it.folder.join("later.hani"));
    let held = HeldBack::of(&it.app);
    it.save_to(&path);
    it.send(Message::Document(DocumentMessage::OpenRequested));
    // With it the chooser: not run.
    drop(it.goes_on());
    it.send(Message::Document(DocumentMessage::OpenChosen(None)));
    it.change();
    block_the_rename(&later);
    it.save_to(&later);
    it.run();
    assert!(it.app.status.starts_with("could not replace "), "{}", it.app.status);
    drop(held);
    it.app.saves.wait_for_those_left();
    it.send(Message::Save(SaveMessage::Answered));
    assert!(it.app.status.starts_with("saved "), "silenced: {}", it.app.status);
    assert_eq!(it.app.project_path, Some(path));
    assert!(it.app.unsaved, "the later work is in no file");
}

/// The window's closing ends what the thread is at, so it waits for a save
/// left to itself as for any, with the same offer. One that fails stops it,
/// once: nobody is to be held by a failure told of.
#[test]
fn a_close_waits_for_a_save_left_to_itself() {
    for fails in [false, true] {
        let mut it = Running::new("go-on-and-close");
        let path = it.path.clone();
        let held = HeldBack::of(&it.app);
        it.save_to(&path);
        let left = it.new_without_the_disk();
        let id = iced::window::Id::unique();
        it.send(Message::TitleBar(TitleBarMessage::CloseRequested(id)));
        it.run();
        assert!(!it.closed, "the file is not down");
        assert!(it.app.status.contains("sculpt.hani"), "{}", it.app.status);
        a_long_wait(&mut it);
        assert!(it.app.saves.not_written().contains("sculpt.hani"));
        if fails {
            block_the_rename(&path);
        }
        drop(held);
        it.tasks = left;
        it.run();
        assert_eq!(it.closed, !fails, "{}", it.app.status);
        assert!(!it.app.offers_to_go_on());
        if fails {
            assert!(it.app.status.starts_with("could not replace "), "{}", it.app.status);
            it.send(Message::TitleBar(TitleBarMessage::CloseRequested(id)));
            it.run();
            assert!(it.closed, "the failure held the next close too");
        }
    }
}

/// Gone on to *Open*, and the chooser dismissed: the document is here still,
/// and what it holds is in no file yet, so it is marked. Chosen, the file is
/// opened and nothing is asked again.
#[test]
fn a_chooser_dismissed_after_going_on_leaves_the_work_marked() {
    for chosen in [false, true] {
        let mut it = Running::new("go-on-chooser");
        let path = it.path.clone();
        let other = it.folder.join("other.hani");
        with_ball(6.0).save_project(&other);
        let held = HeldBack::of(&it.app);
        it.save_to(&path);
        it.send(Message::Document(DocumentMessage::OpenRequested));
        // The task is the chooser: not run.
        drop(it.goes_on());
        assert!(it.app.confirm.is_none(), "asked twice");
        it.send(Message::Document(DocumentMessage::OpenChosen(chosen.then(|| other.clone()))));
        assert!(it.app.confirm.is_none(), "asked twice");
        assert_eq!(it.app.unsaved, !chosen, "chosen {chosen}: {}", it.app.status);
        assert_eq!(it.app.project_path, chosen.then_some(other));
        // The document that is here still takes the file once it is down.
        drop(held);
        it.app.saves.wait_for_those_left();
        it.send(Message::Save(SaveMessage::Answered));
        assert!(path.is_file() && !it.app.saves.any_left(), "{}", it.app.status);
        assert_eq!(it.app.project_path == Some(path), !chosen);
    }
}

/// What the card has not asked about is asked about: an import takes the place
/// of every body, saved or not.
#[test]
fn an_import_of_several_bodies_place_is_still_asked_about() {
    let mut it = Running::new("go-on-import");
    let path = it.path.clone();
    it.send(Message::Outliner(OutlinerMessage::Duplicated));
    let held = HeldBack::of(&it.app);
    it.save_to(&path);
    it.send(Message::Document(DocumentMessage::ImportRequested));
    let left = it.goes_on();
    assert_eq!(it.app.confirm, Some(PendingAction::Import));
    drop(held);
    it.tasks = left;
    it.run();
    assert!(path.is_file() && it.app.unsaved, "{}", it.app.status);
}

/// The card's words where nothing closes.
#[test]
fn the_card_of_another_document_says_so() {
    if stands_down("the card of another document that waits") {
        return;
    }
    let mut it = Running::new("go-on-card");
    let path = it.path.clone();
    let held = HeldBack::of(&it.app);
    it.save_to(&path);
    it.send(Message::Document(DocumentMessage::NewSculpt));
    until_the_card(&mut it);
    let words = Screen::of(it.app.view()).words();
    let shows = |said: &str| words.iter().any(|(word, _)| word == said);
    let not_written = it.app.saves.not_written();
    assert!(not_written.contains("sculpt.hani"));
    assert!(
        shows(&format!("Not written yet: {not_written}. Going on now may lose that work.")),
        "{words:?}"
    );
    assert!(shows("Keep waiting") && shows("Go on without waiting"), "{words:?}");
    // Told to wait, *New* is not forgotten.
    it.send(Message::Save(SaveMessage::WaitAnswered(WaitChoice::Wait)));
    assert!(!it.app.offers_to_go_on());
    let work = digest(&it.app);
    drop(held);
    it.run();
    assert!(path.is_file() && digest(&it.app) != work, "{}", it.app.status);
}
