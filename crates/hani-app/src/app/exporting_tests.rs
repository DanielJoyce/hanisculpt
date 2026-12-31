// SPDX-License-Identifier: AGPL-3.0-only

//! Exports beside the window (issue 518).

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::RecvTimeoutError;

use super::super::lighting::{LightingMessage, Unpainted};
use super::super::save_waits::{PATIENCE, READING};
use super::super::test_support::*;
use super::super::*;
use super::*;
use crate::files::is_part;
use hani_core::testing::Scratch;

/// Every file in `folder`, by its name.
fn files_in(folder: &Path) -> BTreeMap<String, Vec<u8>> {
    std::fs::read_dir(folder)
        .expect("the folder")
        .map(|entry| {
            let entry = entry.expect("an entry");
            let name = entry.file_name().to_string_lossy().into_owned();
            (name, std::fs::read(entry.path()).unwrap_or_default())
        })
        .collect()
}

fn no_part_in(folder: &Path) -> bool {
    files_in(folder).keys().all(|name| !is_part(name))
}

/// The older files of an export of `format`, to be there still.
fn older_files(folder: &Path, format: ExportFormat) -> BTreeMap<String, Vec<u8>> {
    let mut names = vec![format!("model.{}", format.extension())];
    if format == ExportFormat::Textured {
        names.extend(["model.mtl", "model_1.png"].map(String::from));
    }
    for name in names {
        std::fs::write(folder.join(&name), format!("the older {name}")).expect("an older file");
    }
    files_in(folder)
}

fn target(folder: &Path, format: ExportFormat) -> PathBuf {
    folder.join(format!("model.{}", format.extension()))
}

/// Two small bodies, the one in hand filled with a colour on one layer and
/// under a wash on the next.
fn painted_bodies() -> Hani {
    let mut app = with_ball(6.0);
    let mut second = hani_core::Volume::new(app.doc.voxel_size());
    second.seed_sphere(Vec3::new(20.0, 0.0, 0.0), 4.0);
    let first = app.doc.active();
    app.doc.add_body("Body 2", second);
    app.doc.set_active(first);
    app.remesh_dirty();
    update(&mut app, Message::Brush(BrushMessage::Kind(BrushKind::Paint)));
    update(&mut app, Message::PaintTouch(PaintTouchMessage::Chosen(PaintTouch::Fill)));
    update(&mut app, Message::Painting(PaintingMessage::FillLike(255)));
    press(&mut app, centre_of_viewport());
    release(&mut app);
    update(&mut app, Message::Layers(LayersMessage::Added));
    let wash = hani_core::paint::layers::Blend::Wash;
    update(&mut app, Message::Layers(LayersMessage::Blended(1, wash)));
    press(&mut app, centre_of_viewport());
    release(&mut app);
    assert!(app.doc.active_volume().layer_stack().len() > 1, "no second layer: {}", app.status);
    app.texture_size = 256;
    app
}

/// Begin an export of `format` to `folder` with its thread held.
pub(in crate::app) fn held_export(
    app: &mut Hani,
    format: ExportFormat,
    folder: &Path,
) -> long_work::Hold {
    let hold = app.long_work.hold_the_next();
    update(app, Message::Export(ExportMessage::Chosen(format, Some(target(folder, format)))));
    assert!(app.long_work.is_running(), "no export was begun: {}", app.status);
    hold
}

/// Let `hold` go, and do a frame with what came of it, and what that asks for.
fn let_go(app: &mut Hani, hold: long_work::Hold) {
    drop(hold);
    app.long_work.wait_for_the_answer();
    a_frame_and_its_answers(app);
}

fn a_frame_and_its_answers(app: &mut Hani) {
    // A first frame asks the window for what no test's window answers.
    let _ = (app.ask_the_monitor(), app.ask_for_the_pen());
    let mut tasks = vec![app.update(Message::Frame)];
    while let Some(task) = tasks.pop() {
        for answer in answers_of(task) {
            if let iced_runtime::Action::Output(message) = answer {
                tasks.push(app.update(message));
            }
        }
    }
}

