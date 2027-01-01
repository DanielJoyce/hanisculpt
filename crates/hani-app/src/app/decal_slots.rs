// SPDX-License-Identifier: AGPL-3.0-only

//! A decal's slots of colour, each given a paint before it is dabbed:
//! issue 216, stage 1. The slots are read from the picture by
//! [`hani_core::paint::decal_slots`]; this is what the Decal touch does
//! with them.
//!
//! - **The swatches.** Each slot is a swatch in the Decal touch's
//!   settings, in its colour as it is set: the file's own until it is
//!   given another. A swatch pressed takes the paint in hand: its colour,
//!   and its kind where the kind is metal (a metallic paint of the rack,
//!   or one with its Chrome box ticked). So a rack paint is given to a slot
//!   by taking it up and pressing the swatch; in the Decal touch a paint
//!   taken up keeps the touch and the layer as they are. A wash, a
//!   contrast or a stain gives its colour and lays as plain colour, since
//!   a decal is opaque print. *Reset* puts the file's own colours back.
//! - **Metal.** Metal is a layer's (`LayerMeta::metal`, `chrome`), and the
//!   finish is put together through the layers a voxel at a time. So a dab
//!   with a metallic slot lays that slot's pixels on a layer of their own
//!   over the decal's layer, "Decal: Star, metallic" (or chrome), and the
//!   rest on the decal's own; the next dab on the same decal layer lays on
//!   the same one while it is still there, shown and unlocked. A decal's
//!   layers are known by what they are (`LayerMeta::decal`, `metal`,
//!   `chrome`) and not by their names (issue 355). The layers made and the
//!   dab are one undo entry.
//! - **Kept.** What a picture's slots are set to is kept with it: beside
//!   it in `decals/` (`Aquila.slots` for `Aquila.png`) for a picture taken
//!   in, and in `decal-slots.conf` among the settings for the six that come
//!   with the application. Only a slot that is not the file's own colour
//!   is written, so a folder with no slot files is every picture in its
//!   own colours. In a browser the six pictures' are kept so too, and those
//!   of a picture taken in for the session, as the picture is.
//!
//! A picture that eight flat colours cannot stand for (a photograph) has
//! no slots, shows no swatches, and is dabbed in its own colours.

use std::path::PathBuf;
use std::sync::Arc;

use contracts::debug_ensures;
use hani_core::paint::decal::{BuiltInPicture, Picture};
use hani_core::paint::decal_slots::{SlotInk, Slots};
use hani_core::paint::layers::{Blend, LayerId, LayerMeta};
use iced::widget::{button, column, container, row, text};
use iced::{Element, Length};

use super::Hani;
use super::layers::{Before, Metal};
use super::status::Status;
use crate::app::DecalMessage;
use crate::message::Message;
use crate::theme;

/// The settings file the built-in pictures' slots are kept in.
pub(super) const BUILT_IN_FILE: &str = "decal-slots.conf";
/// What a slot file beside a picture taken in ends with.
pub(super) const SLOT_EXTENSION: &str = "slots";
/// What the name of a decal's layer begins with, before its picture's.
const NAMED: &str = "Decal: ";
/// Swatches to a line.
const ACROSS: usize = 4;

/// What a slot is set to: a colour, and whether it is metal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct SlotPaint {
    /// sRGB.
    pub colour: [u8; 3],
    pub metal: Metal,
}

/// Where a picture's slots are kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum KeptAt {
    /// In [`BUILT_IN_FILE`], under the picture's label.
    BuiltIn(BuiltInPicture),
    /// Beside the picture taken in, by its name.
    Own(String),
}

/// A picture as the Decal touch holds it: its name, the picture, its
/// slots if eight flat colours stand for it, and what each slot is set to.
#[derive(Debug, Clone)]
pub(super) struct Held {
    pub name: String,
    pub picture: Arc<Picture>,
    pub slots: Option<Arc<Slots>>,
    pub paints: Vec<SlotPaint>,
    pub kept: KeptAt,
    /// A picture taken in, whose file is this application's copy: one to
    /// rename or remove (`app/decal/own_pictures.rs`).
    pub ours: bool,
}

impl Held {
    /// The same picture, this application's copy if `ours`.
    pub(super) fn taken_in(self, ours: bool) -> Self {
        Self { ours, ..self }
    }

    /// A picture read into slots, each set to what `kept` holds for it
    /// (from its file), or to the file's own colour.
    #[debug_ensures(ret.paints.len() == ret.slots.as_ref().map_or(0, |slots| slots.colours.len()))]
    pub(super) fn new(name: String, picture: Arc<Picture>, kept: KeptAt, held: &str) -> Self {
        let slots = Slots::read(&picture).ok().map(Arc::new);
        let paints = own_paints(slots.as_deref());
        Self { name, picture, slots, paints, kept, ours: false }.set_as(held)
    }

    /// The same picture with the slots that `lines` of a slot file names set
    /// to what they say, and the rest as they were.
    pub(super) fn set_as(mut self, lines: &str) -> Self {
        for (at, paint) in parse(lines) {
            if let Some(slot) = self.paints.get_mut(at) {
                *slot = paint;
            }
        }
        self
    }

    /// Whether every slot is the file's own colour.
    fn as_filed(&self) -> bool {
        self.paints == own_paints(self.slots.as_deref())
    }

    /// The slots as they are set, in what a dab or its preview reads, all
    /// on `layer`.
    pub(super) fn inks_on(&self, layer: LayerId) -> Vec<SlotInk> {
        self.paints.iter().map(|paint| SlotInk { colour: paint.colour, layer }).collect()
    }
}

