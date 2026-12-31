// SPDX-License-Identifier: AGPL-3.0-only

//! Vector displacement maps: read from files, kept, and made shapes.
//!
//! The core knows what a map is and how one is set down ([`hani_core::solid::VectorMap`],
//! `solid/relief.rs`), and nothing about files. This module is the rest:
//!
//! * **Reading one.** The files other programs write are OpenEXR, three
//!   32-bit numbers a pixel ([`read_bytes`]). Red is the displacement
//!   across the square, green up it, and blue out of it, each in
//!   half-widths of the square: what Blender's vector displacement
//!   brushes are baked as.
//! * **Keeping them.** A map taken in is kept in the library
//!   (`app/library.rs`) under a name of no more than [`LONGEST_NAME`]
//!   bytes ([`take_in`]). A brush names its map by that name, so a brush
//!   file and its map can both be handed to somebody else. The same map
//!   taken in again is the one it was. Before the library a map was a file
//!   of `maps` in the data directory, called by its name; that folder is
//!   taken in at the start and left as it is (`app/library/moving.rs`).
//! * **Making them shapes.** A map is made a shape once, when it is first
//!   wanted ([`relief`]), its finer sizes built when it is taken up
//!   ([`take_up`]). The shapes last asked for are kept, up to a bound
//!   (`app/cache/bounds.rs`), and one in hand is held by what has it in hand
//!   (`AddState::shape`). What each takes: `what_a_stamp_costs` in the core.
//!
//! In a browser there is no directory: a map taken in is held for the
//! session.

use std::path::Path;
use std::sync::{Arc, LazyLock};

use hani_core::solid::{BuiltInMap, MAX_MAP_SIZE, Relief, VectorMap};

use super::cache::{Cache, bounds};
#[cfg(test)]
use super::library::Library;
use super::library::{self, BuiltInItem, Kind, Located, Wanted};
use crate::sha256::Hash;

/// The longest a map's name is, in bytes.
pub(super) const LONGEST_NAME: usize = 32;

/// The biggest file read as a map, in bytes. A map of 4096 pixels a side
/// with nothing squeezed out of it is 201 megabytes (arithmetic: three
/// 4-byte numbers a pixel), and bigger than that is not a brush.
const MOST_MAP_FILE: u64 = 512 * 1024 * 1024;

/// The name of a map that was taken in: its file's name, without the
/// extension. A fixed size, so that what names a map can be copied about
/// as freely as the name of a shape.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct MapName {
    bytes: [u8; LONGEST_NAME],
    length: u8,
}

impl MapName {
    /// `text` as a name a file can have: its letters, digits, spaces,
    /// dashes and underscores, and no more of them than fit. `None` when
    /// nothing is left.
    pub(super) fn new(text: &str) -> Option<Self> {
        let mut bytes = [0; LONGEST_NAME];
        let mut length = 0;
        let kept = text
            .trim()
            .chars()
            .filter(|letter| letter.is_alphanumeric() || matches!(letter, ' ' | '-' | '_'));
        for letter in kept {
            if length + letter.len_utf8() > LONGEST_NAME {
                break;
            }
            letter.encode_utf8(&mut bytes[length..]);
            length += letter.len_utf8();
        }
        (length > 0).then_some(Self { bytes, length: length as u8 })
    }

    pub(super) fn as_str(&self) -> &str {
        std::str::from_utf8(&self.bytes[..self.length as usize]).unwrap_or("map")
    }
}

impl std::fmt::Debug for MapName {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "MapName({:?})", self.as_str())
    }
}

/// Which map: one that comes with the application, or one taken in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MapOf {
    BuiltIn(BuiltInMap),
    Named(MapName),
}

impl MapOf {
    pub(super) fn label(&self) -> &str {
        match self {
            MapOf::BuiltIn(kind) => kind.label(),
            MapOf::Named(name) => name.as_str(),
        }
    }

    /// The map a brush file's `map:` names: one that comes with the
    /// application if it is called that, and one taken in if not.
    pub(super) fn named(text: &str) -> Option<Self> {
        match library::built_in(Kind::Vector, text) {
            Some(BuiltInItem::Map(kind)) => Some(MapOf::BuiltIn(kind)),
            _ => MapName::new(text).map(MapOf::Named),
        }
    }
}

/// The maps that have been taken in, by name, in order: one name each.
pub(super) fn kept() -> Vec<MapName> {
    library::library().labels(Kind::Vector)
}

