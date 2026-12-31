// SPDX-License-Identifier: AGPL-3.0-only

//! The settings on the store (`settings.rs`), through the application:
//! each control changes its setting by its message, all of them are kept
//! in the one file and read at the next start, a fresh folder shows the
//! defaults and is written nothing, a file not ours to write is left as it
//! is, and a write that fails or is refused is said on the status line, is
//! still owed, and is no longer said once a later one is kept. What the
//! store does with a file is in `settings/tests.rs`; what each control
//! does besides is tested beside it.

use super::test_support::{app, app_of_its_own, app_over, update};
use super::*;
use crate::camera::Lens;
use crate::message::{CoresMessage, DockWidthMessage, LensMessage, PenMessage, ScaleMessage};
use crate::pen::{PenAction, PenButton};
use crate::settings::{
    DOCK_WIDTH, FIELD_OF_VIEW, FreeLetter, INTERFACE_SCALE, MASK_FEATHER, PERSPECTIVE,
    PERSPECTIVE_KEY, Value, WORKER_THREADS,
};
use hani_core::mask_stroke::MaskReach;

fn close(app: &mut Hani) {
    update(app, Message::TitleBar(TitleBarMessage::CloseRequested(iced::window::Id::unique())));
}

/// Where the application given keeps its settings.
fn settings_file(app: &Hani) -> std::path::PathBuf {
    app.places.config_file("settings.conf").expect("a test's places have a settings folder")
}

/// What a person does to each control, as the messages it sends: one
/// worker thread, the interface a quarter larger, the dock 100 wider, the
/// lens at 30.5 degrees and orthographic by the key K, the mask's brush on
/// one side and its shapes' feather at five voxels. The last of each is the
/// one that writes.
fn changes() -> [Vec<Message>; 6] {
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
            Message::Lens(LensMessage::KeyChosen(
                FreeLetter::parsed("k").expect("K is no other shortcut's"),
            )),
        ],
        vec![Message::Sketch(SketchMessage::MaskBrushThrough(false))],
        vec![
            Message::Sketch(SketchMessage::MaskFeather(5.0)),
            Message::Sketch(SketchMessage::MaskFeatherKept),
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
    assert_eq!(app.settings.get(&PERSPECTIVE_KEY).to_string(), "K");
    assert_eq!(app.mask_reach(), MaskReach::OneSide);
    assert_eq!(app.settings.get(&MASK_FEATHER), 5.0);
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
    assert_eq!(app.mask_reach(), MaskReach::Through);
    assert_eq!(app.settings.get(&MASK_FEATHER), 2.0);
    close(&mut app);
    assert!(!settings_file(&app).exists(), "a file was written with nothing changed");
}

/// Each of the controls changes its setting; all are kept in the one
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
         view.field_of_view = 30.5\nview.perspective = false\n\
         view.perspective_key = k\nmask.through = false\nmask.feather = 5\n"
    );
    let places = app.places.clone();
    drop(app);
    assert_changed(&app_over(places));
}

