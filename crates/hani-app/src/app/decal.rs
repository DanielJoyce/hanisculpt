// SPDX-License-Identifier: AGPL-3.0-only

//! The Decal touch: a picture dabbed onto the model. Stage 5 of
//! `docs/PAINT-RACK.md`, section 6; the dab itself is
//! [`hani_core::paint::decal`].
//!
//! Press where it goes; drag away to size it and round to turn it, and it
//! is dabbed when the button comes up. While it is dragged it is drawn
//! over the model and not laid: the picture on a grid cast along the view
//! onto the surface, each cell in the picture's colour. Asked for by the
//! maintainer on 2026-11-25 ("render as decal before actually stamping
//! onto paint layer"): it was dabbed again at every move, which grew with
//! the cube of its size, 50 ms a move at 21 mm across. A click dabs it at
//! the brush's size. Under the body's symmetry it is drawn and dabbed at
//! every twin's place too (issue 448). It goes on the active layer if that is a decal layer, or on a new
//! one over it named for the picture, and the new layer and the dab are
//! one undo entry.
//!
//! Pictures are the six that come with the application, and any picture
//! taken in, which is kept in `decals/` in the data directory as the
//! brushes are: under its own name, or with a number after it where a
//! different picture has that name, and never written over. Any picture can go on as a decal, in its own colours, or
//! as a stamp, a stencil in the paint in hand. A decal of a few flat
//! colours goes on in its slots, each in the paint it was given: see
//! `app/decal_slots.rs`.

use crate::ui::Spec;
use std::cell::OnceCell;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock};

use glam::Vec2;
use hani_core::paint::decal::{BuiltInPicture, Dab, DabPaint, Picture};
use hani_core::{Change, Entry, NodeId};
use iced::widget::{button, column, row, text, text_input};
use iced::{Element, Length, Task};

use super::Hani;
use super::decal_slots::{Held, KeptAt};
use super::layers::Before;
use super::status::Status;
use crate::app::PaintTouch;
use crate::message::Message;
use crate::theme;

/// The directory of the user's own pictures, in the data directory.
const DIRECTORY: &str = "decals";
/// A drag shorter than this, in pixels, is a click.
const CLICK_PX: f32 = 4.0;
/// How soft an edge may be, as a share of the picture's size.
const SOFT_SPEC: Spec = Spec::percent(0.0..=0.5);

/// The six pictures that come with the application, in
/// `BuiltInPicture::ALL`'s order, each read into its slots and every slot in
/// the picture's own colour. Drawn once a run, the first time one is asked
/// for: the picture and its slots are behind an `Arc` and nothing writes to
/// them, so a [`DecalState`] has a copy of each to set the slots of. Drawing
/// the six is about 4.6 ms (issue 631), which a start does not wait for
/// (issue 850).
static BUILT_IN: LazyLock<Vec<Held>> = LazyLock::new(|| {
    BuiltInPicture::ALL
        .into_iter()
        .map(|which| {
            let picture = Arc::new(which.picture());
            Held::new(which.label().to_string(), picture, KeptAt::BuiltIn(which), "")
        })
        .collect()
});

/// A triangle of what is drawn of a dab, and its colour.
type Drawn = ([glam::Vec3; 3], [f32; 4]);

/// A dab under way.
#[derive(Debug, Clone)]
struct Gesture {
    pressed: Vec2,
    dab: Dab,
    /// The dab and its twins, as they are drawn and will be laid.
    dabs: Vec<Dab>,
    /// Whether it stamps a varnish's finish on the Varnish layer, and not
    /// a colour on a decal layer ([`Hani::stamps_a_finish`]).
    finish: bool,
    /// What is drawn of it until it is laid: triangles on the surface, each
    /// with its colour.
    preview: Vec<Drawn>,
}

/// What a stamp of a finish is drawn in while it is dragged: a pale sheen,
/// for a finish has no colour of its own.
const FINISH_SHOWN: [u8; 3] = [226, 232, 238];

/// How many cells across the preview's grid is, of the dab in hand and of
/// a single twin of it.
const PREVIEW_CELLS: usize = 48;

/// The fewest cells across a twin's preview is, however many there are.
const FEWEST_CELLS: usize = 8;

/// The Decal touch's settings, and a dab under way.
#[derive(Debug)]
pub(super) struct DecalState {
    pub chosen: DecalPick,
    /// As a stamp in the paint in hand, rather than in its own colours.
    pub as_stamp: bool,
    pub soft: f32,
    /// The six that come with the application, in `BuiltInPicture::ALL`'s
    /// order: not here until one is asked for ([`DecalState::built_ins`]).
    built_in: OnceCell<Vec<Held>>,
    /// What the slots of each were set to when the settings were read, by
    /// the picture's label ([`super::decal_slots::built_in_kept`]).
    built_in_kept: Vec<(String, String)>,
    /// The user's own pictures, by name.
    pub own: Vec<Held>,
    /// The folder they are kept in. `None` where there is none, as in a
    /// browser, or before [`DecalState::kept`] has read it.
    pub(super) directory: Option<PathBuf>,
    /// The settings file of the built-in pictures' slots; `None` where
    /// `directory` is.
    pub(super) built_in_file: Option<PathBuf>,
    /// What is typed for the name of the picture chosen, until Enter.
    typed: Option<String>,
    gesture: Option<Gesture>,
    /// The stack before a dab made its decal layer, for the one entry.
    made_layer: Option<Before>,
    /// How wide the last dab was, world units, for a measurement.
    #[cfg(test)]
    pub last_size: f32,
}

impl Default for DecalState {
    /// The six that come with the application, in their own colours, and
    /// none of the user's own.
    fn default() -> Self {
        Self {
            chosen: DecalPick::BuiltIn(BuiltInPicture::Star),
            as_stamp: false,
            soft: 0.0,
            built_in: OnceCell::new(),
            built_in_kept: Vec::new(),
            own: Vec::new(),
            directory: None,
            built_in_file: None,
            typed: None,
            gesture: None,
            made_layer: None,
            #[cfg(test)]
            last_size: 0.0,
        }
    }
}

impl DecalState {
    /// The user's own pictures, from their folder in `places`, and the
    /// built-in ones with their slots as its settings have them.
    pub(super) fn kept(places: &crate::paths::Places) -> Self {
        let directory = places.on_disk().and_then(|places| places.data_file(DIRECTORY));
        let own = directory.clone().map(load_all).unwrap_or_default();
        let built_in_file = places.config_file(super::decal_slots::BUILT_IN_FILE);
        let built_in_kept = super::decal_slots::built_in_kept(built_in_file.as_deref());
        Self { own, directory, built_in_file, built_in_kept, ..Self::default() }
    }

