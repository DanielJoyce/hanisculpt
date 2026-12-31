// SPDX-License-Identifier: AGPL-3.0-only

//! The items whose files may not be what was taken in: another program can
//! change them (issue 460).
//!
//! Taken in hand, an item's file is hashed as it is read, and refused there. A
//! view reads all that comes into sight at once, 24 brushes with a picture each
//! at the worst, and hashing those held the window for 0.11 s. So what a view
//! reads is used as it is and hashed after, beside the window, one file at a
//! time. Until then the item is in doubt, and whoever takes it in hand reads it
//! again; found changed, it is refused, and the view after draws without it.
//!
//! The thread reads the file again, a piece at a time, so that what waits for
//! it is a path and not the bytes: large maps are read and drawn faster than
//! they are hashed, and 24 of 48 MiB had 528 MiB waiting. The file may be
//! another by then, so a reading is known by the file's [`Stamp`]: found right
//! but written since, the item is [`Doubt::Overtaken`], and a view reads it
//! again.
//!
//! A refusal stands until the item is read whole, is taken in again, or the
//! library is read again: no view reads a file that is gone over and over.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use crate::sha256::{self, Hash};

/// See the module documentation. One of a library's, and shared with what was
/// located in it, which is read with the library let go.
#[derive(Debug, Default)]
pub(super) struct Doubts {
    known: Mutex<Known>,
    /// The hashing has come to its end: what a test waits for.
    #[cfg(test)]
    at_rest: std::sync::Condvar,
}

#[derive(Debug, Default)]
struct Known {
    of: HashMap<Hash, Doubt>,
    waiting: Vec<(Hash, PathBuf)>,
    /// Whether a thread is at them.
    under_way: bool,
    /// How many times each was put right, after what was drawn of it may have
    /// been of a changed file.
    times_put_right: HashMap<Hash, u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Doubt {
    /// Used as it was read, of the file as this says it was.
    Unchecked(Stamp),
    /// The file is what was taken in, but was written after it was read: what
    /// was read is not known.
    Overtaken,
    Refused,
}

/// What tells a file from the same one written since, without reading it: as
/// near as the file system keeps the time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Stamp {
    length: u64,
    /// None where the platform does not say.
    written: Option<std::time::SystemTime>,
}

impl Stamp {
    pub(super) fn of(path: &Path) -> std::io::Result<Self> {
        let file = std::fs::metadata(path)?;
        Ok(Self { length: file.len(), written: file.modified().ok() })
    }
}

impl Known {
    /// What was drawn of it before may be of a changed file, and what is drawn
    /// of it from now on is not.
    fn put_right(&mut self, hash: Hash) {
        *self.times_put_right.entry(hash).or_default() += 1;
    }
}

impl Doubts {
    fn known(&self) -> MutexGuard<'_, Known> {
        self.known.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(super) fn is_refused(&self, hash: Hash) -> bool {
        self.known().of.get(&hash) == Some(&Doubt::Refused)
    }

    /// Whether what a view read of it is not to be used by the next.
    pub(super) fn is_to_be_read_again(&self, hash: Hash) -> bool {
        matches!(self.known().of.get(&hash), Some(Doubt::Overtaken | Doubt::Refused))
    }

    /// Whether it is in any doubt, one not hashed yet among them.
    pub(super) fn is_any(&self, hash: Hash) -> bool {
        self.known().of.contains_key(&hash)
    }

    /// How many times it was put right: what was drawn of it under another
    /// count may be of a changed file.
    pub(super) fn times_put_right(&self, hash: Hash) -> u64 {
        self.known().times_put_right.get(&hash).copied().unwrap_or(0)
    }

    pub(super) fn refuse(&self, hash: Hash) {
        self.known().of.insert(hash, Doubt::Refused);
    }

    /// Its file is what was taken in.
    pub(super) fn settle(&self, hash: Hash) {
        let mut known = self.known();
        if known.of.remove(&hash).is_some() {
            known.put_right(hash);
        }
    }

    /// The file at `path` was read for the item `hash`, was `stamp` before it
    /// was, and is to be hashed.
    pub(super) fn hash_beside(self: &Arc<Self>, hash: Hash, path: &Path, stamp: Stamp) {
        if self.is_to_begin(hash, path, stamp) {
            let doubts = Arc::clone(self);
            if !crate::app::long_work::start(move || doubts.hash_what_waits()) {
                // In doubt still, and hashed when it is taken in hand.
                let mut known = self.known();
                known.waiting.clear();
                known.under_way = false;
            }
        }
    }

    /// Note it, and say whether a thread is to be started for what waits.
    fn is_to_begin(&self, hash: Hash, path: &Path, stamp: Stamp) -> bool {
        let mut known = self.known();
        let before = known.of.insert(hash, Doubt::Unchecked(stamp));
        if matches!(before, Some(Doubt::Unchecked(before)) if before != stamp) {
            // What is found of this reading says nothing of the one before it.
            known.put_right(hash);
        }
        known.waiting.push((hash, path.to_path_buf()));
        !std::mem::replace(&mut known.under_way, true)
    }

