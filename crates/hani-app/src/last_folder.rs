// SPDX-License-Identifier: AGPL-3.0-only

//! The folder a file was last opened from or saved to, which the next file
//! dialog starts in: every dialog (`files.rs`), whatever it asks for, and at
//! the next start as well (issue 454).
//!
//! A dialog is answered away from the thread that draws, so the folder is
//! held where both reach it, and the application writes it to the settings
//! once it is another ([`LastFolder::news`]).

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// The folder, shared by the application and the dialogs it has up.
#[derive(Debug, Clone, Default)]
pub struct LastFolder(Arc<Mutex<Held>>);

#[derive(Debug, Default)]
struct Held {
    folder: Option<PathBuf>,
    /// It is another than the settings were last told.
    news: bool,
}

impl LastFolder {
    /// As the settings have it.
    pub fn of(kept: Option<PathBuf>) -> Self {
        Self(Arc::new(Mutex::new(Held { folder: kept, news: false })))
    }

    fn held(&self) -> MutexGuard<'_, Held> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// `file` was opened or saved. One with no whole path, as a browser's
    /// files have none, says nothing of a folder.
    pub fn used(&self, file: &Path) {
        let Some(folder) = file.parent().filter(|folder| folder.is_absolute()) else {
            return;
        };
        let mut held = self.held();
        if held.folder.as_deref() != Some(folder) {
            *held = Held { folder: Some(folder.to_path_buf()), news: true };
        }
    }

    /// Where a dialog starts: the folder, or nothing if it has gone. Asks
    /// the disk, so it is for the thread that puts the dialog up.
    pub fn there(&self) -> Option<PathBuf> {
        let folder = self.held().folder.clone();
        folder.filter(|folder| folder.is_dir())
    }

    /// The folder, the first time it is asked for since it became another.
    pub fn news(&self) -> Option<PathBuf> {
        let mut held = self.held();
        std::mem::take(&mut held.news).then(|| held.folder.clone()).flatten()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hani_core::testing::Scratch;

    /// The folder is the last file's; it is news once; and one that has gone
    /// starts no dialog, and does again once it is back.
    #[test]
    fn a_dialog_starts_where_the_last_file_was_if_that_is_still_there() {
        let scratch = Scratch::new("last-folder");
        let folder = scratch.join("models");
        std::fs::create_dir_all(&folder).expect("a folder");
        let last = LastFolder::default();
        assert_eq!((last.there(), last.news()), (None, None));
        last.used(Path::new("a-browsers.hani"));
        assert_eq!(last.news(), None, "a name with no folder is taken for one");
        last.clone().used(&folder.join("a.hani"));
        assert_eq!(last.there().as_ref(), Some(&folder));
        assert_eq!((last.news().as_ref(), last.news()), (Some(&folder), None));
        last.used(&folder.join("b.hani"));
        assert_eq!(last.news(), None, "the same folder again is no news");
        std::fs::remove_dir(&folder).expect("it is empty");
        assert_eq!(last.there(), None, "a dialog is started in a folder that has gone");
    }
}