    /// The picture chosen: the star when what was chosen is not there.
    pub(super) fn held(&self) -> &Held {
        match self.chosen {
            DecalPick::Own(at) if at < self.own.len() => &self.own[at],
            DecalPick::BuiltIn(which) => {
                let at = BuiltInPicture::ALL.iter().position(|each| *each == which).unwrap_or(0);
                &self.built_ins()[at]
            }
            DecalPick::Own(_) => &self.built_ins()[0],
        }
    }

    /// The picture chosen, to set its slots; `None` when what was chosen is
    /// not there.
    pub(super) fn held_mut(&mut self) -> Option<&mut Held> {
        match self.chosen {
            DecalPick::Own(at) => self.own.get_mut(at),
            DecalPick::BuiltIn(which) => {
                let at = BuiltInPicture::ALL.iter().position(|each| *each == which)?;
                self.built_ins();
                self.built_in.get_mut()?.get_mut(at)
            }
        }
    }

    /// The six that come with the application, their slots as they are set.
    pub(super) fn built_ins(&self) -> &[Held] {
        self.built_in.get_or_init(|| {
            let kept = |held: &Held| {
                let mut each = self.built_in_kept.iter();
                each.find(|(label, _)| *label == held.name).map_or("", |(_, lines)| lines.as_str())
            };
            BUILT_IN.iter().map(|held| held.clone().set_as(kept(held))).collect()
        })
    }

    /// The colour of each cell of the dab being dragged, as drawn.
    #[cfg(test)]
    pub(super) fn gesture_preview(&self) -> Vec<[f32; 4]> {
        self.gesture
            .as_ref()
            .map(|gesture| gesture.preview.iter().map(|(_, colour)| *colour).collect())
            .unwrap_or_default()
    }
}

/// A picture file as a picture, its name, and whether it is a copy this
/// application made.
fn read_picture(path: &Path) -> Result<(String, Arc<Picture>, bool), String> {
    let bytes = std::fs::read(path).map_err(|error| error.to_string())?;
    let file_name = path.file_name().map(|name| name.to_string_lossy()).unwrap_or_default();
    let (name, picture) = picture_of(&file_name, &bytes)?;
    let ours = own_pictures::is_ours(path, &bytes);
    Ok((name, picture, ours))
}

/// The stem of a picture file's name: the name it is kept and listed under.
fn stem_of(file_name: &str) -> Option<String> {
    Path::new(file_name).file_stem().map(|stem| stem.to_string_lossy().into_owned())
}

/// The bytes of the picture file called `file_name` as a picture, and the
/// name it goes by: its file's name without the extension. Why not, under
/// the file's name ([`crate::files::decoded`]).
fn picture_of(file_name: &str, bytes: &[u8]) -> Result<(String, Arc<Picture>), String> {
    let picture = crate::files::decoded(file_name, bytes, rgba).map_err(|why| why.to_string())?;
    let name = stem_of(file_name).unwrap_or_else(|| "picture".to_string());
    Ok((name, Arc::new(picture)))
}

/// A picture decoded as a decal's picture.
fn rgba(picture: image::DynamicImage) -> Result<Picture, String> {
    let image = picture.into_rgba8();
    let (width, height) = (image.width() as usize, image.height() as usize);
    if width == 0 || height == 0 {
        return Err("the picture is empty".to_string());
    }
    let rgba = image.pixels().map(|pixel| pixel.0).collect();
    Ok(Picture { width, height, rgba })
}

/// Every picture in `directory`, by name, each with its slots as its slot
/// file beside it holds them, or in its own colours where there is none.
pub(super) fn load_all(directory: PathBuf) -> Vec<Held> {
    let Ok(entries) = std::fs::read_dir(&directory) else {
        return Vec::new();
    };
    let mut pictures: Vec<_> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension().is_some_and(|extension| {
                let extension = extension.to_string_lossy().to_lowercase();
                crate::files::PICTURE_EXTENSIONS.contains(&extension.as_str())
            })
        })
        .filter_map(|path| read_picture(&path).ok())
        .map(|(name, picture, ours)| held_own(&directory, name, picture).taken_in(ours))
        .collect();
    pictures.sort_by(|a, b| a.name.cmp(&b.name));
    pictures
}

/// A picture of the user's own, with its slots as its slot file in
/// `directory` holds them.
fn held_own(directory: &Path, name: String, picture: Arc<Picture>) -> Held {
    let kept =
        std::fs::read_to_string(super::decal_slots::own_file(directory, &name)).unwrap_or_default();
    Held::new(name.clone(), picture, KeptAt::Own(name), &kept)
}

/// Ask for a picture, read it, and keep a copy among the user's own, in
/// `directory`. `None` when the dialog was dismissed.
async fn take_in(
    near: crate::last_folder::LastFolder,
    directory: Option<PathBuf>,
) -> Option<Result<TakenPicture, String>> {
    let picked = crate::files::pick(near, "Decal picture", crate::files::PICTURE).await?;
    Some(taken_from(picked, directory.as_deref()))
}

/// A picture picked, as its name and bytes, and kept in `directory` by
/// [`keep_picture`]. Nothing is kept where there is no directory, as in a
/// browser, or where its name has no stem to keep it under.
pub(super) fn taken_from(
    picked: Result<crate::files::Picked, crate::files::Refused>,
    directory: Option<&Path>,
) -> Result<TakenPicture, String> {
    // Read once: what is kept is what was read, whatever happens to the
    // file after.
    let crate::files::Picked { name: file_name, bytes } =
        picked.map_err(|refused| refused.to_string())?;
    let (name, picture) = picture_of(&file_name, &bytes)?;
    Ok(match directory.filter(|_| stem_of(&file_name).is_some()) {
        Some(directory) => {
            let extension =
                Path::new(&file_name).extension().map_or("png".into(), |of| of.to_string_lossy());
            let (name, kept) = keep_picture(directory, &bytes, &extension, &name);
            // A copy that failed is held for this run alone.
            let ours = kept.is_err() || own_pictures::has_ours(directory, &name);
            TakenPicture { name, picture, kept, ours }
        }
        None => TakenPicture { name, picture, kept: Ok(()), ours: true },
    })
}

