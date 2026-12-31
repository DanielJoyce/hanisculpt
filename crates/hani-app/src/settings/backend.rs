// SPDX-License-Identifier: AGPL-3.0-only

//! Where the settings store's files are: the one seam between the store
//! and a platform. See `settings.rs`.
//!
//! The store asks three things of a backend, what is at a file's name
//! ([`Found`]), the file replaced whole and the file given another name, and
//! knows nothing of what answers. On the desktop it is the disk ([`Disk`]), under the
//! application's places and through the one writer
//! (`files::write_replacing`: a part beside the file, synced, renamed into
//! place). A test of the store, and the browser, have memory
//! (`Memory`): the browser keeps no file, so what is set there lasts
//! until the page is closed and no write is refused, which is what its
//! dock and its lens did before the store. Issue 453 is to give the
//! browser a backend that keeps (`localStorage`): it is a third `impl` of
//! [`Backend`] and one line of [`of`], the one place here that knows a
//! platform.

use std::path::PathBuf;
use std::rc::Rc;

use crate::paths::Places;

/// A file the store keeps: which of the places it is in, by the door of
/// [`Places`] that gives its path, and its name there. A name is one
/// file's alone, whatever its place.
#[derive(Clone, Copy)]
pub struct File {
    /// `Places::config_file`, `Places::data_file` or `Places::state_file`.
    /// Memory keeps by name, so the browser's build asks no path of a file
    /// until it has a backend that keeps (issue 453).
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
    /// the disk. Why, in words for a status line, naming the file. Memory
    /// finds none, so the browser's build makes none until it has a
    /// backend that keeps (issue 453).
    #[cfg_attr(target_arch = "wasm32", expect(dead_code))]
    Unread(String),
}

/// What keeps the store's files.
pub trait Backend {
    /// What is at `file`'s name.
    fn read(&self, file: &File) -> Found;

    /// Replace `file` whole with `text`: all of it or none of it. A
    /// failure says why in words for a status line, naming the file.
    fn write(&self, file: &File, text: &str) -> Result<(), String>;

    /// Give what is at `file`'s name another, where it stays: that name. Or
    /// why not, in words for a status line, naming the file.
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
        Rc::new(Memory::default())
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

/// Files that are only remembered, by name: gone with the last store over
/// them. A name is held as text or not at all, so memory has no
/// [`Found::Unread`]; the browser's backend that keeps (issue 453) will
/// have one where its storage is there and refuses to be read.
#[cfg(any(test, target_arch = "wasm32"))]
#[derive(Default)]
pub struct Memory {
    files: std::cell::RefCell<std::collections::BTreeMap<String, String>>,
}

#[cfg(any(test, target_arch = "wasm32"))]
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
