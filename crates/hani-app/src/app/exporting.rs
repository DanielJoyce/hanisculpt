// SPDX-License-Identifier: AGPL-3.0-only

//! An export, beside the window (issue 518).
//!
//! It used to be done on the thread that draws, which it held for as long as
//! it took: a minute, for a large model thinned. What that thread pays now is
//! a copy of the document that shares its bricks
//! ([`Document::snapshot_as_seen`]). The
//! file is what the document was at the press, whatever is done to it
//! meanwhile, another document in its place too.
//!
//! It is one of the long works (`app/long_work.rs`), and so has its thread,
//! its pool, how far it is on the status line and its *Stop*, and shares their
//! one place: while one of them runs an export is refused with words, and so is
//! any of them, or a second export, while an export runs. Not a stroke, nor
//! anything else that is no long work.
//!
//! # All or nothing
//!
//! What is written goes to parts ([`Part`]), every file of one that has
//! several, and is on the disk before the first of them is put in its place.
//! Between the two is the one moment that decides ([`Progress::commit`]): one
//! stopped before it leaves every older file as it was, and one past it is not
//! to be stopped any more. What can be seen to be in the way of any file is
//! looked for just before it. A disk that refuses one all the same, once others
//! are in their places, leaves some new and some not, and the status line names
//! the one and says which are which. So of two exports to one file the later is
//! what is there: the second does not begin until the first is over or has lost
//! its right to the place.
//!
//! # What waits for it
//!
//! A close does, and a restart into an update: with the words and the card
//! that a save has (`app/save_waits.rs`), on which it can be told not to wait.
//! Work that is in no file is asked about first, and not at the end of the
//! wait. An export that fails keeps the window open, as a save that fails does;
//! one that is stopped does not. New, Open and Recover do not wait.
//!
//! One left at the close is stopped, and its thread is given [`TO_CLEAR_UP`]
//! to take its parts away: they are in a person's folder, which nothing sweeps
//! later. One that is putting its files in place is let finish
//! ([`TO_PUT_IN_PLACE`]).
//!
//! # In the browser
//!
//! It is done at the press, as every long work is there, and each file is a
//! download.

use std::io::{BufWriter, IntoInnerError, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError, TryRecvError, channel};
use std::time::Duration;

use hani_core::export::decimate::{DecimateReport, DecimateSpec};
use hani_core::export::textured::{Textured, write_mtl, write_obj};
use hani_core::export::unwrap::{Unwrap, UnwrapSpec};
use hani_core::export::{glb, obj, ply, stl, texture::Texture, threemf};
use hani_core::paint::bake::Bake;
use hani_core::progress::{Progress, Steps, Stretch};
use hani_core::{Document, ExportMesh, ExportedBody};
use iced::Task;
use web_time::Instant;

use super::Hani;
use super::long_work::{Of, Ticket, Words};
use super::paints;
use super::reports;
use super::status::Status;
use super::writer::SyncedAsItGoes;
use crate::files::{Links, Ready, Replacement, shown, shown_path};
use crate::message::Message;
use crate::palette::Palette;
use crate::paths::Places;

/// How long an export that is left as the window closes has to take away what
/// it had written. In a test, as long as nothing takes on a machine that has much
/// else to do.
const TO_CLEAR_UP: Duration = Duration::from_secs(if cfg!(test) { 60 } else { 1 });

/// How long one has that is putting its files in place by then, and cannot be
/// stopped: some renames, which are short on a disk that answers. One that does
/// not is not waited for longer than this.
const TO_PUT_IN_PLACE: Duration = Duration::from_secs(if cfg!(test) { 60 } else { 5 });

/// The exports, as far as the window's closing has to do with them.
#[derive(Default)]
pub(super) struct Exports {
    under_way: Option<UnderWay>,
    /// Each open until the thread of an export begun is over, one that was
    /// stopped too.
    threads: Vec<Receiver<()>>,
}

struct UnderWay {
    ticket: Ticket,
    to: PathBuf,
    /// What it came to, once that is known: a failure with its words. An export
    /// that ends without having said is one whose thread died.
    came_to: Option<Result<(), String>>,
}

impl Exports {
    /// The file that an export not over yet is to write.
    pub(super) fn on_its_way(&self) -> Option<&Path> {
        self.under_way.as_ref().map(|export| export.to.as_path())
    }

    fn came_to(&mut self, came_to: Result<(), String>) {
        if let Some(export) = &mut self.under_way {
            export.came_to = Some(came_to);
        }
    }
}

/// What writing came to: what the status line says of it, or why nothing was
/// written. [`None`] of it is that it was stopped.
pub(super) type CameTo = Result<String, String>;