/// The pen's settings are the pen's: on, off and on what curve, its lean and
/// each button, kept in one file by their controls and there at the next
/// start, whatever brush is taken up. The curve is written as it is let go
/// and not at each step. A stroke drawn as a shape, which lends the hand
/// for as long as it is laid, keeps nothing (issue 445).
#[test]
fn the_pens_settings_are_there_at_the_next_start_whatever_brush_is_in_hand() {
    let mut app = app_of_its_own();
    let file = app.places.config_file("pen.conf").expect("a test's places have a folder");
    for button in [PenButton::Lower, PenButton::Pad(2)] {
        update(&mut app, Message::PenButton(PenButtonMessage::Set(button, PenAction::Smooth)));
    }
    update(&mut app, Message::Pen(PenMessage::Pressure(false)));
    update(&mut app, Message::Pen(PenMessage::Tilt(false)));
    let before = std::fs::read_to_string(&file).expect("the pen's file");
    assert_eq!(
        before,
        "format = 1\nbutton.lower = smooth\nbuttons.tablet = none, none, smooth\n\
         pressure.on = false\ntilt.on = false\n"
    );
    update(&mut app, Message::Pen(PenMessage::Curve(0.6)));
    assert_eq!(std::fs::read_to_string(&file).unwrap(), before, "written at a step of the drag");
    update(&mut app, Message::Pen(PenMessage::CurveKept));
    assert_eq!(std::fs::read_to_string(&file).unwrap(), format!("{before}pressure.curve = 0.6\n"));

    let pen = |app: &Hani| {
        let buttons = app.pen_routing().buttons;
        assert_eq!(buttons.get(PenButton::Lower), PenAction::Smooth);
        assert_eq!(buttons.get(PenButton::Upper), PenAction::Middle);
        assert_eq!(buttons.get(PenButton::Pad(2)), PenAction::Smooth);
        assert_eq!(
            (app.pressure_enabled, app.pressure_curve, app.tilt_enabled),
            (false, 0.6, false)
        );
    };
    pen(&app);
    let mut again = app_over(app.places.clone());
    pen(&again);
    let palette = again.studio.presets.palette().len();
    for at in 0..palette {
        update(&mut again, Message::Studio(StudioMessage::PresetChosen(at)));
        pen(&again);
    }
}

/// An application started over folders of its own whose settings file is
/// `bytes`, as another copy or a person left it, and where that file is.
fn app_finding(bytes: &[u8]) -> (Hani, std::path::PathBuf) {
    let fresh = app_of_its_own();
    let places = fresh.places.clone();
    let file = settings_file(&fresh);
    drop(fresh);
    std::fs::create_dir_all(file.parent().expect("a file is in a folder")).expect("its folder");
    std::fs::write(&file, bytes).expect("the file as it was left");
    (app_over(places), file)
}

/// A settings file this build must not write over, a newer build's or one
/// that is not text, is never written over: the application starts at its
/// defaults, each control still changes what is drawn, the status bar
/// says why it was not kept, in the same words whichever control it was,
/// and the file is the bytes it was after every change and after the close.
#[test]
fn a_settings_file_not_ours_to_write_is_left_as_it_is_and_the_status_bar_says_why() {
    let newer: &[u8] = b"format = 2\ndock.width = 400\nview.field_of_view = 60\nbrush.size = 12\n";
    let not_text: &[u8] = b"format = 1\ndock.width = 400\n# caf\xe9\nview.field_of_view = 60\n";
    let newer_and_not_text: &[u8] = b"format = 2\ndock.width = 400\n# caf\xe9\n";
    for (found, says) in [
        (newer, "settings not kept: settings.conf is in a format this version does not know"),
        (not_text, "settings not kept: settings.conf is not a text file"),
        (newer_and_not_text, "settings not kept: settings.conf is not a text file"),
    ] {
        let (mut app, file) = app_finding(found);
        assert_eq!(app.dock_width(), *DOCK_WIDTH.default(), "a file not ours was read");
        assert_eq!(app.settings.get(&FIELD_OF_VIEW), *FIELD_OF_VIEW.default());
        let mut said = Vec::new();
        for change in changes() {
            app.status = Status::told("Saved");
            for message in change {
                update(&mut app, message);
            }
            let now = app.not_kept().unwrap_or_default();
            assert!(now.starts_with(says), "{now:?}, not {says:?}");
            assert!(!app.status.contains("not kept"), "it is on the line: {}", app.status);
            assert_eq!(std::fs::read(&file).expect("the file is there"), found);
            said.push(now);
        }
        assert!(said.iter().all(|words| *words == said[0]), "in several wordings: {said:?}");
        if found == newer {
            assert_eq!(said[0], says);
        }
        assert_changed(&app);
        assert!(app.settings.owes(), "what was refused is no longer owed");
        close(&mut app);
        assert_eq!(std::fs::read(&file).expect("the file is there"), found);
        let beside: Vec<_> = std::fs::read_dir(file.parent().expect("a file is in a folder"))
            .expect("the folder is read")
            .map(|entry| entry.expect("an entry").file_name())
            .collect();
        assert_eq!(beside, ["settings.conf"], "something was left beside the file");
    }
}

