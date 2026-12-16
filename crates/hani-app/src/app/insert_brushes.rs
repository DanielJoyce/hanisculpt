// SPDX-License-Identifier: AGPL-3.0-only

//! Insert brushes: a named group of models, one of them in hand. Issue 218.
//!
//! Asked for by the maintainer on 2026-11-28: "Insert brushes should
//! support multiple models per brush with the user able to select which
//! model is the current item being inserted. All the current insertable
//! models then go into a 'simple shapes' insert brush. Users can create a
//! new insert brush group and then add models to it and supply a nane such
//! as 'Gears' or 'bolts' or whatever." And: "Also should be a way to add
//! the current model object as a insert brush member."
//!
//! * **An insert brush is a brush on the palette** (`app/presets.rs`): one
//!   button, taken up by its key, kept as one brush file in `brushes/`. Its
//!   line lists its models, in the order they are shown:
//!
//!   ```text
//!   Gears = brush:Draw, falloff:Smooth, add:Models, model:Spur gear, model:Bevel gear, join:3
//!   ```
//!
//!   and `hand:Bevel gear` after them when the one in hand when it was kept
//!   is not the first. Choosing another is not a change of the brush: it is
//!   not "changed", and its file is not written. A later stage names a
//!   model by its hash too, `model:Spur gear @9f86...`; this one reads that
//!   and finds the model by its name ([`Model::named`]).
//! * **Simple shapes** comes with the application and holds the five
//!   shapes that were five buttons. A brush file from before, which names
//!   one of the five (`Post = add:Cone, lift:1`), is a brush of those five
//!   with that one in hand. Neither it nor any brush that came with the
//!   application can have models added or taken out, or be renamed.
//! * **With one in hand**, its models are a row of pictures, wrapping, in
//!   MODELS and in the palette at the pointer ([`Hani::models_block`],
//!   [`Hani::popup_models`]); the one in hand is lit, and a press on it
//!   takes it in hand. The pictures are traced on the processor against
//!   the model's own field, as the picture of which way up it goes on is
//!   (`app/insert_turn.rs`), drawn the first time they are shown and kept
//!   for the session.
//! * **Add body** keeps the active body of the sculpt as a model (its shape:
//!   no paint, no mask) and puts it in the brush in hand; **Add file…** a
//!   file of a kind the application opens; **Remove** takes the one in hand
//!   out of the brush, and leaves it in the library, where another brush
//!   may name it. Its name, under the row, can be changed. See
//!   `app/models.rs` for what is kept and how it is made ready.
//! * **New insert brush**, on the palette's *+ Add a brush*, makes one under
//!   the name typed there, with no models, and takes it up.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

use contracts::debug_ensures;
use iced::widget::image::Handle;
use iced::widget::{button, column, image, row, text_input};
use iced::{Element, Length};

use super::adding::{AddState, Insert, Setup};
use super::insert_turn::{Pictured, Sheet};
use super::library;
use crate::sha256::Hash;
use super::models::{self, Fineness, MOST_MODELS, Model, SIMPLE_SHAPES};
use super::presets::{Preset, Presets};
use super::{Hani, MapName};
use crate::message::{AddMessage, Message, ModelsMessage, StudioMessage};
use crate::theme;

/// A model's picture, in pixels.
pub(super) const PICTURE_WIDTH: u32 = 52;
pub(super) const PICTURE_HEIGHT: u32 = 40;

/// How far a model's picture sees across, in the model's own halves: the
/// model fills most of it.
const PICTURE_SPAN: f32 = 2.9;

/// The padding round a picture on its button.
const PAD: f32 = 2.0;

/// The insert brush in hand: its name on the palette, and its models.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Group {
    pub name: String,
    pub models: Vec<Model>,
}

impl Group {
    /// The one that comes with the application.
    fn simple_shapes() -> Self {
        Self { name: SIMPLE_SHAPES.to_string(), models: models::simple_shapes() }
    }

    /// Whether models may be added to it and taken out: it is one of the
    /// user's own, and not a brush that comes with the application or the
    /// user's version of one.
    fn is_own(&self) -> bool {
        !super::presets::core().iter().any(|came| came.name == self.name)
    }
}

/// The shape a brush of the palette's from before Simple shapes held them
/// was, by its name: the five, and Knob, a ball. A key a user put on one
/// picks Simple shapes with that shape in hand (`app/workspace.rs`).
pub(super) fn old_shape_button(name: &str) -> Option<hani_core::solid::Form> {
    use hani_core::solid::Form;
    match name {
        "Ball" | "Knob" => Some(Form::Ball),
        "Box" => Some(Form::Box),
        "Cylinder" => Some(Form::Cylinder),
        "Cone" => Some(Form::Cone),
        "Ring" => Some(Form::Torus),
        _ => None,
    }
}

