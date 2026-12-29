// SPDX-License-Identifier: AGPL-3.0-only

//! A lock on a file that says which copy of the application has something:
//! the updater's, over the whole of an install (`update/apply.rs`), and a
//! crash net's, over its name for as long as a copy writes there
//! (`app/net.rs`).
//!
//! `std::fs::File::try_lock`: `flock(LOCK_EX | LOCK_NB)` on Unix and
//! `LockFileEx` with `LOCKFILE_FAIL_IMMEDIATELY` on Windows. The system lets
//! it go when the handle closes, including when the process dies, which is
//! the whole reason to prefer it to a file that is made with `O_EXCL`: that
//! shape needs a rule for a stale one and a look at process ids, and a copy
//! killed at the wrong moment leaves one behind that nothing ever takes away.
//!
//! **Never waited on.** Whoever cannot take it goes another way at once.
//!
//! **The file is made once and never deleted**, and is never the thing it is
//! a lock over, which is renamed into place. Unlinking a file another process
//! holds locked lets the next process make a fresh one and lock that instead,
//! so a sweep that tidied these away would take the exclusion with them while
//! appearing to work.

use std::fs::{File, OpenOptions, TryLockError};
use std::path::Path;

/// The lock, held until it is let go or dropped, or the process ends.
#[derive(Debug)]
pub struct Lock(File);

/// Why there is no lock.
#[derive(Debug)]
pub enum NotLocked {
    /// Another holds it: another copy, or another handle in this one.
    ByAnother,
    /// The file cannot be made or opened, or the folder takes no locks, as
    /// some network drives do not.
    TakesNone(std::io::Error),
}

impl Lock {
    /// Take the lock at `path`, or say why not, without waiting.
    pub fn take(path: &Path) -> Result<Self, NotLocked> {
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder).map_err(NotLocked::TakesNone)?;
        }
        // `.read(true).write(true)`: the std docs are explicit that on Windows
        // a handle opened only for append cannot be locked.
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(path)
            .map_err(NotLocked::TakesNone)?;
        match file.try_lock() {
            Ok(()) => Ok(Self(file)),
            Err(TryLockError::WouldBlock) => Err(NotLocked::ByAnother),
            Err(TryLockError::Error(why)) => Err(NotLocked::TakesNone(why)),
        }
    }

    /// Let it go, before another copy is started that is to take it.
    ///
    /// Not because the child inherits it (`std::fs::File` is opened
    /// close-on-exec, so it does not), but because the child races the
    /// parent's exit: it opens its own handle, and while the parent is still
    /// winding down that handle is refused. By `&self`, so that it is let go
    /// whoever else may still have a share of it.
    pub fn let_go(&self) {
        if let Err(why) = self.0.unlock() {
            log::warn!("a lock could not be let go: {why}");
        }
    }
}
