// SPDX-License-Identifier: AGPL-3.0-only

//! Saving: the unsaved flag, the view a file keeps, the recent list, the
//! crash net and the checked save. Moved out of `app.rs`'s `mod tests`
//! (issue 189).

use super::test_support::*;
use super::*;
use hani_core::BrushKind;
use hani_core::testing::assert_same_bytes;
use iced::Vector;
use std::time::Duration;

/// ZBrush calls this Dynamic. Without it a brush tuned on one model is the
/// wrong size the moment the model changes scale.
/// **A saved view that cannot see the model is re-framed rather than
/// restored, and the near plane comes from the body rather than from the
/// starting ball.**
///
/// This is the regression for a real file. `Hani.hani` -- a 133 mm
/// model centred on the origin -- was saved carrying `target` 435 mm away
/// and `distance` 0.3 mm, and reported as "I cannot navigate in this file:
/// not the SpaceMouse, not the scroll wheel, not the navigation cube."
/// All three at once is the tell that nothing was wrong with any of them:
/// pan, zoom and orbit all scale with `distance`, and 0.3 mm makes every
/// one of them move by nothing you can see.
///
/// 0.3 is exactly `near * 10.0` for a 30 mm ball, which is what
/// `apply_view` used to spread over every restore regardless of what was
/// in the file. So the clamp that should have stopped at 1.33 mm let the
/// camera inside the model and then pinned it there, and the next save
/// wrote that back to disk.
///
/// Both halves are asserted, because either alone leaves the file unusable:
/// the floor has to follow the body, and a poisoned view already on disk
/// has to recover.
#[test]
fn a_saved_view_that_cannot_see_the_model_is_re_framed() {
    let mut app = app();
    app.doc.active_volume_mut().seed_sphere(Vec3::ZERO, 133.0);
    app.rebuild_everything();

    let poisoned = hani_core::View {
        camera_target: Vec3::new(-435.18, -12.09, 95.65),
        camera_distance: 0.3,
        camera_yaw: 42.6,
        camera_pitch: -0.05,
        ..hani_core::View::default()
    };
    app.apply_view(&poisoned);

    let radius = app.doc.active_volume().content_radius().expect("the ball has bounds");
    // **The floor assertion changed with the unit it is measured in, and
    // the behaviour it pinned is the thing being fixed.** It used to demand
    // `near * 10.0 > 1.0` -- 1.33 mm on this model -- as proof that the
    // floor had been computed from the body rather than from the 30 mm
    // starting ball. The floor is now two voxels, so it is the same
    // closeness on every model by construction and cannot come from the
    // wrong body at all; a fraction-of-the-radius floor was itself the
    // reason detail work was impossible. What is still worth pinning is
    // that the floor is a sane multiple of the lattice and that the
    // restored distance clears it.
    assert!(
        (app.camera.min_distance() - app.doc.voxel_size() * 2.0).abs() < 1.0e-6,
        "the zoom floor is {} on a {} mm lattice",
        app.camera.min_distance(),
        app.doc.voxel_size()
    );
    assert!(
        app.camera.target.distance(Vec3::ZERO) <= radius,
        "the camera is still aimed {} mm from a model of radius {radius}",
        app.camera.target.distance(Vec3::ZERO)
    );
    assert!(
        app.camera.distance >= app.camera.min_distance(),
        "the restored distance {} is below its own floor {}",
        app.camera.distance,
        app.camera.min_distance()
    );
    assert!(
        (app.camera.yaw - 42.6).abs() < 1.0e-3,
        "re-framing threw away the angles the user had set"
    );

    // And the recovery is visible rather than silent.
    assert!(app.status.contains("re-framed"), "the view moved and nothing said so: {}", app.status);

    // The whole point: a scroll now moves the camera by something you can see.
    let before = app.camera.distance;
    app.camera.zoom_by(OrbitCamera::zoom_factor(1.0));
    assert!(
        (app.camera.distance - before).abs() > 1.0,
        "one notch of scroll moved {} mm",
        (app.camera.distance - before).abs()
    );
}

/// The whole point of the format: sculpt, save, reopen, and get the same
/// thing back. Driven through the application's own open and save rather
/// than through the format directly, because the interesting failures are
/// in the wiring -- a stale mesh pool, history that outlives its model, a
/// camera that does not follow.
#[test]
fn a_sculpt_survives_a_save_and_a_reopen() {
    let directory = Scratch::new("roundtrip");
    let path = directory.join("sculpt.hani");

    let mut app = app();
    app.on_pointer(PointerEvent::Moved { position: centre_of_viewport(), size: SIZE });
    let probe = app
        .surface_under(Vec2::new(SIZE.x / 2.0, SIZE.y / 2.0))
        .expect("the centre should hit the sphere");

    // Make something worth keeping, and move the camera and settings so the
    // session state has something to prove.
    update(&mut app, Message::Brush(BrushMessage::Kind(BrushKind::Draw)));
    for _ in 0..4 {
        press(&mut app, centre_of_viewport());
        release(&mut app);
    }
    update(&mut app, Message::SymmetryAxisToggled(MirrorAxis::Y));
    update(&mut app, Message::Brush(BrushMessage::Radius(5.5)));
    app.camera.yaw = 1.25;
    let sculpted = app.doc.active_volume().sample_world(probe);
    let expected_bricks: usize = app.doc.active_volume().brick_coords().count();

    app.save_project(&path);
    assert!(app.status.starts_with("saved"), "save reported: {}", app.status);
    assert_eq!(app.project_path.as_deref(), Some(path.as_path()));

    // A different session entirely, as reopening after quitting would be.
    let mut reopened = Hani::with_tablet(crate::tablet::Tablet::inert());
    reopened.open_project(&path);
    assert!(reopened.status.starts_with("opened"), "open reported: {}", reopened.status);

    assert_eq!(
        reopened.doc.active_volume().sample_world(probe),
        sculpted,
        "the field came back different"
    );
    assert_eq!(reopened.doc.active_volume().brick_coords().count(), expected_bricks);
    assert!((reopened.camera.yaw - 1.25).abs() < 1.0e-5, "the camera did not follow");
    assert!((reopened.brush.radius - 5.5).abs() < 1.0e-5, "the brush did not follow");
    assert!(reopened.symmetry_settings().axis(MirrorAxis::Y), "the mirror planes did not follow");

    // And it was drawn and is printable, which is what "loaded" means.
    // Note `open_project` meshes immediately, so the dirty set is already
    // drained by now -- what proves it happened is how much it meshed.
    assert!(
        reopened.perf.dirty_bricks > 0,
        "the reopened model was never meshed, so it would load into an empty screen"
    );
    let (_, report) = reopened.doc.active_volume().export_mesh();
    assert!(report.is_printable(), "the reopened model is not printable: {:?}", report);

    // History belongs to the model that went away.
    assert!(!reopened.history.can_undo(), "undo outlived the model it belonged to");
}

