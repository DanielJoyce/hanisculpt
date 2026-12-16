// SPDX-License-Identifier: AGPL-3.0-only

//! The three that pick a picture (a reference plane, a brush, a decal) say
//! a picture refused by `files::pick_picture` the one way it is worded
//! there (issue 433), by their messages.

use super::test_support::*;
use super::*;
use crate::files::{MOST_PICTURE_BYTES, PictureRefused};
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
