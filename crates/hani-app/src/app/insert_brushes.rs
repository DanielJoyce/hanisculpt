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
//!   shapes that were five buttons. A brush that names one of the five and
//!   no models (`Post = add:Cone, lift:1`) is a brush of those five with
//!   that one in hand. Neither it nor any brush that came with the
//!   application can have models added or taken out, or be renamed.
//! * **With one in hand**, its models are a row of pictures, wrapping, in
//!   MODELS and in the palette at the pointer ([`Hani::models_block`],
//!   [`Hani::popup_models`]); the one in hand is lit, and a press on it
//!   takes it in hand. The pictures are traced on the processor against
//!   the model's own field, as the picture of which way up it goes on is
//!   (`app/insert_turn.rs`), drawn the first time they are shown and kept
//!   (`app/pictures.rs`).
//! * **Add body** keeps the active body of the sculpt as a model (its shape:
//!   no paint, no mask) and puts it in the brush in hand; **Add file…** a
//!   file of a kind the application opens; **Remove** takes the one in hand
//!   out of the brush, and leaves it in the library, where another brush
//!   may name it. Its name, under the row, can be changed. See
//!   `app/models.rs` for what is kept and how it is made ready.
//! * **New insert brush**, on the palette's *+ Add a brush*, makes one under
//!   the name typed there, with no models, and takes it up.

use contracts::debug_ensures;
use iced::widget::image::Handle;
use iced::widget::{button, column, image, row, text_input};
use iced::{Element, Length};

use super::adding::{AddState, Insert, Setup};
use super::cache::Cache;
use super::insert_turn::{Pictured, Sheet};
use super::library;
use super::models::{self, Asking, MOST_MODELS, Model, SIMPLE_SHAPES};
use super::presets::{Preset, Presets};
use super::read_room::ReadRoom;
use super::status::Status;
use super::{Hani, MapName};
use crate::app::{AddMessage, StudioMessage};
use crate::message::Message;
use crate::sha256::Hash;
use crate::theme;

