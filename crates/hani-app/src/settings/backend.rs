// SPDX-License-Identifier: AGPL-3.0-only

//! Where the settings store's files are: the one seam between the store
//! and a platform. See `settings.rs`.
//!
//! The store asks two things of a backend, a file's text and the file
//! replaced whole, and knows nothing of what answers. On the desktop it is
//! the disk ([`Disk`]), under the application's places and through the one
//! writer (`files::write_replacing`: a part beside the file, synced,
//! renamed into place). A test of the store, and the browser, have memory
//! ([`Memory`]): the browser keeps no file, so what is set there lasts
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

/// What keeps the store's files.
pub trait Backend {
    /// The text of `file`, or none if there is no such file or it cannot
    /// be read.
    fn read(&self, file: &File) -> Option<String>;

    /// Replace `file` whole with `text`: all of it or none of it. A
    /// failure says why in words for a status line, naming the file.
    fn write(&self, file: &File, text: &str) -> Result<(), String>;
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
    fn read(&self, file: &File) -> Option<String> {
        std::fs::read_to_string((file.path)(&self.places, file.name)?).ok()
    }

    fn write(&self, file: &File, text: &str) -> Result<(), String> {
        let path = (file.path)(&self.places, file.name)
            .ok_or_else(|| format!("{}: no directory to keep it in", file.name))?;
        crate::files::write_replacing(&path, text.as_bytes())
    }
}

/// Files that are only remembered, by name: gone with the last store over
/// them.
#[cfg(any(test, target_arch = "wasm32"))]
#[derive(Default)]
pub struct Memory {
    files: std::cell::RefCell<std::collections::BTreeMap<&'static str, String>>,
}

#[cfg(any(test, target_arch = "wasm32"))]
impl Backend for Memory {
    fn read(&self, file: &File) -> Option<String> {
        self.files.borrow().get(file.name).cloned()
    }

    fn write(&self, file: &File, text: &str) -> Result<(), String> {
        self.files.borrow_mut().insert(file.name, text.to_string());
        Ok(())
    }
}
