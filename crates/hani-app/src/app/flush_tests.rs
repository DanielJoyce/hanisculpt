// SPDX-License-Identifier: AGPL-3.0-only

//! What a close owes is paid at the close, and nothing more (issues 425,
//! 374); what a number owes is paid by the next thing done, and a replay's
//! quit and an update's restart leave by the same door (issue 496). Each
//! test drives the application by its messages, in folders of
//! its own, and reads back what the folders hold.

use super::super::lighting::{LightingMessage, LightingState};
use super::super::pooling;
use super::super::test_support::{Scratch, app_of_its_own, update, with_an_update};
use super::*;
use crate::app::{PaintingMessage, TitleBarMessage, UpdateMessage, ViewMessage, WorkbenchMessage};
use crate::message::{DockWidthMessage, SpaceMouseSetting};

fn close(app: &mut Hani) {
    update(app, Message::TitleBar(TitleBarMessage::CloseRequested(iced::window::Id::unique())));
}

/// Every file under the application's folders, by path.
fn files(app: &Hani) -> Vec<std::path::PathBuf> {
    let root = app.places.config_file("x").expect("a settings folder");
    let root = root.parent().and_then(|config| config.parent()).expect("the folders' root");
    let mut found = Vec::new();
    let mut open = vec![root.to_path_buf()];
    while let Some(folder) = open.pop() {
        for entry in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                open.push(path);
            } else {
                found.push(path);
            }
        }
    }
    found.sort();
    found
}

/// The lights changed and closed on before the half second they wait to be
/// still: written at the close. Before issue 425 the close lost them.
#[test]
fn a_close_keeps_the_lights_not_yet_kept() {
    let mut app = app_of_its_own();
    update(&mut app, Message::Lighting(LightingMessage::Global(0.7)));
    assert!(app.lighting_kept_at().is_some(), "the change was kept before the close");
    close(&mut app);
    assert_eq!(app.lighting_kept_at(), None, "the close left the lights owed");
    let kept = LightingState::kept(&app.places).setting;
    assert_ne!(kept, LightingState::default().setting, "the lights were not written");
    assert_eq!(kept, app.lighting.setting, "the lights written are not the lights changed");
}

/// The dock's handle held at a new width when the window is closed: the
/// width is written, and the handle stays held. Before, the width was
/// written only when the handle was let go.
#[test]
fn a_close_mid_drag_keeps_the_width_held() {
    let mut app = app_of_its_own();
    update(&mut app, Message::DockWidth(DockWidthMessage::Grabbed));
    update(&mut app, Message::DockWidth(DockWidthMessage::Dragged(1000.0)));
    update(&mut app, Message::DockWidth(DockWidthMessage::Dragged(940.0)));
    let width = app.dock_width();
    let on_disk =
        |app: &Hani| crate::settings::Settings::load(&app.places).get(&crate::settings::DOCK_WIDTH);
    assert_ne!(on_disk(&app), width, "written before the close");
    close(&mut app);
    assert_eq!(on_disk(&app), width, "the width held was not written");
    assert!(app.dock_width.held(), "the close let go of the handle");
}

/// What the Pooling slider sends for a step, held or by an arrow key
/// (`ui.rs`): the step, and its release owed.
fn pooling_step(pooling: f32) -> Message {
    Message::Field(FieldMessage::Set(
        "paint.pooling".into(),
        Box::new(Message::Painting(PaintingMessage::Pooling(pooling))),
        crate::ui::Release::Owed(Box::new(Message::Painting(PaintingMessage::PoolingKept))),
    ))
}

/// A slider moved and not yet let go when the window is closed: what its
/// steps owed is paid, once.
#[test]
fn a_close_pays_a_slider_not_let_go() {
    let mut app = app_of_its_own();
    update(&mut app, pooling_step(2.5));
    assert_eq!(pooling::kept(&app.places).pooling, hani_core::paint::occlusion::POOLING);
    close(&mut app);
    assert_eq!(pooling::kept(&app.places).pooling, 2.5, "the step owed was not paid");
    assert!(app.owed.is_empty());
    // The slider let go after: it owes nothing now, and writes nothing.
    let written = files(&app);
    for path in &written {
        std::fs::remove_file(path).expect("a file of this test's own");
    }
    update(&mut app, Message::Field(FieldMessage::Released("paint.pooling".into())));
    assert!(files(&app).is_empty(), "paid twice: {:?}", files(&app));
}

/// A slider pressed and let go without moving, and a close with nothing
/// owed: neither writes a file. Then a close after a change kept writes
/// nothing again.
#[test]
fn nothing_owed_writes_nothing() {
    let mut app = app_of_its_own();
    let before = files(&app);
    update(&mut app, Message::Field(FieldMessage::Released("paint.pooling".into())));
    update(&mut app, Message::Field(FieldMessage::Released("spacemouse.deadzone".into())));
    close(&mut app);
    assert_eq!(files(&app), before, "a close with nothing owed wrote");

    // The lights changed, then kept at a close; the file taken away; a
    // second close does not write it again.
    update(&mut app, Message::Lighting(LightingMessage::Global(0.7)));
    close(&mut app);
    let written = files(&app);
    assert_eq!(written.len(), before.len() + 1, "the lights were not written: {written:?}");
    for path in written.iter().filter(|path| !before.contains(path)) {
        std::fs::remove_file(path).expect("a file of this test's own");
    }
    close(&mut app);
    assert_eq!(files(&app), before, "a second close wrote again");
}

