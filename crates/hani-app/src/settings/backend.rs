// SPDX-License-Identifier: AGPL-3.0-only

//! Where the settings store's files are: the one seam between the store
//! and a platform. See `settings.rs`.
//!
//! The store asks three things of a backend, what is at a file's name
//! ([`Found`]), the file replaced whole and the file given another name, and
//! knows nothing of what answers. On the desktop it is the disk ([`Disk`]), under the
//! application's places and through the one writer
//! (`files::write_replacing`: a part beside the file, synced, renamed into
//! place). In a browser it is the page's own storage (`InPage`, issue 453),
//! a text under each file's name, behind a seam of its own (`PageStorage`),
//! so that what it does when that is shut off or full is tested on the
//! desktop. A test of the store has memory (`Memory`). [`of`] is the one
//! place here that knows a platform.

use std::path::PathBuf;
use std::rc::Rc;

use crate::paths::Places;

/// A file the store keeps: which of the places it is in, by the door of
/// [`Places`] that gives its path, and its name there. A name is one
/// file's alone, whatever its place.
#[derive(Clone, Copy)]
pub struct File {
    /// `Places::config_file`, `Places::data_file` or `Places::state_file`.
    /// A page's storage keeps by name, and asks no path.
    #[cfg_attr(target_arch = "wasm32", expect(dead_code))]
    pub path: fn(&Places, &str) -> Option<PathBuf>,
    pub name: &'static str,
}

/// What a backend found at a file's name. The three are told apart because
/// only the first may begin a file new: the store never writes over what it
/// did not read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Found {
    /// Nothing is there: no file of the name, or no folder to hold one.
    Nothing,
    /// The file, as its text.
    Text(String),
    /// Something is there and was not read as text: a file that is not
    /// UTF-8, one this user may not read, a folder at the name, a fault of
    /// the disk. Why, in words for a status line, naming the file, unless it
    /// is so of every file.
    Unread(String),
}

/// What keeps the store's files.
pub trait Backend {
    /// What is at `file`'s name.
    fn read(&self, file: &File) -> Found;

    /// Replace `file` whole with `text`: all of it or none of it. A
    /// failure says why as [`Found::Unread`] does.
    fn write(&self, file: &File, text: &str) -> Result<(), String>;

    /// Give what is at `file`'s name another, where it stays: that name. Or
    /// why not, as [`Found::Unread`] says it.
    fn set_aside(&self, file: &File) -> Result<String, String>;
}

/// The backend this build keeps its settings with, for these places.
pub fn of(places: &Places) -> Rc<dyn Backend> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        Rc::new(Disk { places: places.clone() })
    }
    #[cfg(target_arch = "wasm32")]
    {
        let _ = places;
        Rc::new(InPage(crate::web::LocalStorage))
    }
}

/// Files under the application's places.
#[cfg(not(target_arch = "wasm32"))]
pub struct Disk {
    places: Places,
}

#[cfg(not(target_arch = "wasm32"))]
impl Backend for Disk {
    fn read(&self, file: &File) -> Found {
        let Some(path) = (file.path)(&self.places, file.name) else {
            return Found::Nothing;
        };
        match std::fs::read_to_string(path) {
            Ok(text) => Found::Text(text),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Found::Nothing,
            Err(error) if error.kind() == std::io::ErrorKind::InvalidData => {
                Found::Unread(format!("{} is not a text file", file.name))
            }
            Err(error) => Found::Unread(format!("{} could not be read: {error}", file.name)),
        }
    }

    fn write(&self, file: &File, text: &str) -> Result<(), String> {
        let path = (file.path)(&self.places, file.name)
            .ok_or_else(|| format!("{}: no directory to keep it in", file.name))?;
        crate::files::write_replacing(&path, text.as_bytes())
    }

    fn set_aside(&self, file: &File) -> Result<String, String> {
        use crate::files::Became;
        let refused = || format!("{} could not be set aside", file.name);
        let path = (file.path)(&self.places, file.name).ok_or_else(refused)?;
        let stem = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        match crate::files::set_aside_numbered(&path, &stem, &crate::files::set_aside) {
            // Where both names are one file, a write puts another in place of
            // the old name alone (`files::write_replacing`).
            Became::Moved(aside) | Became::Linked(aside) => {
                Ok(aside.file_name().unwrap_or_default().to_string_lossy().into_owned())
            }
            Became::Left => Err(refused()),
        }
    }
}

/// What a page keeps between visits: a text under a name. The browser's is
/// `web::LocalStorage`.
#[cfg(any(test, target_arch = "wasm32"))]
pub trait PageStorage {
    fn text(&self, name: &str) -> Result<Option<String>, NotInPage>;
    /// All of `text` or, refused, what was there before.
    fn put(&self, name: &str, text: &str) -> Result<(), NotInPage>;
    fn remove(&self, name: &str) -> Result<(), NotInPage>;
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
impl NotInPage {
    /// In words for a status line, of `file`.
    fn of(&self, file: &File) -> String {
        match self {
            NotInPage::ShutOff => self.to_string(),
            NotInPage::NoRoom | NotInPage::Other(_) => format!("{}: {self}", file.name),
        }
    }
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

/// Files in the storage of the page, each a text under its name. Every tab
/// of the page has the one storage, as two copies on a desktop have the one
/// folder.
#[cfg(any(test, target_arch = "wasm32"))]
pub struct InPage<S>(pub S);

#[cfg(any(test, target_arch = "wasm32"))]
impl<S: PageStorage> Backend for InPage<S> {
    fn read(&self, file: &File) -> Found {
        match self.0.text(file.name) {
            Ok(text) => text.map_or(Found::Nothing, Found::Text),
            Err(why) => Found::Unread(why.of(file)),
        }
    }

    fn write(&self, file: &File, text: &str) -> Result<(), String> {
        self.0.put(file.name, text).map_err(|why| why.of(file))
    }

    /// Under the names the disk gives, and the new before the old goes. One
    /// that holds this very text is a copy an earlier try left.
    fn set_aside(&self, file: &File) -> Result<String, String> {
        let refused = |why: NotInPage| format!("{} could not be set aside: {why}", file.name);
        let Some(text) = self.0.text(file.name).map_err(refused)? else {
            return Err(format!("{} could not be set aside", file.name));
        };
        for aside in crate::files::aside_names(std::path::Path::new(file.name)) {
            let there = self.0.text(&aside).map_err(refused)?;
            if there.as_ref().is_some_and(|there| *there != text) {
                continue;
            }
            if there.is_none() {
                self.0.put(&aside, &text).map_err(refused)?;
            }
            self.0.remove(file.name).map_err(refused)?;
            return Ok(aside);
        }
        Err(format!("{} could not be set aside", file.name))
    }
}

/// Files that are only remembered, by name: gone with the last store over
/// them.
#[cfg(test)]
#[derive(Default)]
pub struct Memory {
    files: std::cell::RefCell<std::collections::BTreeMap<String, String>>,
}

#[cfg(test)]
impl Backend for Memory {
    fn read(&self, file: &File) -> Found {
        self.files.borrow().get(file.name).cloned().map_or(Found::Nothing, Found::Text)
    }

    fn write(&self, file: &File, text: &str) -> Result<(), String> {
        self.files.borrow_mut().insert(file.name.to_string(), text.to_string());
        Ok(())
    }

    fn set_aside(&self, file: &File) -> Result<String, String> {
        let aside = format!("{} set aside", file.name);
        let mut files = self.files.borrow_mut();
        if let Some(text) = files.remove(file.name) {
            files.insert(aside.clone(), text);
        }
        Ok(aside)
    }
}
