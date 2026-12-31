// SPDX-License-Identifier: AGPL-3.0-only

//! The memory ceiling, by the roads a person takes past it: the autosave,
//! Save, Open and Recover (issue 529). Each test sets a ceiling of its own
//! with `test_support::with_ceiling`, between what a painted ball with one
//! paint layer is charged and what it is charged with two, so that a layer
//! added takes it over and a layer removed brings it back. A layer is
//! refused under the ceiling (issue 557), so it is added past it with the
//! ceiling raised and set back (`add_a_coated_layer_past`); what the roads
//! of paint themselves refuse is `ceiling_preference_tests.rs`.

use super::test_support::*;
use super::*;
use crate::message::{LayersMessage, PaintingMessage};
use hani_core::BrushKind;

/// The end of every refusal for paint layers: what a person can do.
const WHAT_TO_DO: &str =
    "; remove or merge paint layers, or raise the memory ceiling in Preferences";

/// A 10 mm ball coated on one layer and on a second over it, and a ceiling
/// half way between what it is charged with the one layer and with both.
fn painted_twice() -> (Hani, u64) {
    let mut app = with_ball(10.0);
    update(&mut app, Message::BrushKindChanged(BrushKind::Paint));
    update(&mut app, Message::Painting(PaintingMessage::Colour([200, 0, 0])));
    update(&mut app, Message::Painting(PaintingMessage::Coated));
    let one = charged(&app);
    add_a_coated_layer(&mut app);
    let both = charged(&app);
    assert!(both > one, "the second layer was charged nothing: {one} then {both}");
    (app, one + (both - one) / 2)
}

fn add_a_coated_layer(app: &mut Hani) {
    update(app, Message::Layers(LayersMessage::Added));
    update(app, Message::Painting(PaintingMessage::Colour([0, 0, 200])));
    update(app, Message::Painting(PaintingMessage::Coated));
}

/// Take `app` past `ceiling` again by a coated layer. The layer is refused
/// under the ceiling (issue 557), so it is added with the ceiling at its
/// most and the ceiling set back after: a document past a ceiling set under
/// it, as a person gets by lowering the Preference.
fn add_a_coated_layer_past(app: &mut Hani, ceiling: u64) {
    with_ceiling(app, hani_core::project::MAX_DOCUMENT_BYTES);
    add_a_coated_layer(app);
    with_ceiling(app, ceiling);
}

fn layer_count(app: &Hani) -> usize {
    app.doc.active_volume().layers().metas().len()
}

/// The reviewer's hold on pull request 555: an autosave the ceiling refuses
/// says so on the status line, once, and not on every interval after; an
/// autosave that fits says nothing; and a refusal after one that fitted is
/// said anew.
#[test]
fn an_autosave_past_the_ceiling_is_said_once_and_again_after_one_fits() {
    let directory = Scratch::new("ceiling-autosave");
    let (mut app, ceiling) = painted_twice();
    with_ceiling(&mut app, ceiling);
    app.net = crate::app::net::Net::at(directory.join("autosave.hani"));

    wait_out_the_interval(&mut app);
    assert!(
        app.status.starts_with("could not autosave: with its paint layers it comes to about ")
            && app.status.ends_with(WHAT_TO_DO),
        "the refused autosave said: {}",
        app.status
    );
    assert!(!wrote_a_net(&app), "an autosave past the ceiling was written");

    app.status = Status::told("quiet");
    wait_out_the_interval(&mut app);
    assert_eq!(app.status, "quiet", "the refusal was said again on the next interval");

    update(&mut app, Message::Layers(LayersMessage::Deleted(1)));
    app.status = Status::told("quiet");
    wait_out_the_interval(&mut app);
    assert!(wrote_a_net(&app), "with a layer removed the autosave did not go through");
    assert_eq!(app.status, "quiet", "an autosave that fitted spoke");

    add_a_coated_layer_past(&mut app, ceiling);
    wait_out_the_interval(&mut app);
    assert!(
        app.status.starts_with("could not autosave: ") && app.status.ends_with(WHAT_TO_DO),
        "a refusal after an autosave that fitted was not said: {}",
        app.status
    );
}

/// Refuse an autosave for the ceiling, and see it said.
fn refused_and_said(app: &mut Hani) {
    wait_out_the_interval(app);
    assert!(
        app.status.starts_with("could not autosave: ") && app.status.ends_with(WHAT_TO_DO),
        "the refused autosave said: {}",
        app.status
    );
}