// --- the unsaved marker --------------------------------------------------
//
// Quitting with unsaved work used to lose it silently. These pin the flag
// that the confirm prompt reads, and in particular the three places it must
// NOT be set, since a flag that is always on is the same as no flag at all.

#[test]
fn a_stroke_marks_the_document_unsaved_and_a_save_clears_it() {
    let directory = Scratch::new("unsaved");
    let path = directory.join("sculpt.hani");

    let mut app = app();
    assert!(!app.unsaved, "a freshly opened sphere is not unsaved work");

    press(&mut app, centre_of_viewport());
    release(&mut app);
    assert!(app.unsaved, "a stroke did not mark the document unsaved");

    app.save_project(&path);
    assert!(app.status.starts_with("saved"), "save reported: {}", app.status);
    assert!(!app.unsaved, "a successful save did not clear the marker");
}

/// A press and release that never met the model produces no undo entry, so
/// it must produce no prompt either. Without the guard inside
/// `finish_stroke` every stray click in empty space would arm the marker.
#[test]
fn a_press_that_misses_the_model_does_not_mark_it_unsaved() {
    let mut app = app();
    press(&mut app, Vector::new(4.0, 4.0));
    release(&mut app);
    assert!(
        !app.unsaved,
        "a click into empty space armed the unsaved marker, so every stray \
         click would raise a discard prompt"
    );
    assert!(
        !app.history.can_undo(),
        "the corner of the viewport hit the model after all, so this test \
         proves nothing -- move the press"
    );

    // The control: the same gesture at the centre does arm it, so the
    // assertion above is about the miss and not about a press path that
    // silently does nothing.
    press(&mut app, centre_of_viewport());
    release(&mut app);
    assert!(app.unsaved, "the control press missed too, so the test is vacuous");
}

/// A write that failed did not save anything, so the marker has to survive
/// it. Clearing it in the wrong place lets the next quit go through with no
/// prompt and no file.
#[test]
fn a_failed_save_leaves_it_unsaved() {
    let mut app = app();
    press(&mut app, centre_of_viewport());
    release(&mut app);
    assert!(app.unsaved);

    let directory = Scratch::new("absent");
    let nowhere = directory.join("no").join("such").join("directory").join("sculpt.hani");
    app.save_project(&nowhere);

    assert!(app.status.contains("could not"), "a failed save reported: {}", app.status);
    assert!(app.unsaved, "a failed save cleared the unsaved marker");
    assert!(app.project_path.is_none(), "a failed save claimed the file");
}

/// The puck's buttons call `undo`/`redo` directly rather than sending
/// `Message::Undo`, so the marker has to be set in the methods. Calling them
/// the way `drive_from_spacemouse` does is what proves that.
#[test]
fn undo_and_redo_mark_it_unsaved_through_the_direct_call_path() {
    let mut app = app();
    press(&mut app, centre_of_viewport());
    release(&mut app);
    app.unsaved = false;

    app.undo();
    assert!(app.unsaved, "undo did not mark the document unsaved");

    app.unsaved = false;
    app.redo();
    assert!(app.unsaved, "redo did not mark the document unsaved");
}

/// Undo with nothing to undo changes nothing, so it must not arm the marker
/// either -- the flag lives inside the `history.undo` guard for this.
#[test]
fn undo_with_an_empty_history_does_not_mark_it_unsaved() {
    let mut app = app();
    assert!(!app.history.can_undo(), "the fixture already had something to undo");
    app.undo();
    assert!(!app.unsaved, "an undo that did nothing armed the unsaved marker");

    // The control. Without it this test asserts the default value and would
    // pass just as happily if `undo` did nothing at all, in either case.
    press(&mut app, centre_of_viewport());
    release(&mut app);
    app.unsaved = false;
    app.undo();
    assert!(
        app.unsaved,
        "an undo with something to undo failed to mark it, so the \
                          assertion above was vacuous"
    );
}

/// `resample` returns early when the size is already in use. The marker sits
/// past that return, so the no-op stays a no-op.
#[test]
fn resampling_to_the_current_size_leaves_the_flag_alone() {
    let mut app = app();
    app.resample(app.doc.voxel_size());
    assert!(!app.unsaved, "a resample that did nothing armed the unsaved marker");

    app.resample(app.doc.voxel_size() * 2.0);
    settle_long_work(&mut app);
    assert!(app.unsaved, "a real resample did not mark the document unsaved");
}

#[test]
fn the_title_carries_the_file_name_and_the_unsaved_star() {
    let mut app = app();
    assert_eq!(app.title(), "untitled - HaniSculpt");

    press(&mut app, centre_of_viewport());
    release(&mut app);
    assert_eq!(app.title(), "untitled* - HaniSculpt");

    app.project_path = Some(std::path::PathBuf::from("/tmp/dragon.hani"));
    assert_eq!(app.title(), "dragon.hani* - HaniSculpt");

    app.unsaved = false;
    assert_eq!(app.title(), "dragon.hani - HaniSculpt");
}

#[test]
fn saving_and_opening_both_record_into_the_recent_list() {
    let directory = Scratch::new("recent-record");
    let path = directory.join("sculpt.hani");

    let mut app = app_with_unsaved_work();
    app.recent = crate::recent::Recent::load_from(Some(directory.join("recent")));
    app.save_project(&path);
    assert_eq!(app.recent.paths().len(), 1, "a save did not record the file");

    let mut reopened = Hani::with_tablet(crate::tablet::Tablet::inert());
    reopened.recent = crate::recent::Recent::load_from(Some(directory.join("recent")));
    reopened.open_project(&path);
    assert!(reopened.status.starts_with("opened"), "open reported: {}", reopened.status);
    assert_eq!(reopened.recent.paths()[0], std::path::absolute(&path).unwrap());
}

