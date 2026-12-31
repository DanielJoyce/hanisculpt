// SPDX-License-Identifier: AGPL-3.0-only

//! The brushes, where a user can reach them.
//!
//! A brush is its settings.
//! `hani_core::brush::compound` is the one brush all of them are, and
//! this is the panel it is set up from:
//!
//! * **The palette.** The brushes that come with the application and the
//!   ones the user kept, a button each. Upstream's six are six of them.
//!   See [`super::presets`].
//! * **What a brush does**, as an amount of each of the five things a
//!   brush can do: push, inflate, pinch, smooth, level. A crease is a push
//!   in and a pinch, and is a brush on the palette with nothing written
//!   for it.
//! * **The profile**: the cross-section of the stroke, as one of five
//!   shapes and how much of its middle is flat.
//! * **A lazy stroke.** The brush trails the pointer on a short lead, so a
//!   hand's tremor is not in the line. The single most useful thing for a
//!   panel line, a seam, or lettering.
//! * **Size from pressure.** A pen pressed harder is a bigger brush, for a
//!   stroke that swells and tapers.
//! * **The stamp.** One image pressed into the surface with one drag: press
//!   where it goes, drag to size it and to turn it. A rivet, a scale, a
//!   rune, or any picture, read as heights.
//!
//! # A brush goes by a classic brush
//!
//! The classic brushes are an enum with a digit key each, a remembered
//! strength each and a button each on the tool strip, and a great deal of
//! `app.rs` asks that enum its questions: which strength is in hand,
//! whether the invert key does anything. So the brush in hand is still a
//! classic one ([`hani_core::Brush`], with its size, its strength, its
//! falloff and its pattern), and what is kept here is only what it does
//! that the classic brush of its kind does not: amounts of its own, a
//! profile no falloff curve has. A brush with amounts of its own goes by
//! the classic brush they are nearest to, their [`Actions::family`].
//!
//! Choosing a classic brush, by its key or its button, puts all of that
//! away: it is that brush on the palette. Holding shift still smooths.
//!
//! # A classic brush still runs its own kernel
//!
//! The generic brush does what a classic brush does to the bit
//! (`one_action_is_the_classic_brush_of_that_name`), and costs up to a
//! fifth more doing it: from 16% less to 19% more a stamp, by brush and
//! size, measured with `hani_core`'s
//! `what_a_generic_stamp_costs_beside_a_classic_one` (`docs/PERFORMANCE.md`,
//! "The generic brush beside the classic one"). So a brush in hand that IS
//! a classic brush, with
//! one of the four falloff curves and no plateau, is stamped by the classic
//! kernel, called and not copied, as it was before there was a palette.
//! Anything else is the generic brush.

use crate::ui::Spec;
use std::sync::Arc;

use glam::{Vec2, Vec3};
use hani_core::brush::alpha::{Alpha, BuiltIn};
use hani_core::brush::compound::{Actions, Compound, Layer, MOST_PLATEAU, Profile, Shape, Side};
use hani_core::brush::stamp::{Placement, StampError, StampGesture};
use hani_core::{Brush, BrushDirection, Stamp};
use iced::widget::{button, column, container, row, text, text_input};
use iced::{Element, Length, Task};

use super::Hani;
use super::at_pointer::OpenMenu;
use super::brush_in_hand::Held;
use super::folds::Block;
use super::picture_in_hand::Bench;
use super::presets::{Arriving, Place, Preset, Presets, StampOf, brushes_of};
use super::status::Status;
use super::takes::Greyable;
use crate::app::{BrushMessage, KeysMessage, ModelsMessage};
use crate::message::Message;
use crate::theme;

