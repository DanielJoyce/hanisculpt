// SPDX-License-Identifier: AGPL-3.0-only

//! When a setting is written (issue 451): each test drives the application by
//! its messages, in folders of its own, says what time it is, and reads back
//! what the folders hold.

use super::super::lighting::{LightingMessage, LightingState};
use super::super::pressing::{Screen, stands_down};
use super::super::status::Status;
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

/// Due, and written or tried.
fn when_due(app: &mut Hani) {
    let due = app.settings_due().expect("nothing is to be written");
    app.keep_what_is_still(due);
}

fn beside(app: &Hani) -> String {
    app.said_beside().unwrap_or_default()
}

const OFFER: &str = "an autosave from a previous session is in File > Recover";

/// A write that fails is said once, beside the line and never in it, and tried
/// again; an action that says something after it is what it goes for.
#[test]
fn a_write_that_fails_is_said_once_and_tried_again() {
    let mut app = app_of_its_own();
    let path = in_the_way(&app);
    app.status = Status::told(OFFER);
    update(&mut app, step(51.0));
    let due = app.settings_due().expect("nothing is to be written");
    app.keep_what_is_still(due);
    assert!(beside(&app).starts_with("settings not kept: "), "it was not said: {}", beside(&app));
    assert_eq!(app.status.words(), OFFER, "the line went");
    let again = app.settings_due().expect("it is given up");
    assert!(again > due + Duration::from_secs(20), "tried again at once");
    app.keep_what_is_still(again);
    assert_eq!(beside(&app).matches("settings.conf").count(), 1, "{}", beside(&app));
    update(&mut app, Message::Undo);
    assert_ne!(app.status.words(), OFFER, "the undo said nothing");
    assert_eq!(beside(&app), "", "it is there for good");
    when_due(&mut app);
    assert_eq!(beside(&app), "", "said again");
    std::fs::remove_dir(&path).expect("the folder goes");
    when_due(&mut app);
    assert_eq!(kept(&app), 51.0, "it was not tried again");
    assert_eq!(app.settings_due(), None);
}

/// Where the start has said that the file was not read, the timer's write says
/// nothing of it. A setting chosen by hand says it on the line.
#[test]
fn what_the_start_told_is_not_told_again() {
    let app = app_of_its_own();
    in_the_way(&app);
    let mut app = app_over(app.places.clone());
    assert!(app.status.contains("settings not read: "), "{}", app.status);
    update(&mut app, step(51.0));
    when_due(&mut app);
    assert_eq!(beside(&app), "");
    update(&mut app, Message::Lens(LensMessage::Perspective(false)));
    assert!(app.status.starts_with("settings not kept: "), "{}", app.status);
}

