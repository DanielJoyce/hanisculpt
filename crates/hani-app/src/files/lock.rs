// SPDX-License-Identifier: AGPL-3.0-only

//! A lock on a file that says which copy of the application has something:
//! the updater's, over the whole of an install (`update/apply.rs`), and a
//! crash net's, over its name for as long as a copy writes there
//! (`app/net.rs`). And, for the tests, which of their processes makes the
//! starting ball's meshes that the rest read (`app/starting_ball.rs`).
//!
//! `std::fs::File::try_lock`: `flock(LOCK_EX | LOCK_NB)` on Unix and
//! `LockFileEx` with `LOCKFILE_FAIL_IMMEDIATELY` on Windows; `lock` and
//! `lock_shared` are the same without the `NB`, and wait. The system lets
//! it go when the handle closes, including when the process dies, which is
//! the whole reason to prefer it to a file that is made with `O_EXCL`: that
//! shape needs a rule for a stale one and a look at process ids, and a copy
//! killed at the wrong moment leaves one behind that nothing ever takes away.
//!
//! **The application never waits on one.** Whoever cannot take it goes
//! another way at once ([`Lock::take`]). The tests' processes do wait
//! ([`Lock::wait`], [`Lock::wait_shared`]): what another is making for them
//! is a few hundredths of a second off, and the other way is to make it
//! again beside it.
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
        let file = opened(path).map_err(NotLocked::TakesNone)?;
        match file.try_lock() {
            Ok(()) => Ok(Self(file)),
            Err(TryLockError::WouldBlock) => Err(NotLocked::ByAnother),
            Err(TryLockError::Error(why)) => Err(NotLocked::TakesNone(why)),
        }
    }

    /// Take the lock at `path`, waiting while another holds it, shared or
    /// not; or say why it cannot be had. For the tests (module head).
    #[cfg(test)]
    pub fn wait(path: &Path) -> std::io::Result<Self> {
        let file = opened(path)?;
        file.lock()?;
        Ok(Self(file))
    }

    /// Take a share of the lock at `path`, which any number may hold at once,
    /// waiting while another holds it whole; or say why it cannot be had.
    #[cfg(test)]
    pub fn wait_shared(path: &Path) -> std::io::Result<Self> {
        let file = opened(path)?;
        file.lock_shared()?;
        Ok(Self(file))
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

/// The file at `path`, made with its folder if it is not there, opened so
/// that it can be locked.
fn opened(path: &Path) -> std::io::Result<File> {
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)?;
    }
    // `.read(true).write(true)`: the std docs are explicit that on Windows
    // a handle opened only for append cannot be locked.
    OpenOptions::new().read(true).write(true).create(true).truncate(false).open(path)
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;
    use std::time::Duration;

    use hani_core::testing::NOTHING_WILL_COME;

    use super::*;

    /// How long a waiter is given to show that it waits. Not a proof, for a
    /// waiter may yet be slow; the other half of each test, that it does take
    /// the lock once it is let go, is the one that cannot pass by chance.
    const A_WHILE: Duration = Duration::from_millis(200);

    /// A lock of its own for each test, which under `cargo test` share a
    /// process and its folder.
    fn path(test: &str) -> std::path::PathBuf {
        crate::paths::test_root().join("locks").join(test).with_extension("lock")
    }

    /// Whoever waits for the whole lock takes it once its holder lets go,
    /// and not before.
    #[test]
    fn a_wait_for_the_lock_ends_when_its_holder_lets_go() {
        let path = path("whole");
        let held = Lock::wait(&path).expect("the first takes it");
        let (taken, waited) = mpsc::channel();
        let waiter = path.clone();
        std::thread::spawn(move || {
            let lock = Lock::wait(&waiter).expect("the second takes it");
            taken.send(()).expect("the test is waiting");
            drop(lock);
        });
        assert!(waited.recv_timeout(A_WHILE).is_err(), "it was taken while held");
        drop(held);
        waited.recv_timeout(NOTHING_WILL_COME).expect("it was never taken");
    }

    /// Shares are held together, and the whole lock is not had while one is.
    #[test]
    fn shares_are_held_together_and_hold_the_whole_off() {
        let path = path("shares");
        let one = Lock::wait_shared(&path).expect("a first share");
        let (taken, waited) = mpsc::channel();
        let other = path.clone();
        let second = std::thread::spawn(move || {
            let share = Lock::wait_shared(&other).expect("a second share");
            taken.send(()).expect("the test is waiting");
            drop(share);
        });
        waited.recv_timeout(NOTHING_WILL_COME).expect("a second share waited for the first");
        assert!(
            matches!(Lock::take(&path), Err(NotLocked::ByAnother)),
            "taken whole beside a share"
        );
        drop(one);
        second.join().expect("the second share is let go");
        Lock::take(&path).expect("not taken whole once the shares are let go");
    }

    /// A share waits while another holds the lock whole.
    #[test]
    fn a_share_waits_for_the_whole_lock() {
        let path = path("share");
        let held = Lock::take(&path).expect("the first takes it");
        let (taken, waited) = mpsc::channel();
        let waiter = path.clone();
        std::thread::spawn(move || {
            let share = Lock::wait_shared(&waiter).expect("a share");
            taken.send(()).expect("the test is waiting");
            drop(share);
        });
        assert!(waited.recv_timeout(A_WHILE).is_err(), "a share was had beside the whole");
        drop(held);
        waited.recv_timeout(NOTHING_WILL_COME).expect("the share was never had");
    }
}
