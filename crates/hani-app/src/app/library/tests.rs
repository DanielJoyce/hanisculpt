// SPDX-License-Identifier: AGPL-3.0-only

//! The library's tests: what taking in, renaming and removing do to the
//! index and the files, whatever is done in whatever order; the move from
//! the folders used before, on worked fixtures; and what it costs a start.
//!
//! Every one of them keeps its library in a directory of its own under the
//! system's temporary directory, or holds it for the session: none reads or
//! writes the user's data directory.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use proptest::prelude::*;

use super::index::tests::a_name;
use super::moving::{Moved, OldFolder, interrupt_after};
use super::*;
use crate::app::presets::{Presets, StampOf};
use hani_core::testing::Scratch;

/// Where a test's library is, in its own folder.
trait LibraryIn {
    fn library(&self) -> PathBuf;
}

impl LibraryIn for Scratch {
    fn library(&self) -> PathBuf {
        self.join("library")
    }
}

fn name(text: &str) -> MapName {
    MapName::new(text).expect("a name")
}

/// A grey picture, its pixels from `seed`, so that two seeds are two
/// pictures.
fn png(seed: u8) -> Vec<u8> {
    let picture = image::GrayImage::from_fn(12, 12, |x, y| {
        image::Luma([(x as u8).wrapping_mul(seed).wrapping_add(y as u8 ^ seed)])
    });
    let mut bytes = Vec::new();
    image::DynamicImage::ImageLuma8(picture)
        .write_to(&mut std::io::Cursor::new(&mut bytes), image::ImageFormat::Png)
        .expect("a png writes");
    bytes
}

/// A map file: a dome out of the square, `height` tall.
fn exr(height: f32) -> Vec<u8> {
    use exr::prelude::WritableImage;
    let image = exr::prelude::Image::from_channels(
        (17, 17),
        exr::prelude::SpecificChannels::rgb(|at: exr::math::Vec2<usize>| {
            let (u, v) = (at.x() as f32 / 8.0 - 1.0, at.y() as f32 / 8.0 - 1.0);
            (0.0f32, 0.0f32, height * (1.0 - (u * u + v * v) / 0.5).max(0.0))
        }),
    );
    let mut bytes = std::io::Cursor::new(Vec::new());
    image.write().non_parallel().to_buffered(&mut bytes).expect("writing");
    bytes.into_inner()
}

fn hash_of_name(library: &Library, kind: Kind, text: &str) -> Option<Hash> {
    library.find(kind, name(text)).map(|item| item.hash)
}

// --- any bytes, any names, any order ---------------------------------------

proptest! {
    /// The same bytes taken in any number of times under any names are one
    /// item, listed once under the first name, and every one of those names
    /// finds it: held for the session and kept in a directory alike.
    #[test]
    fn the_same_bytes_are_one_item_under_every_name(
        bytes in proptest::collection::vec(any::<u8>(), 1..64),
        names in proptest::collection::vec(a_name(), 1..6),
        kept in any::<bool>(),
    ) {
        let names: Vec<MapName> =
            names.into_iter().filter(|name| refused(Kind::Height, name.as_str()).is_none()).collect();
        prop_assume!(!names.is_empty());
        let scratch = Scratch::new("same");
        let mut library =
            if kept { Library::open(scratch.library()) } else { Library::session() };
        let hash = Hash::of(&bytes);
        for (at, name) in names.iter().enumerate() {
            let taken = library.take_in(Kind::Height, *name, &bytes, "png").expect("taken in");
            prop_assert_eq!(taken.hash, hash);
            prop_assert_eq!(taken.new, at == 0);
            prop_assert_eq!(taken.label, names[0]);
        }
        prop_assert_eq!(library.index.items.len(), 1);
        prop_assert_eq!(library.labels(Kind::Height), vec![names[0]]);
        for name in &names {
            prop_assert_eq!(library.find(Kind::Height, *name).map(|item| item.hash), Some(hash));
        }
        prop_assert_eq!(library.agrees(), Ok(()));
        if kept {
            let again = Library::open(scratch.library());
            prop_assert_eq!(&again.index, &library.index);
        }
    }

    /// A name that is one of the names of what comes with the application,
    /// however it is written, is refused for taking in, for a rename either
    /// way and for removing, and changes nothing.
    #[test]
    fn a_built_in_name_is_refused(
        which in 0..10usize,
        capitals in proptest::collection::vec(any::<bool>(), 8),
    ) {
        let (kind, label) = match which {
            0..6 => (Kind::Height, BuiltIn::ALL[which].label()),
            6 => (Kind::Height, crate::app::brush_pictures::IN_HAND),
            _ => (Kind::Vector, BuiltInMap::ALL[which - 7].label()),
        };
        let written: String = label
            .chars()
            .zip(capitals.iter().cycle())
            .map(|(letter, up)| if *up { letter.to_ascii_uppercase() } else { letter.to_ascii_lowercase() })
            .collect();
        let refused_name = name(&written);
        let mut library = Library::session();
        library.take_in(kind, name("Mine"), b"mine", "png").expect("taken in");
        let before = library.index.clone();
        prop_assert!(library.take_in(kind, refused_name, b"other", "png").is_err());
        prop_assert!(library.rename(kind, name("Mine"), refused_name).is_err());
        prop_assert!(library.rename(kind, refused_name, name("Yours")).is_err());
        prop_assert_eq!(&library.index, &before);
    }
}