/// Each slot in the file's own colour, plain.
fn own_paints(slots: Option<&Slots>) -> Vec<SlotPaint> {
    slots.map_or_else(Vec::new, |slots| {
        slots.colours.iter().map(|colour| SlotPaint { colour: *colour, metal: Metal::No }).collect()
    })
}

/// A slot file's lines, `2 = #D4AF37 metallic`: each slot (counted from
/// one) and what it is set to. A line that is not one is passed over.
fn parse(text: &str) -> Vec<(usize, SlotPaint)> {
    crate::paths::entries(text)
        .filter_map(|(key, value)| {
            let at = key.parse::<usize>().ok()?.checked_sub(1)?;
            let mut words = value.split_whitespace();
            let hex = words.next()?.strip_prefix('#')?;
            if hex.len() != 6 {
                return None;
            }
            let channel = |from: usize| u8::from_str_radix(hex.get(from..from + 2)?, 16).ok();
            let colour = [channel(0)?, channel(2)?, channel(4)?];
            let metal = match words.next() {
                None => Metal::No,
                Some("metallic") => Metal::Flakes,
                Some("chrome") => Metal::Chrome,
                Some(_) => return None,
            };
            Some((at, SlotPaint { colour, metal }))
        })
        .collect()
}

/// What a slot file holds for `held`: every slot not as the file gave it,
/// and nothing when they all are.
fn written(held: &Held) -> String {
    let own = own_paints(held.slots.as_deref());
    let mut out = String::new();
    for (at, (paint, was)) in held.paints.iter().zip(&own).enumerate() {
        if paint == was {
            continue;
        }
        let [r, g, b] = paint.colour;
        let kind = match paint.metal {
            Metal::No => "",
            Metal::Flakes => " metallic",
            Metal::Chrome => " chrome",
        };
        out.push_str(&format!("{} = #{r:02X}{g:02X}{b:02X}{kind}\n", at + 1));
    }
    out
}

/// The built-in pictures' file, as it is, by each picture's label.
pub(super) fn built_in_kept(file: Option<&std::path::Path>) -> Vec<(String, String)> {
    file.and_then(|path| crate::files::kept::read(path).ok())
        .map(|text| by_picture(&text))
        .unwrap_or_default()
}

/// The built-in pictures' file, `Star.2 = #D4AF37 metallic`, as each
/// picture's label and its lines as a slot file has them.
fn by_picture(text: &str) -> Vec<(String, String)> {
    let mut by_picture: Vec<(String, String)> = Vec::new();
    for (key, value) in crate::paths::entries(text) {
        let Some((label, at)) = key.rsplit_once('.') else { continue };
        let line = format!("{at} = {value}\n");
        match by_picture.iter_mut().find(|(held, _)| held == label) {
            Some((_, lines)) => lines.push_str(&line),
            None => by_picture.push((label.to_string(), line)),
        }
    }
    by_picture
}

/// The slot file beside a picture taken in, named `name`.
pub(super) fn own_file(directory: &std::path::Path, name: &str) -> PathBuf {
    directory.join(format!("{name}.{SLOT_EXTENSION}"))
}

/// Keep what `held`'s slots are set to, in `directory` for a picture taken
/// in and in `file` for the built-in ones; nowhere where there is none, as
/// for a picture taken in in a browser.
fn keep(
    held: &Held,
    built_ins: &[Held],
    directory: Option<&std::path::Path>,
    file: Option<&std::path::Path>,
) -> Result<(), String> {
    match &held.kept {
        KeptAt::Own(name) => {
            let Some(directory) = directory else { return Ok(()) };
            let path = own_file(directory, name);
            if held.as_filed() {
                return match std::fs::remove_file(&path) {
                    Err(why) if why.kind() != std::io::ErrorKind::NotFound => Err(why.to_string()),
                    _ => Ok(()),
                };
            }
            crate::files::write_replacing(&path, written(held).as_bytes())
        }
        KeptAt::BuiltIn(_) => {
            let Some(path) = file else { return Ok(()) };
            let mut out = String::from(
                "# The slots of the decals that come with the application, as they were left.\n",
            );
            for each in built_ins {
                let KeptAt::BuiltIn(which) = each.kept else { continue };
                for line in written(each).lines() {
                    out.push_str(&format!("{}.{line}\n", which.label()));
                }
            }
            crate::files::write_replacing(path, out.as_bytes())
        }
    }
}

/// What a decal's layer is called for its metal, after its picture's name.
fn metal_word(metal: Metal) -> &'static str {
    match metal {
        Metal::No => "",
        Metal::Flakes => ", metallic",
        Metal::Chrome => ", chrome",
    }
}

/// What a decal's layer is called where it is still called what a dab called
/// it: "Decal: Star, metallic" for a metal one, and so on, so that LAYERS'
/// *Metal* and *Chrome* leave no name that says what the layer is not.
/// `None` for a layer no decal made, or one the user has named.
pub(super) fn renamed_for_its_metal(meta: &LayerMeta) -> Option<String> {
    if !meta.decal || !meta.name.starts_with(NAMED) {
        return None;
    }
    let picture = [Metal::Flakes, Metal::Chrome]
        .into_iter()
        .find_map(|metal| meta.name.strip_suffix(metal_word(metal)))
        .unwrap_or(&meta.name);
    Some(format!("{picture}{}", metal_word(Metal::of(meta))))
}

/// Whether a decal's colours can go on this layer: one a decal made, still
/// holding colour. Its metal says which of the slots: none on the decal's
/// own, and each kind on a layer of its own over it.
pub(super) fn is_a_decals(meta: &LayerMeta, metal: Metal) -> bool {
    meta.decal && meta.blend != Blend::Varnish && Metal::of(meta) == metal
}