pub(super) fn read_bytes(bytes: &[u8]) -> Result<VectorMap, String> {
    // Our own reader (`openexr.rs`), then every `step`th pixel each way, so
    // a map is at most `MAX_MAP_SIZE` across.
    let picture = crate::openexr::read(bytes)
        .map_err(|why| format!("not an OpenEXR picture with red, green and blue in it ({why})"))?;
    let step = picture.width.max(picture.height).div_ceil(MAX_MAP_SIZE).max(1);
    let (width, height) = (picture.width.div_ceil(step), picture.height.div_ceil(step));
    let mut vectors = Vec::with_capacity(width * height);
    for y in 0..height {
        for x in 0..width {
            vectors.push(picture.pixels[y * step * picture.width + x * step]);
        }
    }
    VectorMap::from_vectors(width, height, &vectors).map_err(|why| why.to_string())
}

/// A map file read, to know that it is one: the name it would be kept
/// under, and its shape.
fn read(file_name: &str, bytes: &[u8]) -> Result<(MapName, Relief), String> {
    let name = Path::new(file_name)
        .file_stem()
        .and_then(|stem| MapName::new(&stem.to_string_lossy()))
        .ok_or_else(|| "that file has no name a map can be kept under".to_string())?;
    if let Some(why) = library::refused(Kind::Vector, name.as_str()) {
        return Err(why);
    }
    crate::files::within(file_name, bytes.len() as u64, MOST_MAP_FILE, MAP.what)
        .map_err(|refused| refused.to_string())?;
    let map = read_bytes(bytes).map_err(|why| {
        crate::files::Refused::Undecoded { name: file_name.to_string(), why }.to_string()
    })?;
    let shape = Relief::of(&map).map_err(|why| format!("{}: {why}", name.as_str()))?;
    Ok((name, shape))
}

/// Take a map in from its file's name and bytes: read it, to know that it
/// is one, and keep it in the library under a name that will do. A map
/// the library has already is the one it was, and comes back under the
/// name it had.
pub(super) fn take_in(file_name: &str, bytes: &[u8]) -> Result<MapName, String> {
    // Read with the library let go, and kept with it held.
    let (name, shape) = read(file_name, bytes)?;
    let taken = library::library().take_in(Kind::Vector, name, bytes, EXTENSION)?;
    shapes().put(Made::Kept(taken.hash), Arc::new(shape));
    Ok(taken.label)
}

/// [`take_in`], to a library of the caller's choosing.
#[cfg(test)]
pub(super) fn take_in_to(
    library: &mut Library,
    file_name: &str,
    bytes: &[u8],
) -> Result<MapName, String> {
    let (name, shape) = read(file_name, bytes)?;
    let taken = library.take_in(Kind::Vector, name, bytes, EXTENSION)?;
    shapes().put(Made::Kept(taken.hash), Arc::new(shape));
    Ok(taken.label)
}

/// What a map's file ends in.
const EXTENSION: &str = "exr";

/// Which shape: a map's that comes with the application, or a kept map's,
/// by what it is, so that two names of one map are one shape made once.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Made {
    BuiltIn(BuiltInMap),
    Kept(Hash),
}

/// The shapes kept, every size of each counted, built or not
/// ([`Relief::most_bytes`]). One for the application and not `Hani`'s: a
/// brush's picture asks for them, and that is made where there is no `Hani`.
fn shapes() -> &'static Cache<Made, Arc<Relief>> {
    static SHAPES: LazyLock<Cache<Made, Arc<Relief>>> =
        LazyLock::new(|| Cache::of_bytes(bounds::HERE.shapes, |shape| shape.most_bytes()));
    &SHAPES
}

/// The shape of a map, made the first time it is asked for, for a picture of
/// it. A map that was taken in is read from the library.
pub(super) fn relief(map: MapOf) -> Result<Arc<Relief>, String> {
    relief_for(map, Wanted::ByAView)
}

fn relief_for(map: MapOf, wanted: Wanted) -> Result<Arc<Relief>, String> {
    // Found with the library held, and read with it let go.
    let located = match map {
        MapOf::BuiltIn(_) => None,
        MapOf::Named(name) => library::library().locate(Kind::Vector, name),
    };
    shape_of(map, located, wanted)
}

/// A map taken up: made a shape if it was not, and the finer sizes of it,
/// which only a large stamp reads, built beside the window. So a drag that
/// comes to one finds it, or waits for what is left of it; found by the drag
/// alone it was a quarter of a second of it (`what_a_stamp_costs`). In a
/// browser, which has no thread for it, they are built here.
pub(super) fn take_up(map: MapOf) -> Result<Arc<Relief>, String> {
    let relief = relief_for(map, Wanted::InHand)?;
    if relief.is_built() {
        return Ok(relief);
    }
    if super::in_browser::BROWSER {
        relief.build();
        return Ok(relief);
    }
    // Where there is no thread or no pool to be had, the stamp that wants a
    // size builds it.
    let whole = relief.clone();
    let _ = super::long_work::beside_the_window(move || whole.build());
    Ok(relief)
}

