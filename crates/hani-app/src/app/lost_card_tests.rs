// SPDX-License-Identifier: AGPL-3.0-only

//! What is done when the graphics card stops answering. No window is opened
//! here: what iced does with one closed and opened again is for the screen
//! (`docs/DRIVING-THE-APP.md`).

use std::sync::Arc;
use std::time::Duration;

use super::super::test_support::*;
use super::*;
use crate::app::{SaveMessage, TitleBarMessage, UpdateMessage, WorkbenchMessage};
use crate::message::{PointerButton, PointerEvent};
use crate::viewport::DrawnForTests;

/// The bytes the document would be saved as.
fn saved_as(app: &Hani) -> Vec<u8> {
    let mut bytes = Vec::new();
    hani_core::project::write(&mut bytes, &app.doc, &app.project_state()).expect("in memory");
    bytes
}

/// What the net of `app` holds, if there is one.
fn net_of(app: &Hani) -> Option<Vec<u8>> {
    std::fs::read(app.net.written()?).ok()
}

fn lending_over(scratch: &Scratch) -> Hani {
    let mut app = app_over(scratch.places());
    app.begin_lending();
    app
}

fn pointer(app: &mut Hani, event: PointerEvent) {
    update(app, Message::Pointer(event));
}

fn pressed(app: &mut Hani) {
    let (button, position) = (PointerButton::Left, centre_of_viewport());
    pointer(app, PointerEvent::Pressed { button, position, size: SIZE });
    update(app, Message::Frame);
}

/// The hook, on the thread that updates. Whether it starts again, and what it
/// says of the work.
fn rescued() -> Option<(bool, Result<(), String>)> {
    let mut said = None;
    let start = rescue(|kept| said = Some(kept))?;
    Some((start.is_some(), said.expect("nothing was reported")))
}

/// The hook writes what is in no file, a stroke still held among it, to where
/// no net was before; and it does not start again a session that has just
/// begun. With nothing to keep it writes nothing.
#[test]
fn the_hook_keeps_what_is_in_no_file() {
    let scratch = Scratch::new("card-hook");
    let mut app = lending_over(&scratch);
    update(&mut app, Message::Frame);
    assert_eq!(rescued(), Some((false, Ok(()))));
    assert_eq!(net_of(&app), None, "a net was written of a document with nothing to lose");

    let before = saved_as(&app);
    pressed(&mut app);
    assert!(!app.document_unsaved(), "the stroke has ended, and this says nothing of one held");
    assert_eq!(rescued(), Some((false, Ok(()))));
    let held = net_of(&app).expect("the stroke in hand was lost");
    assert!(held == saved_as(&app) && held != before, "the net is not the document");

    pointer(&mut app, PointerEvent::Released { button: PointerButton::Left });
    assert_eq!(rescued(), Some((false, Ok(()))));
    assert!(net_of(&app).expect("a net") == saved_as(&app), "the net is not the document");
}

/// A session of over a minute is started again, and work that could not be
/// written is said not to have been.
#[test]
fn the_hook_says_how_it_went() {
    let scratch = Scratch::new("card-says");
    let mut app = lending_over(&scratch);
    app.lost_card.lends_since = Some(hani_core::testing::ago(SOON + Duration::from_secs(1)));
    with_an_update(&mut app, &scratch);
    pressed(&mut app);
    // A folder where the net goes.
    std::fs::create_dir_all(app.net.written().expect("a net's name")).expect("a folder");
    let (again, kept) = rescued().expect("nothing was lent");
    assert!(again, "a session of a minute is not started again");
    assert!(kept.is_err(), "work that is in no file is said to be kept");
}

/// The hook lets the net's name go, so that the copy it starts again offers
/// the net though this process has not ended yet.
#[test]
fn the_hook_lets_the_nets_name_go() {
    let scratch = Scratch::new("card-claim");
    let mut app = lending_over(&scratch);
    pressed(&mut app);
    let net = app.net.written().expect("a net").to_path_buf();
    assert_eq!(rescued(), Some((false, Ok(()))));
    let next = app_over(scratch.places());
    assert_eq!(next.net.read(), Some(net.as_path()), "the net is not offered: {}", next.status);
}

/// A change ends the loan: it is made to the document in place, with no copy,
/// and a panic in the middle of it finds nothing to save half changed.
#[test]
fn a_change_ends_the_loan() {
    let scratch = Scratch::new("card-loan");
    let mut app = lending_over(&scratch);
    pressed(&mut app);
    let held = Arc::as_ptr(&app.doc.0);
    assert_eq!(Arc::strong_count(&app.doc.0), 2, "the document is not lent");

    app.doc.mark_everything_dirty();
    assert_eq!(Arc::as_ptr(&app.doc.0), held, "the document was copied");
    assert_eq!(rescued(), None, "a document half changed was still lent");
}

