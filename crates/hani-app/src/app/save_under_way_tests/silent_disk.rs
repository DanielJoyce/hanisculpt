// SPDX-License-Identifier: AGPL-3.0-only

//! A disk that does not say where a file is (`files/place.rs`, issue 747), a
//! network folder that is gone say, and what is saved to and opened from a disk
//! that does. Here it says nothing before it is let go, so whatever comes
//! before that did not wait for it.

use super::closing::until_the_card;
use super::*;
use crate::app::pressing::{Screen, stands_down};
use crate::app::saving::WaitedFor;
use crate::files::Silent;

impl Running {
    /// A save to `sculpt.hani` on a disk that says nothing for as long as the
    /// first given back is kept, the words of it, and the file.
    fn saves_to_a_silent_disk(&mut self) -> (Silent, PathBuf) {
        let share = self.folder.join("share");
        std::fs::create_dir_all(&share).expect("a folder");
        let silent = Silent::at(&share);
        let there = share.join("sculpt.hani");
        self.save_to(&there);
        (silent, there)
    }

    /// A third stroke, beside the second.
    #[cfg(unix)]
    fn change_again(&mut self) {
        let before = digest(&self.app);
        press(&mut self.app, centre_of_viewport() - iced::Vector::new(24.0, 0.0));
        release(&mut self.app);
        assert_ne!(digest(&self.app), before, "the third stroke changed nothing");
    }

    /// An Open waits still, after as long as one of another file would have had
    /// to.
    fn is_held_longer_than_another_file(&mut self) {
        std::thread::sleep(Duration::from_millis(2500));
        self.send(Message::Save(SaveMessage::Answered));
        assert_eq!(self.app.saves.held().len(), 1, "it was opened: {}", self.app.status);
        assert!(self.app.saves.file_waited_for().is_some() && self.app.project_path.is_none());
    }

    /// The disk is back, and all there is to come of it has come.
    fn hears_of(&mut self, silent: Silent) {
        drop(silent);
        self.app.saves.wait_for_those_left();
        self.send(Message::Save(SaveMessage::Answered));
        self.run();
        assert!(!self.app.saves.any_left() && !self.app.saves.under_way());
    }
}

/// Gone on without a disk that is silent, the work is saved to one that
/// answers, by the name that every sculpt is offered as by any other.
#[test]
fn work_is_saved_elsewhere_by_the_name_it_has_on_a_silent_disk() {
    for name in ["sculpt.hani", "rescue.hani"] {
        let mut it = Running::new("silent-rescue");
        let (silent, there) = it.saves_to_a_silent_disk();
        it.send(Message::Document(DocumentMessage::OpenRequested));
        // With it the chooser: not run, which would put one on the screen.
        drop(it.goes_on());
        it.send(Message::Document(DocumentMessage::OpenChosen(None)));
        it.change();
        let (work, here) = (digest(&it.app), it.folder.join(name));
        it.save_to(&here);
        it.run();
        assert_eq!(it.app.project_path.as_ref(), Some(&here), "{name}: {}", it.app.status);
        assert!(in_file(&here) == work && !it.app.unsaved && !there.exists(), "{name}");
        it.hears_of(silent);
        assert!(there.is_file() && in_file(&here) == work, "{name}: {}", it.app.status);
        assert_eq!(it.app.project_path, Some(here), "{name}");
    }
}

