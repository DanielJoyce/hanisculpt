// SPDX-License-Identifier: AGPL-3.0-only

//! The pictures taken in for decals, removed and renamed (issue 268).
//!
//! **Only a picture this application copied into the folder is touched.** A
//! person may put a picture there by hand, and that file is theirs. What was
//! copied is known by its bytes: each copy's hash goes in a list beside the
//! folder ([`list_of`]) once the copy is written, so a file changed since,
//! or another of the same name, is not taken for it.

use std::path::{Path, PathBuf};

use crate::app::maps::MapName;
use crate::sha256::Hash;

/// The list of the copies made into `directory`: a hash a line.
fn list_of(directory: &Path) -> PathBuf {
    directory.with_extension("taken")
}

fn listed(directory: &Path) -> Vec<Hash> {
    std::fs::read_to_string(list_of(directory))
        .map(|text| text.lines().filter_map(Hash::from_hex).collect())
        .unwrap_or_default()
}

fn list(directory: &Path, hashes: &[Hash]) -> Result<(), String> {
    let text: String = hashes.iter().map(|hash| format!("{}\n", hash.hex())).collect();
    crate::files::keep(Some(&list_of(directory)), &text)
}

/// Whether `bytes` are a picture this application copied into `directory`.
pub(super) fn is_ours(directory: &Path, bytes: &[u8]) -> bool {
    let listed = listed(directory);
    !listed.is_empty() && listed.contains(&Hash::of(bytes))
}

/// List `bytes`, just copied into `directory`, as this application's.
pub(super) fn note(directory: &Path, bytes: &[u8]) -> Result<(), String> {
    let mut hashes = listed(directory);
    let hash = Hash::of(bytes);
    if hashes.contains(&hash) {
        return Ok(());
    }
    hashes.push(hash);
    list(directory, &hashes)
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

/// The copy called `name`, and its hash. `Ok(None)` where no picture of the
/// name is there any more; why not, where the one there is not this
/// application's.
fn ours(directory: &Path, name: &str) -> Result<Option<(PathBuf, Hash)>, String> {
    let listed = listed(directory);
    let slots = super::super::decal_slots::own_file(directory, name);
    let mut another = false;
    for path in named(directory, name).into_iter().filter(|path| *path != slots) {
        let bytes = std::fs::read(&path).map_err(|why| why.to_string())?;
        let hash = Hash::of(&bytes);
        if listed.contains(&hash) {
            return Ok(Some((path, hash)));
        }
        another = true;
    }
    if another { Err("its file is not one HaniSculpt wrote".to_string()) } else { Ok(None) }
}

fn gone(path: &Path) -> Result<(), String> {
    match std::fs::remove_file(path) {
        Err(why) if why.kind() != std::io::ErrorKind::NotFound => Err(why.to_string()),
        _ => Ok(()),
    }
}

/// Take the copy called `name` out of `directory`, with its slots.
pub(super) fn remove(directory: &Path, name: &str) -> Result<(), String> {
    if let Some((path, hash)) = ours(directory, name)? {
        gone(&path)?;
        let left: Vec<Hash> = listed(directory).into_iter().filter(|one| *one != hash).collect();
        list(directory, &left)?;
        gone(&super::super::decal_slots::own_file(directory, name))?;
    }
    Ok(())
}

/// What `typed` is as a picture's name, as the library's names are.
pub(super) fn name_of(typed: &str) -> Result<String, String> {
    let name = MapName::new(typed).map(|name| name.as_str().trim().to_string());
    name.filter(|name| !name.is_empty()).ok_or_else(|| "give the picture a name".to_string())
}

/// Call the copy `from` is `to`, and its slots with it: both, or neither.
/// Never over another file, whatever its extension.
pub(super) fn rename(directory: &Path, from: &str, to: &str) -> Result<(), String> {
    if from.to_lowercase() != to.to_lowercase() && !named(directory, to).is_empty() {
        return Err(format!("{to} is another picture's name"));
    }
    let Some((path, _)) = ours(directory, from)? else {
        return Err("its file is gone".to_string());
    };
    let extension = path.extension().map(|of| of.to_string_lossy().into_owned());
    let new = directory.join(format!("{to}.{}", extension.as_deref().unwrap_or("png")));
    let slots = super::super::decal_slots::own_file(directory, from);
    crate::files::moved(&path, &new)?;
    if slots.exists()
        && let Err(why) =
            crate::files::moved(&slots, &super::super::decal_slots::own_file(directory, to))
    {
        crate::files::moved(&new, &path)?;
        return Err(why);
    }
    Ok(())
}
