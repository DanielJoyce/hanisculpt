// SPDX-License-Identifier: AGPL-3.0-only

//! Reference pictures on the front, side and top planes, and the floor.
//!
//! The pictures themselves, and where they stand, are the document's: they
//! are `hani_core::reference::References`, saved in the `.hani` file with
//! the sculpt. What is here is the panel that places them, the decoding of a
//! picture's bytes into texels for the renderer, and the floor's grid, which
//! is overlay geometry like a mirror plane's.
//!
//! The renderer draws the pictures in a pass of their own before the
//! sculpt's, so the model is always drawn over them. See
//! `hani-gpu/src/reference.rs`.

use crate::ui::Spec;
use std::sync::Arc;

use glam::Vec3;
use hani_core::reference::{Plane, Reference, References};
use hani_gpu::{MOST_PIXELS_ACROSS, OverlayBatch, ReferencePicture, ReferenceQuad};
use iced::widget::{column, row, text};
use iced::{Element, Task};

use super::Hani;
use super::status::Status;
use crate::message::Message;
use crate::theme;
use crate::ui::Field;

/// How much of a reference picture shows, how wide it is and where it
/// stands. Its lengths are a model's and not a brush's, and go by halves of
/// a millimetre.
const OPACITY_SPEC: Spec = Spec::percent(0.0..=1.0);
const WIDTH_SPEC: Spec = Spec::millimetres(1.0..=2000.0).step(0.5, 1);
const PLACE_SPEC: Spec = Spec::millimetres(-1000.0..=1000.0).step(0.5, 1);

/// A picture taken in: its name, the file's bytes, and its texels.
pub type Taken = (String, Arc<[u8]>, Arc<ReferencePicture>);

/// What the panel is showing, and the pictures decoded.
#[derive(Debug)]
pub struct ReferencesState {
    /// Which plane the panel is placing.
    pub editing: Plane,
    /// Each plane's picture as texels, decoded from the document's bytes.
    /// Held so a change of placement does not decode again.
    pub(super) decoded: [Option<Arc<ReferencePicture>>; 3],
}

impl Default for ReferencesState {
    fn default() -> Self {
        Self { editing: Plane::Front, decoded: [None, None, None] }
    }
}

/// The bytes of the picture file called `name` as texels, no more than
/// [`MOST_PIXELS_ACROSS`] on a side; or why not, as every refusal of a file
/// is said ([`crate::files::decoded`]).
pub fn decode(name: &str, bytes: &[u8]) -> Result<ReferencePicture, crate::files::Refused> {
    crate::files::decoded(name, bytes, texels)
}

/// A picture decoded as texels, brought down to [`MOST_PIXELS_ACROSS`].
fn texels(picture: image::DynamicImage) -> Result<ReferencePicture, String> {
    let (width, height) = (picture.width(), picture.height());
    if width == 0 || height == 0 {
        return Err("the picture is empty".to_string());
    }
    let longest = width.max(height);
    let picture = if longest > MOST_PIXELS_ACROSS {
        let scale = MOST_PIXELS_ACROSS as f32 / longest as f32;
        let fit = |side: u32| ((side as f32 * scale).round() as u32).clamp(1, MOST_PIXELS_ACROSS);
        picture.resize_exact(fit(width), fit(height), image::imageops::FilterType::Triangle)
    } else {
        picture
    };
    let rgba = picture.into_rgba8();
    Ok(ReferencePicture { width: rgba.width(), height: rgba.height(), rgba: rgba.into_raw() })
}

/// Ask for a picture, read and decode it. `None` when the dialog was
/// dismissed.
async fn take_in(near: crate::last_folder::LastFolder) -> Option<Result<Taken, String>> {
    Some(taken_from(crate::files::pick(near, "Reference picture", crate::files::PICTURE).await?))
}