/// A model's picture on its button, in logical pixels.
pub(super) const PICTURE_WIDTH: usize = 52;
pub(super) const PICTURE_HEIGHT: usize = 40;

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

    /// Whether `what` is one of the models of the insert brush in hand.
    pub(super) fn group_holds(&self, what: Insert) -> bool {
        let group = self.group.as_ref();
        group.is_some_and(|group| model_of(what).is_some_and(|of| group.models.contains(&of)))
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
pub(super) enum PictureOf {
    BuiltIn(u8),
    Kept(Hash),
}

/// A picture kept, one a model, with what it was made at: its pixels, and
/// the memory ceiling, as a model kept as a project may be past another
/// (`app/ceiling.rs`).
#[derive(Clone)]
pub(super) struct Kept {
    size: (u32, u32),
    ceiling: u64,
    handle: Handle,
}

/// How many models' pictures are kept: more than twice what an insert brush
/// holds ([`MOST_MODELS`]), and all one shows if it holds more
/// (`app/cache.rs`). At 33 kB each at 200% (arithmetic), 4 MB.
const MOST_MODEL_PICTURES: usize = 128;

/// The pictures of the models of insert brushes, in the window's own cache of
/// them (`app/pictures.rs`).
pub(super) struct ModelPictures(pub(super) Cache<PictureOf, Kept>);

impl Default for ModelPictures {
    fn default() -> Self {
        Self(Cache::of_count(MOST_MODEL_PICTURES))
    }
}

/// The pixels of a model's picture, standing as it goes on: RGBA, `width` by
/// `height`. Nothing for a model that cannot be found or
/// made ready, or is not yet (`app/models.rs`).
fn drawn(model: Model, asking: &Asking, (width, height): (u32, u32)) -> Option<Vec<u8>> {
    let sheet = Sheet { width, height, span: PICTURE_SPAN, surface: false };
    match model {
        Model::BuiltIn(form) => {
            Some(super::insert_turn::small_picture(&Pictured::Shape(form), &sheet))
        }
        Model::Kept(name) => {
            let ready = models::ready_to_picture(name, asking).ok()?;
            Some(super::insert_turn::small_picture(
                &Pictured::Model(&ready.volume, ready.extent),
                &sheet,
            ))
        }
    }
}

/// A model's picture at `size` in pixels, drawn the first time it is wanted
/// and kept in `pictures` by what the model is made of. One wanted at
/// another size takes the place of the one kept. A kept model's is drawn again
/// when the memory ceiling has changed too, so that one the ceiling refuses to
/// set down shows no picture, and shows it once the ceiling is raised (issue
/// 607). One there was no room for is asked for again
/// (`models::ready_to_picture`).
fn picture(
    pictures: &ModelPictures,
    model: Model,
    asking: &Asking,
    size: (u32, u32),
) -> Option<Handle> {
    let key = match model {
        Model::BuiltIn(form) => PictureOf::BuiltIn(form as u8),
        Model::Kept(name) => {
            PictureOf::Kept(library::library().find(library::Kind::Shape, name)?.hash)
        }
    };
    let ceiling = asking.room.ceiling();
    let will_do = |kept: &Kept| {
        kept.size == size && (matches!(key, PictureOf::BuiltIn(_)) || kept.ceiling == ceiling)
    };
    if let Some(kept) = pictures.0.get_if(&key, will_do) {
        return Some(kept.handle);
    }
    let handle = Handle::from_rgba(size.0, size.1, drawn(model, asking, size)?);
    pictures.0.put(key, Kept { size, ceiling, handle: handle.clone() });
    Some(handle)
}

/// Ask for a file to be a model, and keep it. `None` when the dialog is
/// dismissed. A file too big to be a model is refused by `files::pick`
/// before it is read, on the desktop and in a browser, and a project
/// there is no `room` for as it is read (`app/models.rs`).
async fn pick(
    near: crate::last_folder::LastFolder,
    room: ReadRoom,
) -> Option<Result<MapName, String>> {
    let picked = crate::files::pick(near, "Model", models::READABLE).await?;
    Some(
        picked.map_err(|refused| refused.to_string()).and_then(
            |crate::files::Picked { name, bytes }| models::keep_file(&name, &bytes, room),
        ),
    )
}

/// The controls of an insert brush's models.
#[derive(Debug, Clone, PartialEq)]
pub enum ModelsMessage {
    /// Take this model of the insert brush in hand in hand.
    Chosen(crate::app::Model),
    /// Make an insert brush under the name typed on the palette.
    NewBrush,
    /// Put the active body of the sculpt into the insert brush in hand.
    BodyAdded,
    /// Ask for a file to put into the insert brush in hand.
    FileRequested,
    /// The file was read and kept, or why not, or the dialog was
    /// dismissed.
    FileTaken(Option<Result<crate::app::MapName, String>>),
    /// The place for the picture of a model that is not made ready came into
    /// view (`app/making.rs`).
    PictureWanted(crate::app::MapName),
    /// A making of that number is over: the model made ready, or why not.
    Made {
        name: crate::app::MapName,
        number: u64,
        made: Result<std::sync::Arc<crate::app::ReadyModel>, String>,
    },
    /// Take the model in hand out of the insert brush in hand.
    Removed,
    /// The name being typed for the model in hand, and its being given.
    Named(String),
    Renamed,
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
                    self.close_palette();
                }
            }
            ModelsMessage::NewBrush => self.new_insert_brush(),
            ModelsMessage::BodyAdded => {
                if let Err(why) = self.add_the_body() {
                    self.status = Status::refused(why);
                }
            }
            ModelsMessage::FileRequested => {
                if let Err(why) = self.own_group() {
                    self.status = Status::refused(why);
                    return iced::Task::none();
                }
                return iced::Task::perform(
                    pick(self.last_folder.clone(), self.read_room()),
                    |taken| Message::Models(ModelsMessage::FileTaken(taken)),
                );
            }
            ModelsMessage::FileTaken(None) => {}
            ModelsMessage::FileTaken(Some(Err(why))) => {
                self.status = Status::refused(format!("that file cannot be a model: {why}"));
            }
            ModelsMessage::FileTaken(Some(Ok(name))) => self.put_in_group(Model::Kept(name)),
            ModelsMessage::PictureWanted(name) => self.picture_wanted(name),
            ModelsMessage::Made { name, number, made } => self.model_made(name, number, made),
            ModelsMessage::Removed => {
                if let Err(why) = self.remove_in_hand() {
                    self.status = Status::refused(why);
                }
            }
            ModelsMessage::Named(name) => {
                self.inserts.model_name = Some(name.chars().take(64).collect());
            }
            ModelsMessage::Renamed => {
                if let Err(why) = self.rename_in_hand() {
                    self.status = Status::refused(why);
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
        let name = match self.studio.presets.new_name(&self.places, &self.studio.preset_name) {
            Ok(name) => name,
            Err(refused) => {
                self.status = Status::refused(refused.to_string());
                return;
            }
        };
        let preset = Preset::insert_brush(&name);
        if !self.studio.presets.put(preset.clone()) {
            self.status = Status::refused("no room for another brush: forget one first");
            return;
        }
        let written = Presets::write(&self.places, &preset);
        self.studio.preset_name.clear();
        self.studio.adding = false;
        let at = self.studio.presets.palette().iter().position(|(held, _)| held.name == name);
        if let Some(at) = at {
            drop(self.studio_changed(StudioMessage::PresetChosen(at)));
        }
        self.status = match written {
            Ok(()) => Status::told(format!("insert brush made: {name}")),
            Err(why) => Status::refused(crate::files::not_kept(&name, why)),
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
        let bytes = models::exemplar_of_body(self.doc.active_volume(), self.ceiling)?;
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
                self.status = Status::refused(format!(
                    "{} is kept, but not in a brush: {why}",
                    model.label()
                ));
                return;
            }
        };
        let Some(group) = self.inserts.group.as_mut() else {
            return;
        };
        if !group.models.contains(&model) {
            if group.models.len() >= MOST_MODELS {
                self.status =
                    Status::refused(format!("{name} holds as many models as a brush can"));
                return;
            }
            group.models.push(model);
        }
        let written = self.keep_group();
        self.add_changed(AddMessage::Chosen(Some(insert_of(model))));
        self.status = match written {
            Ok(()) => Status::told(format!("{} added to {name}", model.label())),
            Err(why) => Status::refused(format!("{} added to {name}; {why}", model.label())),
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
            Ok(()) => Status::told(format!("{} taken out of {name}", model.label())),
            Err(why) => Status::refused(format!("{} taken out of {name}; {why}", model.label())),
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
            Ok(()) => Status::told(format!("{} is called {} now", from.as_str(), to.as_str())),
            Err(why) => {
                Status::refused(format!("{} is called {} now; {why}", from.as_str(), to.as_str()))
            }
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
            return Err(format!("{} is not on the palette any more", group.name));
        };
        let preset = Preset { models: group.models.clone(), ..kept.0.clone() }.settled();
        drop(palette);
        if !self.studio.presets.put(preset.clone()) {
            return Err("there is no room to keep the brush".to_string());
        }
        Presets::write(&self.places, &preset)
            .map_err(|why| crate::files::not_kept(&group.name, why))
    }

    /// A model's picture, at the pixels it has on its button.
    pub(super) fn model_picture(&self, model: Model) -> Option<Handle> {
        self.model_picture_of(model, &self.asking())
    }

    /// [`Hani::model_picture`], of a model that may be in `asking`.
    pub(super) fn model_picture_of(&self, model: Model, asking: &Asking) -> Option<Handle> {
        let pixels = |logical| self.picture_pixels(logical) as u32;
        let size = (pixels(PICTURE_WIDTH), pixels(PICTURE_HEIGHT));
        picture(&self.pictures.models, model, asking, size)
    }

    /// `face`, which has no picture of `model` in it because that is not made
    /// ready yet, asking for that once it is seen (`app/making.rs`); or `face`
    /// as it is.
    pub(super) fn asks_for_its_model<'a>(
        &self,
        model: Model,
        face: Element<'a, Message>,
    ) -> Element<'a, Message> {
        let asking = self.asking();
        match model {
            Model::Kept(name) if asking.beside && models::is_yet_to_be_made(name, &asking) => {
                iced::widget::sensor(face)
                    .key(name)
                    .on_show(move |_| Message::Models(ModelsMessage::PictureWanted(name)))
                    .into()
            }
            _ => face,
        }
    }

    /// A row of the insert brush in hand's models, each its picture, the
    /// one in hand lit, wrapping at the width there is.
    fn model_row(&self) -> Option<Element<'_, Message>> {
        let group = self.inserts.group_in_hand()?;
        let in_hand = self.inserts.what.and_then(model_of);
        let tiles = group.models.iter().map(|model| {
            let lit = in_hand == Some(*model);
            let face: Element<'_, Message> = match self.model_picture(*model) {
                Some(handle) => image(handle)
                    .width(Length::Fixed(PICTURE_WIDTH as f32))
                    .height(Length::Fixed(PICTURE_HEIGHT as f32))
                    .into(),
                // A model that cannot be read is still listed, to be taken
                // out: its name stands for its picture.
                // One not made ready yet is asked for as it comes into view.
                None => {
                    let name = iced::widget::text(model.label().to_string())
                        .size(theme::CAPTION_SIZE)
                        .width(Length::Fixed(PICTURE_WIDTH as f32))
                        .height(Length::Fixed(PICTURE_HEIGHT as f32));
                    self.asks_for_its_model(*model, name.into())
                }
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
                    "The active body's shape, as a model of this brush",
                ),
                crate::ui::tip(
                    crate::ui::button_secondary(
                        "Add file\u{2026}",
                        Some(send(ModelsMessage::FileRequested))
                    ),
                    "An OBJ, STL, 3MF or HaniSculpt file",
                ),
                crate::ui::button_secondary(
                    "Remove",
                    in_hand.map(|_| send(ModelsMessage::Removed))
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
}

#[cfg(test)]
mod tests;
