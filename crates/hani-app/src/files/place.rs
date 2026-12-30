// SPDX-License-Identifier: AGPL-3.0-only

//! Which file on the disk a path is, for whoever must know whether two paths
//! are the same one: a save that is not to land over a later one, a file
//! opened that a save has still to reach (`app/saving.rs`, issue 747), and the
//! files of one export, which are not to be written over each other
//! (`app/exporting.rs`, issue 515).
//!
//! `/home` and `/var/home` are one folder on some systems, and a person's own
//! links make others. So a path is taken to its folder's one true name
//! ([`Place::find`]): the links at the path itself followed, as
//! [`super::Replacement`] follows them, and then its folder canonical. The
//! file itself need not be there.
//!
//! Finding that out asks the disk, and a disk that does not answer holds
//! whoever asks. So a place is found once, by a thread that may be held, and
//! until it is, or where it cannot be, two paths may be the same file if their
//! names are ([`Place::may_be`]). The answer is for waiting on, which is the
//! safe side to be wrong on.
//!
//! It is not for waiting on without end, though: nearly every sculpt is called
//! `sculpt.hani` at first. A file whose own folder answers is not on the disk
//! that does not. So a file that was asked for before another of its name was
//! answered for, and is not itself for [`GRACE`] after that, is another file
//! ([`Place::tell_from`]); the time is for a disk that wakes and answers for
//! both. Which was first matters: a disk that answered and then stopped may
//! have both. Where neither is answered for, nothing is known but the names: a
//! link in a folder that answers, to a file on a disk that does not, still
//! waits. And one spelling is one file, whatever the disk says: a share mounted
//! anew answers whoever asks after that, and goes on holding whoever asked it
//! before.
//!
//! That is for a file to be read ([`Place::waits_for`]), which must not be what
//! was there before the save. A save waits only for one that is known to go to
//! its file ([`Place::is`]), once the other's disk has had its time: which of
//! the two the file has in the end is not kept by who waits for whom, but at
//! the rename (`files/replacing.rs`, `Turn`).

use std::ffi::OsStr;
use std::io::{Error, ErrorKind};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use web_time::Instant;

/// How long the disk has to answer for one file once it has for another of its
/// name, before the two are taken for files on two disks.
const GRACE: Duration = Duration::from_secs(2);

/// A path as it was asked for, and once it is found the file it is.
#[derive(Debug)]
pub struct Place {
    asked: PathBuf,
    disk: Mutex<Disk>,
    answered: Condvar,
}

/// What came of asking the disk.
#[derive(Debug, Default, Clone)]
struct Disk {
    /// Since when somebody asks it.
    since: Option<Instant>,
    answer: Option<Answer>,
}

#[derive(Debug, Clone)]
struct Answer {
    /// The folder's own name and the file's in it, or nothing where the disk
    /// would not say.
    file: Option<PathBuf>,
    /// Whether that is a disk that answers: that there is no such folder is an
    /// answer, and a fault of the disk's or the network's is not.
    heard: bool,
    came: Instant,
}

impl Disk {
    /// Whether this one was answered for [`GRACE`] ago, and `other`, asked for
    /// before that, is not yet.
    fn outlasted(&self, other: &Self) -> bool {
        let (Some(answer), Some(since), None) = (&self.answer, other.since, &other.answer) else {
            return false;
        };
        answer.heard && since <= answer.came && answer.came.elapsed() >= GRACE
    }

    fn file(self) -> Option<PathBuf> {
        self.answer?.file
    }
}

impl Place {
    pub fn of(path: &Path) -> Arc<Self> {
        let (disk, answered) = Default::default();
        Arc::new(Self { asked: path.to_path_buf(), disk, answered })
    }

    /// The path as it was asked for.
    pub fn asked(&self) -> &Path {
        &self.asked
    }