/// Two copies of the application at once, each changing one of what had a file
/// to itself and was written whole: neither puts back what the other changed.
#[test]
fn two_copies_keep_what_each_changed() {
    use crate::app::PaintingMessage;
    use crate::message::SpaceMouseSetting;
    use crate::settings::{FILM_POOLING, FILM_SPARKLE, PUCK_DEADZONE, PUCK_PAN_SPEED, Settings};
    let mut one = app_of_its_own();
    let mut other = app_over(one.places.clone());
    for (app, film, puck) in [
        (&mut one, PaintingMessage::Pooling(3.0), SpaceMouseSetting::Deadzone(40.0)),
        (&mut other, PaintingMessage::Sparkle(0.5), SpaceMouseSetting::PanSpeed(2.0)),
    ] {
        update(app, Message::Painting(film));
        update(app, Message::Painting(PaintingMessage::PoolingKept));
        update(app, Message::SpaceMouse(puck));
        update(app, Message::SpaceMouse(SpaceMouseSetting::Save));
    }
    let kept = Settings::load(&one.places);
    assert_eq!((kept.get(&FILM_POOLING), kept.get(&FILM_SPARKLE)), (3.0, 0.5));
    assert_eq!((kept.get(&PUCK_DEADZONE), kept.get(&PUCK_PAN_SPEED)), (40.0, 2.0));
}

/// The SpaceMouse's *Reset* takes back what another copy set since, too, and a
/// change to one of its settings leaves the line of another as it was written.
#[test]
fn a_spacemouse_change_is_its_own_line_and_a_reset_is_all_of_them() {
    use crate::message::SpaceMouseSetting;
    use crate::settings::{PUCK_DEADZONE, PUCK_STILL_AFTER, Settings};
    let mut one = app_of_its_own();
    let path = one.places.config_file("spacemouse.conf").expect("a settings folder");
    update(&mut one, Message::SpaceMouse(SpaceMouseSetting::InvertAll));
    let mut text = std::fs::read_to_string(&path).unwrap();
    text.push_str("still_after = 150.5 # mine\ndeadzone = 40\n");
    std::fs::write(&path, text).unwrap();

    let mut other = app_over(one.places.clone());
    update(&mut other, Message::SpaceMouse(SpaceMouseSetting::PanSpeed(2.0)));
    update(&mut other, Message::SpaceMouse(SpaceMouseSetting::Save));
    let kept = std::fs::read_to_string(&path).unwrap();
    assert!(kept.contains("still_after = 150.5 # mine\n"), "{kept}");

    update(&mut one, Message::SpaceMouse(SpaceMouseSetting::Reset));
    let kept = Settings::load(&one.places);
    assert_eq!(kept.get(&PUCK_DEADZONE), *PUCK_DEADZONE.default());
    assert_eq!(kept.get(&PUCK_STILL_AFTER), *PUCK_STILL_AFTER.default());
}

/// A SpaceMouse's file that could not be read is left, byte for byte, by a
/// change to one of its settings, and why is on the status bar.
#[test]
fn a_spacemouse_file_that_did_not_read_is_left() {
    let places = app_of_its_own().places.clone();
    let path = places.config_file("spacemouse.conf").expect("a settings folder");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let found = b"format = 1\ndeadzone = 40 # \xff\n";
    std::fs::write(&path, found).unwrap();
    let mut app = app_over(places);
    update(&mut app, Message::SpaceMouse(crate::message::SpaceMouseSetting::InvertAll));
    assert_eq!(std::fs::read(&path).unwrap(), found, "written over");
    assert!(app.not_kept().is_some_and(|said| said.contains("spacemouse.conf")));
}