/// The file is what the document was at the press, to the byte, for every kind:
/// whatever is done before its thread has read a brick, with another document
/// in its place at the end.
#[test]
fn an_export_is_of_the_press_whatever_is_done_after_it() {
    for format in ExportFormat::ALL {
        for detail in [ExportDetail::Full, ExportDetail::Draft] {
            let (alone, beside) = (Scratch::new("export-alone"), Scratch::new("export-beside"));
            let mut app = painted_bodies();
            app.export_detail = detail;
            export_to(&mut app, format, &target(&alone, format));
            assert!(app.status.starts_with("exported 2 of 2"), "{format:?}: {}", app.status);

            let hold = held_export(&mut app, format, &beside);
            update(&mut app, Message::Brush(BrushMessage::Kind(BrushKind::Draw)));
            press(&mut app, centre_of_viewport());
            app.on_pointer(PointerEvent::Released { button: PointerButton::Left });
            assert!(app.unsaved, "the stroke changed nothing");
            update(&mut app, Message::Undo);
            update(&mut app, Message::Undo);
            update(&mut app, Message::Undo);
            update(&mut app, Message::Export(ExportMessage::DetailChanged(ExportDetail::Fine)));
            update(&mut app, Message::Export(ExportMessage::TextureSize(1024)));
            app.palette.slots.truncate(1);
            update(&mut app, Message::Lighting(LightingMessage::Material(Unpainted::Resin)));
            app.keep_lighting();
            update(&mut app, Message::Wake);
            update(&mut app, Message::Outliner(OutlinerMessage::Deleted));
            assert_eq!(app.doc.body_count(), 1, "nothing was deleted: {}", app.status);
            update(&mut app, Message::Document(DocumentMessage::NewSculpt));
            update(&mut app, Message::Save(SaveMessage::ConfirmAnswered(ConfirmChoice::Discard)));
            assert!(app.confirm.is_none() && !app.unsaved, "no new sculpt: {}", app.status);
            let_go(&mut app, hold);

            assert!(app.status.starts_with("exported 2 of 2"), "{format:?}: {}", app.status);
            assert!(files_in(&alone) == files_in(&beside), "{format:?} {detail:?}: other bytes");
        }
    }
}

/// The copy an export is made from gives the colours the document itself does,
/// under a wash too, whose shade is worked out from the shape beside the paint.
#[test]
fn an_export_has_the_colours_of_the_document() {
    let folder = Scratch::new("export-colours");
    let mut app = painted_bodies();
    export_to(&mut app, ExportFormat::Ply, &target(&folder, ExportFormat::Ply));
    let filaments = app.palette.swatches();
    let bake = Bake { filaments: &filaments, unpainted: app.bare_colour() };
    let bodies = app.doc.export_bodies(&[true, true]);
    let colours: Vec<_> = bodies
        .iter()
        .map(|(meta, mesh, _)| bake.vertex_colours(app.doc.volume(meta.id).unwrap(), mesh))
        .collect();
    let coloured: Vec<_> = bodies
        .iter()
        .zip(&colours)
        .map(|((_, mesh, _), colours)| ply::Coloured { mesh, colours })
        .collect();
    let mut meant = Vec::new();
    ply::write_all(&coloured, &mut meant).unwrap();
    assert!(files_in(&folder)["model.ply"] == meant, "the export has other colours");
}

/// An export lands under a stroke, which goes on; and nothing it does counts as
/// a change of the document.
#[test]
fn an_export_lands_with_a_stroke_in_hand() {
    let folder = Scratch::new("export-stroke");
    let mut app = with_ball(6.0);
    let hold = held_export(&mut app, ExportFormat::Stl, &folder);
    press(&mut app, centre_of_viewport());
    assert!(app.has_a_body_in_hand(), "no stroke was begun: {}", app.status);
    let history = app.history.stats();
    let_go(&mut app, hold);
    assert!(app.status.starts_with("exported 1 of 1"), "{}", app.status);
    assert!(app.has_a_body_in_hand(), "the export ended the stroke");
    assert_eq!(app.history.stats(), history);
    assert!(target(&folder, ExportFormat::Stl).is_file());
}

/// A body moved by the gizmo and not put down yet may be put back still.
#[test]
fn an_export_lands_with_the_gizmo_in_hand() {
    let folder = Scratch::new("export-gizmo");
    let mut app = with_ball(6.0);
    let hold = held_export(&mut app, ExportFormat::Stl, &folder);
    app.arm_gizmo().expect("the body can be moved");
    let mut gizmo = app.gizmo.expect("the gizmo is armed");
    gizmo.placement.translation += Vec3::X * 5.0;
    app.gizmo = Some(gizmo);
    app.rebake_gizmo();
    assert!(app.gizmo_base.is_some(), "nothing was baked: {}", app.status);
    let history = app.history.stats();
    let_go(&mut app, hold);
    assert!(app.status.starts_with("exported 1 of 1"), "{}", app.status);
    assert!(app.gizmo_base.is_some(), "the export put the gizmo down");
    assert_eq!(app.history.stats(), history);
}