/// A path too long for the status line lets its folders go and keeps the
/// file's name whole, in what a save says and in what an open says.
#[test]
fn a_long_name_in_a_deep_folder_is_said_whole_on_save_and_open() {
    let directory = Scratch::new("deep-name");
    let folders = directory
        .join("a folder with a long name of its own")
        .join("and another folder under that one")
        .join("and a third, to be sure of it");
    std::fs::create_dir_all(&folders).unwrap();
    let name = "dragon head, final version three, for the show.hani";
    assert!((30..=58).contains(&name.chars().count()));
    let path = folders.join(name);
    let last = format!("{}{name}", std::path::MAIN_SEPARATOR);

    let mut saver = app_with_unsaved_work();
    update(&mut saver, Message::Save(SaveMessage::Chosen(Some(path.clone()))));
    let _ = saver.settle_saves();
    let said = saver.status.strip_prefix("saved ").expect(&saver.status);
    assert!(said.ends_with(&last), "save said: {}", saver.status);
    assert!(said.starts_with('…'), "save said: {}", saver.status);
    assert!(said.chars().count() <= crate::files::MOST_SHOWN, "save said: {}", saver.status);

    let mut reopened = app();
    update(&mut reopened, Message::Document(DocumentMessage::OpenChosen(Some(path))));
    let said = reopened.status.strip_prefix("opened ").expect(&reopened.status);
    assert!(said.ends_with(&last), "open said: {}", reopened.status);
    assert!(said.chars().count() <= crate::files::MOST_SHOWN, "open said: {}", reopened.status);
}

/// The window's title and the header show a file's name as a status line
/// does: a line break in it is no part of either (issue 498).
#[test]
fn the_title_is_one_line_whatever_the_file_is_called() {
    let mut app = app();
    app.project_path = Some(std::path::PathBuf::from("models/dragon\nhead.hani"));
    assert_eq!(app.title(), "dragonhead.hani - HaniSculpt");
}

/// A file that has been moved or deleted should stop being offered, rather
/// than sitting in the menu failing every time it is clicked.
#[test]
fn opening_a_missing_recent_file_drops_it_from_the_list() {
    let directory = Scratch::new("recent-missing");
    let gone = directory.join("gone.hani");

    let mut app = app();
    app.recent = crate::recent::Recent::load_from(Some(directory.join("recent")));
    app.recent.record(&gone);
    assert_eq!(app.recent.paths().len(), 1);

    app.open_project(&gone);
    assert!(app.status.contains("could not"), "reported: {}", app.status);
    assert!(app.recent.is_empty(), "a file that cannot be opened stayed in the list");
}

/// A project saved by an older build is refused by its number, and the
/// status line says so in words a user can act on (issue 436): it was made
/// by an older build, and this one cannot open it. Opened as a user opens
/// one, from the recent list, so the words are the ones on the screen.
///
/// The older file is a real save with the container version (bytes 8..10)
/// put back by one, which is the shape an older build's file has where it
/// matters: everything after that number is never looked at.
///
/// The sculpt in hand is left whole: its document, its undo history, its
/// file, its title and its unsaved mark.
#[test]
fn a_project_from_an_older_build_says_so_on_the_status_line() {
    let directory = Scratch::new("older-project");
    let own = directory.join("sculpt.hani");
    let path = directory.join("older.hani");
    let mut saver = app_with_unsaved_work();
    saver.save_project(&own);
    let mut bytes = std::fs::read(&own).expect("the save should be there");
    let container = u16::from_le_bytes([bytes[8], bytes[9]]);
    bytes[8..10].copy_from_slice(&(container - 1).to_le_bytes());
    std::fs::write(&path, &bytes).expect("write failed");

    // Opened over the sculpt just saved, which a refused open leaves as it
    // was. (Over unsaved work the open would wait on the discard card.)
    let mut opener = saver;
    let written = |app: &Hani| {
        let mut out = Vec::new();
        hani_core::project::write(&mut out, &app.doc, &app.project_state()).expect("write failed");
        out
    };
    let held =
        |app: &Hani| (app.history.stats(), app.project_path.clone(), app.title(), app.unsaved);
    let before = written(&opener);
    let before_held = held(&opener);
    assert!(before_held.0.undo_entries > 0, "the fixture left nothing to undo");
    update(&mut opener, Message::Document(DocumentMessage::OpenRecent(path.clone())));

    assert_same_bytes(&std::fs::read(&path).expect("read failed"), &bytes, "the older file");
    assert!(written(&opener) == before, "a refused open changed the document in hand");
    assert_eq!(
        held(&opener),
        before_held,
        "a refused open changed the history, the file, the title or the unsaved mark"
    );
    assert!(
        opener.status.starts_with("could not read ")
            && opener.status.ends_with(": made by an older build; this build cannot open it"),
        "the status line said: {}",
        opener.status
    );
}

/// A crash net this build cannot read is kept, not overwritten.
///
/// **This is a data-loss guard, and the loss is silent.** The updater
/// supports downgrade, so an older build can meet a newer build's autosave;
/// it refuses to open it, says so, and then the 120-second timer replaces
/// the only copy of the user's work with whatever is on screen.
///
/// The unreadable file is manufactured by bumping the FIELD version in the
/// header of a real autosave, which is exactly the shape a downgrade
/// produces -- rather than by writing rubbish, which would prove only that
/// rubbish is refused.
#[test]
fn an_autosave_this_build_cannot_read_is_kept_rather_than_overwritten() {
    let directory = Scratch::new("autosave-unreadable");
    let path = directory.join("autosave.hani");

    // A genuine autosave first, so the bytes are real in every other way.
    let mut app = app_with_unsaved_work();
    app.net = crate::app::net::Net::at(path.clone());
    app.write_autosave();
    let good = std::fs::read(&path).expect("the autosave should be there");

    // Bytes 10..12 are the field version, and this build reads exactly the
    // one it writes (issue 436), so one past it is a newer build's.
    let mut from_the_future = good.clone();
    let version = u16::from_le_bytes([good[10], good[11]]) + 1;
    from_the_future[10..12].copy_from_slice(&version.to_le_bytes());
    assert!(
        hani_core::project::read_outline(&mut from_the_future.as_slice()).is_err(),
        "a field version past this build's was read"
    );
    std::fs::write(&path, &from_the_future).expect("write failed");
    drop(app);

    let mut older = Hani::with_tablet(crate::tablet::Tablet::inert());
    older.net = crate::app::net::Net::at(path.clone());
    let said = older.settle_net_at_start();
    let aside = directory.join("autosave-unreadable-1.hani");
    assert!(said.ends_with(&format!("kept as {}", crate::files::shown_path(&aside))), "{said}");

    assert!(!path.exists(), "the unreadable autosave was left where the timer would clobber it");
    assert!(aside.exists(), "it was moved somewhere that does not exist");
    assert_eq!(
        std::fs::read(&aside).expect("read failed"),
        from_the_future,
        "the kept file is not the bytes that were there"
    );

    // A second one does not overwrite the first.
    std::fs::write(&path, &from_the_future).expect("write failed");
    older.net = crate::app::net::Net::at(path.clone());
    let said = older.settle_net_at_start();
    assert!(said.ends_with("autosave-unreadable-2.hani"), "{said}");
    assert!(aside.exists(), "the second refusal destroyed the first one");

    // And a file this build CAN read is left exactly where it is.
    std::fs::write(&path, &good).expect("write failed");
    older.net = crate::app::net::Net::at(path.clone());
    assert_eq!(
        older.settle_net_at_start(),
        "an autosave from a previous session is in File > Recover",
        "a good autosave was not offered"
    );
    assert!(path.exists(), "a readable autosave was taken away from File > Recover");
}