    /// Find the file, for as long as the disk takes.
    pub fn find(&self) {
        let mut disk = self.disk();
        if disk.since.is_none() {
            disk.since = Some(Instant::now());
            drop(disk);
            return self.ask();
        }
        let waits = self.answered.wait_while(disk, |disk| disk.answer.is_none());
        drop(waits.unwrap_or_else(PoisonError::into_inner));
    }

    /// Have the file found, and wait for that no longer than `most`: for the
    /// thread that draws. It is still found if the disk answers later.
    pub fn find_within(self: &Arc<Self>, most: Duration) {
        let mut disk = self.disk();
        if disk.since.is_none() {
            let place = Arc::clone(self);
            let asks = std::thread::Builder::new().name("place".to_string());
            if let Err(error) = asks.spawn(move || place.ask()) {
                log::warn!("could not start a thread to find a file: {error}");
                return;
            }
            disk.since = Some(Instant::now());
        }
        // Out of time is no error: the names decide.
        let waits = self.answered.wait_timeout_while(disk, most, |disk| disk.answer.is_none());
        drop(waits.unwrap_or_else(PoisonError::into_inner));
    }

    fn disk(&self) -> MutexGuard<'_, Disk> {
        self.disk.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn ask(&self) {
        let file = whole(&self.asked);
        let missing = |error: &Error| error.kind() == ErrorKind::NotFound;
        let heard = file.as_ref().err().is_none_or(missing);
        let answer = Answer { file: file.ok(), heard, came: Instant::now() };
        self.disk().answer = Some(answer);
        self.answered.notify_all();
    }

    /// Find the file, for as long as its disk takes, and give the disks of
    /// `others` no more than [`GRACE`] after that to say whether they are it.
    /// What [`Self::may_be`] then says of each it goes on saying, until a disk
    /// that was silent answers.
    pub fn tell_from(&self, others: &[Arc<Self>]) {
        others.iter().for_each(|other| other.find_within(Duration::ZERO));
        self.find();
        let came = self.disk().answer.as_ref().map(|answer| answer.came);
        let silent = others.iter().map(|other| other.disk().clone());
        let silent = silent.filter(|other| other.answer.is_none());
        if silent.filter_map(|other| other.since).max() > came {
            // An answer from before one of them was asked for tells nothing.
            self.ask();
        }
        let gone_by = || self.disk().answer.as_ref().map_or(GRACE, |answer| answer.came.elapsed());
        for other in others {
            if self.may_be(other) {
                other.find_within(GRACE.saturating_sub(gone_by()));
            }
        }
    }

    /// Whether the two may be one file. They are where both are found and are
    /// the same. Where either is not found they may be, if they have a name in
    /// common, but not once the disk of the one has answered and that of the
    /// other has been silent for [`GRACE`] after it, unless they were asked for
    /// by one spelling. Case does not count: on macOS and Windows it makes no
    /// other file.
    pub fn may_be(&self, other: &Self) -> bool {
        // One after the other, and never both held: the window's thread asks
        // this of the two while another asks it the other way about.
        let here = self.disk().clone();
        let there = other.disk().clone();
        if self.asked != other.asked && (here.outlasted(&there) || there.outlasted(&here)) {
            return false;
        }
        let (here, there) = (here.file(), there.file());
        if let (Some(here), Some(there)) = (&here, &there) {
            return one_file(here, there);
        }
        let names = |place: &Self, found: Option<PathBuf>| {
            [Some(place.asked.clone()), found].map(|path| path?.file_name().map(OsStr::to_owned))
        };
        let there = names(other, there);
        names(self, here)
            .iter()
            .any(|name| there.iter().any(|other| one_name(name.as_deref(), other.as_deref())))
    }

    /// Whether the disk has said of both where they are, and it is one file.
    pub fn is(&self, other: &Self) -> bool {
        // As in [`Self::may_be`], the one lock after the other.
        let here = self.disk().clone().file();
        let there = other.disk().clone().file();
        here.zip(there).is_some_and(|(here, there)| one_file(&here, &there))
    }

