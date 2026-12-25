// SPDX-License-Identifier: AGPL-3.0-only

//! What is done when the graphics card stops answering. No window is opened
//! here: what iced does with one closed and opened again is for the screen
//! (`docs/DRIVING-THE-APP.md`).

use std::sync::Arc;
use std::time::Duration;

use super::super::test_support::*;
use super::*;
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
    let again = rescue(|kept| said = Some(kept))?;
    Some((again, said.expect("nothing was reported")))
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
    app.lost_card.lends_since = Instant::now().checked_sub(SOON + Duration::from_secs(1));
    pressed(&mut app);
    // A folder where the net goes.
    std::fs::create_dir_all(app.net.written().expect("a net's name")).expect("a folder");
    let (again, kept) = rescued().expect("nothing was lent");
    assert!(again, "a session of a minute is not started again");
    assert!(kept.is_err(), "work that is in no file is said to be kept");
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

    update(&mut app, Message::CardLost);
    assert!(app.drag.is_none(), "a stroke is held whose release goes to a window closed");
    assert!(net_of(&app).expect("no net before the window goes") == saved_as(&app));
    app.shared.apply_for_tests(&mut old);

    update(&mut app, Message::CardBack);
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
    update(&mut app, Message::CardLost);
    let report = crate::crash::report_path(&app.places).expect("a report's place");
    assert!(!report.exists(), "given up at the first loss");
    update(&mut app, Message::CardLost);
    assert!(report.exists(), "a card lost twice is tried for ever");
    drop(app);

    let next = app_over(scratch.places());
    assert!(next.status.starts_with("the graphics card stopped answering"), "{}", next.status);
    assert!(next.status.ends_with("is in File > Recover"), "{}", next.status);
    assert!(!next.crashed_last_session, "the build before is offered for the card's fault");
    assert!(next.lost_card.ended_the_last_session, "the welcome covers what is said");
}
