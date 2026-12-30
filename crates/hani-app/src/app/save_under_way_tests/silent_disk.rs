// SPDX-License-Identifier: AGPL-3.0-only

//! A disk that does not say where a file is (`files/place.rs`, issue 747), a
//! network folder that is gone say, and what is saved to and opened from a disk
//! that does. Here it says nothing before it is let go, so whatever comes
//! before that did not wait for it.

use super::*;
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

    /// The disk is back, and all there is to come of it has come.
    fn hears_of(&mut self, silent: Silent) {
        drop(silent);
        self.app.saves.wait_for_those_left();
        self.send(Message::SaveAnswered);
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
        it.send(Message::OpenRequested);
        // With it the chooser: not run, which would put one on the screen.
        drop(it.goes_on());
        it.send(Message::OpenChosen(None));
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
                    it.send(Message::OpenRecent(here.clone()));
                    // The save's own word is not to come.
                    drop(it.tasks.pop_front());
                    it.run();
                    drop(it.goes_on());
                }
                _ => {
                    it.send(Message::NewSculpt);
                    drop(it.goes_on());
                    if road == "at the prompt" {
                        it.change();
                        it.app.project_path = Some(it.folder.join("before.hani"));
                    }
                    it.send(Message::OpenRecent(here.clone()));
                    it.run();
                    if road == "at the prompt" {
                        assert!(it.app.confirm.is_some(), "{name}: {}", it.app.status);
                        it.send(Message::ConfirmAnswered(ConfirmChoice::Save));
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
/// for, longer than a file of that name would be.
#[cfg(unix)]
#[test]
fn a_link_to_a_file_on_a_silent_disk_is_waited_for() {
    let mut it = Running::new("silent-link");
    let here = it.folder.join("sculpt.hani");
    let work = digest(&it.app);
    let (silent, there) = it.saves_to_a_silent_disk();
    std::os::unix::fs::symlink(&there, &here).expect("a link to it");
    it.send(Message::NewSculpt);
    drop(it.goes_on());
    it.send(Message::OpenRecent(here.clone()));
    // As long as another file would have had to wait.
    std::thread::sleep(Duration::from_millis(2500));
    it.send(Message::SaveAnswered);
    assert_eq!(it.app.saves.held().len(), 1, "it was opened: {}", it.app.status);
    assert!(it.app.saves.file_waited_for().is_some() && it.app.project_path.is_none());
    it.hears_of(silent);
    assert_eq!(it.app.project_path, Some(here), "{}", it.app.status);
    assert_eq!(digest(&it.app), work, "what was there before was opened");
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