/// Keep a copy of the bytes of a picture file, whose name is `stem` and
/// extension `extension`, in `directory`; the name it is kept under, and
/// whether it was written. A copy that fails is under a name no file has.
///
/// Under its own name, unless a file of that name (of any extension, its
/// slot file too, in any case) is there: then, if one of them is this same
/// picture, byte for byte, it is that one again and is not written, and
/// keeps its slots; otherwise the name with a number after it that no
/// file has. A picture of the same name is never written over (issue 423),
/// a name with a dot first among them (issue 498).
fn keep_picture(
    directory: &Path,
    bytes: &[u8],
    extension: &str,
    stem: &str,
) -> (String, Result<(), String>) {
    let there: Vec<(String, PathBuf)> = std::fs::read_dir(directory)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter_map(|path| Some((path.file_stem()?.to_string_lossy().to_lowercase(), path)))
        .collect();
    for n in 1.. {
        let name = if n == 1 { stem.to_string() } else { format!("{stem} {n}") };
        let lower = name.to_lowercase();
        let named: Vec<&PathBuf> =
            there.iter().filter(|(of, _)| *of == lower).map(|(_, path)| path).collect();
        if let Some(same) =
            named.iter().find(|path| std::fs::read(path).is_ok_and(|was| was == *bytes))
        {
            let of = same.file_stem().map(|of| of.to_string_lossy().into_owned());
            return (of.unwrap_or(name), Ok(()));
        }
        if named.is_empty() {
            let path = directory.join(format!("{name}.{extension}"));
            let written = crate::files::write_replacing(&path, bytes);
            if written.is_ok()
                && let Err(why) = own_pictures::note(&path, bytes)
            {
                // The picture is kept all the same, as one put there by hand.
                log::warn!("{name} is not listed as a copy of ours: {why}");
            }
            return (name, written);
        }
    }
    unreachable!("a free name")
}

/// Which picture a decal is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DecalPick {
    BuiltIn(hani_core::paint::decal::BuiltInPicture),
    /// One of the user's own, by its place.
    Own(usize),
}

/// A picture taken in for a decal: the name it is kept under, which is its
/// file's, or that with a number after it where a different picture has
/// the name already; the picture; and whether its copy was kept, or why
/// not (issue 423).
#[derive(Debug, Clone)]
pub struct TakenPicture {
    pub name: String,
    pub picture: std::sync::Arc<hani_core::paint::decal::Picture>,
    pub kept: Result<(), String>,
    /// The file it is kept as is this application's copy, and not one put
    /// there by hand.
    pub ours: bool,
}

/// A change to the Decal touch.
#[derive(Debug, Clone)]
pub enum DecalMessage {
    Chosen(DecalPick),
    /// As a stamp in the paint in hand, or in its own colours.
    AsStamp(bool),
    Soft(f32),
    /// Ask for a picture.
    TakeIn,
    /// A picture picked, read, and copied among the user's own; or why it
    /// could not be read; or nothing picked.
    TakenIn(Option<Result<TakenPicture, String>>),
    /// The chosen picture's slot, counted from nought, given the paint in
    /// hand. See `app/decal_slots.rs`.
    SlotGiven(usize),
    /// Every slot of the chosen picture back to the file's own colour.
    SlotsReset,
    /// Typed in the name of the picture chosen, one taken in.
    NameTyped(String),
    /// Enter in it: the picture is called that.
    Renamed,
    /// Take the picture chosen out of the user's own, and delete its file.
    Removed,
}

impl Hani {
    pub(super) fn decal_changed(&mut self, message: DecalMessage) -> Task<Message> {
        let decal = &mut self.painting.decal;
        match message {
            DecalMessage::Chosen(pick) => {
                decal.typed = None;
                decal.chosen = pick;
                if let DecalPick::BuiltIn(which) = pick {
                    decal.as_stamp = which.is_stamp();
                }
            }
            DecalMessage::AsStamp(on) => decal.as_stamp = on,
            DecalMessage::Soft(soft) => decal.soft = SOFT_SPEC.held(soft),
            DecalMessage::TakeIn => {
                return Task::perform(
                    take_in(self.last_folder.clone(), decal.directory.clone()),
                    |taken| Message::Decal(DecalMessage::TakenIn(taken)),
                );
            }
            DecalMessage::TakenIn(None) => {}
            DecalMessage::TakenIn(Some(Err(why))) => {
                self.status = Status::refused(format!("could not read the picture: {why}"));
            }
            DecalMessage::NameTyped(name) => decal.typed = Some(name),
            DecalMessage::Renamed => self.rename_the_decal(),
            DecalMessage::Removed => self.remove_the_decal(),
            DecalMessage::TakenIn(Some(Ok(TakenPicture { name, picture, kept, ours }))) => {
                decal.typed = None;
                decal.own.retain(|held| held.name != name);
                // Its slots as a slot file of the same name holds them: the
                // same picture taken in again keeps them.
                let held = match &decal.directory {
                    Some(directory) => held_own(directory, name.clone(), picture),
                    None => Held::new(name.clone(), picture, KeptAt::Own(name.clone()), ""),
                };
                let slots = held.paints.len();
                decal.own.push(held.taken_in(ours));
                decal.chosen = DecalPick::Own(decal.own.len() - 1);
                let name = crate::files::shown(&name);
                self.status = match (kept, slots) {
                    (Err(why), _) => Status::refused(crate::files::not_kept(name, why)),
                    (Ok(()), 0) => Status::told(format!("took in {name}, in its own colours")),
                    (Ok(()), 1) => Status::told(format!("took in {name}, one slot")),
                    (Ok(()), n) => Status::told(format!("took in {name}, {n} slots")),
                };
            }
            DecalMessage::SlotGiven(_) | DecalMessage::SlotsReset => {
                self.decal_slots_changed(&message);
            }
        }
        Task::none()
    }

    /// The picture chosen, taken out of the user's own, and its file with
    /// it. The next is chosen after it, or the star when it was the last.
    fn remove_the_decal(&mut self) {
        let decal = &mut self.painting.decal;
        let DecalPick::Own(at) = decal.chosen else { return };
        let Some(name) = decal.own.get(at).filter(|held| held.ours).map(|held| held.name.clone())
        else {
            return;
        };
        let shown = crate::files::shown(&name);
        if let Some(directory) = &decal.directory
            && let Err(why) = own_pictures::remove(directory, &name)
        {
            self.status = Status::refused(format!("{shown} not removed: {why}"));
            return;
        }
        decal.own.remove(at);
        decal.typed = None;
        decal.chosen = match decal.own.len() {
            0 => DecalPick::BuiltIn(BuiltInPicture::Star),
            left => DecalPick::Own(at.min(left - 1)),
        };
        self.status = Status::told(format!("{shown} removed"));
    }