#[cfg(test)]
thread_local! {
    /// How many brushes' tiles were built on this thread, drawn or not: a
    /// test of issue 341, whose fault was tiles built and thrown away.
    pub(super) static TILES_BUILT: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// How tall a stamp is, as a share of half its width. At 1 a dome is a
/// hemisphere.
pub(super) const HEIGHT_SPEC: Spec = Spec::share(0.02..=1.0);

/// How far behind the pointer a lazy stroke may trail, in pixels of the
/// viewport. Eighty is a long lead: at that the brush is being towed.
pub(super) const LAZY_SPEC: Spec = Spec::whole(0.0..=80.0).unit(" px").word(0.0, "off");

/// How far apart the stamps of a row may be, centre to centre, in stamp
/// widths. Half a width is stamps overlapping by half, which is a rope or
/// a row of scales; past four the row is not read as a row.
/// By tenths, a width being the brush's own and not a share of something.
pub(super) const ALONG_SPEC: Spec = Spec::share(0.5..=4.0).step(0.1, 1).unit(" wide");

/// How far apart a built-up stroke's dabs are, in the same widths, or
/// nothing for a line. By halves and not [`ALONG_SPEC`]'s tenths: the least
/// above nothing is half a width, and a key that stepped finer than that
/// would be held up to it again and never come to a line.
pub(super) const DABS_SPEC: Spec =
    Spec::whole(0.0..=ALONG_SPEC.most()).step(0.5, 1).unit(" wide").word(0.0, "a line");

/// How much a brush of actions pushes, inflates or pinches, one way or the
/// other, and how much it smooths or levels.
pub(super) const OUT_OR_IN_SPEC: Spec = Spec::share(-1.0..=1.0).signed().word(0.0, "none");
pub(super) const HOW_MUCH_SPEC: Spec = Spec::share(0.0..=1.0).word(0.0, "none");

/// Where the plane a brush levels to lies, in radii off the surface.
const PLANE_SPEC: Spec = OUT_OR_IN_SPEC.word(0.0, "surface");

/// How far apart a row's stamps are when the row is first asked for: with
/// a gap of half a stamp between them, which reads as a row of separate
/// things.
const DEFAULT_ALONG: f32 = 1.5;

/// How tall a brush's picture is drawn on its button, in pixels.
pub(super) const SWATCH_HEIGHT: usize = 24;

/// How wide the palette at the pointer is.
const POPUP_WIDTH: f32 = 450.0;

/// How many brushes there are to a row of the palette at the pointer.
/// Five, where the panel has room for three: at three, the brushes that
/// come with the application were taller than a small window.
const POPUP_ACROSS: usize = 5;

/// The most steps taken along the pointer's ray to find the surface as it
/// was before a stroke. See [`Hani::layer_aim`].
const AIM_STEPS: usize = 48;

/// How much of the brush's size pressure decides, 0 for none of it.
pub(super) const SIZE_SPEC: Spec = Spec::share(0.0..=1.0);

/// The least a brush shrinks to under the lightest touch, as a share of its
/// size. Not nothing: a stroke that begins with no brush at all begins with
/// a gap, and the first stamps of a pen stroke are always its lightest.
const SMALLEST_SHARE: f32 = 0.1;

/// How much of the middle of a stroke may be flat. See [`MOST_PLATEAU`].
pub(super) const PLATEAU_SPEC: Spec = Spec::share(0.0..=MOST_PLATEAU).word(0.0, "none");

/// `share` as a flat middle can be.
pub(super) fn plateau_within(share: f32) -> f32 {
    PLATEAU_SPEC.held(share)
}

/// What the application remembers for its brushes, past what upstream's
/// own brush holds.
#[derive(Debug)]
pub(super) struct StudioState {
    /// What the brush in hand does, where that is not what the classic
    /// brush it goes by does. Always as [`super::presets::held`] gives it,
    /// so that the same brush is the same value.
    pub custom: Option<Actions>,
    /// The stroke has the cross-section of a ball, in place of the classic
    /// brush's falloff curve.
    pub round: bool,
    /// How much of the middle of the stroke is flat.
    pub plateau: f32,
    /// The picture in hand is laid across the tip of the brush. The open
    /// workspace's own, as the picture is: see `app/picture_in_hand.rs`.
    pub tip_on: bool,
    /// Every stamp works on what the last one left, as a brush always
    /// has. Off, a stroke lays one layer.
    pub build_up: bool,
    /// What the stroke in progress has given each voxel, for a stroke
    /// that lays one layer.
    layer: Layer,
    /// How far apart the brush is set down along a stroke, in its own
    /// widths, or nothing for a line.
    pub dabs: f32,
    /// How far the brush trails the pointer, in pixels. Zero is off.
    pub lazy_px: f32,
    /// How much of the brush's size pressure decides.
    pub size_from_pressure: f32,
    /// Where the lazy brush is, in pixels of the viewport.
    anchor: Vec2,
    /// Whether a drag on the model presses the stamp in.
    pub stamp_on: bool,
    /// The stamp image, and what to call it: the picture in hand of the
    /// open workspace's brushes. Paint has its own and Sculpt its own. See
    /// `app/picture_in_hand.rs`.
    pub alpha: Arc<Alpha>,
    pub alpha_name: String,
    /// The built-in the image is, or `None` for one read from a file.
    pub built_in: Option<BuiltIn>,
    /// The user's own pictures, kept by name, and which of them is in hand.
    /// See `app/brush_pictures.rs`.
    pub own: Vec<super::MapName>,
    pub own_in_hand: Option<super::MapName>,
    /// The brush of the bench that is not open, whole, kept for when it
    /// is; `None` until Paint is first opened, when the paint brush is
    /// made from the shaping brush. See `app/brush_in_hand.rs`.
    pub(super) other: Option<Held>,
    /// The brush under the part in hand, whole, held while the part is
    /// over it. Meant only while a part is in hand. See
    /// `app/brush_in_hand.rs`.
    pub(super) under_part: Option<Held>,
    /// Which bench asked for the picture file a dialog is up for.
    pub(super) asked: Option<Bench>,
    /// How tall the stamp is, as a share of half its width.
    pub stamp_height: f32,
    /// The stamp being placed, and where the press that began it landed:
    /// the point on the surface and the surface's normal there.
    pub(super) gesture: StampGesture,
    press: Option<(Vec3, Vec3)>,
    /// Whether the stamp being dragged out is held at the largest it can
    /// be pressed at, the drag having gone on past it. See `stamp_to`.
    pub(super) held: bool,
    /// How far apart stamps are laid along a drag, in stamp widths, or
    /// nothing for one stamp sized by the drag.
    pub stamp_along: f32,
    /// A row of stamps in progress: where its next is owed, and the moves
    /// it has not caught up with. See `app/rows.rs`.
    pub(super) rows: super::rows::Rows,
    /// The brushes the user kept, and the name being typed for the next.
    /// See [`super::presets`].
    pub presets: Presets,
    pub preset_name: String,
    /// Whether the block that adds a brush is open at the top of the
    /// palette. It was two rows under the thirty-six brushes, where the
    /// maintainer looked for a button and did not find one.
    pub adding: bool,
}

impl Default for StudioState {
    fn default() -> Self {
        Self {
            custom: None,
            round: false,
            plateau: 0.0,
            tip_on: false,
            build_up: true,
            layer: Layer::new(),
            dabs: 0.0,
            lazy_px: 0.0,
            size_from_pressure: 0.0,
            anchor: Vec2::ZERO,
            stamp_on: false,
            alpha: Arc::new(Alpha::built_in(BuiltIn::Rivet)),
            alpha_name: BuiltIn::Rivet.label().to_string(),
            built_in: Some(BuiltIn::Rivet),
            own: Vec::new(),
            own_in_hand: None,
            other: None,
            under_part: None,
            asked: None,
            stamp_height: 0.35,
            gesture: StampGesture::new(),
            press: None,
            held: false,
            stamp_along: 0.0,
            rows: super::rows::Rows::default(),
            presets: Presets::default(),
            preset_name: String::new(),
            adding: false,
        }
    }
}

impl StudioState {
    /// Where the brush is when the pointer is at `pixel`.
    ///
    /// The brush is on a lead of `lazy_px`. While the pointer is within the
    /// lead's length of it, the brush stays where it is; past that it is
    /// pulled straight toward the pointer and stops a lead's length short.
    /// So a wobble smaller than the lead moves nothing, and a deliberate
    /// stroke is followed along a line smoother than the hand's.
    pub(super) fn follow(&mut self, pixel: Vec2, start: bool) -> Vec2 {
        if start {
            // A new stroke, and for one that lays a layer, a new layer:
            // one line of it, unless the brush is set down in dabs.
            self.layer.begin(self.dabs <= 0.0);
        }
        if start || self.lazy_px <= 0.0 {
            self.anchor = pixel;
            return pixel;
        }
        let lead = pixel - self.anchor;
        let length = lead.length();
        if length > self.lazy_px {
            self.anchor += lead * ((length - self.lazy_px) / length);
        }
        self.anchor
    }

    /// The brush with its radius set by how hard the pen is pressed.
    ///
    /// A mouse reports full pressure and gets the brush as it is.
    pub(super) fn sized(&self, brush: Brush, pressure: f32) -> Brush {
        let lightness = 1.0 - pressure.clamp(0.0, 1.0);
        let share = (1.0 - self.size_from_pressure * lightness).max(SMALLEST_SHARE);
        Brush { radius: brush.radius * share, ..brush }
    }

    /// Back to the classic brush: no amounts of its own, no stamp. The
    /// Round shape and the flat middle stay, which are the falloff the tool
    /// in hand was set to and its own (issue 446, `app/tool_own.rs`).
    pub(super) fn put_away(&mut self) {
        self.custom = None;
        self.tip_on = false;
        self.build_up = true;
        self.dabs = 0.0;
        self.stamp_on = false;
    }

    /// One of the classic brush's falloff curves was chosen, which is not
    /// the ball's cross-section.
    pub(super) fn falloff_chosen(&mut self) {
        self.round = false;
    }

    /// List `name` with the user's own pictures, if it is not listed.
    pub(super) fn list_own(&mut self, name: super::MapName) {
        if !self.own.contains(&name) {
            self.own.push(name);
            self.own.sort_by_key(|name| name.as_str().to_lowercase());
        }
    }

    /// Apply a change, and say what the status line should, if anything.
    fn set(&mut self, message: StudioMessage) -> Option<Status> {
        match message {
            StudioMessage::RoundChosen => self.round = true,
            StudioMessage::PlateauChanged(share) => self.plateau = plateau_within(share),
            StudioMessage::BuildUpToggled(on) => self.build_up = on,
            StudioMessage::DabsChanged(widths) => {
                // Not a number is not more than nothing, and is a line.
                self.dabs = if widths > 0.0 { ALONG_SPEC.held(widths) } else { 0.0 };
            }
            StudioMessage::TipToggled(on) => {
                self.tip_on = on;
                if on {
                    // The stamp is the picture pressed in whole, and is
                    // not a brush that has a tip.
                    self.stamp_on = false;
                }
            }
            StudioMessage::LazyChanged(pixels) => self.lazy_px = LAZY_SPEC.held(pixels),
            StudioMessage::SizeFromPressureChanged(share) => {
                self.size_from_pressure = SIZE_SPEC.held(share);
            }
            StudioMessage::StampToggled(on) => {
                self.stamp_on = on;
                if on {
                    self.custom = None;
                    self.tip_on = false;
                    return Some(Status::told(
                        "stamp: press where it goes, drag to size and turn it",
                    ));
                }
            }
            StudioMessage::StampChosen(kind) => {
                self.alpha = Arc::new(Alpha::built_in(kind));
                self.alpha_name = kind.label().to_string();
                self.built_in = Some(kind);
                self.own_in_hand = None;
            }
            // By any name it has, and in hand under the one it is listed
            // under: `app/library.rs`.
            StudioMessage::OwnPictureChosen(name) => match super::brush_pictures::found(name) {
                Ok((label, alpha)) => {
                    self.alpha = alpha;
                    self.alpha_name = label.as_str().to_string();
                    self.built_in = None;
                    self.own_in_hand = Some(label);
                }
                Err(why) => {
                    return Some(Status::refused(format!("that picture cannot be a stamp: {why}")));
                }
            },
            StudioMessage::StampHeightChanged(share) => {
                self.stamp_height = HEIGHT_SPEC.held(share);
            }
            StudioMessage::StampAlongChanged(widths) => {
                // Not a number is not more than nothing, and is off.
                self.stamp_along = if widths > 0.0 { ALONG_SPEC.held(widths) } else { 0.0 };
            }
            // The dialog is opened by `Hani::studio_changed`, which is the
            // one that can return a task.
            StudioMessage::StampImageRequested | StudioMessage::StampImageLoaded(None) => {}
            StudioMessage::StampImageLoaded(Some(Ok(loaded))) => {
                self.alpha = loaded.alpha;
                self.alpha_name = loaded.name;
                self.built_in = None;
                // Kept, and so listed with the user's own. See
                // `app/brush_pictures.rs`.
                self.own_in_hand = loaded.own;
                if let Some(name) = loaded.own {
                    self.list_own(name);
                }
                return Some(Status::told(format!("stamp image: {}", self.alpha_name)));
            }
            StudioMessage::StampImageLoaded(Some(Err(why))) => {
                return Some(Status::refused(format!("that picture cannot be a stamp: {why}")));
            }
            // Kept as typed. It is made a name the file can hold when the
            // preset is saved, so that a space can be typed at all.
            StudioMessage::PresetNamed(name) => {
                self.preset_name = name.chars().take(4 * super::presets::LONGEST_NAME).collect();
            }
            StudioMessage::AddToggled => self.adding = !self.adding,
            // These change the classic brush too, or want the pointer or
            // a file, none of which is this struct's:
            // `Hani::studio_changed` has them.
            StudioMessage::PaletteToggled
            | StudioMessage::BrushImportRequested
            | StudioMessage::BrushImported(_)
            | StudioMessage::BrushesReloaded
            | StudioMessage::ActionsChosen(_)
            | StudioMessage::PresetChosen(_)
            | StudioMessage::PresetSaved
            | StudioMessage::PresetRemoved(_) => {}
        }
        None
    }
}

/// Read a picture file as a stamp image, held while it is in hand and not
/// kept. See `app/brush_pictures.rs` for the pictures that are kept.
#[cfg(test)]
pub(super) fn read_stamp_image(path: &std::path::Path) -> Result<LoadedStamp, String> {
    let bytes = std::fs::read(path).map_err(|error| error.to_string())?;
    let file_name = path.file_name().map(|name| name.to_string_lossy()).unwrap_or_default();
    let alpha = super::brush_pictures::decode(&file_name, &bytes).map_err(|why| why.to_string())?;
    let name = path
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_else(|| "picture".to_string());
    Ok(LoadedStamp { name, alpha: Arc::new(alpha), own: None })
}

/// What a brush file is to the picker. A brush is a line of text: a file
/// of megabytes is not a brush, and reading one because it was picked by
/// mistake helps nobody, so it is refused by its size before it is read.
const BRUSH_FILE: crate::files::Readable = crate::files::Readable {
    what: "a brush file",
    filter: "Brush",
    extensions: &["brush", "conf"],
    most: |_| MOST_BRUSH_FILE,
};

/// The biggest file read as a brush, in bytes. A pack of every brush there
/// is room for is a few kilobytes.
const MOST_BRUSH_FILE: u64 = 256 * 1024;

/// A picked brush file's name and its text, or why it is not one, as every
/// refusal of a file is said.
fn brush_text(
    picked: Result<crate::files::Picked, crate::files::Refused>,
) -> Result<(String, String), String> {
    let crate::files::Picked { name, bytes } = picked.map_err(|refused| refused.to_string())?;
    match String::from_utf8(bytes) {
        Ok(text) => Ok((name, text)),
        Err(_) => {
            Err(crate::files::Refused::Undecoded { name, why: "it is not text".into() }.to_string())
        }
    }
}

/// What the picture chosen in a picker is for, which its tips say.
#[derive(Clone, Copy)]
enum PictureGoes {
    AcrossTheTip,
    /// Set down whole, by Stamp.
    Pressed,
}

/// A stamp image read from a file.
///
/// Behind an `Arc` because a message is cloned on its way through the
/// runtime and an image is up to a megabyte of heights.
#[derive(Debug, Clone, PartialEq)]
pub struct LoadedStamp {
    pub name: String,
    pub alpha: std::sync::Arc<hani_core::brush::alpha::Alpha>,
    /// The name it is kept under among the user's own pictures, or `None`
    /// for one only held while it is in hand. See `app/brush_pictures.rs`.
    pub own: Option<crate::app::MapName>,
}

/// One change to the studio brushes: one message with a payload and not
/// three entries in the message table. Settings of the application and
/// not of the document.
#[derive(Debug, Clone, PartialEq)]
pub enum StudioMessage {
    /// What the brush in hand does to the surface: an amount of each of
    /// the five things a brush can do. Amounts that are just a classic
    /// brush's are that classic brush.
    ActionsChosen(hani_core::brush::compound::Actions),
    /// Give the stroke the cross-section of a ball, which no falloff curve
    /// of the classic brush's is. Choosing one of those curves again
    /// (`BrushMessage::Falloff`) puts it away.
    RoundChosen,
    /// How much of the middle of the stroke is flat, as a share of its
    /// radius.
    PlateauChanged(f32),
    /// Bring the palette of brushes up at the pointer, or put it away if
    /// it is up. The `b` key.
    PaletteToggled,
    /// Ask for brush files to take in.
    BrushImportRequested,
    /// The files that were picked, each read: its name and its text, or
    /// why it could not be read. `None` when the dialog was dismissed.
    BrushImported(Option<Vec<Result<(String, String), String>>>),
    /// Read the brushes directory again: for brushes put there by hand
    /// while the application was running.
    BrushesReloaded,
    /// Lay the picture in hand across the tip of the brush, or take it
    /// off. The picture is the one the stamp presses: one of the six that
    /// come with the application, or any picture.
    TipToggled(bool),
    /// Whether the brush builds up, every stamp on the last, as a brush
    /// always has; or, `false`, a stroke lays one layer however long it
    /// dwells and however often it crosses itself.
    BuildUpToggled(bool),
    /// Set the brush down this many of its own widths apart along the
    /// stroke, for separate dabs. Nothing, or less, is a line.
    DabsChanged(f32),
    /// How far the brush trails the pointer, in pixels. Zero is off.
    LazyChanged(f32),
    /// How much of the brush's size pen pressure decides, 0..=1.
    SizeFromPressureChanged(f32),
    /// Take up the stamp, or put it away. With it up, a drag on the model
    /// presses the stamp image in: press where it goes, drag to size and
    /// turn it.
    StampToggled(bool),
    /// Use one of the stamp images that come with the application.
    StampChosen(hani_core::brush::alpha::BuiltIn),
    /// How tall the stamp is, as a share of its size.
    StampHeightChanged(f32),
    /// Lay the stamp again and again along the drag, this many of its own
    /// widths apart, each at the brush's size. Nothing, or less, is one
    /// stamp sized by the drag.
    StampAlongChanged(f32),
    /// Ask for a picture to use as the stamp image.
    StampImageRequested,
    /// The picture that was chosen, read and turned into heights: its name
    /// and the image, or why it could not be used. `None` when the dialog
    /// was dismissed.
    StampImageLoaded(Option<Result<LoadedStamp, String>>),
    /// Take up one of the user's own kept pictures. See
    /// `app/brush_pictures.rs`.
    OwnPictureChosen(crate::app::MapName),
    /// Take up a brush from the palette: every setting it holds, at once.
    /// The number is its place on the palette.
    PresetChosen(usize),
    /// Open or close the block at the top of the palette that adds a brush:
    /// a name for the one in hand, and brush files taken in.
    AddToggled,
    /// The name being typed for a brush about to be kept.
    PresetNamed(String),
    /// Keep the brush as it is set up now as a new one under the name typed,
    /// which no brush has: [`crate::message::KeepMessage::Save`] changes one
    /// in place.
    PresetSaved,
    /// Forget a brush the user kept. The number is its place on the
    /// palette. One that came with the application stays; one kept under
    /// the name of one that did is forgotten, and that one comes back.
    PresetRemoved(usize),
}

impl Hani {
    pub(super) fn studio_changed(&mut self, message: StudioMessage) -> Task<Message> {
        // What of it is a workspace's own: Stamp, which Paint has none of,
        // and whose a picture file is. See `app/picture_in_hand.rs`.
        if self.bench_takes(&message) {
            return Task::none();
        }
        if message == StudioMessage::StampImageRequested {
            // Read and kept among the user's own. See
            // `app/brush_pictures.rs`.
            return Task::perform(super::brush_pictures::pick(self.last_folder.clone()), |taken| {
                let loaded = taken.map(|taken| {
                    taken.map(|(name, alpha)| LoadedStamp {
                        name: name.as_str().to_string(),
                        alpha,
                        own: Some(name),
                    })
                });
                Message::Studio(StudioMessage::StampImageLoaded(loaded))
            });
        }
        // A brush's amounts changed, or the stamp taken up: whatever was
        // in hand to add is put away. See `app/adding.rs`. (A brush taken
        // up from the palette does the same, once it is known to be
        // there: `Hani::preset_changed`.)
        // The brush under the part comes back first, and the change is
        // made to it. See `app/brush_in_hand.rs`.
        if matches!(message, StudioMessage::ActionsChosen(_) | StudioMessage::StampToggled(true)) {
            self.add_changed(crate::app::AddMessage::Chosen(None));
        }
        match message {
            StudioMessage::ActionsChosen(actions) => {
                self.actions_changed(actions);
                return Task::none();
            }
            // Up at the pointer, or in the middle of the view when the
            // pointer has yet to be over it; down if it is up.
            StudioMessage::PaletteToggled => {
                // A pointer that is off the viewport is on the button that
                // asked, over in the panel.
                let size = self.viewport_size;
                let over_the_view = self
                    .cursor
                    .filter(|at| (0.0..=size.x).contains(&at.x) && (0.0..=size.y).contains(&at.y));
                self.menu = match self.menu {
                    Some(OpenMenu::Palette(_)) => None,
                    _ => Some(OpenMenu::Palette(over_the_view.unwrap_or(size / 2.0))),
                };
                return Task::none();
            }
            StudioMessage::BrushImportRequested => {
                let picked = crate::files::pick_several(
                    self.last_folder.clone(),
                    "Import brushes",
                    BRUSH_FILE,
                );
                return Task::perform(picked, |picked| {
                    let read = picked.map(|all| all.into_iter().map(brush_text).collect());
                    Message::Studio(StudioMessage::BrushImported(read))
                });
            }
            StudioMessage::BrushImported(read) => {
                self.brushes_imported(read);
                return Task::none();
            }
            StudioMessage::BrushesReloaded => {
                self.studio.presets = Presets::load(&self.places);
                self.forget_the_gone();
                // And the library, whose index may have been mended by
                // hand: `app/library.rs`.
                super::library::read_again();
                super::brush_pictures::forget_kept();
                self.studio.own = super::brush_pictures::kept();
                super::maps::forget_kept();
                self.inserts.maps = super::maps::kept();
                // The models made ready, which are made again from their
                // exemplars when next wanted. See `app/models.rs`.
                super::models::forget_made();
                self.pictures.forget_the_library();
                self.inserts.forget_the_shape();
                let read = &self.studio.presets;
                let done = format!("brushes read again: {} of your own", read.list.len());
                self.status = Status::joined([Status::told(done), read.unread_said()]);
                self.take_the_model_up_again();
                return Task::none();
            }
            _ => {}
        }
        if matches!(
            message,
            StudioMessage::PresetChosen(_)
                | StudioMessage::PresetSaved
                | StudioMessage::PresetRemoved(_)
        ) {
            self.preset_changed(message);
            return Task::none();
        }
        if let Some(status) = self.studio.set(message) {
            self.status = status;
        }
        Task::none()
    }

    /// Take in the brushes of the files that were picked: each is kept as
    /// if it had been kept here, in a file of its own. None is kept over a
    /// brush there is (issue 817): one that is the same in every setting is
    /// passed over, and one that differs comes in under a name counted on
    /// from its own. See `app/presets/new_name.rs`.
    fn brushes_imported(&mut self, read: Option<Vec<Result<(String, String), String>>>) {
        let Some(read) = read else {
            return;
        };
        let (mut came, mut refused): (Vec<String>, Vec<String>) = (Vec::new(), Vec::new());
        let (mut renamed, mut there) = (0, 0);
        let mut taken = self.studio.presets.taken(&self.places);
        for file in read {
            let (name, text) = match file {
                Ok(read) => read,
                Err(why) => {
                    refused.push(why);
                    continue;
                }
            };
            let brushes = match brushes_of(&text) {
                Ok(brushes) => brushes,
                Err(why) => {
                    refused.push(format!("{} {why}", crate::files::shown(&name)));
                    continue;
                }
            };
            if brushes.is_empty() {
                refused.push(format!("{} holds no brush", crate::files::shown(&name)));
            }
            for mut brush in brushes {
                let shown = self.studio.presets.palette();
                let on_the_palette = |name: &str| shown.iter().any(|(held, _)| held.name == name);
                let mut numbered = false;
                let new = match taken.arriving(&brush) {
                    Arriving::There(name) if on_the_palette(&name) => {
                        there += 1;
                        continue;
                    }
                    // On the disk alone, kept by a second copy of the
                    // application: on the palette it is new.
                    Arriving::There(name) => {
                        brush.name = name;
                        false
                    }
                    Arriving::New(name) => {
                        numbered = name != brush.name;
                        brush.name = name;
                        true
                    }
                };
                drop(shown);
                if !self.studio.presets.put(brush.clone()) {
                    refused.push(format!("no room for {}", crate::files::shown(&brush.name)));
                    continue;
                }
                if new && let Err(why) = Presets::write(&self.places, &brush) {
                    let name = crate::files::shown(&brush.name);
                    refused.push(crate::files::not_kept(name, why));
                }
                taken.add(&brush);
                renamed += usize::from(numbered);
                came.push(crate::files::shown(&brush.name));
            }
        }
        let mut said = match came.len() {
            0 => "no brush imported".to_string(),
            count => format!("imported {count}: {}", came.join(", ")),
        };
        if renamed > 0 {
            said += &format!("; {renamed} renamed");
        }
        if there > 0 {
            said += &format!("; {there} already here");
        }
        if let Some(why) = refused.first() {
            said += if came.is_empty() && there == 0 { ": " } else { "; but " };
            said += why;
        }
        let whole = refused.is_empty();
        self.status = if whole { Status::told(said) } else { Status::refused(said) };
    }

    /// The brush's own strength, which with the mask tool up is not the
    /// one in hand: that one is the mask's. For the tests, which ask it
    /// of every surface (`app/takes_tests.rs`).
    #[cfg(test)]
    pub(super) fn own_strength(&self) -> f32 {
        self.own(self.brush_owners().strength).strength
    }

    /// Change what the brush in hand does.
    ///
    /// The amounts decide which classic brush it goes by, and that may be
    /// another than it went by a moment ago: a Draw with its push taken
    /// out and some smoothing put in is a brush of Smooth's family. Then it
    /// is that family's tool, and its radius, falloff and strength are that
    /// family's own, put away and brought out as any change of tool's are
    /// (`app/tool_own.rs`): no tool's numbers are changed by it (issue 578).
    /// Until then the numbers in hand were carried to the new family, and
    /// written over the ones it was left at.
    fn actions_changed(&mut self, actions: Actions) {
        let (kind, custom) = super::presets::held(actions);
        if kind != self.brush.kind {
            self.retool(|app| app.brush.kind = kind);
        }
        self.studio.custom = custom;
        self.studio.stamp_on = false;
    }

    /// The brush as it is set up now, as a preset under `name`.
    pub(super) fn preset_now(&self, name: String) -> Preset {
        // One of the application's by name, one of the user's own by name,
        // or, for a picture not kept, whichever is in hand.
        let picture = match (self.studio.built_in, self.studio.own_in_hand) {
            (Some(kind), _) => StampOf::BuiltIn(kind),
            (None, Some(name)) => StampOf::Own(name),
            (None, None) => StampOf::InHand,
        };
        let stamp = self.studio.stamp_on.then_some((picture, self.studio.stamp_height));
        // The brush's own numbers, and not the mask's with the mask up; the
        // size a cable's or a row of stamps' where that is in hand.
        let owners = self.brush_owners();
        let brush = self.own(owners.falloff);
        Preset {
            name,
            kind: self.brush.kind,
            setup: self.setup_in_hand(),
            profile: self.profile_of(owners.falloff),
            size_mm: Some(self.own(owners.radius).radius),
            strength: Some(brush.strength),
            stamp,
            along: if self.studio.stamp_on { self.studio.stamp_along } else { 0.0 },
            tip: self.studio.tip_on.then_some(picture),
            add: self.inserts.setup(),
            // The insert brush in hand's models. See
            // `app/insert_brushes.rs`.
            models: self.inserts.models_in_hand(),
        }
        .settled()
    }

    /// Which brush on the palette `now` is, if it is one, for a brush in
    /// hand that was not taken up as any ([`Hani::lit`]).
    ///
    /// More than one may answer: Draw says nothing of its size, and a
    /// brush kept as Draw at two millimetres is Draw too. The one that
    /// says the most is the one that is lit, and the earlier of two that
    /// say as much.
    pub(super) fn same_as(palette: &[(&Preset, Place)], now: &Preset) -> Option<usize> {
        let says = |preset: &Preset| {
            usize::from(preset.size_mm.is_some()) + usize::from(preset.strength.is_some())
        };
        palette
            .iter()
            .enumerate()
            .filter(|(_, (preset, _))| preset.is(now))
            .max_by_key(|(index, (preset, _))| (says(preset), std::cmp::Reverse(*index)))
            .map(|(index, _)| index)
    }

    /// Take up a brush from the palette, keep one, or forget one.
    fn preset_changed(&mut self, message: StudioMessage) {
        match message {
            StudioMessage::PresetChosen(index) => {
                let Some(preset) =
                    self.studio.presets.palette().get(index).map(|(preset, _)| (*preset).clone())
                else {
                    return;
                };
                // Whatever was in hand to add is put away. Here and not
                // before the brush was found: asked for a brush that is
                // not there, the one in hand stays in hand, which a test
                // of exactly that caught.
                self.inserts.put_away();
                // The brush as `BrushMessage::Kind` sets it. Its radius,
                // falloff and strength are set last, when what it is in
                // hand as is settled.
                self.retool(|app| app.brush.kind = preset.kind);
                // The rest over a hand with nothing in it, so that no brush
                // is left with what the one before it had.
                self.studio.put_away();
                self.set_up_as(preset.setup);
                // The picture, for the stamp or for the tip: one of the
                // application's by name, or whichever is in hand.
                let picture = preset.stamp.map(|(picture, _)| picture).or(preset.tip);
                let mut missing = None;
                match picture {
                    Some(StampOf::BuiltIn(kind)) => {
                        self.studio.set(StudioMessage::StampChosen(kind));
                    }
                    // One of the user's own, if it is still there: a brush
                    // file from another machine may name one this one has
                    // not got, and then the picture in hand stays.
                    Some(StampOf::Own(name)) => {
                        missing = self.studio.set(StudioMessage::OwnPictureChosen(name));
                    }
                    Some(StampOf::InHand) | None => {}
                }
                if let Some((_, height)) = preset.stamp {
                    self.studio.set(StudioMessage::StampHeightChanged(height));
                    self.studio.set(StudioMessage::StampToggled(true));
                }
                self.studio.set(StudioMessage::TipToggled(preset.tip.is_some()));
                self.studio.set(StudioMessage::StampAlongChanged(preset.along));
                // A brush that adds is taken up last, over the plain brush
                // the rest of it is. See `app/adding.rs`.
                if let Some(setup) = preset.add {
                    // An insert brush's models, and the one last in hand
                    // in it. See `app/insert_brushes.rs`.
                    let setup = self.inserts.hold_group(&preset, setup);
                    self.take_up(setup);
                }
                self.preset_numbers(&preset);
                // What it is in hand as, for Save and Revert. See
                // `app/keeping.rs`.
                self.in_hand_as(&preset.name);
                self.numbers_taken_up();
                self.status = match missing {
                    Some(why) => Status::refused(format!("brush: {}, but {why}", preset.name)),
                    None => Status::told(format!("brush: {}", preset.name)),
                };
                self.kept_as.took_up();
                // Taken up in Transform, it is Sculpt's brush too, with
                // its part. See `app/brush_in_hand.rs`.
                self.part_follows_the_brush();
                // Choosing a brush is what the palette at the pointer was
                // up for.
                self.close_palette();
            }
            StudioMessage::PresetSaved => {
                // See `app/keeping.rs`.
                let typed = self.studio.preset_name.clone();
                if self.keep_as_new(&typed) {
                    self.studio.preset_name.clear();
                    // It is on the palette: the block that added it has done
                    // what it was opened for.
                    self.studio.adding = false;
                }
            }
            StudioMessage::PresetRemoved(index) => {
                let palette = self.studio.presets.palette();
                let Some((name, place)) =
                    palette.get(index).map(|(preset, place)| (preset.name.clone(), *place))
                else {
                    return;
                };
                if place == Place::Core {
                    self.status =
                        Status::refused(format!("{name} comes with the application, and stays"));
                    return;
                }
                self.studio.presets.remove(&name);
                self.forget_the_gone();
                let done = Presets::erase(&self.places, &name);
                self.status = match (place, done) {
                    (Place::Changed, Ok(())) => Status::told(format!("{name} is back as it came")),
                    (_, Ok(())) => Status::told(format!("brush forgotten: {name}")),
                    (_, Err(why)) => {
                        Status::refused(crate::files::not_kept(format!("{name} forgotten,"), why))
                    }
                };
            }
            _ => {}
        }
    }

    /// One pointer event of a stamp: the press fixes where it goes, and
    /// every move after that presses it again at the size and the turn the
    /// drag now says, from the surface as it was at the press.
    ///
    /// The size is how far the pointer has gone from the press, measured in
    /// the plane of the surface there and not on the screen, so a stamp on
    /// a face seen at a slant is not squashed. The top of the image points
    /// along the drag. The inverted direction engraves.
    pub(super) fn stamp_to(&mut self, pixel: Vec2, direction: BrushDirection, start: bool) {
        // A new gesture is held at nothing yet, a row's as well.
        if start {
            self.studio.held = false;
        }
        if self.studio.stamp_along > 0.0 {
            self.stamp_along(pixel, direction, start);
            return;
        }
        if start {
            self.studio.press = None;
            let Some(point) = self.surface_under(pixel) else {
                return;
            };
            let Some(normal) = self.doc.active_volume().gradient_world(point).try_normalize()
            else {
                return;
            };
            self.arm_recorder();
            self.studio.gesture.begin();
            self.studio.press = Some((point, normal));
            return;
        }
        let Some((centre, normal)) = self.studio.press else {
            return;
        };
        // One stamp is pressed again whole from the press and the pointer,
        // so of several moves handled together only the last is worth it.
        // See `add_to` in `app/adding.rs`, which says why at more length.
        if self.batching {
            return;
        }
        self.phases.count(|frame| frame.redone += 1);
        let (origin, ray) = self.ray_through(pixel);
        let facing = ray.dot(normal);
        if facing.abs() < 1.0e-3 {
            // The surface is edge on to the pointer: there is no telling
            // how far along it the drag has gone.
            return;
        }
        let drag = origin + ray * ((centre - origin).dot(normal) / facing) - centre;
        // **Held at the largest a stamp may be**, as the drag goes on past
        // it, and the status line says so. Past that the core refuses the
        // stamp whole and puts the field back, so the stamp was taken away
        // and nothing said why: the refusal's own words went to a status
        // line the stamp's prompt covers. The maintainer, issue 277: "if I
        // draw out the rivet too large ... it doesn't crash but disappears
        // instead."
        let largest = hani_core::brush::stamp::largest_radius(
            self.doc.voxel_size(),
            self.studio.stamp_height,
        );
        self.studio.held = drag.length() > largest;
        let radius = drag.length().min(largest);
        let placement = Placement {
            centre,
            normal,
            up: drag,
            // A radius of nothing, which is a pointer back on the press,
            // is refused by the gesture, and the refusal puts back whatever
            // a longer drag had pressed.
            radius,
            height: radius * self.studio.stamp_height * direction.outward_sign(),
        };
        let symmetry = self.framed_symmetry();
        let studio = &mut self.studio;
        let pressed = studio.gesture.apply(
            self.brush_scratch.settle(self.doc.active_volume_mut()),
            &studio.alpha,
            &placement,
            symmetry,
            super::MIRROR_CENTRE,
        );
        debug_assert_ne!(pressed, Err(StampError::TooBig), "a held stamp was refused");
        self.remesh_dirty();
    }

    /// Whether the stroke the brush in hand makes lays one layer: a brush
    /// on the field with build-up off, and not Smooth under shift.
    fn lays_a_layer(&self) -> bool {
        let brush = self.effective_brush();
        !self.studio.build_up
            && !self.stamping()
            && brush.kind == self.brush.kind
            && (self.studio.custom.is_some() || Actions::of(brush.kind).is_some())
    }

    /// The pen's lean, as far as the stroke in hand is steered by it: not
    /// at all for a brush that levels to a plane. See `app/pen_strokes.rs`.
    pub(super) fn stroke_lean(&self, lean: Vec3) -> Vec3 {
        if self.levels_to_a_plane() { Vec3::ZERO } else { lean }
    }

    /// Whether the brush a stroke would lay now levels to a plane, Flatten
    /// and its kin, and so takes no lean: what [`Hani::stroke_lean`] and
    /// the pen's tilt in [`Hani::takes`] both ask. Not asked by
    /// [`Hani::tool_in_hand`], which `Hani::effective_brush` asks in turn
    /// (issue 590).
    pub(super) fn levels_to_a_plane(&self) -> bool {
        let brush = self.effective_brush();
        let in_hand = brush.kind == self.brush.kind;
        let actions = self.studio.custom.filter(|_| in_hand).or_else(|| Actions::of(brush.kind));
        actions.is_some_and(|actions| actions.level != 0.0)
    }

    /// Where a stamp under `pixel` is aimed, given where the pointer's ray
    /// meets the surface as it is now.
    ///
    /// There, for a brush that builds up. A stroke that lays one layer
    /// works from the surface as it was before the stroke
    /// (`hani_core::brush::compound::layer`), and is aimed at that
    /// surface: on along the same ray to where it meets it, or back along
    /// it for a stroke that cuts. The field as it was says how far off its
    /// surface a point is, up to three voxels, and a step of that much
    /// along the ray never passes through the surface.
    ///
    /// A ray that has not met it within two of the brush's radii was not
    /// going to: the pointer is over the layer's own edge, past where the
    /// model used to be. That stamp is left where the ray landed, and the
    /// core puts it back along its normal.
    pub(super) fn layer_aim(&self, pixel: Vec2, landed: Vec3) -> Vec3 {
        if !self.lays_a_layer() {
            return landed;
        }
        self.before_under(pixel, landed, self.brush.radius * 2.0).unwrap_or(landed)
    }

    /// Where the pointer's ray meets the surface as it was before the open
    /// stroke, given where it lands on the surface as it is now: on along
    /// the ray, or back along it, by no more than `furthest`. Nothing when
    /// it does not meet it within that.
    pub(super) fn before_under(&self, pixel: Vec2, landed: Vec3, furthest: f32) -> Option<Vec3> {
        let volume = self.doc.active_volume();
        let voxel_size = volume.voxel_size();
        let (_, ray) = self.ray_through(pixel);
        let mut at = landed;
        // Each step reads beside the last, mostly in the brick the sampler
        // keeps (issue 54, `hani_core::Sampler`).
        let mut sampler = volume.sampler_before();
        // Steps of up to three voxels: enough of them for the furthest it
        // may go and for the last short ones of a ray that grazes.
        for _ in 0..AIM_STEPS {
            let off = sampler.sample(at);
            if off.abs() < 0.01 {
                return Some(at);
            }
            at += ray * (off * voxel_size);
            if at.distance(landed) >= furthest {
                break;
            }
        }
        None
    }

    /// Which way the surface faces at a stamp's centre: as it is now, or
    /// for a stroke that lays one layer, as it was before the stroke.
    pub(super) fn stamp_facing(&self, centre: Vec3) -> Vec3 {
        let volume = self.doc.active_volume();
        if self.lays_a_layer() {
            volume.gradient_world_before(centre)
        } else {
            volume.gradient_world(centre)
        }
    }

    /// How far apart the stamps of a stroke are laid: a quarter of the
    /// brush's radius, which reads as a line and is upstream's, or for a
    /// brush set down in dabs, that many of its widths. Shift is Smooth,
    /// which is a line whatever is in hand.
    pub(super) fn stroke_spacing(&self) -> f32 {
        let brush = self.effective_brush();
        if brush.kind == self.brush.kind && self.studio.dabs > 0.0 && !self.stamping() {
            brush.radius * 2.0 * self.studio.dabs
        } else {
            brush.spacing(self.doc.voxel_size())
        }
    }

    /// What the brush in hand is called, for the panel's heading: the
    /// kept brush it was taken up as, marked as changed while it differs,
    /// which is the brush *Save* writes over (issue 325). For one of
    /// another sort than that, a part taken up over a brush, the palette
    /// brush it is, or what it adds.
    pub(super) fn live_brush_name(&self) -> String {
        if let Some(taken) = self.taken_up() {
            let name = taken.preset.name.to_uppercase();
            return if taken.changed { format!("{name}, CHANGED") } else { name };
        }
        if let Some(index) = self.lit() {
            return self.studio.presets.palette()[index].0.name.to_uppercase();
        }
        // Something to add that is none of the palette's: a copy of a
        // body, or a shape with settings of its own.
        self.adding_name().unwrap_or_else(|| self.brush.kind.label().to_uppercase())
    }

    /// Lay one stamp of the field brush, and its mirrors.
    ///
    /// `brush` is the brush the stroke resolved, which is Smooth while
    /// shift is held and the brush in hand otherwise. The brush in hand
    /// does what its own amounts say, and Smooth under shift what Smooth
    /// does, each with its own cross-section ([`Hani::profile_for`]).
    ///
    /// A classic brush with a classic curve and no picture across its tip
    /// is upstream's stamp, called and not copied. See the module
    /// documentation.
    pub(super) fn stamp_field(&mut self, brush: Brush, stamp: &Stamp) {
        let widest = brush.radius;
        let brush = self.studio.sized(brush, stamp.pressure);
        // Shift is Smooth, and not the brush in hand with its amounts and
        // the picture across its tip.
        let in_hand = brush.kind == self.brush.kind;
        let custom = self.studio.custom.filter(|_| in_hand);
        let tip = (in_hand && self.studio.tip_on).then(|| Arc::clone(&self.studio.alpha));
        let profile = self.profile_for(brush);
        let one_layer = in_hand && !self.studio.build_up;
        let classic = custom.is_none()
            && tip.is_none()
            && !one_layer
            && profile == Profile::of(brush.falloff);
        let actions = custom.or_else(|| Actions::of(brush.kind)).filter(|_| !classic);
        let symmetry = self.framed_symmetry();
        let volume = self.doc.active_volume_mut();
        match actions {
            Some(actions) => {
                let compound = Compound {
                    actions,
                    radius: brush.radius,
                    strength: brush.strength,
                    profile,
                    pattern: brush.pattern,
                };
                if one_layer {
                    self.studio.layer.up_to(widest);
                    compound.lay_symmetric(
                        volume,
                        stamp,
                        tip.as_deref(),
                        symmetry,
                        super::MIRROR_CENTRE,
                        &mut self.studio.layer,
                        &mut self.brush_scratch,
                    );
                } else {
                    compound.apply_symmetric(
                        volume,
                        stamp,
                        tip.as_deref(),
                        symmetry,
                        super::MIRROR_CENTRE,
                        &mut self.brush_scratch,
                    );
                }
            }
            None => brush.apply_symmetric(
                volume,
                stamp,
                symmetry,
                super::MIRROR_CENTRE,
                &mut self.brush_scratch,
            ),
        }
    }

    /// The cross-section of the stroke: the four falloff curves and
    /// the ball's, the live one lit, and how much of the middle is flat.
    ///
    /// For every tool whose edge is a whole profile
    /// (`Owner::takes_a_profile`). The four are still the classic brush's
    /// setting, changed by its own message.
    pub(super) fn profile_row(&self, greyed: bool) -> Element<'_, Message> {
        let greyed = self.greyed_why(greyed, Greyable::Falloff);
        let live = self.profile_in_hand().shape;
        let plateau = crate::ui::number(
            &self.drafts,
            "studio.plateau",
            "Flat middle",
            self.studio.plateau,
            PLATEAU_SPEC,
            |share| Message::Studio(StudioMessage::PlateauChanged(share)),
        )
        .on_release(Message::Brush(BrushMessage::NumberReleased));
        let plateau = plateau.greyed(greyed);
        column![
            crate::ui::sub_label("Profile"),
            crate::ui::segmented_unless(
                Shape::ALL.map(|shape| (shape, shape.label(), super::tips::profile(shape))),
                live,
                |shape| {
                    match shape.curve() {
                        Some(curve) => Message::Brush(BrushMessage::Falloff(curve)),
                        None => Message::Studio(StudioMessage::RoundChosen),
                    }
                },
                greyed,
            ),
            plateau,
        ]
        .spacing(theme::S2)
        .into()
    }

    /// What the brush in hand is made of, as a number for each amount.
    ///
    /// Each signed amount is named by what its plus side does, and the
    /// field shows the sign: a push of +0.30 pushes out, of -0.30 in.
    /// Greyed, label and value alone, where the tool in hand reads no
    /// make-up (`Hani::takes`).
    pub(super) fn amounts_panel(&self, actions: Actions, greyed: bool) -> Element<'_, Message> {
        let greyed = self.greyed_why(greyed, Greyable::Effect);
        let amount = |key: &'static str,
                      label: &'static str,
                      spec: Spec,
                      value: f32,
                      with: fn(Actions, f32) -> Actions| {
            crate::ui::number(&self.drafts, key, label, value, spec, move |amount| {
                Message::Studio(StudioMessage::ActionsChosen(with(actions, amount)))
            })
            .greyed(greyed)
        };
        // A stamp moves the surface a voxel at most, so the push and the
        // inflation share one: the one being moved takes what it is given
        // and the other gives way. `Actions::legal` would bring both down
        // in proportion, and a slider that stops short of the pointer
        // reads as a slider that is stuck.
        let mut amounts = column![
            amount("amount.push", "Push out", OUT_OR_IN_SPEC, actions.push, |actions, push| {
                Actions {
                    push,
                    inflate: actions.inflate.clamp(push.abs() - 1.0, 1.0 - push.abs()),
                    ..actions
                }
            }),
            amount(
                "amount.inflate",
                "Inflate",
                OUT_OR_IN_SPEC,
                actions.inflate,
                |actions, inflate| {
                    Actions {
                        inflate,
                        push: actions.push.clamp(inflate.abs() - 1.0, 1.0 - inflate.abs()),
                        ..actions
                    }
                },
            ),
            amount("amount.gather", "Pinch", OUT_OR_IN_SPEC, actions.gather, |actions, gather| {
                Actions { gather, ..actions }
            },),
            // Upstream's pinch, by what it does to what is under the
            // brush and not by its name: see `Actions::pinch`. Plus is
            // steeper sided, minus worn down.
            amount(
                "amount.pinch",
                "Pinch steeper",
                OUT_OR_IN_SPEC,
                actions.pinch,
                |actions, pinch| { Actions { pinch, ..actions } },
            ),
            amount("amount.smooth", "Smooth", HOW_MUCH_SPEC, actions.smooth, |actions, smooth| {
                Actions { smooth, ..actions }
            },),
            amount("amount.level", "Level", HOW_MUCH_SPEC, actions.level, |actions, level| {
                Actions { level, ..actions }
            }),
        ]
        .spacing(theme::S2);
        // The plane is a setting of a brush that levels, and of no other.
        if actions.level > 0.0 {
            amounts = amounts
                .push(
                    amount("amount.plane", "Plane", PLANE_SPEC, actions.plane, |actions, plane| {
                        Actions { plane, ..actions }
                    })
                    .tip("Above the surface, or below it, in radii of the brush"),
                )
                .push(crate::ui::segmented_unless(
                    Side::ALL.map(|side| (side, side.label(), super::tips::side(side))),
                    actions.side,
                    move |side| {
                        Message::Studio(StudioMessage::ActionsChosen(Actions { side, ..actions }))
                    },
                    greyed,
                ));
        }
        amounts.into()
    }

    /// The row that puts a right clicked tile on a key: its name, the
    /// eight keys, the one it is on lit, and a way out.
    fn key_row(&self) -> Option<Element<'_, Message>> {
        let place = self.key_menu?;
        let palette = self.studio.presets.palette();
        let name = palette.get(place)?.0.name.clone();
        let on = self.key_of_place(place);
        let (clears, resets) = (self.key_to_clear().is_some(), self.keys_set());
        let keys = (0..super::keys::KEYS).fold(row![].spacing(2), |assembled, key| {
            assembled.push(crate::ui::tip(
                crate::ui::toggle(
                    (key + 1).to_string(),
                    on == Some(key),
                    Message::Keys(KeysMessage::Put(key)),
                )
                .width(Length::Fill),
                format!("Pick it with the {} key", key + 1),
            ))
        });
        Some(
            column![
                row![
                    text(format!("Put {name} on a key"))
                        .size(theme::LABEL_SIZE)
                        .color(theme::TEXT_DIM)
                        .width(Length::Fill),
                    crate::ui::icon_button(
                        crate::icon::IconName::Close,
                        "Leave the keys as they are",
                    )
                    .drawing(crate::ui::Drawing::Inline)
                    .fitted(theme::PAD_CHOICE)
                    .quiet()
                    .on_press(Message::Keys(KeysMessage::MenuClosed)),
                ]
                .align_y(iced::Alignment::Center),
                keys,
                row![
                    crate::ui::tip_if_greyed(
                        crate::ui::button_secondary(
                            "Clear",
                            clears.then_some(Message::Keys(KeysMessage::Cleared))
                        ),
                        "Clear",
                        (!clears).then_some("It is on no key you gave it"),
                    ),
                    crate::ui::tip_if_greyed(
                        crate::ui::button_secondary(
                            "Reset all",
                            resets.then_some(Message::Keys(KeysMessage::Reset)),
                        ),
                        "Reset all",
                        (!resets).then_some("Every key is the palette's own"),
                    ),
                ]
                .spacing(theme::S1),
            ]
            .spacing(theme::S1)
            .into(),
        )
    }

    /// The brush *Forget this brush* under the grid means: the one in hand,
    /// if it is the user's and the open workspace's grid shows it. In
    /// Transform a sculpting brush is on no tile (issue 329).
    pub(super) fn forgettable(&self) -> Option<usize> {
        let palette = self.studio.presets.palette();
        self.lit().filter(|index| {
            palette[*index].1 != Place::Core
                && self.offered().iter().any(|group| group.places.contains(index))
        })
    }

    /// The palette on the dock's Library: adding a brush, then each group
    /// of brushes in a block that folds, then forgetting the one lit.
    pub(super) fn palette_blocks(&self) -> Vec<Block<'_>> {
        let changed = |message: StudioMessage| Message::Studio(message);
        let palette = self.studio.presets.palette();
        let forgettable = self.forgettable();
        let keeps = self.keeps_here();
        // **Adding a brush is at the top, behind a button that says so.**
        // A brush is added in one of two ways: the one in hand, as it is set
        // up now, kept under a name; or brush files taken in from elsewhere.
        // Both were two rows under the whole palette, and were not found.
        //
        // **Controls and no prose.** The first version of this block said
        // above each row what the row was for, and under them where the
        // brushes are kept on the disk. The maintainer had all of it out the
        // day it went in: "Keep ui clean. If we need this info then let's
        // add a help/doc ticket." Which is issue 69 of the fork.
        let add = column![
            row![
                text_input("name this brush", &self.studio.preset_name)
                    .on_input(move |name| changed(StudioMessage::PresetNamed(name)))
                    .on_submit(changed(StudioMessage::PresetSaved))
                    .padding(theme::PAD_FIELD)
                    .size(theme::LABEL_SIZE)
                    .width(Length::Fill),
                button(text("Keep").size(theme::LABEL_SIZE))
                    .style(theme::tool_button)
                    .on_press_maybe(keeps.then(|| changed(StudioMessage::PresetSaved))),
            ]
            .spacing(theme::S1),
            // An insert brush of this name, with no models yet, to add
            // models to. See `app/insert_brushes.rs`.
            crate::ui::tip(
                button(
                    text("New insert brush").size(theme::LABEL_SIZE).width(Length::Fill).center()
                )
                .width(Length::Fill)
                .style(theme::tool_button)
                .on_press(Message::Models(ModelsMessage::NewBrush)),
                "Under this name, to add models to"
            ),
            // A brush is a file, and files come from elsewhere: take some
            // in, or read the directory again after putting some there by
            // hand.
            row![
                button(text("Import\u{2026}").size(theme::LABEL_SIZE).width(Length::Fill).center())
                    .width(Length::Fill)
                    .style(theme::tool_button)
                    .on_press(changed(StudioMessage::BrushImportRequested)),
                crate::ui::tip(
                    button(text("Read again").size(theme::LABEL_SIZE).width(Length::Fill).center())
                        .width(Length::Fill)
                        .style(theme::tool_button)
                        .on_press(changed(StudioMessage::BrushesReloaded)),
                    "After adding brush files by hand"
                ),
            ]
            .spacing(theme::S1),
        ]
        .spacing(theme::S1);
        // Adding a brush, over the palette. The palette at the pointer had
        // a button beside it; the maintainer had it out on 2026-11-25 as a
        // second way to the `b` key, which the shortcuts card names.
        let heading = crate::ui::tip(
            button(
                text(if self.studio.adding { "Done adding" } else { "+ Add a brush" })
                    .size(theme::LABEL_SIZE)
                    .width(Length::Fill)
                    .center(),
            )
            .width(Length::Fill)
            .padding(theme::PAD_CHOICE)
            .style(if self.studio.adding { theme::tool_button_active } else { theme::tool_button })
            .on_press_maybe(
                (keeps || self.studio.adding).then(|| changed(StudioMessage::AddToggled)),
            ),
            "Keep the brush in hand as a brush of your own",
        );
        let mut panel = column![heading].spacing(theme::S1);
        if let Some(row) = self.key_row() {
            panel = panel.push(row);
        }
        if self.studio.adding {
            panel = panel.push(add);
        }
        // Each group of brushes a block whose heading folds (issue 270).
        let mut blocks = vec![Block::Control(panel.into())];
        for group in self.offered() {
            let rows = || self.brush_rows(&group.places, if group.own { 2 } else { 3 });
            blocks.push(self.section(group.panel, rows).into());
        }
        // Under the palette, what is done to the brush that is lit.
        // Pressable only with a brush of the user's lit: that is the one it
        // means. With one that stands in for a brush that came with the
        // application, forgetting it puts that one back.
        if let Some(index) = forgettable {
            blocks.push(Block::Control(crate::ui::tip(
                button(
                    text(match palette[index].1 {
                        Place::Changed => "Restore the one that came with it",
                        _ => "Forget this brush",
                    })
                    .size(theme::LABEL_SIZE)
                    .width(Length::Fill)
                    .center(),
                )
                .width(Length::Fill)
                .style(theme::tool_button)
                .on_press(changed(StudioMessage::PresetRemoved(index))),
                "Take your brush off the palette, or put back the one it changed",
            )));
        }
        blocks
    }

    /// The brushes there are at the pointer, which do not fold: a heading
    /// for each group as a line of text over its rows.
    fn brush_grid(&self, across: usize, own_across: usize) -> Element<'_, Message> {
        let heading =
            |words: &'static str| text(words).size(theme::LABEL_SIZE).color(theme::TEXT_DIM);
        let mut grid = column![].spacing(theme::S1);
        for group in self.offered() {
            let rows = self.brush_rows(&group.places, if group.own { own_across } else { across });
            grid = grid.push(heading(group.heading)).push(rows);
        }
        grid.into()
    }

    /// A brush's picture, at the pixels its tile has on the screen.
    pub(super) fn tile_picture(&self, preset: &Preset) -> super::swatch::Shown {
        #[cfg(test)]
        TILES_BUILT.with(|built| built.set(built.get() + 1));
        self.tile_picture_of(preset, &self.asking())
    }

    /// [`Hani::tile_picture`], of a brush whose model may be in `asking`.
    pub(super) fn tile_picture_of(
        &self,
        preset: &Preset,
        asking: &super::models::Asking,
    ) -> super::swatch::Shown {
        self.pictures.tiles.shown(preset, asking, self.picture_pixels(SWATCH_HEIGHT))
    }

    /// The brushes at these places of the palette, a button each, the one in
    /// hand lit, `across` to a row: one group of the open workspace's
    /// (`app/offered.rs`). Asked for inside the fold that holds it, so that a
    /// shut one builds none (issue 341).
    ///
    /// A button to forget beside each was tried first, and seen on a
    /// screen it left the names 74 pixels to wrap in.
    fn brush_rows(&self, places: &[usize], across: usize) -> Element<'_, Message> {
        let palette = self.studio.presets.palette();
        let lit = self.lit();
        let brush = |index: usize| {
            let (preset, place) = palette[index];
            // One kept under the name of one that came with the
            // application is marked, so that it is not taken for it.
            let name = match place {
                Place::Changed => format!("{} *", preset.name),
                Place::Core | Place::Own => preset.name.clone(),
            };
            // A picture of a stroke of it, made by the brush itself, over
            // its name. See `app/swatch.rs`.
            let shown = self.tile_picture(preset);
            let picture = iced::widget::image(shown.handle)
                .width(Length::Fill)
                .height(Length::Fixed(SWATCH_HEIGHT as f32))
                .content_fit(iced::ContentFit::Contain);
            let model = preset.add.and_then(|setup| super::Model::of_kind(setup.what));
            // A model is asked for by a picture that is without it, and not
            // by one that has it, though the model has been let go since.
            let picture = match model {
                Some(model) if shown.waits => self.asks_for_its_model(model, picture.into()),
                _ => picture.into(),
            };
            let face =
                column![picture, text(name).size(theme::LABEL_SIZE).width(Length::Fill).center(),]
                    .spacing(2.0);
            // The first eight carry the key that picks them, in a corner of
            // the picture. See `viewport::shortcut`.
            // The key that picks it in the open mode, set by the user or
            // the palette's own place. See `app/keys.rs`.
            let keyed = self.key_of_place(index);
            let face: Element<'_, Message> = if let Some(place) = keyed {
                iced::widget::stack![
                    face,
                    container(
                        text((place + 1).to_string())
                            .size(theme::CAPTION_SIZE)
                            .color(theme::ON_ACCENT),
                    )
                    .padding(iced::Padding { top: 0.0, bottom: 0.0, left: 3.0, right: 3.0 })
                    .style(theme::key_badge),
                ]
                .into()
            } else {
                face.into()
            };
            button(face)
                .width(Length::Fill)
                .padding(iced::Padding { top: 3.0, bottom: 3.0, left: 2.0, right: 2.0 })
                .style(if lit == Some(index) {
                    theme::tool_button_active
                } else {
                    theme::tool_button
                })
                .on_press(Message::Studio(StudioMessage::PresetChosen(index)))
        };
        // A right click on a tile offers the keys to put it on.
        let brush = |index: usize| {
            iced::widget::mouse_area(brush(index))
                .on_right_press(Message::Keys(KeysMessage::MenuOpened(index)))
        };
        let rows = places.chunks(across).fold(column![].spacing(theme::S1), |rows, held| {
            let mut assembled = row![].spacing(theme::S1);
            for index in held {
                assembled = assembled.push(brush(*index));
            }
            // A short last row keeps its buttons the width of the rest.
            for _ in held.len()..across {
                assembled = assembled.push(iced::widget::Space::new().width(Length::Fill));
            }
            rows.push(assembled)
        });
        rows.into()
    }

    /// The palette at the pointer: every brush, a short move from where
    /// the hand already is. ZBrush's `b`. Choosing one puts it away, and
    /// so does a press anywhere else, Escape, or `b` again.
    pub(super) fn palette_popup(&self) -> Option<Element<'_, Message>> {
        let Some(OpenMenu::Palette(at)) = self.menu else { return None };
        // The open mode's palette: brushes, parts, the paint's touches.
        // Print has none. See `app/workspace.rs`.
        let (title, body): (&str, Element<'_, Message>) =
            match self.desk.now {
                // With an insert brush in hand, its models over the brushes,
                // to choose the one in hand. See `app/insert_brushes.rs`.
                crate::app::Workspace::Sculpt => (
                    "BRUSHES",
                    column![self.popup_models(), self.brush_grid(POPUP_ACROSS, POPUP_ACROSS)]
                        .spacing(theme::S2)
                        .into(),
                ),
                crate::app::Workspace::Transform => (
                    "PARTS",
                    column![self.popup_models(), self.brush_grid(POPUP_ACROSS, POPUP_ACROSS)]
                        .spacing(theme::S2)
                        .into(),
                ),
                // The rack in hand over the touches, painting in colour. See
                // `app/rack.rs`.
                crate::app::Workspace::Paint => (
                    "PAINTS",
                    column![self.rack_swatches(POPUP_ACROSS + 2), self.touch_picker(false),]
                        .push(self.takes().radius.sizes.menu.drawn().map(|greyed| {
                            self.paint_sizes(self.greyed_why(greyed, Greyable::Radius))
                        }))
                        .spacing(theme::S2)
                        .into(),
                ),
                crate::app::Workspace::Print => return None,
            };
        let card = column![text(title).size(theme::HEADING_SIZE).color(theme::TEXT_MUTE), body]
            .spacing(theme::S2);
        // By the size it comes out at. See `app/at_pointer.rs`.
        Some(super::at_pointer::card(
            container(card)
                .padding(theme::S3)
                .width(Length::Fixed(POPUP_WIDTH))
                .style(theme::menu_card),
            iced::Point::new(at.x, at.y),
            super::at_pointer::centred,
            &self.press_kept,
        ))
    }

    /// Which picture is in hand, for the stamp to press or to lay across
    /// a brush's tip: the six that come with the application and the
    /// user's own, three to a row, and a button that adds a picture.
    /// Greyed, each shows which is in hand, takes no press and says why
    /// on hover.
    fn picture_picker(
        &self,
        goes: PictureGoes,
        greyed: Option<&'static str>,
    ) -> Element<'_, Message> {
        let (built_in, own) = match goes {
            PictureGoes::AcrossTheTip => {
                ("This picture across the tip", "Your picture across the tip")
            }
            PictureGoes::Pressed => ("Press this picture", "Press your picture"),
        };
        let changed = |message: StudioMessage| greyed.is_none().then_some(Message::Studio(message));
        let mut pictures = column![].spacing(theme::S1);
        for kinds in BuiltIn::ALL.chunks(3) {
            pictures =
                pictures.push(kinds.iter().fold(row![].spacing(theme::S1), |assembled, kind| {
                    let live = self.studio.built_in == Some(*kind);
                    assembled.push(crate::ui::tip_if_greyed(
                        button(text(kind.label()).size(theme::LABEL_SIZE))
                            .width(Length::Fill)
                            .style(if live {
                                theme::tool_button_active
                            } else {
                                theme::tool_button
                            })
                            .on_press_maybe(changed(StudioMessage::StampChosen(*kind))),
                        built_in,
                        greyed,
                    ))
                }));
        }
        // The user's own, kept, three to a row after the application's. See
        // `app/brush_pictures.rs`.
        for names in self.studio.own.chunks(3) {
            let mut line = names.iter().fold(row![].spacing(theme::S1), |assembled, name| {
                let live = self.studio.built_in.is_none() && self.studio.own_in_hand == Some(*name);
                assembled.push(crate::ui::tip_if_greyed(
                    button(text(name.as_str().to_string()).size(theme::LABEL_SIZE))
                        .width(Length::Fill)
                        .style(if live { theme::tool_button_active } else { theme::tool_button })
                        .on_press_maybe(changed(StudioMessage::OwnPictureChosen(*name))),
                    own,
                    greyed,
                ))
            });
            for _ in names.len()..3 {
                line = line.push(iced::widget::space().width(Length::Fill));
            }
            pictures = pictures.push(line);
        }
        // A picture in hand that is not kept: one from before pictures were.
        let unkept = self.studio.built_in.is_none() && self.studio.own_in_hand.is_none();
        pictures
            .push(crate::ui::tip_if_greyed(
                button(
                    text(if unkept {
                        format!("Picture: {}", self.studio.alpha_name)
                    } else {
                        "Add a picture…".to_string()
                    })
                    .size(theme::LABEL_SIZE),
                )
                .width(Length::Fill)
                .style(if unkept { theme::tool_button_active } else { theme::tool_button })
                .on_press_maybe(changed(StudioMessage::StampImageRequested)),
                "Take in a picture of your own",
                greyed,
            ))
            .into()
    }

    /// What the brush in hand is made of, while what it is made of is its
    /// own to change: a brush on the field (`Hani::field_brush`) that is
    /// not pressing a stamp. EFFECT, TIP and the half of STROKE that says
    /// how a stroke builds are drawn only then, as BRUSH drew them until
    /// issue 270, piece 3a split it. See `app/tool_tab.rs`.
    pub(super) fn made_of_in_hand(&self) -> Option<Actions> {
        if !self.field_brush() || self.stamping() {
            return None;
        }
        self.studio.custom.or_else(|| Actions::of(self.brush.kind))
    }

    /// TIP: a picture across the tip, the one in hand, which is the one the
    /// stamp presses; and while it is across, which picture, greyed with
    /// the toggle (issue 443).
    pub(super) fn tip_controls(&self, greyed: bool) -> Element<'_, Message> {
        let changed = |message: StudioMessage| Message::Studio(message);
        let greyed = self.greyed_why(greyed, Greyable::Effect);
        let tipped = self.studio.tip_on;
        let mut settings = column![crate::ui::toggle_unless(
            "Picture across the tip",
            tipped,
            changed(StudioMessage::TipToggled(!tipped)),
            greyed,
            "Where the picture is bright the brush works, its top along the stroke",
        )]
        .spacing(theme::S2);
        if tipped {
            settings = settings.push(self.picture_picker(PictureGoes::AcrossTheTip, greyed));
        }
        settings.into()
    }

    /// Whether a stroke builds on itself, and whether it is a line or the
    /// brush set down every so often: STROKE's, for a brush whose make-up
    /// is in hand (`made_of_in_hand`).
    fn building_controls(&self, greyed: bool) -> Element<'_, Message> {
        let changed = |message: StudioMessage| Message::Studio(message);
        let greyed = self.greyed_why(greyed, Greyable::Effect);
        column![
            crate::ui::segmented_unless(
                [
                    (true, "Builds up", "Each pass over a place adds to the last"),
                    (false, "One layer", "A stroke lays one layer, however often it passes"),
                ],
                self.studio.build_up,
                move |on| changed(StudioMessage::BuildUpToggled(on)),
                greyed,
            ),
            crate::ui::number(
                &self.drafts,
                "studio.dabs",
                "Set down every",
                self.studio.dabs,
                DABS_SPEC,
                move |widths| changed(StudioMessage::DabsChanged(widths)),
            )
            .greyed(greyed),
        ]
        .spacing(theme::S2)
        .into()
    }

    /// What a drag does with the stamp in hand, for the status bar. See
    /// `app/cards.rs`. Nothing in Paint, where no drag is a stamp
    /// (`Hani::stamping`).
    pub(super) fn stamp_prompt(&self) -> Option<&'static str> {
        // Nothing while Shift smooths over it: `app/shift_smooths.rs`.
        if self.smooths_over() {
            return None;
        }
        // A stamp dragged out past the largest it can be pressed at, while
        // the drag that holds it there is on: not after it, and not under
        // a drag that turns the view. See `stamp_to`.
        let stamping = matches!(self.drag.map(|drag| drag.kind), Some(super::DragKind::Sculpt(..)));
        if self.stamping() && self.studio.held && stamping {
            // A row's stamps are the brush's size, and no drag makes them
            // smaller.
            return Some(if self.studio.stamp_along > 0.0 {
                super::rows::ROW_AT_ITS_LARGEST
            } else {
                super::adding::AT_ITS_LARGEST
            });
        }
        self.stamping().then_some(if self.stroke_sketches() {
            "Draw the line for the row to follow"
        } else if self.studio.stamp_along > 0.0 {
            "Drag to lay a row, each the brush's size"
        } else {
            "Press where it goes, drag to size and turn it"
        })
    }

    /// Stamp, and what is under it once it is on: STROKE's, where the
    /// brushes shape the model ([`Hani::offers_stamp`]). Not made at all
    /// where it is not offered. Greyed with Move or the mask in hand,
    /// showing what Stamp was left at (issue 443): neither stamps. What is
    /// under it is drawn while it is on, and greyed with it.
    fn stamp_controls(&self, greyed: bool) -> Element<'_, Message> {
        let changed = |message: StudioMessage| Message::Studio(message);
        let greyed = self.greyed_why(greyed, Greyable::Stamp);
        let on = self.studio.stamp_on;
        let mut stamp = column![crate::ui::toggle_unless(
            "Stamp",
            on,
            changed(StudioMessage::StampToggled(!on)),
            greyed,
            "Press the brush in once, sized and turned by the drag",
        )]
        .spacing(theme::S2);
        if on {
            // One stamp sized by the drag, or a row of them at the brush's
            // size: pressed again, the row is put away.
            let along = self.studio.stamp_along > 0.0;
            stamp = stamp
                .push(self.picture_picker(PictureGoes::Pressed, greyed))
                .push(
                    crate::ui::number(
                        &self.drafts,
                        "studio.stamp_height",
                        "Height",
                        self.studio.stamp_height,
                        HEIGHT_SPEC,
                        move |share| changed(StudioMessage::StampHeightChanged(share)),
                    )
                    .tip("How tall the stamp is, as a share of its size")
                    .greyed(greyed),
                )
                .push(crate::ui::toggle_unless(
                    "Along the stroke",
                    along,
                    changed(StudioMessage::StampAlongChanged(if along {
                        0.0
                    } else {
                        DEFAULT_ALONG
                    })),
                    greyed,
                    "A row of stamps along the stroke, at the brush's size",
                ));
            if along {
                stamp = stamp.push(
                    crate::ui::number(
                        &self.drafts,
                        "studio.stamp_along",
                        "One every",
                        self.studio.stamp_along,
                        ALONG_SPEC,
                        move |widths| changed(StudioMessage::StampAlongChanged(widths)),
                    )
                    .greyed(greyed),
                );
            }
        }
        stamp.into()
    }

    /// How the brush is led: the STROKE section.
    ///
    /// Stamp, and all that is under it, where the brushes shape the model:
    /// in Paint the section is the lead and the size from pressure, which
    /// the paint brush has too. See `app/picture_in_hand.rs`. Each drawn,
    /// live or greyed, as [`Hani::takes`] says of the dock.
    pub(super) fn stroke_panel(&self) -> Element<'_, Message> {
        let changed = |message: StudioMessage| Message::Studio(message);
        let takes = self.takes();
        let mut panel = column![].spacing(theme::S2);
        if let Some(greyed) = takes.stamp.on.dock.drawn() {
            panel = panel.push(self.stamp_controls(greyed));
        }
        // How a stroke builds, which was BRUSH's until issue 270, piece 3a:
        // for the brushes it was drawn for there.
        if let Some(greyed) = takes.builds_up.on.dock.drawn() {
            panel = panel.push(self.building_controls(greyed));
        }
        if let Some(greyed) = takes.lazy.number.on.dock.drawn() {
            panel = panel.push(
                crate::ui::number(
                    &self.drafts,
                    "studio.lazy",
                    "Lazy",
                    self.studio.lazy_px,
                    LAZY_SPEC,
                    move |pixels| changed(StudioMessage::LazyChanged(pixels)),
                )
                .greyed(self.greyed_why(greyed, Greyable::Lazy)),
            );
        }
        if let Some(greyed) = takes.size_from_pressure.on.dock.drawn() {
            panel = panel.push(
                crate::ui::number(
                    &self.drafts,
                    "studio.size_from_pressure",
                    "Size from pressure",
                    self.studio.size_from_pressure,
                    SIZE_SPEC,
                    move |share| changed(StudioMessage::SizeFromPressureChanged(share)),
                )
                .greyed(self.greyed_why(greyed, Greyable::SizeFromPressure)),
            );
        }
        panel.into()
    }
}