/// It goes on beside the workbench, and lands there.
#[test]
fn an_export_lands_beside_the_workbench() {
    let folder = Scratch::new("export-bench");
    let mut app = with_ball(6.0);
    let hold = held_export(&mut app, ExportFormat::Stl, &folder);
    update(&mut app, Message::Workbench(WorkbenchMessage::Opened(workbench::Piece::Ball)));
    assert!(app.on_the_bench(), "{}", app.status);
    let_go(&mut app, hold);
    assert!(app.status.starts_with("exported 1 of 1"), "{}", app.status);
    assert!(app.on_the_bench() && !app.long_work.is_running());
}

/// A second export is refused with words, before a file is asked for too, and
/// so is another long work.
#[test]
fn one_export_at_a_time_and_the_second_is_told_so() {
    let folder = Scratch::new("export-second");
    let mut app = with_ball(6.0);
    let hold = held_export(&mut app, ExportFormat::Stl, &folder);
    let second = folder.join("second.obj");
    for asked in [
        Message::Export(ExportMessage::Chosen(ExportFormat::Obj, Some(second.clone()))),
        Message::Export(ExportMessage::Requested(ExportFormat::Obj)),
        Message::Export(ExportMessage::Pressed(ExportFormat::Obj)),
        Message::FitTest(FitTestMessage::Chosen(Some(second.clone()))),
        Message::Size(SizeMessage::Resample(1.0)),
    ] {
        app.status = Status::default();
        let what = format!("{asked:?}");
        update(&mut app, asked);
        assert_eq!(app.status, "still exporting model.stl", "{what}");
    }
    let_go(&mut app, hold);
    assert!(app.status.starts_with("exported"), "{}", app.status);
    assert!(!second.exists());
}

/// Stopped, it leaves every older file as it was and no part; and one to the
/// same files begun at once is what is there, however late the first thread
/// comes to its end.
#[test]
fn a_stopped_export_leaves_the_older_files_and_the_next_ones() {
    for format in ExportFormat::ALL {
        let folder = Scratch::new("export-stopped");
        let mut app = painted_bodies();
        let older = older_files(&folder, format);
        let first = held_export(&mut app, format, &folder);
        update(&mut app, Message::LongWorkStopped);
        let name = format!("model.{}", format.extension());
        assert_eq!(app.status, format!("{name} not written: stopped"));
        assert!(files_in(&folder) == older, "{format:?}: a stop wrote something");

        export_to(&mut app, format, &target(&folder, format));
        assert!(app.status.starts_with("exported"), "{}", app.status);
        let written = files_in(&folder);
        assert!(written != older);
        drop(first);
        for thread in std::mem::take(&mut app.exports.threads) {
            assert_eq!(
                thread.recv_timeout(Duration::from_secs(60)),
                Err(RecvTimeoutError::Disconnected)
            );
        }
        assert!(files_in(&folder) == written, "{format:?}: the stopped one was put in place");
    }
}

/// Stopped at any moment it is one or the other: every older file and no words
/// of an export, or every new one with them.
#[test]
fn an_export_stopped_at_any_moment_is_all_or_nothing() {
    let format = ExportFormat::Textured;
    let mut app = painted_bodies();
    app.export_detail = ExportDetail::Draft;
    let whole = Scratch::new("export-whole");
    export_to(&mut app, format, &target(&whole, format));
    let whole = files_in(&whole);
    let mut came = [0, 0];
    for at in [0, 5, 40, 300, 700, 900, 930, 985, 990, 994, 997, 1000] {
        let folder = Scratch::new("export-any-moment");
        let older = older_files(&folder, format);
        let export = app.export_as_it_is(format, &target(&folder, format));
        let progress = Progress::default();
        let over = AtomicBool::new(false);
        let (stopped, came_to) = std::thread::scope(|scope| {
            let stopper = scope.spawn(|| {
                while progress.thousandths() < at && !over.load(Ordering::Acquire) {
                    std::hint::spin_loop();
                }
                progress.stop()
            });
            let came_to = export.write(&progress);
            over.store(true, Ordering::Release);
            (stopper.join().expect("the stopper"), came_to)
        });
        assert_eq!(stopped, came_to.is_none(), "at {at}: what was said is not what was done");
        came[usize::from(stopped)] += 1;
        let mut there = files_in(&folder);
        if stopped {
            assert!(there == older, "at {at}: stopped, it left other files");
        } else {
            // The second body's picture is new.
            assert!(there == whole, "at {at}: {:?}", there.keys());
        }
        there.clear();
    }
    assert!(came[1] > 0, "none was stopped");
}

