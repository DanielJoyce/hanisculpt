// SPDX-License-Identifier: AGPL-3.0-only

//! The user's own brush pictures: kept, listed, and named by a brush.
//!
//! Asked for by the maintainer on 2026-11-27: "Brushes should support
//! custom bitmaps as part of the brush designer." A picture could be read
//! for the stamp or across the tip before this, but it was held only while
//! it was in hand: a brush kept with it said "whichever picture is in hand"
//! (`presets.rs`), and the next picture read took its place.
//!
//! Now a picture taken in is kept, as the file it was, in the library
//! (`app/library.rs`), as a map taken in is (`maps.rs`). The picture
//! picker lists every one of them after the six that come with the
//! application, and a brush kept with one names it, `stamp:<name>` or
//! `tip:<name>`, so taking the brush up takes its picture up.
//!
//! Its name is its file's, without the extension, as a map's is, and the
//! same fixed-size name type ([`MapName`]). A name that is the name of a
//! picture that comes with the application, or `picture`, which a brush
//! file uses for "the one in hand", is refused. The same picture taken in
//! again is the one item it was, listed under the name it had, and the
//! name it was taken in under finds it too.
//!
//! Before the library each picture was a file of `brush-pictures` in the
//! data directory, called by its name. That folder is taken into the
//! library at the start and left as it is (`app/library/moving.rs`).
//!
//! In a browser there is no directory: a picture taken in is held for the
//! session, and a brush that names it finds it until the page is left.

use std::path::Path;
use std::sync::{Arc, LazyLock};

use hani_core::brush::alpha::Alpha;

use super::cache::{Cache, bounds};
#[cfg(test)]
use super::library::Library;
use super::library::{self, Kind, Located, Taken, Wanted};
use super::maps::MapName;
use crate::sha256::Hash;

/// What a brush file calls "the picture in hand". Kept in step with
/// `presets::IN_HAND` by a test.
pub(super) const IN_HAND: &str = "picture";

/// The pictures that have been kept, by name, in order: one name each.
pub(super) fn kept() -> Vec<MapName> {
    library::library().labels(Kind::Height)
}

/// The bytes of the picture file called `name` as a stamp image: its
/// brightness is its height. Or why not, as every refusal of a file is
/// said ([`crate::files::decoded`]).
pub(super) fn decode(name: &str, bytes: &[u8]) -> Result<Alpha, crate::files::Refused> {
    crate::files::decoded(name, bytes, heights)
}

/// A picture decoded as a stamp image.
///
/// Sixteen bits of grey where the file has them, because eight is 256
/// steps and a stamp a centimetre tall would have terraces 40 microns
/// high, which a resin printer prints.
fn heights(picture: image::DynamicImage) -> Result<Alpha, String> {
    let picture = picture.into_luma16();
    let (width, height) = (picture.width() as usize, picture.height() as usize);
    // Averaged down as it is read: at the most a picture may be, its
    // heights written out would be 256 MiB for a stamp of 512 a side
    // (arithmetic).
    let level = |at: usize| f32::from(picture.as_raw()[at]) / f32::from(u16::MAX);
    Alpha::from_heights_by(width, height, level).map_err(|error| error.to_string())
}

/// The name a picture file is kept under: its file's name without the
/// extension, as a name a file can have, and not one a brush file already
/// means something else by.
pub(super) fn name_for(file_name: &str) -> Result<MapName, String> {
    let stem = Path::new(file_name)
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_default();
    let name = MapName::new(&stem)
        .ok_or_else(|| "that file has no name a picture can be kept under".to_string())?;
    match library::refused(Kind::Height, name.as_str()) {
        Some(why) => Err(why),
        None => Ok(name),
    }
}

/// A picture file read, to know it is one: its name, the picture, and
/// what its file ends in.
fn read(file_name: &str, bytes: &[u8]) -> Result<(MapName, Arc<Alpha>, String), String> {
    let name = name_for(file_name)?;
    let alpha = decode(file_name, bytes).map_err(|why| why.to_string())?;
    let alpha = Arc::new(alpha);
    let extension = Path::new(file_name)
        .extension()
        .map(|extension| extension.to_string_lossy().to_ascii_lowercase())
        .filter(|extension| crate::files::PICTURE_EXTENSIONS.contains(&extension.as_str()))
        .unwrap_or_else(|| "png".to_string());
    Ok((name, alpha, extension))
}

