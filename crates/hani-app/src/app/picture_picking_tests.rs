// SPDX-License-Identifier: AGPL-3.0-only

//! The three that pick a picture (a reference plane, a brush, a decal) say
//! a picture refused by `files::pick_picture`, or by `files::decoded`, the
//! one way it is worded there (issue 433), by their messages.

use super::test_support::*;
use super::*;
use crate::files::{MOST_PICTURE_BYTES, Picked, PictureRefused};
use crate::message::{DecalMessage, ReferenceMessage, StudioMessage};

/// A picture over the most, refused.
fn refused() -> PictureRefused {
    PictureRefused::TooLarge {
        name: "Moon.png".into(),
        bytes: 80 * 1024 * 1024,
        most: MOST_PICTURE_BYTES,
    }
}

/// A refusal reaches the status line in its own words from each of the
/// three, after what was being done: the reference plane and the decal
/// with the same words, the brush as a stamp it could not be.
#[test]
fn a_refused_picture_is_said_one_way_wherever_it_was_picked() {
    let said = refused().to_string();
    let mut app = app();

    let onto = hani_core::reference::Plane::Front;
    let taken = super::references::taken_from(Err(refused()));
    update(&mut app, Message::Reference(ReferenceMessage::Loaded(onto, Some(taken))));
    assert_eq!(app.status, format!("could not read the picture: {said}"));

    app.status.clear();
    let taken = super::decal::taken_from(Err(refused()), None);
    update(&mut app, Message::Decal(DecalMessage::TakenIn(Some(taken))));
    assert_eq!(app.status, format!("could not read the picture: {said}"));

    app.status.clear();
    let why = super::brush_pictures::taken_from(Err(refused())).expect_err("refused");
    update(&mut app, Message::Studio(StudioMessage::StampImageLoaded(Some(Err(why)))));
    assert_eq!(app.status, format!("that picture cannot be a stamp: {said}"));
}

/// A file read whole that is not a picture is said by each of the three
/// under the file's name, with the same words after what was being done.
#[test]
fn a_file_that_is_not_a_picture_is_named_wherever_it_was_picked() {
    let picked = || Ok(Picked { name: "Moon.png".into(), bytes: b"not a picture".to_vec() });
    let mut app = app();

    let onto = hani_core::reference::Plane::Front;
    let taken = super::references::taken_from(picked());
    update(&mut app, Message::Reference(ReferenceMessage::Loaded(onto, Some(taken))));
    let reference = app.status.strip_prefix("could not read the picture: ").map(str::to_string);

    app.status.clear();
    let taken = super::decal::taken_from(picked(), None);
    update(&mut app, Message::Decal(DecalMessage::TakenIn(Some(taken))));
    let decal = app.status.strip_prefix("could not read the picture: ").map(str::to_string);

    app.status.clear();
    let why = super::brush_pictures::taken_from(picked()).expect_err("not a picture");
    update(&mut app, Message::Studio(StudioMessage::StampImageLoaded(Some(Err(why)))));
    let stamp = app.status.strip_prefix("that picture cannot be a stamp: ").map(str::to_string);

    let reference = reference.expect("the reference's status");
    assert!(reference.starts_with("Moon.png: "), "{reference}");
    assert_eq!(decal.as_deref(), Some(reference.as_str()));
    assert_eq!(stamp.as_deref(), Some(reference.as_str()));
}