/// The model `what` takes in hand, if it is one.
fn model_of(what: Insert) -> Option<Model> {
    match what {
        Insert::Shape(form) => Some(Model::BuiltIn(form)),
        Insert::Model(name) => Some(Model::Kept(name)),
        _ => None,
    }
}

/// What takes `model` in hand.
fn insert_of(model: Model) -> Insert {
    match model {
        Model::BuiltIn(form) => Insert::Shape(form),
        Model::Kept(name) => Insert::Model(name),
    }
}

impl AddState {
    /// Hold the insert brush `preset` is, if it is one, and the setup to
    /// take up: with the model last in hand in it this session, if that is
    /// still one of its.
    pub(super) fn hold_group(&mut self, preset: &Preset, mut setup: Setup) -> Setup {
        if !setup.what.is_model() {
            self.group = None;
            return setup;
        }
        let group = Group { name: preset.name.clone(), models: preset.models.clone() };
        if let Some(model) =
            self.hands.get(&group.name).filter(|model| group.models.contains(model))
        {
            setup.what = model.kind();
        }
        self.group = Some(group);
        setup
    }

    /// `what` is being taken in hand: the insert brush it is one of is held
    /// still, or, for one of the five shapes taken up some other way,
    /// *Simple shapes*; anything else is none of an insert brush's.
    #[debug_ensures(
        self.group.as_ref().is_none_or(|group| model_of(what).map_or(group.models.is_empty() && what == Insert::Nothing, |model| group.models.contains(&model))),
        "what is in hand is one of the insert brush's models, or none when it has none"
    )]
    pub(super) fn hold_group_for(&mut self, what: Insert) {
        let model = model_of(what);
        let holds = match (&self.group, model) {
            (Some(group), Some(model)) => group.models.contains(&model),
            (Some(group), None) => what == Insert::Nothing && group.models.is_empty(),
            (None, _) => false,
        };
        if !holds {
            self.group = match model {
                Some(Model::BuiltIn(_)) => Some(Group::simple_shapes()),
                _ => None,
            };
        }
        if let (Some(group), Some(model)) = (&self.group, model) {
            self.hands.insert(group.name.clone(), model);
        }
    }

    /// The models of the insert brush in hand, for the brush in hand to be
    /// compared with the palette's and kept: none when what is in hand is
    /// not an insert brush's.
    pub(super) fn models_in_hand(&self) -> Vec<Model> {
        match (self.what, &self.group) {
            (Some(what), Some(group)) if model_of(what).is_some() || what == Insert::Nothing => {
                group.models.clone()
            }
            // A kept model in hand that no insert brush in hand holds (one
            // Transform remembered from before its brush changed): a brush
            // of it alone, so that what is in hand is what would be kept.
            (Some(Insert::Model(name)), None) => vec![Model::Kept(name)],
            _ => Vec::new(),
        }
    }

    /// The insert brush in hand, while what is in hand is one of its.
    pub(super) fn group_in_hand(&self) -> Option<&Group> {
        let what = self.what?;
        if model_of(what).is_some() || what == Insert::Nothing { self.group.as_ref() } else { None }
    }
}

/// What a model's picture is kept under: what it is, and for one kept, the
/// bytes it is kept as.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum PictureOf {
    BuiltIn(u8),
    Kept(Hash),
}

fn pictures() -> std::sync::MutexGuard<'static, HashMap<PictureOf, Handle>> {
    static PICTURES: LazyLock<Mutex<HashMap<PictureOf, Handle>>> =
        LazyLock::new(|| Mutex::new(HashMap::new()));
    PICTURES.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// The pixels of a model's picture, standing as it goes on: `PICTURE_WIDTH`
/// by `PICTURE_HEIGHT` RGBA. Nothing for a model that cannot be found or
/// made ready.
pub(super) fn picture_pixels(model: Model) -> Option<Vec<u8>> {
    let sheet =
        Sheet { width: PICTURE_WIDTH, height: PICTURE_HEIGHT, span: PICTURE_SPAN, surface: false };
    match model {
        Model::BuiltIn(form) => {
            Some(super::insert_turn::small_picture(&Pictured::Shape(form), &sheet))
        }
        Model::Kept(name) => {
            let ready = models::ready(name, Fineness::Preview).ok()?;
            Some(super::insert_turn::small_picture(
                &Pictured::Model(&ready.volume, ready.extent),
                &sheet,
            ))
        }
    }
}

