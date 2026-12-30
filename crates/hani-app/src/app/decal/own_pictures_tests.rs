// SPDX-License-Identifier: AGPL-3.0-only

//! A picture taken in is renamed and removed with its file and its slots,
//! and a file this application did not write is left alone (issue 268).

use super::*;
use crate::app::test_support::{app_of_its_own, update};

/// An application with a picture called each of `names` taken in, by the
/// way the button takes one in.
fn with_pictures(names: &[&str]) -> (Hani, PathBuf) {
    let mut app = app_of_its_own();
    let directory = app.places.data_file("decals").expect("a data folder");
    std::fs::create_dir_all(&directory).unwrap();
    app.painting.decal.directory = Some(directory.clone());
    for (at, name) in names.iter().enumerate() {
        take_in(&mut app, name, at as u8);
    }
    (app, directory)
}

fn bytes(shade: u8) -> Vec<u8> {
    let picture = image::RgbaImage::from_pixel(3, 2, image::Rgba([shade, 90, 10, 255]));
    let mut out = std::io::Cursor::new(Vec::new());
    picture.write_to(&mut out, image::ImageFormat::Png).unwrap();
    out.into_inner()
}

fn take_in(app: &mut Hani, name: &str, shade: u8) {
    let picked = crate::files::Picked { name: format!("{name}.png"), bytes: bytes(shade) };
    let taken = taken_from(Ok(picked), app.painting.decal.directory.as_deref());
    send(app, DecalMessage::TakenIn(Some(taken)));
}

fn send(app: &mut Hani, message: DecalMessage) {
    update(app, Message::Decal(message));
}

