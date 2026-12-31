// SPDX-License-Identifier: AGPL-3.0-only

//! When a setting is written (issue 451): each test drives the application by
//! its messages, in folders of its own, says what time it is, and reads back
//! what the folders hold.

use super::super::lighting::{LightingMessage, LightingState};
use super::super::test_support::{app_of_its_own, app_over, update};
use super::*;
use crate::message::{LensMessage, Message};
use crate::settings::{DOCK_WIDTH, FIELD_OF_VIEW, PERSPECTIVE, Settings};

/// What the field of view's slider sends for a step, held or by an arrow key
/// (`ui.rs`): the step, and its release owed.
fn step(degrees: f32) -> Message {
    Message::FieldSet(
        "view.field_of_view".into(),
        Box::new(Message::Lens(LensMessage::FieldOfView(degrees))),
        crate::ui::Release::Owed(Box::new(Message::Lens(LensMessage::Kept))),
    )
}

fn kept(app: &Hani) -> f32 {
    Settings::load(&app.places).get(&FIELD_OF_VIEW)
}

/// The settings file, and a folder of its name in place of it, which no write
/// goes over.
fn in_the_way(app: &Hani) -> std::path::PathBuf {
    let path = app.places.config_file("settings.conf").expect("a settings folder");
    std::fs::remove_file(&path).ok();
    std::fs::create_dir_all(&path).expect("a folder in the way");
    path
}

/// A number stepped by the arrow keys is on the disk once it has been still,
/// with nothing else done and no close; each step puts it off, and it is not
/// written before.
#[test]
fn a_number_stepped_by_key_is_written_once_still() {
    let mut app = app_of_its_own();
    update(&mut app, step(50.0));
    let first = app.settings_due().expect("nothing is to be written");
    update(&mut app, step(51.0));
    let due = app.settings_due().expect("nothing is to be written");
    assert!(due > first, "the second step did not put it off");
    app.keep_what_is_still(first);
    assert_ne!(kept(&app), 51.0, "written while it was changing");
    app.keep_what_is_still(due);
    assert_eq!(kept(&app), 51.0, "it is not on the disk");
    assert_eq!(app.settings_due(), None, "it is to be written again");
}

/// Its time reaches the timer, so that a window drawing nothing writes it.
#[test]
fn the_timer_is_set_for_it() {
    let mut app = app_of_its_own();
    app.thumbnails = false;
    update(&mut app, step(51.0));
    let due = app.settings_due().expect("nothing is to be written");
    assert!(app.next_due().is_some_and(|next| next <= due), "nothing wakes the window for it");
}

/// Written while its slider is held, it is not let go: what the release owes
/// is owed still.
#[test]
fn a_slider_held_still_is_written_and_stays_held() {
    let mut app = app_of_its_own();
    update(&mut app, step(51.0));
    let due = app.settings_due().expect("nothing is to be written");
    app.keep_what_is_still(due);
    assert_eq!(kept(&app), 51.0);
    assert!(!app.owed.is_empty(), "the write let the slider go");
}

/// A change finished as it is made is written then, and waits for nothing.
#[test]
fn a_choice_is_written_as_it_is_made() {
    let mut app = app_of_its_own();
    update(&mut app, Message::Lens(LensMessage::Perspective(false)));
    assert!(!Settings::load(&app.places).get(&PERSPECTIVE), "it is not on the disk");
    assert_eq!(app.settings_due(), None, "it is to be written again");
}