    /// Whether the disk has answered, if only that it will not say.
    pub fn is_answered(&self) -> bool {
        self.disk().answer.is_some()
    }

    /// Whether this file, which is to be read, is to wait for one that is still
    /// to be written at `other`: it may be that one, or its own disk has not
    /// said which file it is, by which it cannot be read yet either.
    pub fn waits_for(&self, other: &Self) -> bool {
        !self.is_answered() || self.may_be(other)
    }
}

/// Whether two files that were found are one. Case does not count, as in
/// [`Place::may_be`].
fn one_file(here: &Path, there: &Path) -> bool {
    here.parent() == there.parent() && one_name(here.file_name(), there.file_name())
}

/// Whether what is written to the one and to the other is written to one file,
/// by whatever links and however either is spelt. No, where a disk does not say.
pub(super) fn go_to_one_file(here: &Path, there: &Path) -> bool {
    whole(here).is_ok_and(|here| whole(there).is_ok_and(|there| one_file(&here, &there)))
}

fn one_name(a: Option<&OsStr>, b: Option<&OsStr>) -> bool {
    let plain = |name: &OsStr| name.to_string_lossy().to_lowercase();
    a.zip(b).is_some_and(|(a, b)| plain(a) == plain(b))
}

/// `path` with its own links followed, in the canonical name of its folder.
#[cfg(not(target_arch = "wasm32"))]
fn whole(path: &Path) -> Result<PathBuf, Error> {
    let file = super::replacing::followed(path)?;
    #[cfg(test)]
    silent::ask(&[path, &file]);
    let (Some(folder), Some(name)) = (file.parent(), file.file_name()) else {
        return Err(ErrorKind::InvalidInput.into());
    };
    let here = folder.as_os_str().is_empty();
    Ok(if here { Path::new(".") } else { folder }.canonicalize()?.join(name))
}

/// A browser has files by name alone.
#[cfg(target_arch = "wasm32")]
fn whole(path: &Path) -> Result<PathBuf, Error> {
    Ok(path.to_path_buf())
}

/// Disks that say nothing of where a file is, for as long as a test wants.
#[cfg(test)]
pub mod silent {
    use std::path::{Path, PathBuf};
    use std::sync::{Condvar, Mutex, PoisonError};
    use std::thread::ThreadId;

    struct Disk {
        folder: PathBuf,
        /// Whom it holds.
        asked_by: Vec<ThreadId>,
        /// Whether it answers whoever asks from now on.
        anew: bool,
    }

    static DISKS: Mutex<Vec<Disk>> = Mutex::new(Vec::new());
    /// For who is held, and for who waits until somebody is.
    static CHANGED: Condvar = Condvar::new();

    /// What is in this folder is on a disk that does not answer, until this is
    /// dropped.
    pub struct Silent(PathBuf);

    impl Silent {
        pub fn at(folder: &Path) -> Self {
            let disk = Disk { folder: folder.to_path_buf(), asked_by: Vec::new(), anew: false };
            DISKS.lock().unwrap_or_else(PoisonError::into_inner).push(disk);
            Self(folder.to_path_buf())
        }

        /// It is mounted anew, once it holds somebody: whoever asks from now on
        /// is answered, and whom it holds it goes on holding.
        pub fn is_mounted_anew(&self) {
            let holds = |disks: &mut Vec<Disk>| {
                !disks.iter().any(|disk| disk.folder == self.0 && !disk.asked_by.is_empty())
            };
            let disks = DISKS.lock().unwrap_or_else(PoisonError::into_inner);
            let mut disks =
                CHANGED.wait_while(disks, holds).unwrap_or_else(PoisonError::into_inner);
            for disk in disks.iter_mut().filter(|disk| disk.folder == self.0) {
                disk.anew = true;
            }
        }
    }