/// What cannot be written says why, and leaves every older file and no part:
/// with one of its files in the way, and with its folder gone meanwhile.
#[test]
fn a_failed_export_leaves_the_older_files() {
    let format = ExportFormat::Textured;
    let folder = Scratch::new("export-failed");
    let mut app = painted_bodies();
    older_files(&folder, format);
    // The picture of the second body: written after the first's.
    std::fs::create_dir(folder.join("model_2.png")).expect("a folder in the way");
    std::fs::write(folder.join("model_2.png").join("in it"), b"kept").expect("a file in it");
    let older = files_in(&folder);
    export_to(&mut app, format, &target(&folder, format));
    assert!(app.status.starts_with("could not write"), "{}", app.status);
    assert!(app.status.contains("model_2.png: "), "another file is named: {}", app.status);
    assert!(app.status_line().1, "the failure is not said as one");
    assert!(files_in(&folder) == older, "a failure left other files");

    for format in ExportFormat::ALL {
        let gone = folder.join("gone");
        std::fs::create_dir(&gone).expect("a folder");
        let hold = held_export(&mut app, format, &gone);
        std::fs::remove_dir_all(&gone).expect("the folder goes");
        let_go(&mut app, hold);
        assert!(app.status.starts_with("could not write"), "{format:?}: {}", app.status);
        assert!(!app.long_work.is_running());
    }
}

/// A disk that is full part of the way through the second file: the first is
/// not put in place, and no part stays.
#[test]
fn a_full_disk_leaves_nothing() {
    let folder = Scratch::new("export-full");
    let older = older_files(&folder, ExportFormat::Textured);
    let progress = Progress::default();
    let steps = Steps::new(progress.whole(), 1);
    let files = || {
        let first = part(&folder.join("model_1.png"), &steps, |out| out.write_all(b"new"))?;
        assert!(!no_part_in(&folder), "nothing was written to a part");
        let second = part(&folder.join("model.obj"), &steps, |out| {
            out.write_all(&[0; 100_000])?;
            Err(std::io::ErrorKind::StorageFull.into())
        })?;
        Ok(vec![first, second])
    };
    let came_to = put_in_place(files(), &progress).expect("it was not stopped");
    let said = came_to.unwrap_err();
    assert!(said.starts_with("could not write") && said.contains("model.obj: "), "{said}");
    assert!(files_in(&folder) == older, "a full disk left other files");
}

/// A model that would not print is refused before a file is begun.
#[test]
fn a_refused_export_writes_nothing() {
    let folder = Scratch::new("export-refused");
    let mut app = with_ball(6.0);
    let older = older_files(&folder, ExportFormat::Stl);
    // An empty body prints nothing.
    let empty = hani_core::Volume::new(app.doc.voxel_size());
    app.doc.add_body("Body 2", empty);
    export_to(&mut app, ExportFormat::Stl, &target(&folder, ExportFormat::Stl));
    assert!(app.status.starts_with("not exported"), "{}", app.status);
    assert!(files_in(&folder) == older);
}

/// A close waits for the export and says so, and goes on once the file is
/// there; the file is then of the press.
#[test]
fn a_close_waits_for_the_export() {
    let folder = Scratch::new("export-close");
    for asked in [
        Message::TitleBar(TitleBarMessage::CloseRequested(the_window())),
        Message::Update(UpdateMessage::InstallRequested(the_window())),
    ] {
        let mut app = app_of_its_own_over(6.0);
        let hold = held_export(&mut app, ExportFormat::Stl, &folder);
        let what = format!("{asked:?}");
        let closing = matches!(asked, Message::TitleBar(_));
        update(&mut app, asked);
        assert!(!app.is_leaving(), "{what} did not wait");
        assert!(app.status.starts_with("waiting for "), "{what}: {}", app.status);
        assert!(app.status.ends_with("model.stl to be exported"), "{what}: {}", app.status);
        a_frame_and_its_answers(&mut app);
        assert_eq!(app.window_waiting_to_close(), Some(the_window()), "{what}");
        let_go(&mut app, hold);
        assert!(target(&folder, ExportFormat::Stl).is_file(), "{what}: no file");
        assert_eq!(app.window_waiting_to_close(), None, "{what}");
        if closing {
            assert!(app.is_leaving(), "the close did not go on: {}", app.status);
        } else {
            // Nothing is downloaded here, which it is told now.
            assert!(app.update_failure.is_some() || app.status.contains("download"));
        }
        std::fs::remove_file(target(&folder, ExportFormat::Stl)).expect("the file");
    }
}