/// That it is not kept is on the status bar until the next keep that
/// succeeds, whichever control's it is, the close's too; and the status line
/// is what it was all along.
#[test]
fn what_is_kept_at_last_is_no_longer_on_the_status_bar() {
    let refusal = "settings not kept: settings.conf is in a format this version does not know";
    let [_, _, dock, lens, ..] = changes();
    let (mut app, file) = app_finding(b"format = 2\n");
    app.status = Status::told("Saved");
    for message in dock {
        update(&mut app, message);
    }
    assert_eq!(app.not_kept().as_deref(), Some(refusal));
    std::fs::write(&file, "format = 1\n").expect("the file, mended");
    for message in lens {
        update(&mut app, message);
    }
    assert_eq!(app.not_kept(), None, "a refusal was still there after a keep that succeeded");
    assert_eq!(app.status, "Saved");
    assert!(!app.settings.owes());
    assert_eq!(
        std::fs::read_to_string(&file).expect("the file is there"),
        "format = 1\ndock.width = 376\nview.field_of_view = 30.5\nview.perspective = false\nview.perspective_key = k\n"
    );
    let (mut app, file) = app_finding(b"format = 2\n");
    update(&mut app, Message::Lens(LensMessage::Perspective(false)));
    assert_eq!(app.not_kept().as_deref(), Some(refusal));
    std::fs::write(&file, "format = 1\n").expect("the file, mended");
    close(&mut app);
    assert_eq!(app.not_kept(), None, "a refusal was still there after the close kept it");
}

/// A write that fails (a person marked the file read-only) is said on the
/// status bar, in the same words whichever control was changed, and is
/// still owed; the file is as it was.
#[test]
fn a_write_that_fails_is_said_on_the_status_bar_and_is_still_owed() {
    let ours = b"format = 1\nview.field_of_view = 60\n";
    let (mut app, file) = app_finding(ours);
    assert_eq!(app.settings.get(&FIELD_OF_VIEW), 60.0, "the file was not read");
    if !crate::files::mark_read_only(&file) {
        // Root writes what is marked read-only: nothing to ask.
        return;
    }
    let mut said = Vec::new();
    for change in changes() {
        app.status = Status::told("Saved");
        for message in change {
            update(&mut app, message);
        }
        let now = app.not_kept().unwrap_or_default();
        assert!(
            now.starts_with("settings not kept: settings.conf: "),
            "a write that failed said {:?}",
            now
        );
        assert!(!app.status.contains("not kept"), "it is on the line: {}", app.status);
        assert_eq!(std::fs::read(&file).expect("the file is there"), ours);
        said.push(now);
    }
    assert!(said.iter().all(|words| *words == said[0]), "in several wordings: {said:?}");
    assert_changed(&app);
    assert!(app.settings.owes(), "what could not be written is no longer owed");
}

/// A folder where the file goes is something there that was not read: it
/// is said on the status bar, in the same words whichever control was
/// changed. What was changed is still drawn and still owed, the folder is
/// left where it is, and the close writes what is owed once the folder is
/// out of the way.
#[test]
fn a_folder_where_the_file_goes_is_said_on_the_status_bar_and_is_still_owed() {
    let fresh = app_of_its_own();
    let places = fresh.places.clone();
    let file = settings_file(&fresh);
    drop(fresh);
    std::fs::create_dir_all(&file).expect("a folder where the file goes");
    let mut app = app_over(places.clone());
    let mut said = Vec::new();
    for change in changes() {
        app.status = Status::told("Saved");
        for message in change {
            update(&mut app, message);
        }
        let now = app.not_kept().unwrap_or_default();
        assert!(
            now.starts_with("settings not kept: settings.conf could not be read: "),
            "a folder in the way said {:?}",
            now
        );
        assert!(!app.status.contains("not kept"), "it is on the line: {}", app.status);
        assert!(file.is_dir(), "the folder in the way was removed");
        said.push(now);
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