/// One thing done to a library.
#[derive(Debug, Clone)]
enum Done {
    TakeIn { kind: usize, name: usize, bytes: usize },
    Rename { kind: usize, from: usize, to: usize },
}

/// Few names and few files, so that they meet.
const NAMES: [&str; 5] = ["Ash", "Birch", "Cedar", "Dogwood", "Elm"];
const KINDS: [Kind; 2] = [Kind::Height, Kind::Vector];

fn blob(at: usize) -> Vec<u8> {
    format!("the bytes of blob {at}").into_bytes()
}

fn a_deed() -> impl Strategy<Value = Done> {
    prop_oneof![
        3 => (0..2usize, 0..NAMES.len(), 0..4usize)
            .prop_map(|(kind, name, bytes)| Done::TakeIn { kind, name, bytes }),
        1 => (0..2usize, 0..NAMES.len(), 0..NAMES.len())
            .prop_map(|(kind, from, to)| Done::Rename { kind, from, to }),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 64, ..ProptestConfig::default() })]

    /// Whatever is taken in and renamed, in whatever order, the
    /// index and the files agree (no item without its file, no file
    /// without its item), the index on disk is the one in hand, and each
    /// name finds what a plain model of names and bytes says it does.
    #[test]
    fn the_index_and_the_files_agree_whatever_is_done(
        deeds in proptest::collection::vec(a_deed(), 1..24),
    ) {
        let scratch = Scratch::new("deeds");
        let mut library = Library::open(scratch.library());
        // The model: which bytes each name of a kind finds, and the kind
        // each of the bytes was taken in as.
        let mut finds: HashMap<(usize, usize), usize> = HashMap::new();
        let kind_of = |finds: &HashMap<(usize, usize), usize>, bytes: usize| {
            finds.iter().find(|(_, held)| **held == bytes).map(|((kind, _), _)| *kind)
        };
        for deed in &deeds {
            let done = match *deed {
                Done::TakeIn { kind, name: at, bytes } => {
                    let result =
                        library.take_in(KINDS[kind], name(NAMES[at]), &blob(bytes), "bin");
                    let expected = kind_of(&finds, bytes).is_none_or(|was| was == kind);
                    if expected {
                        finds.insert((kind, at), bytes);
                    }
                    (result.is_ok(), expected)
                }
                Done::Rename { kind, from, to } => {
                    let result = library.rename(KINDS[kind], name(NAMES[from]), name(NAMES[to]));
                    let expected = match (finds.get(&(kind, from)), finds.get(&(kind, to))) {
                        (Some(a), Some(b)) => a == b,
                        (Some(_), None) => true,
                        (None, _) => false,
                    };
                    if expected {
                        finds.insert((kind, to), finds[&(kind, from)]);
                    }
                    (result.is_ok(), expected)
                }
            };
            prop_assert_eq!(done.0, done.1, "{:?} did not do what the model says", deed);
            prop_assert_eq!(library.agrees(), Ok(()), "after {:?}", deed);
            prop_assert_eq!(&Library::open(scratch.library()).index, &library.index);
            for (kind, kind_now) in KINDS.iter().enumerate() {
                for (at, text) in NAMES.iter().enumerate() {
                    let wanted = finds.get(&(kind, at)).map(|bytes| Hash::of(&blob(*bytes)));
                    prop_assert_eq!(hash_of_name(&library, *kind_now, text), wanted, "{} after {:?}", text, deed);
                }
            }
            let held: std::collections::HashSet<usize> = finds.values().copied().collect();
            prop_assert_eq!(library.index.items.len(), held.len());
        }
    }
}