/// A new layer over the active one for a decal of `picture`, made active:
/// its own, or that of its slots of one metal. `None` when the stack is full.
pub(super) fn add_decal_layer(
    volume: &mut hani_core::Volume,
    picture: &str,
    metal: Metal,
) -> Option<LayerId> {
    let id = volume.add_layer(format!("{NAMED}{picture}{}", metal_word(metal)), Blend::Normal)?;
    let at = volume.layers().active();
    let meta = volume.layers().metas()[at].clone();
    let (chrome, metal) = (metal == Metal::Chrome, metal != Metal::No);
    volume.set_layer_meta(at, LayerMeta { metal, chrome, decal: true, ..meta });
    Some(id)
}

/// A swatch's look: the colour flat, or with a sheen across it for metal,
/// brighter for chrome.
fn swatch_style(paint: SlotPaint) -> impl Fn(&iced::Theme) -> container::Style {
    move |theme: &iced::Theme| {
        let [r, g, b] = paint.colour;
        let flat = iced::Color::from_rgb8(r, g, b);
        let lift = match paint.metal {
            Metal::No => return theme::swatch(flat)(theme),
            Metal::Flakes => 0.35,
            Metal::Chrome => 0.7,
        };
        let toward = |c: f32, to: f32, by: f32| c + (to - c) * by;
        let light = iced::Color::from_rgb(
            toward(flat.r, 1.0, lift),
            toward(flat.g, 1.0, lift),
            toward(flat.b, 1.0, lift),
        );
        let dark = iced::Color::from_rgb(flat.r * 0.6, flat.g * 0.6, flat.b * 0.6);
        let sheen = iced::gradient::Linear::new(iced::Radians(std::f32::consts::FRAC_PI_4))
            .add_stop(0.0, dark)
            .add_stop(0.45, light)
            .add_stop(1.0, flat);
        container::Style { background: Some(sheen.into()), ..theme::swatch(flat)(theme) }
    }
}

impl Hani {
    /// A change to the chosen picture's slots: a swatch given the paint in
    /// hand, or every slot put back.
    pub(super) fn decal_slots_changed(&mut self, message: &DecalMessage) {
        let paint = SlotPaint { colour: self.painting.colour, metal: self.painting.metal };
        let decal = &mut self.painting.decal;
        let Some(held) = decal.held_mut() else { return };
        match message {
            DecalMessage::SlotGiven(at) => {
                let Some(slot) = held.paints.get_mut(*at) else { return };
                *slot = paint;
                self.status = Status::told(format!("slot {} given the paint in hand", at + 1));
            }
            DecalMessage::SlotsReset => {
                held.paints = own_paints(held.slots.as_deref());
                self.status = Status::told(format!("{} in its own colours", held.name));
            }
            _ => return,
        }
        let held = held.clone();
        let kept = keep(
            &held,
            decal.built_ins(),
            decal.directory.as_deref(),
            decal.built_in_file.as_deref(),
        );
        if let Err(why) = kept {
            self.status = Status::refused(crate::files::not_kept("the slots", why));
        }
    }

