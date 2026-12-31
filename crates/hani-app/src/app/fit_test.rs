// SPDX-License-Identifier: AGPL-3.0-only

//! The fit test: a small STL to print, to find the clearance a printer
//! needs for the parting keys.
//!
//! [`hani_core::part::coupon`] makes it and says why it can be trusted.
//! This asks where to put the file, writes it, and says what to do with
//! the print. Nothing in the document changes: the pieces are made beside
//! it and go straight to the file.
//!
//! The test is of the key as it is set in the panel (its kind, its radius
//! and its depth) at the document's own voxel size, because that is the
//! lattice the real keys will be cut on.

use hani_core::part::coupon::{CLEARANCES_MM, Coupon, coupon};
use hani_core::part::{KeyKind, KeySpec};
use hani_core::progress::{Progress, Steps, Stretch};
use hani_core::{ExportMesh, MeshReport};
use iced::Task;

use super::Hani;
use super::exporting::{CameTo, part, put_in_place, words_for};
use super::refused_tools;
use super::status::Status;
use crate::message::Message;

/// Ask where the fit test goes. In a browser, a download of this name.
async fn pick_fit_test_target(near: crate::last_folder::LastFolder) -> Option<std::path::PathBuf> {
    let title = "Save a fit test to print".to_string();
    crate::files::pick_save(near, title, "STL", "stl", "fit-test.stl".to_string()).await
}

/// The fit test for the parting keys, in two halves: ask where it goes, then write it.
#[derive(Debug, Clone)]
pub enum FitTestMessage {
    /// The fit test for the parting keys, in the same two halves: ask where
    /// it goes, then write it. See `app/fit_test.rs`.
    Requested,
    Chosen(Option<std::path::PathBuf>),
}

impl Hani {
    /// What a message of the fit test does.
    pub(super) fn fit_test_changed(&mut self, message: FitTestMessage) -> Task<Message> {
        match message {
            FitTestMessage::Requested => return self.fit_test_requested(),
            FitTestMessage::Chosen(path) => {
                if let Some(path) = path {
                    self.write_fit_test(&path);
                }
            }
        }
        Task::none()
    }

    /// The first half: ask for a path.
    pub(super) fn fit_test_requested(&self) -> Task<Message> {
        Task::perform(pick_fit_test_target(self.last_folder.clone()), |path| {
            Message::FitTest(FitTestMessage::Chosen(path))
        })
    }

    /// The second half: make the test for the key as it is set, and write
    /// it to `path` as an STL, beside the window (`app/exporting.rs`).
    pub(super) fn write_fit_test(&mut self, path: &std::path::Path) {
        if self.still_at_long_work() {
            return;
        }
        let words = words_for("making a fit test".to_string(), "no fit test".to_string());
        let (key, voxel_size, to) = (self.key_spec, self.doc.voxel_size(), path.to_path_buf());
        let write = move |progress: &Progress| write(key, voxel_size, &to, progress);
        self.begin_writing(words, path, write, |app, said| app.say(Status::told(said)));
    }
}

/// Make the fit test of `key` and put it at `path`. `None` if it was stopped.
fn write(
    key: KeySpec,
    voxel_size: f32,
    path: &std::path::Path,
    progress: &Progress,
) -> Option<CameTo> {
    let made = match coupon(key, voxel_size) {
        Ok(made) => made,
        Err(why) => return Some(Err(format!("no fit test: {}", refused_tools::coupon(why)))),
    };
    let meshes = meshes(&made, progress.stretch(0..900))?;
    // The same verdict an export of the model is held to: nothing is
    // written that would not print.
    if !meshes.iter().all(|(_, _, report)| report.is_printable()) {
        log::error!("a fit test for {key:?} did not close");
        return Some(Err("no fit test: the pieces did not close".to_string()));
    }
    let parts: Vec<(&str, &ExportMesh)> =
        meshes.iter().map(|(name, mesh, _)| (*name, mesh)).collect();
    let steps = Steps::new(progress.stretch(900..1000), 1);
    let written = part(path, &steps, |out| hani_core::export::stl::write_all(&parts, out));
    if let Err(why) = put_in_place(written.map(|file| vec![file]), progress)? {
        return Some(Err(why));
    }
    Some(Ok(format!(
        "fit test written to {}: {} {} from {:.2} to {:.2} mm, tightest at the end with \
         the corner cut off. Print it, and set Clearance to the one that fits",
        crate::files::shown_path(path),
        CLEARANCES_MM.len(),
        match key.kind {
            KeyKind::Peg => "sockets and a peg,",
            KeyKind::PinHole => "pin holes,",
            KeyKind::MagnetPocket => "magnet pockets,",
        },
        CLEARANCES_MM[0],
        CLEARANCES_MM[CLEARANCES_MM.len() - 1],
    )))
}