/// A model's picture, drawn the first time it is wanted and kept for the
/// session by what the model is made of.
fn picture(model: Model) -> Option<Handle> {
    let key = match model {
        Model::BuiltIn(form) => PictureOf::BuiltIn(form as u8),
        Model::Kept(name) => {
            PictureOf::Kept(library::library().find(library::Kind::Shape, name)?.hash)
        }
    };
    if let Some(handle) = pictures().get(&key) {
        return Some(handle.clone());
    }
    let handle = Handle::from_rgba(PICTURE_WIDTH, PICTURE_HEIGHT, picture_pixels(model)?);
    pictures().insert(key, handle.clone());
    Some(handle)
}

/// What a file's name ends in, after its last dot. On the desktop, where
/// a file too big is not read at all.
#[cfg(not(target_arch = "wasm32"))]
fn extension_of(file_name: &str) -> &str {
    file_name.rsplit_once('.').map_or("", |(_, extension)| extension)
}

/// Ask for a file to be a model, and keep it. `None` when the dialog is
/// dismissed.
async fn pick() -> Option<Result<MapName, String>> {
    let handle = rfd::AsyncFileDialog::new()
        .set_title("Model")
        .add_filter("Models", &["obj", "stl", "3mf", "hani"])
        .pick_file()
        .await?;
    let file_name = handle.file_name();
    // On the desktop a file too big to be a model is not read at all.
    #[cfg(not(target_arch = "wasm32"))]
    if let Ok(data) = std::fs::metadata(handle.path())
        && let Some(why) = models::too_big(&file_name, data.len(), extension_of(&file_name))
    {
        return Some(Err(why));
    }
    let bytes = handle.read().await;
    Some(models::keep_file(&file_name, &bytes))
}

impl Hani {
    pub(super) fn models_changed(&mut self, message: ModelsMessage) -> iced::Task<Message> {
        match message {
            ModelsMessage::Chosen(model) => {
                let held =
                    self.inserts.group_in_hand().is_some_and(|group| group.models.contains(&model));
                if held {
                    self.add_changed(AddMessage::Chosen(Some(insert_of(model))));
                    // Choosing is what the palette at the pointer was up for.
                    self.studio.popup = None;
                }
            }
            ModelsMessage::NewBrush => self.new_insert_brush(),
            ModelsMessage::BodyAdded => {
                if let Err(why) = self.add_the_body() {
                    self.status = why;
                }
            }
            ModelsMessage::FileRequested => {
                if let Err(why) = self.own_group() {
                    self.status = why;
                    return iced::Task::none();
                }
                return iced::Task::perform(pick(), |taken| {
                    Message::Models(ModelsMessage::FileTaken(taken))
                });
            }
            ModelsMessage::FileTaken(None) => {}
            ModelsMessage::FileTaken(Some(Err(why))) => {
                self.status = format!("that file cannot be a model: {why}");
            }
            ModelsMessage::FileTaken(Some(Ok(name))) => self.put_in_group(Model::Kept(name)),
            ModelsMessage::Removed => {
                if let Err(why) = self.remove_in_hand() {
                    self.status = why;
                }
            }
            ModelsMessage::Named(name) => {
                self.inserts.model_name = Some(name.chars().take(64).collect());
            }
            ModelsMessage::Renamed => {
                if let Err(why) = self.rename_in_hand() {
                    self.status = why;
                }
            }
        }
        iced::Task::none()
    }

    /// The insert brush in hand, if it is one models can be put in.
    fn own_group(&self) -> Result<&Group, String> {
        let group = self
            .inserts
            .group_in_hand()
            .ok_or_else(|| "take up an insert brush of your own first".to_string())?;
        if !group.is_own() {
            return Err(format!(
                "{} comes with the application: make an insert brush of your own to add to",
                group.name
            ));
        }
        Ok(group)
    }

    /// *New insert brush*: one under the name typed on the palette, with no
    /// models, kept and taken up.
    fn new_insert_brush(&mut self) {
        let Some(name) = super::presets::named(&self.studio.preset_name) else {
            self.status = "give the insert brush a name first".to_string();
            return;
        };
        if self.studio.presets.palette().iter().any(|(preset, _)| preset.name == name) {
            self.status = format!("there is a brush called {name} already");
            return;
        }
        let preset = Preset::insert_brush(&name);
        if !self.studio.presets.put(preset.clone()) {
            self.status = "no room for another brush: forget one first".to_string();
            return;
        }
        let written = Presets::write(&preset);
        self.studio.preset_name.clear();
        self.studio.adding = false;
        let at = self.studio.presets.palette().iter().position(|(held, _)| held.name == name);
        if let Some(at) = at {
            drop(self.studio_changed(StudioMessage::PresetChosen(at)));
        }
        self.status = match written {
            Ok(()) => format!("insert brush made: {name}"),
            Err(why) => format!("insert brush made until the application closes: {why}"),
        };
    }