/// [`relief`], from a library of the caller's choosing.
#[cfg(test)]
pub(super) fn relief_in(library: &Library, map: MapOf) -> Result<Arc<Relief>, String> {
    let located = match map {
        MapOf::BuiltIn(_) => None,
        MapOf::Named(name) => library.locate(Kind::Vector, name),
    };
    shape_of(map, located, Wanted::InHand)
}

fn shape_of(map: MapOf, located: Option<Located>, wanted: Wanted) -> Result<Arc<Relief>, String> {
    let made = match (map, &located) {
        (MapOf::BuiltIn(kind), _) => Made::BuiltIn(kind),
        (MapOf::Named(_), Some(located)) => Made::Kept(located.hash),
        (MapOf::Named(name), None) => {
            return Err(format!("there is no map called {}", name.as_str()));
        }
    };
    let shaped = |read: &VectorMap| {
        let shape = Relief::of(read).map_err(|why| format!("{}: {why}", map.label()))?;
        Ok(Arc::new(shape))
    };
    let Some(located) = located else {
        return shapes().try_get_or_make(&made, || match map {
            MapOf::BuiltIn(kind) => shaped(&kind.map()),
            MapOf::Named(_) => unreachable!("said above"),
        });
    };
    if located.is_in_doubt(wanted) {
        shapes().remove(&made);
    }
    shapes().try_get_or_make(&made, || {
        let bytes = located.bytes_for(wanted)?;
        let shape = read_bytes(&bytes).and_then(|read| shaped(&read));
        shape.inspect_err(|_| located.refuse())
    })
}

/// Let every shape go, for the memory: each is made again when it is next
/// wanted. Says how many bytes came free: of the sizes that were built, of the
/// shapes that nobody has in hand or is building.
pub(super) fn let_go() -> usize {
    shapes().let_go(Relief::held_bytes)
}

/// The most the shapes kept may come to, what they do, and how many were ever
/// made.
#[cfg(test)]
pub(super) fn most_weight_and_made() -> (usize, usize, usize) {
    (shapes().most(), shapes().weight(), shapes().made())
}

/// Forget the shapes of the maps that were taken in: the library is read
/// again with the brushes, and what a name finds may have changed.
pub(super) fn forget_kept() {
    shapes().retain(|made| matches!(made, Made::BuiltIn(_)));
}

/// What a map file is to the picker: refused by its size before it is
/// read, on the desktop and in a browser.
const MAP: crate::files::Readable = crate::files::Readable {
    what: "a brush's map",
    filter: "OpenEXR",
    extensions: &[EXTENSION],
    most: |_| MOST_MAP_FILE,
};