#[cfg(test)]
mod tests {
    use super::super::rows::ROW_AT_ITS_LARGEST;
    use super::*;
    use crate::app::FieldMessage;
    use crate::app::test_support::{covered_voxels, escape, same_field};
    use crate::message::{PointerButton, PointerEvent};
    use glam::Vec3;
    use hani_core::BrushKind;

    const SIZE: iced::Vector = iced::Vector { x: 800.0, y: 600.0 };

    fn update(app: &mut Hani, message: Message) {
        drop(app.update(message));
        // As if a frame followed: a move waits for one. See `pointer_in`.
        app.handle_moves();
    }

    fn app() -> Hani {
        Hani::with_tablet(crate::tablet::Tablet::inert())
    }

    fn centre() -> iced::Vector {
        iced::Vector::new(SIZE.x / 2.0, SIZE.y / 2.0)
    }

    fn press(app: &mut Hani) {
        update(
            app,
            Message::Pointer(PointerEvent::Pressed {
                button: PointerButton::Left,
                position: centre(),
                size: SIZE,
            }),
        );
    }

    fn drag_by(app: &mut Hani, pixels: f32) {
        let position = iced::Vector::new(centre().x + pixels, centre().y);
        update(app, Message::Pointer(PointerEvent::Moved { position, size: SIZE }));
    }