    /// The chosen picture's slots as swatches, and *Reset*; nothing for a
    /// picture with no slots, or as a stamp.
    pub(super) fn decal_swatches(&self) -> Option<Element<'_, Message>> {
        let decal = &self.painting.decal;
        let held = decal.held();
        if decal.as_stamp || held.slots.is_none() || held.paints.is_empty() {
            return None;
        }
        let swatch = |at: usize, paint: SlotPaint| {
            let kind = match paint.metal {
                Metal::No => "",
                Metal::Flakes => ", metallic",
                Metal::Chrome => ", chrome",
            };
            crate::ui::tip(
                button(
                    container(text("")).width(Length::Fill).height(18).style(swatch_style(paint)),
                )
                .width(Length::Fill)
                .padding(2)
                .style(theme::tool_button)
                .on_press(Message::Decal(DecalMessage::SlotGiven(at))),
                format!("Slot {}{kind}: give it the paint in hand", at + 1),
            )
        };
        let mut grid = column![].spacing(theme::S1);
        let paints: Vec<(usize, SlotPaint)> = held.paints.iter().copied().enumerate().collect();
        for line in paints.chunks(ACROSS) {
            let mut swatches = row![].spacing(theme::S1);
            for (at, paint) in line {
                swatches = swatches.push(swatch(*at, *paint));
            }
            for _ in line.len()..ACROSS {
                swatches = swatches.push(iced::widget::space().width(Length::Fill));
            }
            grid = grid.push(swatches);
        }
        let reset = crate::ui::tip(
            crate::ui::button_secondary(
                "Reset",
                (!held.as_filed()).then_some(Message::Decal(DecalMessage::SlotsReset)),
            ),
            "Every slot in the picture's own colour",
        );
        Some(column![grid, reset].spacing(theme::S1).into())
    }

    /// Before a slotted dab, the layers its slots go on, each slot's ink:
    /// the decal's own layer (made by `Hani::decal_layer`, and active) for
    /// a plain slot, and a metal layer over it for a metallic or a chrome
    /// one, the one already there for this picture or a new one. Returns
    /// the inks and whether a layer was made. The active layer is the
    /// decal's own after.
    pub(super) fn slot_layers(&mut self, held: &Held) -> (Vec<SlotInk>, bool) {
        let volume = self.doc.active_volume();
        let own = volume.layers().active_id();
        let mut made = false;
        let mut on: Vec<(Metal, LayerId)> = vec![(Metal::No, own)];
        for metal in [Metal::Flakes, Metal::Chrome] {
            if !held.paints.iter().any(|paint| paint.metal == metal) {
                continue;
            }
            let layers = self.doc.active_volume().layers();
            // One of the metal layers straight over the decal's own. Any
            // other layer ends them, a second decal's own among them.
            let there = layers
                .metas()
                .iter()
                .skip(layers.active() + 1)
                .take_while(|meta| {
                    is_a_decals(meta, Metal::Flakes) || is_a_decals(meta, Metal::Chrome)
                })
                .find(|meta| is_a_decals(meta, metal) && meta.visible && !meta.locked)
                .map(|meta| meta.id);
            let id = match there {
                Some(id) => id,
                None => match add_decal_layer(self.doc.active_volume_mut(), &held.name, metal) {
                    Some(id) => {
                        made = true;
                        id
                    }
                    None => {
                        self.status = Status::refused(format!(
                            "a body holds {} layers at most: the metal went on as colour",
                            hani_core::paint::layers::MAX_LAYERS
                        ));
                        own
                    }
                },
            };
            // Back to the decal's own, for the next to go over it.
            let volume = self.doc.active_volume_mut();
            if let Some(at) = volume.layers().index_of(own) {
                volume.set_active_layer(at);
            }
            on.push((metal, id));
        }
        let inks = held
            .paints
            .iter()
            .map(|paint| {
                let layer = on
                    .iter()
                    .find(|(metal, _)| *metal == paint.metal)
                    .map_or(own, |(_, layer)| *layer);
                SlotInk { colour: paint.colour, layer }
            })
            .collect();
        (inks, made)
    }

    /// What the stack was before a dab made any layer: for its entry.
    pub(super) fn before_the_dab(&self) -> Before {
        let layers = self.doc.active_volume().layers();
        Before::Added(layers.metas(), layers.active_id())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hani_core::testing::Scratch;

    /// A slot file reads back as it was written, and a line that is not one
    /// is passed over.
    #[test]
    fn a_slot_file_reads_back_as_written() {
        let picture = Arc::new(Picture::from_fn(8, 8, |u, _| {
            if u < 0.5 { [200, 30, 35, 255] } else { [245, 245, 240, 255] }
        }));
        let mut held =
            Held::new("Test".to_string(), picture.clone(), KeptAt::Own("Test".into()), "");
        assert_eq!(written(&held), "", "a picture in its own colours wrote something");
        held.paints[1] = SlotPaint { colour: [212, 175, 55], metal: Metal::Flakes };
        held.paints[0] = SlotPaint { colour: [1, 2, 3], metal: Metal::Chrome };
        let text =
            format!("{}# a comment\n9 = #FFFFFF\n2 = nonsense\nx = #000000\n", written(&held));
        let again = Held::new("Test".to_string(), picture, KeptAt::Own("Test".into()), &text);
        assert_eq!(again.paints, held.paints);
    }

    /// A picture taken in, its slots given other paints, comes back from its
    /// directory as it was left; put back in its own colours, its slot file
    /// goes; and a directory with no slot files, as one from before slots,
    /// is every picture in its own colours.
    #[test]
    fn the_slots_of_a_picture_taken_in_survive_their_file() {
        let directory = Scratch::new("decal-slots");
        let image = image::RgbaImage::from_fn(16, 16, |x, _| {
            image::Rgba(if x < 8 { [200, 30, 35, 255] } else { [245, 245, 240, 255] })
        });
        image.save(directory.join("Banner.png")).expect("the picture written");
        let loaded = super::super::decal::load_all(directory.to_path_buf());
        assert_eq!(loaded.len(), 1);
        let mut held = loaded[0].clone();
        assert_eq!(held.paints.len(), 2, "two flat colours are two slots");
        assert!(held.as_filed(), "with no slot file it is not in its own colours");

        held.paints[0] = SlotPaint { colour: [212, 175, 55], metal: Metal::Flakes };
        keep(&held, &[], Some(&directory), None).expect("kept");
        let again = super::super::decal::load_all(directory.to_path_buf());
        assert_eq!(again[0].paints, held.paints, "the slots did not come back as left");

        held.paints = own_paints(held.slots.as_deref());
        keep(&held, &[], Some(&directory), None).expect("kept");
        assert!(
            !own_file(&directory, "Banner").exists(),
            "a picture in its own colours kept a file"
        );
        assert!(super::super::decal::load_all(directory.to_path_buf())[0].as_filed());
    }

    /// The slots of a picture that comes with the application go through
    /// the settings file and come back, each picture's its own.
    #[test]
    fn the_slots_of_a_built_in_picture_survive_their_file() {
        let directory = Scratch::new("decal-slots-built-in");
        let file = directory.join(BUILT_IN_FILE);
        let built_ins: Vec<Held> = BuiltInPicture::ALL
            .into_iter()
            .map(|which| {
                Held::new(
                    which.label().into(),
                    Arc::new(which.picture()),
                    KeptAt::BuiltIn(which),
                    "",
                )
            })
            .collect();
        let mut changed = built_ins.clone();
        changed[2].paints[1] = SlotPaint { colour: [10, 200, 30], metal: Metal::Chrome };
        keep(&changed[2], &changed, None, Some(&file)).expect("kept");
        let text = std::fs::read_to_string(&file).expect("the file");
        let kept = by_picture(&text);
        for (each, wanted) in built_ins.iter().zip(&changed) {
            let lines =
                kept.iter().find(|(label, _)| *label == each.name).map_or("", |(_, l)| l.as_str());
            let again =
                Held::new(each.name.clone(), each.picture.clone(), each.kept.clone(), lines);
            assert_eq!(again.paints, wanted.paints, "{}", each.name);
        }
    }

    /// Slots that cannot be written, a picture's own or the built-in ones',
    /// leave the file kept whole, say so, and leave nothing beside it
    /// (issue 477).
    #[test]
    fn slots_that_cannot_be_written_leave_the_kept_file_whole() {
        let directory = Scratch::new("decal-slots-fail");
        let picture = Arc::new(Picture::from_fn(8, 8, |u, _| {
            if u < 0.5 { [200, 30, 35, 255] } else { [245, 245, 240, 255] }
        }));
        let mut own = Held::new("Test".to_string(), picture, KeptAt::Own("Test".into()), "");
        own.paints[0] = SlotPaint { colour: [212, 175, 55], metal: Metal::Flakes };
        let file = directory.join(BUILT_IN_FILE);
        let mut built_in: Vec<Held> = BuiltInPicture::ALL
            .into_iter()
            .map(|which| {
                Held::new(
                    which.label().into(),
                    Arc::new(which.picture()),
                    KeptAt::BuiltIn(which),
                    "",
                )
            })
            .collect();
        keep(&own, &[], Some(&directory), None).expect("kept");
        keep(&built_in[0], &built_in, None, Some(&file)).expect("kept");
        let own_path = own_file(&directory, "Test");
        let kept = [std::fs::read(&own_path).unwrap(), std::fs::read(&file).unwrap()];

        own.paints[0] = SlotPaint { colour: [1, 2, 3], metal: Metal::Chrome };
        built_in[0].paints[0] = SlotPaint { colour: [1, 2, 3], metal: Metal::Chrome };
        // A part is named for the thread and not the file, so the two, in
        // one folder, are blocked by one.
        let blocked = crate::files::InTheWay::of(&file);
        assert!(
            keep(&own, &[], Some(&directory), None).is_err(),
            "a blocked write was let through"
        );
        assert!(keep(&built_in[0], &built_in, None, Some(&file)).is_err());
        assert_eq!([std::fs::read(&own_path).unwrap(), std::fs::read(&file).unwrap()], kept);
        drop(blocked);
        assert_eq!(crate::files::parts_in(&directory), Vec::<String>::new());
    }
}