/// A write that fails is said once and tried again, over nothing said since;
/// and once it is kept, the settings are on the disk.
#[test]
fn a_write_that_fails_is_said_once_and_tried_again() {
    let mut app = app_of_its_own();
    let path = in_the_way(&app);
    update(&mut app, step(51.0));
    let due = app.settings_due().expect("nothing is to be written");
    app.keep_what_is_still(due);
    assert!(app.status.starts_with("settings not kept: "), "it was not said: {}", app.status);
    let again = app.settings_due().expect("it is given up");
    assert!(again > due + Duration::from_secs(20), "tried again at once");
    app.status = crate::app::status::Status::told("something since");
    app.keep_what_is_still(again);
    assert_eq!(app.status.words(), "something since", "said again over it");
    std::fs::remove_dir(&path).expect("the folder goes");
    let last = app.settings_due().expect("it is given up");
    app.keep_what_is_still(last);
    assert_eq!(kept(&app), 51.0, "it was not tried again");
    assert_eq!(app.settings_due(), None);
    assert_eq!(app.status.words(), "something since");
}

/// A write nobody asked for takes no line away: where the start has said that
/// the file was not read it adds nothing, and else what it says of its failing
/// goes after the line there is. A setting chosen by hand says it again.
#[test]
fn a_write_by_the_timer_takes_no_line_away() {
    let offer = "an autosave from a previous session is in File > Recover";
    for unread in [true, false] {
        let app = app_of_its_own();
        let path = in_the_way(&app);
        if !unread {
            std::fs::remove_dir(&path).expect("the folder goes");
        }
        let mut app = app_over(app.places.clone());
        assert_eq!(app.status.contains("settings not read: "), unread, "{}", app.status);
        in_the_way(&app);
        app.status = crate::app::status::Status::told(offer);
        update(&mut app, step(51.0));
        let due = app.settings_due().expect("nothing is to be written");
        app.keep_what_is_still(due);
        assert!(app.status.starts_with(offer), "the line went: {}", app.status);
        assert_eq!(app.status.contains("settings not kept: "), !unread, "{}", app.status);
        update(&mut app, Message::Lens(LensMessage::Perspective(false)));
        assert!(app.status.starts_with("settings not kept: "), "{}", app.status);
    }
}

/// The lights go by the same rule: a write that fails is tried again, and said
/// once.
#[test]
fn the_lights_are_tried_again() {
    let mut app = app_of_its_own();
    let path = app.places.config_file("lighting.conf").expect("a settings folder");
    std::fs::create_dir_all(&path).expect("a folder in the way");
    update(&mut app, Message::Lighting(LightingMessage::Global(0.7)));
    let due = app.lighting_due().expect("nothing is to be written");
    app.keep_what_is_still(due);
    assert!(app.status.is_a_refusal(), "it was not said: {}", app.status);
    let again = app.lighting_due().expect("it is given up");
    app.status = crate::app::status::Status::told("something since");
    app.keep_what_is_still(again);
    assert_eq!(app.status.words(), "something since", "said again over it");
    std::fs::remove_dir(&path).expect("the folder goes");
    let last = app.lighting_due().expect("it is given up");
    app.keep_what_is_still(last);
    assert_eq!(LightingState::kept(&app.places).setting, app.lighting.setting);
    assert_eq!(app.lighting_due(), None);
}

/// The start says on the status line what was not read of the settings, and
/// what was set aside; an ordinary start says nothing of them.
#[test]
fn the_start_says_what_was_not_read() {
    let app = app_of_its_own();
    let path = app.places.config_file("settings.conf").expect("a settings folder");
    std::fs::create_dir_all(path.parent().expect("a folder")).expect("its folder");
    for (text, words) in [
        ("format = 1\ndock.width = 400\n", None),
        ("format = 2\ndock.width = 400\n", Some("a format this version does not know")),
        ("dock.width = 400\n", Some("kept as settings-unreadable-1.conf")),
    ] {
        std::fs::write(&path, text).expect("the file");
        let app = app_over(app.places.clone());
        match words {
            Some(words) => {
                assert!(app.status.contains(words), "{text:?}: {}", app.status);
                assert!(app.status.is_a_refusal());
                assert_eq!(app.settings.get(&DOCK_WIDTH), *DOCK_WIDTH.default());
            }
            None => assert!(!app.status.contains("settings"), "{text:?}: {}", app.status),
        }
    }
}