/// The store and the lights fail together and are kept together: each is said,
/// and then neither, and the line there was is there throughout.
#[test]
fn what_is_kept_at_last_is_no_longer_said() {
    let mut app = app_of_its_own();
    let settings = in_the_way(&app);
    let lights = app.places.config_file("lighting.conf").expect("a settings folder");
    std::fs::create_dir_all(&lights).expect("a folder in the way");
    app.status = Status::told(OFFER);
    update(&mut app, Message::Lighting(LightingMessage::Global(0.7)));
    update(&mut app, Message::Lens(LensMessage::FieldOfView(51.0)));
    let due = app.settings_due().max(app.lighting_due()).expect("nothing is to be written");
    app.status = Status::told(OFFER);
    app.keep_what_is_still(due);
    assert!(beside(&app).contains("settings not kept: "), "{}", beside(&app));
    assert!(beside(&app).contains("the lighting"), "{}", beside(&app));
    // One file kept takes its own words off and no other's.
    std::fs::remove_dir(&lights).expect("the folder goes");
    let due = app.settings_due().max(app.lighting_due()).expect("it is given up");
    app.keep_what_is_still(due);
    assert_eq!(LightingState::kept(&app.places).setting, app.lighting.setting);
    assert_eq!(app.lighting_due(), None);
    assert!(beside(&app).contains("settings not kept: "), "{}", beside(&app));
    assert!(!beside(&app).contains("the lighting"), "{}", beside(&app));
    std::fs::remove_dir(&settings).expect("the folder goes");
    when_due(&mut app);
    assert_eq!(beside(&app), "");
    assert_eq!(app.status.words(), OFFER);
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

/// What is said to a person on the line is not said beside it as well.
#[test]
fn a_failure_is_said_in_one_place() {
    let mut app = app_of_its_own();
    in_the_way(&app);
    app.settings.set(&FIELD_OF_VIEW, 51.0);
    update(&mut app, Message::Frame);
    when_due(&mut app);
    assert!(beside(&app).contains("settings.conf"), "{}", beside(&app));
    app.settings.set(&PERSPECTIVE, false);
    app.keep_settings();
    assert!(app.status.contains("settings.conf"), "{}", app.status);
    assert_eq!(beside(&app), "");
}

/// What a person was told on the line goes too once it is kept, a file at a
/// time: where the line is shown, and where a press has taken it off the bar.
#[test]
fn the_line_a_person_was_told_goes_once_it_is_kept() {
    for covered in [false, true] {
        let mut app = app_of_its_own();
        let settings = in_the_way(&app);
        let pen = app.places.config_file("pen.conf").expect("a settings folder");
        std::fs::create_dir_all(&pen).expect("a folder in the way");
        update(&mut app, Message::Measure(MeasureMessage::Armed(true)));
        app.settings.set(&FIELD_OF_VIEW, 51.0);
        update(&mut app, Message::Pen(PenMessage::Tilt(false)));
        for file in ["settings.conf", "pen.conf"] {
            assert_eq!(app.status.matches(file).count(), 1, "{file}: {}", app.status);
        }
        if covered {
            app.unsay_at_a_press();
            assert!(app.status.is_none(), "the press took nothing off the bar");
        }
        let line = |app: &mut Hani| {
            // As the end of the gesture puts it back.
            update(app, Message::Frame);
            app.status.words().to_string()
        };
        std::fs::remove_dir(&settings).expect("the folder goes");
        when_due(&mut app);
        let now = line(&mut app);
        assert!(now.contains("pen.conf") && !now.contains("settings.conf"), "{covered}: {now}");
        if covered {
            app.unsay_at_a_press();
        }
        std::fs::remove_dir(&pen).expect("the folder goes");
        when_due(&mut app);
        assert_eq!(line(&mut app), "", "covered {covered}");
    }
}

/// A file with no `format` line that comes while the application runs is set
/// aside by the next write, and that is said beside the line: by the timer's,
/// by a person's, and where the write of another file fails.
#[test]
fn a_file_set_aside_while_it_runs_is_said() {
    let aside = "settings.conf had no format line and is kept as settings-unreadable-1.conf";
    for (by_hand, fails) in [(false, false), (true, false), (true, true)] {
        let mut app = app_of_its_own();
        let settings = app.places.config_file("settings.conf").expect("a settings folder");
        let pen = app.places.config_file("pen.conf").expect("a settings folder");
        std::fs::create_dir_all(settings.parent().expect("a folder")).expect("its folder");
        std::fs::write(&settings, "dock.width = 400\n").expect("the file");
        if fails {
            std::fs::create_dir_all(&pen).expect("a folder in the way");
        }
        app.status = Status::told(OFFER);
        app.settings.set(&FIELD_OF_VIEW, 51.0);
        update(&mut app, Message::Frame);
        if by_hand {
            update(&mut app, Message::Pen(PenMessage::Tilt(false)));
        } else {
            when_due(&mut app);
        }
        assert_eq!(beside(&app), aside, "by hand {by_hand}, fails {fails}");
        assert_eq!(app.status.words() == OFFER, !fails, "{}", app.status);
    }
}

/// Each file's failure is said, once: one that the start told of hides no
/// other's, and is not told again because another file was kept.
#[test]
fn each_file_s_failure_is_said_once() {
    let app = app_of_its_own();
    in_the_way(&app);
    let mut app = app_over(app.places.clone());
    let pen = app.places.config_file("pen.conf").expect("a settings folder");
    let curve = |curve| Message::Pen(PenMessage::Curve(curve));
    // pen.conf is kept, settings.conf is not and was told of.
    update(&mut app, curve(1.5));
    update(&mut app, Message::Lens(LensMessage::FieldOfView(51.0)));
    when_due(&mut app);
    // Nor at the next try, though pen.conf has been kept since.
    when_due(&mut app);
    assert_eq!(beside(&app), "", "settings.conf was told of twice");
    // And now pen.conf fails.
    std::fs::remove_file(&pen).expect("pen.conf was kept");
    std::fs::create_dir_all(&pen).expect("a folder in the way");
    update(&mut app, curve(1.7));
    when_due(&mut app);
    assert!(beside(&app).contains("pen.conf"), "{}", beside(&app));
    assert!(!beside(&app).contains("settings.conf"), "{}", beside(&app));
}

/// What goes wrong inside an action that says something of its own is not
/// taken for what that action's words replace.
#[test]
fn what_comes_beside_the_line_in_an_action_outlives_it() {
    let mut app = app_of_its_own();
    app.as_an_action(|app| {
        app.say_beside("x", "it went wrong".to_string());
        app.status = Status::told("done");
    });
    assert_eq!(beside(&app), "it went wrong");
    app.as_an_action(|app| app.status = Status::told("done again"));
    assert_eq!(beside(&app), "");
}

/// It is drawn, under a tool's prompt as well.
#[test]
fn what_is_beside_the_line_is_drawn_under_a_prompt() {
    if stands_down("what_is_beside_the_line_is_drawn_under_a_prompt") {
        return;
    }
    let mut app = app_of_its_own();
    update(&mut app, Message::Measure(MeasureMessage::Armed(true)));
    app.say_beside("x", "it went wrong".to_string());
    let mut screen = Screen::of(app.status_bar());
    let said: Vec<String> = screen.words().into_iter().map(|(word, _)| word).collect();
    for words in ["it went wrong", "Click two points on the model"] {
        assert!(said.iter().any(|said| said == words), "{words:?} is not in {said:?}");
    }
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
