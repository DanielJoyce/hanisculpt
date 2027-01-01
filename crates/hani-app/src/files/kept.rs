// SPDX-License-Identifier: AGPL-3.0-only

//! The small texts the application keeps in folders of its own, wherever this
//! build has them: the brushes, the racks, the filaments, the number keys, the
//! lights and the built-in decals' slots (issue 453).
//!
//! On the desktop a path of [`crate::paths::Places`] is one on the disk, and
//! these are the disk's own calls. In a browser there is no disk, and the
//! paths of the places begin with `PAGE`: what is at one is a text in the
//! page's storage (`PageStorage`), under the rest of the path, beside the
//! settings store's files (`settings/backend.rs`). Who keeps such a text reads
//! it, lists its folder and takes it away by these, and writes it by
//! [`super::write_replacing`], and knows no platform.
//!
//! What is large or no text goes another way: the pictures, maps and models
//! taken in are held for the session in a browser
//! ([`crate::paths::Places::on_disk`]), since the storage is a few megabytes
//! in all and full of pictures would keep no setting; a sculpt is in
//! IndexedDB (`app/shelf.rs`).
//!
//! A test has a page too (`stand_in`), which can refuse and be full.

use std::io::Result;
use std::path::{Path, PathBuf};

#[cfg(test)]
pub(crate) mod stand_in;

/// The folder that stands for the page's storage.
#[cfg(any(test, target_arch = "wasm32"))]
pub const PAGE: &str = "/page";

/// What a page keeps between visits: a text under a name. The browser's is
/// `web::LocalStorage`.
#[cfg(any(test, target_arch = "wasm32"))]
pub trait PageStorage {
    fn text(&self, name: &str) -> std::result::Result<Option<String>, NotInPage>;
    /// All of `text` or, refused, what was there before.
    fn put(&self, name: &str, text: &str) -> std::result::Result<(), NotInPage>;
    fn remove(&self, name: &str) -> std::result::Result<(), NotInPage>;
    /// Every name there is a text under.
    fn names(&self) -> std::result::Result<Vec<String>, NotInPage>;
}

/// Why a page's storage did not do as asked.
#[cfg(any(test, target_arch = "wasm32"))]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotInPage {
    /// The browser lets the page keep nothing: its storage is turned off, for
    /// this site or for all of them.
    ShutOff,
    /// It is full, or a private window that takes nothing.
    NoRoom,
    /// Anything else, in the browser's own words.
    Other(String),
}

#[cfg(any(test, target_arch = "wasm32"))]
impl std::fmt::Display for NotInPage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            NotInPage::ShutOff => "the browser lets this page keep nothing",
            NotInPage::NoRoom => "the browser has no room for it",
            NotInPage::Other(why) => why,
        })
    }
}

#[cfg(any(test, target_arch = "wasm32"))]
impl From<NotInPage> for std::io::Error {
    fn from(why: NotInPage) -> Self {
        Self::other(why.to_string())
    }
}

/// The storage of this page, and the name `path` has there, if it is there:
/// its parts with a slash between them, whatever this system has there.
#[cfg(any(test, target_arch = "wasm32"))]
fn in_page(path: &Path) -> Option<(impl PageStorage, String)> {
    #[cfg(target_arch = "wasm32")]
    let storage = crate::web::LocalStorage;
    #[cfg(all(test, not(target_arch = "wasm32")))]
    let storage = stand_in::of_this_test();
    let parts = path.strip_prefix(PAGE).ok()?.iter().map(|part| part.to_str());
    Some((storage, parts.collect::<Option<Vec<_>>>()?.join("/")))
}

/// Whether `path` is in a page's storage and not on a disk.
pub fn is_in_page(path: &Path) -> bool {
    #[cfg(any(test, target_arch = "wasm32"))]
    return path.starts_with(PAGE);
    #[cfg(not(any(test, target_arch = "wasm32")))]
    {
        let _ = path;
        false
    }
}

/// The text at `path`; `NotFound` where there is none.
pub fn read(path: &Path) -> Result<String> {
    #[cfg(any(test, target_arch = "wasm32"))]
    if let Some((page, name)) = in_page(path) {
        return page.text(&name)?.ok_or_else(|| std::io::ErrorKind::NotFound.into());
    }
    std::fs::read_to_string(path)
}

/// What is in `folder`, in no order. A page has no folders, and one with
/// nothing in it is one that is not there.
pub fn entries_in(folder: &Path) -> Result<Vec<PathBuf>> {
    #[cfg(any(test, target_arch = "wasm32"))]
    if let Some((page, within)) = in_page(folder) {
        let names = page.names()?;
        let of_folder = names
            .iter()
            .filter_map(|name| Some(folder.join(name.strip_prefix(&within)?.strip_prefix('/')?)));
        return Ok(of_folder.collect());
    }
    Ok(std::fs::read_dir(folder)?.filter_map(|entry| Some(entry.ok()?.path())).collect())
}

/// Whether `listed`, one of what [`entries_in`] gave, is a file. A page lists
/// nothing else, and is not asked again.
pub fn is_file(listed: &Path) -> bool {
    is_in_page(listed) || listed.is_file()
}

/// Whether anything is at `path`, if only a text the page will not give. Not
/// so where the page answers nothing at all: who looks for a free name by this
/// finds one, and is refused as it writes there.
pub fn is_there(path: &Path) -> bool {
    #[cfg(any(test, target_arch = "wasm32"))]
    if let Some((page, name)) = in_page(path) {
        return page.names().is_ok_and(|names| names.contains(&name));
    }
    path.exists()
}

/// Take the file at `path` away; `NotFound` where there is none.
pub fn remove(path: &Path) -> Result<()> {
    #[cfg(any(test, target_arch = "wasm32"))]
    if let Some((page, name)) = in_page(path) {
        if page.text(&name)?.is_none() {
            return Err(std::io::ErrorKind::NotFound.into());
        }
        return Ok(page.remove(&name)?);
    }
    std::fs::remove_file(path)
}

/// Put `bytes` at `path` if it is in a page's storage, whole or not at all:
/// [`super::write_replacing`]'s part of this.
#[cfg(any(test, target_arch = "wasm32"))]
pub(super) fn written_in_page(path: &Path, bytes: &[u8]) -> Option<Result<()>> {
    let (page, name) = in_page(path)?;
    let text = std::str::from_utf8(bytes).map_err(std::io::Error::other);
    Some(text.and_then(|text| Ok(page.put(&name, text)?)))
}

#[cfg(test)]
mod tests;