    /// The picture chosen called what was typed, its file and its slots'
    /// with it.
    fn rename_the_decal(&mut self) {
        let decal = &mut self.painting.decal;
        let DecalPick::Own(at) = decal.chosen else { return };
        let Some(typed) = decal.typed.take() else { return };
        let Some(from) = decal.own.get(at).filter(|held| held.ours).map(|held| held.name.clone())
        else {
            return;
        };
        // What a name cannot hold is dropped, and what is left may be the
        // name it has.
        let to = own_pictures::name_of(&typed);
        if to.as_ref() == Ok(&from) {
            return;
        }
        let renamed = to.and_then(|to| {
            let taken = |held: &Held| held.name.to_lowercase() == to.to_lowercase();
            if decal.own.iter().enumerate().any(|(other, held)| other != at && taken(held)) {
                return Err(format!("{to} is another picture's name"));
            }
            if let Some(directory) = &decal.directory {
                own_pictures::rename(directory, &from, &to)?;
            }
            Ok(to)
        });
        let from = crate::files::shown(&from);
        self.status = match renamed {
            Ok(to) => {
                let held = &mut decal.own[at];
                held.name = to.clone();
                held.kept = KeptAt::Own(to.clone());
                Status::told(format!("{from} is called {to} now"))
            }
            Err(why) => Status::refused(format!("{from} not renamed: {why}")),
        };
    }