    impl Drop for Silent {
        fn drop(&mut self) {
            let mut disks = DISKS.lock().unwrap_or_else(PoisonError::into_inner);
            disks.retain(|disk| disk.folder != self.0);
            CHANGED.notify_all();
        }
    }

    /// Ask the disks of `paths`, and be held by one that does not answer.
    pub(super) fn ask(paths: &[&Path]) {
        let me = std::thread::current().id();
        let mut disks = DISKS.lock().unwrap_or_else(PoisonError::into_inner);
        for disk in disks.iter_mut().filter(|disk| !disk.anew) {
            if paths.iter().any(|path| path.starts_with(&disk.folder)) {
                disk.asked_by.push(me);
                CHANGED.notify_all();
            }
        }
        let held = |disks: &mut Vec<Disk>| disks.iter().any(|disk| disk.asked_by.contains(&me));
        drop(CHANGED.wait_while(disks, held).unwrap_or_else(PoisonError::into_inner));
    }
}

#[cfg(test)]
mod tests {
    use super::silent::Silent;
    use super::*;
    use hani_core::testing::Scratch;

    fn found(path: &Path) -> Arc<Place> {
        let place = Place::of(path);
        place.find();
        place
    }

    /// Found, a file is the same by any spelling and by any link, and another
    /// of its name elsewhere is not it. None of them need be there.
    #[cfg(unix)]
    #[test]
    fn a_file_is_the_same_by_every_road_to_it() {
        use std::os::unix::fs::symlink;
        let folder = Scratch::new("place-roads");
        let (real, elsewhere) = (folder.join("real"), folder.join("elsewhere"));
        std::fs::create_dir_all(&real).unwrap();
        std::fs::create_dir_all(&elsewhere).unwrap();
        symlink(&real, folder.join("link")).unwrap();
        symlink(real.join("s.hani"), elsewhere.join("other-name.hani")).unwrap();
        let file = found(&real.join("s.hani"));
        for same in ["link/s.hani", "elsewhere/../real/s.hani", "elsewhere/other-name.hani"] {
            assert!(file.may_be(&found(&folder.join(same))), "{same}");
            assert!(found(&folder.join(same)).may_be(&file), "{same}");
        }
        for other in ["elsewhere/s.hani", "real/t.hani"] {
            assert!(!file.may_be(&found(&folder.join(other))), "{other}");
        }
    }

    /// Not found, for a disk that has not answered or a folder that is not
    /// there, a file may be any of its name, and is none of another.
    #[test]
    fn a_file_not_found_may_be_any_of_its_name() {
        let folder = Scratch::new("place-not-found");
        let file = found(&folder.join("s.hani"));
        for unfound in [Place::of(Path::new("/there/S.hani")), found(&folder.join("no/s.hani"))] {
            assert!(file.may_be(&unfound) && unfound.may_be(&file), "{unfound:?}");
            assert!(!found(&folder.join("t.hani")).may_be(&unfound), "{unfound:?}");
        }
        // To be read it waits for any until its own disk has answered.
        let (other, link) = (found(&folder.join("t.hani")), Place::of(&folder.join("link.hani")));
        assert!(link.waits_for(&other) && !link.may_be(&other));
        link.find();
        assert!(!link.waits_for(&other) && !other.waits_for(&link));
    }

    /// The window asks of two what a save's thread asks of them the other way
    /// about, at one moment, and neither is held by the other.
    #[test]
    fn two_that_are_told_apart_from_both_sides_hold_nobody() {
        let (one, other) = (Place::of(Path::new("one.hani")), Place::of(Path::new("other.hani")));
        let (done, both) = std::sync::mpsc::channel();
        for (here, there) in [(one.clone(), other.clone()), (other, one)] {
            let done = done.clone();
            std::thread::spawn(move || {
                let same = (0..200_000).any(|_| here.may_be(&there));
                done.send(same).unwrap();
            });
        }
        for _ in 0..2 {
            assert_eq!(
                both.recv_timeout(Duration::from_secs(60)),
                Ok(false),
                "they hold each other"
            );
        }
    }

