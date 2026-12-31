// SPDX-License-Identifier: AGPL-3.0-only

//! The three that pick a picture (a reference plane, a brush, a decal) say
//! a picture refused by `files::pick`, or by `files::decoded`, the one way
//! a refused file is worded there (issues 433, 498), by their messages.

use super::test_support::*;
use super::*;
use crate::files::tests::png_declaring;
use crate::files::{MOST_PICTURE_BYTES, Picked, Refused};
use crate::message::{DecalMessage, ReferenceMessage, StudioMessage};

/// A picture over the most, refused.
fn refused() -> Refused {
    Refused::TooLarge {
        name: "Moon.png".into(),
        bytes: 80 * 1024 * 1024,
        most: MOST_PICTURE_BYTES,
        what: "a picture",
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

    app.status = Status::default();
    let taken = super::decal::taken_from(Err(refused()), None);
    update(&mut app, Message::Decal(DecalMessage::TakenIn(Some(taken))));
    assert_eq!(app.status, format!("could not read the picture: {said}"));

    app.status = Status::default();
    let why = super::brush_pictures::taken_from(Err(refused())).expect_err("refused");
    update(&mut app, Message::Studio(StudioMessage::StampImageLoaded(Some(Err(why)))));
    assert_eq!(app.status, format!("that picture cannot be a stamp: {said}"));
}

/// What each of the three says of a picked file, after what was being
/// done, with those words taken off: the same from all three.
fn said_by_each(picked: impl Fn() -> Result<Picked, Refused>) -> String {
    let mut app = app();

    let onto = hani_core::reference::Plane::Front;
    let taken = super::references::taken_from(picked());
    update(&mut app, Message::Reference(ReferenceMessage::Loaded(onto, Some(taken))));
    let reference = app.status.strip_prefix("could not read the picture: ").map(str::to_string);

    app.status = Status::default();
    let taken = super::decal::taken_from(picked(), None);
    update(&mut app, Message::Decal(DecalMessage::TakenIn(Some(taken))));
    let decal = app.status.strip_prefix("could not read the picture: ").map(str::to_string);

    app.status = Status::default();
    let why = super::brush_pictures::taken_from(picked()).expect_err("refused");
    update(&mut app, Message::Studio(StudioMessage::StampImageLoaded(Some(Err(why)))));
    let stamp = app.status.strip_prefix("that picture cannot be a stamp: ").map(str::to_string);

    let reference = reference.expect("the reference's status");
    assert_eq!(decal.as_deref(), Some(reference.as_str()));
    assert_eq!(stamp.as_deref(), Some(reference.as_str()));
    reference
}

/// A file read whole that is not a picture is said by each of the three
/// under the file's name, with the same words after what was being done.
#[test]
fn a_file_that_is_not_a_picture_is_named_wherever_it_was_picked() {
    let said =
        said_by_each(|| Ok(Picked { name: "Moon.png".into(), bytes: b"not a picture".to_vec() }));
    assert!(said.starts_with("Moon.png: "), "{said}");
}

/// A small file that declares a picture larger than a picture may be is
/// refused by its header by each of the three, in the same words, and no
/// pixel of it is decoded: 8000 by 8000 at sixteen bits of four channels
/// would be 512,000,000 bytes (arithmetic), where the file is under a
/// hundred.
#[test]
fn a_picture_declared_too_large_is_refused_by_its_header_wherever_it_was_picked() {
    let bytes = png_declaring(8000, 8000, 16, 6);
    assert!(bytes.len() < 100, "{}", bytes.len());
    let said = said_by_each(|| Ok(Picked { name: "Deep.png".into(), bytes: bytes.clone() }));
    assert_eq!(said, "Deep.png is 488.3 MB decoded, over the 256.0 MB a picture may be");

    let wide = png_declaring(100_000, 2, 8, 6);
    let said = said_by_each(|| Ok(Picked { name: "Wide.png".into(), bytes: wide.clone() }));
    assert_eq!(said, "Wide.png is 100000 by 2 pixels, over the 8192 a side a picture may be");
}

/// A file named with a line break and at length is shown on the status
/// line clean and shortened, by each of the three.
#[test]
fn a_refused_file_is_named_clean_wherever_it_was_picked() {
    let name = format!("Moon\n{}.png", "o".repeat(100));
    let said = said_by_each(|| Ok(Picked { name: name.clone(), bytes: b"not a picture".to_vec() }));
    let (shown, _) = said.split_once(": ").expect("a name and why");
    assert_eq!(shown, crate::files::shown(&name));
    assert!(!shown.contains('\n') && shown.chars().count() <= crate::files::MOST_SHOWN, "{shown}");
}

/// A picture taken in, on a reference plane and as a decal, under a long
/// name with a line break and a paragraph separator in it, is named on the
/// status line clean and shortened, as a refused one is.
#[test]
fn a_picture_taken_in_is_named_clean_on_the_status_line() {
    let stem = format!("Moon\u{2029}line\n{}", "o".repeat(200));
    let name = format!("{stem}.png");
    let mut bytes = std::io::Cursor::new(Vec::new());
    image::RgbaImage::from_pixel(3, 2, image::Rgba([0, 90, 0, 255]))
        .write_to(&mut bytes, image::ImageFormat::Png)
        .expect("a test picture");
    let picked = || Ok(Picked { name: name.clone(), bytes: bytes.get_ref().clone() });
    let clean = |said: &str| {
        let unseen = ['\n', '\u{2029}'];
        let long =
            said.chars().count() > crate::files::MOST_SHOWN + "took in , in its own colours".len();
        assert!(!said.contains(unseen) && !long, "{said:?}");
    };
    let mut app = app();

    let onto = hani_core::reference::Plane::Front;
    let taken = super::references::taken_from(picked());
    update(&mut app, Message::Reference(ReferenceMessage::Loaded(onto, Some(taken))));
    assert_eq!(app.status, format!("{} on the front plane", crate::files::shown(&name)));
    clean(&app.status);

    app.status = Status::default();
    let taken = super::decal::taken_from(picked(), None);
    update(&mut app, Message::Decal(DecalMessage::TakenIn(Some(taken))));
    assert!(
        app.status.starts_with(&format!("took in {}, ", crate::files::shown(&stem))),
        "{}",
        app.status
    );
    clean(&app.status);
}