/// A file format the sculpt can be written to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportFormat {
    /// Binary STL. Universal, carries no units, repeats every vertex.
    Stl,
    /// Wavefront OBJ. Text, shares vertices, carries normals.
    Obj,
    /// 3MF. The only one of the three that states its units.
    ThreeMf,
    /// PLY with a colour at every vertex: what a painted model looks like,
    /// for a full colour process, where a 3MF says which filament prints
    /// what. See `hani_core::export::ply`.
    Ply,
    /// OBJ with a material file and a picture for each body: the paint
    /// baked into a texture, so that a small mesh still looks like the
    /// model. See `hani_core::export::texture`.
    Textured,
    /// Binary glTF: the same mesh and the same pictures as [`Self::Textured`],
    /// in one file, in metres and Y up as that format is. See
    /// `hani_core::export::glb`.
    Glb,
}

impl ExportFormat {
    pub const ALL: [ExportFormat; 6] = [
        ExportFormat::Stl,
        ExportFormat::Obj,
        ExportFormat::ThreeMf,
        ExportFormat::Ply,
        ExportFormat::Textured,
        ExportFormat::Glb,
    ];

    pub fn label(self) -> &'static str {
        match self {
            ExportFormat::Stl => "STL",
            ExportFormat::Obj => "OBJ",
            ExportFormat::ThreeMf => "3MF",
            ExportFormat::Ply => "PLY",
            ExportFormat::Textured => "OBJ+PNG",
            ExportFormat::Glb => "GLB",
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            ExportFormat::Stl => "stl",
            ExportFormat::Obj => "obj",
            ExportFormat::ThreeMf => "3mf",
            ExportFormat::Ply => "ply",
            ExportFormat::Textured => "obj",
            ExportFormat::Glb => "glb",
        }
    }

    /// Whether the format carries the paint as a picture, and so has a
    /// texture size to choose.
    pub fn has_texture(self) -> bool {
        matches!(self, ExportFormat::Textured | ExportFormat::Glb)
    }
}

/// How finely an export is meshed.
///
/// A tolerance in millimetres, named for what it is good for, because that is
/// the question somebody exporting is asking. A percentage of triangles says
/// nothing about a print; "no point of this file is further than a
/// hundredth of a millimetre from what you sculpted" does. See
/// `hani_core::export::decimate`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ExportDetail {
    /// Every triangle the mesher made: one vertex a voxel. What an export was
    /// before there was a choice, and still the default, so that nothing
    /// about an existing workflow changes until this is touched.
    #[default]
    Full,
    /// Within 0.01 mm. Finer than a resin printer's pixel.
    Fine,
    /// Within 0.03 mm. Well under what a 0.4 mm nozzle resolves.
    Standard,
    /// Within 0.1 mm. For a quick look in a slicer.
    Draft,
}

impl ExportDetail {
    pub const ALL: [ExportDetail; 4] =
        [ExportDetail::Full, ExportDetail::Fine, ExportDetail::Standard, ExportDetail::Draft];

    /// The tolerance to decimate to, or `None` to leave the mesh as it is.
    ///
    /// The decimator clamps this to one voxel, so on a coarse sculpt Draft and
    /// Standard can come to the same thing. The status line reports the
    /// tolerance that was actually used.
    pub fn tolerance_mm(self) -> Option<f32> {
        match self {
            ExportDetail::Full => None,
            ExportDetail::Fine => Some(0.01),
            ExportDetail::Standard => Some(0.03),
            ExportDetail::Draft => Some(0.1),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            ExportDetail::Full => "Full (every triangle)",
            ExportDetail::Fine => "Fine (0.01 mm)",
            ExportDetail::Standard => "Standard (0.03 mm)",
            ExportDetail::Draft => "Draft (0.1 mm)",
        }
    }
}

impl std::fmt::Display for ExportDetail {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.label())
    }
}

/// An export asked for, where it goes, and how finely it is meshed.
#[derive(Debug, Clone)]
pub enum ExportMessage {
    /// A panel's button for a format: asks where the file goes.
    Pressed(ExportFormat),
    /// The File menu's entry for a format, which asks the same.
    Requested(ExportFormat),
    /// Where it goes, or nowhere: the dialog was dismissed.
    Chosen(ExportFormat, Option<std::path::PathBuf>),
    /// How finely the next export is meshed. A setting of the application and
    /// not of the document: it changes no voxel and is not saved with a
    /// sculpt.
    DetailChanged(ExportDetail),
    /// How many texels on a side a baked texture is: 1024, 2048 or 4096. A
    /// setting of the application, like the export detail.
    TextureSize(u32),
}

/// Ask where an export goes. In a browser the export is a download, and
/// the browser asks where it goes, or puts it with the others.
async fn pick_export_target(
    near: crate::last_folder::LastFolder,
    format: ExportFormat,
) -> Option<std::path::PathBuf> {
    let (label, extension) = (format.label(), format.extension());
    let name = format!("sculpt.{extension}");
    crate::files::pick_save(near, format!("Export {label}"), label, extension, name).await
}