/// A net is set aside under a name where nothing is: a link there that
/// names nothing, which a look by name does not find, is passed over and
/// left a link, not renamed over.
#[cfg(unix)]
#[test]
fn an_autosave_set_aside_is_not_put_over_what_is_there() {
    let directory = Scratch::new("autosave-aside-taken");
    let path = directory.join("autosave.hani");
    std::fs::write(&path, b"not a project").expect("write failed");
    let link = directory.join("autosave-unreadable-1.hani");
    std::os::unix::fs::symlink(directory.join("nowhere"), &link).expect("a link");

    let mut older = Hani::with_tablet(crate::tablet::Tablet::inert());
    older.net = crate::app::net::Net::at(path.clone());
    let said = older.settle_net_at_start();
    let aside = directory.join("autosave-unreadable-2.hani");
    assert!(said.ends_with(&format!("kept as {}", crate::files::shown_path(&aside))), "{said}");
    assert_eq!(std::fs::read(&aside).ok().as_deref(), Some(&b"not a project"[..]));
    assert!(std::fs::symlink_metadata(&link).expect("the link").is_symlink());
}

/// A crash net whose outline reads and whose sections do not is offered at
/// start-up, since the outline is all that is looked at there, and refused
/// whole by Recover. It is then set aside at once, as one refused at start-up
/// is: a stroke after the refusal makes the next autosave due, and that write
/// would put the document on screen over the only copy of the work.
#[test]
fn an_autosave_recover_refuses_is_kept_from_the_next_autosave() {
    let directory = Scratch::new("autosave-damaged-section");
    let places = crate::paths::Places::under(&directory);
    let path = places.state_file("autosave.hani").expect("a test's places have a state folder");

    // A genuine net, with one section after it that this build has no row
    // for, so that its header and node table are sound.
    let mut saver = app_with_unsaved_work();
    saver.net = crate::app::net::Net::at(path.clone());
    saver.write_autosave();
    let mut damaged = std::fs::read(&path).expect("the autosave should be there");
    damaged.extend_from_slice(b"HANIXXXX");
    damaged.extend_from_slice(&0u64.to_le_bytes());
    assert!(hani_core::project::read_outline(&mut damaged.as_slice()).is_ok());
    assert!(hani_core::project::read(&mut damaged.as_slice()).is_err());
    std::fs::write(&path, &damaged).expect("write failed");
    drop(saver);

    let mut app = app_over(places);
    assert_eq!(app.status, "an autosave from a previous session is in File > Recover");
    update(&mut app, Message::Document(DocumentMessage::RecoverAutosave));
    assert!(
        app.status.starts_with("could not read ")
            && app.status.contains("; kept as ")
            && app.status.ends_with("autosave-unreadable-1.hani"),
        "the refusal said: {}",
        app.status
    );

    // The next thing the user does, and the write it makes due.
    press(&mut app, centre_of_viewport());
    release(&mut app);
    app.write_autosave();

    let aside = path.with_file_name("autosave-unreadable-1.hani");
    assert_eq!(
        std::fs::read(&aside).ok(),
        Some(damaged),
        "the net Recover refused was not kept where the autosave does not write"
    );
}

/// A crash net that says it holds more bricks than its file has bytes for, of
/// the body or of paint, is damaged and not large (issue 824): no memory would
/// open it, so it is refused by the same road as Open, and set aside as any
/// damaged one is. The document on screen is left as it was (issue 529).
#[test]
fn an_autosave_that_claims_more_than_the_file_has_is_set_aside_as_damaged() {
    type Claim = fn(&mut Vec<u8>);
    let bodies: Claim = |net| {
        // The count of the one body there is, after the table of nodes.
        assert_eq!(net[60..64], 1_u32.to_le_bytes(), "the fixture holds one body");
        net[108..116].copy_from_slice(&(1_u64 << 40).to_le_bytes());
    };
    let paint: Claim = |net| {
        net.extend_from_slice(b"HANIPAIN");
        net.extend_from_slice(&8_u64.to_le_bytes());
        net.extend_from_slice(&1_u32.to_le_bytes());
        net.extend_from_slice(&u32::MAX.to_le_bytes());
    };
    let claims = [(bodies, "the file ends part way through"), (paint, "its paint cannot be read")];
    for (claim, said) in claims {
        let directory = Scratch::new("autosave-absurd-claim");
        let places = crate::paths::Places::under(&directory);
        let path = places.state_file("autosave.hani").expect("a test's state folder");

        let mut saver = app_with_unsaved_work();
        saver.net = crate::app::net::Net::at(path.clone());
        saver.write_autosave();
        let mut net = std::fs::read(&path).expect("the autosave should be there");
        claim(&mut net);
        std::fs::write(&path, &net).expect("write failed");
        drop(saver);

        let mut app = app_over(places);
        let before = digest(&app);
        update(&mut app, Message::Document(DocumentMessage::RecoverAutosave));
        let aside = path.with_file_name("autosave-unreadable-1.hani");
        assert!(
            app.status.starts_with("could not read ")
                && app.status.contains(said)
                && app.status.ends_with(&format!("; kept as {}", crate::files::shown_path(&aside))),
            "{said}: the refusal said: {}",
            app.status
        );
        assert_eq!(std::fs::read(&aside).ok(), Some(net), "{said}: it was not kept as it was");
        assert!(!path.exists() && app.net.read().is_none(), "{said}: it is offered still");
        assert_eq!(digest(&app), before, "{said}: it put something in the document");
        assert!(!app.unsaved, "{said}: it marked the document as changed");
    }
}