/// Take a picture in from its file's name and bytes: read it, to know it
/// is one, and keep it in the library. A picture the library has already
/// is the one it was, and comes back under the name it had.
pub(super) fn take_in(file_name: &str, bytes: &[u8]) -> Result<(MapName, Arc<Alpha>), String> {
    // Read with the library let go, and kept with it held.
    let (name, alpha, extension) = read(file_name, bytes)?;
    let taken = library::library().take_in(Kind::Height, name, bytes, &extension);
    held(file_name, taken, alpha)
}

/// [`take_in`], to a library of the caller's choosing.
#[cfg(test)]
pub(super) fn take_in_to(
    library: &mut Library,
    file_name: &str,
    bytes: &[u8],
) -> Result<(MapName, Arc<Alpha>), String> {
    let (name, alpha, extension) = read(file_name, bytes)?;
    let taken = library.take_in(Kind::Height, name, bytes, &extension);
    held(file_name, taken, alpha)
}

fn held(
    file_name: &str,
    taken: Result<Taken, String>,
    alpha: Arc<Alpha>,
) -> Result<(MapName, Arc<Alpha>), String> {
    let taken = taken.map_err(|why| format!("{}: {why}", crate::files::shown(file_name)))?;
    if !taken.new {
        log::info!("{file_name} is the picture {} already kept", taken.label.as_str());
    }
    pictures().put(taken.hash, alpha.clone());
    Ok((taken.label, alpha))
}

/// What a picture read comes to, in bytes.
fn bytes_of(alpha: &Alpha) -> usize {
    alpha.size() * alpha.size() * size_of::<f32>()
}

/// The pictures read, by what they are: two names of one picture are one
/// picture, read once. One for the application and not `Hani`'s: a brush file
/// is read, and a stamp made, where there is no `Hani`. One in hand is held by
/// its brush. The bound is with the others (`app/cache/bounds.rs`).
fn pictures() -> &'static Cache<Hash, Arc<Alpha>> {
    static PICTURES: LazyLock<Cache<Hash, Arc<Alpha>>> =
        LazyLock::new(|| Cache::of_bytes(bounds::HERE.pictures, |alpha| bytes_of(alpha)));
    &PICTURES
}

/// The most the pictures read may come to, what they do, and how many were ever
/// read.
#[cfg(test)]
pub(super) fn most_weight_and_made() -> (usize, usize, usize) {
    (pictures().most(), pictures().weight(), pictures().made())
}

/// A kept picture by name, read once, for a picture of its brush.
pub(super) fn alpha(name: MapName) -> Result<Arc<Alpha>, String> {
    let located = library::library().locate(Kind::Height, name);
    picture_of(name, located, Wanted::ByAView).map(|(_, alpha)| alpha)
}

/// A kept picture by any name it has, and the name it is listed under, to be
/// taken in hand.
pub(super) fn found(name: MapName) -> Result<(MapName, Arc<Alpha>), String> {
    // Found with the library held, and read with it let go.
    let located = library::library().locate(Kind::Height, name);
    picture_of(name, located, Wanted::InHand)
}

/// [`found`], in a library of the caller's choosing.
#[cfg(test)]
pub(super) fn found_in(library: &Library, name: MapName) -> Result<(MapName, Arc<Alpha>), String> {
    picture_of(name, library.locate(Kind::Height, name), Wanted::InHand)
}

fn picture_of(
    name: MapName,
    located: Option<Located>,
    wanted: Wanted,
) -> Result<(MapName, Arc<Alpha>), String> {
    let located = located.ok_or_else(|| format!("there is no picture called {}", name.as_str()))?;
    if located.is_in_doubt(wanted) {
        pictures().remove(&located.hash);
    }
    let read = || {
        let bytes = located.bytes_for(wanted)?;
        decode(name.as_str(), &bytes).map(Arc::new).map_err(|why| {
            located.refuse();
            why.to_string()
        })
    };
    let alpha = pictures().try_get_or_make(&located.hash, read)?;
    Ok((located.label, alpha))
}

/// Forget the pictures read: the library is read again with the brushes,
/// and what a name finds may have changed.
pub(super) fn forget_kept() {
    pictures().clear();
}

/// Let every picture go, for the memory: each is read again when it is next
/// wanted. Says how many bytes came free.
pub(super) fn let_go() -> usize {
    pictures().let_go(bytes_of)
}

/// Ask for a picture and take it in. `None` when the dialog is dismissed.
/// One too large to be a picture is refused by `files::pick` before it is
/// read.
pub(super) async fn pick() -> Option<Result<(MapName, Arc<Alpha>), String>> {
    Some(taken_from(crate::files::pick("Brush picture", crate::files::PICTURE).await?))
}