/// New does not wait for an export, nor end it.
#[test]
fn another_document_does_not_wait_for_an_export() {
    let folder = Scratch::new("export-new");
    let mut app = with_ball(6.0);
    let hold = held_export(&mut app, ExportFormat::Stl, &folder);
    let document = app.document;
    update(&mut app, Message::Document(DocumentMessage::NewSculpt));
    assert_ne!(app.document, document, "New waited: {}", app.status);
    let_go(&mut app, hold);
    assert!(app.status.starts_with("exported"), "{}", app.status);
    assert!(target(&folder, ExportFormat::Stl).is_file());
}

/// Work in no file is asked about at once, and not when the export is over; the
/// answer is what waits.
#[test]
fn a_close_asks_about_the_work_before_it_waits_for_the_export() {
    let folder = Scratch::new("export-unsaved");
    let mut app = app_of_its_own_over(6.0);
    app.unsaved = true;
    let hold = held_export(&mut app, ExportFormat::Stl, &folder);
    update(&mut app, Message::TitleBar(TitleBarMessage::CloseRequested(the_window())));
    assert!(app.confirm.is_some(), "nothing was asked: {}", app.status);
    update(&mut app, Message::Save(SaveMessage::ConfirmAnswered(ConfirmChoice::Discard)));
    assert!(!app.is_leaving(), "it did not wait");
    let_go(&mut app, hold);
    assert!(app.is_leaving(), "the close did not go on: {}", app.status);
    assert!(target(&folder, ExportFormat::Stl).is_file());
}

/// Answered with Save, the close waits for the save and for the export, in
/// whichever order they are over.
#[test]
fn a_close_after_a_save_waits_for_the_export_too() {
    for export_first in [false, true] {
        let folder = Scratch::new("export-and-save");
        let mut app = app_of_its_own_over(6.0);
        app.unsaved = true;
        let hold = held_export(&mut app, ExportFormat::Stl, &folder);
        update(&mut app, Message::TitleBar(TitleBarMessage::CloseRequested(the_window())));
        let busy = HeldBack::of(&app);
        let project = folder.join("model.hani");
        update(&mut app, Message::Save(SaveMessage::ThenContinue(Some(project.clone()))));
        let save = |app: &mut Hani| {
            app.autosave.writer.settle_or_fail();
            update(app, Message::Save(SaveMessage::Answered));
        };
        if export_first {
            let_go(&mut app, hold);
            assert!(!app.is_leaving(), "it did not wait for the save");
            drop(busy);
            save(&mut app);
        } else {
            drop(busy);
            save(&mut app);
            assert!(project.is_file(), "{}", app.status);
            assert!(!app.is_leaving(), "it did not wait for the export");
            let_go(&mut app, hold);
        }
        assert!(app.is_leaving(), "{export_first}: the close did not go on: {}", app.status);
        assert!(target(&folder, ExportFormat::Stl).is_file());
    }
}

/// An export that fails keeps the window that waited for it, with why.
#[test]
fn a_close_does_not_go_on_after_an_export_that_failed() {
    let folder = Scratch::new("export-close-failed");
    for dies in [false, true] {
        let gone = folder.join("gone");
        std::fs::create_dir(&gone).expect("a folder");
        let mut app = app_of_its_own_over(6.0);
        let hold = held_export(&mut app, ExportFormat::Stl, &gone);
        std::fs::remove_dir_all(&gone).expect("the folder goes");
        update(&mut app, Message::TitleBar(TitleBarMessage::CloseRequested(the_window())));
        if dies {
            hold.have_it_die();
            app.long_work.wait_for_the_answer();
            a_frame_and_its_answers(&mut app);
        } else {
            let_go(&mut app, hold);
        }
        assert!(!app.is_leaving(), "the window went with the words");
        assert!(app.status_line().1, "it is not said as a failure: {}", app.status);
        assert_eq!(app.window_waiting_to_close(), None);
        // Asked again, it closes.
        update(&mut app, Message::TitleBar(TitleBarMessage::CloseRequested(the_window())));
        assert!(app.is_leaving(), "{}", app.status);
    }
}

/// *Stop* with a close waiting: the close goes on.
#[test]
fn a_close_goes_on_once_the_export_is_stopped() {
    let folder = Scratch::new("export-close-stopped");
    let mut app = app_of_its_own_over(6.0);
    let hold = held_export(&mut app, ExportFormat::Stl, &folder);
    update(&mut app, Message::TitleBar(TitleBarMessage::CloseRequested(the_window())));
    drop(hold);
    let task = app.update(Message::LongWorkStopped);
    for answer in answers_of(task) {
        if let iced_runtime::Action::Output(message) = answer {
            update(&mut app, message);
        }
    }
    a_frame_and_its_answers(&mut app);
    assert!(app.is_leaving(), "the close did not go on: {}", app.status);
}