/// The slots through the application: its messages and the pointer.
#[cfg(test)]
mod through_the_application {
    use super::*;

    use crate::app::{
        BrushMessage, LayersMessage, PaintTouch, PaintTouchMessage, PaintingMessage, RackMessage,
    };
    use crate::message::{PointerButton, PointerEvent};
    use glam::{IVec3, Vec2};
    use hani_core::paint::field::Rgba;
    use iced::Vector;

    const SIZE: Vector = Vector { x: 800.0, y: 600.0 };
    const CENTRE: Vector = Vector { x: 400.0, y: 300.0 };
    const GREEN: [u8; 3] = [20, 200, 40];

    fn update(app: &mut Hani, message: Message) {
        drop(app.update(message));
    }

    fn app() -> Hani {
        let mut app = Hani::with_tablet(crate::tablet::Tablet::inert());
        update(&mut app, Message::Brush(BrushMessage::Kind(hani_core::BrushKind::Paint)));
        update(&mut app, Message::PaintTouch(PaintTouchMessage::Chosen(PaintTouch::Decal)));
        app
    }

    fn press(app: &mut Hani, to: Vector) {
        update(
            app,
            Message::Pointer(PointerEvent::Pressed {
                button: PointerButton::Left,
                position: CENTRE,
                size: SIZE,
            }),
        );
        update(app, Message::Pointer(PointerEvent::Moved { position: to, size: SIZE }));
    }

    /// A star dragged 60 pixels wide from the middle of the view.
    fn dab(app: &mut Hani) {
        press(app, Vector { x: CENTRE.x + 60.0, y: CENTRE.y });
        update(app, Message::Pointer(PointerEvent::Released { button: PointerButton::Left }));
    }

    /// Every voxel with paint seen on it, and what is seen there.
    fn seen(app: &Hani) -> Vec<(IVec3, Rgba)> {
        let volume = app.doc.active_volume();
        let mut seen = hani_core::testing::painted_cells(volume, volume.display_paint());
        seen.retain(|(_, rgba)| rgba[3] > 0);
        seen
    }

    /// What is seen nearest the middle of the view: the middle of the dab.
    fn at_the_middle(app: &Hani) -> (IVec3, Rgba) {
        let point = app.surface_under(Vec2::new(CENTRE.x, CENTRE.y)).expect("the model");
        let voxel = (point / app.doc.voxel_size()).round().as_ivec3();
        seen(app)
            .into_iter()
            .min_by_key(|(cell, _)| (*cell - voxel).length_squared())
            .expect("something painted")
    }