fn files(folder: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

fn names(app: &Hani) -> Vec<&str> {
    app.painting.decal.own.iter().map(|held| held.name.as_str()).collect()
}

fn rename(app: &mut Hani, to: &str) {
    send(app, DecalMessage::NameTyped(to.to_string()));
    send(app, DecalMessage::Renamed);
}

#[test]
fn a_picture_taken_in_is_renamed_and_removed_with_its_slots() {
    let (mut app, folder) = with_pictures(&["Eagle", "Wolf"]);
    send(&mut app, DecalMessage::SlotGiven(0));
    assert_eq!(files(&folder), ["Eagle.png", "Wolf.png", "Wolf.slots"]);

    rename(&mut app, " Grey wolf ");
    assert_eq!(files(&folder), ["Eagle.png", "Grey wolf.png", "Grey wolf.slots"], "{}", app.status);
    let given = app.painting.decal.held().paints.clone();
    // It is what the next start finds, with the slots it was given, and
    // still a copy of ours.
    let next = DecalState::kept(&app.places);
    let found = next.own.iter().find(|held| held.name == "Grey wolf").expect("the picture");
    assert_eq!(found.paints, given);
    assert!(found.ours);

    send(&mut app, DecalMessage::Removed);
    assert_eq!(files(&folder), ["Eagle.png"], "{}", app.status);
    assert_eq!(names(&app), ["Eagle"]);
    assert_eq!(app.painting.decal.chosen, DecalPick::Own(0));
    send(&mut app, DecalMessage::Removed);
    assert_eq!(app.painting.decal.chosen, DecalPick::BuiltIn(BuiltInPicture::Star));
    // With nothing of one's own chosen, there is nothing to remove.
    send(&mut app, DecalMessage::Removed);
    rename(&mut app, "Sun");
    assert_eq!(app.painting.decal.held().name, "Star");
}

/// A file put there by hand is a person's own: neither moved nor deleted,
/// though the picture of it is the one chosen.
#[test]
fn a_picture_put_there_by_hand_is_left_alone() {
    let (mut app, folder) = with_pictures(&["Eagle"]);
    std::fs::write(folder.join("Mine.png"), bytes(200)).unwrap();
    // Taken in again from elsewhere, it is that file, and still theirs.
    take_in(&mut app, "Mine", 200);
    assert_eq!(app.painting.decal.held().name, "Mine");
    let places = app.places.clone();
    for app in [&mut app, &mut {
        let mut next = app_of_its_own();
        next.painting.decal = DecalState::kept(&places);
        next
    }] {
        let at = app.painting.decal.own.iter().position(|held| held.name == "Mine");
        send(app, DecalMessage::Chosen(DecalPick::Own(at.expect("the picture"))));
        send(app, DecalMessage::Removed);
        rename(app, "Yours");
        assert!(names(app).contains(&"Mine"));
    }
    assert_eq!(files(&folder), ["Eagle.png", "Mine.png"]);
    // One of ours whose file a person has since put their own in place of.
    std::fs::write(folder.join("Eagle.png"), bytes(201)).unwrap();
    let at = app.painting.decal.own.iter().position(|held| held.name == "Eagle").unwrap();
    send(&mut app, DecalMessage::Chosen(DecalPick::Own(at)));
    send(&mut app, DecalMessage::Removed);
    assert_eq!(app.status, "Eagle not removed: its file is not known to be HaniSculpt's copy");
    assert_eq!(std::fs::read(folder.join("Eagle.png")).unwrap(), bytes(201));
}

/// The next start over the same folders, with the picture `name` chosen.
fn next_start(app: &Hani, name: &str) -> Hani {
    let mut next = app_of_its_own();
    next.painting.decal = DecalState::kept(&app.places);
    choose(&mut next, name);
    next
}

fn choose(app: &mut Hani, name: &str) {
    let at = app.painting.decal.own.iter().position(|held| held.name == name);
    send(app, DecalMessage::Chosen(DecalPick::Own(at.expect("the picture"))));
}

/// The same picture put there by hand under another name is a person's own,
/// and does not make the copy any less ours.
#[test]
fn the_same_picture_under_another_name_is_not_the_copy() {
    let (app, folder) = with_pictures(&["Eagle"]);
    std::fs::write(folder.join("Mine.png"), bytes(0)).unwrap();
    let mut next = next_start(&app, "Mine");
    send(&mut next, DecalMessage::Removed);
    assert_eq!(files(&folder), ["Eagle.png", "Mine.png"]);
    choose(&mut next, "Eagle");
    send(&mut next, DecalMessage::Removed);
    assert_eq!(files(&folder), ["Mine.png"], "{}", next.status);
}

/// One picture taken in under two names is two copies, each its own to
/// rename and remove.
#[test]
fn two_copies_of_one_picture_go_one_at_a_time() {
    let (mut app, folder) = with_pictures(&[]);
    take_in(&mut app, "Eagle", 7);
    take_in(&mut app, "Hawk", 7);
    send(&mut app, DecalMessage::Removed);
    assert_eq!(files(&folder), ["Eagle.png"], "{}", app.status);
    let mut next = next_start(&app, "Eagle");
    rename(&mut next, "Kite");
    assert_eq!(files(&folder), ["Kite.png"], "{}", next.status);
    let mut last = next_start(&app, "Kite");
    send(&mut last, DecalMessage::Removed);
    assert!(files(&folder).is_empty(), "{}", last.status);
}

/// A name that is the picture's own once what it cannot hold is dropped
/// changes nothing, and the picture is still ours at the next start.
#[test]
fn a_name_that_comes_out_the_same_is_no_rename() {
    let (mut app, folder) = with_pictures(&["Eagle"]);
    let name = "Eagle";
    for typed in ["Eagle!", "Eagle.", " Eagle ", "Eagle"] {
        rename(&mut app, typed);
        let mut next = next_start(&app, name);
        assert!(next.painting.decal.own[0].ours, "{typed:?}");
        assert_eq!(files(&folder), ["Eagle.png"]);
        rename(&mut next, "Eagle");
    }
}

/// A name that differs in its capitals alone may be another file's.
#[test]
fn a_rename_in_other_capitals_is_never_over_another_file() {
    let (mut app, folder) = with_pictures(&["Wolf"]);
    std::fs::write(folder.join("wolf.png"), bytes(200)).unwrap();
    if files(&folder).len() == 1 {
        return; // The two are one name to this file system.
    }
    rename(&mut app, "wolf");
    assert_eq!(app.status, "Wolf not renamed: wolf is another picture's name");
    assert_eq!(std::fs::read(folder.join("wolf.png")).unwrap(), bytes(200));
    assert_eq!(std::fs::read(folder.join("Wolf.png")).unwrap(), bytes(0));
}

/// What the status says of a removal is what became of the files: the list
/// that cannot be written is no part of it, and a picture whose file is
/// gone takes its slots.
#[test]
fn a_removal_is_whole_whatever_is_missing() {
    let (mut app, folder) = with_pictures(&["Eagle", "Wolf"]);
    send(&mut app, DecalMessage::SlotGiven(0));
    std::fs::remove_file(folder.join("Wolf.png")).unwrap();
    send(&mut app, DecalMessage::Removed);
    assert_eq!((app.status.as_str(), files(&folder)), ("Wolf removed", vec!["Eagle.png".into()]));
    let list = folder.with_extension("taken");
    assert!(!std::fs::read_to_string(&list).unwrap().contains("Wolf"));

    send(&mut app, DecalMessage::SlotGiven(0));
    let blocked = crate::files::InTheWay::of(&list);
    send(&mut app, DecalMessage::Removed);
    assert_eq!(app.status, "Eagle removed");
    drop(blocked);
    assert!(files(&folder).is_empty());
}

#[test]
fn a_name_that_cannot_be_given_changes_nothing() {
    let (mut app, folder) = with_pictures(&["Eagle", "Wolf"]);
    for to in ["eagle", "", "  ", "?!."] {
        rename(&mut app, to);
        assert!(app.status.starts_with("Wolf not renamed: "), "{to:?}: {}", app.status);
        assert_eq!(files(&folder), ["Eagle.png", "Wolf.png"], "{to:?}");
        assert_eq!(names(&app), ["Eagle", "Wolf"]);
    }
    // Its own name in other letters is its own to take.
    rename(&mut app, "WOLF");
    assert_eq!(files(&folder), ["Eagle.png", "WOLF.png"], "{}", app.status);
}

/// In a browser no file is kept, and the picture is the run's own.
#[test]
fn with_no_folder_the_picture_goes_from_the_list() {
    let (mut app, _) = with_pictures(&[]);
    app.painting.decal.directory = None;
    take_in(&mut app, "Eagle", 4);
    rename(&mut app, "Hawk");
    assert_eq!(names(&app), ["Hawk"]);
    send(&mut app, DecalMessage::Removed);
    assert!(names(&app).is_empty());
}