#[test]
fn the_autosave_round_trips_but_is_not_a_save() {
    let directory = Scratch::new("autosave");
    let mut app = app_with_unsaved_work();
    app.net = crate::app::net::Net::at(directory.join("autosave.hani"));
    let probe = Vec3::ZERO;
    let sculpted = app.doc.active_volume().sample_world(probe);

    app.write_autosave();

    assert!(wrote_a_net(&app), "nothing was written");
    assert!(app.unsaved, "the autosave cleared the unsaved marker, so quitting would not ask");
    assert!(app.project_path.is_none(), "the autosave claimed to be the document's file");

    let mut recovered = Hani::with_tablet(crate::tablet::Tablet::inert());
    recovered.net = crate::app::net::Net::offering(app.net.written().expect("a net").to_path_buf());
    app.net.let_go();
    recovered.recover_autosave();

    assert_eq!(
        recovered.doc.active_volume().sample_world(probe),
        sculpted,
        "the field came back different"
    );
    assert!(
        recovered.project_path.is_none(),
        "a recovered autosave adopted its own path, so the next Save would write back into \
         the crash net instead of asking for a real file"
    );
    assert!(recovered.unsaved, "a recovered autosave must still want saving somewhere real");
    assert!(recovered.recent.is_empty(), "the crash net was listed as a recent document");
}

#[test]
fn an_explicit_save_throws_the_crash_net_away() {
    let directory = Scratch::new("autosave-cleared");
    let mut app = app_with_unsaved_work();
    app.net = crate::app::net::Net::at(directory.join("autosave.hani"));
    app.recent = crate::recent::Recent::load_from(Some(directory.join("recent")));
    app.write_autosave();
    assert!(wrote_a_net(&app));

    app.save_project(&directory.join("sculpt.hani"));
    assert!(app.status.starts_with("saved"), "save reported: {}", app.status);
    assert!(
        !wrote_a_net(&app),
        "a stale crash net survived a real save, so File > Recover would offer to restore \
         something older than the file on disk"
    );
}

/// **A failed save must leave the file it was replacing exactly as it
/// was.** Once the save opened the user's real file with
/// `File::create`, which truncates it to zero before a byte of the new
/// document is written -- so a failure part way through left the work in
/// neither place.
///
/// The failure is forced by a memory ceiling the document is past, which
/// is met with the part made and the document to be encoded: the cheapest way
/// to make the write fail without depending on permissions (root may write
/// anywhere), a full disk or a mocked filesystem.
#[test]
fn a_save_that_fails_leaves_the_previous_file_and_the_crash_net_alone() {
    let directory = Scratch::new("save-atomic");
    let path = directory.join("sculpt.hani");
    std::fs::write(&path, b"the previous save, which must survive").unwrap();

    let mut app = app_with_unsaved_work();
    app.net = crate::app::net::Net::at(directory.join("autosave.hani"));
    app.recent = crate::recent::Recent::load_from(Some(directory.join("recent")));
    app.write_autosave();
    assert!(wrote_a_net(&app), "the fixture needs a crash net to protect");

    let past = charged(&app) - 1;
    with_ceiling(&mut app, past);
    app.save_project(&path);

    assert!(app.status.starts_with("could not write"), "a failed save reported: {}", app.status);
    assert!(app.status.contains("ceiling"), "{}", app.status);
    assert_eq!(
        std::fs::read(&path).unwrap(),
        b"the previous save, which must survive",
        "a failed save destroyed the file it was replacing"
    );
    assert!(app.unsaved, "a failed save cleared the unsaved marker");
    assert!(app.project_path.is_none(), "a failed save adopted the path anyway");
    assert!(wrote_a_net(&app), "a failed save deleted the crash net");
    assert!(no_part_in(&directory), "a failed save left its part");
}

/// A save whose file cannot even be begun, its folder being gone, fails by
/// the same answer as any other, and puts the marker back.
#[test]
fn a_save_into_a_folder_that_is_gone_says_so() {
    let directory = Scratch::new("save-folder-gone");
    let mut app = app_with_unsaved_work();
    app.net = crate::app::net::Net::at(directory.join("autosave.hani"));
    app.save_project(&directory.join("gone").join("sculpt.hani"));
    assert!(app.status.starts_with("could not write"), "{}", app.status);
    assert!(app.unsaved && app.project_path.is_none());
}

/// A save over a file its person marked read-only is refused, as a write
/// in place of it is: the file stays as it was and the work stays unsaved.
#[test]
fn a_save_over_a_file_marked_read_only_is_refused() {
    let directory = Scratch::new("save-marked");
    let path = directory.join("sculpt.hani");
    std::fs::write(&path, b"a save its person marked read-only").unwrap();
    if !crate::files::mark_read_only(&path) {
        return;
    }
    let why = crate::files::refused_write(&path).expect("a file marked read-only");
    let mut app = app_with_unsaved_work();
    app.recent = crate::recent::Recent::load_from(Some(directory.join("recent")));

    app.save_project(&path);

    assert!(app.status.starts_with("could not write"), "reported: {}", app.status);
    assert!(app.status.contains(&why), "reported: {}", app.status);
    assert_eq!(std::fs::read(&path).unwrap(), b"a save its person marked read-only");
    assert!(std::fs::metadata(&path).unwrap().permissions().readonly());
    assert!(app.unsaved, "a refused save cleared the unsaved marker");
    assert!(no_part_in(&directory), "a refused save left its part");
}

/// Whether nothing in `folder` is a part of the one writer's.
fn no_part_in(folder: &std::path::Path) -> bool {
    crate::files::parts_in(folder).is_empty()
}