    fn release(app: &mut Hani) {
        update(app, Message::Pointer(PointerEvent::Released { button: PointerButton::Left }));
    }

    /// A short drag across the middle of the model.
    fn stroke(app: &mut Hani) {
        press(app);
        for step in 1..=4 {
            drag_by(app, 12.0 * step as f32);
        }
        release(app);
    }

    /// How far the surface under the middle of the viewport has moved from
    /// where a fresh ball has it, in millimetres, outward positive.
    fn shift_under_the_stroke(app: &Hani) -> f32 {
        let fresh = self::app();
        // The point of the fresh ball's surface nearest the camera, which is
        // where the stroke pressed.
        let toward_camera = (fresh.camera.eye() - Vec3::ZERO).normalize();
        let on_the_surface = toward_camera * super::super::MODEL_RADIUS_MM;
        let volume = app.doc.active_volume();
        -volume.sample_world(on_the_surface) * volume.voxel_size()
    }

    /// The lead: nothing moves inside it, and past it the brush is exactly a
    /// lead's length behind the pointer, on the line between them.
    #[test]
    fn a_lazy_brush_trails_the_pointer_by_its_lead_and_no_more() {
        let mut studio = StudioState { lazy_px: 20.0, ..StudioState::default() };
        let start = Vec2::new(100.0, 100.0);
        assert_eq!(studio.follow(start, true), start, "a stroke begins under the pointer");
        assert_eq!(studio.follow(Vec2::new(115.0, 100.0), false), start, "inside the lead");
        assert_eq!(studio.follow(Vec2::new(100.0, 119.0), false), start, "inside the lead");
        let pulled = studio.follow(Vec2::new(150.0, 100.0), false);
        assert_eq!(pulled, Vec2::new(130.0, 100.0), "the brush is not a lead behind the pointer");
        // Back toward it by less than the lead: the brush does not move.
        assert_eq!(studio.follow(Vec2::new(140.0, 100.0), false), pulled);
        // Off at an angle: toward the pointer, a lead short.
        let pointer = Vec2::new(130.0, 160.0);
        let turned = studio.follow(pointer, false);
        assert!((turned.distance(pointer) - 20.0).abs() < 1.0e-3, "{turned}");
        assert!((turned.x - 130.0).abs() < 1.0e-3, "the brush left the line to the pointer");
        // A new stroke forgets the old one's place.
        assert_eq!(studio.follow(Vec2::new(5.0, 5.0), true), Vec2::new(5.0, 5.0));

        // With no lead the brush IS the pointer.
        let mut off = StudioState::default();
        off.follow(start, true);
        assert_eq!(off.follow(Vec2::new(300.0, 7.0), false), Vec2::new(300.0, 7.0));
    }

    #[test]
    fn pressure_sizes_the_brush_by_as_much_as_it_is_given() {
        let brush = Brush { radius: 4.0, ..Brush::default() };
        let none = StudioState::default();
        assert_eq!(none.sized(brush, 0.2).radius, 4.0, "with no share, pressure sized the brush");
        let all = StudioState { size_from_pressure: 1.0, ..StudioState::default() };
        assert_eq!(all.sized(brush, 1.0).radius, 4.0, "full pressure is the whole brush");
        assert_eq!(all.sized(brush, 0.5).radius, 2.0);
        assert_eq!(all.sized(brush, 0.0).radius, 4.0 * SMALLEST_SHARE, "no touch, no brush");
        assert_eq!(all.sized(brush, 7.0).radius, 4.0, "pressure past full grew the brush");
        let half = StudioState { size_from_pressure: 0.5, ..StudioState::default() };
        assert_eq!(half.sized(brush, 0.0).radius, 2.0);
        // And nothing else about the brush is touched.
        assert_eq!(all.sized(brush, 0.5), Brush { radius: 2.0, ..brush });
    }

    /// With a crease's amounts in hand, a stroke cuts in where the classic
    /// Draw raises; a classic brush chosen puts them away; shift still
    /// smooths.
    #[test]
    fn amounts_of_its_own_replace_what_the_stroke_does_until_a_classic_brush_is_chosen() {
        let mut drawn = app();
        stroke(&mut drawn);
        let raised = shift_under_the_stroke(&drawn);
        assert!(raised > 0.05, "the classic Draw control raised only {raised} mm");

        let mut creased = app();
        update(&mut creased, Message::Studio(StudioMessage::ActionsChosen(Actions::CREASE)));
        assert_eq!(palettes(&creased).as_deref(), Some("Crease"));
        assert_eq!(creased.live_brush_name(), "DRAW, CHANGED");
        assert_eq!(creased.brush.kind, BrushKind::Draw, "a crease goes by Draw");
        stroke(&mut creased);
        let cut = shift_under_the_stroke(&creased);
        assert!(cut < -0.02, "a crease stroke moved the surface by {cut} mm, which is not in");
        update(&mut creased, Message::Undo);
        // Against a ball nobody has touched and not against nothing: the
        // probe is a point in space, and the lattice's ball is not exactly
        // on it.
        assert_eq!(
            shift_under_the_stroke(&creased),
            shift_under_the_stroke(&app()),
            "a crease stroke was not one undo"
        );

        // Shift smooths, whatever is chosen: the same stroke with shift held
        // leaves exactly what it leaves with the classic brush in hand.
        let smoothed = |studio: bool| {
            let mut app = app();
            stroke(&mut app);
            if studio {
                update(&mut app, Message::Studio(StudioMessage::ActionsChosen(Actions::CREASE)));
            }
            app.shift = true;
            stroke(&mut app);
            shift_under_the_stroke(&app)
        };
        assert_eq!(smoothed(true), smoothed(false), "shift did not smooth over a crease");

        // A classic brush puts the amounts away.
        update(&mut creased, Message::Brush(BrushMessage::Kind(BrushKind::Inflate)));
        assert_eq!(creased.studio.custom, None, "choosing a classic brush kept the crease");
        assert_eq!(creased.live_brush_name(), "INFLATE");

        // And amounts that are just a classic brush's are that brush.
        update(&mut creased, Message::Studio(StudioMessage::ActionsChosen(Actions::CLAY)));
        assert_eq!((creased.brush.kind, creased.studio.custom), (BrushKind::Clay, None));
        assert_eq!(creased.live_brush_name(), "CLAY");
    }

    /// The lead reaches the stroke: with a lead longer than the drag, the
    /// brush never leaves where it was pressed and lays no stamp after the
    /// first.
    #[test]
    fn a_lazy_stroke_lays_nothing_until_the_pointer_outruns_its_lead() {
        let mut app = app();
        update(&mut app, Message::Studio(StudioMessage::LazyChanged(60.0)));
        press(&mut app);
        drag_by(&mut app, 20.0);
        assert_eq!(app.perf.stamps, 0, "the brush moved inside its lead");
        drag_by(&mut app, 45.0);
        assert_eq!(app.perf.stamps, 0, "the brush moved inside its lead");
        drag_by(&mut app, 140.0);
        assert!(app.perf.stamps > 0, "the pointer outran the lead and the brush did not follow");
        release(&mut app);

        // The control: with no lead the same first drag lays stamps.
        let mut direct = self::app();
        press(&mut direct);
        drag_by(&mut direct, 45.0);
        assert!(direct.perf.stamps > 0, "a 45 pixel drag lays no stamp even without a lead");
    }

    /// A pen pressed lightly is a smaller brush when size follows pressure,
    /// for the paint brush as for the others, and is the brush as it was
    /// when size does not. Measured with paint, which reads pressure for
    /// nothing else: a slot has no half.
    #[test]
    fn a_light_touch_paints_a_narrower_stroke_when_size_follows_pressure() {
        let painted = |share: f32, pressure: f32| {
            let mut app = app();
            update(&mut app, Message::Brush(BrushMessage::Kind(BrushKind::Paint)));
            update(&mut app, Message::Studio(StudioMessage::SizeFromPressureChanged(share)));
            app.tablet.simulate(crate::tablet::PenState {
                in_proximity: true,
                pressure,
                eraser: false,
                tilt: Vec2::ZERO,
            });
            stroke(&mut app);
            covered_voxels(&app)
        };
        let (full, light) = (painted(1.0, 1.0), painted(1.0, 0.4));
        assert!(full > 500, "the full pressure stroke painted only {full} voxels");
        assert!(
            light * 2 < full,
            "at 0.4 of the pressure the stroke painted {light} voxels against {full}"
        );
        // Within a share: a light touch is a thinner coat of colour as well,
        // and a few voxels at the stroke's soft edge round to none.
        let even = painted(0.0, 0.4);
        assert!(
            even * 100 > full * 95,
            "with no share, pressure still sized the paint brush: {even} against {full}"
        );
    }

    /// How many voxels of the active body differ from an untouched ball's.
    fn moved_voxels(app: &Hani) -> usize {
        let fresh = self::app();
        let (body, untouched) = (app.doc.active_volume(), fresh.doc.active_volume());
        hani_core::testing::voxels_that_differ(body, untouched).0
    }

    /// And the sculpt brushes: at the same light pressure, a stroke whose
    /// size follows pressure touches fewer voxels than one whose size does
    /// not. The pressure is the same in both, so the strength is, and the
    /// only thing left to differ is how wide the brush was.
    #[test]
    fn a_light_touch_sculpts_a_narrower_stroke_when_size_follows_pressure() {
        let moved = |share: f32| {
            let mut app = app();
            update(&mut app, Message::Studio(StudioMessage::SizeFromPressureChanged(share)));
            app.tablet.simulate(crate::tablet::PenState {
                in_proximity: true,
                pressure: 0.4,
                eraser: false,
                tilt: Vec2::ZERO,
            });
            stroke(&mut app);
            moved_voxels(&app)
        };
        let (wide, narrow) = (moved(0.0), moved(1.0));
        assert!(wide > 500, "the control stroke moved only {wide} voxels");
        assert!(narrow > 0, "a light touch with size from pressure moved nothing at all");
        assert!(
            narrow * 2 < wide,
            "with size following pressure the stroke moved {narrow} voxels against {wide}"
        );
    }

    /// A layer is told the whole width of the brush and not of the stamp a
    /// light touch makes: what a narrow stamp may leave out hangs on how wide
    /// one after it can be (`Layer::up_to`, issue 565).
    #[test]
    fn a_light_touch_tells_its_layer_how_wide_a_hard_one_would_be() {
        let mut app = app();
        update(&mut app, Message::Studio(StudioMessage::SizeFromPressureChanged(1.0)));
        update(&mut app, Message::Studio(StudioMessage::BuildUpToggled(false)));
        app.tablet.simulate(crate::tablet::PenState {
            in_proximity: true,
            pressure: 0.4,
            eraser: false,
            tilt: Vec2::ZERO,
        });
        stroke(&mut app);
        assert!(app.studio.layer.bricks() > 0, "the stroke laid no layer");
        assert_eq!(app.studio.layer.widest(), app.brush.radius);
    }

    /// How far the surface under the middle of the viewport is from where a
    /// fresh ball has it, in millimetres, outward positive, found by walking
    /// along the line to the camera until the field changes sign.
    ///
    /// `shift_under_the_stroke` reads the field at one point, and the field
    /// stops at three voxels: it cannot tell a stamp one millimetre tall
    /// from one three millimetres tall.
    fn height_under_the_press(app: &Hani) -> f32 {
        let toward_camera = (self::app().camera.eye() - Vec3::ZERO).normalize();
        let volume = app.doc.active_volume();
        let inside = |along: f32| {
            volume.sample_world(toward_camera * (super::super::MODEL_RADIUS_MM + along)) < 0.0
        };
        // From well inside, outward, to the first point that is not solid.
        let mut along = -8.0;
        while along < 20.0 && inside(along) {
            along += 0.02;
        }
        along
    }

    /// A stamp dragged out to each of `pixels` in turn and let go.
    fn stamped(pixels: &[f32], configure: impl Fn(&mut Hani)) -> Hani {
        let mut app = app();
        update(&mut app, Message::Studio(StudioMessage::StampToggled(true)));
        configure(&mut app);
        press(&mut app);
        for at in pixels {
            drag_by(&mut app, *at);
        }
        release(&mut app);
        app
    }