impl Hani {
    /// What a message of an export does.
    pub(super) fn export_changed(&mut self, message: ExportMessage) -> Task<Message> {
        match message {
            // One of the sizes on offer, or the setting stays as it is.
            ExportMessage::TextureSize(size) => {
                if paints::TEXTURE_SIZES.contains(&size) {
                    self.texture_size = size;
                }
            }
            ExportMessage::DetailChanged(detail) => self.export_detail = detail,
            ExportMessage::Pressed(format) | ExportMessage::Requested(format) => {
                // Before a file is asked for that would not be written.
                if self.still_at_long_work() {
                    return Task::none();
                }
                return Task::perform(
                    pick_export_target(self.last_folder.clone(), format),
                    move |path| Message::Export(ExportMessage::Chosen(format, path)),
                );
            }
            ExportMessage::Chosen(format, path) => {
                if let Some(path) = path {
                    self.export(format, &path);
                }
            }
        }
        Task::none()
    }

    /// Weld every visible body and write them all out to a chosen path, as they
    /// are now.
    ///
    /// `saved_visibility` and never `display_visibility`: a view mode must not
    /// decide what reaches a print.
    pub(super) fn export(&mut self, format: ExportFormat, path: &Path) {
        let name = shown(path.file_name().unwrap_or(path.as_os_str()).to_string_lossy());
        let words = words_for(format!("exporting {name}"), format!("{name} not written"));
        self.begin_an_export(words, format, path, |app, said| app.say(Status::told(said)));
    }

    /// Export the sculpt to a staging file and open it in OrcaSlicer.
    ///
    /// A staging path under the state directory rather than a dialog: this is a
    /// handoff and not a save, the file is the slicer's input rather than the
    /// user's document, and asking where to put something they will not look
    /// for again is a question with no useful answer.
    ///
    /// 3MF rather than STL, because it carries units. An STL does not, so a
    /// slicer has to guess millimetres, and every slicer guessing right is a
    /// convention rather than a guarantee.
    ///
    /// The slicer is opened when the file is there, and not where none was
    /// written: the status line then says why.
    pub(super) fn hand_to_slicer(&mut self) {
        let Some(slicer) = crate::slicer::find(&self.places) else {
            self.status = Status::refused("could not find OrcaSlicer: install it and try again");
            return;
        };
        let Some(staged) = self.places.state_file("handoff.3mf") else {
            self.status = Status::refused("could not work out where to put the file");
            return;
        };
        if let Some(parent) = staged.parent()
            && let Err(error) = std::fs::create_dir_all(parent)
        {
            self.status =
                Status::refused(format!("could not make {}: {error}", shown_path(parent)));
            return;
        }
        let words = words_for(
            "exporting for OrcaSlicer".to_string(),
            "not opened in OrcaSlicer".to_string(),
        );
        let file = staged.clone();
        self.begin_an_export(words, ExportFormat::ThreeMf, &staged, move |app, _| {
            app.say(match crate::slicer::open(&slicer, &file) {
                Ok(()) => Status::told(format!("opened in {}", shown_path(&slicer))),
                Err(why) => Status::refused(format!("could not open the slicer: {why}")),
            });
        });
    }

    fn begin_an_export(
        &mut self,
        words: Words,
        format: ExportFormat,
        path: &Path,
        then: impl FnOnce(&mut Hani, String) + Send + 'static,
    ) {
        if self.still_at_long_work() {
            return;
        }
        // The films over the material's colour as it is now, if it was changed
        // this moment.
        self.settle_the_bare_colour();
        let export = self.export_as_it_is(format, path);
        self.begin_writing(words, path, move |progress| export.write(progress), then);
    }

    /// The export to `path` that a press now is of.
    fn export_as_it_is(&self, format: ExportFormat, path: &Path) -> Export {
        let mut visible = Vec::new();
        self.doc.saved_visibility(&mut visible);
        Export {
            doc: self.doc.snapshot_as_seen(),
            visible,
            bodies: self.doc.body_count(),
            format,
            tolerance_mm: self.export_detail.tolerance_mm(),
            texture_size: self.texture_size,
            palette: self.palette.clone(),
            bare: self.bare_colour(),
            places: self.places.clone(),
            presets: self.settings.get(&crate::settings::SLICER_PRESETS),
            steepest: self.overhang.shown.then_some(self.overhang.steepest),
            path: path.to_path_buf(),
        }
    }