/// A save that works leaves the file and nothing else: no part beside it
/// for the user to find and wonder about.
#[test]
fn a_save_that_works_leaves_no_part_behind() {
    let directory = Scratch::new("save-tidy");
    let path = directory.join("sculpt.hani");
    let mut app = app_with_unsaved_work();
    app.net = crate::app::net::Net::at(directory.join("autosave.hani"));
    app.recent = crate::recent::Recent::load_from(Some(directory.join("recent")));

    app.save_project(&path);

    assert!(app.status.starts_with("saved"), "save reported: {}", app.status);
    assert!(path.is_file(), "the file was not written");
    assert!(no_part_in(&directory), "the part the save writes through was left on disk");
}

/// **Save, then a Save that fails, by the messages a user sends:** the
/// first file still opens as the work it held, and the status line says
/// the second did not happen (issue 477).
#[test]
fn a_failed_save_by_its_messages_leaves_the_last_save_openable_and_says_so() {
    let directory = Scratch::new("save-by-messages");
    let path = directory.join("sculpt.hani");
    let mut working = app_with_unsaved_work();
    working.net = crate::app::net::Net::at(directory.join("autosave.hani"));
    working.recent = crate::recent::Recent::load_from(Some(directory.join("recent")));
    let open = |recent: &str| {
        let mut opened = app();
        opened.recent = crate::recent::Recent::load_from(Some(directory.join(recent)));
        update(&mut opened, Message::Document(DocumentMessage::OpenChosen(Some(path.clone()))));
        assert_eq!(
            opened.project_path.as_deref(),
            Some(path.as_path()),
            "it did not open: {}",
            opened.status
        );
        opened
    };

    update(&mut working, Message::Save(SaveMessage::Chosen(Some(path.clone()))));
    let _ = working.settle_saves();
    assert!(working.status.starts_with("saved"), "the first save reported: {}", working.status);
    let first = open("first-recent");
    assert!(same_field(&first, &working), "the first save did not hold the work");

    // More work, and a Save that is past the memory ceiling.
    press(&mut working, centre_of_viewport());
    release(&mut working);
    assert!(working.unsaved, "the second stroke changed nothing");
    assert!(!same_field(&first, &working), "the second stroke carved nothing");
    let past = charged(&working) - 1;
    with_ceiling(&mut working, past);
    update(&mut working, Message::Save(SaveMessage::Requested));
    let _ = working.settle_saves();

    assert!(
        working.status.starts_with("could not write"),
        "the failed save reported: {}",
        working.status
    );
    assert!(working.unsaved, "a failed save cleared the unsaved marker");
    assert!(no_part_in(&directory), "the failed save left its part");

    assert!(same_field(&open("opened-recent"), &first), "the file is not the first save's work");
}

/// **An autosave that fails leaves the last one whole.** The status line has
/// it once, and is after that the user's again, for what they asked
/// (`Hani::autosave_failed`).
#[test]
fn a_failed_autosave_leaves_the_last_one_recoverable() {
    let directory = Scratch::new("autosave-fails");
    let path = directory.join("autosave.hani");
    let mut app = app_with_unsaved_work();
    app.net = crate::app::net::Net::at(path.clone());
    app.write_autosave();
    let kept = std::fs::read(&path).expect("the first autosave was not written");
    // As the next start would, with this session gone.
    let recovered = |app: &mut Hani| {
        app.net.let_go();
        let mut recovered = Hani::with_tablet(crate::tablet::Tablet::inert());
        recovered.net = crate::app::net::Net::offering(path.clone());
        recovered.recover_autosave();
        recovered.net = crate::app::net::Net::off();
        recovered
    };
    let first = recovered(&mut app);
    assert!(same_field(&first, &app), "the first autosave did not hold the work");

    press(&mut app, centre_of_viewport());
    release(&mut app);
    assert!(!same_field(&first, &app), "the second stroke carved nothing");
    let blocked = crate::files::InTheWay::of(&path);
    app.write_autosave();
    assert!(app.status.starts_with("could not autosave: "), "{}", app.status);
    app.status = Status::told("what the user last did");
    app.write_autosave();

    assert_eq!(app.status, "what the user last did", "it was said at the second try as well");
    assert_same_bytes(&std::fs::read(&path).unwrap(), &kept, "the last autosave, one failed");
    drop(blocked);
    assert!(!app.autosave_left_a_part(), "the failed autosave left its part");

    assert!(same_field(&recovered(&mut app), &first), "the crash net was not the first's work");
}

/// The save reads its own output back before it deletes the crash net.
///
/// `clear_autosave` used to run on the writer's word alone: a write that
/// reported success and produced a file this build will not open took the
/// user's work, cleared the unsaved marker and deleted the one copy that
/// could have recovered it. The check is the header and the node table
/// only, which is a few hundred bytes whatever the sculpt weighs.
///
/// Driven here by changing the document *after* the file is written, which
/// is the same disagreement a partial write would produce and the only one
/// a test can stage without a mocked filesystem.
#[test]
fn the_save_verification_notices_a_file_that_is_not_this_document() {
    let directory = Scratch::new("save-verify");
    let path = directory.join("sculpt.hani");
    let mut app = app_with_unsaved_work();
    app.net = crate::app::net::Net::at(directory.join("autosave.hani"));
    app.recent = crate::recent::Recent::load_from(Some(directory.join("recent")));

    app.save_project(&path);
    assert!(app.status.starts_with("saved"), "save reported: {}", app.status);
    assert!(app.verify_written(&path).is_ok(), "a file just written failed its own check");

    // One more body than the file on disk knows about.
    let second = hani_core::Volume::new(app.doc.voxel_size());
    app.doc.add_body("Body 2", second);
    let problem = app.verify_written(&path).expect_err("a stale file passed the check");
    assert!(problem.contains("2"), "the mismatch did not say what it found: {problem}");
}