    /// *Add body*: the active body's shape kept as a model, and put in the
    /// insert brush in hand.
    fn add_the_body(&mut self) -> Result<(), String> {
        self.own_group()?;
        let name = self
            .doc
            .node(self.doc.active())
            .map_or_else(|| "Body".to_string(), |node| node.name.clone());
        if self.doc.active_volume().surface_bounds().is_none() {
            return Err(format!("{name} has nothing in it to keep as a model"));
        }
        let bytes = models::exemplar_of_body(self.doc.active_volume())?;
        let kept = models::keep(&name, &bytes, models::HANI)?;
        self.put_in_group(Model::Kept(kept));
        Ok(())
    }

    /// Put `model` in the insert brush in hand, keep the brush, and take
    /// the model in hand.
    fn put_in_group(&mut self, model: Model) {
        let name = match self.own_group() {
            Ok(group) => group.name.clone(),
            Err(why) => {
                self.status = format!("{} is kept, but not in a brush: {why}", model.label());
                return;
            }
        };
        let Some(group) = self.inserts.group.as_mut() else {
            return;
        };
        if !group.models.contains(&model) {
            if group.models.len() >= MOST_MODELS {
                self.status = format!("{name} holds as many models as a brush can");
                return;
            }
            group.models.push(model);
        }
        let written = self.keep_group();
        self.add_changed(AddMessage::Chosen(Some(insert_of(model))));
        self.status = match written {
            Ok(()) => format!("{} added to {name}", model.label()),
            Err(why) => format!("{} added to {name}, {why}", model.label()),
        };
    }

    /// *Remove*: the model in hand out of the insert brush in hand. The
    /// next is in hand after it, or none when it was the last.
    fn remove_in_hand(&mut self) -> Result<(), String> {
        self.own_group()?;
        let model = self
            .inserts
            .what
            .and_then(model_of)
            .ok_or_else(|| "there is no model in hand to remove".to_string())?;
        let Some(group) = self.inserts.group.as_mut() else {
            return Ok(());
        };
        let Some(at) = group.models.iter().position(|held| *held == model) else {
            return Ok(());
        };
        group.models.remove(at);
        let next = group.models.get(at).or(group.models.last()).copied();
        let name = group.name.clone();
        let written = self.keep_group();
        self.add_changed(AddMessage::Chosen(Some(next.map_or(Insert::Nothing, insert_of))));
        self.status = match written {
            Ok(()) => format!("{} taken out of {name}", model.label()),
            Err(why) => format!("{} taken out of {name}, {why}", model.label()),
        };
        Ok(())
    }

    /// The model in hand called what was typed: its new name in the
    /// library and in the insert brush in hand. Its old name goes on
    /// finding it, so another brush that named it still does.
    fn rename_in_hand(&mut self) -> Result<(), String> {
        self.own_group()?;
        let Some(Model::Kept(from)) = self.inserts.what.and_then(model_of) else {
            return Err("a shape that comes with the application keeps its name".to_string());
        };
        let Some(typed) = self.inserts.model_name.take() else {
            return Ok(());
        };
        if typed.trim() == from.as_str() {
            return Ok(());
        }
        let to = models::rename(from, &typed)?;
        let renamed = Model::Kept(to);
        let Some(group) = self.inserts.group.as_mut() else {
            return Ok(());
        };
        for held in &mut group.models {
            if *held == Model::Kept(from) {
                *held = renamed;
            }
        }
        let written = self.keep_group();
        self.add_changed(AddMessage::Chosen(Some(insert_of(renamed))));
        self.status = match written {
            Ok(()) => format!("{} is called {} now", from.as_str(), to.as_str()),
            Err(why) => format!("{} is called {} now, {why}", from.as_str(), to.as_str()),
        };
        Ok(())
    }

    /// Keep the insert brush in hand with the models it now has: its
    /// brush on the palette, and its file. Only its models change: what
    /// else is changed in hand and not saved stays changed.
    fn keep_group(&mut self) -> Result<(), String> {
        let Some(group) = self.inserts.group.clone() else {
            return Ok(());
        };
        let palette = self.studio.presets.palette();
        let Some(kept) = palette.iter().find(|(preset, _)| preset.name == group.name) else {
            return Err(format!("but {} is not on the palette any more", group.name));
        };
        let preset = Preset { models: group.models.clone(), ..kept.0.clone() }.settled();
        drop(palette);
        if !self.studio.presets.put(preset.clone()) {
            return Err("but there is no room to keep the brush".to_string());
        }
        Presets::write(&preset).map_err(|why| format!("kept until the application closes: {why}"))
    }

