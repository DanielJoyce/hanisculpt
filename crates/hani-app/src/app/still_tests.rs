// SPDX-License-Identifier: AGPL-3.0-only

//! When a setting is written (issue 451): each test drives the application by
//! its messages, in folders of its own, says what time it is, and reads back
//! what the folders hold.

use super::super::lighting::{LightingMessage, LightingState};
use super::super::pressing::{Screen, stands_down};
use super::super::status::Status;
use super::super::test_support::{app_of_its_own, app_over, update};
use super::*;
use crate::app::{
    BrushMessage, CeilingMessage, CoresMessage, FieldMessage, LensMessage, MeasureMessage,
    PenMessage, ScaleMessage,
};
use crate::message::Message;
use crate::settings::{DOCK_WIDTH, FIELD_OF_VIEW, PERSPECTIVE, Settings, WORKER_THREADS};

/// What the field of view's slider sends for a step, held or by an arrow key
/// (`ui.rs`): the step, and its release owed.
fn step(degrees: f32) -> Message {
    Message::Field(FieldMessage::Set(
        "view.field_of_view".into(),
        Box::new(Message::Lens(LensMessage::FieldOfView(degrees))),
        crate::ui::Release::Owed(Box::new(Message::Lens(LensMessage::Kept))),
    ))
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

/// What the status bar has beside its line.
fn beside(app: &Hani) -> String {
    app.not_kept().unwrap_or_default()
}

const OFFER: &str = "an autosave from a previous session is in File > Recover";

/// A write that fails is tried again, and that the file is not kept is on the
/// status bar as long as it is so: through what is done meanwhile, and not
/// after a write that is kept. The line is what it was all along.
#[test]
fn a_write_that_fails_is_shown_until_one_is_kept() {
    let mut app = app_of_its_own();
    let path = in_the_way(&app);
    app.status = Status::told(OFFER);
    update(&mut app, step(51.0));
    let due = app.settings_due().expect("nothing is to be written");
    assert_eq!(beside(&app), "");
    app.keep_what_is_still(due);
    assert!(beside(&app).starts_with("settings not kept: settings.conf "), "{}", beside(&app));
    let again = app.settings_due().expect("it is given up");
    assert!(again > due + Duration::from_secs(20), "tried again at once");
    app.keep_what_is_still(again);
    assert_eq!(beside(&app).matches("settings.conf").count(), 1, "{}", beside(&app));
    assert_eq!(app.status.words(), OFFER, "the line is another");
    // An action has the line to itself, and takes nothing from beside it.
    update(&mut app, Message::Undo);
    assert!(!app.status.contains("not kept") && app.status.words() != OFFER, "{}", app.status);
    assert!(beside(&app).contains("settings.conf"), "an action wrote over it");
    let line = app.status.words().to_string();
    std::fs::remove_dir(&path).expect("the folder goes");
    when_due(&mut app);
    assert_eq!(kept(&app), 51.0, "it was not tried again");
    assert_eq!(app.settings_due(), None);
    assert_eq!(beside(&app), "", "it is there still");
    assert_eq!(app.status.words(), line);
}

/// So it is of each file by itself, the lights' with the store's two: one that
/// is kept takes its own words off and no other's.
#[test]
fn each_file_is_shown_as_long_as_it_is_not_kept() {
    let mut app = app_of_its_own();
    let of = |name: &str| app.places.config_file(name).expect("a settings folder");
    let files = [
        ("settings.conf", of("settings.conf")),
        ("pen.conf", of("pen.conf")),
        ("lighting.conf", of("lighting.conf")),
    ];
    for (_, path) in &files {
        std::fs::create_dir_all(path).expect("a folder in the way");
    }
    app.status = Status::told(OFFER);
    update(&mut app, Message::Lighting(LightingMessage::Global(0.7)));
    update(&mut app, Message::Lens(LensMessage::FieldOfView(51.0)));
    update(&mut app, Message::Pen(PenMessage::Curve(1.7)));
    let every = |app: &mut Hani| {
        let due = app.settings_due().max(app.lighting_due()).expect("nothing is to be written");
        app.keep_what_is_still(due);
    };
    every(&mut app);
    for kept in 0..files.len() {
        for (at, (name, _)) in files.iter().enumerate() {
            let said = beside(&app).matches(name).count();
            assert_eq!(said, usize::from(at >= kept), "{kept} kept, {name}: {}", beside(&app));
        }
        std::fs::remove_dir(&files[kept].1).expect("the folder goes");
        every(&mut app);
    }
    assert_eq!(beside(&app), "");
    assert_eq!(LightingState::kept(&app.places).setting, app.lighting.setting);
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

/// A person's own write that fails is on the bar and not on the line, and so
/// is one that a start has told of already.
#[test]
fn a_setting_chosen_by_hand_leaves_the_line_alone() {
    let app = app_of_its_own();
    in_the_way(&app);
    let mut app = app_over(app.places.clone());
    assert!(app.status.contains("settings not read: "), "{}", app.status);
    let line = app.status.words().to_string();
    assert_eq!(beside(&app), "", "nothing has been written yet");
    update(&mut app, Message::Lens(LensMessage::Perspective(false)));
    assert!(beside(&app).contains("settings.conf"), "{}", beside(&app));
    assert_eq!(app.status.words(), line);
}

/// A file with no `format` line that comes while the application runs is set
/// aside by the next write, by the timer's and by a person's, and where the
/// write of another file fails; and that is said once, after the line there is.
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
        assert_eq!(app.status.words(), format!("{OFFER}; {aside}"), "{by_hand}, {fails}");
        assert_eq!(beside(&app).contains("pen.conf"), fails, "{}", beside(&app));
        app.keep_settings();
        assert_eq!(app.status.words(), format!("{OFFER}; {aside}"), "said again");
    }
}