    fn hash_what_waits(&self) {
        while let Some((hash, path, read)) = self.next() {
            // The stamp after the bytes: one written while they were read is
            // another.
            let now = sha256::of_file(&path).and_then(|now| Ok((now, Stamp::of(&path)?)));
            self.is_found(hash, read, now.ok());
        }
    }

    /// The file of `hash`, which was `read` when a view had it, has `now` this
    /// hash and this stamp, or cannot be read.
    fn is_found(&self, hash: Hash, read: Stamp, now: Option<(Hash, Stamp)>) {
        let mut known = self.known();
        // Unless it was settled meanwhile, or another file was read.
        if known.of.get(&hash) != Some(&Doubt::Unchecked(read)) {
            return;
        }
        match now {
            Some((now, stamp)) if now == hash && stamp == read => {
                known.of.remove(&hash);
            }
            Some((now, _)) if now == hash => {
                known.of.insert(hash, Doubt::Overtaken);
                known.put_right(hash);
            }
            _ => {
                known.of.insert(hash, Doubt::Refused);
            }
        }
    }

    /// The next that waits and is in doubt still.
    fn next(&self) -> Option<(Hash, PathBuf, Stamp)> {
        let mut known = self.known();
        while let Some((hash, path)) = known.waiting.pop() {
            if let Some(&Doubt::Unchecked(read)) = known.of.get(&hash) {
                return Some((hash, path, read));
            }
        }
        known.under_way = false;
        #[cfg(test)]
        self.at_rest.notify_all();
        None
    }

    /// As if a thread were at them, and never came to them.
    #[cfg(test)]
    pub(super) fn hash_nothing(&self) {
        self.known().under_way = true;
    }

    /// Hash what waits here and now, and nothing after it.
    #[cfg(test)]
    pub(super) fn hash_now(&self) {
        self.hash_what_waits();
        self.hash_nothing();
    }

    /// Wait until all that was read is hashed.
    #[cfg(test)]
    pub(super) fn wait(&self) {
        let known = self.known();
        drop(self.at_rest.wait_while(known, |known| known.under_way).expect("no panic"));
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, UNIX_EPOCH};

    use hani_core::testing::Scratch;

    use super::*;

    /// What is found of a file is said of what was read of it and of nothing
    /// else: not of an item settled meanwhile, nor of a reading before the file
    /// was written again. One thread does them all.
    #[test]
    fn a_doubt_is_settled_by_the_file_that_was_read() {
        let scratch = Scratch::new("doubts");
        let (path, other) = (scratch.join("one"), scratch.join("another"));
        let write = |path: &Path, bytes: &[u8; 5], at: u64| {
            std::fs::write(path, bytes).unwrap();
            let file = std::fs::File::options().write(true).open(path).unwrap();
            file.set_modified(UNIX_EPOCH + Duration::from_secs(at)).unwrap();
        };
        let doubts = Doubts::default();
        let (hash, gone) = (Hash::of(b"right"), Hash::of(b"other"));
        let read = |hash, path: &Path| doubts.is_to_begin(hash, path, Stamp::of(path).unwrap());
        let state = || doubts.known().of.get(&hash).copied();

        write(&path, b"right", 1);
        write(&other, b"other", 1);
        assert!(read(hash, &path));
        assert!(!read(gone, &other), "a second thread is begun");
        assert!(doubts.is_any(hash) && !doubts.is_to_be_read_again(hash));
        std::fs::remove_file(&other).unwrap();
        doubts.hash_what_waits();
        assert_eq!((state(), doubts.times_put_right(hash)), (None, 0), "it was right");
        assert!(doubts.is_refused(gone), "a file that is gone");

        write(&path, b"wrong", 2);
        assert!(read(hash, &path), "none is begun after the first");
        doubts.settle(hash);
        doubts.hash_what_waits();
        assert_eq!((state(), doubts.times_put_right(hash)), (None, 1), "settled before");

        read(hash, &path);
        write(&path, b"right", 3);
        doubts.hash_what_waits();
        assert_eq!((state(), doubts.times_put_right(hash)), (Some(Doubt::Overtaken), 2));
        assert!(doubts.is_to_be_read_again(hash) && !doubts.is_refused(hash));

        read(hash, &path);
        assert_eq!(doubts.times_put_right(hash), 2, "counted twice");
        write(&path, b"wrong", 4);
        read(hash, &path);
        write(&path, b"right", 5);
        read(hash, &path);
        doubts.hash_what_waits();
        assert_eq!((state(), doubts.times_put_right(hash)), (None, 4), "read again by a view");

        write(&path, b"wrong", 6);
        read(hash, &path);
        doubts.hash_what_waits();
        assert_eq!(state(), Some(Doubt::Refused));

        read(hash, &path);
        let (_, _, stamp) = doubts.next().expect("it waits");
        doubts.settle(hash);
        doubts.is_found(hash, stamp, Some((gone, stamp)));
        assert_eq!(state(), None, "settled while it was hashed");
    }
}