    /// A slot given the paint in hand is there at the next start, of a
    /// picture taken in and of a built-in one, and Reset is kept as well:
    /// through the application, into its own places (issue 478).
    #[test]
    fn the_slots_given_are_there_at_the_next_start() {
        use crate::app::test_support::{PlacesIn, Scratch, app_over};

        let scratch = Scratch::new("decal-slots-kept");
        let start = || app_over(scratch.places());
        let held = |app: &Hani, name: &str| {
            let all = app.painting.decal.built_ins().iter().chain(&app.painting.decal.own);
            all.clone().find(|held| held.name == name).expect(name).paints.clone()
        };
        let app = start();
        let directory = app.painting.decal.directory.clone().expect("a folder for decals");
        std::fs::create_dir_all(&directory).expect("the folder");
        let two = image::RgbaImage::from_fn(8, 8, |x, _| {
            image::Rgba(if x < 4 { [200, 30, 35, 255] } else { [245, 245, 240, 255] })
        });
        two.save(directory.join("Two.png")).expect("a picture");

        let mut app = start();
        let built_in = app.painting.decal.held().name.clone();
        update(&mut app, Message::Painting(PaintingMessage::Colour(GREEN)));
        update(&mut app, Message::Decal(DecalMessage::SlotGiven(0)));
        assert_eq!(app.status, "slot 1 given the paint in hand");
        let own = app.painting.decal.own.iter().position(|held| held.name == "Two");
        let own =
            crate::app::decal::DecalPick::Own(own.expect("the picture is not among the decals"));
        update(&mut app, Message::Decal(DecalMessage::Chosen(own)));
        update(&mut app, Message::Decal(DecalMessage::SlotGiven(1)));
        assert_eq!(app.status, "slot 2 given the paint in hand");

        let mut again = start();
        for (name, slot) in [(built_in.as_str(), 0), ("Two", 1)] {
            assert_eq!(held(&again, name), held(&app, name), "{name}");
            assert_eq!(held(&again, name)[slot].colour, GREEN, "{name}");
        }
        update(&mut again, Message::Decal(DecalMessage::SlotsReset));
        let reset = held(&start(), &built_in);
        assert_ne!(reset[0].colour, GREEN, "the reset was not kept");
        assert_eq!(held(&start(), "Two")[1].colour, GREEN, "another's slots went with it");
    }

    /// A slot given the paint in hand is dabbed in it; *Reset* puts the
    /// file's own back; and the preview while the dab is dragged is in the
    /// slots' colours too.
    #[test]
    fn a_slot_given_the_paint_in_hand_lays_it() {
        let mut app = app();
        let star = app.painting.decal.held().slots.clone().expect("the star is slotted");
        assert_eq!(star.colours[0], [245, 245, 240], "the star's first slot is its white");
        update(&mut app, Message::Painting(PaintingMessage::Colour(GREEN)));
        update(&mut app, Message::Decal(DecalMessage::SlotGiven(0)));
        assert!(app.decal_swatches().is_some(), "a slotted picture shows no swatches");

        press(&mut app, Vector { x: CENTRE.x + 60.0, y: CENTRE.y });
        let gesture = app.painting.decal.gesture_preview();
        assert!(
            gesture.iter().any(|colour| colour[..3] == GREEN.map(|c| f32::from(c) / 255.0)),
            "the preview is not in the slot's green"
        );
        update(&mut app, Message::Pointer(PointerEvent::Released { button: PointerButton::Left }));
        assert_eq!(at_the_middle(&app).1[..3], GREEN, "the middle of the star is not green");
        assert!(
            seen(&app).iter().all(|(_, rgba)| rgba[..3] != [245, 245, 240]),
            "the star's white was laid somewhere"
        );

        update(&mut app, Message::Undo);
        update(&mut app, Message::Decal(DecalMessage::SlotsReset));
        assert!(app.painting.decal.held().as_filed());
        dab(&mut app);
        assert_eq!(at_the_middle(&app).1[..3], [245, 245, 240], "Reset did not put the white back");
    }

    /// A slot given a metallic paint of the rack lays metal where it is and
    /// not elsewhere, on a layer of its own over the decal's; the touch
    /// stays the Decal's; one undo takes the dab and both layers back; and
    /// the next dab lays on the same two.
    #[test]
    fn a_metallic_slot_lays_metal_there_and_not_elsewhere() {
        let mut app = app();
        let gold = crate::paint_index::index()
            .iter()
            .position(|paint| paint.kind == crate::paint_index::Kind::Metallic)
            .expect("a metallic paint in the index");
        update(&mut app, Message::Rack(RackMessage::Tried(gold)));
        assert_eq!(app.catch.kind, PaintTouch::Decal, "taking up a paint left the Decal touch");
        assert_eq!(app.painting.metal, Metal::Flakes);
        assert!(app.doc.active_volume().layers().is_plain(), "taking up a paint made a layer");
        let colour = app.painting.colour;
        update(&mut app, Message::Decal(DecalMessage::SlotGiven(0)));
        dab(&mut app);

        let names: Vec<String> =
            app.doc.active_volume().layers().metas().into_iter().map(|meta| meta.name).collect();
        assert_eq!(names, ["Paint", "Decal: Star", "Decal: Star, metallic"]);
        let volume = app.doc.active_volume();
        let (middle, rgba) = at_the_middle(&app);
        assert_eq!(rgba[..3], colour, "the middle of the star is not the metallic's colour");
        assert!(volume.finish_at(middle).metal > 0.9, "the middle is not metal");
        let (mut metal, mut outline) = (0, 0);
        for (cell, rgba) in seen(&app) {
            let finish = volume.finish_at(cell);
            if rgba[..3] == [15, 15, 18] {
                outline += 1;
                assert!(finish.metal < 0.05, "the outline at {cell} is metal: {finish:?}");
            }
            // Nearly all metal, nearly all the metallic's colour: at the edge
            // of the outline what is left of it is the outline's black.
            if finish.metal > 0.95 {
                metal += 1;
                assert!(
                    rgba[..3].iter().zip(colour).all(|(a, b)| a.abs_diff(b) <= 14),
                    "metal at {cell} is {rgba:?}, not the metallic's {colour:?}"
                );
            }
        }
        assert!(metal > 50 && outline > 10, "{metal} metal and {outline} outline");

        update(&mut app, Message::Undo);
        assert!(
            app.doc.active_volume().layers().is_plain(),
            "the layers were not in the dab's undo"
        );
        assert!(seen(&app).is_empty(), "the undo left paint");
        update(&mut app, Message::Redo);
        dab(&mut app);
        assert_eq!(app.doc.active_volume().layers().len(), 3, "a second dab made more layers");
    }