// --- worked fixtures -------------------------------------------------------

/// Renaming keeps the old name finding the item, so a brush that named it
/// still does, and lists it under the new one; a name another item has is
/// not taken by a rename.
#[test]
fn a_renamed_item_is_found_by_both_names() {
    let mut library = Library::session();
    library.take_in(Kind::Height, name("Bark"), b"bark", "png").unwrap();
    library.take_in(Kind::Height, name("Moss"), b"moss", "png").unwrap();
    library.rename(Kind::Height, name("Bark"), name("Oak bark")).unwrap();
    assert_eq!(library.labels(Kind::Height), vec![name("Moss"), name("Oak bark")]);
    assert_eq!(hash_of_name(&library, Kind::Height, "Bark"), Some(Hash::of(b"bark")));
    assert!(library.rename(Kind::Height, name("Oak bark"), name("Moss")).is_err());
    assert!(library.rename(Kind::Height, name("Nothing"), name("Something")).is_err());
    // A map may have a picture's name: one name to a kind.
    library.take_in(Kind::Vector, name("Moss"), b"moss map", "exr").unwrap();
    assert_eq!(hash_of_name(&library, Kind::Vector, "Moss"), Some(Hash::of(b"moss map")));
    assert_eq!(hash_of_name(&library, Kind::Height, "Moss"), Some(Hash::of(b"moss")));
}

/// Two windows of the application open at once: each change re-reads the
/// index, so neither loses what the other took in.
#[test]
fn two_libraries_on_one_directory_keep_both() {
    let scratch = Scratch::new("windows");
    let mut one = Library::open(scratch.library());
    let mut two = Library::open(scratch.library());
    one.take_in(Kind::Height, name("From one"), b"one", "png").unwrap();
    two.take_in(Kind::Height, name("From two"), b"two", "png").unwrap();
    let after = Library::open(scratch.library());
    assert_eq!(after.labels(Kind::Height), vec![name("From one"), name("From two")]);
    assert_eq!(after.agrees(), Ok(()));
}

/// A file longer than a browser's hash can count is refused unread, and one
/// that long is not taken in on the desktop to be missing there (issue 494).
#[test]
fn a_file_too_long_to_hash_in_a_browser_is_refused() {
    let mut library = Library::session();
    // Never written to, so no memory is had for it.
    let bytes = vec![0; crate::sha256::MOST_IN_A_BROWSER as usize + 1];
    let refused = library.take_in(Kind::Shape, name("Long"), &bytes, "stl");
    assert!(refused.is_err_and(|why| why.contains("Long")));
    assert_eq!(library.index.items.len(), 0);
}

/// An index written by a later build is read and not written over.
#[test]
fn a_later_index_is_read_and_not_changed() {
    let scratch = Scratch::new("later");
    std::fs::create_dir_all(scratch.library()).unwrap();
    let hash = Hash::of(b"later");
    let text = format!(
        "format = 2\nitem = {}\nkind = height\nname = Later\nextension = png\nshiny = yes\n",
        hash.hex()
    );
    std::fs::write(scratch.library().join(INDEX), &text).unwrap();
    let mut library = Library::open(scratch.library());
    assert_eq!(hash_of_name(&library, Kind::Height, "Later"), Some(hash));
    assert!(library.take_in(Kind::Height, name("Now"), b"now", "png").is_err());
    assert_eq!(std::fs::read_to_string(scratch.library().join(INDEX)).unwrap(), text);
}