/// A picture picked, decoded; or why it was not, as the status line says it
/// after "could not read the picture: ".
pub(super) fn taken_from(
    picked: Result<crate::files::Picked, crate::files::Refused>,
) -> Result<Taken, String> {
    let crate::files::Picked { name, bytes } = picked.map_err(|refused| refused.to_string())?;
    let picture = decode(&name, &bytes).map_err(|why| why.to_string())?;
    Ok((name, Arc::from(bytes), Arc::new(picture)))
}

/// A picture's four corners, bottom left first, as seen from the view that
/// faces its plane.
pub fn corners(plane: Plane, reference: &Reference, aspect: f32) -> [Vec3; 4] {
    let (across, up) = plane.across_and_up();
    let middle =
        across * reference.centre[0] + up * reference.centre[1] + plane.normal() * reference.depth;
    let half_across = across * reference.width * 0.5;
    let half_up = up * reference.width / aspect.max(1.0e-3) * 0.5;
    [
        middle - half_across - half_up,
        middle + half_across - half_up,
        middle + half_across + half_up,
        middle - half_across + half_up,
    ]
}

/// A round number of millimetres between floor lines, so that a floor
/// `span` across has between ten and twenty-five of them.
pub fn floor_step(span: f32) -> f32 {
    let rough = (span / 12.0).max(0.1);
    let decade = 10f32.powf(rough.log10().floor());
    [1.0, 2.0, 5.0, 10.0]
        .into_iter()
        .map(|each| each * decade)
        .find(|step| *step >= rough)
        .unwrap_or(10.0 * decade)
}

/// Floor lines' colour: quiet, under the model.
const FLOOR_ALPHA: f32 = 0.22;
/// The two lines through the middle, a little stronger.
const FLOOR_AXIS_ALPHA: f32 = 0.45;

/// What a picture taken in holds: its file's bytes, which are the document's,
/// and its texels once it is decoded.
fn held(file: &[u8], picture: Option<&ReferencePicture>) -> u64 {
    file.len() as u64 + picture.map_or(0, |picture| picture.rgba.len() as u64)
}

/// The reference pictures and the floor.
#[derive(Debug, Clone)]
pub enum ReferenceMessage {
    /// Which plane the panel places.
    Editing(hani_core::reference::Plane),
    /// Ask for a picture for the plane being placed.
    Load,
    /// A picture read for a plane, or why not; `None` when the dialog was
    /// closed.
    Loaded(hani_core::reference::Plane, Option<Result<crate::app::ReferenceTaken, String>>),
    Remove,
    Shown(bool),
    Flipped(bool),
    Opacity(f32),
    /// Millimetres.
    Width(f32),
    Across(f32),
    Up(f32),
    Depth(f32),
    Floor(bool),
}

impl Hani {
    /// What the picture on `plane` holds: its file alone while it is not
    /// decoded, which none is for longer than [`Hani::adopt_references`] takes.
    fn picture_held(&self, plane: Plane) -> u64 {
        let texels = self.reference_view.decoded[plane.index()].as_deref();
        self.references.on(plane).map_or(0, |reference| held(&reference.picture, texels))
    }

    /// What the document's pictures hold: what every door counts beside the
    /// bodies (`app/ceiling.rs`). A hidden one is held as much as a shown one.
    pub(super) fn pictures_held(&self) -> u64 {
        Plane::ALL.into_iter().map(|plane| self.picture_held(plane)).sum()
    }