    /// Have `write` make the files of an export to `path` beside the window,
    /// and do `then` with its words once they are in place. The caller has
    /// asked [`Hani::still_at_long_work`].
    pub(super) fn begin_writing(
        &mut self,
        words: Words,
        path: &Path,
        write: impl FnOnce(&Progress) -> Option<CameTo> + Send + 'static,
        then: impl FnOnce(&mut Hani, String) + Send + 'static,
    ) {
        let (over, thread) = channel::<()>();
        let ticket = self.begin_long_work(words, Of::Files, move |progress| {
            // Let go last, with every part that is not to stay taken away.
            let _over = over;
            let came_to = write(progress)?;
            Some(Box::new(move |app: &mut Hani, _| app.is_written(came_to, then)))
        });
        let Some(ticket) = ticket else {
            return;
        };
        self.exports.under_way = Some(UnderWay { ticket, to: path.to_path_buf(), came_to: None });
        if self.long_work.threads {
            self.exports.threads.retain(|thread| !is_over(thread));
            self.exports.threads.push(thread);
        }
    }

    fn is_written(&mut self, came_to: CameTo, then: impl FnOnce(&mut Hani, String)) {
        let came_to = match came_to {
            Ok(said) => {
                log::info!("{said}");
                then(self, said);
                Ok(())
            }
            Err(why) => {
                log::error!("{why}");
                self.say(Status::refused(why.clone()));
                Err(why)
            }
        };
        self.exports.came_to(came_to);
    }

    /// *Stop* was pressed, on whichever long work there is. A close that waited
    /// for an export goes on: whoever stopped it wants no file.
    pub(super) fn long_work_stopped(&mut self) -> Task<Message> {
        self.stop_long_work();
        if self.exports.under_way.as_ref().is_some_and(|export| !export.ticket.is_running()) {
            self.exports.came_to(Ok(()));
        }
        self.after_the_export()
    }

    /// Once a frame: if an export is over since the last, go on with the close
    /// that waited for it, or not, if it failed.
    pub(super) fn after_the_export(&mut self) -> Task<Message> {
        // Asked first: with the export taken, nothing waits for it.
        let closing = self.window_waiting_to_close().is_some();
        let over = |export: &mut UnderWay| !export.ticket.is_running();
        let Some(export) = self.exports.under_way.take_if(over) else {
            return Task::none();
        };
        let came_to = export.came_to.unwrap_or_else(|| Err(self.status.to_string()));
        let failed = came_to.err().filter(|_| closing).map(|why| (export.to, why));
        self.after_an_export_waited_for(failed)
    }

    /// The window closes, whatever is still being written: stop it, and give it
    /// a moment to leave nothing behind. One whose files are being put in place
    /// is past stopping: it is let finish, so that no file is the new one beside
    /// an older.
    pub(super) fn leave_the_export(&mut self) {
        let stopped = self.long_work.stop_at_the_close();
        let to = self.exports.under_way.take().map(|export| shown_path(&export.to));
        if let Some(to) = to.as_ref().filter(|_| stopped) {
            log::warn!("closed with {to} not written");
        }
        let by = Instant::now() + if stopped { TO_CLEAR_UP } else { TO_PUT_IN_PLACE };
        for thread in std::mem::take(&mut self.exports.threads) {
            let left = thread.recv_timeout(by.saturating_duration_since(Instant::now()));
            if left == Err(RecvTimeoutError::Timeout) {
                let to = to.as_deref().unwrap_or("an export that was stopped");
                log::warn!(
                    "closed before the thread of {to} was over: a file may be left half way"
                );
            }
        }
    }
}

/// Whether the thread at the other end is over: it says nothing before.
fn is_over(thread: &Receiver<()>) -> bool {
    thread.try_recv() == Err(TryRecvError::Disconnected)
}

/// The words of a long work that writes files.
pub(super) fn words_for(doing: String, not_done: String) -> Words {
    Words {
        doing,
        not_done,
        stopped: "it could not be finished",
        // Nothing is a change to it ([`Of::Files`]).
        changed: "",
    }
}

/// Everything an export is of, as it was at the press.
struct Export {
    doc: Document,
    visible: Vec<bool>,
    /// How many bodies there are, shown or not.
    bodies: usize,
    format: ExportFormat,
    /// How far from the sculpt it may be. None is every triangle.
    tolerance_mm: Option<f32>,
    texture_size: u32,
    palette: Palette,
    /// The colour of the surface nobody painted.
    bare: [u8; 3],
    /// Where the slicer's presets are found.
    places: Places,
    /// The folder of the slicer's presets that is kept, if one is.
    presets: Option<PathBuf>,
    /// The steepest the printer manages, if the overhang view is on.
    steepest: Option<f32>,
    path: PathBuf,
}

/// How a file holds the paints, which are worked out on screen and stored
/// nowhere.
enum Painted {
    /// Not at all; or as the filament that prints each triangle, which is in
    /// the meshes.
    InTheMeshes,
    /// A colour at every vertex, for each body.
    Colours(Vec<Vec<[u8; 3]>>),
    /// Each body laid out flat, with pictures on that.
    Pictures(Vec<Pictures>),
}

