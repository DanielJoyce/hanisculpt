// SPDX-License-Identifier: AGPL-3.0-only

//! When a setting is written (issue 451): each test drives the application by
//! its messages, in folders of its own, says what time it is, and reads back
//! what the folders hold.

use super::super::lighting::{LightingMessage, LightingState};
use super::super::test_support::{app_of_its_own, app_over, update};
use super::*;
use crate::message::{LensMessage, MeasureMessage, Message, PenMessage};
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
    app.status = Status::told("something since");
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
        app.status = Status::told(offer);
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
    app.status = Status::told("something since");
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

/// Due, and written or tried.
fn when_due(app: &mut Hani) {
    let due = app.settings_due().expect("nothing is to be written");
    app.keep_what_is_still(due);
}

const OFFER: &str = "an autosave from a previous session is in File > Recover";

/// Once a write is kept, what said that they were not goes, and the line it
/// was put after stays.
#[test]
fn a_write_kept_at_last_leaves_the_line_there_was() {
    let mut app = app_of_its_own();
    let path = in_the_way(&app);
    app.status = Status::told(OFFER);
    update(&mut app, step(51.0));
    when_due(&mut app);
    assert!(app.status.contains("settings not kept: "), "{}", app.status);
    // Said again to a person who sets another, in words of its own.
    update(&mut app, Message::Lens(LensMessage::Perspective(false)));
    assert!(app.status.starts_with("settings not kept: "), "{}", app.status);
    std::fs::remove_dir(&path).expect("the folder goes");
    when_due(&mut app);
    assert_eq!(app.status.words(), OFFER);
}

/// With a tool's prompt in the bar, a write that fails is seen all the same,
/// after what an action had said there; and that is back once one is kept.
#[test]
fn a_write_that_fails_under_a_prompt_is_seen() {
    let mut app = app_of_its_own();
    let path = in_the_way(&app);
    update(&mut app, Message::Measure(MeasureMessage::Armed(true)));
    app.say(Status::told("nothing was set down"));
    update(&mut app, step(51.0));
    when_due(&mut app);
    let (shown, is_the_line) = app.status_shown();
    assert!(is_the_line, "the prompt hides it: {shown}");
    assert!(shown.starts_with("nothing was set down; settings not kept: "), "{shown}");
    std::fs::remove_dir(&path).expect("the folder goes");
    when_due(&mut app);
    assert_eq!(app.status_shown(), ("nothing was set down", true));
}

/// So is the line that a press has taken off the bar for its gesture.
#[test]
fn a_write_that_fails_in_a_gesture_keeps_the_line_the_press_covered() {
    let mut app = app_of_its_own();
    in_the_way(&app);
    update(&mut app, Message::Measure(MeasureMessage::Armed(true)));
    app.status = Status::told(OFFER);
    update(&mut app, step(51.0));
    app.unsay_at_a_press();
    assert!(app.status.is_none(), "the press took nothing off the bar");
    when_due(&mut app);
    assert!(app.status.starts_with(OFFER), "the line went: {}", app.status);
}

/// A file with no `format` line that comes while the application runs is set
/// aside by the timer's write, and that is said after the line there is; and
/// it is said too where the write that follows fails.
#[test]
fn a_file_set_aside_while_it_runs_is_said() {
    let aside = "settings.conf had no format line and is kept as settings-unreadable-1.conf";
    let mut app = app_of_its_own();
    let path = app.places.config_file("settings.conf").expect("a settings folder");
    std::fs::create_dir_all(path.parent().expect("a folder")).expect("its folder");
    std::fs::write(&path, "dock.width = 400\n").expect("the file");
    app.status = Status::told(OFFER);
    update(&mut app, step(51.0));
    when_due(&mut app);
    assert_eq!(app.status.words(), format!("{OFFER}; {aside}"));

    let mut app = app_of_its_own();
    let settings = app.places.config_file("settings.conf").expect("a settings folder");
    let pen = app.places.config_file("pen.conf").expect("a settings folder");
    std::fs::create_dir_all(&pen).expect("a folder in the way");
    std::fs::write(&settings, "dock.width = 400\n").expect("the file");
    update(&mut app, Message::Lens(LensMessage::FieldOfView(51.0)));
    update(&mut app, Message::Pen(PenMessage::Pressure(false)));
    assert!(app.status.contains(aside), "{}", app.status);
    assert!(app.status.contains("settings not kept: "), "{}", app.status);
}

/// Each file's failure is said, once: one that the start told of hides no
/// other's, and is not told again because another file was kept.
#[test]
fn each_file_s_failure_is_said_once() {
    let app = app_of_its_own();
    in_the_way(&app);
    let mut app = app_over(app.places.clone());
    assert!(app.status.contains("settings not read: "), "{}", app.status);
    let pen = app.places.config_file("pen.conf").expect("a settings folder");
    let curve = |curve| Message::Pen(PenMessage::Curve(curve));
    app.status = Status::told(OFFER);
    // pen.conf is kept, settings.conf is not and was told of.
    update(&mut app, curve(1.5));
    update(&mut app, Message::Lens(LensMessage::FieldOfView(51.0)));
    when_due(&mut app);
    // Nor at the next try, though pen.conf has been kept since.
    when_due(&mut app);
    assert_eq!(app.status.words(), OFFER, "settings.conf was told of twice");
    // And now pen.conf fails.
    std::fs::remove_file(&pen).expect("pen.conf was kept");
    std::fs::create_dir_all(&pen).expect("a folder in the way");
    update(&mut app, curve(1.7));
    when_due(&mut app);
    assert!(app.status.starts_with(OFFER), "{}", app.status);
    assert_eq!(app.status.matches("pen.conf").count(), 1, "{}", app.status);
}

/// Where the window was left is on the disk once it has been still.
#[test]
fn the_window_s_place_is_written_once_still() {
    use super::super::window_place::WindowPlace;
    use crate::settings::WINDOW;
    let mut app = app_of_its_own();
    let size = iced::Size::new(1111.0, 777.0);
    app.settings.set(&WINDOW, Some(WindowPlace { size, at: None, maximized: false }));
    update(&mut app, Message::Frame);
    when_due(&mut app);
    let kept = Settings::load(&app.places).get(&WINDOW).expect("a place");
    assert_eq!(kept.size, size);
}