/// The window opened again is sent every mesh and every picture, and what was
/// not saved is in the net before it is closed.
#[test]
fn a_window_opened_again_is_sent_everything() {
    let scratch = Scratch::new("card-again");
    let mut app = lending_over(&scratch);
    pressed(&mut app);
    let picture = hani_gpu::ReferencePicture { width: 1, height: 1, rgba: vec![255; 4] };
    app.reference_view.decoded[1] = Some(Arc::new(picture));
    // The old window has all of it, and nothing waits.
    let mut old = DrawnForTests::new();
    app.shared.apply_for_tests(&mut old);

    let Some(_lost) = crate::card::lost_for_tests("a window opened again") else {
        return;
    };
    update(&mut app, Message::CardLost);
    assert!(!crate::card::is_lost(), "a later panic would be taken for a lost card");
    assert!(app.drag.is_none(), "a stroke is held whose release goes to a window closed");
    assert!(net_of(&app).expect("no net before the window goes") == saved_as(&app));
    app.shared.apply_for_tests(&mut old);

    let task = app.update(Message::CardBack);
    // Asked of the old window, it is not asked again without a reason, and
    // there is no task.
    let asks = iced_runtime::task::into_stream(task).is_some();
    assert!(asks || !cfg!(target_os = "linux"), "the new window was not asked for the pen");
    let mut new = DrawnForTests::new();
    app.shared.apply_for_tests(&mut new);
    assert!(!new.is_empty() && new == old, "the new window does not draw what the old one did");
    let sent = app.shared.pictures_waiting_for_tests();
    assert!(sent.contains(&(1, true)), "the picture was not sent again: {sent:?}");
    assert!(app.status.contains("graphics card"), "{}", app.status);
}

/// Lost again within a minute, the window is not opened a third time: the
/// work is kept and the next start told, with no word of a crash.
#[test]
fn a_card_lost_twice_is_given_up() {
    let scratch = Scratch::new("card-twice");
    let mut app = lending_over(&scratch);
    pressed(&mut app);
    // The flag is one for the process, and is lowered here.
    let _turn = hani_gpu::testing::turn();
    update(&mut app, Message::CardLost);
    let report = crate::crash::report_path(&app.places).expect("a report's place");
    assert!(!report.exists(), "given up at the first loss");
    update(&mut app, Message::CardLost);
    assert!(report.exists(), "a card lost twice is tried for ever");
    // The process ends, and what the hook was lent goes with it.
    drop(app);
    drop(LENT.take());

    let next = app_over(scratch.places());
    assert!(next.status.starts_with("the graphics card stopped answering"), "{}", next.status);
    assert!(next.status.ends_with("is in File > Recover"), "{}", next.status);
    assert!(!next.crashed_last_session, "the build before is offered for the card's fault");
    assert!(next.lost_card.ended_the_last_session, "the welcome covers what is said");
}

/// With the workbench up, what is kept is the document set aside and not the
/// piece to try a brush on.
#[test]
fn the_document_set_aside_is_what_is_kept() {
    let scratch = Scratch::new("card-bench");
    let mut app = lending_over(&scratch);
    pressed(&mut app);
    pointer(&mut app, PointerEvent::Released { button: PointerButton::Left });
    let document = digest(&app);
    let opened = WorkbenchMessage::Opened(super::super::workbench::Piece::Ball);
    update(&mut app, Message::Workbench(opened));
    assert_ne!(digest(&app), document, "the piece is the document");
    assert_eq!(rescued(), Some((false, Ok(()))));

    let net = app.net.written().expect("a net").to_path_buf();
    let mut kept = super::super::test_support::app();
    kept.open_project(&net);
    assert_eq!(digest(&kept), document, "what was kept is not the document: {}", kept.status);
}

/// An autosave under way as the card goes is of older work, and does not come
/// to stand over what is kept then: the hook gives it up, and a loss between
/// two frames stops it.
#[test]
fn an_older_autosave_does_not_land_after() {
    let scratch = Scratch::new("card-older");
    let mut app = lending_over(&scratch);
    let begins_one_and_goes_on = |app: &mut Hani| {
        pressed(app);
        pointer(app, PointerEvent::Released { button: PointerButton::Left });
        interval_and_pause_gone_by(app);
        update(app, Message::Wake);
        assert!(app.autosave.in_flight(), "no autosave was begun: {}", app.status);
        pressed(app);
        pointer(app, PointerEvent::Released { button: PointerButton::Left });
    };

    let held = HeldBack::of(&app);
    begins_one_and_goes_on(&mut app);
    assert_eq!(rescued(), Some((false, Ok(()))));
    drop(held);
    app.autosave.writer.settle_or_fail();
    assert!(net_of(&app).expect("a net") == saved_as(&app), "the older autosave stands");

    app.hear_the_autosave();
    busy_until_waited_for(&app);
    begins_one_and_goes_on(&mut app);
    let _turn = hani_gpu::testing::turn();
    update(&mut app, Message::CardLost);
    assert!(!app.autosave.in_flight(), "the older autosave is still on its way");
    assert!(net_of(&app).expect("a net") == saved_as(&app), "the older autosave stands");
}