/// What an interruption leaves, a file nothing names, is swept at the
/// start once it is an hour old; a file of an item, one not old enough,
/// and one that is not the library's own spelling, stay. (One half written
/// is a part of the one writer's: `files/replacing/tests.rs`.)
#[test]
fn what_an_interruption_left_is_swept_once_it_is_old() {
    let scratch = Scratch::new("sweep");
    let mut library = Library::open(scratch.library());
    library.take_in(Kind::Height, name("Kept"), b"kept", "png").unwrap();
    let items = scratch.library().join(ITEMS);
    let old = std::time::SystemTime::now() - std::time::Duration::from_secs(2 * 60 * 60);
    let write = |file: &str, aged: bool| {
        let path = items.join(file);
        std::fs::write(&path, file).unwrap();
        if aged {
            std::fs::File::options().write(true).open(&path).unwrap().set_modified(old).unwrap();
        }
        path
    };
    let orphan = write(&format!("{}.png", Hash::of(b"orphan").hex()), true);
    let young = write(&format!("{}.png", Hash::of(b"young").hex()), false);
    let theirs = write("readme.txt", true);
    let kept = items.join(format!("{}.png", Hash::of(b"kept").hex()));
    std::fs::File::options().write(true).open(&kept).unwrap().set_modified(old).unwrap();
    let _ = Library::open(scratch.library());
    assert!(!orphan.exists(), "a file nothing names was kept");
    assert!(young.exists() && theirs.exists() && kept.exists());
}

/// An item whose file cannot be written is not taken in: the index kept is
/// as it was, byte for byte, and nothing is left among the items
/// (issue 477).
#[test]
fn an_item_that_cannot_be_written_leaves_the_library_as_it_was() {
    let scratch = Scratch::new("write-fails");
    let mut library = Library::open(scratch.library());
    library.take_in(Kind::Height, name("Kept"), &png(1), "png").unwrap();
    let index = std::fs::read(scratch.library().join(INDEX)).unwrap();
    let items = scratch.library().join(ITEMS);

    // A part is named for the thread and not the file, so any name in the
    // folder of items blocks the next one written there.
    let blocked = crate::files::InTheWay::of(&items.join("any"));
    let refused = library.take_in(Kind::Height, name("New"), &png(2), "png");
    assert!(refused.is_err(), "an item was taken in that could not be written");
    assert_eq!(std::fs::read(scratch.library().join(INDEX)).unwrap(), index);
    drop(blocked);
    assert_eq!(crate::files::parts_in(&items), Vec::<String>::new());
    assert_eq!(Library::open(scratch.library()).index, library.index);
}

/// An item's file changed on the disk is not handed out as the item, nor what
/// is read from it kept under the item's hash; taken in again, from its bytes
/// or from a file, it is put right, though it was as long.
#[test]
fn a_file_changed_on_the_disk_is_not_the_item() {
    use crate::app::{brush_pictures, maps};
    let scratch = Scratch::new("changed");
    let mut library = Library::open(scratch.library());
    let items = [
        (Kind::Height, "Lichen", "png", png(3), png(4)),
        (Kind::Vector, "Fold", "exr", exr(0.5), exr(0.7)),
        (Kind::Colour, "Long", "png", vec![1; 3 << 20], vec![2; 3 << 20]),
    ];
    for (kind, called, extension, was, now) in items {
        library.take_in(kind, name(called), &was, extension).unwrap();
        let located = library.locate(kind, name(called)).unwrap();
        assert_eq!(&*located.bytes().unwrap(), &was[..]);
        let Where::File(path) = &located.at else { panic!("it is in a file") };
        std::fs::write(path, &now).unwrap();
        let why = located.bytes().unwrap_err();
        assert_eq!(why, format!("{}: changed on the disk since it was taken in", path.display()));
        match kind {
            Kind::Height => assert_eq!(brush_pictures::found_in(&library, name(called)), Err(why)),
            Kind::Vector => {
                let shape = maps::relief_in(&library, maps::MapOf::Named(name(called)));
                assert_eq!(shape.err(), Some(why));
            }
            _ => {}
        }
        library.take_in(kind, name(called), &was, extension).unwrap();
        assert_eq!(&*located.bytes().expect("put right"), &was[..]);

        std::fs::write(path, &now).unwrap();
        let from = scratch.join("was");
        std::fs::write(&from, &was).unwrap();
        library
            .keep(kind, name(called), located.hash, extension, Source::File(&from))
            .expect("taken in from a file");
        assert_eq!(&*located.bytes().expect("put right from a file"), &was[..]);
    }
}