/// The pieces of `made` as they are written, each under its name. `None` if it
/// was stopped.
fn meshes(
    made: &Coupon,
    stretch: Stretch<'_>,
) -> Option<Vec<(&'static str, ExportMesh, MeshReport)>> {
    let pieces = [("Fit test plate", Some(&made.plate)), ("Fit test peg", made.peg.as_ref())];
    let there = pieces.into_iter().filter_map(|(name, piece)| Some((name, piece?)));
    there
        .enumerate()
        .map(|(at, (name, piece))| {
            let (mesh, report) = piece.export_mesh_telling(stretch.share(at..at + 1, 2))?;
            Some((name, mesh, report))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::test_support::settle_long_work;
    use crate::message::KeySetting;
    use hani_core::testing::Scratch;

    fn update(app: &mut Hani, message: Message) {
        drop(app.update(message));
    }

    fn app() -> Hani {
        Hani::with_tablet(crate::tablet::Tablet::inert())
    }

    /// How many triangles a binary STL says it holds, and whether it is as
    /// long as that many triangles are.
    fn triangles(path: &std::path::Path) -> usize {
        let bytes = std::fs::read(path).expect("the fit test should be there");
        let count = u32::from_le_bytes(bytes[80..84].try_into().expect("four bytes")) as usize;
        assert_eq!(bytes.len(), 84 + 50 * count, "the STL is not the length it says");
        count
    }

    /// Stopped, its pieces are not turned into meshes to be thrown away.
    #[test]
    fn a_stopped_fit_test_makes_no_meshes() {
        let app = app();
        let made = coupon(app.key_spec, app.doc.voxel_size()).expect("the default key");
        let progress = Progress::default();
        assert_eq!(meshes(&made, progress.whole()).map(|meshes| meshes.len()), Some(2));
        let stopped = Progress::default();
        stopped.stop();
        assert!(meshes(&made, stopped.whole()).is_none());
    }

    /// The fit test is written for the key as it is set, changes nothing
    /// in the document, and says what to do with it. A pin hole's has no
    /// peg in it, so it is a smaller file.
    #[test]
    fn a_fit_test_is_written_for_the_key_as_set_and_the_document_is_left_alone() {
        let directory = Scratch::new("fit");
        let path = directory.join("fit-test.stl");
        let mut app = app();
        let bodies = app.doc.body_count();
        let history = app.history.stats();

        update(&mut app, Message::FitTest(FitTestMessage::Chosen(Some(path.clone()))));
        settle_long_work(&mut app);
        assert!(app.status.starts_with("fit test written to"), "{}", app.status);
        assert!(app.status.contains("6 sockets and a peg, from 0.05 to 0.40 mm"), "{}", app.status);
        let with_a_peg = triangles(&path);
        assert!(with_a_peg > 5_000, "only {with_a_peg} triangles");
        // Both pieces are in the file: it is as many triangles as the two
        // of them, made again here, are.
        let again = coupon(app.key_spec, app.doc.voxel_size()).expect("the default key");
        let plate = again.plate.export_mesh().0.triangles.len();
        let peg = again.peg.expect("a peg key has a peg").export_mesh().0.triangles.len();
        assert_eq!(with_a_peg, plate + peg, "a plate of {plate} and a peg of {peg}");
        assert_eq!((app.doc.body_count(), app.history.stats()), (bodies, history));
        assert!(!app.unsaved, "writing a fit test dirtied the document");

        update(&mut app, Message::KeySettingChanged(KeySetting::Kind(KeyKind::PinHole)));
        update(&mut app, Message::FitTest(FitTestMessage::Chosen(Some(path.clone()))));
        settle_long_work(&mut app);
        assert!(app.status.contains("6 pin holes, from"), "{}", app.status);
        let holes_only = triangles(&path);
        assert!(holes_only < with_a_peg, "{holes_only} triangles against {with_a_peg}");

        // A bigger key is a bigger test: the setting is the one used.
        update(&mut app, Message::KeySettingChanged(KeySetting::Radius(4.0)));
        update(&mut app, Message::FitTest(FitTestMessage::Chosen(Some(path.clone()))));
        settle_long_work(&mut app);
        assert!(triangles(&path) > holes_only * 2, "{} against {holes_only}", triangles(&path));

        // The dialog dismissed is nothing done.
        std::fs::remove_file(&path).expect("removing the fit test");
        let said = app.status.clone();
        update(&mut app, Message::FitTest(FitTestMessage::Chosen(None)));
        assert!(!path.exists());
        assert_eq!(app.status, said);

        // Somewhere it cannot be written is said, and is not a panic.
        update(
            &mut app,
            Message::FitTest(FitTestMessage::Chosen(Some(directory.join("no/such/place.stl")))),
        );
        settle_long_work(&mut app);
        assert!(app.status.starts_with("could not write"), "{}", app.status);
    }

    /// A key too narrow for the document's lattice gets no fit test, and
    /// is told the voxel size that would give it one.
    #[test]
    fn a_key_too_narrow_for_the_lattice_gets_no_fit_test_and_is_told_why() {
        let directory = Scratch::new("narrow");
        let path = directory.join("fit-test.stl");
        let mut app = app();
        // The narrowest the panel allows, on a lattice too coarse for it.
        app.key_spec.radius_mm = 0.5;
        crate::app::test_support::resampled_to(&mut app, 0.5);
        assert_eq!(app.doc.voxel_size(), 0.5);
        update(&mut app, Message::FitTest(FitTestMessage::Chosen(Some(path.clone()))));
        settle_long_work(&mut app);
        assert!(app.status.starts_with("no fit test: that key is too narrow"), "{}", app.status);
        assert!(app.status.contains("0.33 mm"), "{}", app.status);
        assert!(!path.exists(), "a fit test was written anyway");
    }
}