    /// Adding a brush is a button at the top of the palette: it opens the
    /// block with the name and the files, a brush kept closes it again with
    /// the brush on the palette, and a brush with no name leaves it open
    /// and says why.
    #[test]
    fn adding_a_brush_is_a_button_at_the_top_of_the_palette() {
        let mut app = app();
        assert!(!app.studio.adding, "the block is open before it is asked for");
        set(&mut app, StudioMessage::AddToggled);
        assert!(app.studio.adding);

        set(&mut app, StudioMessage::PresetSaved);
        assert!(app.studio.adding, "a brush with no name closed the block");
        assert_eq!(app.status, "give the brush a name first");

        let before = app.studio.presets.palette().len();
        update(&mut app, Message::Brush(BrushMessage::Radius(2.5)));
        set(&mut app, StudioMessage::PresetNamed("My own".to_string()));
        set(&mut app, StudioMessage::PresetSaved);
        assert!(!app.studio.adding, "the block stayed open after the brush was kept");
        assert_eq!(app.studio.presets.palette().len(), before + 1);
        assert_eq!(app.live_brush_name(), "MY OWN");
        // And the interface builds with the block open and with it shut.
        set(&mut app, StudioMessage::AddToggled);
        drop(app.palette_blocks());
        set(&mut app, StudioMessage::AddToggled);
        drop(app.palette_blocks());
    }

    /// The stamp through the whole application: a drag presses the image
    /// in, a longer drag presses a bigger one, a drag out and back is the
    /// stamp it ended as, inverted it engraves, and it is one undo.
    #[test]
    fn a_stamp_drag_presses_the_image_in_at_the_size_of_the_drag() {
        let small = stamped(&[30.0], |_| {});
        // The stamp as it starts is one of the brushes on the palette.
        assert_eq!(palettes(&small).as_deref(), Some("Rivets"));
        let (small_moved, small_rise) = (moved_voxels(&small), height_under_the_press(&small));
        assert!(small_moved > 200, "a stamp moved only {small_moved} voxels");
        assert!(small_rise > 0.2, "the middle of a rivet rose by {small_rise} mm");
        assert!(small.unsaved, "a stamp did not dirty the document");

        // Twice the drag is twice the stamp: four times the area, and twice
        // as tall, since the height is a share of the size.
        let large = stamped(&[60.0], |_| {});
        assert!(
            moved_voxels(&large) > small_moved * 3,
            "twice the drag moved {} voxels against {small_moved}",
            moved_voxels(&large)
        );
        let large_rise = height_under_the_press(&large);
        assert!(
            (large_rise / small_rise - 2.0).abs() < 0.25,
            "twice the drag rose {large_rise} mm against {small_rise}"
        );

        // Out and back: only where the drag ended counts. To the bit for a
        // drag that stays small, which is the core's own guarantee
        // (`a_drag_replaces_the_stamp_and_never_presses_it_in_twice`).
        let wandered = stamped(&[10.0, 55.0, 30.0], |_| {});
        assert!(same_field(&wandered, &small), "a stamp remembers the sizes it passed through");
        // And to within the pointer's own reading for one that goes far out
        // first. Not to the bit, and the stamp is not why: a stamp 7 mm
        // across changes how far the model reaches, the view follows that,
        // and the same pixel is then a ray two parts in ten thousand
        // different. Measured: a radius of 2.4912 mm where it was 2.4917.
        let far = stamped(&[90.0, 30.0], |_| {});
        let (far_moved, far_rise) = (moved_voxels(&far), height_under_the_press(&far));
        assert!(
            far_moved.abs_diff(small_moved) * 50 < small_moved,
            "after a long drag back in, {far_moved} voxels moved against {small_moved}"
        );
        assert!((far_rise - small_rise).abs() < 0.03, "{far_rise} mm against {small_rise}");

        // Taller when told to be, and engraved when inverted.
        let tall = stamped(&[30.0], |app| {
            update(app, Message::Studio(StudioMessage::StampHeightChanged(0.7)))
        });
        let tall_rise = height_under_the_press(&tall);
        assert!(
            (tall_rise / small_rise - 2.0).abs() < 0.25,
            "at twice the height setting the stamp rose {tall_rise} mm against {small_rise}"
        );
        let engraved = stamped(&[30.0], |app| app.control = true);
        let sunk = height_under_the_press(&engraved);
        assert!(
            (sunk + small_rise).abs() < small_rise * 0.15,
            "an inverted stamp put the middle at {sunk} mm where upright it rose {small_rise}"
        );

        // One undo takes the whole gesture off.
        let mut undone = small;
        update(&mut undone, Message::Undo);
        assert_eq!(moved_voxels(&undone), 0, "a stamp was not one undo");

        // A press with no drag presses nothing and leaves nothing to undo.
        let pressed_only = stamped(&[], |_| {});
        assert_eq!(moved_voxels(&pressed_only), 0);
        assert!(!pressed_only.unsaved, "a press that stamped nothing dirtied the document");
    }

    /// A picture stamp dragged out past the largest it can be pressed at
    /// stays at its largest as the drag goes on, at any height, and the
    /// status line says so (issue 277). The maintainer: "if I draw out the
    /// rivet too large on the sculpt insert brush it doesn't crash but
    /// disappears instead." It was refused whole and the field put back.
    #[test]
    fn a_stamp_dragged_past_its_largest_stays_at_its_largest() {
        for height in [HEIGHT_SPEC.least(), 0.35, HEIGHT_SPEC.most()] {
            let tall = |app: &mut Hani| {
                update(app, Message::Studio(StudioMessage::StampHeightChanged(height)))
            };
            let mut app = app();
            update(&mut app, Message::Studio(StudioMessage::StampToggled(true)));
            tall(&mut app);
            press(&mut app);
            drag_by(&mut app, 40.0);
            assert_ne!(app.stamp_prompt(), Some(super::super::adding::AT_ITS_LARGEST));
            let small = moved_voxels(&app);
            assert!(small > 200, "height {height}: a stamp moved only {small} voxels");
            drag_by(&mut app, 3000.0);
            let far = moved_voxels(&app);
            eprintln!("height {height}: {small} voxels moved at 40 pixels, {far} at 3000");
            assert!(far > small * 4, "height {height}: dragged far, {far} voxels moved");
            assert_eq!(
                app.stamp_prompt(),
                Some(super::super::adding::AT_ITS_LARGEST),
                "height {height}: nothing says it is at its largest"
            );
            // Further still it is the same stamp, but for the pointer's own
            // reading (a stamp this size moves the view a little, as
            // `a_stamp_drag_presses_the_image_in_at_the_size_of_the_drag`
            // says), and let go it stays.
            drag_by(&mut app, 6000.0);
            let further = moved_voxels(&app);
            assert!(
                further.abs_diff(far) * 50 < far,
                "height {height}: {far} voxels moved, and {further} as the drag went on"
            );
            release(&mut app);
            assert_eq!(moved_voxels(&app), further, "height {height}: the release lost it");
            assert_ne!(app.stamp_prompt(), Some(super::super::adding::AT_ITS_LARGEST));
        }
    }

    /// A row of stamps laid with a brush larger than a stamp may be is the
    /// row a brush at the largest lays, and the status line says it is at
    /// its largest while it is laid. It laid nothing and said nothing: the
    /// core refused every stamp, and the refusal's words went to a status
    /// line the row's prompt covers. Found by the review of pull request
    /// 280, at these two heights.
    #[test]
    fn a_row_with_a_brush_past_the_largest_stamp_is_laid_at_the_largest() {
        let voxel = app().doc.voxel_size();
        // A row across the middle of the ball, in twenty moves, and what
        // the status bar said while the last of them was being laid.
        let row = |height: f32, voxels: f32| {
            let mut app = app();
            set(&mut app, StudioMessage::StampToggled(true));
            set(&mut app, StudioMessage::StampHeightChanged(height));
            set(&mut app, StudioMessage::StampAlongChanged(0.25));
            update(&mut app, Message::Brush(BrushMessage::Radius(voxels * voxel)));
            assert!(
                (app.brush.radius / voxel - voxels).abs() < 0.5,
                "the fixture's brush is {} voxels and not {voxels}",
                app.brush.radius / voxel
            );
            press(&mut app);
            for step in 1..=20 {
                drag_by(&mut app, 10.0 * step as f32);
            }
            let said = app.stamp_prompt();
            release(&mut app);
            assert_ne!(app.stamp_prompt(), Some(ROW_AT_ITS_LARGEST), "said after the release");
            (app, said)
        };
        for (height, under, over, further) in [(0.35, 56.0, 72.0, 80.0), (1.0, 30.0, 40.0, 60.0)] {
            let largest = hani_core::brush::stamp::largest_radius(voxel, height) / voxel;
            assert!(
                under < largest && largest < over,
                "height {height}: the largest is {largest} voxels, and the fixture's brushes \
                 are not either side of it"
            );
            let (small, said_small) = row(height, under);
            let (held, said_held) = row(height, over);
            let (moved_small, moved_held) = (moved_voxels(&small), moved_voxels(&held));
            eprintln!(
                "height {height}, the largest {largest:.1} voxels: a brush of {under} voxels \
                 moved {moved_small} voxels, one of {over} moved {moved_held}"
            );
            assert!(moved_small > 10_000, "height {height}: a row moved {moved_small} voxels");
            assert_ne!(said_small, Some(ROW_AT_ITS_LARGEST), "height {height}: said under it");
            assert!(
                moved_held > moved_small,
                "height {height}: a brush of {over} voxels laid a row of {moved_held} voxels, \
                 and one of {under} a row of {moved_small}"
            );
            assert_eq!(
                said_held,
                Some(ROW_AT_ITS_LARGEST),
                "height {height}: nothing says the row is at its largest"
            );
            // A larger brush still lays the same row, to the bit.
            let (same, _) = row(height, further);
            assert!(same_field(&held, &same), "height {height}: a larger brush, another row");
        }
    }

    /// Each built-in is its own shape on the model, and a picture is a
    /// stamp too.
    #[test]
    fn the_stamp_image_chosen_is_the_one_pressed() {
        let with = |kind: BuiltIn| {
            stamped(&[40.0], |app| update(app, Message::Studio(StudioMessage::StampChosen(kind))))
        };
        let (rivet, star) = (with(BuiltIn::Rivet), with(BuiltIn::Star));
        assert!(!same_field(&rivet, &star), "a star was pressed as a rivet");
        assert_eq!(star.studio.built_in, Some(BuiltIn::Star));
        assert_eq!(star.studio.alpha_name, "Star");

        // A picture, written here and read back by the same function the
        // dialog uses: white in the top right quarter, black elsewhere.
        let directory = super::super::test_support::Scratch::new("stamp");
        let path = directory.join("corner mark.png");
        // And mid grey in the bottom left, at a level only sixteen bits
        // can hold: 32768 is half way, and read as eight bits it is white.
        let picture = image::ImageBuffer::from_fn(32, 32, |x, y| {
            image::Luma([if x >= 16 && y < 16 {
                u16::MAX
            } else if x < 16 && y >= 16 {
                32768
            } else {
                0
            }])
        });
        picture.save(&path).expect("writing the fixture");
        let loaded = read_stamp_image(&path).expect("a PNG is a stamp");
        assert_eq!(loaded.name, "corner mark");
        assert!(loaded.alpha.sample(0.5, 0.5) > 0.9, "the white quarter is not top right");
        assert_eq!(loaded.alpha.sample(-0.5, 0.5), 0.0);
        assert_eq!(loaded.alpha.sample(0.5, -0.5), 0.0);
        let grey = loaded.alpha.sample(-0.5, -0.5);
        assert!((grey - 0.5).abs() < 0.001, "half grey was read as a height of {grey}");

        let mut app = app();
        update(
            &mut app,
            Message::Studio(StudioMessage::StampImageLoaded(Some(Ok(loaded.clone())))),
        );
        assert_eq!(app.studio.built_in, None);
        assert_eq!(app.studio.alpha_name, "corner mark");
        assert!(Arc::ptr_eq(&app.studio.alpha, &loaded.alpha), "the picture was not taken up");
        assert!(app.status.contains("corner mark"), "{}", app.status);
        drop(app.tool_tab(app.desk.now));

        // A file that is not a picture, and one that is not there, are each
        // refused with a reason and change nothing.
        let not_a_picture = directory.join("notes.png");
        std::fs::write(&not_a_picture, b"this is not a picture").unwrap();
        for path in [not_a_picture, directory.join("missing.png")] {
            let refused = read_stamp_image(&path);
            let why = refused.expect_err("something that is not a picture was read as one");
            assert!(!why.is_empty());
            update(&mut app, Message::Studio(StudioMessage::StampImageLoaded(Some(Err(why)))));
            assert!(app.status.contains("cannot be a stamp"), "{}", app.status);
            assert_eq!(app.studio.alpha_name, "corner mark", "a refusal replaced the stamp");
        }
        // A dismissed dialog is nothing at all.
        let status = app.status.clone();
        update(&mut app, Message::Studio(StudioMessage::StampImageLoaded(None)));
        assert_eq!(app.status, status);
    }

    /// The stamp, amounts of a brush's own and a classic brush are three
    /// things to have in hand, and taking one up puts the others away.
    #[test]
    fn the_stamp_amounts_and_a_classic_brush_each_put_the_others_away() {
        let mut app = app();
        let set = |app: &mut Hani, message| update(app, Message::Studio(message));
        set(&mut app, StudioMessage::ActionsChosen(Actions::CREASE));
        set(&mut app, StudioMessage::StampToggled(true));
        assert!(app.stamping() && app.studio.custom.is_none(), "the stamp kept the crease");
        assert!(app.status.contains("stamp"), "{}", app.status);
        set(&mut app, StudioMessage::ActionsChosen(Actions::CREASE));
        assert!(!app.stamping() && app.studio.custom == Some(Actions::CREASE));
        set(&mut app, StudioMessage::StampToggled(true));
        update(&mut app, Message::Brush(BrushMessage::Kind(BrushKind::Smooth)));
        assert!(!app.stamping(), "choosing a classic brush left the stamp up");
        assert_eq!(app.live_brush_name(), "SMOOTH");
        // Toggled off by its own button, a stroke is a stroke again.
        set(&mut app, StudioMessage::StampToggled(true));
        set(&mut app, StudioMessage::StampToggled(false));
        update(&mut app, Message::Brush(BrushMessage::Kind(BrushKind::Draw)));
        stroke(&mut app);
        assert!(app.perf.stamps > 0, "with the stamp put away a drag laid no brush stamps");

        set(&mut app, StudioMessage::StampHeightChanged(5.0));
        assert_eq!(app.studio.stamp_height, HEIGHT_SPEC.most());
        set(&mut app, StudioMessage::StampHeightChanged(f32::NAN));
        assert_eq!(app.studio.stamp_height, HEIGHT_SPEC.least());
        set(&mut app, StudioMessage::StampToggled(true));
        drop(app.tool_tab(app.desk.now));
    }

    #[test]
    fn studio_settings_are_clamped_and_the_panel_builds() {
        let mut app = app();
        let set = |app: &mut Hani, message| update(app, Message::Studio(message));
        set(&mut app, StudioMessage::LazyChanged(33.0));
        set(&mut app, StudioMessage::SizeFromPressureChanged(0.4));
        assert_eq!((app.studio.lazy_px, app.studio.size_from_pressure), (33.0, 0.4));
        set(&mut app, StudioMessage::LazyChanged(900.0));
        set(&mut app, StudioMessage::SizeFromPressureChanged(-3.0));
        assert_eq!(app.studio.lazy_px, LAZY_SPEC.most());
        assert_eq!(app.studio.size_from_pressure, 0.0);
        set(&mut app, StudioMessage::LazyChanged(f32::NAN));
        set(&mut app, StudioMessage::SizeFromPressureChanged(f32::NAN));
        assert_eq!((app.studio.lazy_px, app.studio.size_from_pressure), (0.0, 0.0));
        set(&mut app, StudioMessage::PlateauChanged(7.0));
        assert_eq!(app.studio.plateau, PLATEAU_SPEC.most());
        set(&mut app, StudioMessage::PlateauChanged(f32::NAN));
        assert_eq!(app.studio.plateau, 0.0);
        // Every panel there is, for a brush that levels (which has a plane to set), one
        // that does nothing, the stamp, and the two tools that are not
        // brushes on the field.
        let panels = |app: &Hani| {
            drop(app.tool_tab(app.desk.now));
            drop(app.palette_blocks());
            drop(app.profile_row(false));
        };
        panels(&app);
        for actions in [Actions::CREASE, Actions::CLAY, Actions::default()] {
            set(&mut app, StudioMessage::ActionsChosen(actions));
            panels(&app);
        }
        set(&mut app, StudioMessage::RoundChosen);
        set(&mut app, StudioMessage::StampToggled(true));
        panels(&app);
        for kind in [BrushKind::Move, BrushKind::Paint] {
            update(&mut app, Message::Brush(BrushMessage::Kind(kind)));
            panels(&app);
        }
    }

    fn set(app: &mut Hani, message: StudioMessage) {
        update(app, Message::Studio(message));
    }

    /// A unit step across the viewport: the way a test's drag runs.
    #[derive(Clone, Copy)]
    struct Way(f32, f32);

    const ACROSS: Way = Way(1.0, 0.0);
    const UP_THE_VIEW: Way = Way(0.0, -1.0);

    /// A row of stamps: the stamp taken up, set to lay along the stroke,
    /// and dragged `pixels` from the middle of the view the way `way` runs.
    fn row(pixels: f32, way: Way, configure: impl Fn(&mut Hani)) -> Hani {
        let mut app = app();
        set(&mut app, StudioMessage::StampToggled(true));
        set(&mut app, StudioMessage::StampAlongChanged(1.5));
        update(&mut app, Message::Brush(BrushMessage::Radius(1.0)));
        configure(&mut app);
        press(&mut app);
        // In a few moves, as a hand makes them.
        for part in 1..=5 {
            let far = pixels * part as f32 / 5.0;
            let position = iced::Vector::new(centre().x + way.0 * far, centre().y + way.1 * far);
            update(&mut app, Message::Pointer(PointerEvent::Moved { position, size: SIZE }));
        }
        release(&mut app);
        app
    }

    /// Where on a ball nothing has been pressed into the pointer is,
    /// `pixels` from the middle of the view along `way`.
    fn on_the_ball(pixels: f32, way: Way) -> Vec3 {
        // A press and a release with the stamp up lay nothing, and tell
        // the application how big its viewport is.
        let looking = stamped(&[], |_| {});
        let pixel = Vec2::new(centre().x + way.0 * pixels, centre().y + way.1 * pixels);
        looking.surface_under(pixel).expect("the ball is under the pointer")
    }

    /// How far the surface has risen above a fresh ball's, every tenth of
    /// a millimetre from the press along the line a drag ran: a row of
    /// stamps in profile.
    fn profile(app: &Hani, way: Way, length_mm: f32) -> Vec<f32> {
        let (from, toward) =
            (on_the_ball(0.0, way).normalize(), on_the_ball(40.0, way).normalize());
        let side = (toward - from * from.dot(toward)).normalize();
        let radius = super::super::MODEL_RADIUS_MM;
        let volume = app.doc.active_volume();
        (0..(length_mm * 10.0) as usize)
            .map(|step| {
                let angle = step as f32 * 0.1 / radius;
                let out = from * angle.cos() + side * angle.sin();
                let inside = |along: f32| volume.sample_world(out * (radius + along)) < 0.0;
                let mut along = -3.0;
                while along < 6.0 && inside(along) {
                    along += 0.02;
                }
                along
            })
            .collect()
    }

    /// The runs of a profile that pass `over`: where each begins and ends,
    /// in millimetres along it.
    fn runs(profile: &[f32], over: impl Fn(f32) -> bool) -> Vec<(f32, f32)> {
        let mut found: Vec<(f32, f32)> = Vec::new();
        let mut open = None;
        for (index, rise) in profile.iter().enumerate() {
            let at = index as f32 * 0.1;
            match (over(*rise), open) {
                (true, None) => open = Some(at),
                (false, Some(began)) => {
                    found.push((began, at));
                    open = None;
                }
                _ => {}
            }
        }
        if let Some(began) = open {
            found.push((began, profile.len() as f32 * 0.1));
        }
        found
    }

