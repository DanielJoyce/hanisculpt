// SPDX-License-Identifier: AGPL-3.0-only

//! The pictures taken in for decals, removed and renamed (issue 268).
//!
//! **Only a picture this application copied into the folder is touched.** A
//! person may put a picture there by hand, and that file is theirs. What was
//! copied is known by its file's name and its bytes together: both go in a
//! list beside the folder ([`list_of`]) once the copy is written, so a file
//! changed since, and the same picture under another name, are not taken for
//! it.

use std::path::{Path, PathBuf};

use crate::app::decal_slots::own_file;
use crate::app::maps::MapName;
use crate::sha256::Hash;

/// A copy made into the folder: its bytes' hash and its file's name.
#[derive(Debug, Clone, PartialEq)]
struct Copied {
    hash: Hash,
    file: String,
}

fn file_of(path: &Path) -> String {
    path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default()
}

/// The list of the copies made into `directory`: a hash and a name a line.
fn list_of(directory: &Path) -> PathBuf {
    directory.with_extension("taken")
}

fn listed(directory: &Path) -> Vec<Copied> {
    let text = std::fs::read_to_string(list_of(directory)).unwrap_or_default();
    text.lines()
        .filter_map(|line| line.split_once(' '))
        .filter_map(|(hash, file)| Some(Copied { hash: Hash::from_hex(hash)?, file: file.into() }))
        .collect()
}

fn list(directory: &Path, copies: &[Copied]) -> Result<(), String> {
    let text: String =
        copies.iter().map(|copy| format!("{} {}\n", copy.hash.hex(), copy.file)).collect();
    crate::files::keep(Some(&list_of(directory)), &text)
}

/// Take the copies called `files` off the list. One left on it by a write
/// that failed names a file that is not there, which harms nothing.
fn strike(directory: &Path, files: &[String]) {
    let mut copies = listed(directory);
    let before = copies.len();
    copies.retain(|copy| !files.contains(&copy.file));
    if copies.len() != before
        && let Err(why) = list(directory, &copies)
    {
        log::warn!("the list of the decals taken in still names {files:?}: {why}");
    }
}

/// Whether the file at `path`, which holds `bytes`, is a picture this
/// application copied there.
pub(super) fn is_ours(path: &Path, bytes: &[u8]) -> bool {
    let file = file_of(path);
    path.parent().is_some_and(|directory| {
        let mut copies = listed(directory).into_iter().filter(|copy| copy.file == file);
        copies.any(|copy| copy.hash == Hash::of(bytes))
    })
}

/// Whether the picture called `name` in `directory` is this application's.
pub(super) fn has_ours(directory: &Path, name: &str) -> bool {
    matches!(ours(directory, name), Ok(Some(_)))
}

/// List the file at `path`, which `bytes` were just copied to, as this
/// application's.
pub(super) fn note(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let directory = path.parent().ok_or("no folder")?;
    let file = file_of(path);
    let mut copies = listed(directory);
    copies.retain(|copy| copy.file != file);
    copies.push(Copied { hash: Hash::of(bytes), file });
    list(directory, &copies)
}

/// Every file in `directory` whose name without its extension is `name`, in
/// any case.
fn named(directory: &Path, name: &str) -> Vec<PathBuf> {
    let lower = name.to_lowercase();
    std::fs::read_dir(directory)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_stem().is_some_and(|stem| stem.to_string_lossy().to_lowercase() == lower)
        })
        .collect()
}

/// The copy called `name`. `Ok(None)` where no picture of the name is there
/// any more; why not, where the one there is not this application's.
fn ours(directory: &Path, name: &str) -> Result<Option<PathBuf>, String> {
    let slots = own_file(directory, name);
    let mut another = false;
    for path in named(directory, name).into_iter().filter(|path| *path != slots) {
        let bytes = std::fs::read(&path).map_err(|why| why.to_string())?;
        if is_ours(&path, &bytes) {
            return Ok(Some(path));
        }
        another = true;
    }
    if another {
        Err("its file is not known to be HaniSculpt's copy".to_string())
    } else {
        Ok(None)
    }
}

fn gone(path: &Path) -> Result<(), String> {
    match std::fs::remove_file(path) {
        Err(why) if why.kind() != std::io::ErrorKind::NotFound => Err(why.to_string()),
        _ => Ok(()),
    }
}

/// Take the copy called `name` out of `directory`, with its slots: both, or
/// neither. Where its file is gone already, what was kept beside it goes.
pub(super) fn remove(directory: &Path, name: &str) -> Result<(), String> {
    let slots = own_file(directory, name);
    let Some(path) = ours(directory, name)? else {
        let stem = |copy: &Copied| Path::new(&copy.file).file_stem() == Some(name.as_ref());
        let files: Vec<String> =
            listed(directory).into_iter().filter(stem).map(|copy| copy.file).collect();
        if !files.is_empty() {
            gone(&slots)?;
            strike(directory, &files);
        }
        return Ok(());
    };
    let given = std::fs::read(&slots).ok();
    gone(&slots)?;
    if let Err(why) = gone(&path) {
        if let Some(given) = given {
            crate::files::write_replacing(&slots, &given)?;
        }
        return Err(why);
    }
    strike(directory, &[file_of(&path)]);
    Ok(())
}

/// What `typed` is as a picture's name, as the library's names are.
pub(super) fn name_of(typed: &str) -> Result<String, String> {
    let name = MapName::new(typed).map(|name| name.as_str().trim().to_string());
    name.filter(|name| !name.is_empty()).ok_or_else(|| "give the picture a name".to_string())
}

/// Call the copy `from` is `to`, and its slots with it: both, or neither.
/// Never over another file, whatever its extension, and though the two names
/// differ in their capitals alone.
pub(super) fn rename(directory: &Path, from: &str, to: &str) -> Result<(), String> {
    let Some(path) = ours(directory, from)? else {
        return Err("its file is gone".to_string());
    };
    let slots = own_file(directory, from);
    if named(directory, to).iter().any(|there| *there != path && *there != slots) {
        return Err(format!("{to} is another picture's name"));
    }
    let extension = path.extension().map(|of| of.to_string_lossy().into_owned());
    let new = directory.join(format!("{to}.{}", extension.as_deref().unwrap_or("png")));
    // Listed under the new name first: a copy is on the list wherever a
    // rename stops.
    note(&new, &std::fs::read(&path).map_err(|why| why.to_string())?)?;
    let moved = crate::files::moved(&path, &new).and_then(|()| {
        if slots.exists()
            && let Err(why) = crate::files::moved(&slots, &own_file(directory, to))
        {
            crate::files::moved(&new, &path)?;
            return Err(why);
        }
        Ok(())
    });
    strike(directory, &[file_of(if moved.is_ok() { &path } else { &new })]);
    moved
}