/// Ask for a map file and take it in. `None` when the dialog is
/// dismissed.
pub(super) async fn pick() -> Option<Result<MapName, String>> {
    let picked = crate::files::pick("Vector displacement map", MAP).await?;
    Some(
        picked
            .map_err(|refused| refused.to_string())
            .and_then(|crate::files::Picked { name, bytes }| take_in(&name, &bytes)),
    )
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use glam::Vec3;
    use hani_core::testing::Scratch;

    use crate::app::adding::Insert;
    use crate::app::test_support;
    use crate::message::{AddMessage, Message};

    /// An OpenEXR file of `width` by `height`, each pixel from `pixel`.
    pub(crate) fn exr_of(
        width: usize,
        height: usize,
        pixel: impl Fn(usize, usize) -> (f32, f32, f32) + Sync,
    ) -> Vec<u8> {
        use exr::prelude::WritableImage;
        let image = exr::prelude::Image::from_channels(
            (width, height),
            exr::prelude::SpecificChannels::rgb(|at: exr::math::Vec2<usize>| pixel(at.x(), at.y())),
        );
        let mut bytes = std::io::Cursor::new(Vec::new());
        image.write().non_parallel().to_buffered(&mut bytes).expect("writing");
        bytes.into_inner()
    }

    /// A map taken up has its finer sizes built with no stamp asking for one,
    /// so that no drag waits for the whole of one.
    #[test]
    fn a_map_taken_up_has_every_size_built_beside() {
        let map = MapOf::BuiltIn(BuiltInMap::Horn);
        let mut app = test_support::app();
        let chosen = AddMessage::Chosen(Some(Insert::Map(map)));
        let _ = app.update(Message::Add(chosen));
        let shape = relief(map).expect("a shape");
        test_support::waited_for("the finer sizes", move || {
            while !shape.is_built() {
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
        });
    }

    /// A map file is read as it was written: red across, green up, blue
    /// out, the first row of the picture the top of the square. One that
    /// is bigger than a map may be is read smaller, and what is not a
    /// map file is said.
    #[test]
    fn a_map_is_read_from_an_openexr_file() {
        // A bump that leans: out by 0.3 in the middle, and across by the
        // pixel's own height up the picture, so that top and bottom differ.
        let bump = |x: usize, y: usize, size: usize| {
            let (u, v) = (
                x as f32 / (size - 1) as f32 * 2.0 - 1.0,
                1.0 - y as f32 / (size - 1) as f32 * 2.0,
            );
            let dome = (1.0 - (u * u + v * v) / 0.49).max(0.0);
            (0.2 * v * dome, 0.0, 0.3 * dome)
        };
        let map = read_bytes(&exr_of(65, 65, |x, y| bump(x, y, 65))).expect("a map");
        assert_eq!(map.size(), 65);
        assert!((map.sample(0.0, 0.0).z - 0.3).abs() < 0.01);
        let (high, low) = (map.sample(0.0, 0.4), map.sample(0.0, -0.4));
        assert!(
            high.x > 0.02 && low.x < -0.02,
            "the top of the picture is not the top of the square"
        );
        assert_eq!(map.sample(1.0, 1.0), Vec3::ZERO);

        let big = read_bytes(&exr_of(1100, 1100, |x, y| bump(x, y, 1100))).expect("a big map");
        assert!(big.size() <= MAX_MAP_SIZE && big.size() >= MAX_MAP_SIZE / 2, "{}", big.size());
        assert!((big.sample(0.0, 0.0).z - 0.3).abs() < 0.02);

        assert!(read_bytes(b"not a picture at all").is_err());
        assert!(read_bytes(&exr_of(2, 2, |_, _| (0.0, 0.0, 1.0))).is_err());
    }

    /// A map taken in is kept under its file's name, is there to be read
    /// again, is the one it was when taken in again, and is refused if it
    /// is no map or would hide one that comes with the application.
    #[test]
    fn a_map_taken_in_is_kept() {
        let scratch = Scratch::new("kept");
        let mut library = Library::open(scratch.join("library"));
        let bytes = exr_of(33, 33, |x, y| {
            let (u, v) = (x as f32 / 16.0 - 1.0, y as f32 / 16.0 - 1.0);
            (0.0, 0.0, 0.25 * (1.0 - (u * u + v * v) / 0.5).max(0.0))
        });
        assert!(library.labels(Kind::Vector).is_empty());
        let name = take_in_to(&mut library, "My ear (left)!.exr", &bytes).expect("a map taken in");
        assert_eq!(name.as_str(), "My ear left");
        assert_eq!(library.labels(Kind::Vector), vec![name]);
        let file = format!("{}.exr", Hash::of(&bytes).hex());
        assert!(scratch.join("library").join("items").join(file).is_file());
        forget_kept();
        let again = Library::open(scratch.join("library"));
        let shape = relief_in(&again, MapOf::Named(name)).expect("its shape");
        assert!((shape.span().1 - 0.25).abs() < 0.02);

        // Again under another name: one map, both names.
        let twice = take_in_to(&mut library, "ear copy.exr", &bytes).expect("taken in again");
        assert_eq!(twice, name);
        assert_eq!(library.labels(Kind::Vector), vec![name]);
        let copy = MapOf::Named(MapName::new("ear copy").unwrap());
        assert_eq!(relief_in(&library, copy).expect("its second name").span(), shape.span());

        assert!(
            take_in_to(&mut library, "stud.exr", &bytes).is_err(),
            "a map hid one that comes with the application"
        );
        let flat = exr_of(9, 9, |_, _| (0.0, 0.0, 0.0));
        assert!(
            take_in_to(&mut library, "flat.exr", &flat).is_err(),
            "a map that displaces nothing was taken in"
        );
        assert!(take_in_to(&mut library, "notes.exr", b"not a picture").is_err());
        assert_eq!(library.labels(Kind::Vector).len(), 1);

        let gone = MapOf::Named(MapName::new("never there").expect("a name"));
        assert!(relief_in(&library, gone).is_err());
    }

    /// A name is what a file can be called, no longer than fits, and a
    /// brush file's `map:` names a map that comes with the application
    /// before one that was taken in.
    #[test]
    fn a_map_has_a_name() {
        assert_eq!(MapName::new("  Dragon_scale-2  ").expect("a name").as_str(), "Dragon_scale-2");
        assert_eq!(MapName::new("a/b\\c:d").expect("a name").as_str(), "abcd");
        assert!(MapName::new(" ../ ").is_none());
        let long = MapName::new(&"é".repeat(40)).expect("a name");
        assert_eq!(long.as_str().chars().count(), LONGEST_NAME / 2);
        assert_eq!(MapOf::named("horn"), Some(MapOf::BuiltIn(BuiltInMap::Horn)));
        assert_eq!(MapOf::named("Ear").map(|map| map.label().to_string()), Some("Ear".to_string()));
        assert_eq!(MapOf::named("!!"), None);
    }
}
