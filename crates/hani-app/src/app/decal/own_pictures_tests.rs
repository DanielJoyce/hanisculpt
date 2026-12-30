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
    assert_eq!(app.status, "Eagle not removed: its file is not one HaniSculpt wrote");
    assert_eq!(std::fs::read(folder.join("Eagle.png")).unwrap(), bytes(201));
}

#[test]
fn a_name_that_cannot_be_given_changes_nothing() {
    let (mut app, folder) = with_pictures(&["Eagle", "Wolf"]);
    for to in ["eagle", "", "  ", "../.."] {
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