struct Pictures {
    unwrap: Unwrap,
    /// The paint, as a PNG.
    colour: Vec<u8>,
    /// For a GLB: the occlusion, roughness and metal, and the sculpt's own
    /// surface direction, so that a thinned mesh is lit as the model is.
    beside: Option<[Vec<u8>; 2]>,
}

impl Export {
    /// Make the files and put them in place. `None` if it was stopped, and then
    /// nothing was.
    ///
    /// Refuses to write anything that would not print, before a file is begun.
    /// A slicer given a mesh with holes either rejects it or fills it wrong, and
    /// finding that out after a failed print is worse than being told here.
    ///
    /// **The words name how many bodies were omitted, unconditionally --
    /// including when the answer is none.** The eye is one bit in a forty-byte
    /// node record with no integrity check of any kind, and it is the bit that
    /// decides whether a part reaches the printer: a single flipped bit is a
    /// perfectly legal value that loads without error. The brick stream is
    /// defended by a checked distance decode and the node table is defended by
    /// nothing, so this is the whole of that defence and it costs one format
    /// string. Making it conditional would mean silence is ambiguous between
    /// "nothing was hidden" and "the count was never computed", which is exactly
    /// the reading it exists to prevent.
    fn write(self, progress: &Progress) -> Option<CameTo> {
        let started = Instant::now();
        let (meshed, painted) = self.shares();
        // Decimated or not, what comes back is welded, validated and judged
        // by the same verdict below. A decimated body that would not print is
        // handed back at full density by the decimator itself, and says so.
        let spec = self.tolerance_mm.map(DecimateSpec::within);
        let meshing = progress.stretch(0..meshed);
        let (mut bodies, reports) = self.doc.export_bodies_telling(&self.visible, spec, meshing)?;
        // Per body, never over the union: a document whose second body is
        // empty sums to a printable report while half the print is missing.
        if let Err(why) = hani_core::export::document_verdict(&bodies) {
            return Some(Err(format!("not exported, {}", reports::not_exported(&why))));
        }
        let paint = self.painted(&mut bodies, progress.stretch(meshed..painted))?;
        let Self { doc, bodies: of, format, palette, places, presets, steepest, path, .. } = self;
        // What the person has changed since is no longer held twice.
        drop(doc);

        // Only a 3MF asks the user's OrcaSlicer presets, off the disk.
        let settings = (format == ExportFormat::ThreeMf)
            .then(|| crate::slicer::project_settings_body(&places, presets.as_deref(), &palette))
            .flatten();
        let plate_centre = (format == ExportFormat::ThreeMf)
            .then(|| crate::slicer::plate_centre(&places, presets.as_deref()))
            .flatten();
        let project = threemf::Project {
            filaments: palette.as_filaments(),
            placement: threemf::Placement { plate_centre },
            settings: settings.as_deref(),
        };
        let steps =
            Steps::new(progress.stretch(painted..1000), about_bytes(format, &bodies, &paint));
        let written = parts(format, &bodies, &paint, &project, &path, &steps);
        if let Err(why) = put_in_place(written, progress)? {
            return Some(Err(why));
        }

        let count = bodies.len();
        let reported = bodies.iter().map(|(_, _, report)| *report);
        let summary = reports::mesh(&hani_core::MeshReport::summed(reported));
        // What the decimation did, or nothing at all for a full export.
        let decimation = spec
            .map(|_| format!("; {}", reports::decimated(&DecimateReport::summed(&reports))))
            .unwrap_or_default();
        let overhangs = steepest
            .map(|steepest| super::overhang::summary(&bodies, steepest))
            .unwrap_or_default();
        // STL has nowhere to put an object boundary, so several bodies
        // arrive in a slicer as one part. Said here rather than
        // discovered after slicing.
        let fused = if format == ExportFormat::Stl && count > 1 {
            " (STL fuses them into one part)"
        } else {
            ""
        };
        // No silent fallback. Without the user's presets the file still
        // opens, but OrcaSlicer invents a machine named after it and
        // displaces whatever printer they had selected -- which looks
        // like the application broke their slicer rather than like a
        // setting that could not be read.
        let unbound = if format == ExportFormat::ThreeMf && settings.is_none() {
            ". No printer named: pick your machine in OrcaSlicer, then export again"
        } else {
            ""
        };
        Some(Ok(format!(
            "exported {count} of {of} bodies; {} hidden{fused}: {summary}{decimation}{overhangs} \
             to {} ({:.1} MB, {:.0} ms){unbound}",
            of.saturating_sub(count),
            shown_path(&path),
            crate::files::size(&path) as f64 / (1024.0 * 1024.0),
            started.elapsed().as_secs_f64() * 1000.0,
        )))
    }