/// A file that is there on a disk that answers opens, whatever its name: from
/// the recent list, in the place of what is saved and of what is not, and with
/// the save still waited for, which can be gone on without.
#[test]
fn a_file_of_the_name_it_has_on_a_silent_disk_opens() {
    for name in ["sculpt.hani", "other.hani"] {
        for road in ["left", "at the prompt", "under way"] {
            let mut it = Running::new("silent-open");
            let here = it.folder.join(name);
            with_ball(6.0).save_project(&here);
            let (silent, _) = it.saves_to_a_silent_disk();
            match road {
                "under way" => {
                    it.send(Message::Document(DocumentMessage::OpenRecent(here.clone())));
                    // The save's own word is not to come.
                    drop(it.tasks.pop_front());
                    it.run();
                    drop(it.goes_on());
                }
                _ => {
                    it.send(Message::Document(DocumentMessage::NewSculpt));
                    drop(it.goes_on());
                    if road == "at the prompt" {
                        it.change();
                        it.app.project_path = Some(it.folder.join("before.hani"));
                    }
                    it.send(Message::Document(DocumentMessage::OpenRecent(here.clone())));
                    it.run();
                    if road == "at the prompt" {
                        assert!(it.app.confirm.is_some(), "{name}: {}", it.app.status);
                        it.send(Message::Save(SaveMessage::ConfirmAnswered(ConfirmChoice::Save)));
                        it.run();
                    }
                }
            }
            let status = &it.app.status;
            assert_eq!(it.app.project_path.as_ref(), Some(&here), "{name}, {road}: {status}");
            assert_eq!(digest(&it.app), in_file(&here), "{name}, {road}");
            assert!(it.app.confirm.is_none() && it.app.saves.held().is_empty());
            it.hears_of(silent);
            assert_eq!(it.app.project_path, Some(here), "{name}, {road}");
        }
    }
}

/// A link on a disk that answers, to the very file that a save has still to
/// reach on one that does not: nothing says which file it is, and it is waited
/// for, whatever its name, longer than a file of that name would be.
#[cfg(unix)]
#[test]
fn a_link_to_a_file_on_a_silent_disk_is_waited_for() {
    for name in ["sculpt.hani", "other.hani"] {
        let mut it = Running::new("silent-link");
        let here = it.folder.join(name);
        let work = digest(&it.app);
        let (silent, there) = it.saves_to_a_silent_disk();
        std::os::unix::fs::symlink(&there, &here).expect("a link to it");
        it.send(Message::Document(DocumentMessage::NewSculpt));
        drop(it.goes_on());
        it.send(Message::Document(DocumentMessage::OpenRecent(here.clone())));
        it.is_held_longer_than_another_file();
        it.hears_of(silent);
        assert_eq!(it.app.project_path, Some(here), "{}", it.app.status);
        assert_eq!(digest(&it.app), work, "{name}: what was there before was opened");
    }
}

/// A file on a slow disk of its own is waited for as long as that disk takes
/// to say which file it is, and no longer for the save.
#[test]
fn an_open_waits_for_no_disk_but_its_own() {
    let mut it = Running::new("silent-slow");
    let slow = it.folder.join("slow");
    std::fs::create_dir_all(&slow).expect("a folder");
    let here = slow.join("other.hani");
    with_ball(6.0).save_project(&here);
    let (silent, _) = it.saves_to_a_silent_disk();
    it.send(Message::Document(DocumentMessage::NewSculpt));
    drop(it.goes_on());
    let wakes = Silent::at(&slow);
    it.send(Message::Document(DocumentMessage::OpenRecent(here.clone())));
    assert_eq!(it.app.saves.held().len(), 1, "{}", it.app.status);
    drop(wakes);
    it.run();
    assert_eq!(it.app.project_path, Some(here), "{}", it.app.status);
    assert!(it.app.saves.any_left(), "it waited for the save");
    it.hears_of(silent);
}