/// The card comes up over a close that has waited long, and says what is not
/// written; told not to wait, the window closes, and the export leaves nothing.
#[test]
fn a_close_can_be_told_not_to_wait_for_the_export() {
    let folder = Scratch::new("export-card");
    let older = older_files(&folder, ExportFormat::Stl);
    let mut app = app_of_its_own_over(6.0);
    let hold = held_export(&mut app, ExportFormat::Stl, &folder);
    update(&mut app, Message::TitleBar(TitleBarMessage::CloseRequested(the_window())));
    assert!(!app.offers_to_go_on());
    let long = Instant::now() + PATIENCE + READING;
    app.offer_to_go_on(long);
    assert!(app.offers_to_go_on() && app.wait_card().is_some(), "no card is up");
    app.offer_to_go_on(long + READING);
    let export = app.long_work.watched().expect("the export runs");
    // Its file is of the press: what is changed since is in no file, and the
    // card's words are not of that.
    app.unsaved = true;
    let says = app.close_card_says();
    assert!(says.contains("model.stl") && says.ends_with("Closing now stops that."), "{says}");
    // The thread goes on once it is stopped, and the close waits for it.
    let stopped = Arc::clone(&export);
    let goes_on = std::thread::spawn(move || {
        while !stopped.is_stopped() {
            std::thread::yield_now();
        }
        drop(hold);
    });
    update(&mut app, Message::Save(SaveMessage::WaitAnswered(WaitChoice::GoOn)));
    assert!(app.is_leaving(), "it waits still: {}", app.status);
    assert!(export.is_stopped());
    goes_on.join().expect("it let go");
    assert!(files_in(&folder) == older, "it left something behind");
}

/// Begin a write to `folder` that is `held` once it has a part there, by
/// whether it is past stopping, and ends a while after the close has begun.
fn a_slow_write(app: &mut Hani, folder: &Path, past_stopping: bool) {
    let path = target(folder, ExportFormat::Stl);
    let (say, begun) = channel();
    let to = path.clone();
    let write = move |progress: &Progress| {
        let ready = part(&to, &Steps::new(progress.whole(), 1), |out| out.write_all(b"new"));
        assert!(!past_stopping || progress.commit());
        say.send(()).expect("the test waits");
        // What a slow disk would take: it is what makes a close that does not
        // wait seen. One that does has a minute for it here.
        std::thread::sleep(Duration::from_millis(100));
        if past_stopping {
            ready.ok().expect("written").ready.put().expect("put in place");
        }
        None
    };
    app.begin_writing(words_for(String::new(), String::new()), &path, write, |app, said| {
        app.say(Status::told(said))
    });
    waited_for("the part", move || begun.recv()).expect("it was begun");
    assert!(!no_part_in(folder), "there is no part");
}

/// The window does not close over a part that its export is about to take away.
#[test]
fn a_close_gives_a_stopped_export_the_time_to_clear_up() {
    let folder = Scratch::new("export-clears-up");
    let older = older_files(&folder, ExportFormat::Stl);
    let mut app = with_ball(6.0);
    a_slow_write(&mut app, &folder, false);
    app.leave_the_export();
    assert!(files_in(&folder) == older, "the window closed over a part");
}

/// Nor over files that are being put in place, which nothing can stop.
#[test]
fn a_close_lets_an_export_past_stopping_finish() {
    let folder = Scratch::new("export-past-stopping");
    older_files(&folder, ExportFormat::Stl);
    let mut app = with_ball(6.0);
    a_slow_write(&mut app, &folder, true);
    let says = app.close_card_says();
    assert!(says.ends_with("Closing now waits a few seconds more for it."), "{says}");
    app.leave_the_export();
    assert_eq!(files_in(&folder)["model.stl"], b"new", "the window closed before it was there");
    assert!(no_part_in(&folder));
}

/// Files of one export written to parts, each of its own name for bytes.
fn written(folder: &Path, names: &[&str]) -> Vec<Written> {
    let progress = Progress::default();
    let steps = Steps::new(progress.whole(), 1);
    let one = |name: &&str| {
        let written = part(&folder.join(name), &steps, |out| out.write_all(name.as_bytes()));
        written.unwrap_or_else(|refused| panic!("{}", refused.words()))
    };
    names.iter().map(one).collect()
}