    /// A decal's metal layer turned plain by hand, the user's way: chosen in
    /// LAYERS, which sends *Metal* for the active layer only, and Metal
    /// unticked (issue 270, piece 4). Its name loses ", metallic", so that
    /// the list says what each layer is; the next dab, on it, takes it as
    /// the decal's own and lays its metal on a new metal layer over it. The
    /// undo gives the name back with the metal. Before the review of pull
    /// request 354 the list ended with two "Decal: Star, metallic", one
    /// plain and one metal.
    #[test]
    fn a_decal_metal_layer_turned_plain_by_hand_stays_plain() {
        let mut app = app();
        let gold = crate::paint_index::index()
            .iter()
            .position(|paint| paint.kind == crate::paint_index::Kind::Metallic)
            .expect("a metallic paint in the index");
        update(&mut app, Message::Rack(RackMessage::Tried(gold)));
        update(&mut app, Message::Decal(DecalMessage::SlotGiven(0)));
        dab(&mut app);
        let layers = |app: &Hani| -> Vec<(String, bool)> {
            let metas = app.doc.active_volume().layers().metas();
            metas.into_iter().map(|meta| (meta.name, meta.metal)).collect()
        };
        let named = |list: &[(&str, bool)]| -> Vec<(String, bool)> {
            list.iter().map(|(name, metal)| (name.to_string(), *metal)).collect()
        };
        assert_eq!(
            layers(&app),
            named(&[("Paint", false), ("Decal: Star", false), ("Decal: Star, metallic", true)])
        );

        update(&mut app, Message::Layers(LayersMessage::Chosen(2)));
        update(&mut app, Message::Layers(LayersMessage::Metal(2, false)));
        assert_eq!(layers(&app)[2], ("Decal: Star".to_string(), false));
        update(&mut app, Message::Undo);
        assert_eq!(layers(&app)[2], ("Decal: Star, metallic".to_string(), true));
        update(&mut app, Message::Redo);

        dab(&mut app);
        assert_eq!(
            layers(&app),
            named(&[
                ("Paint", false),
                ("Decal: Star", false),
                ("Decal: Star", false),
                ("Decal: Star, metallic", true),
            ])
        );
    }

    /// A slot given chrome lays chrome, on a chrome layer, and a slot given
    /// a metallic beside it lays flakes on a layer of its own.
    #[test]
    fn a_chrome_slot_lays_chrome_beside_a_metallic_one() {
        let mut app = app();
        update(&mut app, Message::Painting(PaintingMessage::Colour([200, 200, 205])));
        app.painting.metal = Metal::Chrome;
        update(&mut app, Message::Decal(DecalMessage::SlotGiven(0)));
        update(&mut app, Message::Painting(PaintingMessage::Colour([212, 175, 55])));
        app.painting.metal = Metal::Flakes;
        update(&mut app, Message::Decal(DecalMessage::SlotGiven(1)));
        assert!(app.decal_swatches().is_some());
        dab(&mut app);
        let metas = app.doc.active_volume().layers().metas();
        let names: Vec<&str> = metas.iter().map(|meta| meta.name.as_str()).collect();
        assert_eq!(names, ["Paint", "Decal: Star", "Decal: Star, chrome", "Decal: Star, metallic"]);
        assert!(metas[2].metal && metas[2].chrome && metas[3].metal && !metas[3].chrome);
        let (middle, _) = at_the_middle(&app);
        let finish = app.doc.active_volume().finish_at(middle);
        assert!(finish.metal > 0.9 && finish.flake < 0.05, "the middle is not chrome: {finish:?}");
        let flakes = seen(&app)
            .iter()
            .filter(|(cell, _)| app.doc.active_volume().finish_at(*cell).flake > 0.9)
            .count();
        assert!(flakes > 10, "the outline is not a metallic's flakes: {flakes}");
    }

    /// The application with a star whose first slot is `metal`, dabbed once.
    fn dabbed_in(metal: Metal) -> Hani {
        let mut app = app();
        update(&mut app, Message::Painting(PaintingMessage::Colour([212, 175, 55])));
        app.painting.metal = metal;
        update(&mut app, Message::Decal(DecalMessage::SlotGiven(0)));
        dab(&mut app);
        app
    }

    /// The names and metals of the layers over the first.
    fn over_the_paint(app: &Hani) -> Vec<(String, Metal)> {
        let metas = app.doc.active_volume().layers().metas();
        metas.iter().skip(1).map(|meta| (meta.name.clone(), Metal::of(meta))).collect()
    }