    /// The name of the picture chosen, to change, and *Remove*, for one
    /// taken in; greyed for one put in the folder by hand.
    fn own_picture_controls(&self) -> Option<Element<'_, Message>> {
        let decal = &self.painting.decal;
        let DecalPick::Own(at) = decal.chosen else { return None };
        let held = decal.own.get(at)?;
        let greyed = (!held.ours)
            .then_some("Not known to be HaniSculpt's own copy, so its file is left alone");
        let send = Message::Decal;
        let shown = decal.typed.as_deref().unwrap_or(&held.name);
        let mut name = text_input("name this picture", shown)
            .padding(theme::PAD_FIELD)
            .size(theme::LABEL_SIZE)
            .width(Length::Fill);
        if greyed.is_none() {
            name = name
                .on_input(move |typed| send(DecalMessage::NameTyped(typed)))
                .on_submit(send(DecalMessage::Renamed));
        }
        let remove = greyed.is_none().then(|| send(DecalMessage::Removed));
        Some(
            row![
                crate::ui::tip_unless(name, "The picture's name; Enter gives it", greyed),
                crate::ui::tip_if_greyed(
                    crate::ui::button_secondary("Remove", remove),
                    "Delete this picture",
                    greyed,
                ),
            ]
            .spacing(theme::S1)
            .align_y(iced::Alignment::Center)
            .into(),
        )
    }

    /// Whether a stamp now stamps the varnish in hand's finish, on the
    /// active Varnish layer: the varnish is in hand, its layer active, and
    /// the brush not erasing.
    pub(super) fn stamps_a_finish(&self) -> bool {
        self.painting.decal.as_stamp
            && self.painting.varnish
            && self.on_a_varnish_layer()
            && self.painting.mode != crate::app::PaintMode::Erase
    }

    /// Whether a drag of the paint brush is a decal's.
    pub(super) fn dabbing(&self) -> bool {
        self.stroke_touch() == PaintTouch::Decal
    }

    /// A press or a move of the Decal touch: where it goes, how big and
    /// how turned, drawn and not laid. See the module documentation.
    pub(super) fn decal_to(&mut self, pixel: Vec2, start: bool) {
        if start {
            self.painting.decal.gesture = None;
            let Some(at) = self.surface_under(pixel) else {
                return;
            };
            let (_, along) = self.ray_through(pixel);
            // The screen's own, square to the sight line. Not the way the
            // sight lines beside this one lean from it: orthographic, they
            // lean nowhere, and what is left is rounding (issue 786).
            let square = |axis: glam::Vec3| (axis - along * axis.dot(along)).normalize_or_zero();
            let (right, up) = (square(self.camera.right()), square(self.camera.up()));
            // A stamp is in the colour in hand, on a decal layer of its own;
            // with a varnish in hand on its Varnish layer, the varnish's
            // finish in the picture's shape on that layer: a gloss stencil
            // on a matte model. Until the review of issue 240 the stamp
            // took what a stroke on the active layer lays, which on a
            // Varnish layer is the finish's code, and laid it as a colour
            // on a new decal layer: a near-black stamp.
            let finish = self.stamps_a_finish();
            let add = hani_core::BrushDirection::Add;
            let paint = if !self.painting.decal.as_stamp {
                DabPaint::Own { opacity: self.painting.opacity }
            } else if finish {
                DabPaint::Stamp(self.pigment(add))
            } else {
                DabPaint::Stamp(self.painting.pigment(add))
            };
            let dab = Dab {
                at,
                along,
                right,
                up,
                size: self.brush.radius * 2.0,
                turn: 0.0,
                soft: self.painting.decal.soft,
                paint,
            };
            let (dabs, preview) = self.decal_and_twins(&dab);
            self.painting.decal.gesture =
                Some(Gesture { pressed: pixel, dab, dabs, finish, preview });
            self.refresh_overlay();
            return;
        }
        let Some(gesture) = self.painting.decal.gesture.clone() else {
            return;
        };
        let pulled = pixel - gesture.pressed;
        if pulled.length() < CLICK_PX {
            return;
        }
        // Pixels to the world at the point aimed at.
        let per_pixel = self.camera.world_per_pixel(gesture.dab.at, self.viewport_size.y);
        let dab = Dab {
            size: (pulled.length() * per_pixel * 2.0).max(self.doc.voxel_size()),
            turn: (-pulled.y).atan2(pulled.x),
            ..gesture.dab
        };
        let (dabs, preview) = self.decal_and_twins(&dab);
        self.painting.decal.gesture = Some(Gesture { dab, dabs, preview, ..gesture });
        self.refresh_overlay();
    }

    /// Lay the dab dragged out, when the button comes up: on a decal layer,
    /// in the stroke whose entry the layer joins. Called at the end of a
    /// stroke, before its entry is made.
    pub(super) fn set_the_decal_down(&mut self) {
        let Some(gesture) = self.painting.decal.gesture.as_ref() else {
            return;
        };
        let (dabs, finish) = (gesture.dabs.clone(), gesture.finish);
        #[cfg(test)]
        {
            self.painting.decal.last_size = gesture.dab.size;
        }
        let held = self.painting.decal.held().clone();
        if self.no_room_for_the_decals_layers(&held, finish) {
            if let Some(gesture) = self.painting.decal.gesture.as_mut() {
                gesture.preview.clear();
            }
            self.refresh_overlay();
            return;
        }
        let before = self.before_the_dab();
        // A finish goes on the Varnish layer it was taken on.
        let mut made = !finish && self.decal_layer();
        // In its slots, each on its layer, unless it is a stamp or has
        // none: see `app/decal_slots.rs`. The layers before the stroke, so
        // that it records them.
        let slotted = match (&held.slots, self.painting.decal.as_stamp) {
            (Some(slots), false) => {
                let (inks, more) = self.slot_layers(&held);
                made |= more;
                Some((slots.clone(), inks))
            }
            _ => None,
        };
        if made {
            self.painting.decal.made_layer = Some(before);
        }
        debug_assert!(
            !self.doc.active_volume().is_recording(),
            "a layer made for a dab after its stroke began would not be in its undo"
        );
        self.arm_recorder();
        let volume = self.doc.active_volume_mut();
        let _ = match slotted {
            Some((slots, inks)) => volume.dab_slots(&slots, &inks, &dabs),
            None => volume.dab(&held.picture, &dabs, None),
        };
        if let Some(gesture) = self.painting.decal.gesture.as_mut() {
            gesture.preview.clear();
        }
        self.remesh_dirty();
        self.refresh_overlay();
    }

    /// `dab` and its twins under the body's symmetry, and what is drawn of
    /// them all while it is dragged.
    fn decal_and_twins(&self, dab: &Dab) -> (Vec<Dab>, Vec<Drawn>) {
        let dabs = dab.twins(&self.framed_symmetry().twins(super::MIRROR_CENTRE));
        // The twins share the casts of one grid between them, as far as they
        // can still be made out: there can be 119 of them.
        let twins = (dabs.len() - 1).max(1) as f32;
        let coarser = ((PREVIEW_CELLS as f32 / twins.sqrt()) as usize).max(FEWEST_CELLS);
        let mut preview = self.decal_preview(dab, PREVIEW_CELLS);
        for twin in &dabs[1..] {
            preview.extend(self.decal_preview(twin, coarser));
        }
        (dabs, preview)
    }

    /// The picture on a grid of `cells` across laid along the view onto the
    /// surface, each cell in the colour the dab would lay there.
    fn decal_preview(&self, dab: &Dab, cells: usize) -> Vec<Drawn> {
        let held = self.painting.decal.held();
        let picture = &held.picture;
        // In the slots' colours as they are set, as the dab lays it.
        let slotted = match (&held.slots, dab.paint) {
            (Some(slots), DabPaint::Own { .. }) => Some((slots, held.inks_on(0))),
            _ => None,
        };
        let finish = self.stamps_a_finish();
        let volume = self.doc.active_volume();
        let voxel = volume.voxel_size();
        let along = dab.along.normalize_or_zero();
        // Each corner of the grid, cast along the view from in front of the
        // picture's plane onto the surface, and lifted a voxel toward the
        // eye so the surface does not hide it.
        let corner = |i: usize, j: usize| {
            let uv = Vec2::new(i as f32 / cells as f32, j as f32 / cells as f32);
            let mut at = dab.on_plane(picture, uv) - along * dab.size;
            let mut travelled = 0.0;
            for _ in 0..96 {
                let distance = volume.sample_world(at) * voxel;
                if distance < voxel * 0.1 {
                    return Some(at - along * voxel);
                }
                let step = distance.max(voxel * 0.25);
                at += along * step;
                travelled += step;
                if travelled > dab.size * 2.0 {
                    return None;
                }
            }
            None
        };
        // Across every core: a cast is a few dozen samples of the field,
        // and 2401 of them on one core were most of a move of a large decal
        // (17 ms at 41 mm across on four cores, the same on one).
        let corners: Vec<Option<glam::Vec3>> = {
            use rayon::prelude::*;
            (0..(cells + 1) * (cells + 1))
                .into_par_iter()
                .map(|at| corner(at % (cells + 1), at / (cells + 1)))
                .collect()
        };
        let at = |i: usize, j: usize| corners[j * (cells + 1) + i];
        let mut triangles = Vec::new();
        for j in 0..cells {
            for i in 0..cells {
                let (Some(a), Some(b), Some(c), Some(d)) =
                    (at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1))
                else {
                    continue;
                };
                let middle =
                    Vec2::new((i as f32 + 0.5) / cells as f32, (j as f32 + 0.5) / cells as f32);
                let (colour, amount) = match &slotted {
                    Some((slots, inks)) => dab.shows_slots(slots, inks, middle),
                    None => dab.shows(picture, middle),
                };
                // Of the voxel at the middle of the cell: the mask holds a
                // dab off, and a finish shows only where it takes over.
                let on = ((a + b + c + d) * 0.25 + along * voxel) / voxel;
                let on = on.round().as_ivec3();
                let free = hani_core::mask::free(volume.mask().at(on));
                let (colour, amount) = if finish {
                    let before = volume.paint().at(on);
                    (FINISH_SHOWN, dab.shows_finish(picture, middle, before, free))
                } else {
                    (colour, amount * free)
                };
                if amount < 0.02 {
                    continue;
                }
                let colour = [
                    f32::from(colour[0]) / 255.0,
                    f32::from(colour[1]) / 255.0,
                    f32::from(colour[2]) / 255.0,
                    amount.min(1.0) * 0.9,
                ];
                triangles.push(([a, b, c], colour));
                triangles.push(([a, c, d], colour));
            }
        }
        triangles
    }

    /// The dab being dragged, drawn over the model.
    pub(super) fn add_decal_preview(&self, batch: &mut hani_gpu::OverlayBatch) {
        let Some(gesture) = &self.painting.decal.gesture else {
            return;
        };
        for ([a, b, c], colour) in &gesture.preview {
            batch.push_triangle(*a, *b, *c, *colour);
        }
    }

    /// Make the active layer a decal layer, or a new one named for the
    /// picture over it, before a dab, and say whether one was made. A metal
    /// layer is not a decal's own, being where its metallic slots go (see
    /// `app/decal_slots.rs`). Its entry waits for the dab's.
    fn decal_layer(&mut self) -> bool {
        if !self.wants_a_decal_layer() {
            return false;
        }
        let name = self.painting.decal.held().name.clone();
        let volume = self.doc.active_volume_mut();
        super::decal_slots::add_decal_layer(volume, &name, super::layers::Metal::No).is_some()
    }

    /// Whether the active layer is not a decal's own, so that a dab makes
    /// one over it (`Hani::decal_layer`).
    fn wants_a_decal_layer(&self) -> bool {
        let layers = self.doc.active_volume().layers();
        let active = &layers.metas()[layers.active()];
        !super::decal_slots::is_a_decals(active, super::layers::Metal::No)
    }

    /// Whether the layers a dab may make, its own and its metal slots'
    /// (`app/decal_slots.rs`), would take the document past its ceiling,
    /// said on the status line if so (`app/ceiling.rs`). An empty layer
    /// adds to the charge only by making a stack of one plain layer into
    /// one that is put together, so one is asked for, and a metal layer
    /// already there leaves nothing to ask. The dab's own paint is held to
    /// the ceiling at the press, as a stroke's is.
    fn no_room_for_the_decals_layers(&mut self, held: &Held, finish: bool) -> bool {
        let metal = !self.painting.decal.as_stamp
            && held.slots.is_some()
            && held.paints.iter().any(|paint| paint.metal != super::layers::Metal::No);
        if !(metal || (!finish && self.wants_a_decal_layer())) {
            return false;
        }
        let new = hani_core::paint::layers::LayerMeta::plain(0, "");
        let change =
            hani_core::paint::growth::PaintChange::Added { metas: vec![new], laid: Vec::new() };
        self.no_room_to_paint("the decal's layer", &change)
    }

    /// The entry a stroke ends as: the stroke, and a decal layer it made
    /// first, as one. `None` when there is nothing to keep.
    pub(super) fn stroke_entry(
        &mut self,
        body: NodeId,
        edit: Option<hani_core::StrokeEdit>,
    ) -> Option<Entry> {
        self.painting.decal.gesture = None;
        let made = self.painting.decal.made_layer.take();
        let added = match made {
            Some(Before::Added(had, active)) => {
                let ids = self
                    .doc
                    .active_volume()
                    .layers()
                    .metas()
                    .into_iter()
                    .filter(|meta| !had.iter().any(|was| was.id == meta.id))
                    .map(|meta| meta.id)
                    .collect();
                Some(Change::LayersAdded { body, ids, active })
            }
            _ => None,
        };
        let changes: Vec<Change> =
            added.into_iter().chain(edit.map(|edit| Change::Bricks { body, edit })).collect();
        (!changes.is_empty()).then(|| Entry::new(changes))
    }

    /// The Decal touch's settings, under the touches.
    pub(super) fn decal_settings(&self) -> Element<'_, Message> {
        let decal = &self.painting.decal;
        let send = Message::Decal;
        let tile = |label: String, pick: DecalPick| {
            let (style, _) = theme::tool_toggle(decal.chosen == pick);
            button(text(label).size(theme::LABEL_SIZE).width(Length::Fill))
                .width(Length::Fill)
                .padding(theme::PAD_CHOICE)
                .style(style)
                .on_press(Message::Decal(DecalMessage::Chosen(pick)))
        };
        let mut picks: Vec<(String, DecalPick)> = BuiltInPicture::ALL
            .into_iter()
            .map(|which| (which.label().to_string(), DecalPick::BuiltIn(which)))
            .collect();
        picks.extend(
            decal.own.iter().enumerate().map(|(at, held)| (held.name.clone(), DecalPick::Own(at))),
        );
        let mut grid = column![].spacing(theme::S1);
        for line in picks.chunks(3) {
            grid = grid.push(
                line.iter().fold(row![].spacing(theme::S1), |assembled, (label, pick)| {
                    assembled.push(tile(label.clone(), *pick))
                }),
            );
        }
        let mut settings = column![
            grid,
            crate::ui::button_secondary("Picture\u{2026}", Some(send(DecalMessage::TakeIn))),
        ]
        .push(self.own_picture_controls())
        .push(crate::ui::segmented_tips(
            [
                (false, "Decal", "The picture in its slots' colours, or its own"),
                (true, "Stamp", "The picture's shape in the paint in hand"),
            ],
            decal.as_stamp,
            |on| Message::Decal(DecalMessage::AsStamp(on)),
        ))
        .spacing(theme::S2);
        // The slots, each a swatch: see `app/decal_slots.rs`.
        if let Some(swatches) = self.decal_swatches() {
            settings = settings.push(swatches);
        }
        settings
            .push(crate::ui::number(
                &self.drafts,
                "decal.soft",
                "Soft edge",
                decal.soft,
                SOFT_SPEC,
                |v| Message::Decal(DecalMessage::Soft(v)),
            ))
            .into()
    }
}