/// It is drawn under a tool's prompt as well, which is what it was before and
/// after.
#[test]
fn what_is_not_kept_is_drawn_beside_a_prompt() {
    if stands_down("what_is_not_kept_is_drawn_beside_a_prompt") {
        return;
    }
    let mut app = app_of_its_own();
    let path = in_the_way(&app);
    let prompt = ("Click two points on the model", false);
    update(&mut app, Message::Measure(MeasureMessage::Armed(true)));
    let drawn = |app: &Hani| {
        let mut screen = Screen::of(app.status_bar());
        let words: Vec<String> = screen.words().into_iter().map(|(word, _)| word).collect();
        assert!(words.iter().any(|word| word == prompt.0), "no prompt in {words:?}");
        words.iter().any(|word| word.starts_with("settings not kept: "))
    };
    assert!(!drawn(&app));
    update(&mut app, Message::Lens(LensMessage::Perspective(false)));
    assert_eq!(app.status_shown(), prompt);
    assert!(drawn(&app), "it is not drawn");
    std::fs::remove_dir(&path).expect("the folder goes");
    when_due(&mut app);
    assert_eq!(app.status_shown(), prompt);
    assert!(!drawn(&app), "it is drawn still");
}

/// However many files are not kept, the line, or the prompt in its place, is
/// there to be read in one row and so are the readings; all the files are on
/// hover and in a bug report.
#[test]
fn what_is_not_kept_leaves_the_line_its_room() {
    if stands_down("what_is_not_kept_leaves_the_line_its_room") {
        return;
    }
    let mut app = app_of_its_own();
    app.status = Status::told(OFFER);
    let places = |app: &Hani, width: f32| {
        Screen::sized(app.status_bar(), iced::Size::new(width, 700.0)).words()
    };
    let height = places(&app, 1000.0)[0].1.height;
    for name in ["settings.conf", "pen.conf", "tools.conf", "lighting.conf"] {
        let path = app.places.config_file(name).expect("a settings folder");
        std::fs::create_dir_all(path).expect("a folder in the way");
    }
    update(&mut app, Message::Lighting(LightingMessage::Global(0.7)));
    update(&mut app, Message::Lens(LensMessage::FieldOfView(51.0)));
    update(&mut app, Message::Pen(PenMessage::Curve(1.7)));
    update(&mut app, Message::Brush(BrushMessage::RadiusScaled(1.1)));
    let due = app.settings_due().max(app.lighting_due()).expect("nothing is to be written");
    app.keep_what_is_still(due);
    assert_eq!(app.status.words(), OFFER);
    let all = beside(&app);
    for name in ["settings.conf", "pen.conf", "lighting.conf"] {
        assert!(all.contains(name), "{name} is not in {all:?}");
    }
    for width in [1000.0, 1280.0] {
        let words = places(&app, width);
        let (line, at) = &words[0];
        assert_eq!(line, OFFER);
        assert!(at.width > 250.0 && at.height <= height, "{width}: the line has {at:?}");
        assert!(words[1].0.starts_with("1 of "), "{words:?}");
        for (word, at) in &words[2..] {
            assert!(at.width > 20.0 && at.height <= height, "{width}: {word} has {at:?}");
            assert!(at.x + at.width <= width, "{width}: {word} is off the bar, {at:?}");
        }
    }
    // A reason longer than the room there is for it is one row of it.
    let long = "settings not kept: a reason that goes on. ".repeat(5);
    let mut screen = Screen::of(bounded(long.clone(), long));
    let (_, at) = &screen.words()[0];
    assert!(at.width <= WIDEST && at.height <= height, "a long reason has {at:?}");
    drop(screen);
    let mut screen = Screen::of(app.status_bar());
    assert!(screen.has_tip(&all), "not all of it is on hover");
    drop(screen);
    assert!(app.diagnostics().contains(&all), "it is not in a bug report");
}