    /// A disk mounted anew answers a later asker and leaves the earlier one
    /// held. One spelling is one file all the same, and is waited for. By
    /// another it is taken for another disk's, which the older save finds out
    /// (`files/replacing.rs`).
    #[cfg(unix)]
    #[test]
    fn one_spelling_is_one_file_on_a_disk_mounted_anew() {
        let folder = Scratch::new("place-anew");
        let share = folder.join("share");
        std::fs::create_dir_all(&share).unwrap();
        std::os::unix::fs::symlink(&share, folder.join("road")).unwrap();
        let silent = Silent::at(&share);
        let before = Place::of(&share.join("s.hani"));
        before.find_within(Duration::ZERO);
        silent.is_mounted_anew();
        for (path, one) in [("share/s.hani", true), ("road/s.hani", false)] {
            let after = Place::of(&folder.join(path));
            after.tell_from(std::slice::from_ref(&before));
            assert!(before.disk().answer.is_none(), "{path}");
            assert_eq!((after.may_be(&before), before.may_be(&after)), (one, one), "{path}");
            // A save does not wait for what nobody knows.
            assert!(!after.is(&before) && !before.is(&after), "{path}");
        }
        drop(silent);
        before.find();
        let after = found(&folder.join("road/s.hani"));
        assert!(after.may_be(&before) && after.is(&before));
    }

    /// A file that the disk answered for is not the one of its name on a disk
    /// that was silent then and still is, and nobody waits for that disk to
    /// know it. Where neither is answered for they may be one, and once the
    /// disk answers, that decides.
    #[cfg(unix)]
    #[test]
    fn a_file_that_answers_is_not_on_the_disk_that_does_not() {
        let folder = Scratch::new("place-silent");
        let share = folder.join("share");
        std::fs::create_dir_all(&share).unwrap();
        std::os::unix::fs::symlink(share.join("s.hani"), folder.join("link.hani")).unwrap();
        let silent = Silent::at(&share);
        let there = Place::of(&share.join("s.hani"));
        let here = Place::of(&folder.join("s.hani"));
        // A folder that is not there is answered for too.
        let nowhere = Place::of(&folder.join("missing/s.hani"));
        for answered in [&here, &nowhere] {
            answered.tell_from(std::slice::from_ref(&there));
            assert!(!answered.may_be(&there) && !there.may_be(answered), "{answered:?}");
        }
        let link = Place::of(&folder.join("link.hani"));
        link.find_within(Duration::from_millis(100));
        assert!(link.disk().answer.is_none(), "it was followed past the silent disk");
        assert!(Place::of(&folder.join("link.hani")).may_be(&link), "neither is answered for");
        drop(silent);
        [&there, &link].iter().for_each(|place| place.find());
        assert!(link.may_be(&there) && !here.may_be(&there));
    }

    /// A disk that answered for a file and then stopped may have the other of
    /// its name too: that one was not asked for while the first was answered.
    #[test]
    fn a_disk_that_stops_after_it_answered_may_have_both() {
        let folder = Scratch::new("place-stops");
        let stops = folder.join("stops");
        std::fs::create_dir_all(stops.join("deeper")).unwrap();
        let elsewhere = found(&folder.join("s.hani"));
        let before = found(&stops.join("s.hani"));
        let _silent = Silent::at(&stops);
        // By another spelling, or that alone would make them one.
        let after = Place::of(&folder.join("stops/deeper/../s.hani"));
        after.find_within(GRACE + Duration::from_millis(100));
        assert!(before.may_be(&after) && after.may_be(&before));
        // On another disk, it says so when it is asked again.
        assert!(elsewhere.may_be(&after));
        elsewhere.tell_from(std::slice::from_ref(&after));
        assert!(!elsewhere.may_be(&after));
    }
}