/// A picture picked, taken in; or why it was not.
pub(super) fn taken_from(
    picked: Result<crate::files::Picked, crate::files::Refused>,
) -> Result<(MapName, Arc<Alpha>), String> {
    let picked = picked.map_err(|refused| refused.to_string())?;
    take_in(&picked.name, &picked.bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use hani_core::testing::Scratch;

    /// A picture file: white in its top right quarter, black elsewhere.
    pub(crate) fn png() -> Vec<u8> {
        let picture = image::ImageBuffer::from_fn(32, 32, |x, y| {
            image::Luma([if x >= 16 && y < 16 { u16::MAX } else { 0u16 }])
        });
        let mut bytes = Vec::new();
        image::DynamicImage::ImageLuma16(picture)
            .write_to(&mut std::io::Cursor::new(&mut bytes), image::ImageFormat::Png)
            .expect("a png writes");
        bytes
    }

    fn files_in(directory: &Path) -> usize {
        std::fs::read_dir(directory.join("items")).map_or(0, |entries| entries.count())
    }

    #[test]
    fn a_picture_taken_in_is_kept_listed_and_found_again() {
        let scratch = Scratch::new("kept");
        let mut library = Library::open(scratch.to_path_buf());
        let (name, alpha) =
            take_in_to(&mut library, "Brick wall.png", &png()).expect("a PNG is a brush picture");
        assert_eq!(name.as_str(), "Brick wall");
        assert!(alpha.sample(0.5, 0.5) > 0.9, "the white quarter is not top right");
        let hash = Hash::of(&png());
        assert!(
            scratch.join("items").join(format!("{}.png", hash.hex())).is_file(),
            "the file was not kept under its hash"
        );
        assert_eq!(library.labels(Kind::Height), vec![name]);

        // Read again from its file, as on the next start.
        pictures().remove(&hash);
        let again = Library::open(scratch.to_path_buf());
        let (label, read) = found_in(&again, name).expect("the kept picture reads");
        assert_eq!((label, &*read), (name, &*alpha));

        // The same picture under another name is the one it was, and that
        // name finds it too.
        let copy = take_in_to(&mut library, "Brick copy.png", &png()).expect("taken in again");
        assert_eq!(copy.0, name, "the picture taken in twice is not the one it was");
        assert_eq!(library.labels(Kind::Height), vec![name], "it is listed twice");
        assert_eq!(files_in(&scratch), 1);
        let other = MapName::new("Brick copy").unwrap();
        assert_eq!(found_in(&library, other).expect("its second name").0, name);

        // Taken in again as a JPEG of the first name, that name is the
        // JPEG's now, as a file of that name was replaced, and the second
        // name still finds the PNG.
        let jpeg = {
            let picture = image::DynamicImage::ImageLuma8(image::GrayImage::from_pixel(
                8,
                8,
                image::Luma([200]),
            ));
            let mut bytes = Vec::new();
            picture
                .write_to(&mut std::io::Cursor::new(&mut bytes), image::ImageFormat::Jpeg)
                .unwrap();
            bytes
        };
        take_in_to(&mut library, "Brick wall.jpg", &jpeg).expect("a JPEG is a brush picture");
        assert_eq!(found_in(&library, name).unwrap().1.size(), 8, "the name is not the JPEG's");
        assert_eq!(found_in(&library, other).unwrap().0, other);
        assert_eq!(library.labels(Kind::Height).len(), 2);
        assert!(scratch.join("items").join(format!("{}.jpg", Hash::of(&jpeg).hex())).is_file());
    }

    #[test]
    fn names_a_brush_file_means_something_else_by_are_refused() {
        for file in ["Rivet.png", "picture.png", "PICTURE.jpg", "!!!.png"] {
            assert!(name_for(file).is_err(), "{file} was taken");
        }
        assert_eq!(name_for("my wood grain.jpeg").unwrap().as_str(), "my wood grain");
        assert_eq!(IN_HAND, super::super::presets::IN_HAND);
    }

    #[test]
    fn what_is_not_a_picture_is_refused_and_not_kept() {
        let scratch = Scratch::new("refused");
        let mut library = Library::open(scratch.to_path_buf());
        let refused = take_in_to(&mut library, "notes.png", b"this is not a picture");
        assert!(refused.is_err());
        assert_eq!(files_in(&scratch), 0);
        assert!(library.labels(Kind::Height).is_empty());
        assert!(found_in(&library, MapName::new("nothing here").unwrap()).is_err());
    }
}