/// An Open waits for its own disk, with a save left on another: it is its own
/// that is said to be waited for, on the status line and on the card.
#[test]
fn an_open_says_that_it_is_its_own_disk_it_waits_for() {
    if stands_down("the card of an open that waits for its own disk") {
        return;
    }
    let mut it = Running::new("silent-own");
    let own = it.folder.join("own");
    std::fs::create_dir_all(&own).expect("a folder");
    let here = own.join("other.hani");
    with_ball(6.0).save_project(&here);
    let (silent, _) = it.saves_to_a_silent_disk();
    it.send(Message::Document(DocumentMessage::NewSculpt));
    drop(it.goes_on());
    let own = Silent::at(&own);
    it.send(Message::Document(DocumentMessage::OpenRecent(here.clone())));
    assert_eq!(it.app.saves.file_waited_for(), Some(WaitedFor::ItsDisk(&here)));
    let shown = crate::files::shown_path(&here);
    assert_eq!(it.app.status, format!("waiting for the disk of {shown} to answer"));
    until_the_card(&mut it);
    let words = Screen::of(it.app.view()).words();
    let card = format!("No answer yet from the disk of {shown}.");
    assert!(words.iter().any(|(word, _)| *word == card), "{words:?}");
    drop(own);
    it.run();
    assert_eq!(it.app.project_path, Some(here), "{}", it.app.status);
    assert!(it.app.saves.any_left(), "it waited for the save");
    it.hears_of(silent);
}

/// That disk says that it is the file a save has still to reach, by a link: from
/// then on it is the save that is waited for, and nothing else is said to be.
#[cfg(unix)]
#[test]
fn an_open_says_that_it_waits_for_the_save_once_its_disk_has_answered() {
    let mut it = Running::new("silent-then-the-save");
    let (own, there) = (it.folder.join("own"), it.path.clone());
    std::fs::create_dir_all(&own).expect("a folder");
    let here = own.join("other.hani");
    std::os::unix::fs::symlink(&there, &here).expect("a link to it");
    let work = digest(&it.app);
    let held = HeldBack::of(&it.app);
    it.save_to(&there);
    it.send(Message::Document(DocumentMessage::NewSculpt));
    drop(it.goes_on());
    let own = Silent::at(&own);
    it.send(Message::Document(DocumentMessage::OpenRecent(here.clone())));
    assert_eq!(it.app.saves.file_waited_for(), Some(WaitedFor::ItsDisk(&here)));
    drop(own);
    it.run();
    assert_eq!(it.app.saves.file_waited_for(), Some(WaitedFor::ASave(&there)));
    let shown = crate::files::shown_path(&there);
    assert_eq!(it.app.status, format!("waiting for {shown} to be saved"));
    drop(held);
    it.app.saves.wait_for_those_left();
    it.send(Message::Save(SaveMessage::Answered));
    it.run();
    assert_eq!(it.app.project_path, Some(here), "{}", it.app.status);
    assert_eq!(digest(&it.app), work, "what was there before was opened");
}

/// A share is mounted anew and answers whoever asks after that, and holds the
/// save that it held. The work saved to the same file since is what the file
/// has in the end, by whatever road it was saved: it does not wait for the older
/// one, not by the same path either, and the older one finds it there and gives
/// way, with nothing said, nothing left beside it and nothing of the document
/// touched.
#[cfg(unix)]
#[test]
fn a_save_that_wakes_late_does_not_land_over_a_later_one() {
    for road in ["share/sculpt.hani", "road/sculpt.hani", "other.hani"] {
        let mut it = Running::new("silent-anew");
        let (silent, there) = it.saves_to_a_silent_disk();
        std::os::unix::fs::symlink(it.folder.join("share"), it.folder.join("road"))
            .expect("a link");
        std::os::unix::fs::symlink(&there, it.folder.join("other.hani")).expect("a link");
        it.send(Message::Document(DocumentMessage::OpenRequested));
        // With it the chooser: not run.
        drop(it.goes_on());
        it.send(Message::Document(DocumentMessage::OpenChosen(None)));
        silent.is_mounted_anew();
        it.change();
        let (newer, mut second) = (digest(&it.app), it.folder.join(road));
        it.save_to(&second);
        let long = Duration::from_secs(20);
        assert!(it.app.autosave.writer.settle_within(long), "{road}: it waits for the older one");
        it.run();
        assert!(in_file(&there) == newer && !it.app.unsaved, "{road}: {}", it.app.status);
        // One more, of other work and to another file: what the second put down
        // is not forgotten for it.
        it.change_again();
        second = it.folder.join("a copy.hani");
        it.save_to(&second);
        it.run();
        // What comes of the older one stops no close, being no failure.
        it.send(Message::TitleBar(TitleBarMessage::CloseRequested(iced::window::Id::unique())));
        assert!(!it.closed, "{road}: nothing is late");
        it.hears_of(silent);
        assert_eq!(in_file(&there), newer, "{road}: the older landed over the newer");
        assert_eq!(it.app.project_path.as_ref(), Some(&second), "{road}");
        assert!(
            it.closed && !it.starred() && it.app.confirm.is_none(),
            "{road}: {}",
            it.app.status
        );
        assert!(!it.app.status.contains("could not"), "{road}: {}", it.app.status);
        // Of the close's own "waiting for" nothing is left, and in its place
        // nothing is said.
        assert_eq!(it.app.status, "", "{road}");
        assert!(crate::files::parts_in(&it.folder.join("share")).is_empty(), "{road}");
    }
}