/// A view has the bytes of a file as they are, however many, and they are
/// hashed after it. Until then they are not to be taken in hand; found to be
/// others, or not to be had, no view is given them again until the item is
/// taken in.
#[test]
fn what_a_view_reads_is_hashed_after_it() {
    let scratch = Scratch::new("a-view-reads");
    let mut library = Library::open(scratch.library());
    let (was, now) = (vec![1; 3 << 20], vec![2; 3 << 20]);
    library.take_in(Kind::Height, name("Long"), &was, "png").unwrap();
    let located = library.locate(Kind::Height, name("Long")).unwrap();
    let Where::File(path) = &located.at else { panic!("it is in a file") };
    let doubted = || [Wanted::InHand, Wanted::ByAView].map(|wanted| located.is_in_doubt(wanted));

    assert_eq!(&*located.bytes_for(Wanted::ByAView).unwrap(), &was[..]);
    library.doubts.wait();
    assert_eq!(doubted(), [false, false], "it is what was taken in");

    std::fs::write(path, &now).unwrap();
    assert_eq!(&*located.bytes_for(Wanted::ByAView).unwrap(), &now[..]);
    library.doubts.wait();
    assert_eq!(doubted(), [true, true]);
    assert_eq!(library.to_show(Kind::Height, name("Long")), None);
    std::fs::write(path, &was).unwrap();
    assert!(located.bytes_for(Wanted::ByAView).is_err(), "a view tries a refused file again");
    library.take_in(Kind::Height, name("Long"), &was, "png").unwrap();
    assert_eq!(doubted(), [false, false]);
    assert!(library.to_show(Kind::Height, name("Long")).is_some_and(|it| it.hash == located.hash));

    std::fs::remove_file(path).unwrap();
    assert!(located.bytes_for(Wanted::ByAView).is_err());
    assert_eq!(doubted(), [true, true], "every view looks for a file that is gone");
}

/// The files a view reads wait to be hashed as paths: none of their bytes are
/// kept for it, however many files there are.
#[test]
fn what_waits_to_be_hashed_holds_no_file() {
    let scratch = Scratch::new("what-waits");
    let mut library = Library::open(scratch.library());
    library.doubts.hash_nothing();
    let mut read = Vec::new();
    for which in 0..24_u8 {
        let called = name(&format!("Many {which}"));
        library.take_in(Kind::Height, called, &[which; 1000], "png").unwrap();
        let located = library.locate(Kind::Height, called).unwrap();
        read.push((located.bytes_for(Wanted::ByAView).unwrap(), located));
    }
    let held = read.iter().filter(|(bytes, _)| Arc::strong_count(bytes) > 1);
    assert_eq!(held.map(|(bytes, _)| bytes.len()).sum::<usize>(), 0, "bytes held");
    let doubted = || read.iter().filter(|(_, it)| it.is_in_doubt(Wanted::InHand)).count();
    assert_eq!(doubted(), 24);
    library.doubts.hash_now();
    assert_eq!(doubted(), 0);
}

/// The folders used before, with a brush file naming what is in them.
struct Before {
    scratch: Scratch,
    pictures: PathBuf,
    maps: PathBuf,
}

impl Before {
    fn new(name: &str) -> Self {
        let scratch = Scratch::new(name);
        let (pictures, maps) = (scratch.join("brush-pictures"), scratch.join("maps"));
        std::fs::create_dir_all(&pictures).unwrap();
        std::fs::create_dir_all(&maps).unwrap();
        let put =
            |at: &Path, file: &str, bytes: &[u8]| std::fs::write(at.join(file), bytes).unwrap();
        // Two files of one picture; a JPEG of the first's name, which the
        // store never read; a picture with the name of one that comes with
        // the application; and a file that is no picture at all.
        put(&pictures, "Brick.png", &png(3));
        put(&pictures, "Brick copy.png", &png(3));
        put(&pictures, "Brick.jpg", &png(5));
        put(&pictures, "Moss.jpeg", &png(7));
        put(&pictures, "Rivet.png", &png(9));
        put(&pictures, "notes.txt", b"not a picture");
        // Two files of one map, one with a built-in map's name, and one
        // the store would not have read for its name (it read `Ear.exr`).
        put(&maps, "Ear.exr", &exr(0.25));
        put(&maps, "Ear twin.exr", &exr(0.25));
        put(&maps, "Horn.exr", &exr(0.5));
        put(&maps, "Ear!.exr", &exr(0.75));
        Self { scratch, pictures, maps }
    }

    fn library(&self) -> Library {
        Library::open(self.scratch.library()).with_old(vec![
            OldFolder::pictures(self.pictures.clone()),
            OldFolder::maps(self.maps.clone()),
        ])
    }