/// What a control has to say that is so whether or not the file was kept is
/// said, and what is only so if it was is not: nothing said before is left
/// standing for it.
#[test]
fn a_control_says_what_is_so_when_it_is_not_kept() {
    let mut app = app_of_its_own();
    in_the_way(&app);
    app.status = Status::told("interface size: 120%");
    update(&mut app, Message::Scale(ScaleMessage::Previewed(1.5)));
    update(&mut app, Message::Scale(ScaleMessage::Applied));
    assert_eq!(app.status.words(), "interface size: 150%");

    app.status = Status::told("measuring the worker threads");
    let trials = [1, 2]
        .map(|threads| hani_core::calibrate::Trial { threads, millis: 30.0 / threads as f32 });
    update(&mut app, Message::Cores(CoresMessage::Measured(trials.to_vec())));
    assert_eq!(app.status.words(), "measured 1: 30 ms, 2: 15 ms");
    app.status = Status::told("8 worker threads from the next start");
    let chosen = app.settings.get(&WORKER_THREADS);
    update(
        &mut app,
        Message::Cores(CoresMessage::Chosen(crate::app::cores::ThreadsChoice(chosen))),
    );
    assert_eq!(app.status.words(), "");

    app.ceiling = 1;
    app.status = Status::told("Saved");
    update(&mut app, Message::Ceiling(CeilingMessage::Kept));
    assert!(app.status.contains("memory ceiling"), "{}", app.status);
    assert!(beside(&app).contains("settings.conf"));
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

/// In the application: a page hidden before a change has been still for half a
/// second writes it, and a refusal is at the foot of the window until it is
/// kept.
#[test]
fn a_hidden_page_writes_what_was_set_and_a_refusal_is_at_the_foot() {
    use crate::files::kept::NotInPage;
    use crate::files::kept::stand_in::Page;
    use crate::settings::tests::in_page::tab;

    let page = std::rc::Rc::new(Page::default());
    let mut app = app_of_its_own();
    app.settings = tab(&page);
    update(&mut app, Message::Lens(LensMessage::FieldOfView(51.0)));
    assert_eq!(tab(&page).get(&FIELD_OF_VIEW), *FIELD_OF_VIEW.default(), "written already");
    update(&mut app, Message::PageHidden);
    assert_eq!(tab(&page).get(&FIELD_OF_VIEW), 51.0, "a hidden page did not write it");
    *page.says.borrow_mut() = Some(NotInPage::ShutOff);
    update(&mut app, Message::Lens(LensMessage::Perspective(false)));
    let said = app.not_kept().expect("nothing is at the foot");
    assert_eq!(said, "settings not kept: the browser lets this page keep nothing");
    *page.says.borrow_mut() = None;
    update(&mut app, Message::PageHidden);
    assert_eq!(app.not_kept(), None);
    assert!(!tab(&page).get(&PERSPECTIVE));
}