    /// The references section of the panel.
    pub(super) fn references_panel(&self) -> Element<'_, Message> {
        let references = &self.references;
        let plane = self.reference_view.editing;
        let floor = iced::widget::checkbox(references.floor)
            .label("Floor")
            .on_toggle(|on| Message::Reference(ReferenceMessage::Floor(on)))
            .text_size(theme::LABEL_SIZE);
        let planes = crate::ui::segmented_tips(
            Plane::ALL.map(|each| (each, each.label(), super::tips::reference_plane(each))),
            plane,
            |each| Message::Reference(ReferenceMessage::Editing(each)),
        );
        let mut block = column![floor, planes].spacing(theme::S2);
        let Some(reference) = references.on(plane) else {
            return block
                .push(crate::ui::button_secondary(
                    "Load picture…",
                    Some(Message::Reference(ReferenceMessage::Load)),
                ))
                .into();
        };
        let field = |name| Field::of(name, plane as u64);
        let send = |make: fn(f32) -> ReferenceMessage| move |value| Message::Reference(make(value));
        block = block
            .push(text(reference.name.clone()).size(theme::LABEL_SIZE).color(theme::TEXT_DIM))
            .push(
                row![
                    iced::widget::checkbox(reference.shown)
                        .label("Shown")
                        .on_toggle(|on| Message::Reference(ReferenceMessage::Shown(on)))
                        .text_size(theme::LABEL_SIZE),
                    iced::widget::checkbox(reference.flipped)
                        .label("Flip")
                        .on_toggle(|on| Message::Reference(ReferenceMessage::Flipped(on)))
                        .text_size(theme::LABEL_SIZE),
                ]
                .spacing(theme::S3),
            )
            .push(crate::ui::number(
                &self.drafts,
                field("reference.opacity"),
                "Opacity",
                reference.opacity,
                OPACITY_SPEC,
                send(ReferenceMessage::Opacity),
            ))
            .push(crate::ui::number(
                &self.drafts,
                field("reference.width"),
                "Width",
                reference.width,
                WIDTH_SPEC,
                send(ReferenceMessage::Width),
            ))
            .push(crate::ui::number(
                &self.drafts,
                field("reference.across"),
                "Across",
                reference.centre[0],
                PLACE_SPEC,
                send(ReferenceMessage::Across),
            ))
            .push(crate::ui::number(
                &self.drafts,
                field("reference.up"),
                "Up",
                reference.centre[1],
                PLACE_SPEC,
                send(ReferenceMessage::Up),
            ))
            .push(crate::ui::number(
                &self.drafts,
                field("reference.depth"),
                "Depth",
                reference.depth,
                PLACE_SPEC,
                send(ReferenceMessage::Depth),
            ))
            .push(
                row![
                    crate::ui::button_secondary(
                        "Replace…",
                        Some(Message::Reference(ReferenceMessage::Load))
                    ),
                    crate::ui::button_secondary(
                        "Remove",
                        Some(Message::Reference(ReferenceMessage::Remove))
                    ),
                ]
                .spacing(theme::S2),
            );
        block.into()
    }

    pub(super) fn reference_changed(&mut self, message: ReferenceMessage) -> Task<Message> {
        let plane = self.reference_view.editing;
        match message {
            ReferenceMessage::Editing(each) => {
                self.reference_view.editing = each;
                return Task::none();
            }
            ReferenceMessage::Floor(on) => {
                self.references.floor = on;
                self.unsaved = true;
                self.refresh_overlay();
                return Task::none();
            }
            ReferenceMessage::Load => {
                return Task::perform(take_in(self.last_folder.clone()), move |taken| {
                    Message::Reference(ReferenceMessage::Loaded(plane, taken))
                });
            }
            ReferenceMessage::Loaded(onto, taken) => {
                match taken {
                    None => {}
                    Some(Err(error)) => {
                        self.status =
                            Status::refused(format!("could not read the picture: {error}"))
                    }
                    Some(Ok((name, bytes, picture))) => {
                        self.place_reference(onto, name, bytes, picture);
                        self.reference_view.editing = onto;
                    }
                }
                return Task::none();
            }
            ReferenceMessage::Remove => {
                self.references.planes[plane.index()] = None;
                self.reference_view.decoded[plane.index()] = None;
                self.shared.set_reference_picture(plane.index(), None);
                self.status =
                    Status::told(format!("removed the {} picture", plane.label().to_lowercase()));
            }
            other => {
                let Some(reference) = self.references.on_mut(plane) else {
                    return Task::none();
                };
                match other {
                    ReferenceMessage::Shown(on) => reference.shown = on,
                    ReferenceMessage::Flipped(on) => reference.flipped = on,
                    ReferenceMessage::Opacity(value) => {
                        reference.opacity = OPACITY_SPEC.held(value)
                    }
                    ReferenceMessage::Width(value) => reference.width = WIDTH_SPEC.held(value),
                    ReferenceMessage::Across(value) => reference.centre[0] = PLACE_SPEC.held(value),
                    ReferenceMessage::Up(value) => reference.centre[1] = PLACE_SPEC.held(value),
                    ReferenceMessage::Depth(value) => reference.depth = PLACE_SPEC.held(value),
                    _ => {}
                }
            }
        }
        self.unsaved = true;
        self.publish_reference_quads();
        Task::none()
    }

    /// A picture newly taken in, set on its plane: as tall as the model,
    /// centred on it, and standing just behind it as the plane's view sees.
    /// Refused where the memory ceiling has no room for it, in place of the
    /// one it would replace.
    fn place_reference(
        &mut self,
        plane: Plane,
        name: String,
        bytes: Arc<[u8]>,
        picture: Arc<ReferencePicture>,
    ) {
        let growth = held(&bytes, Some(&picture)).saturating_sub(self.picture_held(plane));
        if let Some(past) = self.room().past_the_ceiling(growth) {
            let what = format!("the picture {}", crate::files::shown(&name));
            self.status = Status::refused(super::ceiling::past_words(&what, past));
            return;
        }
        self.make_room_to_change(growth);
        let aspect = picture.width as f32 / picture.height as f32;
        let (low, high) = self
            .doc
            .world_bounds()
            .unwrap_or((Vec3::splat(-super::MODEL_RADIUS_MM), Vec3::splat(super::MODEL_RADIUS_MM)));
        let (across, up) = plane.across_and_up();
        let middle = (low + high) * 0.5;
        let size = high - low;
        let tall = size.dot(up.abs()).max(1.0) * 1.2;
        let axis = plane.normal_axis();
        let behind = low[axis] - size.max_element() * 0.1;
        let mut reference = Reference::new(name.clone(), bytes, behind, tall * aspect);
        reference.centre = [middle.dot(across), middle.dot(up)];
        self.references.planes[plane.index()] = Some(reference);
        self.shared.set_reference_picture(plane.index(), Some(picture.clone()));
        self.reference_view.decoded[plane.index()] = Some(picture);
        self.unsaved = true;
        let (name, plane) = (crate::files::shown(&name), plane.label().to_lowercase());
        self.status = Status::told(format!("{name} on the {plane} plane"));
        self.publish_reference_quads();
    }

    /// Take a document's references as they were read: decode every picture
    /// and hand it to the renderer. A picture that will not decode is
    /// dropped, and the status says so.
    pub(super) fn adopt_references(&mut self, references: References) {
        self.references = references;
        let mut unreadable = Vec::new();
        for plane in Plane::ALL {
            let decoded = self.references.on(plane).and_then(|reference| {
                match decode(&reference.name, &reference.picture) {
                    Ok(picture) => Some(Arc::new(picture)),
                    Err(_) => {
                        unreadable.push(crate::files::shown(&reference.name));
                        None
                    }
                }
            });
            if decoded.is_none() {
                self.references.planes[plane.index()] = None;
            }
            self.reference_view.decoded[plane.index()] = decoded;
        }
        self.send_the_references();
        if !unreadable.is_empty() {
            self.status =
                Status::refused(format!("could not read the reference {}", unreadable.join(", ")));
        }
        self.publish_reference_quads();
        self.refresh_overlay();
    }

    /// Every plane's picture, to the renderer.
    pub(super) fn send_the_references(&self) {
        for (slot, decoded) in self.reference_view.decoded.iter().enumerate() {
            self.shared.set_reference_picture(slot, decoded.clone());
        }
    }

    /// Where each shown picture is drawn, to the renderer.
    pub(super) fn publish_reference_quads(&self) {
        let quads: Vec<ReferenceQuad> = Plane::ALL
            .into_iter()
            .filter_map(|plane| {
                let reference = self.references.on(plane).filter(|reference| reference.shown)?;
                let picture = self.reference_view.decoded[plane.index()].as_ref()?;
                let aspect = picture.width as f32 / picture.height as f32;
                Some(ReferenceQuad {
                    slot: plane.index(),
                    corners: corners(plane, reference, aspect),
                    opacity: reference.opacity,
                    flipped: reference.flipped,
                })
            })
            .collect();
        self.shared.set_reference_quads(&quads);
    }

    /// The floor's grid, under the lowest point of the model, when it is on.
    pub(super) fn add_floor(&self, batch: &mut OverlayBatch) {
        if !self.references.floor {
            return;
        }
        let (low, high) = self
            .doc
            .world_bounds()
            .unwrap_or((Vec3::splat(-super::MODEL_RADIUS_MM), Vec3::splat(super::MODEL_RADIUS_MM)));
        let reach = ((high - low).max_element() * 0.5).max(5.0) * 1.6;
        let step = floor_step(reach * 2.0);
        // Lines on whole steps from the origin, so the floor does not slide
        // as the model grows.
        let first = |centre: f32| ((centre - reach) / step).floor() * step;
        let (x0, z0) = (first(0.0f32.min(low.x)), first(0.0f32.min(low.z)));
        let (x1, z1) = (0.0f32.max(high.x) + reach, 0.0f32.max(high.z) + reach);
        let y = low.y;
        let colour = theme::linear(theme::TEXT_DIM, FLOOR_ALPHA);
        let axis_colour = theme::linear(theme::TEXT_DIM, FLOOR_AXIS_ALPHA);
        let mut x = x0;
        while x <= x1 {
            let ink = if x.abs() < step * 0.01 { axis_colour } else { colour };
            batch.push_line(Vec3::new(x, y, z0), Vec3::new(x, y, z1), ink);
            x += step;
        }
        let mut z = z0;
        while z <= z1 {
            let ink = if z.abs() < step * 0.01 { axis_colour } else { colour };
            batch.push_line(Vec3::new(x0, y, z), Vec3::new(x1, y, z), ink);
            z += step;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{DocumentMessage, SizeMessage, WorkbenchMessage};

    fn update(app: &mut Hani, message: Message) {
        drop(app.update(message));
    }

    fn app() -> Hani {
        Hani::with_tablet(crate::tablet::Tablet::inert())
    }

    /// A small PNG, as a file's bytes.
    fn png(width: u32, height: u32) -> Vec<u8> {
        let picture = image::RgbaImage::from_pixel(width, height, image::Rgba([200, 40, 40, 255]));
        let mut bytes = Vec::new();
        image::DynamicImage::ImageRgba8(picture)
            .write_to(&mut std::io::Cursor::new(&mut bytes), image::ImageFormat::Png)
            .expect("a png writes");
        bytes
    }

    fn taken(width: u32, height: u32) -> Taken {
        let bytes = png(width, height);
        let picture = decode("front.png", &bytes).expect("it decodes");
        ("front.png".to_string(), Arc::from(bytes), Arc::new(picture))
    }

    #[test]
    fn a_large_picture_is_brought_down_to_what_every_adapter_takes() {
        let picture = decode("wide.png", &png(3000, 1500)).unwrap();
        assert_eq!((picture.width, picture.height), (MOST_PIXELS_ACROSS, MOST_PIXELS_ACROSS / 2));
        assert_eq!(picture.rgba.len(), (picture.width * picture.height * 4) as usize);
        assert!(decode("wide.png", b"not a picture").is_err());
    }

    #[test]
    fn a_picture_taken_in_stands_behind_the_model_as_tall_as_it_and_is_published() {
        let mut app = app();
        update(
            &mut app,
            Message::Reference(ReferenceMessage::Loaded(Plane::Front, Some(Ok(taken(40, 20))))),
        );
        let reference = app.references.on(Plane::Front).expect("the picture was placed");
        let (low, high) = app.doc.world_bounds().unwrap();
        assert!(reference.depth < low.z, "the front picture is not behind the model");
        assert!(reference.width / 2.0 > (high.y - low.y), "not as tall as the model");
        assert!(app.unsaved);

        let quads = app.shared.reference_quads();
        assert_eq!(quads.len(), 1);
        let [bottom_left, bottom_right, top_right, _] = quads[0].corners;
        assert!((bottom_right - bottom_left).x > 0.0, "the front picture runs backwards");
        assert!((top_right - bottom_right).y > 0.0, "the front picture is upside down");
        assert!((bottom_right.x - bottom_left.x - reference.width).abs() < 1.0e-3);
    }

    #[test]
    fn hidden_or_removed_pictures_are_not_drawn() {
        let mut app = app();
        update(
            &mut app,
            Message::Reference(ReferenceMessage::Loaded(Plane::Side, Some(Ok(taken(8, 8))))),
        );
        assert_eq!(app.reference_view.editing, Plane::Side);
        update(&mut app, Message::Reference(ReferenceMessage::Shown(false)));
        assert!(app.shared.reference_quads().is_empty(), "a hidden picture was drawn");
        update(&mut app, Message::Reference(ReferenceMessage::Shown(true)));
        assert_eq!(app.shared.reference_quads().len(), 1);
        update(&mut app, Message::Reference(ReferenceMessage::Remove));
        assert!(app.references.on(Plane::Side).is_none());
        assert!(app.shared.reference_quads().is_empty());
    }

    /// Each of a picture's numbers is held to its spec, whoever sends it
    /// (issue 444).
    #[test]
    fn a_pictures_numbers_are_held_to_their_specs() {
        let mut app = app();
        let loaded = ReferenceMessage::Loaded(Plane::Front, Some(Ok(taken(16, 12))));
        update(&mut app, Message::Reference(loaded));
        type Sent = (Spec, fn(f32) -> ReferenceMessage, fn(&Reference) -> f32);
        let sent: [Sent; 5] = [
            (OPACITY_SPEC, ReferenceMessage::Opacity, |of| of.opacity),
            (WIDTH_SPEC, ReferenceMessage::Width, |of| of.width),
            (PLACE_SPEC, ReferenceMessage::Across, |of| of.centre[0]),
            (PLACE_SPEC, ReferenceMessage::Up, |of| of.centre[1]),
            (PLACE_SPEC, ReferenceMessage::Depth, |of| of.depth),
        ];
        for (spec, message, now) in sent {
            for (value, held) in
                [(1.0e6, spec.most()), (-1.0e6, spec.least()), (f32::NAN, spec.held(0.0))]
            {
                update(&mut app, Message::Reference(message(value)));
                let picture = app.references.on(Plane::Front).expect("the picture");
                assert_eq!(now(picture), held, "{:?}", message(value));
            }
        }
    }

    #[test]
    fn references_are_saved_with_the_sculpt_and_come_back_on_open() {
        let directory = hani_core::testing::Scratch::new("references");
        let path = directory.join("with-references.hani");

        let mut app = app();
        update(
            &mut app,
            Message::Reference(ReferenceMessage::Loaded(Plane::Top, Some(Ok(taken(16, 12))))),
        );
        update(&mut app, Message::Reference(ReferenceMessage::Opacity(0.8)));
        update(&mut app, Message::Reference(ReferenceMessage::Floor(true)));
        app.save_project(&path);

        let mut reopened = Hani::with_tablet(crate::tablet::Tablet::inert());
        reopened.open_project(&path);
        assert_eq!(reopened.references, app.references, "the references did not come back");
        assert!(reopened.references.floor);
        assert_eq!(reopened.shared.reference_quads().len(), 1, "the reopened picture is not drawn");

        // And a new sculpt starts with none.
        update(&mut reopened, Message::Document(DocumentMessage::NewSculpt));
        if reopened.confirm.is_some() {
            drop(reopened.run_pending(super::super::PendingAction::NewSculpt));
        }
        assert!(reopened.references.is_empty(), "a new sculpt kept the references");
        assert!(reopened.shared.reference_quads().is_empty());
    }

    #[test]
    fn the_floor_is_drawn_under_the_model_only_when_it_is_on() {
        let mut app = app();
        let mut batch = OverlayBatch::default();
        app.add_floor(&mut batch);
        assert!(batch.lines.is_empty());
        app.references.floor = true;
        app.add_floor(&mut batch);
        assert!(batch.lines.len() >= 20, "too few floor lines: {}", batch.lines.len() / 2);
        let low = app.doc.world_bounds().unwrap().0.y;
        assert!(batch.lines.iter().all(|vertex| (vertex.position[1] - low).abs() < 1.0e-4));
    }

    #[test]
    fn floor_steps_are_round_numbers() {
        for (span, step) in [(60.0, 5.0), (120.0, 10.0), (240.0, 20.0), (6.0, 0.5), (1000.0, 100.0)]
        {
            assert_eq!(floor_step(span), step, "span {span}");
        }
    }

    /// What is typed for one plane's picture is not shown under another's.
    #[test]
    fn a_number_typed_for_a_picture_is_that_picture_s() {
        let mut app = app();
        let mut drawn = Vec::new();
        for plane in [Plane::Front, Plane::Side] {
            let message = ReferenceMessage::Loaded(plane, Some(Ok(taken(40, 20))));
            update(&mut app, Message::Reference(message));
            update(&mut app, Message::Reference(ReferenceMessage::Editing(plane)));
            let numbers = crate::ui::numbers_drawn_by(|| drop(app.references_panel()));
            drawn.push(numbers.iter().map(|number| number.field).collect::<Vec<_>>());
        }
        assert!(!drawn[0].is_empty(), "no number of a picture is drawn");
        assert!(drawn[0].iter().all(|field| !drawn[1].contains(field)), "{drawn:?}");
    }

    /// Issue 774: a picture lined up with the model is so at the new size.
    #[test]
    fn a_new_working_size_scales_the_reference_pictures() {
        let mut app = app();
        update(
            &mut app,
            Message::Reference(ReferenceMessage::Loaded(Plane::Front, Some(Ok(taken(40, 20))))),
        );
        let place = |app: &Hani| {
            let picture = app.references.on(Plane::Front).expect("the picture was placed");
            (picture.centre, picture.depth, picture.width)
        };
        let (centre, depth, width) = place(&app);
        let voxel = app.doc.voxel_size();
        let shown = app.shared.reference_quads();
        update(&mut app, Message::Size(SizeMessage::Longest(30.0)));
        let factor = app.doc.voxel_size() / voxel;
        assert!((factor - 1.0).abs() > 0.1, "the fixture did not change size");
        let (centre_now, depth_now, width_now) = place(&app);
        for (was, now) in [
            (centre[0], centre_now[0]),
            (centre[1], centre_now[1]),
            (depth, depth_now),
            (width, width_now),
        ] {
            assert!((was * factor - now).abs() < 1.0e-3, "{was} by {factor} is not {now}");
        }
        assert_ne!(
            format!("{shown:?}"),
            format!("{:?}", app.shared.reference_quads()),
            "the picture on the screen is where it was"
        );
    }

    /// And not by the size of a piece on the workbench: the pictures are the
    /// model's, which comes back the size it was.
    #[test]
    fn a_new_size_on_the_workbench_leaves_the_reference_pictures() {
        use crate::app::workbench::Piece;
        let mut app = app();
        update(
            &mut app,
            Message::Reference(ReferenceMessage::Loaded(Plane::Front, Some(Ok(taken(40, 20))))),
        );
        let shown = format!("{:?}", app.shared.reference_quads());
        update(&mut app, Message::Workbench(WorkbenchMessage::Opened(Piece::Ball)));
        let voxel = app.doc.voxel_size();
        update(&mut app, Message::Size(SizeMessage::Longest(30.0)));
        assert_ne!(app.doc.voxel_size(), voxel, "the fixture did not change size");
        update(&mut app, Message::Workbench(WorkbenchMessage::Left));
        assert_eq!(format!("{:?}", app.shared.reference_quads()), shown);
    }
}