    /// Every file of the folders used before, and its bytes.
    fn left(&self) -> Vec<(PathBuf, Vec<u8>)> {
        let mut files: Vec<(PathBuf, Vec<u8>)> = [&self.pictures, &self.maps]
            .into_iter()
            .flat_map(|folder| std::fs::read_dir(folder).unwrap())
            .map(|entry| {
                let path = entry.unwrap().path();
                let bytes = std::fs::read(&path).unwrap();
                (path, bytes)
            })
            .collect();
        files.sort();
        files
    }

    fn index_text(&self) -> String {
        std::fs::read_to_string(self.scratch.library().join(INDEX)).unwrap_or_default()
    }
}

/// Brushes kept before the library, naming what was in the two folders.
const BRUSHES: &str = "Bricks = stamp:Brick\n\
                       Copied = tip:Brick copy\n\
                       Mossy = stamp:Moss\n\
                       Ear = add:Map, map:Ear\n\
                       Twin = add:Map, map:Ear twin\n";

/// Every name a brush file names, and the item it finds.
fn what_the_brushes_find(library: &Library) -> Vec<(String, Option<Hash>)> {
    Presets::of_lines(BRUSHES)
        .list
        .iter()
        .map(|brush| {
            let picture = brush.stamp.map(|(picture, _)| picture).or(brush.tip);
            let found = match (picture, brush.add.map(|setup| setup.what)) {
                (Some(StampOf::Own(name)), _) => {
                    library.find(Kind::Height, name).map(|item| item.hash)
                }
                (_, Some(crate::app::adding::Kind::Map(crate::app::maps::MapOf::Named(name)))) => {
                    library.find(Kind::Vector, name).map(|item| item.hash)
                }
                _ => None,
            };
            (brush.name.clone(), found)
        })
        .collect()
}

/// What each brush of [`BRUSHES`] should find after the move, in the
/// order of their names.
fn what_they_should_find() -> Vec<(String, Option<Hash>)> {
    vec![
        ("Bricks".to_string(), Some(Hash::of(&png(3)))),
        ("Copied".to_string(), Some(Hash::of(&png(3)))),
        ("Ear".to_string(), Some(Hash::of(&exr(0.25)))),
        ("Mossy".to_string(), Some(Hash::of(&png(7)))),
        ("Twin".to_string(), Some(Hash::of(&exr(0.25)))),
    ]
}

/// The move from the two folders: duplicates folded, each name a brush
/// file uses finding its item, a file no brush could have found passed
/// over, nothing of the folders changed, and nothing done the second time
/// but a look at each file.
#[test]
fn the_folders_used_before_are_taken_in() {
    let before = Before::new("move");
    let left = before.left();
    let mut library = before.library();
    let moved = library.take_in_old();
    assert_eq!(moved, Moved { taken: 5, as_before: 0, passed_over: 4 });
    assert_eq!(library.index.items.len(), 3, "{:#?}", library.index.items);
    assert_eq!(library.agrees(), Ok(()));
    assert_eq!(what_the_brushes_find(&library), what_they_should_find());
    // Listed once each, under the name the picker listed first.
    assert_eq!(library.labels(Kind::Height), vec![name("Brick"), name("Moss")]);
    assert_eq!(library.labels(Kind::Vector), vec![name("Ear")]);
    // The PNG a brush naming Brick was given, and not the JPEG.
    let (label, alpha) =
        crate::app::brush_pictures::found_in(&library, name("Brick copy")).expect("it reads");
    assert_eq!(label, name("Brick"));
    assert_eq!(*alpha, crate::app::brush_pictures::decode("three.png", &png(3)).unwrap());
    let shape =
        crate::app::maps::relief_in(&library, crate::app::maps::MapOf::Named(name("Ear twin")))
            .expect("the map reads");
    assert!((shape.span().1 - 0.25).abs() < 0.02);
    assert_eq!(before.left(), left, "the folders used before were changed");

    // The next start: nothing to do.
    let index = before.index_text();
    let mut again = before.library();
    assert_eq!(again.take_in_old(), Moved { taken: 0, as_before: 9, passed_over: 0 });
    assert_eq!(before.index_text(), index);

    // A picture put in the old folder the old way is picked up.
    std::fs::write(before.pictures.join("Lichen.png"), png(11)).unwrap();
    let mut later = before.library();
    assert_eq!(later.take_in_old(), Moved { taken: 1, as_before: 9, passed_over: 0 });
    assert_eq!(hash_of_name(&later, Kind::Height, "Lichen"), Some(Hash::of(&png(11))));

    // One changed in the old folder is what its name means now, and the
    // picture it was, named by nothing else, goes.
    std::fs::write(before.pictures.join("Moss.jpeg"), png(13)).unwrap();
    let mut changed = before.library();
    assert_eq!(changed.take_in_old().taken, 1);
    assert_eq!(hash_of_name(&changed, Kind::Height, "Moss"), Some(Hash::of(&png(13))));
    assert!(changed.index.by_hash(Hash::of(&png(7))).is_none());
    assert_eq!(changed.agrees(), Ok(()));
}