    /// A row of the insert brush in hand's models, each its picture, the
    /// one in hand lit, wrapping at the width there is.
    fn model_row(&self) -> Option<Element<'_, Message>> {
        let group = self.inserts.group_in_hand()?;
        let in_hand = self.inserts.what.and_then(model_of);
        let tiles = group.models.iter().map(|model| {
            let lit = in_hand == Some(*model);
            let face: Element<'_, Message> = match picture(*model) {
                Some(handle) => image(handle)
                    .width(Length::Fixed(PICTURE_WIDTH as f32))
                    .height(Length::Fixed(PICTURE_HEIGHT as f32))
                    .into(),
                // A model that cannot be read is still listed, to be taken
                // out: its name stands for its picture.
                None => iced::widget::text(model.label().to_string())
                    .size(theme::CAPTION_SIZE)
                    .width(Length::Fixed(PICTURE_WIDTH as f32))
                    .height(Length::Fixed(PICTURE_HEIGHT as f32))
                    .into(),
            };
            crate::ui::tip(
                button(face)
                    .padding(PAD)
                    .style(if lit { theme::tool_button_active } else { theme::tool_button })
                    .on_press(Message::Models(ModelsMessage::Chosen(*model))),
                model.label().to_string(),
            )
        });
        Some(row(tiles).spacing(theme::S1).wrap().vertical_spacing(theme::S1).into())
    }

    /// MODELS, for an insert brush: its models to choose from, and for
    /// one of the user's own, adding and taking out, and the name of the
    /// one in hand.
    pub(super) fn models_block(&self) -> Option<Element<'_, Message>> {
        let group = self.inserts.group_in_hand()?;
        let send = |message: ModelsMessage| Message::Models(message);
        let mut block = column![].spacing(theme::S1);
        if let Some(row) = self.model_row() {
            block = block.push(row);
        }
        if !group.is_own() {
            return Some(block.into());
        }
        let in_hand = self.inserts.what.and_then(model_of);
        block = block.push(
            row![
                crate::ui::tip(
                    crate::ui::button_secondary("Add body", Some(send(ModelsMessage::BodyAdded))),
                    "Keep the active body's shape as a model of this brush",
                ),
                crate::ui::tip(
                    crate::ui::button_secondary(
                        "Add file\u{2026}",
                        Some(send(ModelsMessage::FileRequested))
                    ),
                    "Keep an OBJ, STL, 3MF or HaniSculpt file as a model of this brush",
                ),
                crate::ui::tip(
                    crate::ui::button_secondary(
                        "Remove",
                        in_hand.map(|_| send(ModelsMessage::Removed))
                    ),
                    "Take the model in hand out of this brush",
                ),
            ]
            .spacing(theme::S1),
        );
        if let Some(Model::Kept(name)) = in_hand {
            let shown =
                self.inserts.model_name.clone().unwrap_or_else(|| name.as_str().to_string());
            block = block.push(crate::ui::tip(
                text_input("name this model", &shown)
                    .on_input(move |typed| send(ModelsMessage::Named(typed)))
                    .on_submit(send(ModelsMessage::Renamed))
                    .padding(theme::PAD_FIELD)
                    .size(theme::LABEL_SIZE)
                    .width(Length::Fill),
                "The model's name; Enter gives it",
            ));
        }
        Some(block.into())
    }

    /// The models of the insert brush in hand, for the palette at the
    /// pointer: the row alone.
    pub(super) fn popup_models(&self) -> Element<'_, Message> {
        self.model_row().unwrap_or_else(|| column![].into())
    }

    /// Roughly how tall [`Hani::popup_models`] comes out across `width`.
    pub(super) fn popup_models_height(&self, width: f32) -> f32 {
        let Some(group) = self.inserts.group_in_hand() else {
            return 0.0;
        };
        let tile = PICTURE_WIDTH as f32 + PAD * 2.0 + theme::S1;
        let across = ((width - theme::S3 * 2.0) / tile).floor().max(1.0) as usize;
        let rows = group.models.len().div_ceil(across);
        rows as f32 * (PICTURE_HEIGHT as f32 + PAD * 2.0 + theme::S1) + theme::S2
    }
}

#[cfg(test)]
mod tests;