    /// How many of the thousandths are told once the meshes are made, and once
    /// the paint is on them; writing the files is the rest. By what each took of
    /// a painted ball of 4.9 million triangles (`docs/PERFORMANCE.md`).
    fn shares(&self) -> (u32, u32) {
        match (self.format, self.tolerance_mm) {
            (ExportFormat::Textured | ExportFormat::Glb, Some(_)) => (920, 990),
            (_, Some(_)) => (980, 985),
            (ExportFormat::Stl, None) => (800, 800),
            (ExportFormat::Obj, None) => (420, 420),
            (ExportFormat::ThreeMf, None) => (320, 420),
            (ExportFormat::Ply, None) => (580, 800),
            (ExportFormat::Textured, None) => (90, 850),
            (ExportFormat::Glb, None) => (50, 900),
        }
    }

    /// The paint as the format has it: a colour a vertex for a PLY, a filament a
    /// triangle for a 3MF, and pictures for what carries them. `None` if it was
    /// stopped.
    fn painted(&self, bodies: &mut [ExportedBody], stretch: Stretch<'_>) -> Option<Painted> {
        let filaments = self.palette.swatches();
        let bake = Bake { filaments: &filaments, unpainted: self.bare };
        let volume = |id| self.doc.volume(id).expect("the body was exported from it");
        let vertices = bodies.iter().map(|(_, mesh, _)| mesh.positions.len()).sum();
        let steps = Steps::new(stretch, vertices);
        match self.format {
            ExportFormat::Stl | ExportFormat::Obj => Some(Painted::InTheMeshes),
            ExportFormat::Ply => {
                let colours = bodies.iter().map(|(meta, mesh, _)| {
                    bake.vertex_colours_telling(volume(meta.id), mesh, &steps)
                });
                Some(Painted::Colours(colours.collect::<Option<_>>()?))
            }
            ExportFormat::ThreeMf => {
                // What is painted prints in the filament nearest it.
                for (meta, mesh, _) in bodies {
                    mesh.slots = bake.printed_slots_telling(volume(meta.id), mesh, &steps)?;
                }
                Some(Painted::InTheMeshes)
            }
            ExportFormat::Textured | ExportFormat::Glb => {
                let triangles = |bodies: &[ExportedBody]| {
                    bodies.iter().map(|(_, mesh, _)| mesh.triangles.len()).sum::<usize>()
                };
                let (of, mut done) = (triangles(bodies), 0);
                let mut pictures = Vec::with_capacity(bodies.len());
                for body in &*bodies {
                    let to = done + body.1.triangles.len();
                    pictures.push(self.pictures(body, &bake, stretch.share(done..to, of))?);
                    done = to;
                }
                Some(Painted::Pictures(pictures))
            }
        }
    }

    /// A body laid out flat, and its paint as a picture on that.
    ///
    /// From the mesh that is being written, whatever detail it was exported at:
    /// the picture is read off the model and not off the mesh, so a decimated
    /// export keeps its fine paint. See `hani_core::export::texture`.
    fn pictures(
        &self,
        (meta, mesh, _): &ExportedBody,
        bake: &Bake<'_>,
        stretch: Stretch<'_>,
    ) -> Option<Pictures> {
        let volume = self.doc.volume(meta.id).expect("the body was exported from it");
        let spec = UnwrapSpec { size: self.texture_size, ..UnwrapSpec::default() };
        // As `shares`: laying out takes the most.
        let (unwrapped, coloured) =
            if self.format == ExportFormat::Glb { (10, 14) } else { (15, 20) };
        let unwrap = mesh.unwrapped_telling(spec, stretch.share(0..unwrapped, 20))?;
        let share = stretch.share(unwrapped..coloured, 20);
        let colour = png(&unwrap.baked_telling(mesh, volume, bake, spec.margin, share)?);
        let beside = if self.format == ExportFormat::Glb {
            let share = stretch.share(14..17, 20);
            let finish = png(&unwrap.finish_baked(mesh, volume, spec.margin, share)?);
            let share = stretch.share(17..20, 20);
            Some([finish, png(&unwrap.normals_baked(mesh, volume, spec.margin, share)?)])
        } else {
            None
        };
        Some(Pictures { unwrap, colour, beside })
    }
}

/// A picture as the bytes of a PNG.
fn png(texture: &Texture) -> Vec<u8> {
    let mut png = Vec::new();
    image::write_buffer_with_format(
        &mut std::io::Cursor::new(&mut png),
        &texture.rgba,
        texture.size,
        texture.size,
        image::ExtendedColorType::Rgba8,
        image::ImageFormat::Png,
    )
    .expect("a square picture of four bytes a texel is encoded in memory");
    png
}