/// A name taken in by hand after the move is not taken back by the old
/// folder's file of that name, which has not changed.
#[test]
fn a_name_taken_in_since_is_not_taken_back() {
    let before = Before::new("since");
    before.library().take_in_old();
    let mut library = before.library();
    library.take_in(Kind::Height, name("Brick"), &png(21), "png").unwrap();
    let mut again = before.library();
    again.take_in_old();
    assert_eq!(hash_of_name(&again, Kind::Height, "Brick"), Some(Hash::of(&png(21))));
    assert_eq!(hash_of_name(&again, Kind::Height, "Brick copy"), Some(Hash::of(&png(3))));
}

/// Stopped between two files, as a crash would stop it, the move leaves
/// files the index does not name yet; the next start ends where one move
/// would have, and the index and the files agree.
#[test]
fn a_move_interrupted_between_two_files_ends_as_one_would() {
    let whole = Before::new("whole");
    whole.library().take_in_old();

    let before = Before::new("interrupted");
    interrupt_after(Some(1));
    before.library().take_in_old();
    interrupt_after(None);
    assert!(!before.scratch.library().join(INDEX).exists(), "a stopped move wrote the index");
    let items = std::fs::read_dir(before.scratch.library().join(ITEMS)).unwrap().count();
    assert_eq!(items, 1, "it did not stop after the first file");
    let mut library = before.library();
    library.take_in_old();
    assert_eq!(before.index_text(), whole.index_text());
    assert_eq!(library.agrees(), Ok(()));
    assert_eq!(what_the_brushes_find(&library), what_they_should_find());

    // And between the index and the note: the note lost, the move done
    // again, and nothing changed.
    std::fs::remove_file(before.scratch.library().join("taken-in.conf")).unwrap();
    let mut again = before.library();
    assert_eq!(again.take_in_old().taken, 5);
    assert_eq!(before.index_text(), whole.index_text());
    assert_eq!(again.agrees(), Ok(()));
}

/// Held for the session, as in a browser and in the tests that drive the
/// application: the move is the same, and nothing is written anywhere.
#[test]
fn a_library_held_for_the_session_takes_in_the_same() {
    let before = Before::new("session");
    let mut library = Library::session().with_old(vec![
        OldFolder::pictures(before.pictures.clone()),
        OldFolder::maps(before.maps.clone()),
    ]);
    assert_eq!(library.take_in_old(), Moved { taken: 5, as_before: 0, passed_over: 4 });
    assert_eq!(library.agrees(), Ok(()));
    assert_eq!(what_the_brushes_find(&library), what_they_should_find());
    assert!(!before.scratch.library().exists(), "a library held for the session wrote");
    assert_eq!(library.take_in_old(), Moved { taken: 0, as_before: 9, passed_over: 0 });
}

// --- what it costs ---------------------------------------------------------

