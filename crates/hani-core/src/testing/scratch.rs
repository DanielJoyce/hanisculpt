// SPDX-License-Identifier: AGPL-3.0-only

//! A folder of one test's own, removed when the test is done (issue 528).
//!
//! The one maker of a test's folder in every crate of the workspace: the
//! engine's tests through [`crate::testing`], the application's through
//! `app/test_support.rs`, which hands this on, and the engine's integration
//! tests by including this file (`tests/export_files.rs`), since under
//! `cargo test -p hani-core` they link the crate without its
//! `test-support` feature. It needs nothing but the standard library for
//! that reason.
//!
//! Before it, the tests made 13 folders that nothing removed, by hand, in
//! the temporary directory, named for the process: 2,234 of them filled the
//! temporary volume's quota on 2026-12-17. A scan in the application's
//! tests (`app/scratch_tests.rs`) refuses `temp_dir`, a string `"/tmp..` and a string `"TMPDIR"` anywhere
//! else, but for strings it allows by name.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// A folder made for one test, empty, and removed with all that is in it
/// when the value is dropped: when the test passes, and when it fails,
/// since a failed assertion unwinds through it.
///
/// Its name is `hani-<name>-<process>-<count>`, made with `create_dir` and
/// not `create_dir_all`, so a test never shares a folder with another
/// running beside it, never takes over one an earlier process left, and
/// what is removed is only ever a folder this value made.
#[derive(Debug, PartialEq, Eq)]
pub struct Scratch(PathBuf);

impl Scratch {
    /// A folder in the temporary directory.
    pub fn new(name: &str) -> Self {
        Self::under(&std::env::temp_dir(), name)
    }

    /// A folder in `parent`, which is there: for an instrument that is told
    /// to measure on another disk.
    pub fn under(parent: &Path, name: &str) -> Self {
        static MADE: AtomicU64 = AtomicU64::new(0);
        loop {
            let count = MADE.fetch_add(1, Ordering::Relaxed);
            let folder = parent.join(format!("hani-{name}-{}-{count}", std::process::id()));
            match std::fs::create_dir(&folder) {
                Ok(()) => return Self(folder),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(error) => panic!("could not make {}: {error}", folder.display()),
            }
        }
    }

    /// Whether `path` is of something in a folder of this process's in the
    /// temporary directory, by the folder's name and as the path is written:
    /// a link in one is, whatever it leads to, and a path that climbs out by
    /// `..` is not. The disk is not asked.
    pub fn holds(path: &Path) -> bool {
        let Ok(rest) = path.strip_prefix(std::env::temp_dir()) else { return false };
        let parts: Option<Vec<&str>> = rest
            .components()
            .map(|part| match part {
                std::path::Component::Normal(part) => part.to_str(),
                _ => None,
            })
            .collect();
        let own = format!("-{}-", std::process::id());
        parts.is_some_and(|parts| {
            parts.len() > 1 && parts[0].starts_with("hani-") && parts[0].contains(&own)
        })
    }

    /// Takes the folder away now, as a drop does: a folder in it that a test
    /// shut is opened up first, so that it is not left behind. For a folder
    /// that is never dropped (one kept in a `static` for a whole process).
    pub fn remove(&self) {
        open_up(&self.0);
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

impl std::ops::Deref for Scratch {
    type Target = Path;

    fn deref(&self) -> &Path {
        &self.0
    }
}

impl AsRef<Path> for Scratch {
    fn as_ref(&self) -> &Path {
        &self.0
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        self.remove();
    }
}

/// `path`, if it is a folder, and every folder under it opened to this user,
/// so that what is in them can be removed. A file keeps its mode, which does
/// not say whether it can be removed: one linked from outside the folder is
/// somebody else's too (issue 599). A link is not followed, for the same
/// reason.
fn open_up(path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let Ok(data) = std::fs::symlink_metadata(path) else { return };
        if !data.is_dir() {
            return;
        }
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700));
        for entry in std::fs::read_dir(path).into_iter().flatten().flatten() {
            open_up(&entry.path());
        }
    }
    #[cfg(not(unix))]
    let _ = path;
}
