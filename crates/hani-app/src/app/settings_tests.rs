// SPDX-License-Identifier: AGPL-3.0-only

//! The settings on the store (`settings.rs`), through the application:
//! each control changes its setting by its message, all of them are kept
//! in the one file and read at the next start, a fresh folder shows the
//! defaults and is written nothing, and a write that fails is said on the
//! status line in the one wording and is still owed. What the store does
//! with a file is in `settings/tests.rs`; what each control does besides
//! is tested beside it.

use super::test_support::{app, app_of_its_own, app_over, update};
use super::*;
use crate::camera::Lens;
use crate::message::{CoresMessage, DockWidthMessage, LensMessage, ScaleMessage};
use crate::settings::{DOCK_WIDTH, FIELD_OF_VIEW, INTERFACE_SCALE, PERSPECTIVE, WORKER_THREADS};

fn close(app: &mut Hani) {
    update(app, Message::CloseRequested(iced::window::Id::unique()));
}

/// Where the application given keeps its settings.
fn settings_file(app: &Hani) -> std::path::PathBuf {
    app.places.config_file("settings.conf").expect("a test's places have a settings folder")
}

/// What a person does to each control, as the messages it sends: one
/// worker thread, the interface a quarter larger, the dock 100 wider, the
/// lens at 30.5 degrees and orthographic. The last of each is the one that
/// writes.
fn changes() -> [Vec<Message>; 4] {
    [
        vec![Message::Cores(CoresMessage::Chosen(ThreadsChoice(Some(1))))],
        vec![Message::Scale(ScaleMessage::Previewed(1.25)), Message::Scale(ScaleMessage::Applied)],
        vec![
            Message::DockWidth(DockWidthMessage::Grabbed),
            Message::DockWidth(DockWidthMessage::Dragged(1000.0)),
            Message::DockWidth(DockWidthMessage::Dragged(900.0)),
            Message::DockWidth(DockWidthMessage::Dropped),
        ],
        vec![
            Message::Lens(LensMessage::FieldOfView(30.5)),
            Message::Lens(LensMessage::Kept),
            Message::Lens(LensMessage::Perspective(false)),
        ],
    ]
}

/// The application as [`changes`] leaves it, by what it draws with.
fn assert_changed(app: &Hani) {
    assert_eq!(app.settings.get(&WORKER_THREADS), Some(1));
    assert!(!app.ui_scale.auto);
    assert_eq!(app.interface_scale(), 1.25);
    assert_eq!(app.dock_width(), DOCK_WIDTH.default() + 100.0);
    assert_eq!(app.camera.lens(), Lens::of_degrees(30.5).orthographic(true));
}

/// A fresh folder shows each setting's default, and an application opened
/// and closed with nothing changed writes no settings file.
#[test]
fn a_fresh_folder_shows_the_defaults_and_is_written_nothing() {
    let mut app = app_of_its_own();
    assert_eq!(app.settings.get(&WORKER_THREADS), None);
    assert!(app.ui_scale.auto);
    assert_eq!(app.settings.get(&INTERFACE_SCALE), None);
    assert_eq!(app.dock_width(), 276.0);
    assert_eq!(app.camera.lens(), Lens::default());
    assert_eq!(app.settings.get(&FIELD_OF_VIEW), 45.0);
    assert!(app.settings.get(&PERSPECTIVE));
    close(&mut app);
    assert!(!settings_file(&app).exists(), "a file was written with nothing changed");
}

/// Each of the four controls changes its setting; all are kept in the one
/// file, none over another; and the application started again over the
/// same folders draws with them.
#[test]
fn every_control_changes_its_setting_and_the_next_start_has_them_all() {
    let mut app = app_of_its_own();
    for message in changes().into_iter().flatten() {
        update(&mut app, message);
    }
    assert_changed(&app);
    assert_eq!(
        std::fs::read_to_string(settings_file(&app)).expect("the settings were written"),
        "format = 1\ncores.threads = 1\ninterface.scale = 1.25\ndock.width = 376\n\
         view.field_of_view = 30.5\nview.perspective = false\n"
    );
    let places = app.places.clone();
    drop(app);
    assert_changed(&app_over(places));
}