/// What the library costs a start: opening it and taking in the folders
/// used before, the first time (every file hashed and copied) and after
/// (nothing new). Run with
///
/// ```text
/// cargo test --release -p hani-app -- --ignored --nocapture what_the_library_costs_a_start
/// ```
#[test]
#[ignore = "a measurement, not a test"]
fn what_the_library_costs_a_start() {
    let scratch = Scratch::new("cost");
    let (pictures, maps) = (scratch.join("brush-pictures"), scratch.join("maps"));
    std::fs::create_dir_all(&pictures).unwrap();
    std::fs::create_dir_all(&maps).unwrap();
    // 300 pictures of 256 pixels a side, a tenth of them the same as
    // another, and 100 maps of 65.
    let mut bytes_in = 0;
    for at in 0..300u32 {
        let seed = if at % 10 == 9 { at - 1 } else { at };
        let picture = image::GrayImage::from_fn(256, 256, |x, y| {
            image::Luma([((x * 7 + y * 13 + seed * 31) % 251) as u8])
        });
        let mut bytes = Vec::new();
        image::DynamicImage::ImageLuma8(picture)
            .write_to(&mut std::io::Cursor::new(&mut bytes), image::ImageFormat::Png)
            .unwrap();
        bytes_in += bytes.len();
        std::fs::write(pictures.join(format!("picture {at}.png")), bytes).unwrap();
    }
    for at in 0..100u32 {
        use exr::prelude::WritableImage;
        let image = exr::prelude::Image::from_channels(
            (65, 65),
            exr::prelude::SpecificChannels::rgb(|p: exr::math::Vec2<usize>| {
                (0.0f32, (p.x() * p.y()) as f32 * 1e-4, at as f32 * 1e-3)
            }),
        );
        let mut bytes = std::io::Cursor::new(Vec::new());
        image.write().non_parallel().to_buffered(&mut bytes).unwrap();
        bytes_in += bytes.get_ref().len();
        std::fs::write(maps.join(format!("map {at}.exr")), bytes.into_inner()).unwrap();
    }
    let start = || {
        let started = std::time::Instant::now();
        let mut library = Library::open(scratch.library())
            .with_old(vec![OldFolder::pictures(pictures.clone()), OldFolder::maps(maps.clone())]);
        let opened = started.elapsed().as_secs_f64() * 1000.0;
        let moved = library.take_in_old();
        (started.elapsed().as_secs_f64() * 1000.0, moved, library.index.items.len(), opened)
    };
    let (first, moved, items, _) = start();
    println!(
        "the first start: {first:.1} ms, {} files taken in ({:.1} MB) as {items} items",
        moved.taken,
        bytes_in as f64 / 1e6
    );
    let runs: Vec<(f64, f64)> = (0..9).map(|_| start()).map(|run| (run.0, run.3)).collect();
    let median = |mut times: Vec<f64>| {
        times.sort_by(f64::total_cmp);
        times[4]
    };
    println!(
        "a start after, nothing new: median {:.2} ms of 9, of which opening the library {:.2} ms",
        median(runs.iter().map(|run| run.0).collect()),
        median(runs.iter().map(|run| run.1).collect()),
    );
    // What the two stores did at the start before the library: list their
    // folders, by name.
    let mut listed: Vec<f64> = (0..9)
        .map(|_| {
            let started = std::time::Instant::now();
            let names: Vec<MapName> = [&pictures, &maps]
                .into_iter()
                .flat_map(|folder| std::fs::read_dir(folder).unwrap())
                .filter_map(Result::ok)
                .filter_map(|entry| MapName::new(&entry.path().file_stem()?.to_string_lossy()))
                .collect();
            assert_eq!(names.len(), 400);
            started.elapsed().as_secs_f64() * 1000.0
        })
        .collect();
    listed.sort_by(f64::total_cmp);
    println!("the two folders listed, as before the library: median {:.2} ms of 9", listed[4]);
    let text = std::fs::read_to_string(scratch.library().join(INDEX)).unwrap();
    let parse: Vec<f64> = (0..9)
        .map(|_| {
            let started = std::time::Instant::now();
            let index = index::Index::read(&text);
            assert_eq!(index.items.len(), items);
            started.elapsed().as_secs_f64() * 1000.0
        })
        .collect();
    let note: Vec<f64> = (0..9)
        .map(|_| {
            let started = std::time::Instant::now();
            drop(moving::Note::read_from(&scratch.library()));
            started.elapsed().as_secs_f64() * 1000.0
        })
        .collect();
    println!(
        "of which the index read from its text: {:.2} ms ({} bytes); the note read: {:.2} ms",
        median(parse),
        text.len(),
        median(note)
    );
    let started = std::time::Instant::now();
    let none = Library::open(scratch.join("empty"));
    drop(none);
    println!("opening no library at all: {:.3} ms", started.elapsed().as_secs_f64() * 1000.0);
    // What it costs to check a file as it is read.
    for long in [1 << 20, 128 << 20] {
        let bytes: Vec<u8> = (0..long).map(|at| (at * 31 % 251) as u8).collect();
        let took = (0..9).map(|_| {
            let started = std::time::Instant::now();
            assert_ne!(Hash::of(&bytes), Hash::of(b"another"));
            started.elapsed().as_secs_f64() * 1000.0
        });
        println!("{} MiB hashed: median {:.2} ms of 9", long >> 20, median(took.collect()));
    }
}