/// About how many bytes the files come to, to say how far their writing is: by
/// what a triangle took in each, measured of a painted ball.
fn about_bytes(format: ExportFormat, bodies: &[ExportedBody], paint: &Painted) -> usize {
    let a_triangle = match format {
        ExportFormat::Stl => 50,
        ExportFormat::Obj => 84,
        ExportFormat::ThreeMf => 90,
        ExportFormat::Ply => 27,
        ExportFormat::Textured => 115,
        ExportFormat::Glb => 37,
    };
    let triangles: usize = bodies.iter().map(|(_, mesh, _)| mesh.triangles.len()).sum();
    let pictures: usize = match paint {
        Painted::Pictures(pictures) => pictures
            .iter()
            .map(|of| of.colour.len() + of.beside.iter().flatten().map(Vec::len).sum::<usize>())
            .sum(),
        Painted::InTheMeshes | Painted::Colours(_) => 0,
    };
    triangles * a_triangle + pictures
}

/// Every file of the export, written whole and on the disk, in the order they
/// are to be put in place: what names the others is the last.
fn parts(
    format: ExportFormat,
    bodies: &[ExportedBody],
    paint: &Painted,
    project: &threemf::Project<'_>,
    path: &Path,
    steps: &Steps<'_>,
) -> Result<Vec<Written>, NotWritten> {
    let named: Vec<(&str, &ExportMesh)> =
        bodies.iter().map(|(meta, mesh, _)| (meta.name.as_str(), mesh)).collect();
    let one = |file| Ok(vec![file]);
    match (format, paint) {
        (ExportFormat::Ply, Painted::Colours(colours)) => {
            let coloured: Vec<ply::Coloured<'_>> = named
                .iter()
                .zip(colours)
                .map(|((_, mesh), colours)| ply::Coloured { mesh, colours })
                .collect();
            one(part(path, steps, |out| ply::write_all(&coloured, out))?)
        }
        (ExportFormat::Textured, Painted::Pictures(pictures)) => {
            write_textured(&named, pictures, path, steps)
        }
        (ExportFormat::Glb, Painted::Pictures(pictures)) => {
            let bodies: Vec<glb::Body<'_>> = named
                .iter()
                .zip(pictures)
                .map(|((name, mesh), of)| glb::Body {
                    name,
                    mesh,
                    unwrap: &of.unwrap,
                    png: &of.colour,
                    finish_png: of.beside.as_ref().map(|[finish, _]| finish.as_slice()),
                    normal_png: of.beside.as_ref().map(|[_, normal]| normal.as_slice()),
                })
                .collect();
            one(part(path, steps, |out| glb::write(&bodies, out))?)
        }
        // The 3MF carries the user's own filament slots, sits on their bed, and
        // names the presets their slicer already has -- none of which the
        // geometry knows anything about.
        (ExportFormat::ThreeMf, _) => {
            one(part(path, steps, |out| threemf::write_project(&named, project, out))?)
        }
        (ExportFormat::Obj, _) => one(part(path, steps, |out| obj::write_all(&named, out))?),
        (ExportFormat::Stl, _) => one(part(path, steps, |out| stl::write_all(&named, out))?),
        (ExportFormat::Ply | ExportFormat::Textured | ExportFormat::Glb, _) => {
            unreachable!("{format:?} was painted as another format")
        }
    }
}

/// The bodies as an OBJ with a material file and a picture each, beside it
/// under the same name: `figure.obj`, `figure.mtl`, `figure_1.png`,
/// `figure_2.png`. In a browser each is a download of its own.
fn write_textured(
    named: &[(&str, &ExportMesh)],
    pictures: &[Pictures],
    path: &Path,
    steps: &Steps<'_>,
) -> Result<Vec<Written>, NotWritten> {
    let stem = path.file_stem().map(|stem| stem.to_string_lossy().into_owned()).unwrap_or_default();
    let names: Vec<String> =
        (1..=named.len()).map(|number| format!("{stem}_{number}.png")).collect();
    let mut files = Vec::with_capacity(names.len() + 2);
    for (name, of) in names.iter().zip(pictures) {
        let picture = path.with_file_name(name);
        files.push(part(&picture, steps, |out| out.write_all(&of.colour))?);
    }
    let textured: Vec<Textured<'_>> = named
        .iter()
        .zip(pictures)
        .zip(&names)
        .map(|(((name, mesh), of), picture)| Textured { name, mesh, unwrap: &of.unwrap, picture })
        .collect();
    let materials = format!("{stem}.mtl");
    let beside = path.with_file_name(&materials);
    files.push(part(&beside, steps, |out| write_mtl(&textured, out))?);
    files.push(part(path, steps, |out| write_obj(&textured, &materials, out))?);
    Ok(files)
}