    /// The stamp laid along a stroke: a row of them, the first at the
    /// press, each the brush's size and a step from the last, as many as
    /// the drag is steps long. Inverted they are engraved, a bigger brush
    /// is bigger stamps further apart, and the row is one undo.
    #[test]
    fn a_stamp_along_the_stroke_lays_a_row_at_the_brushs_size() {
        let drag = 150.0;
        let length = (on_the_ball(drag, ACROSS) - on_the_ball(0.0, ACROSS)).length();
        // A brush 1 mm in radius, every 1.5 widths: a step of 3 mm.
        let step = 3.0;
        let expected = (length / step).floor() as usize;
        let spare = (length / step).fract();
        assert!(
            expected >= 3 && (0.15..0.85).contains(&spare),
            "the fixture's drag is {length} mm: too short, or too near a whole number of steps"
        );

        let laid = row(drag, ACROSS, |_| {});
        // And so is this row: a rivet a millimetre across, every width and
        // a half.
        assert_eq!(palettes(&laid).as_deref(), Some("Rivet row"));
        let risen = profile(&laid, ACROSS, length + 4.0);
        let tallest = risen.iter().copied().fold(0.0_f32, f32::max);
        assert!(
            (0.25..0.45).contains(&tallest),
            "a rivet 1 mm in radius at a height of 0.35 rose {tallest} mm"
        );
        let found = runs(&risen, |rise| rise > tallest / 2.0);
        assert_eq!(found.len(), expected, "{found:?} along a drag of {length} mm");
        // The first is at the press: the profile begins in the middle of it.
        assert!(found[0].0 == 0.0 && found[0].1 < 1.0, "{found:?}");
        for (index, (began, ended)) in found.iter().enumerate().skip(1) {
            let middle = (began + ended) / 2.0;
            assert!(
                (middle - step * index as f32).abs() < 0.3,
                "stamp {index} is {middle} mm along: {found:?}"
            );
            // The brush's size, and not the drag's: a rivet's flat top and
            // half its bevel, of a stamp 2 mm across.
            assert!((1.0..2.0).contains(&(ended - began)), "stamp {index}: {found:?}");
        }
        assert!(laid.unsaved, "a row did not dirty the document");

        // A brush twice the size: stamps twice as far apart and twice as
        // tall, so half as many of them.
        let big = row(drag, ACROSS, |app| update(app, Message::Brush(BrushMessage::Radius(2.0))));
        let big_risen = profile(&big, ACROSS, length + 6.0);
        let big_tallest = big_risen.iter().copied().fold(0.0_f32, f32::max);
        assert!((big_tallest / tallest - 2.0).abs() < 0.3, "{big_tallest} mm against {tallest}");
        let big_found = runs(&big_risen, |rise| rise > big_tallest / 2.0);
        assert_eq!(big_found.len(), (length / (2.0 * step)).floor() as usize, "{big_found:?}");

        // Taller when told to be.
        let tall = row(drag, ACROSS, |app| set(app, StudioMessage::StampHeightChanged(0.7)));
        let tall_tallest =
            profile(&tall, ACROSS, length + 4.0).iter().copied().fold(0.0_f32, f32::max);
        assert!(
            (tall_tallest / tallest - 2.0).abs() < 0.3,
            "at twice the height setting the row rose {tall_tallest} mm against {tallest}"
        );

        // Closer together when told to be.
        let close = row(drag, ACROSS, |app| set(app, StudioMessage::StampAlongChanged(1.0)));
        let close_found = runs(&profile(&close, ACROSS, length + 4.0), |rise| rise > tallest / 2.0);
        assert_eq!(close_found.len(), (length / 2.0).floor() as usize, "{close_found:?}");

        // Inverted, the row is engraved.
        let engraved = row(drag, ACROSS, |app| app.control = true);
        let sunk = profile(&engraved, ACROSS, length + 4.0);
        let deepest = sunk.iter().copied().fold(0.0_f32, f32::min);
        assert!((deepest + tallest).abs() < 0.1, "engraved to {deepest} mm against {tallest}");
        assert_eq!(runs(&sunk, |rise| rise < deepest / 2.0).len(), expected);

        // A pointer that covers the whole drag in one move lays the whole
        // row, and not one stamp of it.
        let mut jumped = app();
        set(&mut jumped, StudioMessage::StampToggled(true));
        set(&mut jumped, StudioMessage::StampAlongChanged(1.5));
        update(&mut jumped, Message::Brush(BrushMessage::Radius(1.0)));
        press(&mut jumped);
        drag_by(&mut jumped, drag);
        // Each stamp of a row is a gesture begun and ended: with the
        // button still down there is none open, for an Escape to take the
        // last stamp back out of the middle of.
        assert!(moved_voxels(&jumped) > 0 && !jumped.studio.gesture.is_active());
        release(&mut jumped);
        let jumped_found =
            runs(&profile(&jumped, ACROSS, length + 4.0), |rise| rise > tallest / 2.0);
        assert_eq!(jumped_found.len(), expected, "{jumped_found:?}");

        // A row can be led, as a stroke can: on a lead of 60 pixels it is
        // the row of a drag 60 pixels shorter.
        let lead = 60.0;
        let led = row(drag, ACROSS, |app| set(app, StudioMessage::LazyChanged(lead)));
        let led_length = (on_the_ball(drag - lead, ACROSS) - on_the_ball(0.0, ACROSS)).length();
        let led_found = runs(&profile(&led, ACROSS, length + 4.0), |rise| rise > tallest / 2.0);
        assert!(
            (0.15..0.85).contains(&(led_length / step).fract()),
            "the led fixture is {led_length} mm: too near a whole number of steps"
        );
        assert_eq!(led_found.len(), (led_length / step).floor() as usize, "{led_found:?}");
        assert!(led_found.len() < expected, "the lead made no difference: no test of it");

        // A second press off the model does not carry the row on from
        // where the first left it.
        let mut again = row(drag, ACROSS, |_| {});
        let before = moved_voxels(&again);
        let corner = iced::Vector::new(3.0, 3.0);
        update(
            &mut again,
            Message::Pointer(PointerEvent::Pressed {
                button: PointerButton::Left,
                position: corner,
                size: SIZE,
            }),
        );
        drag_by(&mut again, 0.0);
        release(&mut again);
        assert_eq!(moved_voxels(&again), before, "a press off the model went on with the row");

        // One undo takes the whole row off.
        let mut undone = laid;
        update(&mut undone, Message::Undo);
        assert_eq!(moved_voxels(&undone), 0, "a row was not one undo");

        // A press with no drag, or a drag shorter than a step, lays nothing
        // and leaves nothing to undo.
        for short in [0.0, 20.0] {
            let none = row(short, ACROSS, |_| {});
            assert_eq!(moved_voxels(&none), 0, "a drag of {short} pixels laid a stamp");
            assert!(!none.unsaved, "a row of nothing dirtied the document");
        }
    }

    /// A long step on a curved surface still lands on it. The straight
    /// line from one stamp toward the pointer cuts under a ball, and a
    /// stamp pressed from under the surface is not the stamp it should be:
    /// the second of a row a long way from the first is as tall as the
    /// first.
    #[test]
    fn a_long_step_of_a_row_lands_back_on_the_surface() {
        let drag = 240.0;
        let length = (on_the_ball(drag, ACROSS) - on_the_ball(0.0, ACROSS)).length();
        let laid = row(drag, ACROSS, |app| {
            update(app, Message::Brush(BrushMessage::Radius(2.0)));
            set(app, StudioMessage::StampAlongChanged(3.0));
        });
        let risen = profile(&laid, ACROSS, length + 6.0);
        let first = risen[..20].iter().copied().fold(0.0_f32, f32::max);
        let found = runs(&risen, |rise| rise > first / 2.0);
        assert!(found.len() >= 2, "a drag of {length} mm laid {found:?}");
        let (began, ended) = found[1];
        let second = risen[(began * 10.0) as usize..(ended * 10.0) as usize]
            .iter()
            .copied()
            .fold(0.0_f32, f32::max);
        assert!((second / first - 1.0).abs() < 0.1, "{second} mm against {first}");
        // A step of 12 mm in a straight line is 12.08 mm round a ball of
        // 30, which is how the profile measures.
        let middle = (began + ended) / 2.0;
        assert!((middle - 12.08).abs() < 0.3, "the second stamp is {middle} mm along");
        let (first_run, second_run) = (found[0], found[1]);
        // The first is cut in half by where the profile begins.
        assert!(
            ((second_run.1 - second_run.0) / (2.0 * (first_run.1 - first_run.0)) - 1.0).abs()
                < 0.15,
            "{found:?}"
        );
    }

    /// The stamps of a row face the way the row is going. A bar, which is
    /// longer one way than the other, is the same length along a row
    /// dragged up the view as along one dragged across it.
    #[test]
    fn the_stamps_of_a_row_face_along_it() {
        let bars = |way: Way| {
            let laid = row(150.0, way, |app| set(app, StudioMessage::StampChosen(BuiltIn::Bar)));
            let risen = profile(&laid, way, 14.0);
            let tallest = risen.iter().copied().fold(0.0_f32, f32::max);
            let found = runs(&risen, |rise| rise > tallest / 2.0);
            assert!(found.len() >= 3, "{found:?}");
            // The second: the first is cut in half by where the profile begins.
            found[1].1 - found[1].0
        };
        let (across, up) = (bars(ACROSS), bars(UP_THE_VIEW));
        assert!(
            (across - up).abs() < 0.25,
            "{across} mm along one row and {up} mm along the other"
        );

        // Control: the bar is longer one way than the other, so a row that
        // ignored its direction would have shown here. A bar pressed once,
        // by a drag across, measured along the drag and across it.
        let one = stamped(&[30.0], |app| set(app, StudioMessage::StampChosen(BuiltIn::Bar)));
        let length_of = |way: Way| {
            let risen = profile(&one, way, 4.0);
            let tallest = risen.iter().copied().fold(0.0_f32, f32::max);
            runs(&risen, |rise| rise > tallest / 2.0).first().map_or(0.0, |run| run.1 - run.0)
        };
        let (along, athwart) = (length_of(ACROSS), length_of(UP_THE_VIEW));
        assert!(
            (along - athwart).abs() > 0.5,
            "a bar is {along} mm one way and {athwart} mm the other: no test of which way it faces"
        );
    }

    /// The row's spacing is kept in range, and nothing or less is no row.
    #[test]
    fn a_rows_spacing_is_clamped_and_nothing_is_one_stamp() {
        let mut app = app();
        for (asked, taken) in
            [(1.5, 1.5), (99.0, 4.0), (0.1, 0.5), (0.0, 0.0), (-2.0, 0.0), (f32::NAN, 0.0)]
        {
            set(&mut app, StudioMessage::StampAlongChanged(asked));
            assert_eq!(app.studio.stamp_along, taken, "asked for {asked}");
        }
        set(&mut app, StudioMessage::StampToggled(true));
        for along in [0.0, 1.5] {
            set(&mut app, StudioMessage::StampAlongChanged(along));
            drop(app.tool_tab(app.desk.now));
        }

        // Put away again, a drag is the one stamp it always was.
        let single = stamped(&[30.0], |_| {});
        let back = stamped(&[30.0], |app| {
            set(app, StudioMessage::StampAlongChanged(1.5));
            set(app, StudioMessage::StampAlongChanged(0.0));
        });
        assert!(same_field(&single, &back));
    }

    /// Where on the palette the brush of this name is.
    fn preset_called(app: &Hani, name: &str) -> usize {
        app.studio
            .presets
            .palette()
            .iter()
            .position(|(preset, _)| preset.name == name)
            .unwrap_or_else(|| panic!("there is no brush called {name}"))
    }

    fn choose(app: &mut Hani, name: &str) {
        let index = preset_called(app, name);
        set(app, StudioMessage::PresetChosen(index));
    }