/// On the workbench, a close leaves the bench first and still pays what
/// the settings owe.
#[test]
fn a_close_on_the_bench_still_keeps_the_settings() {
    use super::super::workbench::Piece;
    let mut app = app_of_its_own();
    update(&mut app, Message::Workbench(WorkbenchMessage::Opened(Piece::Ball)));
    assert!(app.on_the_bench());
    update(&mut app, Message::Lighting(LightingMessage::Global(0.7)));
    close(&mut app);
    assert!(!app.on_the_bench(), "the close did not leave the bench");
    assert_eq!(LightingState::kept(&app.places).setting, app.lighting.setting);
}

/// Each of the puck's numbers typed and entered is kept, as letting go of
/// its slider keeps it (issue 425).
#[test]
fn the_puck_s_numbers_entered_are_kept() {
    let mut app = app_of_its_own();
    for (which, typed) in [(0, "40"), (1, "300"), (2, "2"), (3, "0.5"), (4, "3")] {
        let key = app.spacemouse_numbers()[which].key();
        let typing = app.spacemouse_numbers()[which].typing(typed);
        update(&mut app, typing);
        let entered = app.spacemouse_numbers()[which].submitted();
        update(&mut app, entered);
        let kept = crate::devices::spacemouse::Config::load(&app.places);
        assert_eq!(kept, app.spacemouse.config, "{key} entered was not kept");
    }
    let defaults = crate::devices::spacemouse::Config::default();
    let config = &app.spacemouse.config;
    assert_eq!((config.deadzone, config.stale_ms), (40.0, 300));
    assert_ne!(config.pan_sens, defaults.pan_sens);
    assert_ne!(config.zoom_sens, defaults.zoom_sens);
    assert_ne!(config.orbit_sens, defaults.orbit_sens);
}

/// The Up and Down keys over the Pooling slider, with frames between: nothing is
/// written while the run lasts, and the next thing done writes it, once
/// (issue 496). Before, it was written only at the close.
#[test]
fn a_run_of_arrow_steps_is_kept_by_the_next_thing_done() {
    let mut app = app_of_its_own();
    let before = files(&app);
    for pooling in [2.1, 2.2, 2.3] {
        update(&mut app, pooling_step(pooling));
        update(&mut app, Message::Frame);
    }
    assert_eq!(files(&app), before, "a step or a frame wrote");
    update(&mut app, Message::PressedNothing);
    assert_eq!(pooling::kept(&app.places).pooling, 2.3, "the next thing done did not keep it");
    assert!(app.owed.is_empty(), "the run is still owed");
}

/// A step of another number is the next thing done for the first: the
/// first is kept, and the second's own release stays owed, through its
/// own next step.
#[test]
fn a_step_of_another_number_keeps_the_first() {
    let mut app = app_of_its_own();
    update(&mut app, pooling_step(2.5));
    let deadzone = Message::Field(FieldMessage::Set(
        "spacemouse.deadzone".into(),
        Box::new(Message::SpaceMouse(SpaceMouseSetting::Deadzone(40.0))),
        crate::ui::Release::Owed(Box::new(Message::SpaceMouse(SpaceMouseSetting::Save))),
    ));
    update(&mut app, deadzone.clone());
    assert_eq!(pooling::kept(&app.places).pooling, 2.5, "the first number was not kept");
    assert_eq!(
        app.owed.keys().map(|field| field.name).collect::<Vec<_>>(),
        ["spacemouse.deadzone"]
    );
    update(&mut app, deadzone);
    assert!(app.owed.contains_key(&"spacemouse.deadzone".into()), "a number's own step paid it");
}

/// The rebuild banner's button is the next thing done: a slider's step
/// owed is kept by the press (issues 488, 496). Before, the press was
/// classed with the frame and paid nothing.
#[test]
fn the_rebuild_button_keeps_a_step_owed() {
    let mut app = app_of_its_own();
    update(&mut app, pooling_step(2.4));
    update(&mut app, Message::View(ViewMessage::Rebuilt));
    assert_eq!(pooling::kept(&app.places).pooling, 2.4, "the press did not keep it");
    assert!(app.owed.is_empty(), "the step is still owed");
}

/// A replay run to quit leaves by the close's door: what is owed is paid
/// (issue 496). Before, it called `iced::exit` past the flush.
#[test]
fn a_replay_that_quits_keeps_what_is_owed() {
    let mut app = app_of_its_own();
    update(&mut app, pooling_step(2.5));
    let recording = super::super::replay::Recording::parse("hani-stroke 2\n").unwrap();
    app.begin_replay(recording, 0, true);
    update(&mut app, Message::Frame);
    assert!(!app.replay.playing(), "the replay is not over");
    assert_eq!(pooling::kept(&app.places).pooling, 2.5, "the replay quit past the flush");
}

/// An update installed closes the window by the close's door: the lights
/// changed and not yet kept are kept (issue 496).
#[test]
fn a_restart_for_an_update_keeps_the_lights_not_yet_kept() {
    let mut app = app_of_its_own();
    with_an_update(&mut app, &Scratch::new("flush-restart"));
    update(&mut app, Message::Lighting(LightingMessage::Global(0.7)));
    update(&mut app, Message::Update(UpdateMessage::Installed(iced::window::Id::unique(), Ok(1))));
    let kept = LightingState::kept(&app.places).setting;
    assert_eq!(kept, app.lighting.setting, "the restart closed past the flush");
}

/// A SpaceMouse setting that cannot be written says so on the status line,
/// as the other kept settings do (issue 496). Before, only the log heard.
#[test]
fn a_spacemouse_setting_not_written_says_so() {
    let mut app = app_of_its_own();
    let path = crate::devices::spacemouse::Config::path(&app.places).expect("a settings folder");
    // A folder where the file goes: the write is refused.
    std::fs::create_dir_all(&path).unwrap();
    update(&mut app, Message::SpaceMouse(SpaceMouseSetting::InvertAll));
    assert!(
        app.status.starts_with("the SpaceMouse settings not kept: "),
        "the status said: {}",
        app.status
    );
}