/// The disk refuses one of several files as it is put in place, after others
/// are: what is said names it, and which are new and which are not. A part that
/// is gone is refused as a disk would.
#[test]
fn a_file_refused_as_it_is_put_in_place_is_named_with_the_others() {
    let folder = Scratch::new("export-put-refused");
    let names = ["a_1.png", "a_2.png", "a_3.png", "a_4.png", "a.mtl", "a.obj"];
    for (refused, says) in [
        (0, "; not written: a_2.png, a_3.png, a_4.png and 2 more"),
        (1, "; new: a_1.png; not written: a_3.png, a_4.png, a.mtl and 1 more"),
        (4, "; new: a_1.png, a_2.png, a_3.png and 1 more; not written: a.obj"),
        (5, "; new: a_1.png, a_2.png, a_3.png and 2 more"),
    ] {
        for name in names {
            std::fs::write(folder.join(name), b"older").expect("an older file");
        }
        let before = files_in(&folder);
        let mut files = written(&folder, &names[..refused]);
        let kept = files_in(&folder);
        files.extend(written(&folder, &names[refused..=refused]));
        let part = files_in(&folder).into_keys().find(|name| !kept.contains_key(name));
        std::fs::remove_file(folder.join(part.expect("a part"))).expect("the part goes");
        files.extend(written(&folder, &names[refused + 1..]));
        let came_to = put_in_place(Ok(files), &Progress::default()).expect("it was not stopped");
        let said = came_to.expect_err("it was put in place");
        assert!(said.starts_with("could not write "), "{said}");
        assert!(said.contains(&format!("{}: ", names[refused])), "{said}");
        assert!(said.ends_with(says), "{said}");
        let mut there = before;
        for name in &names[..refused] {
            there.insert(name.to_string(), name.as_bytes().to_vec());
        }
        assert!(files_in(&folder) == there, "{refused}: what is there is not what is said");
    }
}

/// What names the others is put in place last.
#[test]
fn what_names_the_others_is_put_in_place_last() {
    let folder = Scratch::new("export-order");
    let app = painted_bodies();
    let format = ExportFormat::Textured;
    let export = app.export_as_it_is(format, &target(&folder, format));
    let progress = Progress::default();
    let spec = export.tolerance_mm.map(DecimateSpec::within);
    let made = export.doc.export_bodies_telling(&export.visible, spec, progress.whole());
    let (mut bodies, _) = made.expect("made");
    let paint = export.painted(&mut bodies, progress.whole()).expect("painted");
    let steps = Steps::new(progress.whole(), 1);
    let project = threemf::Project::default();
    let files = parts(format, &bodies, &paint, &project, &export.path, &steps);
    let files = files.unwrap_or_else(|refused| panic!("{}", refused.words()));
    let names: Vec<_> = files.iter().map(|file| file.path.file_name().expect("a name")).collect();
    assert_eq!(names, ["model_1.png", "model_2.png", "model.mtl", "model.obj"]);
}

/// Two files of one export that would go to one place, the one over the other,
/// are refused, and what is there stays: the model given its materials' name, in
/// any case, as some disks have one file by both.
#[test]
fn two_files_of_an_export_do_not_go_to_one_place() {
    let mut app = painted_bodies();
    for name in ["model.mtl", "model.MTL"] {
        let folder = Scratch::new("export-one-place");
        let path = folder.join(name);
        std::fs::write(&path, b"older").expect("an older file");
        let older = files_in(&folder);
        export_to(&mut app, ExportFormat::Textured, &path);
        assert!(app.status.ends_with("another file of the export goes there"), "{}", app.status);
        assert!(files_in(&folder) == older, "{name}: a file was put in place");
    }
}

/// Nor by a link, however it says where it goes.
#[cfg(unix)]
#[test]
fn a_link_does_not_put_two_files_of_an_export_in_one_place() {
    let mut app = painted_bodies();
    for through in ["", "out", "linked"] {
        let folder = Scratch::new("export-one-place-linked");
        let out = folder.join("out");
        std::fs::create_dir(&out).expect("a folder");
        std::os::unix::fs::symlink("out", folder.join("linked")).expect("a link to it");
        std::fs::write(out.join("model.obj"), b"older").expect("an older file");
        let whole = folder.join(through).join("model.obj");
        let to = if through.is_empty() { Path::new("model.obj") } else { &whole };
        std::os::unix::fs::symlink(to, out.join("model.mtl")).expect("a link");
        let older = files_in(&out);
        export_to(&mut app, ExportFormat::Textured, &out.join("model.obj"));
        assert!(app.status.ends_with("another file of the export goes there"), "{}", app.status);
        assert!(files_in(&out) == older, "{to:?}: a file was put in place");
    }
}