/// The very file is opened on such a share: it waits for the save as it does
/// for a disk that says nothing to anybody.
#[test]
fn a_file_is_not_opened_before_the_save_held_by_a_disk_mounted_anew() {
    let mut it = Running::new("silent-anew-open");
    let share = it.folder.join("share");
    std::fs::create_dir_all(&share).expect("a folder");
    with_ball(6.0).save_project(&share.join("sculpt.hani"));
    let work = digest(&it.app);
    let (silent, there) = it.saves_to_a_silent_disk();
    it.send(Message::Document(DocumentMessage::NewSculpt));
    drop(it.goes_on());
    silent.is_mounted_anew();
    it.send(Message::Document(DocumentMessage::OpenRecent(there.clone())));
    it.is_held_longer_than_another_file();
    it.hears_of(silent);
    assert_eq!(it.app.project_path, Some(there), "{}", it.app.status);
    assert_eq!(digest(&it.app), work, "what was there before was opened");
}

/// A stroke is made while such an Open waits, and it asks about that in its
/// turn. The status line no longer says that it waits.
#[test]
fn nothing_is_said_to_wait_once_the_prompt_is_up() {
    let mut it = Running::new("silent-prompt");
    let here = it.folder.join("sculpt.hani");
    with_ball(6.0).save_project(&here);
    let (silent, _) = it.saves_to_a_silent_disk();
    it.send(Message::Document(DocumentMessage::NewSculpt));
    drop(it.goes_on());
    it.send(Message::Document(DocumentMessage::OpenRecent(here)));
    assert!(it.app.status.starts_with("waiting for "), "{}", it.app.status);
    it.change();
    it.run();
    assert!(it.app.confirm.is_some() && it.app.saves.held().is_empty(), "{}", it.app.status);
    assert!(!it.app.status.contains("waiting for "), "{}", it.app.status);
    it.hears_of(silent);
}

/// A change that has room for the bytes of a file and not for a copy does not
/// wait for a disk that was silent before the first of them was made.
#[test]
fn a_change_does_not_wait_for_a_disk_that_was_silent_from_the_first() {
    let mut it = Running::new("silent-change");
    let work = digest(&it.app);
    let (silent, there) = it.saves_to_a_silent_disk();
    let no_room = charged(&it.app) * 2 - 1;
    with_ceiling(&mut it.app, no_room);
    // Not for ever, so that this fails and does not hang.
    let (made, is_made) = std::sync::mpsc::channel();
    let gives_in = std::thread::spawn(move || {
        let made = is_made.recv_timeout(Duration::from_secs(20));
        drop(silent);
        made
    });
    it.change();
    let _ = made.send(());
    assert_eq!(gives_in.join().expect("the disk"), Ok(()), "the change waited for the disk");
    it.run();
    assert_eq!(in_file(&there), work, "{}", it.app.status);
}