/// **A save really refuses on that verification**: the test above shows
/// the check works, not that anything calls it, and the gate it is in is
/// the one standing between an unreadable file and `clear_autosave`.
///
/// Driven through the save's own door, [`super::writer::Writing::write_checked`],
/// with the check the save makes and a writer that writes something else
/// than the document: what a write that reported success and made garbage
/// looks like. The file before it survives and nothing is left beside it.
#[test]
fn a_save_that_does_not_read_back_as_the_document_keeps_the_previous_file() {
    use super::writer::{Unsaved, Writing};
    use crate::files::{Links, Replacement};
    let directory = Scratch::new("save-unreadable");
    let path = directory.join("sculpt.hani");
    std::fs::write(&path, b"the previous save, which must survive").unwrap();
    let app = app_with_unsaved_work();

    let meant = || hani_core::project::Outline::of(&app.doc);
    let writing = Writing::of(app.copied());
    let part = || Replacement::begin(&path, Links::Follow).unwrap();

    let saved = writing.write_checked(part(), |out| {
        out.write_all(b"not a sculpt at all, though every write reported success")
            .map_err(Unsaved::written)?;
        Ok(meant())
    });

    assert!(matches!(saved, Err(Unsaved::Written(_))), "garbage was let through: {saved:?}");
    // Nor does one that stops half way, as on a full disk.
    let saved = writing.write_checked(part(), |out| {
        out.write_all(&[7; 100_000]).map_err(Unsaved::written)?;
        Err(Unsaved::written("no space left on device"))
    });
    assert!(matches!(saved, Err(Unsaved::Written(_))), "half a file was let through: {saved:?}");
    assert_eq!(
        std::fs::read(&path).unwrap(),
        b"the previous save, which must survive",
        "an unverifiable save replaced the file it could not prove it had written"
    );
    assert!(no_part_in(&directory), "the part was left on disk after the check refused it");

    // And the same door lets the real document through.
    writing.write(Ok(part())).expect("the document itself was refused");
    assert!(app.verify_written(&path).is_ok());
}

/// The last failure arm, and the only one reached with a good file in hand:
/// the write worked, the read-back agreed, and the rename still failed.
///
/// It is here for two reasons. It is the one arm that runs *after* the
/// verification, so reaching it at all proves execution got past that gate
/// rather than around it. And it is the arm where the part holds the
/// user's only new copy, so leaving it behind, or clearing `unsaved`
/// because the bytes did reach a disk somewhere, would both be wrong.
///
/// The failure is forced by putting a DIRECTORY at the TARGET, which makes
/// `rename` fail with `EISDIR` while leaving every step before it -- create,
/// write, verify -- entirely successful.
#[test]
fn a_save_that_cannot_replace_the_target_keeps_the_crash_net() {
    let directory = Scratch::new("save-rename");
    let path = directory.join("sculpt.hani");
    std::fs::create_dir_all(&path).unwrap();

    let mut app = app_with_unsaved_work();
    app.net = crate::app::net::Net::at(directory.join("autosave.hani"));
    app.recent = crate::recent::Recent::load_from(Some(directory.join("recent")));
    app.write_autosave();
    assert!(wrote_a_net(&app), "the fixture needs a crash net to protect");

    app.save_project(&path);

    assert!(app.status.contains("could not replace"), "a failed rename reported: {}", app.status);
    assert!(app.unsaved, "a failed rename cleared the unsaved marker");
    assert!(app.project_path.is_none(), "a failed rename adopted the path anyway");
    assert!(wrote_a_net(&app), "a failed rename deleted the crash net");
    assert!(
        no_part_in(&directory),
        "a failed rename left the part behind, where the user would find a file \
         holding work the application says is unsaved"
    );
}

#[test]
fn the_autosave_tick_waits_for_the_interval_and_for_the_stroke_to_end() {
    let directory = Scratch::new("autosave-tick");
    let mut app = app();
    app.net = crate::app::net::Net::at(directory.join("autosave.hani"));

    // Clean document: nothing to protect, so nothing is written however
    // long it has been.
    app.last_autosave = hani_core::testing::ago(Duration::from_secs(600));
    let _ = app.maybe_autosave();
    assert!(!wrote_a_net(&app), "a clean document was autosaved");

    // Dirty, but the interval has not elapsed.
    press(&mut app, centre_of_viewport());
    release(&mut app);
    app.last_autosave = Instant::now();
    let _ = app.maybe_autosave();
    assert!(!wrote_a_net(&app), "it autosaved before the interval was up");

    // Dirty and overdue, but mid-drag: a write here reads as a stutter in
    // the brush.
    app.last_autosave = hani_core::testing::ago(Duration::from_secs(600));
    press(&mut app, centre_of_viewport());
    let _ = app.maybe_autosave();
    assert!(!wrote_a_net(&app), "it autosaved in the middle of a stroke");

    // Released, dirty and overdue -- but the pointer only just stopped, so
    // the write still waits for the pause.
    release(&mut app);
    let _ = app.maybe_autosave();
    assert!(
        !wrote_a_net(&app),
        "it autosaved the instant the pointer stopped, with the hand still at work"
    );

    // Once the pointer has been still long enough, it writes, on another
    // thread. See `app/autosave.rs`.
    app.last_activity = hani_core::testing::ago(Duration::from_secs(60));
    let _ = app.maybe_autosave();
    app.autosave.writer.settle_or_fail();
    assert!(wrote_a_net(&app), "an overdue autosave never happened after a pause");
}

#[test]
fn a_bad_file_reports_and_changes_nothing() {
    let directory = Scratch::new("bad");
    let path = directory.join("not-a-sculpt.hani");
    std::fs::write(&path, b"this is not a sculpt").unwrap();

    let mut app = app();
    let before = app.doc.active_volume().brick_coords().count();
    app.open_project(&path);

    assert!(app.status.contains("not a HaniSculpt file"), "reported: {}", app.status);
    assert_eq!(
        app.doc.active_volume().brick_coords().count(),
        before,
        "a failed open lost the model"
    );
    assert!(app.project_path.is_none(), "a failed open claimed the file");

    app.open_project(&directory.join("does-not-exist.hani"));
    assert!(app.status.contains("could not open"), "reported: {}", app.status);
    assert_eq!(app.doc.active_volume().brick_coords().count(), before);
}

#[test]
fn resetting_discards_history_that_refers_to_the_old_model() {
    // Undoing into a volume the entry was not recorded against would splice
    // pieces of the discarded model back in.
    let mut app = app();
    press(&mut app, centre_of_viewport());
    release(&mut app);
    assert!(app.history.can_undo());

    // Reset now goes through the unsaved-work prompt, because it discards
    // the document. Answering Discard is what the button used to do on its
    // own; the history assertions below are unchanged.
    update(&mut app, Message::Document(DocumentMessage::ResetSphere));
    update(&mut app, Message::Save(SaveMessage::ConfirmAnswered(ConfirmChoice::Discard)));

    assert!(!app.history.can_undo(), "reset must clear history");
    assert!(!app.history.can_redo());
}