/// A picture that cannot be written is the file that is named, and not the
/// model: here it is a link into a folder that is not there.
#[cfg(unix)]
#[test]
fn a_picture_that_cannot_be_written_is_named() {
    let format = ExportFormat::Textured;
    let mut app = painted_bodies();
    let folder = Scratch::new("export-picture-refused");
    std::os::unix::fs::symlink("gone/model_2.png", folder.join("model_2.png")).expect("a link");
    export_to(&mut app, format, &target(&folder, format));
    assert!(app.status.starts_with("could not write "), "{}", app.status);
    assert!(app.status.contains("model_2.png: "), "{}", app.status);
    let there: Vec<_> = files_in(&folder).into_keys().collect();
    assert_eq!(there, ["model_2.png"]);
}

/// Stopped, a file is not begun, and one that is begun goes no further.
#[test]
fn a_stopped_file_is_not_written() {
    let folder = Scratch::new("export-part-stopped");
    let path = folder.join("model.stl");
    let begun = Progress::default();
    let steps = Steps::new(begun.whole(), 1);
    let halfway = part(&path, &steps, |out| {
        out.write_all(&[0; 100_000])?;
        assert!(!no_part_in(&folder), "nothing was written to a part");
        begun.stop();
        out.write_all(&[0; 100_000])
    });
    assert!(halfway.is_err(), "it was written on");
    assert!(files_in(&folder).is_empty());
    let mut made = false;
    let before = part(&path, &steps, |out| out.write_all(&[0; 100_000]).inspect(|()| made = true));
    assert!(before.is_err() && !made, "it was begun once stopped");
}

/// With no threads, as in a browser, it is done at the press, and the next
/// frame says so.
#[test]
fn without_threads_an_export_is_done_at_the_press() {
    let folder = Scratch::new("export-no-threads");
    let mut app = with_ball(6.0);
    app.long_work.threads = false;
    let path = target(&folder, ExportFormat::Stl);
    update(&mut app, Message::Export(ExportMessage::Chosen(ExportFormat::Stl, Some(path.clone()))));
    assert!(path.is_file(), "nothing was written: {}", app.status);
    a_frame_and_its_answers(&mut app);
    assert!(app.status.starts_with("exported"), "{}", app.status);
}

/// How long an export of each kind holds the thread that draws, and how long
/// until its file is there, for the starting ball painted all over and for that
/// ball at a third of the voxel. Printed, not asserted:
///
/// ```text
/// cargo test --release -p hani-app -- --ignored --nocapture what_an_export_costs
/// ```
#[test]
#[ignore = "a measurement, not a test"]
fn what_an_export_costs() {
    let folder = Scratch::new("exports");
    for third in [false, true] {
        let mut app = painted_all_over();
        if third {
            resampled_to(&mut app, VOXEL_SIZE_MM / 3.0);
        }
        for (detail, format) in ExportFormat::ALL
            .map(|format| (ExportDetail::Full, format))
            .into_iter()
            .chain([ExportFormat::Stl, ExportFormat::Glb].map(|f| (ExportDetail::Standard, f)))
        {
            app.export_detail = detail;
            let path = folder.join(format!("ball.{}", format.extension()));
            let began = Instant::now();
            update(&mut app, Message::Export(ExportMessage::Chosen(format, Some(path.clone()))));
            let held = began.elapsed();
            // Frames as a window asks for them, until the export has landed.
            let mut longest = Duration::ZERO;
            while app.long_work.is_running() {
                std::thread::sleep(Duration::from_millis(4));
                let frame = Instant::now();
                update(&mut app, Message::Frame);
                longest = longest.max(frame.elapsed());
            }
            let took = began.elapsed();
            println!(
                "{third} {detail:?} {format:?}: held {held:.1?}, longest frame {longest:.1?}, there after {took:.1?}  {}",
                app.status
            );
        }
        let volume = app.doc.active_volume();
        let mut at = Instant::now();
        let mut lap = |what: &str| {
            println!("   {what}: {:.1?}", at.elapsed());
            at = Instant::now();
        };
        let (mesh, _) = volume.export_mesh();
        lap("mesh");
        mesh.validate();
        lap("validate");
        let spec = hani_core::export::decimate::DecimateSpec::within(0.03);
        let _ = mesh.decimated(volume, spec);
        lap("decimated");
        let spec = hani_core::export::unwrap::UnwrapSpec::default();
        let unwrap = mesh.unwrapped(spec);
        lap("unwrapped");
        unwrap.finish_baked(&mesh, volume, 4, Progress::default().whole());
        lap("finish");
        unwrap.normals_baked(&mesh, volume, 4, Progress::default().whole());
        lap("normals");
    }
}