    /// The brush of the user's own that has this name.
    fn kept<'a>(app: &'a Hani, name: &str) -> &'a Preset {
        let held = app.studio.presets.list.iter().find(|preset| preset.name == name);
        held.unwrap_or_else(|| panic!("no brush was kept as {name}"))
    }

    /// Which brush on the palette is lit.
    fn lit(app: &Hani) -> Option<String> {
        let palette = app.studio.presets.palette();
        app.lit().map(|index| palette[index].0.name.clone())
    }

    /// The palette's brush that what is in hand is the same as, whichever
    /// it was taken up as.
    fn palettes(app: &Hani) -> Option<String> {
        let now = app.preset_now(String::new());
        let palette = app.studio.presets.palette();
        Hani::same_as(&palette, &now).map(|index| palette[index].0.name.clone())
    }

    /// Choosing a brush sets up the whole brush at once, the classic
    /// brush's half and the studio block's, and leaves nothing behind of
    /// the brush before it.
    #[test]
    fn a_brush_from_the_palette_sets_up_the_whole_brush_at_once() {
        let mut app = app();
        // Everything a brush sets, set to something no brush that comes
        // with the application has: one that left a setting alone would
        // otherwise leave it at the value it was going to set anyway.
        update(&mut app, Message::Brush(BrushMessage::Falloff(hani_core::FalloffCurve::Wide)));
        set(&mut app, StudioMessage::PlateauChanged(0.3));
        set(&mut app, StudioMessage::StampChosen(BuiltIn::Star));
        set(&mut app, StudioMessage::StampHeightChanged(0.9));
        set(&mut app, StudioMessage::StampAlongChanged(3.0));
        choose(&mut app, "Fine crease");
        assert_eq!(app.brush.kind, BrushKind::Draw);
        assert_eq!(app.brush.falloff, hani_core::FalloffCurve::Smooth);
        assert_eq!((app.brush.radius, app.brush.strength), (1.5, 0.3));
        assert_eq!(app.studio.custom, Some(Actions::CREASE));
        assert_eq!(app.studio.plateau, 0.0);
        assert!(!app.studio.stamp_on);
        assert_eq!(app.studio.lazy_px, 12.0);
        assert_eq!(app.status, "brush: Fine crease");

        choose(&mut app, "Rivets");
        assert!(app.studio.stamp_on);
        assert_eq!(app.studio.built_in, Some(BuiltIn::Rivet));
        assert_eq!(app.studio.alpha_name, "Rivet");
        assert_eq!(app.studio.stamp_height, 0.35);
        assert_eq!(app.studio.stamp_along, 0.0, "one rivet came up as a row of them");
        assert_eq!(app.studio.custom, None, "the crease stayed up under the stamp");
        assert_eq!(app.studio.lazy_px, 0.0, "the crease's lazy stroke stayed on");
        assert_eq!(app.brush.radius, 1.5, "a brush that says nothing of its size changed it");

        choose(&mut app, "Rivet row");
        assert!(app.studio.stamp_on);
        assert_eq!((app.brush.radius, app.studio.stamp_along), (1.0, 1.5));

        choose(&mut app, "Band");
        assert!(!app.studio.stamp_on, "the stamp stayed up under a brush on the field");
        assert_eq!((app.brush.kind, app.studio.custom), (BrushKind::Draw, None));
        assert_eq!((app.studio.round, app.studio.plateau), (false, 0.6));
        choose(&mut app, "Bead");
        assert_eq!((app.studio.round, app.studio.plateau), (true, 0.0));
        // A brush that says nothing of its strength takes up what its
        // family was last used at, which for Draw is what Fine crease set.
        assert_eq!(app.brush.strength, 0.3);
        choose(&mut app, "Smooth");
        assert_eq!(app.brush.strength, BrushKind::Smooth.default_strength());
        assert!(!app.studio.round, "the ball's cross-section stayed on under Smooth");

        // Every brush, once taken, is the brush in hand, and is the one
        // that is lit: this is every setting at once.
        let palette: Vec<Preset> =
            app.studio.presets.palette().iter().map(|(preset, _)| (*preset).clone()).collect();
        for (index, preset) in palette.iter().enumerate() {
            set(&mut app, StudioMessage::PresetChosen(index));
            assert!(preset.is(&app.preset_now(String::new())), "{}", preset.name);
            assert_eq!(lit(&app).as_deref(), Some(preset.name.as_str()));
            assert_eq!(app.live_brush_name(), preset.name.to_uppercase());
            drop(app.palette_blocks());
            drop(app.tool_tab(app.desk.now));
            drop(app.profile_row(false));
        }

        // A brush that is not there is nothing, and not a panic.
        let before = app.preset_now(String::new());
        set(&mut app, StudioMessage::PresetChosen(palette.len()));
        assert_eq!(app.preset_now(String::new()), before);
    }

    /// Upstream's brushes on the palette are upstream's brushes: chosen there or
    /// by upstream's own button, the brush in hand is the same brush, the
    /// same button is lit, and a stroke leaves the same field to the bit.
    #[test]
    fn a_classic_brush_on_the_palette_is_the_classic_brush() {
        for kind in BrushKind::ALL {
            // Upstream's Pinch is not on the palette: the brush called
            // Pinch there is the true pinch. See `presets::core`.
            if Actions::of(kind).is_none() || kind == BrushKind::Pinch {
                continue;
            }
            let mut by_button = app();
            update(&mut by_button, Message::Brush(BrushMessage::Kind(kind)));
            let mut by_palette = app();
            choose(&mut by_palette, kind.label());
            assert_eq!(by_palette.brush, by_button.brush, "{kind:?}");
            assert_eq!(lit(&by_button).as_deref(), Some(kind.label()), "{kind:?}");
            assert_eq!(by_button.live_brush_name(), kind.label().to_uppercase());
            // Smooth and Flatten on a ball nobody has touched have little
            // to do: give all of them a ridge to work on.
            for app in [&mut by_button, &mut by_palette] {
                let chosen = app.brush.kind;
                update(app, Message::Brush(BrushMessage::Kind(BrushKind::Draw)));
                stroke(app);
                update(app, Message::Brush(BrushMessage::Kind(chosen)));
            }
            choose(&mut by_palette, kind.label());
            let mut ridge = app();
            stroke(&mut ridge);
            stroke(&mut by_button);
            stroke(&mut by_palette);
            assert!(same_field(&by_button, &by_palette), "{kind:?} is not the same stroke");
            // Control: the stroke did something, so "the same" is not
            // "neither did anything".
            assert!(!same_field(&by_button, &ridge), "{kind:?} did nothing to compare");
        }
    }

    /// Every brush that comes with the application does something to the
    /// model when it is dragged across it, and what it did is one undo.
    ///
    /// In four tests of a quarter of the palette each, so that no one of
    /// them is the end of the suite's run (issue 195).
    #[test]
    fn every_brush_on_the_palette_does_something_and_is_one_undo_first_quarter() {
        every_brush_on_the_palette_does_something_and_is_one_undo(0);
    }

    #[test]
    fn every_brush_on_the_palette_does_something_and_is_one_undo_second_quarter() {
        every_brush_on_the_palette_does_something_and_is_one_undo(1);
    }

    #[test]
    fn every_brush_on_the_palette_does_something_and_is_one_undo_third_quarter() {
        every_brush_on_the_palette_does_something_and_is_one_undo(2);
    }

    #[test]
    fn every_brush_on_the_palette_does_something_and_is_one_undo_fourth_quarter() {
        every_brush_on_the_palette_does_something_and_is_one_undo(3);
    }

    /// The brushes of the palette's `quarter` (0 to 3), each dragged across
    /// a ridge: it changed the field, and one undo is the ridge again.
    fn every_brush_on_the_palette_does_something_and_is_one_undo(quarter: usize) {
        let core = super::super::presets::core();
        let each = core.len().div_ceil(4);
        let names: Vec<String> =
            core.iter().skip(quarter * each).take(each).map(|preset| preset.name.clone()).collect();
        assert!(!names.is_empty(), "quarter {quarter} of {} brushes is empty", core.len());
        // A ridge across the middle, for the brushes that take material off
        // or level it to have something to work on. Made once: a stroke is
        // the same field every time it is made.
        let mut ridge = app();
        stroke(&mut ridge);
        for name in names {
            let mut app = app();
            stroke(&mut app);
            assert!(same_field(&app, &ridge), "the ridge came out another way");
            choose(&mut app, &name);
            // A long enough drag for the lazy brushes to outrun their
            // lead and for a row of stamps to lay one.
            press(&mut app);
            for step in 1..=12 {
                drag_by(&mut app, 10.0 * step as f32);
            }
            release(&mut app);
            // A brush that adds places its shape; done, it is joined. See
            // `app/placed.rs`.
            app.finish_placed();
            assert!(!same_field(&app, &ridge), "{name} did nothing to the model");
            update(&mut app, Message::Undo);
            assert!(same_field(&app, &ridge), "{name} was not one undo");
        }
    }

    /// What a brush is made of is what its stroke does: a push in cuts,
    /// a scraper takes off what stands proud and nothing else, and a brush
    /// goes by the classic brush its amounts are nearest, keeping the
    /// strength it had.
    #[test]
    fn what_a_brush_is_made_of_is_what_its_stroke_does() {
        let nothing = Actions::default();
        let stroked = |actions: Actions| {
            let mut app = app();
            set(&mut app, StudioMessage::ActionsChosen(actions));
            stroke(&mut app);
            shift_under_the_stroke(&app)
        };
        let (out, half, cut) = (
            stroked(Actions::DRAW),
            stroked(Actions { push: 0.5, ..nothing }),
            stroked(Actions { push: -1.0, ..nothing }),
        );
        assert!(out > 0.05 && cut < -0.05, "a push out moved {out} mm and a push in {cut} mm");
        assert!(half > 0.02 && half < out * 0.75, "half a push moved {half} mm against {out} mm");
        // Against a ball nobody has touched and not against nothing: the
        // probe is a point in space, and the lattice's ball is not exactly
        // on it.
        let untouched = shift_under_the_stroke(&app());
        assert_eq!(stroked(nothing), untouched, "a brush of nothing moved the surface");

        // A brush that only cuts, with its plane through the surface under
        // the pointer, has nothing to take off a ball nobody has touched:
        // nothing stands proud of a plane that touches a ball. To a micron
        // and not to the bit, because the press lands a hair off the
        // surface and the plane through it shaves that hair.
        let cut_only = Actions { level: 1.0, side: Side::Cut, ..nothing };
        let shaved = stroked(cut_only) - untouched;
        assert!(shaved.abs() < 0.001, "it moved a ball with nothing proud by {shaved} mm");
        // Which is why Scrape holds its plane a little under the surface,
        // as Clay holds its a little proud. (With the plane at the surface
        // it did nothing to a ridge either, run along it or beside it:
        // the top of a ridge is the plane, and beside one a ball falls
        // away from the plane faster than a low ridge rises to it. This
        // test found both.) Run along a ridge it takes the ridge off.
        let scrape = super::super::presets::core()
            .iter()
            .find(|preset| preset.name == "Scrape")
            .and_then(|preset| preset.setup.custom)
            .expect("Scrape comes with the application, with amounts of its own");
        assert!(scrape.plane < 0.0 && scrape.side == Side::Cut, "{scrape:?}");
        let worked = |actions: Actions| {
            let mut app = app();
            stroke(&mut app);
            let ridge = shift_under_the_stroke(&app);
            set(&mut app, StudioMessage::ActionsChosen(actions));
            update(&mut app, Message::Brush(BrushMessage::Strength(0.8)));
            for _ in 0..3 {
                stroke(&mut app);
            }
            (ridge, shift_under_the_stroke(&app))
        };
        let (ridge, scraped) = worked(scrape);
        assert!(scraped < ridge * 0.25, "a scraper took a ridge of {ridge} mm to {scraped} mm");
        // The same plane filled up to and not cut down to leaves it be.
        let (ridge, filled) = worked(Actions { side: Side::Fill, ..scrape });
        assert!(filled >= ridge - 0.001, "a brush that only fills took {ridge} mm to {filled} mm");

        // The family, and its own strength: Draw's is not carried across
        // to it, and is Draw's again when the family is Draw's (issue 578).
        let mut app = self::app();
        // Smooth's set apart from Draw's and from the one it opens at, so
        // that a brush of its family at any other shows (issue 598).
        update(&mut app, Message::Brush(BrushMessage::Kind(BrushKind::Smooth)));
        assert_ne!(app.brush.strength, 0.6, "the fixture sets the strength it opens at");
        update(&mut app, Message::Brush(BrushMessage::Strength(0.6)));
        update(&mut app, Message::Brush(BrushMessage::Kind(BrushKind::Draw)));
        update(&mut app, Message::Brush(BrushMessage::Strength(0.33)));
        set(&mut app, StudioMessage::ActionsChosen(Actions { smooth: 0.5, ..nothing }));
        assert_eq!(app.brush.kind, BrushKind::Smooth);
        assert_eq!(app.brush.strength, 0.6, "a brush of Smooth's family, at another strength");
        assert_eq!(app.live_brush_name(), "SMOOTH, CHANGED");
        // A brush of Smooth's family has no opposite, as Smooth has none.
        app.control = true;
        assert_eq!(app.stroke_direction(), BrushDirection::Add);
        set(&mut app, StudioMessage::ActionsChosen(Actions { push: 0.5, smooth: 0.5, ..nothing }));
        assert_eq!(app.brush.kind, BrushKind::Draw);
        assert_eq!(app.stroke_direction(), BrushDirection::Subtract);
        assert_eq!(app.brush.strength, 0.33);
        // Amounts out of range are brought into it on the way in.
        set(
            &mut app,
            StudioMessage::ActionsChosen(Actions { push: 9.0, pinch: f32::NAN, ..nothing }),
        );
        assert_eq!((app.brush.kind, app.studio.custom), (BrushKind::Draw, None));
    }

    /// Ctrl turns round the brush in hand by what it is made of, and its
    /// ring goes red only where it does (issue 440). A pinch alone is
    /// turned into a spread; a pinch that also smooths goes by Pinch and is
    /// the same stroke with Ctrl held, and its ring says so.
    ///
    /// Before it the ring of the second went red, and the stroke was the
    /// same.
    #[test]
    fn ctrl_turns_round_what_says_it_does() {
        let nothing = Actions::default();
        for (actions, turns) in [
            (Actions { pinch: 0.8, ..nothing }, true),
            (Actions { gather: 0.8, ..nothing }, true),
            (Actions { pinch: 0.8, smooth: 0.4, ..nothing }, false),
            (Actions { gather: 0.8, smooth: 0.4, ..nothing }, false),
            (Actions { smooth: 0.8, ..nothing }, false),
            (Actions { push: 0.4, pinch: 0.8, ..nothing }, true),
        ] {
            let stroked = |control: bool| {
                let mut app = app();
                // Something to pinch and to smooth.
                stroke(&mut app);
                set(&mut app, StudioMessage::ActionsChosen(actions));
                assert_eq!(app.studio.custom.unwrap_or(actions), actions);
                let held = PointerEvent::Modifiers { shift: false, control, alt: false };
                update(&mut app, Message::Pointer(held));
                let turned = app.stroke_direction() == BrushDirection::Subtract;
                assert_eq!(turned, control && turns, "{actions:?}, Ctrl held {control}");
                stroke(&mut app);
                super::super::test_support::digest(&app)
            };
            assert_eq!(stroked(true) != stroked(false), turns, "{actions:?}");
        }
    }

    /// How far the surface has moved from the fresh ball's at a point
    /// `above` millimetres up the viewport from the middle of the stroke.
    fn shift_beside_the_stroke(app: &Hani, above: f32) -> f32 {
        let fresh = self::app();
        let toward_camera = (fresh.camera.eye() - Vec3::ZERO).normalize();
        let up = fresh.camera.up().normalize();
        let on_the_surface = (toward_camera * super::super::MODEL_RADIUS_MM + up * above)
            .normalize()
            * super::super::MODEL_RADIUS_MM;
        let volume = app.doc.active_volume();
        -volume.sample_world(on_the_surface) * volume.voxel_size()
    }

    /// The profile is the cross-section of the stroke: with a flat middle
    /// the stroke is as tall most of the way to its rim as it is at its
    /// middle, where the classic brush has fallen well away; the ball's
    /// cross-section is a setting beside upstream's four curves and is put
    /// away by choosing one of them; and a classic brush chosen has a
    /// classic profile.
    #[test]
    fn the_profile_is_the_cross_section_of_the_stroke() {
        let section = |configure: &dyn Fn(&mut Hani)| {
            let mut app = app();
            update(&mut app, Message::Brush(BrushMessage::Radius(4.0)));
            configure(&mut app);
            stroke(&mut app);
            (shift_under_the_stroke(&app), shift_beside_the_stroke(&app, 2.0))
        };
        // The probe beside the stroke is half the brush's radius from the
        // press, and the stroke runs on from the press, so even a stroke
        // flat right across is a little lower there: the later stamps are
        // further from it than from the middle. Measured: the classic
        // brush is 0.46 as tall there as at its middle, and with seven
        // tenths of it flat, 0.83.
        let (middle, beside) = section(&|_| {});
        assert!(middle > 0.05, "the classic Draw control raised only {middle} mm");
        assert!(
            beside < middle * 0.6,
            "the classic brush had not fallen away at the probe: {beside} mm against {middle} mm"
        );
        let (flat_middle, flat_beside) =
            section(&|app| set(app, StudioMessage::PlateauChanged(0.7)));
        assert!(
            flat_beside > flat_middle * 0.75,
            "half way out a stroke with a flat middle rose {flat_beside} mm against {flat_middle}"
        );
        let (_, round_beside) = section(&|app| set(app, StudioMessage::RoundChosen));
        assert!(round_beside > beside, "a ball's cross-section is fuller than the smooth curve's");

        let mut app = app();
        set(&mut app, StudioMessage::RoundChosen);
        assert_eq!(app.profile_in_hand().shape, Shape::Round);
        assert_eq!(palettes(&app).as_deref(), Some("Bead"));
        update(&mut app, Message::Brush(BrushMessage::Falloff(hani_core::FalloffCurve::Sharp)));
        assert_eq!(app.profile_in_hand().shape, Shape::Sharp);
        set(&mut app, StudioMessage::RoundChosen);
        set(&mut app, StudioMessage::PlateauChanged(0.5));
        update(&mut app, Message::Brush(BrushMessage::Kind(BrushKind::Clay)));
        assert_eq!(
            app.profile_in_hand(),
            Profile::of(hani_core::FalloffCurve::Sharp),
            "a classic brush chosen kept a profile no classic brush has"
        );
    }

    /// The brush in hand is kept under the name typed, comes back as it
    /// was, is replaced by the same name used again, and can be forgotten.
    #[test]
    fn the_brush_in_hand_is_kept_under_a_name_and_comes_back() {
        let mut app = app();
        assert_eq!(app.studio.presets, Presets::default(), "the fixture starts with brushes kept");
        let came = app.studio.presets.palette().len();
        // The actions first: they make it a brush of Inflate's family, with
        // Inflate's own numbers (issue 578), which are then set.
        let puff = Actions { inflate: 0.75, smooth: 0.25, ..Actions::default() };
        set(&mut app, StudioMessage::ActionsChosen(puff));
        update(&mut app, Message::Brush(BrushMessage::Radius(4.5)));
        update(&mut app, Message::Brush(BrushMessage::Strength(0.4)));
        update(&mut app, Message::Brush(BrushMessage::Falloff(hani_core::FalloffCurve::Sharp)));
        set(&mut app, StudioMessage::PlateauChanged(0.2));
        set(&mut app, StudioMessage::LazyChanged(25.0));
        set(&mut app, StudioMessage::SizeFromPressureChanged(0.7));
        assert_eq!(lit(&app), None, "a brush nobody kept is lit on the palette");

        // With no name there is nothing to keep it under.
        set(&mut app, StudioMessage::PresetSaved);
        assert_eq!(app.status, "give the brush a name first");
        set(&mut app, StudioMessage::PresetNamed(" = # ".to_string()));
        set(&mut app, StudioMessage::PresetSaved);
        assert_eq!(app.studio.presets.list.len(), 0, "a brush was kept with no name");

        // What is typed is kept as typed, up to a length: a held key does
        // not grow the box for ever.
        set(&mut app, StudioMessage::PresetNamed("x".repeat(1000)));
        assert_eq!(app.studio.preset_name.len(), 4 * super::super::presets::LONGEST_NAME);
        set(&mut app, StudioMessage::PresetNamed("  Puff = up \n".to_string()));
        drop(app.palette_blocks());
        set(&mut app, StudioMessage::PresetSaved);
        assert_eq!(app.studio.presets.list.len(), 1);
        assert_eq!(app.status, "brush kept: Puff up");
        assert_eq!(app.studio.preset_name, "", "the name was left in the box");
        // It is on the palette after the ones that came, and is lit.
        assert_eq!(preset_called(&app, "Puff up"), came);
        assert_eq!(lit(&app).as_deref(), Some("Puff up"));
        assert_eq!(app.live_brush_name(), "PUFF UP");

        // Away to another brush altogether, and back.
        choose(&mut app, "Rivets");
        assert!(app.studio.stamp_on && app.studio.custom.is_none());
        choose(&mut app, "Puff up");
        assert_eq!((app.brush.kind, app.studio.custom), (BrushKind::Inflate, Some(puff)));
        assert_eq!((app.brush.radius, app.brush.strength), (4.5, 0.4));
        assert_eq!(app.brush.falloff, hani_core::FalloffCurve::Sharp);
        assert_eq!(app.studio.plateau, 0.2);
        assert_eq!((app.studio.lazy_px, app.studio.size_from_pressure), (25.0, 0.7));
        assert!(!app.studio.stamp_on);

        // Changed and saved, it is the same brush.
        update(&mut app, Message::Brush(BrushMessage::Radius(2.0)));
        update(&mut app, Message::Keep(crate::message::KeepMessage::Save));
        assert_eq!(app.status, "brush saved: Puff up");
        assert_eq!(app.studio.presets.list.len(), 1);
        assert_eq!(kept(&app, "Puff up").size_mm, Some(2.0));

        // Forgotten, and only it.
        set(&mut app, StudioMessage::PresetRemoved(came));
        assert_eq!(app.status, "brush forgotten: Puff up");
        assert_eq!(app.studio.presets, Presets::default());
        set(&mut app, StudioMessage::PresetRemoved(came));
        assert_eq!(app.studio.presets, Presets::default());
        assert_eq!(app.studio.presets.palette().len(), came, "a brush that came was removed");

        // There is room for only so many, and the one too many is refused
        // out loud.
        for index in 0..super::super::presets::MAX_PRESETS + 1 {
            set(&mut app, StudioMessage::PresetNamed(format!("p{index}")));
            set(&mut app, StudioMessage::PresetSaved);
        }
        assert_eq!(app.studio.presets.list.len(), super::super::presets::MAX_PRESETS);
        assert_eq!(app.status, "no room for another brush: forget one first");
        drop(app.palette_blocks());
    }

    /// A brush that came with the application cannot be forgotten. One
    /// saved over it stands where it stood, is marked as the user's,
    /// and forgetting that puts the first back.
    #[test]
    fn a_brush_that_came_can_be_changed_and_put_back_and_not_forgotten() {
        let mut app = app();
        let came = app.studio.presets.palette().len();
        let clay = preset_called(&app, "Clay");
        set(&mut app, StudioMessage::PresetRemoved(clay));
        assert_eq!(app.status, "Clay comes with the application, and stays");
        assert_eq!(app.studio.presets.palette().len(), came);

        // Clay as this user likes it: bigger, harder, and led.
        choose(&mut app, "Clay");
        update(&mut app, Message::Brush(BrushMessage::Radius(5.0)));
        update(&mut app, Message::Brush(BrushMessage::Strength(0.5)));
        set(&mut app, StudioMessage::LazyChanged(10.0));
        update(&mut app, Message::Keep(crate::message::KeepMessage::Save));
        assert_eq!(app.status, "brush saved: Clay");
        let palette = app.studio.presets.palette();
        assert_eq!(palette.len(), came, "the changed brush is on the palette twice");
        assert_eq!(palette[clay].1, Place::Changed);
        assert_eq!(palette[clay].0, kept(&app, "Clay"));
        drop(palette);

        choose(&mut app, "Draw");
        choose(&mut app, "Clay");
        assert_eq!((app.brush.radius, app.brush.strength, app.studio.lazy_px), (5.0, 0.5, 10.0));
        // Upstream's own button is still upstream's Clay, at the strength
        // Clay was last used at and with nothing of the studio's.
        update(&mut app, Message::Brush(BrushMessage::Kind(BrushKind::Draw)));
        update(&mut app, Message::Brush(BrushMessage::Kind(BrushKind::Clay)));
        assert_eq!(app.brush.kind, BrushKind::Clay);
        drop(app.palette_blocks());

        choose(&mut app, "Clay");
        set(&mut app, StudioMessage::PresetRemoved(clay));
        assert_eq!(app.status, "Clay is back as it came");
        assert_eq!(app.studio.presets, Presets::default());
        let palette = app.studio.presets.palette();
        assert_eq!((palette.len(), palette[clay].1), (came, Place::Core));
    }

    /// With the mask tool up the strength in hand is the mask's. A brush
    /// taken then does not change it, and a brush kept then does not keep
    /// it: both mean the brush's own.
    #[test]
    fn a_brush_and_the_mask_tool_keep_their_strengths_apart() {
        let mut app = app();
        update(&mut app, Message::ToolChanged(super::super::Tool::Mask));
        let masks = app.brush.strength;
        assert_ne!(masks, 0.3, "the fixture cannot tell the two strengths apart");
        choose(&mut app, "Fine crease");
        assert_eq!(app.brush.strength, masks, "the brush's strength became the mask's");

        set(&mut app, StudioMessage::PresetNamed("Kept under the mask".to_string()));
        set(&mut app, StudioMessage::PresetSaved);
        let held = kept(&app, "Kept under the mask");
        assert_eq!((held.kind, held.strength), (BrushKind::Draw, Some(0.3)));

        // Changing what the brush does under the mask leaves the mask's
        // strength the mask's too. The brush becomes one of Flatten's
        // family, with Flatten's own strength, and Draw keeps its own
        // (issue 578).
        let flattens = app.own(super::super::tool_own::Owner::Brush(BrushKind::Flatten)).strength;
        assert_ne!(flattens, 0.3, "the fixture cannot tell Draw's strength from Flatten's");
        set(
            &mut app,
            StudioMessage::ActionsChosen(Actions { smooth: 1.0, level: 0.5, ..Actions::default() }),
        );
        assert_eq!(app.brush.kind, BrushKind::Flatten);
        assert_eq!(app.brush.strength, masks);

        // The mask put down, the brush is the one in hand, with its own.
        update(&mut app, Message::ToolChanged(super::super::Tool::Mask));
        assert_eq!(app.brush.kind, BrushKind::Flatten);
        assert_eq!(app.brush.strength, flattens);
        update(&mut app, Message::Brush(BrushMessage::Kind(BrushKind::Draw)));
        assert_eq!(app.brush.strength, 0.3, "Draw's own strength lost");

        // A strength typed into a field goes to the brush in hand, and to
        // its slot only when the brush is next changed. A brush kept before
        // then keeps the one in hand. The field sends what its slider does,
        // through `FieldMessage::Set`: see `ui.rs`.
        update(
            &mut app,
            Message::Field(FieldMessage::Set(
                "brush.strength".into(),
                Box::new(Message::Brush(BrushMessage::Strength(0.5))),
                crate::ui::Release::Nothing,
            )),
        );
        assert_eq!(app.brush.strength, 0.5);
        set(&mut app, StudioMessage::PresetNamed("Typed".to_string()));
        set(&mut app, StudioMessage::PresetSaved);
        assert_eq!(kept(&app, "Typed").strength, Some(0.5));
    }

    /// A brush bigger than this document's brush may be is brought down
    /// to what it may be, and a stamp with a picture of the user's own
    /// takes up the stamp with whichever picture is in hand.
    #[test]
    fn a_brush_is_fitted_to_the_document_and_the_picture_in_hand() {
        let mut app = app();
        assert!(app.studio.presets.put(Preset { size_mm: Some(100.0), ..Preset::plain("Huge") }));
        assert!(app.max_radius() < 100.0, "the fixture's brush may be as big as the preset");
        choose(&mut app, "Huge");
        assert_eq!(app.brush.radius, app.max_radius());

        let mine = LoadedStamp {
            name: "mine.png".to_string(),
            alpha: Arc::new(Alpha::built_in(BuiltIn::Star)),
            own: None,
        };
        set(&mut app, StudioMessage::StampImageLoaded(Some(Ok(mine))));
        set(&mut app, StudioMessage::StampToggled(true));
        set(&mut app, StudioMessage::StampHeightChanged(0.8));
        set(&mut app, StudioMessage::PresetNamed("Mine".to_string()));
        set(&mut app, StudioMessage::PresetSaved);
        assert_eq!(kept(&app, "Mine").stamp, Some((StampOf::InHand, 0.8)));

        choose(&mut app, "Huge");
        assert!(!app.studio.stamp_on);

        // A row is a row of stamps. With the stamp put away, the spacing
        // it was last given is not part of the brush in hand.
        set(&mut app, StudioMessage::StampAlongChanged(2.0));
        set(&mut app, StudioMessage::PresetNamed("No stamp".to_string()));
        set(&mut app, StudioMessage::PresetSaved);
        assert_eq!(kept(&app, "No stamp").along, 0.0);
        set(&mut app, StudioMessage::StampAlongChanged(0.0));

        choose(&mut app, "Mine");
        assert!(app.studio.stamp_on);
        assert_eq!(app.studio.stamp_height, 0.8);
        assert_eq!(app.studio.alpha_name, "mine.png", "the picture in hand was put down");
        assert_eq!(app.studio.built_in, None);
    }

    /// A picture of the user's own is kept and listed, and a brush kept
    /// with it names it: taking the brush up takes that picture up again,
    /// whatever is in hand. One the brush names and this machine has not
    /// got leaves the picture in hand and says so. See
    /// `app/brush_pictures.rs`.
    #[test]
    fn a_brush_keeps_its_own_picture_and_takes_it_up_again() {
        let mut app = app();
        let picture = image::DynamicImage::ImageLuma8(image::GrayImage::from_fn(16, 16, |x, _| {
            image::Luma([if x < 8 { 0 } else { 255 }])
        }));
        let mut bytes = Vec::new();
        picture.write_to(&mut std::io::Cursor::new(&mut bytes), image::ImageFormat::Png).unwrap();
        // Held for the session, as in a browser: no directory to keep it in.
        let (name, alpha) = super::super::brush_pictures::take_in("Half lit.png", &bytes)
            .expect("a PNG is a brush picture");
        let loaded = LoadedStamp { name: name.as_str().to_string(), alpha, own: Some(name) };
        set(&mut app, StudioMessage::StampImageLoaded(Some(Ok(loaded))));
        assert_eq!(app.studio.own, vec![name], "the kept picture is not listed");
        assert_eq!(app.studio.own_in_hand, Some(name));
        drop(app.tool_tab(app.desk.now));
        drop(app.stroke_panel());

        set(&mut app, StudioMessage::StampToggled(true));
        set(&mut app, StudioMessage::PresetNamed("Half lit stamp".to_string()));
        set(&mut app, StudioMessage::PresetSaved);
        assert_eq!(
            kept(&app, "Half lit stamp").stamp.map(|(picture, _)| picture),
            Some(StampOf::Own(name))
        );
        // And it says so in its file.
        assert!(kept(&app, "Half lit stamp").line().contains("stamp:Half lit"));

        // Another picture in hand, then the brush again.
        set(&mut app, StudioMessage::StampChosen(BuiltIn::Bar));
        assert_eq!(app.studio.own_in_hand, None);
        choose(&mut app, "Half lit stamp");
        assert_eq!(app.studio.own_in_hand, Some(name), "the brush did not take its picture up");
        assert_eq!(app.studio.built_in, None);
        assert_eq!(app.studio.alpha_name, "Half lit");

        // Chosen from the picker.
        set(&mut app, StudioMessage::StampChosen(BuiltIn::Bar));
        set(&mut app, StudioMessage::OwnPictureChosen(name));
        assert_eq!(app.studio.own_in_hand, Some(name));

        // A brush naming a picture this machine has not got.
        let elsewhere = super::super::maps::MapName::new("From another machine").unwrap();
        assert!(app.studio.presets.put(Preset {
            stamp: Some((StampOf::Own(elsewhere), 0.5)),
            ..Preset::plain("Borrowed")
        }));
        set(&mut app, StudioMessage::StampChosen(BuiltIn::Bar));
        choose(&mut app, "Borrowed");
        assert_eq!(app.studio.built_in, Some(BuiltIn::Bar), "the picture in hand was lost");
        assert!(app.status.contains("no picture called From another machine"), "{}", app.status);
    }

    /// A picture file of its own: `seed` makes it unlike any other test's,
    /// since the library held for the session is the whole suite's.
    fn picture_of(seed: u8) -> Vec<u8> {
        let picture = image::DynamicImage::ImageLuma8(image::GrayImage::from_fn(20, 20, |x, y| {
            image::Luma([(x as u8 ^ seed).wrapping_mul(y as u8 | 1)])
        }));
        let mut bytes = Vec::new();
        picture.write_to(&mut std::io::Cursor::new(&mut bytes), image::ImageFormat::Png).unwrap();
        bytes
    }

    /// A brush file that names a picture takes it up by either of two names
    /// the one picture was taken in under. See `app/library.rs`.
    #[test]
    fn a_brush_takes_its_picture_up_by_either_of_its_names() {
        let bytes = picture_of(0x5a);
        for file in ["Kept once.png", "Kept twice.png"] {
            super::super::brush_pictures::take_in(file, &bytes).expect("a PNG is a picture");
        }

        let mut app = app();
        let presets =
            Presets::of_lines("Once = stamp:Kept once, height:0.6\nTwice = tip:Kept twice\n");
        for brush in presets.list {
            assert!(app.studio.presets.put(brush));
        }
        let name = super::super::maps::MapName::new("Kept once").unwrap();
        set(&mut app, StudioMessage::StampChosen(BuiltIn::Bar));
        choose(&mut app, "Once");
        assert_eq!(app.studio.own_in_hand, Some(name), "the brush did not take its picture up");
        assert_eq!(app.studio.built_in, None);
        assert_eq!(
            *app.studio.alpha,
            super::super::brush_pictures::decode("p.png", &bytes).unwrap()
        );

        // The second name finds the one picture, in hand under the
        // name it is listed under.
        set(&mut app, StudioMessage::StampChosen(BuiltIn::Bar));
        choose(&mut app, "Twice");
        assert_eq!(app.studio.own_in_hand, Some(name));
        assert_eq!(app.studio.alpha_name, "Kept once");
    }

    /// The same picture taken in twice, under two names, is one picture
    /// on the picker, and the second time says which it was.
    #[test]
    fn a_picture_taken_in_twice_shows_once() {
        let mut app = app();
        let bytes = picture_of(0xa5);
        let mut take_in = |file: &str| {
            let (name, alpha) =
                super::super::brush_pictures::take_in(file, &bytes).expect("a PNG is a picture");
            let loaded = LoadedStamp { name: name.as_str().to_string(), alpha, own: Some(name) };
            set(&mut app, StudioMessage::StampImageLoaded(Some(Ok(loaded))));
            name
        };
        let first = take_in("Shown once.png");
        let second = take_in("Shown once again.png");
        assert_eq!(second, first, "the second is not the picture it was");
        assert_eq!(app.studio.own, vec![first], "the picture is listed twice");
        assert_eq!(app.studio.own_in_hand, Some(first));
        assert_eq!(app.status, "stamp image: Shown once");
        drop(app.tool_tab(app.desk.now));
        let kept = super::super::brush_pictures::kept();
        assert_eq!(kept.iter().filter(|name| name.as_str().starts_with("Shown once")).count(), 1);
    }

    /// A drag from the middle of the view out to `pixels` and back, `times`
    /// over, in one stroke: a hand scrubbing.
    fn scrub(app: &mut Hani, pixels: f32, times: usize) {
        press(app);
        for _ in 0..times {
            for step in 1..=8 {
                drag_by(app, pixels * step as f32 / 8.0);
            }
            for step in (0..8).rev() {
                drag_by(app, pixels * step as f32 / 8.0);
            }
        }
        release(app);
    }

    /// With build-up off a stroke lays one layer: as tall as the strength
    /// and the size say, no taller for being scrubbed, and one undo. The
    /// same scrubbing with build-up on is taller for every pass.
    #[test]
    fn a_brush_with_build_up_off_lays_one_layer_however_it_is_scrubbed() {
        let scrubbed = |name: &str, strength: f32, times: usize| {
            let mut app = app();
            choose(&mut app, name);
            update(&mut app, Message::Brush(BrushMessage::Radius(3.0)));
            update(&mut app, Message::Brush(BrushMessage::Strength(strength)));
            scrub(&mut app, 60.0, times);
            app
        };
        let (once, thrice) = (scrubbed("Layer", 0.4, 1), scrubbed("Layer", 0.4, 3));
        assert!(!once.studio.build_up && once.lays_a_layer());
        let (tall, again) = (height_under_the_press(&once), height_under_the_press(&thrice));
        // Strength times the radius times the half of it a layer may be.
        let expected = 0.4 * 3.0 * hani_core::brush::compound::LAYER_DEPTH;
        assert!((tall - expected).abs() < 0.1, "a layer is {tall} mm tall and not {expected}");
        assert!((again - tall).abs() <= 0.02, "scrubbed three times it is {again} mm, not {tall}");
        // Control: the same brush building up is taller each time.
        let (built, more) = (scrubbed("Draw", 0.4, 1), scrubbed("Draw", 0.4, 3));
        let (first, third) = (height_under_the_press(&built), height_under_the_press(&more));
        assert!(third > first + 0.3, "build-up scrubbed: {first} mm, then {third} mm");

        // Clay that does not build on itself is a strip of one thickness.
        let (strip, strips) = (scrubbed("Clay strips", 0.3, 1), scrubbed("Clay strips", 0.3, 3));
        let (thick, still) = (height_under_the_press(&strip), height_under_the_press(&strips));
        assert!(thick > 0.5, "a strip of clay is only {thick} mm thick");
        assert!(
            (still - thick).abs() <= 0.04,
            "scrubbed three times it is {still} mm, not {thick}"
        );
        let (clay, clays) = (scrubbed("Clay", 0.3, 1), scrubbed("Clay", 0.3, 3));
        assert!(
            height_under_the_press(&clays) > height_under_the_press(&clay) + 0.3,
            "clay did not build on itself"
        );

        // One undo, and shift still smooths with a classic Smooth.
        let mut app = scrubbed("Layer", 0.4, 2);
        update(&mut app, Message::Undo);
        assert!(same_field(&app, &self::app()), "a layer was not one undo");
        app.shift = true;
        assert!(!app.lays_a_layer(), "Smooth under shift was taken for a layer");
        stroke(&mut app);
        app.shift = false;

        // Upstream's own button is a brush that builds up.
        update(&mut app, Message::Brush(BrushMessage::Kind(BrushKind::Draw)));
        assert!(app.studio.build_up && !app.lays_a_layer());
    }

    /// The amount of smoothing of a brush that lays one layer smooths, and
    /// is the last thing the brush does: a knob under the stroke comes
    /// down, no further for being scrubbed; a strip of clay is smoother
    /// along its top for it; and a brush that pushes lays a layer that is
    /// smooth over what was rough under it. Asked for by the maintainer on
    /// 2026-12-13: "When using layer instead of build up for sculpt
    /// brushes, the smooth slider appears to have no effect", "Clay strips
    /// is where smoothing seems to work very poorly", and "Smooth for every
    /// brush should be the last step."
    #[test]
    fn the_smooth_amount_of_a_brush_that_lays_a_layer_smooths() {
        // A knob under the press: one dab of a small Layer, half a
        // millimetre tall.
        let knobbed = || {
            let mut app = app();
            choose(&mut app, "Layer");
            update(&mut app, Message::Brush(BrushMessage::Radius(1.25)));
            update(&mut app, Message::Brush(BrushMessage::Strength(0.8)));
            press(&mut app);
            release(&mut app);
            app
        };
        let knob = height_under_the_press(&knobbed());
        assert!((knob - 0.5).abs() < 0.1, "the knob is {knob} mm tall");

        let over = |mut app: Hani, amounts: Actions, strength: f32, times: usize| {
            set(&mut app, StudioMessage::ActionsChosen(amounts));
            set(&mut app, StudioMessage::BuildUpToggled(false));
            update(&mut app, Message::Brush(BrushMessage::Radius(3.0)));
            update(&mut app, Message::Brush(BrushMessage::Strength(strength)));
            assert!(app.lays_a_layer(), "the brush does not lay a layer");
            scrub(&mut app, 60.0, times);
            app
        };
        let nothing = Actions { push: 0.0, ..Actions::default() };
        let smooth = Actions { smooth: 1.0, ..nothing };
        let (once, thrice) = (over(knobbed(), smooth, 0.33, 1), over(knobbed(), smooth, 0.33, 3));
        let (left, again) = (height_under_the_press(&once), height_under_the_press(&thrice));
        // Measured here: 0.08 mm of 0.48, scrubbed or not. One blend toward
        // the six neighbours, which this was, left most of it: 1.78 voxels
        // of 2 on the core's fixture.
        assert!(left < knob * 0.4, "a layer of smoothing left {left} mm of a knob of {knob}");
        assert!(
            (again - left).abs() <= 0.03,
            "scrubbed three times it left {again} mm, not {left}"
        );
        // Less of it at less strength.
        let gentle = height_under_the_press(&over(knobbed(), smooth, 0.08, 1));
        // Measured: 0.36 mm.
        assert!(gentle > left + 0.1 && gentle < knob - 0.05, "at 0.08 it left {gentle} mm");

        // Clay strips, as it comes, with the slider at nothing, at half and
        // at all: the strip is smoother along its length for each, and
        // scrubbed it is the strip it was.
        let uneven = |app: &Hani| {
            let heights = profile(app, ACROSS, 2.0);
            let bends =
                heights.windows(3).map(|three| (three[1] - (three[0] + three[2]) * 0.5).abs());
            bends.sum::<f32>() / (heights.len() - 2) as f32
        };
        let strip = |amount: f32, times: usize| {
            let mut app = knobbed();
            choose(&mut app, "Clay strips");
            assert!(app.lays_a_layer(), "Clay strips does not lay a layer");
            set(
                &mut app,
                StudioMessage::ActionsChosen(Actions { smooth: amount, ..Actions::CLAY }),
            );
            assert!(app.lays_a_layer(), "its smoothing set, Clay strips does not lay a layer");
            update(&mut app, Message::Brush(BrushMessage::Radius(3.0)));
            scrub(&mut app, 60.0, times);
            app
        };
        let (plain, half, all) = (strip(0.0, 1), strip(0.5, 1), strip(1.0, 1));
        assert!(!same_field(&plain, &all), "the slider did nothing to a strip of clay");
        let (rough, less, least) = (uneven(&plain), uneven(&half), uneven(&all));
        // Measured, in steps of the profile's fiftieth of a millimetre:
        // 0.0100 mm uneven, 0.0067 and 0.0039.
        assert!(rough > 0.006, "the strip is only {rough} mm uneven");
        assert!(less < rough * 0.85, "half the smoothing left {less} of {rough} mm");
        assert!(least < rough * 0.6 && least < less, "all of it left {least} of {rough} mm");
        // Still a strip. Measured: 1.52 mm over the knob, 1.32 smoothed,
        // and 1.32 scrubbed three times over.
        let (tall, soft) = (height_under_the_press(&plain), height_under_the_press(&all));
        assert!(soft > tall * 0.7 && soft < tall, "a strip of {tall} mm smoothed is {soft}");
        let scrubbed = height_under_the_press(&strip(1.0, 3));
        assert!((scrubbed - soft).abs() <= 0.05, "scrubbed, a strip of {soft} mm is {scrubbed}");

        // A brush that pushes and smooths lays its layer, rounded as a
        // blur rounds a ridge, and what was rough under it is not rough on
        // top of it.
        let expected = 0.4 * 3.0 * hani_core::brush::compound::LAYER_DEPTH;
        let pushes = Actions { smooth: 1.0, ..Actions::DRAW };
        let layer = height_under_the_press(&over(app(), Actions::DRAW, 0.4, 1));
        assert!((layer - expected).abs() < 0.1, "a layer is {layer} mm tall and not {expected}");
        let rounded = height_under_the_press(&over(app(), pushes, 0.4, 1));
        let on_the_knob = height_under_the_press(&over(knobbed(), Actions::DRAW, 0.4, 1));
        let over_the_knob = height_under_the_press(&over(knobbed(), pushes, 0.4, 1));
        // Measured: a layer of 0.60 mm, 0.46 rounded; 1.06 over the knob,
        // and 0.54 smoothed, where the smoothing made before the push left
        // the knob on top.
        assert!(rounded > layer * 0.6 && rounded < layer, "smoothed, {layer} mm is {rounded}");
        assert!(on_the_knob > layer + 0.3, "a layer over the knob is {on_the_knob} mm");
        assert!(
            (over_the_knob - rounded).abs() < knob * 0.35,
            "smoothed over the knob it is {over_the_knob} mm, and {rounded} on the ball"
        );

        // One undo.
        let mut app = over(knobbed(), smooth, 0.33, 2);
        update(&mut app, Message::Undo);
        assert!(same_field(&app, &knobbed()), "a layer of smoothing was not one undo");
    }

    /// A stroke that lays one layer is aimed at the surface as it was
    /// before the stroke: along the pointer's ray, under what the stroke
    /// has built, and facing the way that surface faced.
    #[test]
    fn a_layer_is_aimed_at_the_surface_as_it_was() {
        let mut app = app();
        let middle = Vec2::new(centre().x, centre().y);
        // Where the ray lands on a ball nobody has touched. (Asked of an
        // application that has had a pointer event, and so knows how big
        // its viewport is: asked of this one, yet to have one, the answer
        // was 20 mm away.)
        let landed = on_the_ball(0.0, ACROSS);
        // A brush that builds up is aimed where the ray lands.
        assert_eq!(app.layer_aim(middle, landed), landed);

        choose(&mut app, "Layer");
        update(&mut app, Message::Brush(BrushMessage::Strength(0.6)));
        press(&mut app);
        drag_by(&mut app, 30.0);
        // Mid stroke: the ray lands on top of the layer, most of a
        // millimetre nearer the camera than the ball was.
        let on_top = app.surface_under(middle).expect("the layer is under the pointer");
        let risen = (on_top - landed).length();
        assert!(risen > 0.5, "the fixture's layer is only {risen} mm tall");
        let aimed = app.layer_aim(middle, on_top);
        assert!((aimed - landed).length() < 0.03, "aimed {} mm off", (aimed - landed).length());
        let volume = app.doc.active_volume();
        assert!(volume.sample_world_before(aimed).abs() < 0.02);
        let faces = app.stamp_facing(aimed);
        assert!(faces.dot(landed.normalize()) > 0.999, "it faces {faces}");
        release(&mut app);
        // The stroke over, the surface as it was is the surface as it is.
        assert_eq!(app.layer_aim(middle, on_top), on_top);
    }

    /// A brush set down in dabs lays separate marks a width or so apart,
    /// and with a picture across its tip each mark is the picture.
    #[test]
    fn a_brush_set_down_in_dabs_lays_separate_marks() {
        let dragged = |configure: &dyn Fn(&mut Hani)| {
            let mut app = app();
            choose(&mut app, "Layer");
            update(&mut app, Message::Brush(BrushMessage::Radius(1.0)));
            update(&mut app, Message::Brush(BrushMessage::Strength(0.6)));
            configure(&mut app);
            press(&mut app);
            for part in 1..=6 {
                drag_by(&mut app, 20.0 * part as f32);
            }
            release(&mut app);
            app
        };
        let length = (on_the_ball(120.0, ACROSS) - on_the_ball(0.0, ACROSS)).length();
        let marks =
            |app: &Hani| runs(&profile(app, ACROSS, length + 2.0), |rise| rise > 0.12).len();

        // As a line: one mark, the length of the drag.
        let line = dragged(&|_| {});
        assert_eq!(line.stroke_spacing(), 0.25);
        assert_eq!(marks(&line), 1, "a line is in pieces");

        // Every width and a half: a mark each 3 mm, with gaps between.
        let dabs = dragged(&|app| set(app, StudioMessage::DabsChanged(1.5)));
        assert_eq!(dabs.stroke_spacing(), 3.0);
        let expected = (length / 3.0).floor() as usize + 1;
        assert!(expected >= 3, "the fixture's drag is only {length} mm");
        assert_eq!(marks(&dabs), expected, "over a drag of {length} mm");
        // Shift is Smooth, which is a line whatever is in hand.
        let mut smoothing = dragged(&|app| set(app, StudioMessage::DabsChanged(1.5)));
        smoothing.shift = true;
        assert_eq!(smoothing.stroke_spacing(), 0.25);

        // With a picture across the tip, a dab is the picture: a bar
        // across the stroke is narrower along it than the brush is.
        let wide = |app: &Hani| {
            let found = runs(&profile(app, ACROSS, length + 2.0), |rise| rise > 0.12);
            found.iter().map(|(from, to)| to - from).fold(0.0_f32, f32::max)
        };
        let bars = dragged(&|app| {
            set(app, StudioMessage::DabsChanged(1.5));
            set(app, StudioMessage::StampChosen(BuiltIn::Bar));
            set(app, StudioMessage::TipToggled(true));
        });
        assert_eq!(marks(&bars), expected);
        assert!(
            wide(&bars) < wide(&dabs) * 0.7,
            "a bar is {} mm along the stroke and a plain dab {}",
            wide(&bars),
            wide(&dabs)
        );
        // And Stitches on the palette is that brush.
        let mut app = app();
        choose(&mut app, "Stitches");
        assert!(app.studio.tip_on && !app.studio.build_up && !app.studio.stamp_on);
        assert_eq!((app.studio.built_in, app.studio.dabs), (Some(BuiltIn::Bar), 1.0));

        // Dabs are clamped as a row's spacing is, and nothing is a line.
        set(&mut app, StudioMessage::DabsChanged(99.0));
        assert_eq!(app.studio.dabs, ALONG_SPEC.most());
        set(&mut app, StudioMessage::DabsChanged(0.1));
        assert_eq!(app.studio.dabs, ALONG_SPEC.least());
        for nothing in [0.0, -1.0, f32::NAN] {
            set(&mut app, StudioMessage::DabsChanged(nothing));
            assert_eq!(app.studio.dabs, 0.0);
        }
    }

    /// A picture across the tip shapes what a stroke does: less of the
    /// surface is moved than with a plain tip, which picture it is matters,
    /// taking it off is the plain brush again, and Smooth under shift does
    /// not have it.
    #[test]
    fn a_picture_across_the_tip_shapes_the_stroke() {
        let stroked = |picture: Option<BuiltIn>| {
            let mut app = app();
            update(&mut app, Message::Brush(BrushMessage::Strength(0.6)));
            if let Some(picture) = picture {
                set(&mut app, StudioMessage::StampChosen(picture));
                set(&mut app, StudioMessage::TipToggled(true));
            }
            stroke(&mut app);
            app
        };
        let (plain, bar, star) =
            (stroked(None), stroked(Some(BuiltIn::Bar)), stroked(Some(BuiltIn::Star)));
        let (all, some) = (moved_voxels(&plain), moved_voxels(&bar));
        assert!(some > 100 && some < all * 9 / 10, "a bar moved {some} voxels, a plain tip {all}");
        assert!(!same_field(&bar, &star), "which picture is across the tip made no difference");

        let mut app = app();
        update(&mut app, Message::Brush(BrushMessage::Strength(0.6)));
        set(&mut app, StudioMessage::StampChosen(BuiltIn::Bar));
        set(&mut app, StudioMessage::TipToggled(true));
        assert_eq!(app.live_brush_name(), "DRAW, CHANGED");
        set(&mut app, StudioMessage::TipToggled(false));
        stroke(&mut app);
        assert!(same_field(&app, &plain), "with the picture taken off it is not the plain brush");

        // The stamp and a tip are two uses of the one picture in hand,
        // and taking up either puts the other away.
        set(&mut app, StudioMessage::TipToggled(true));
        set(&mut app, StudioMessage::StampToggled(true));
        assert!(app.studio.stamp_on && !app.studio.tip_on);
        set(&mut app, StudioMessage::TipToggled(true));
        assert!(!app.studio.stamp_on && app.studio.tip_on);
        // And a classic brush chosen has a plain tip.
        update(&mut app, Message::Brush(BrushMessage::Kind(BrushKind::Clay)));
        assert!(!app.studio.tip_on);

        // Shift smooths with a plain Smooth, tip or no tip.
        let smoothed = |tipped: bool| {
            let mut app = stroked(None);
            set(&mut app, StudioMessage::TipToggled(tipped));
            app.shift = true;
            stroke(&mut app);
            app
        };
        assert!(same_field(&smoothed(true), &smoothed(false)), "the tip was on Smooth under shift");
        drop(app.tool_tab(app.desk.now));
    }

    /// `b` brings the palette of brushes up at the pointer. Choosing a
    /// brush there takes it up and puts the palette away; so does `b`
    /// again, Escape, and a press anywhere else, which is then not a
    /// stroke.
    #[test]
    fn the_palette_comes_to_the_pointer_and_goes_when_it_has_been_used() {
        let toggle = Message::Studio(StudioMessage::PaletteToggled);
        for key in ["p", "P"] {
            let means = crate::viewport::shortcut(key, false, key == "B", false);
            assert!(
                matches!(means, Some(Message::Studio(StudioMessage::PaletteToggled))),
                "{key} means {means:?}"
            );
        }

        let mut app = app();
        assert!(app.palette_popup().is_none());
        // The pointer over the view: the palette is up where it is.
        let at = iced::Vector::new(300.0, 200.0);
        update(&mut app, Message::Pointer(PointerEvent::Moved { position: at, size: SIZE }));
        update(&mut app, toggle.clone());
        assert_eq!(app.menu, Some(OpenMenu::Palette(Vec2::new(300.0, 200.0))));
        assert!(app.palette_popup().is_some());
        drop(app.view());

        // A brush chosen is the brush in hand, and the palette is away.
        choose(&mut app, "Crease");
        assert_eq!(app.studio.custom, Some(Actions::CREASE));
        assert_eq!(app.menu, None);

        // Up and down again by its own key.
        update(&mut app, toggle.clone());
        update(&mut app, toggle.clone());
        assert_eq!(app.menu, None);

        // Escape.
        update(&mut app, toggle.clone());
        escape(&mut app);
        assert_eq!(app.menu, None);

        // A press anywhere else puts it away and is not a stroke.
        update(&mut app, toggle.clone());
        press(&mut app);
        release(&mut app);
        assert_eq!(app.menu, None);
        assert!(same_field(&app, &self::app()), "the press that put the palette away sculpted");
        // The next press is a stroke again.
        stroke(&mut app);
        assert!(!same_field(&app, &self::app()));

        // With the pointer off the view, on the panel's own button for it,
        // the palette comes up in the middle of the view.
        let off = iced::Vector::new(SIZE.x + 120.0, 40.0);
        update(&mut app, Message::Pointer(PointerEvent::Moved { position: off, size: SIZE }));
        update(&mut app, toggle);
        assert_eq!(app.menu, Some(OpenMenu::Palette(Vec2::new(SIZE.x / 2.0, SIZE.y / 2.0))));
    }

    /// Brush files taken in are brushes kept: every brush of every file,
    /// a pack's among them, with a file that is no brush said and not
    /// fatal. One whose name is taken: `keeping/import_tests.rs`.
    #[test]
    fn brush_files_are_taken_in() {
        let mut app = app();
        let came = app.studio.presets.palette().len();
        let read = vec![
            Ok(("one.brush".to_string(), "format = 1\nGouge = push:-1, size:2\n".to_string())),
            Ok((
                "pack.brush".to_string(),
                "format = 1\nKnurl = tip:Star, dabs:1\nStep = plateau:0.5\n".into(),
            )),
            Ok(("notes.brush".to_string(), "nothing to see\n".to_string())),
            Err("gone.brush: no such file".to_string()),
        ];
        set(&mut app, StudioMessage::BrushImported(Some(read)));
        assert_eq!(app.studio.presets.list.len(), 3);
        assert_eq!(app.studio.presets.palette().len(), came + 3);
        assert!(app.status.starts_with("imported 3: Gouge, Knurl, Step; but "), "{}", app.status);
        assert!(
            app.status.ends_with("notes.brush does not begin with format = 1"),
            "{}",
            app.status
        );
        choose(&mut app, "Gouge");
        assert_eq!(app.studio.custom.map(|actions| actions.push), Some(-1.0));
        assert_eq!(app.brush.radius, 2.0);
        drop(app.palette_blocks());

        // Nothing picked, and nothing in what was picked.
        let status = app.status.clone();
        set(&mut app, StudioMessage::BrushImported(None));
        assert_eq!(app.status, status);
        set(&mut app, StudioMessage::BrushImported(Some(vec![Err("x: unreadable".to_string())])));
        assert_eq!(app.status, "no brush imported: x: unreadable");
        set(&mut app, StudioMessage::BrushImported(Some(Vec::new())));
        assert_eq!(app.status, "no brush imported");

        // A picked file is taken by its name and its text, by its bytes
        // and never a path, so that a browser, whose files have none, reads
        // it; one too big to be a brush is refused as the picker refuses
        // it, and one that is not text is refused under its name.
        let mine = crate::files::Picked {
            name: "mine.brush".into(),
            bytes: b"Mine = brush:Clay\n".to_vec(),
        };
        assert_eq!(brush_text(Ok(mine)), Ok(("mine.brush".into(), "Mine = brush:Clay\n".into())));
        let big =
            crate::files::within("big.brush", MOST_BRUSH_FILE + 1, MOST_BRUSH_FILE, "a brush file");
        assert_eq!(
            brush_text(Err(big.unwrap_err())),
            Err("big.brush is 262,145 bytes, over the 262,144 bytes a brush file may be".into())
        );
        let binary =
            crate::files::Picked { name: "odd.brush".into(), bytes: vec![0xff, 0xfe, 0x00] };
        assert_eq!(brush_text(Ok(binary)), Err("odd.brush: it is not text".into()));
    }
}