/// How long a save holds the thread that draws (issue 518), for the two
/// documents of [`what_syncing_costs`]: at the press, by the message the
/// file dialog sends, of which the copy of the document is timed alone too,
/// and at the answer. And how long the save takes from the one to the other,
/// on the thread that writes, and how long of that it holds its copy, which
/// is what a change with no room beside it waits for (issue 747). And what a
/// dab of Draw takes, made at once after the press and so while the copy is
/// held, and made with no save under way.
/// Printed, not asserted; the folder is named as there.
///
/// ```text
/// HANI_MEASURE_IN=<folder> cargo test --release -p hani-app -- --ignored --nocapture what_a_save_holds
/// ```
#[test]
#[ignore = "a measurement, not a test"]
fn what_a_save_holds() {
    use std::time::Instant;
    let folder = match std::env::var_os("HANI_MEASURE_IN") {
        Some(parent) => Scratch::under(std::path::Path::new(&parent), "saving"),
        None => Scratch::new("saving"),
    };
    let mut app = painted_all_over();
    app.net = crate::app::net::Net::at(folder.join("autosave.hani"));
    app.recent = crate::recent::Recent::load_from(Some(folder.join("recent")));
    update(&mut app, Message::Brush(BrushMessage::Kind(BrushKind::Draw)));
    let dab = |app: &mut Hani| {
        let began = Instant::now();
        press(app, centre_of_viewport());
        release(app);
        began.elapsed()
    };
    for (what, finer) in
        [("painted ball", None), ("a third of the voxel", Some(VOXEL_SIZE_MM / 3.0))]
    {
        if let Some(voxel) = finer {
            resampled_to(&mut app, voxel);
        }
        let path = folder.join("kept.hani");
        let mut spent = [const { Vec::new() }; 7];
        for _ in 0..11 {
            let began = Instant::now();
            let copy = app.doc.snapshot();
            spent[0].push(began.elapsed());
            drop(copy);
            let began = Instant::now();
            update(&mut app, Message::Save(SaveMessage::Chosen(Some(path.clone()))));
            spent[1].push(began.elapsed());
            while app.saves.copies_held() > 0 {
                std::thread::sleep(std::time::Duration::from_micros(50));
            }
            spent[6].push(began.elapsed());
            app.autosave.writer.settle();
            spent[2].push(began.elapsed());
            let began = Instant::now();
            update(&mut app, Message::Save(SaveMessage::Answered));
            spent[3].push(began.elapsed());
            assert!(app.status.starts_with("saved"), "{}", app.status);
        }
        // The dabs after all the presses: one between two presses leaves the
        // allocator memory that the next copy is made in for less.
        for _ in 0..11 {
            update(&mut app, Message::Save(SaveMessage::Chosen(Some(path.clone()))));
            spent[4].push(dab(&mut app));
            app.autosave.writer.settle();
            update(&mut app, Message::Save(SaveMessage::Answered));
            update(&mut app, Message::Undo);
            spent[5].push(dab(&mut app));
            update(&mut app, Message::Undo);
        }
        let held = app.doc.active_volume().stats();
        println!(
            "{what}, charged {} bytes, {} bytes of file, {} dense bricks and {} of paint, of 11:",
            hani_core::project::charged(&app.doc),
            std::fs::metadata(&path).unwrap().len(),
            held.dense_bricks,
            held.paint_dense_bricks
        );
        let named = [
            "the copy alone",
            "the press",
            "until it is down",
            "the answer",
            "a dab while it is written",
            "a dab with no save",
            "until its copy is let go",
        ];
        for (name, mut spent) in named.into_iter().zip(spent) {
            spent.sort();
            let ms = |at: usize| spent[at].as_secs_f64() * 1000.0;
            println!("  {name}: median {:.2} ms, worst {:.2} ms", ms(5), ms(10));
        }
    }
}

/// What syncing costs a replacement, for the rule of issue 477: the
/// `sync_all` of the file before its rename and the sync of its folder
/// after, each timed alone, for a settings-sized file, for the starting
/// ball painted all over, and for that ball resampled to a third of the
/// voxel. Printed, not asserted. The folder is `HANI_MEASURE_IN`, or the
/// temporary directory, which on many machines is in memory and syncs for
/// nothing: name a folder on the disk a user's files are kept on.
///
/// ```text
/// HANI_MEASURE_IN=<folder> cargo test --release -p hani-app -- --ignored --nocapture what_syncing_costs
/// ```
#[test]
#[ignore = "a measurement, not a test"]
fn what_syncing_costs() {
    use std::io::Write as _;
    use std::time::Instant;
    let folder = match std::env::var_os("HANI_MEASURE_IN") {
        Some(parent) => Scratch::under(std::path::Path::new(&parent), "syncing"),
        None => Scratch::new("syncing"),
    };

    let project = |app: &Hani| {
        let mut bytes = Vec::new();
        hani_core::project::write(&mut bytes, &app.doc, &app.project_state()).unwrap();
        bytes
    };
    let mut app = painted_all_over();
    let painted = project(&app);
    resampled_to(&mut app, VOXEL_SIZE_MM / 3.0);
    let large = project(&app);

    let median = |mut ms: Vec<f64>| {
        ms.sort_by(f64::total_cmp);
        ms[ms.len() / 2]
    };
    for (what, bytes) in
        [("2 KB", vec![b'x'; 2048]), ("painted ball", painted), ("a third of the voxel", large)]
    {
        let (mut writes, mut files, mut folders) = (Vec::new(), Vec::new(), Vec::new());
        let path = folder.join("kept");
        for _ in 0..21 {
            let part = folder.join(".part");
            let began = Instant::now();
            let mut file = std::fs::File::create(&part).unwrap();
            file.write_all(&bytes).unwrap();
            writes.push(began.elapsed().as_secs_f64() * 1000.0);
            let began = Instant::now();
            file.sync_all().unwrap();
            files.push(began.elapsed().as_secs_f64() * 1000.0);
            drop(file);
            std::fs::rename(&part, &path).unwrap();
            let began = Instant::now();
            std::fs::File::open(&folder).unwrap().sync_all().unwrap();
            folders.push(began.elapsed().as_secs_f64() * 1000.0);
        }
        let worst = files.iter().copied().fold(0.0, f64::max);
        println!(
            "{what}, {} bytes: write {:.2} ms, sync of the file {:.2} ms, sync of the folder \
             {:.2} ms (medians of 21; the worst sync of the file {worst:.2} ms)",
            bytes.len(),
            median(writes),
            median(files),
            median(folders),
        );
    }
}