    /// A decal finds its layers by what they are, whatever the user calls
    /// them (issue 355): both renamed, the next dab lays on them; and a layer
    /// of the user's own that is called as a decal's would be is not one,
    /// neither to dab on nor to rename when its metal goes.
    #[test]
    fn a_decal_knows_its_layers_by_what_they_are_and_not_by_name() {
        let mut app = dabbed_in(Metal::Flakes);
        update(&mut app, Message::Layers(LayersMessage::Renamed(1, "Badge".into())));
        update(&mut app, Message::Layers(LayersMessage::Renamed(2, "Gold, metallic".into())));
        dab(&mut app);
        let named = [("Badge", Metal::No), ("Gold, metallic", Metal::Flakes)]
            .map(|(name, metal)| (name.to_string(), metal));
        assert_eq!(over_the_paint(&app), named, "a second dab did not find the two");
        update(&mut app, Message::Layers(LayersMessage::Metal(2, false)));
        assert_eq!(over_the_paint(&app)[1].0, "Gold, metallic", "the user's name was changed");

        // The slot given above was kept, and is there at this start.
        let mut app = self::app();
        update(&mut app, Message::Decal(DecalMessage::SlotsReset));
        update(&mut app, Message::Layers(LayersMessage::Added));
        let mine = "Decal: mine, metallic";
        update(&mut app, Message::Layers(LayersMessage::Renamed(1, mine.into())));
        update(&mut app, Message::Layers(LayersMessage::Metal(1, true)));
        update(&mut app, Message::Layers(LayersMessage::Metal(1, false)));
        dab(&mut app);
        assert_eq!(
            over_the_paint(&app),
            [(mine.to_string(), Metal::No), ("Decal: Star".to_string(), Metal::No)]
        );
    }

    /// A decal's metal layer changed by hand says what it is, and the next
    /// dab leaves one layer of each kind (issue 355): chrome made plain metal
    /// was still called chrome, and the next dab made a second of the name;
    /// metal taken off and put on again lost its name, and the next dab made
    /// a third layer.
    #[test]
    fn a_decals_metal_layer_changed_by_hand_is_called_what_it_is() {
        let mut app = dabbed_in(Metal::Chrome);
        update(&mut app, Message::Layers(LayersMessage::Chrome(2, false)));
        dab(&mut app);
        let names = |list: &[(&str, Metal)]| -> Vec<(String, Metal)> {
            list.iter().map(|(name, metal)| (name.to_string(), *metal)).collect()
        };
        let (star, metallic, chrome) =
            ("Decal: Star", "Decal: Star, metallic", "Decal: Star, chrome");
        assert_eq!(
            over_the_paint(&app),
            names(&[(star, Metal::No), (chrome, Metal::Chrome), (metallic, Metal::Flakes)])
        );

        let mut app = dabbed_in(Metal::Flakes);
        update(&mut app, Message::Layers(LayersMessage::Metal(2, false)));
        update(&mut app, Message::Layers(LayersMessage::Metal(2, true)));
        dab(&mut app);
        assert_eq!(over_the_paint(&app), names(&[(star, Metal::No), (metallic, Metal::Flakes)]));
    }

    /// A decal's layers are its own after the document is saved and opened,
    /// so that the next dab lays on them, whatever they are called.
    #[test]
    fn a_decals_layers_are_its_own_when_the_document_is_opened() {
        use hani_core::project::{ProjectState, read, write};
        let mut app = dabbed_in(Metal::Flakes);
        update(&mut app, Message::Layers(LayersMessage::Renamed(1, "Badge".into())));
        let mut bytes = Vec::new();
        write(&mut bytes, &app.doc, &ProjectState::default()).expect("written");
        let opened = read(&mut bytes.as_slice()).expect("read").0;
        let was = over_the_paint(&app);
        *app.doc = opened;
        dab(&mut app);
        assert_eq!(over_the_paint(&app), was, "the dab made layers of its own");
    }

    /// Another decal's own layer between ends the search: its metal is laid
    /// over it, and not used by a decal under it.
    #[test]
    fn a_decal_does_not_lay_its_metal_over_another_decals_own_layer() {
        let mut app = dabbed_in(Metal::Flakes);
        // The first decal's own, copied under it: the copy is over the
        // first, and so between that and the metal.
        update(&mut app, Message::Layers(LayersMessage::Duplicated(1)));
        update(&mut app, Message::Layers(LayersMessage::Chosen(1)));
        dab(&mut app);
        let metals: Vec<Metal> = over_the_paint(&app).into_iter().map(|(_, metal)| metal).collect();
        assert_eq!(metals, [Metal::No, Metal::Flakes, Metal::No, Metal::Flakes]);
    }

    /// A picture eight flat colours cannot stand for is not slotted, shows
    /// no swatches, and is dabbed in its own colours as before.
    #[test]
    fn a_photograph_is_not_slotted_and_dabs_as_before() {
        let mut app = app();
        // Red across, green down, and blue round a ring: a colour no two
        // of eight flat ones mix to at most of its pixels.
        let picture = Arc::new(Picture::from_fn(64, 64, |u, v| {
            let ring = (((u - 0.5).hypot(v - 0.5) * 20.0).sin() * 0.5 + 0.5) * 255.0;
            [(u * 255.0) as u8, (v * 255.0) as u8, ring as u8, 255]
        }));
        update(
            &mut app,
            Message::Decal(DecalMessage::TakenIn(Some(Ok(crate::app::decal::TakenPicture {
                name: "Photo".to_string(),
                picture: picture.clone(),
                kept: Ok(()),
                ours: true,
            })))),
        );
        assert!(app.painting.decal.held().slots.is_none(), "a photograph was slotted");
        assert!(app.decal_swatches().is_none(), "a photograph shows swatches");
        assert!(app.status.contains("own colours"), "{}", app.status);
        dab(&mut app);
        let painted = seen(&app);
        let distinct: std::collections::BTreeSet<[u8; 3]> =
            painted.iter().map(|(_, rgba)| [rgba[0], rgba[1], rgba[2]]).collect();
        assert!(distinct.len() > 100, "a photograph laid {} colours", distinct.len());
        let (_, middle) = at_the_middle(&app);
        let wanted = picture.rgba[32 * 64 + 32];
        assert!(
            middle[..3].iter().zip(&wanted[..3]).all(|(a, b)| a.abs_diff(*b) <= 12),
            "the middle is {middle:?} where the picture is {wanted:?}"
        );
    }
}