/// The re-check of pull request 555: a document that saved fits, so a
/// refusal after the save is said anew, though no autosave was begun
/// between.
#[test]
fn a_refusal_after_a_save_is_said_anew() {
    let directory = Scratch::new("ceiling-after-save");
    let (mut app, ceiling) = painted_twice();
    with_ceiling(&mut app, ceiling);
    app.net = crate::app::net::Net::at(directory.join("autosave.hani"));
    refused_and_said(&mut app);

    update(&mut app, Message::Layers(LayersMessage::Deleted(1)));
    update(&mut app, Message::Save(SaveMessage::Chosen(Some(directory.join("sculpt.hani")))));
    let _ = app.settle_saves();
    assert!(app.status.starts_with("saved"), "the save under the ceiling said: {}", app.status);

    add_a_coated_layer_past(&mut app, ceiling);
    app.status = Status::told("quiet");
    wait_out_the_interval(&mut app);
    assert!(
        app.status.starts_with("could not autosave: ") && app.status.ends_with(WHAT_TO_DO),
        "past the ceiling again after a Save, the interval said: {}",
        app.status
    );
}

/// A refusal said of one document is not one of the next: after Open, a
/// refusal of the document opened is said, though no autosave was begun
/// between.
#[test]
fn a_refusal_of_a_document_opened_after_one_is_said() {
    let directory = Scratch::new("ceiling-after-open");
    let path = directory.join("one-layer.hani");
    let (mut writer, _) = painted_twice();
    update(&mut writer, Message::Layers(LayersMessage::Deleted(1)));
    update(&mut writer, Message::Save(SaveMessage::Chosen(Some(path.clone()))));
    let _ = writer.settle_saves();
    assert!(writer.status.starts_with("saved"), "the file was not written: {}", writer.status);

    let (mut app, ceiling) = painted_twice();
    with_ceiling(&mut app, ceiling);
    app.net = crate::app::net::Net::at(directory.join("autosave.hani"));
    refused_and_said(&mut app);

    // Not asked about: what is there is another test's.
    app.unsaved = false;
    update(&mut app, Message::Document(DocumentMessage::OpenChosen(Some(path.clone()))));
    assert_eq!(
        app.project_path.as_ref(),
        Some(&path),
        "the file under the ceiling: {}",
        app.status
    );
    add_a_coated_layer_past(&mut app, ceiling);
    app.status = Status::told("quiet");
    wait_out_the_interval(&mut app);
    assert!(
        app.status.starts_with("could not autosave: ") && app.status.ends_with(WHAT_TO_DO),
        "past the ceiling in the document opened, the interval said: {}",
        app.status
    );
}

/// Where no crash net is written (no state folder, or a net offered and
/// nowhere to write, as when every name holds a net: `app/net.rs`), no
/// autosave is due, so the ceiling's line is never said however long the
/// person works.
#[test]
fn where_no_net_is_written_the_ceiling_is_not_said() {
    let directory = Scratch::new("ceiling-no-net");
    let (mut app, ceiling) = painted_twice();
    with_ceiling(&mut app, ceiling);
    let offered = directory.join("autosave.hani");
    for net in [crate::app::net::Net::off(), crate::app::net::Net::offering(offered.clone())] {
        app.net = net;
        app.status = Status::told("quiet");
        wait_out_the_interval(&mut app);
        assert_eq!(app.status, "quiet", "the ceiling was said where no net is written");
        assert!(!offered.exists(), "a net was written where none is");
    }
}

/// Save past the ceiling is refused with the same words, writes nothing,
/// and leaves the work as it was and still unsaved; with a layer removed
/// it goes through.
#[test]
fn a_save_past_the_ceiling_is_refused_and_keeps_the_work() {
    let directory = Scratch::new("ceiling-save");
    let path = directory.join("sculpt.hani");
    let (mut app, ceiling) = painted_twice();
    with_ceiling(&mut app, ceiling);
    let paint = painted(&app);

    update(&mut app, Message::Save(SaveMessage::Chosen(Some(path.clone()))));
    let _ = app.settle_saves();
    assert!(
        app.status.starts_with("could not write ")
            && app.status.contains(": with its paint layers it comes to about ")
            && app.status.ends_with(WHAT_TO_DO),
        "the refused save said: {}",
        app.status
    );
    assert!(app.unsaved, "a refused save cleared the unsaved marker");
    assert!(!path.exists(), "a refused save left a file");
    assert_eq!(layer_count(&app), 2, "a refused save took a layer");
    assert!(painted(&app) == paint, "a refused save changed the paint");

    update(&mut app, Message::Layers(LayersMessage::Deleted(1)));
    update(&mut app, Message::Save(SaveMessage::Chosen(Some(path.clone()))));
    let _ = app.settle_saves();
    assert!(app.status.starts_with("saved"), "with a layer removed the save said: {}", app.status);
    assert!(!app.unsaved && path.exists(), "with a layer removed nothing was saved");
}

