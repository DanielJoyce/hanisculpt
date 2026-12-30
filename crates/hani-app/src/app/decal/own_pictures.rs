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

/// Move the slots at `slots` to `new`, or with none away, and then do
/// `picture`, the same to the picture they are of: both, or neither.
fn with_the_slots(
    slots: &Path,
    new: Option<&Path>,
    picture: impl FnOnce() -> Result<(), String>,
) -> Result<(), String> {
    if !slots.exists() {
        return picture();
    }
    let given = std::fs::read(slots).map_err(|why| why.to_string())?;
    match new {
        Some(new) => crate::files::moved(slots, new)?,
        None => gone(slots)?,
    }
    picture().inspect_err(|_| {
        let back = match new {
            Some(new) => crate::files::moved(new, slots),
            None => crate::files::write_replacing(slots, &given),
        };
        if let Err(why) = back {
            log::warn!("the slots of a decal are not back at {}: {why}", slots.display());
        }
    })
}

/// Take the copy called `name` out of `directory`, with its slots: both, or
/// neither. Where its file is gone already, what was kept beside it goes.
pub(super) fn remove(directory: &Path, name: &str) -> Result<(), String> {
    let slots = own_file(directory, name);
    let files = match ours(directory, name)? {
        Some(path) => {
            with_the_slots(&slots, None, || gone(&path))?;
            vec![file_of(&path)]
        }
        None => {
            let stem = |copy: &Copied| Path::new(&copy.file).file_stem() == Some(name.as_ref());
            let copies = listed(directory).into_iter().filter(stem);
            let files: Vec<String> = copies.map(|copy| copy.file).collect();
            if !files.is_empty() {
                gone(&slots)?;
            }
            files
        }
    };
    strike(directory, &files);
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
#[contracts::debug_requires(from != to, "the name it has would be taken off the list")]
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
    let moved =
        with_the_slots(&slots, Some(&own_file(directory, to)), || crate::files::moved(&path, &new));
    strike(directory, &[file_of(if moved.is_ok() { &path } else { &new })]);
    moved
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::test_support::Scratch;

    /// Slots whose picture could be neither removed nor renamed are where
    /// they were, as they were.
    #[test]
    fn slots_are_back_where_the_picture_stayed() {
        let folder = Scratch::new("decal-slots-back");
        let (slots, new) = (folder.join("Wolf.slots"), folder.join("Hawk.slots"));
        std::fs::write(&slots, "as given").unwrap();
        for to in [None, Some(new.as_path())] {
            let refused = with_the_slots(&slots, to, || {
                assert!(!slots.exists());
                Err("in use".to_string())
            });
            assert_eq!(refused, Err("in use".to_string()));
            assert_eq!(std::fs::read_to_string(&slots).unwrap(), "as given", "{to:?}");
            assert!(!new.exists());
        }
    }
}