/// A quit asked of the window that went, and an update installed since, close
/// the one that is there, with the net dealt with as each has it.
#[test]
fn what_was_asked_of_the_old_window_closes_the_new() {
    let gone = window::Id::unique();
    let closes = |app: &mut Hani, message| {
        let answers = answers_of(app.update(message));
        let closed: Vec<_> = answers
            .iter()
            .filter_map(|action| match action {
                iced_runtime::Action::Window(iced_runtime::window::Action::Close(id)) => Some(*id),
                _ => None,
            })
            .collect();
        assert_eq!(closed, [the_window()], "not the window that is there");
    };
    for asked_by in [
        Message::TitleBar(TitleBarMessage::CloseRequested(gone)),
        Message::Update(UpdateMessage::Installed(gone, Ok(2))),
    ] {
        let scratch = Scratch::new("card-quit");
        let mut app = lending_over(&scratch);
        with_an_update(&mut app, &scratch);
        pressed(&mut app);
        pointer(&mut app, PointerEvent::Released { button: PointerButton::Left });
        update(&mut app, asked_by);
        assert!(app.confirm.is_some(), "it did not ask");
        closes(
            &mut app,
            Message::Save(SaveMessage::ConfirmAnswered(crate::app::ConfirmChoice::Discard)),
        );
    }
    // Told not to wait for a save.
    let scratch = Scratch::new("card-quit-saving");
    let mut app = lending_over(&scratch);
    let held = HeldBack::of(&app);
    update(&mut app, Message::Save(SaveMessage::Chosen(Some(scratch.join("sculpt.hani")))));
    update(&mut app, Message::TitleBar(TitleBarMessage::CloseRequested(gone)));
    closes(&mut app, Message::Save(SaveMessage::WaitAnswered(crate::app::WaitChoice::GoOn)));
    // Written before its folder goes, or it makes the folder again.
    drop(held);
    app.autosave.writer.settle_or_fail();
    // With nothing to ask about.
    let scratch = Scratch::new("card-quit-saved");
    let mut app = lending_over(&scratch);
    with_an_update(&mut app, &scratch);
    closes(&mut app, Message::Update(UpdateMessage::Installed(gone, Ok(2))));
    drop(app);
    closes(&mut lending_over(&scratch), Message::TitleBar(TitleBarMessage::CloseRequested(gone)));
}

/// What the hook starts is the executable as it was found at the start, and
/// with the window on its way out it keeps, reports and starts nothing; nor is
/// a window opened again for a card lost then (issue 823).
#[test]
fn a_card_lost_as_the_window_goes_starts_nothing() {
    let scratch = Scratch::new("card-leaving");
    let mut app = lending_over(&scratch);
    app.lost_card.lends_since = Some(hani_core::testing::ago(SOON + Duration::from_secs(1)));
    with_an_update(&mut app, &scratch);
    pressed(&mut app);
    pointer(&mut app, PointerEvent::Released { button: PointerButton::Left });
    let net = app.net.written().expect("a net's name").to_path_buf();
    let start = rescue(|_| {}).expect("nothing was lent");
    assert_eq!(start, Some(scratch.join("hanisculpt")), "not the file it was started from");
    std::fs::remove_file(&net).expect("the net the hook wrote");

    update(&mut app, Message::Update(UpdateMessage::Installed(window::Id::unique(), Ok(2))));
    update(
        &mut app,
        Message::Save(SaveMessage::ConfirmAnswered(crate::app::ConfirmChoice::Discard)),
    );
    assert!(app.is_leaving(), "the window stays: {}", app.status);
    let _ = std::fs::remove_file(&net);
    app.lend_the_document();
    let mut reported = false;
    assert_eq!(rescue(|_| reported = true), Some(None), "something is started");
    assert!(!reported && !net.exists(), "work that was let go is kept or reported");

    let closed = answers_of(app.update(Message::CardLost)).into_iter().any(|action| {
        matches!(action, iced_runtime::Action::Window(iced_runtime::window::Action::Close(_)))
    });
    assert!(closed && !net.exists(), "the window is opened again");
}