/// A file of an export, whole and on the disk, and not yet in its place.
pub(super) struct Written {
    path: PathBuf,
    ready: Ready,
}

/// The file of an export that could not be written, and why.
pub(super) struct NotWritten {
    path: PathBuf,
    why: std::io::Error,
}

impl NotWritten {
    /// What the status line says of it.
    fn words(&self) -> String {
        format!("could not write {}: {}", shown_path(&self.path), self.why)
    }
}

/// The file at `path` written whole by `write` to a part, which is on the disk
/// and not yet in its place. An error if it was stopped, as any other.
pub(super) fn part(
    path: &Path,
    steps: &Steps<'_>,
    write: impl FnOnce(&mut BufWriter<Part<'_>>) -> std::io::Result<()>,
) -> Result<Written, NotWritten> {
    let ready = || {
        let mut out = BufWriter::new(Part { path, begun: None, steps });
        write(&mut out)?;
        let mut part = out.into_inner().map_err(IntoInnerError::into_error)?;
        part.begin()?;
        match part.begun {
            Some(begun) => begun.into_part().ready(),
            None => unreachable!("it was just begun"),
        }
    };
    let path = path.to_path_buf();
    match ready() {
        Ok(ready) => Ok(Written { path, ready }),
        Err(why) => Err(NotWritten { path, why }),
    }
}

/// Put `written` in place of the files that are there, if nobody has stopped it
/// first: from here on nobody can. `None` if it was stopped.
///
/// Whatever can be seen to be in the way is looked for before the first is put,
/// and leaves every older file. A file that is refused all the same, after
/// others are in their places, ends it there, and what is said names it and
/// says which files are the new ones.
pub(super) fn put_in_place(
    written: Result<Vec<Written>, NotWritten>,
    progress: &Progress,
) -> Option<Result<(), String>> {
    let put = written
        .and_then(have_room)
        .map_err(|refused| refused.words())
        .and_then(|files| if progress.commit() { put_each(files) } else { Ok(()) });
    if progress.is_stopped() {
        return None;
    }
    Some(put)
}

/// The files, if nothing is seen to be in the way of any.
fn have_room(files: Vec<Written>) -> Result<Vec<Written>, NotWritten> {
    for (at, file) in files.iter().enumerate() {
        let twice = files[..at].iter().any(|before| before.ready.goes_where(&file.ready));
        let room = if twice {
            Err(std::io::Error::other("another file of the export goes there"))
        } else {
            file.ready.has_room()
        };
        room.map_err(|why| NotWritten { path: file.path.clone(), why })?;
    }
    Ok(files)
}

/// Put them in place in turn, up to the first that is refused.
fn put_each(files: Vec<Written>) -> Result<(), String> {
    let names: Vec<String> = files
        .iter()
        .map(|file| shown(file.path.file_name().unwrap_or_default().to_string_lossy()))
        .collect();
    for (at, Written { path, ready }) in files.into_iter().enumerate() {
        if let Err(why) = ready.put() {
            let mut words = NotWritten { path, why }.words();
            for (names, are) in [(&names[..at], "new"), (&names[at + 1..], "not written")] {
                if let Some(names) = listed(names) {
                    words.push_str(&format!("; {are}: {names}"));
                }
            }
            return Err(words);
        }
    }
    Ok(())
}

/// The names one after another, the first few of many.
fn listed(names: &[String]) -> Option<String> {
    const MOST: usize = 3;
    let few = names[..names.len().min(MOST)].join(", ");
    match names.len() {
        0 => None,
        1..=MOST => Some(few),
        all => Some(format!("{few} and {} more", all - MOST)),
    }
}

/// The most that is written between one look at whether to go on and the next.
const AT_ONCE: usize = 1 << 20;

/// A file being written to a part of its own, which is begun with its first
/// byte: some formats are put together in memory, for seconds, and a window
/// that closes meanwhile leaves nothing.
pub(super) struct Part<'a> {
    path: &'a Path,
    begun: Option<SyncedAsItGoes>,
    steps: &'a Steps<'a>,
}

impl Part<'_> {
    fn begin(&mut self) -> std::io::Result<&mut SyncedAsItGoes> {
        if !self.steps.goes_on() {
            return Err(std::io::Error::other("it was stopped"));
        }
        let begun = match self.begun.take() {
            Some(begun) => begun,
            None => SyncedAsItGoes::over(Replacement::begin(self.path, Links::Follow)?),
        };
        Ok(self.begun.insert(begun))
    }
}

impl Write for Part<'_> {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        let written = self.begin()?.write(&bytes[..bytes.len().min(AT_ONCE)])?;
        self.steps.step(written);
        Ok(written)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.begun.as_mut().map_or(Ok(()), Write::flush)
    }
}

#[cfg(test)]
#[path = "exporting_tests.rs"]
pub(super) mod exporting_tests;