mod own_pictures;
#[cfg(test)]
mod own_pictures_tests;
#[cfg(test)]
mod taking_in_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::decal_slots::SlotPaint;
    use crate::app::layers::Metal;
    use crate::app::test_support::covered_voxels;
    use crate::app::{BrushMessage, LensMessage, PaintTouchMessage};
    use crate::message::{PointerButton, PointerEvent};
    use iced::Vector;

    const SIZE: Vector = Vector { x: 800.0, y: 600.0 };
    const CENTRE: Vector = Vector { x: 400.0, y: 300.0 };

    fn update(app: &mut Hani, message: Message) {
        drop(app.update(message));
    }

    fn app() -> Hani {
        let mut app = Hani::with_tablet(crate::tablet::Tablet::inert());
        update(&mut app, Message::Brush(BrushMessage::Kind(hani_core::BrushKind::Paint)));
        update(&mut app, Message::PaintTouch(PaintTouchMessage::Chosen(PaintTouch::Decal)));
        app
    }

    fn dab(app: &mut Hani, to: Vector) {
        update(
            app,
            Message::Pointer(PointerEvent::Pressed {
                button: PointerButton::Left,
                position: CENTRE,
                size: SIZE,
            }),
        );
        update(app, Message::Pointer(PointerEvent::Moved { position: to, size: SIZE }));
        update(app, Message::Pointer(PointerEvent::Released { button: PointerButton::Left }));
    }

    /// A dab makes a decal layer named for its picture, the dab dragged
    /// larger covers more, and the layer and the dab are one undo; a
    /// second dab goes on the same decal layer.
    #[test]
    fn a_dab_is_its_layer_and_one_undo() {
        let mut app = app();
        dab(&mut app, Vector { x: CENTRE.x + 20.0, y: CENTRE.y });
        let small = covered_voxels(&app);
        let names: Vec<String> =
            app.doc.active_volume().layers().metas().into_iter().map(|meta| meta.name).collect();
        assert_eq!(names, ["Paint", "Decal: Star"]);
        assert!(small > 0, "the dab laid nothing");
        update(&mut app, Message::Undo);
        assert!(app.doc.active_volume().layers().is_plain(), "the layer was not in the dab's undo");
        assert_eq!(covered_voxels(&app), 0);
        dab(&mut app, Vector { x: CENTRE.x + 60.0, y: CENTRE.y });
        assert!(
            covered_voxels(&app) > small * 3,
            "a dab dragged three times as far was not larger"
        );
        dab(&mut app, Vector { x: CENTRE.x + 2.0, y: CENTRE.y });
        assert_eq!(app.doc.active_volume().layers().len(), 2, "a second dab made another layer");
    }

    /// A picture in its own colours is laid, and drawn before it is, by the
    /// opacity, in slots and out of them (issue 448).
    #[test]
    fn a_decal_in_its_own_colours_is_as_opaque_as_is_set() {
        for slotted in [true, false] {
            let laid = |opacity: f32| {
                let mut app = app();
                if !slotted {
                    app.painting.decal.held_mut().expect("a picture").slots = None;
                }
                update(&mut app, Message::Painting(crate::app::PaintingMessage::Opacity(opacity)));
                let button = PointerButton::Left;
                let press = PointerEvent::Pressed { button, position: CENTRE, size: SIZE };
                update(&mut app, Message::Pointer(press));
                let to = CENTRE + Vector::new(40.0, 0.0);
                update(
                    &mut app,
                    Message::Pointer(PointerEvent::Moved { position: to, size: SIZE }),
                );
                update(&mut app, Message::Frame);
                let drawn = &app.painting.decal.gesture.as_ref().expect("a decal").preview;
                let drawn = drawn.iter().map(|(_, colour)| colour[3]).fold(0.0, f32::max);
                update(&mut app, Message::Pointer(PointerEvent::Released { button }));
                (
                    drawn,
                    crate::app::test_support::most_covered(&crate::app::test_support::painted(
                        &app,
                    )),
                )
            };
            let ((whole_drawn, whole), (half_drawn, half)) = (laid(1.0), laid(0.5));
            assert_eq!(whole, 255, "slotted {slotted}");
            assert!(half.abs_diff(128) <= 2, "slotted {slotted}: half laid {half}");
            assert!(
                (half_drawn * 2.0 - whole_drawn).abs() < 0.02,
                "slotted {slotted}: {half_drawn}"
            );
        }
    }

    /// Dragged out in either view, from any side and any way, the picture's
    /// right edge is under the pointer and its middle where it was pressed:
    /// it is as large and as turned as it was pulled, and not mirrored
    /// (issue 786).
    #[test]
    fn the_edge_of_a_decal_is_under_the_pointer_in_either_view() {
        let pressed = Vec2::new(CENTRE.x, CENTRE.y);
        for perspective in [true, false] {
            for (yaw, pitch) in [(0.0, 0.0), (0.6, 0.3), (1.9, -0.4), (-2.5, 1.2)] {
                for pull in [Vec2::new(60.0, 0.0), Vec2::new(-30.0, 45.0)] {
                    let mut app = app();
                    update(&mut app, Message::Lens(LensMessage::Perspective(perspective)));
                    app.camera.orbit_radians(Vec2::new(yaw, pitch));
                    let to = CENTRE + Vector::new(pull.x, pull.y);
                    let button = PointerButton::Left;
                    let press = PointerEvent::Pressed { button, position: CENTRE, size: SIZE };
                    update(&mut app, Message::Pointer(press));
                    update(
                        &mut app,
                        Message::Pointer(PointerEvent::Moved { position: to, size: SIZE }),
                    );
                    update(&mut app, Message::Frame);
                    let dab = app.painting.decal.gesture.as_ref().expect("a decal in hand").dab;
                    let picture = &app.painting.decal.held().picture;
                    let seen = |uv: Vec2| {
                        let size = Vec2::new(SIZE.x, SIZE.y);
                        app.camera.pixel_of(dab.on_plane(picture, uv), size).expect("in view")
                    };
                    let way = format!("perspective {perspective}, from {yaw} {pitch}, by {pull}");
                    let middle = seen(Vec2::splat(0.5));
                    assert!(middle.distance(pressed) < 1.0, "{way}: its middle is at {middle}");
                    // Its right edge, and its top a quarter turn on from it.
                    let edge = seen(Vec2::new(1.0, 0.5)) - pressed;
                    assert!(edge.distance(pull) < 1.0, "{way}: its right edge is {edge} away");
                    let top = seen(Vec2::new(0.5, 0.0)) - pressed;
                    let turned = Vec2::new(pull.y, -pull.x);
                    assert!(top.distance(turned) < 1.0, "{way}: its top is {top} away");
                }
            }
        }
    }

    /// Under a mirror a decal is drawn on both sides while it is dragged
    /// and laid on both when it is let go, the one the image of the other
    /// to a level, where the two meet at the plane as well, in its slots
    /// and as a stamp; and one undo takes both back (issue 448).
    #[test]
    fn a_decal_is_mirrored_as_it_is_drawn() {
        use hani_core::paint::field::BARE;
        // Looked at along the plane, 12 px aside of it the two sides
        // overlap; from 0.2 of a radian round they overlap unevenly.
        for (which, yaw, across) in [
            (BuiltInPicture::Star, 0.6, 90.0),
            (BuiltInPicture::Star, 0.0, 12.0),
            (BuiltInPicture::Hazard, 0.0, 12.0),
            (BuiltInPicture::Hazard, 0.2, 0.0),
        ] {
            let mut app = app();
            app.camera.yaw = yaw;
            let body = app.doc.active();
            let _ = app.doc.set_symmetry_settings(body, hani_core::Symmetry::X);
            update(&mut app, Message::Decal(DecalMessage::Chosen(DecalPick::BuiltIn(which))));
            let position = CENTRE + Vector::new(across, 0.0);
            let to = position + Vector::new(40.0, -15.0);
            let button = PointerButton::Left;
            let press = PointerEvent::Pressed { button, position, size: SIZE };
            update(&mut app, Message::Pointer(press));
            update(&mut app, Message::Pointer(PointerEvent::Moved { position: to, size: SIZE }));
            update(&mut app, Message::Frame);
            let drawn = &app.painting.decal.gesture.as_ref().expect("a decal in hand").preview;
            let left = drawn.iter().filter(|(corners, _)| corners[0].x < 0.0).count();
            assert_eq!(
                left * 2,
                drawn.len(),
                "{which:?}, {yaw}, {across}: not on both sides alike"
            );
            update(&mut app, Message::Pointer(PointerEvent::Released { button }));
            let way = format!("{which:?} pressed {across} px aside, yaw {yaw}");
            let painted = crate::app::test_support::painted_cells(&app);
            assert!(painted.iter().any(|(at, rgba)| at.x > 0 && rgba[3] > 0), "{way}: nothing");
            let paint = app.doc.active_volume().paint();
            for (at, rgba) in &painted {
                let image = paint.at(glam::IVec3::new(-at.x, at.y, at.z));
                let apart = rgba.iter().zip(image).map(|(a, b)| a.abs_diff(b)).max();
                assert!(apart <= Some(2), "{way}: {at} is {rgba:?} and its image {image:?}");
            }
            update(&mut app, Message::Undo);
            let paint = app.doc.active_volume().paint();
            assert!(painted.iter().all(|(at, _)| paint.at(*at) == BARE), "{way}: not one undo");
        }
    }

    /// The pictures that come with the application are drawn once a run, and
    /// a slot set in one application is set in no other, open already or
    /// opened after (issue 631).
    #[test]
    fn the_built_in_pictures_are_drawn_once_and_set_apart() {
        let (mut set, other) = (DecalState::default(), DecalState::default());
        for ((a, b), which) in
            set.built_ins().iter().zip(other.built_ins()).zip(BuiltInPicture::ALL)
        {
            assert!(Arc::ptr_eq(&a.picture, &b.picture), "{} was drawn twice", a.name);
            assert_eq!(*a.picture, which.picture(), "{}", a.name);
        }
        let own = other.held().paints.clone();
        let paint = SlotPaint { colour: [1, 2, 3], metal: Metal::Chrome };
        assert_ne!(own[0], paint);
        set.held_mut().expect("the star").paints[0] = paint;
        assert_eq!(set.held().paints[0], paint);
        assert_eq!(other.held().paints, own, "an application open already was set too");
        assert_eq!(DecalState::default().held().paints, own, "one opened after was set too");
    }

    /// A start reads none of the built-in pictures, and neither does drawing
    /// the window with another tool in hand: the first to ask for one does.
    #[test]
    fn a_start_reads_no_built_in_picture() {
        let app = crate::app::test_support::app();
        let _ = app.view();
        assert!(app.painting.decal.built_in.get().is_none(), "a start read them");
        assert_eq!(app.painting.decal.held().name, BuiltInPicture::Star.label());
        assert!(app.painting.decal.built_in.get().is_some());
    }

    /// A built-in stamp is chosen as a stamp, and any picture can be either.
    #[test]
    fn a_stamp_picture_is_chosen_as_a_stamp() {
        let mut app = app();
        update(
            &mut app,
            Message::Decal(DecalMessage::Chosen(DecalPick::BuiltIn(BuiltInPicture::Hazard))),
        );
        assert!(app.painting.decal.as_stamp);
        update(&mut app, Message::Decal(DecalMessage::AsStamp(false)));
        assert!(!app.painting.decal.as_stamp);
        let picture = Arc::new(Picture::from_fn(4, 4, |_, _| [1, 2, 3, 255]));
        update(
            &mut app,
            Message::Decal(DecalMessage::TakenIn(Some(Ok(TakenPicture {
                name: "Aquila".to_string(),
                picture,
                kept: Ok(()),
                ours: true,
            })))),
        );
        assert_eq!(app.painting.decal.chosen, DecalPick::Own(0));
        assert_eq!(app.painting.decal.held().name, "Aquila");
        update(&mut app, Message::Decal(DecalMessage::Soft(9.0)));
        assert_eq!(app.painting.decal.soft, 0.5);
        drop(app.decal_settings());
    }

    /// What one move of a decal being dragged to size costs, and its
    /// release, at sizes from a small one to one across most of the ball.
    /// A measurement, run by hand in release:
    /// `cargo test --release -p hani-app -- --ignored what_a_decal_costs --nocapture`.
    #[test]
    #[ignore = "a measurement, run by hand"]
    fn what_a_decal_costs() {
        // In its slots as the file gave them, with its white given a
        // metallic, which lays on a layer of its own, under one mirror, and
        // under the most twins there are.
        let most = hani_core::Symmetry::X
            .with_axis(hani_core::MirrorAxis::Y, true)
            .with_axis(hani_core::MirrorAxis::Z, true)
            .with_radial(15, hani_core::MirrorAxis::Y);
        for (way, metal, symmetry) in [
            ("own colours", false, hani_core::Symmetry::OFF),
            ("a metallic slot", true, hani_core::Symmetry::OFF),
            ("own colours, one mirror", false, hani_core::Symmetry::X),
            ("own colours, 120 places", false, most),
        ] {
            eprintln!("{way}:");
            for pulled in [20.0, 60.0, 120.0, 240.0] {
                let mut app = app();
                let body = app.doc.active();
                let _ = app.doc.set_symmetry_settings(body, symmetry);
                if metal {
                    app.painting.metal = super::super::layers::Metal::Flakes;
                    update(&mut app, Message::Decal(DecalMessage::SlotGiven(0)));
                }
                update(
                    &mut app,
                    Message::Pointer(PointerEvent::Pressed {
                        button: PointerButton::Left,
                        position: CENTRE,
                        size: SIZE,
                    }),
                );
                update(&mut app, Message::Frame);
                let moves = 8;
                let started = web_time::Instant::now();
                for step in 0..moves {
                    let at = Vector { x: CENTRE.x + pulled + step as f32, y: CENTRE.y };
                    update(
                        &mut app,
                        Message::Pointer(PointerEvent::Moved { position: at, size: SIZE }),
                    );
                    update(&mut app, Message::Frame);
                }
                let per_move = started.elapsed().as_secs_f32() * 1000.0 / moves as f32;
                let started = web_time::Instant::now();
                update(
                    &mut app,
                    Message::Pointer(PointerEvent::Released { button: PointerButton::Left }),
                );
                update(&mut app, Message::Frame);
                let release = started.elapsed().as_secs_f32() * 1000.0;
                let size = app.painting.decal.last_size;
                eprintln!(
                    "pulled {pulled} px, {size:.1} mm across: {per_move:.1} ms a move, {release:.1} ms the release, {} voxels",
                    covered_voxels(&app)
                );
            }
        }
    }
}