/// A file whose paint passes the ceiling is refused by Open with the same
/// words, and the document on screen is left as it was.
#[test]
fn a_file_past_the_ceiling_is_refused_by_open_with_its_words() {
    let directory = Scratch::new("ceiling-open");
    let path = directory.join("sculpt.hani");
    let (mut writer, ceiling) = painted_twice();
    update(&mut writer, Message::Save(SaveMessage::Chosen(Some(path.clone()))));
    let _ = writer.settle_saves();
    assert!(writer.status.starts_with("saved"), "the file was not written: {}", writer.status);

    let mut opener = app();
    with_ceiling(&mut opener, ceiling);
    update(&mut opener, Message::Document(DocumentMessage::OpenChosen(Some(path.clone()))));
    assert!(
        opener.status.starts_with("could not read ")
            && opener.status.contains(": with its paint layers it comes to about ")
            && opener.status.ends_with(WHAT_TO_DO),
        "the refused open said: {}",
        opener.status
    );
    assert!(opener.project_path.is_none(), "a refused file became the document's");
    assert!(opener.doc.active_volume().paint().is_empty(), "a refused file's paint came in");
}

/// A crash net whose paint passes the ceiling is refused by Recover with
/// the same words, and is left where it is and offered still: nothing is
/// wrong with it (issue 757, and `read_room/tests.rs`).
#[test]
fn an_autosave_past_the_ceiling_is_refused_by_recover_with_its_words() {
    let directory = Scratch::new("ceiling-recover");
    let places = crate::paths::Places::under(&directory);
    let path = places.state_file("autosave.hani").expect("a test's places have a state folder");
    let (mut saver, ceiling) = painted_twice();
    saver.net = crate::app::net::Net::at(path.clone());
    saver.write_autosave();
    assert!(wrote_a_net(&saver), "the crash net was not written");
    drop(saver);

    let mut app = app_over(places);
    with_ceiling(&mut app, ceiling);
    update(&mut app, Message::Document(DocumentMessage::RecoverAutosave));
    assert!(
        app.status.starts_with("could not read ")
            && app.status.contains(": with its paint layers it comes to about ")
            && app.status.contains(WHAT_TO_DO)
            && app.status.ends_with("; an autosave from a previous session is in File > Recover"),
        "the refused recover said: {}",
        app.status
    );
    assert!(app.doc.active_volume().paint().is_empty(), "a refused net's paint came in");
    assert!(path.exists() && app.net.read() == Some(path.as_path()), "the net was set aside");
}

/// Issue 666: a sculpt a person can make is one they can save. A body of
/// more than 65,536 bricks, nearly all of them the solid middle of the
/// sculpt and a map entry each, is far under the ceiling and was refused by
/// Save for its count.
#[test]
fn a_body_of_very_many_bricks_is_saved_and_opened_again() {
    let directory = Scratch::new("ceiling-many-bricks");
    let path = directory.join("sculpt.hani");
    let mut writer = with_ball(10.0);
    // 41 to the cube is 68,921.
    let solid = hani_core::testing::solid_bricks(writer.doc.voxel_size(), 41);
    writer.doc.add_body("Solid", solid);
    assert!(charged(&writer) < 100 << 20, "charged {} bytes", charged(&writer));

    update(&mut writer, Message::Save(SaveMessage::Chosen(Some(path.clone()))));
    let _ = writer.settle_saves();
    assert!(writer.status.starts_with("saved"), "the save said: {}", writer.status);

    let mut opener = app();
    update(&mut opener, Message::Document(DocumentMessage::OpenChosen(Some(path.clone()))));
    assert_eq!(opener.project_path.as_ref(), Some(&path), "the open said: {}", opener.status);
    assert_eq!(opener.doc.body_count(), 2);
    for ((_, wrote), (_, read)) in writer.doc.bodies().zip(opener.doc.bodies()) {
        assert!(hani_core::testing::same_bricks_and_field(wrote, read), "a body came back changed");
    }
}