/// A settings file of a newer format is never written over: the
/// application starts at its defaults, each control still changes what is
/// drawn, the status line says why it was not kept in the one wording, and
/// the file is the bytes it was after every change and after the close.
#[test]
fn a_settings_file_of_a_newer_format_is_left_as_it_is_and_the_status_line_says_why() {
    let newer = "format = 2\ndock.width = 400\nview.field_of_view = 60\nbrush.size = 12\n";
    let fresh = app_of_its_own();
    let places = fresh.places.clone();
    let file = settings_file(&fresh);
    drop(fresh);
    std::fs::create_dir_all(file.parent().expect("a file is in a folder")).expect("its folder");
    std::fs::write(&file, newer).expect("a newer copy's file");
    let mut app = app_over(places);
    assert_eq!(app.dock_width(), *DOCK_WIDTH.default(), "a newer format was read");
    assert_eq!(app.settings.get(&FIELD_OF_VIEW), *FIELD_OF_VIEW.default());
    for change in changes() {
        app.status.clear();
        for message in change {
            update(&mut app, message);
        }
        assert_eq!(app.status, "settings not kept: settings.conf is from a newer version");
        assert_eq!(std::fs::read_to_string(&file).expect("the file is there"), newer);
    }
    assert_changed(&app);
    assert!(app.settings.owes(), "what was refused is no longer owed");
    close(&mut app);
    assert_eq!(std::fs::read(&file).expect("the file is there"), newer.as_bytes());
    let beside: Vec<_> = std::fs::read_dir(file.parent().expect("a file is in a folder"))
        .expect("the folder is read")
        .map(|entry| entry.expect("an entry").file_name())
        .collect();
    assert_eq!(beside, ["settings.conf"], "something was left beside the file");
}

/// A write that fails (a folder stands where the file goes) is said on the
/// status line, in the same words whichever control was changed. What was
/// changed is still drawn and still owed, and the close writes it once the
/// folder is out of the way.
#[test]
fn a_write_that_fails_is_said_on_the_status_line_and_is_still_owed() {
    let fresh = app_of_its_own();
    let places = fresh.places.clone();
    let file = settings_file(&fresh);
    drop(fresh);
    std::fs::create_dir_all(&file).expect("a folder where the file goes");
    let mut app = app_over(places.clone());
    let mut said = Vec::new();
    for change in changes() {
        app.status.clear();
        for message in change {
            update(&mut app, message);
        }
        assert!(
            app.status.starts_with("settings not kept: settings.conf: "),
            "a write that failed said {:?}",
            app.status
        );
        said.push(app.status.clone());
    }
    assert!(
        said.iter().all(|words| *words == said[0]),
        "one failure in several wordings: {said:?}"
    );
    assert_changed(&app);
    assert!(app.settings.owes(), "what could not be written is no longer owed");
    std::fs::remove_dir(&file).expect("the folder goes");
    close(&mut app);
    assert!(!app.settings.owes(), "the close did not write what was owed");
    drop(app);
    assert_changed(&app_over(places));
}

/// An application built by a test keeps its settings under the run's own
/// root, by what it was built with: the write is reached, and it lands
/// there.
#[test]
fn an_application_built_by_a_test_keeps_its_settings_in_the_tests_own_folders() {
    for mut app in [app(), app_of_its_own()] {
        let file = settings_file(&app);
        assert!(file.starts_with(crate::paths::test_root()), "{file:?} is not this run's own");
        let _ = std::fs::remove_file(&file);
        update(&mut app, Message::Lens(LensMessage::Perspective(false)));
        assert!(file.is_file(), "the write did not reach {file:?}");
        // Put back, for whatever is built next on this thread's folders.
        update(&mut app, Message::Lens(LensMessage::Perspective(true)));
    }
}
