// SPDX-License-Identifier: AGPL-3.0-only
//! A picture taken in for a decal is copied whole into the user's own and
//! never takes the place of another (issue 423), in a folder of the test's
//! own.

use super::*;
use crate::paths::Places;

/// The test's own pictures folder, made, and a folder of the test's own to
/// take pictures in from.
fn folders() -> (PathBuf, PathBuf) {
    let places = Places::of_this_test();
    let kept = places.data_file("decals").expect("a test's data folder");
    let from = places.data_file("from").expect("a test's data folder");
    for folder in [&kept, &from] {
        std::fs::create_dir_all(folder).expect("a test folder");
    }
    (kept, from)
}

/// A PNG of one colour at `path`.
fn png(path: &Path, colour: [u8; 4]) {
    image::RgbaImage::from_pixel(3, 2, image::Rgba(colour)).save(path).expect("a test picture");
}

/// The picture file at `path` as the picker gives it: its name and bytes.
fn picked(path: &Path) -> Result<crate::files::Picked, crate::files::Refused> {
    let name = path.file_name().expect("a file name").to_string_lossy().into_owned();
    Ok(crate::files::Picked { name, bytes: std::fs::read(path).expect("the source") })
}

fn files(folder: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(folder)
        .expect("the folder")
        .map(|entry| entry.expect("an entry").file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

/// A different picture of a name already kept is kept beside it, with a
/// number after its name, and the one kept before is as it was.
#[test]
fn a_picture_of_a_name_kept_is_kept_beside_it() {
    let (kept, from) = folders();
    png(&kept.join("Aquila.png"), [200, 0, 0, 255]);
    let before = std::fs::read(kept.join("Aquila.png")).expect("the kept picture");
    png(&from.join("Aquila.png"), [0, 0, 200, 255]);
    let taken = taken_from(picked(&from.join("Aquila.png")), Some(&kept)).expect("read");
    assert_eq!(taken.name, "Aquila 2");
    assert!(taken.kept.is_ok(), "{:?}", taken.kept);
    assert_eq!(std::fs::read(kept.join("Aquila.png")).expect("the kept picture"), before);
    assert_eq!(
        std::fs::read(kept.join("Aquila 2.png")).expect("the new picture"),
        std::fs::read(from.join("Aquila.png")).expect("the source"),
    );
    // A name of another case is the same name on macOS and Windows.
    png(&from.join("AQUILA.png"), [0, 200, 0, 255]);
    let taken = taken_from(picked(&from.join("AQUILA.png")), Some(&kept)).expect("read");
    assert_eq!(taken.name, "AQUILA 3");
    assert_eq!(files(&kept), ["AQUILA 3.png", "Aquila 2.png", "Aquila.png"]);
}

/// The same picture taken in again is the one kept, under its name, and
/// nothing is written.
#[test]
fn the_same_picture_taken_in_again_is_the_one_kept() {
    let (kept, from) = folders();
    png(&from.join("Eagle.png"), [10, 20, 30, 255]);
    assert_eq!(
        taken_from(picked(&from.join("Eagle.png")), Some(&kept)).expect("read").name,
        "Eagle"
    );
    std::fs::write(kept.join("Eagle.slots"), "slot = 1\n").expect("a slot file");
    let taken = taken_from(picked(&from.join("Eagle.png")), Some(&kept)).expect("read");
    assert_eq!(taken.name, "Eagle");
    assert!(taken.kept.is_ok());
    assert_eq!(files(&kept), ["Eagle.png", "Eagle.slots"]);
}

/// A copy that fails is said, the picture is still taken in for the
/// session, and nothing is left half written.
#[test]
fn a_copy_that_fails_is_said() {
    let (kept, from) = folders();
    png(&from.join("Wolf.png"), [90, 90, 90, 255]);
    // Where the copy would be written whole before it is put in place.
    std::fs::create_dir_all(crate::files::part_of(&kept.join("Wolf.png")))
        .expect("a folder in the way");
    let taken = taken_from(picked(&from.join("Wolf.png")), Some(&kept)).expect("read");
    let why = taken.kept.clone().expect_err("the copy did not fail");
    assert!(why.starts_with("Wolf.png: "), "{why}");
    assert!(!kept.join("Wolf.png").exists(), "a copy that failed was left");

    let mut app = Hani::with_tablet(crate::tablet::Tablet::inert());
    drop(app.update(Message::Decal(DecalMessage::TakenIn(Some(Ok(taken))))));
    assert!(app.status.starts_with("took in Wolf, not kept: Wolf.png: "), "{}", app.status);
    assert_eq!(app.painting.decal.held().name, "Wolf");
}

/// A picture whose copy fails is still named apart from the pictures kept:
/// the kept one of its name stays on the list with its slots, and the new
/// one is not given them.
#[test]
fn a_copy_that_fails_does_not_take_a_kept_pictures_name() {
    let (kept, from) = folders();
    png(&kept.join("Wolf.png"), [200, 0, 0, 255]);
    std::fs::write(kept.join("Wolf.slots"), "slot = 1\n").expect("a slot file");
    png(&from.join("Wolf.png"), [90, 90, 90, 255]);
    std::fs::create_dir_all(crate::files::part_of(&kept.join("Wolf 2.png")))
        .expect("a folder in the way");
    let taken = taken_from(picked(&from.join("Wolf.png")), Some(&kept)).expect("read");
    assert_eq!(taken.name, "Wolf 2");
    assert!(taken.kept.is_err(), "the copy did not fail");

    let mut app = Hani::with_tablet(crate::tablet::Tablet::inert());
    drop(app.update(Message::Decal(DecalMessage::TakenIn(Some(Ok(taken))))));
    let own: Vec<&str> = app.painting.decal.own.iter().map(|held| held.name.as_str()).collect();
    assert_eq!(own, ["Wolf", "Wolf 2"]);
    assert_eq!(std::fs::read_to_string(kept.join("Wolf.slots")).unwrap(), "slot = 1\n");
}

/// A picture picked in a browser, which gives a name and bytes and no path,
/// and keeps nothing, goes on as a decal under its name (issue 433). The
/// picker gave an empty path there before, and reading it failed.
#[test]
fn a_picture_picked_with_no_path_and_nowhere_to_keep_it_goes_on() {
    let mut bytes = std::io::Cursor::new(Vec::new());
    image::RgbaImage::from_pixel(3, 2, image::Rgba([0, 90, 0, 255]))
        .write_to(&mut bytes, image::ImageFormat::Png)
        .expect("a test picture");
    let picked = crate::files::Picked { name: "Aquila.png".into(), bytes: bytes.into_inner() };
    let taken = taken_from(Ok(picked), None).expect("a picture with no path is read");
    assert_eq!((taken.name.as_str(), taken.kept.clone()), ("Aquila", Ok(())));

    let mut app = Hani::with_tablet(crate::tablet::Tablet::inert());
    app.painting.decal.directory = None;
    drop(app.update(Message::Decal(DecalMessage::TakenIn(Some(Ok(taken))))));
    assert_eq!(app.painting.decal.held().name, "Aquila");
    assert!(app.status.starts_with("took in Aquila"), "{}", app.status);
}

/// A picture whose name begins with a dot is kept as any other is: the
/// next of the same name and other pixels is kept beside it under a number,
/// and the first is as it was, and on the list (issue 498). The names kept
/// were listed without the files whose names begin with a dot, so the
/// second was written over the first.
#[test]
fn a_picture_named_with_a_dot_first_is_not_written_over_by_the_next() {
    let (kept, from) = folders();
    png(&from.join(".x.png"), [200, 0, 0, 255]);
    let first = taken_from(picked(&from.join(".x.png")), Some(&kept)).expect("read");
    assert_eq!((first.name.as_str(), first.kept.clone()), (".x", Ok(())));
    let before = std::fs::read(kept.join(".x.png")).expect("the kept picture");

    png(&from.join(".x.png"), [0, 0, 200, 255]);
    let second = taken_from(picked(&from.join(".x.png")), Some(&kept)).expect("read");
    assert_eq!((second.name.as_str(), second.kept.clone()), (".x 2", Ok(())));
    assert_eq!(files(&kept), [".x 2.png", ".x.png"]);
    assert_eq!(std::fs::read(kept.join(".x.png")).expect("the kept picture"), before);

    let own: Vec<String> = load_all(kept).into_iter().map(|held| held.name).collect();
    assert_eq!(own, [".x", ".x 2"]);
}
