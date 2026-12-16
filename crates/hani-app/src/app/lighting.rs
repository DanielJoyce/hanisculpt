// SPDX-License-Identifier: AGPL-3.0-only

//! The Lighting block: the lights, the global light and the unpainted
//! surface's material, set while looking at the model. Issue 203, stage
//! two; stage one is the lighting model itself (`hani_gpu::lights`).
//!
//! Asked for by the maintainer on 2026-11-27: "Maybe a way to set lights
//! which move with the camera vs a global illumination vs lights fixed
//! globally", and of the materials: "grey polystyrene, green stuff ( epoxy
//! clay ), pewter and resin", then "let them choose the color of plastic
//! and resin, but pewter and greenstuff stay fixed."
//!
//! # Where it is
//!
//! LIGHTING is the first section of the dock's second tab in every
//! workspace, and View > Lighting opens it there (and shuts it). Lights are
//! set by looking at the model, so the block is beside the model and not a
//! card over it; and the view is the same in Sculpt and in Paint, so the
//! block is the same in both. It starts shut, a heading of one line.
//!
//! # What it holds
//!
//! - A preset, each one press: [`Preset`]. One is always lit, and the
//!   lights shown are its own: changing any of them changes that preset's
//!   lights, and it stays lit. Each preset remembers its lights as they
//!   were left ([`Lights`], `Setting::others`): choosing another shows that
//!   one's as it was left, or as shipped if it never was changed, and
//!   coming back shows the first's as it was left. The one lit pressed
//!   again changes nothing. Issue 372, of the way it was until then: "Adjusting
//!   sliders in lighting causes lighting button to become deselected.
//!   Selecting the lighting button again causes the changes to be
//!   forgotten".
//! - Up to four lights ([`Lamp`]), one shown at a time: on or off, with the
//!   camera or fixed in the world, its direction as two angles (round the
//!   model and up from level, `hani_gpu::rigs`), its strength, its colour,
//!   and under Shape how far past side-on it reaches, how fast it fades
//!   there and how much of a highlight it casts. Those three are what
//!   Studio's lights have that a plain light does not (the matcap's key
//!   wraps and its fill casts no highlight), and since they are kept they
//!   have their controls.
//! - The global light: its strength, the sky's colour and the ground's.
//! - Reset, which puts back the lit preset's lights as shipped and leaves
//!   the other presets' lights and the material alone. Until issue 372 it
//!   put back Studio's; with every preset remembering, that would have
//!   left no way back to a preset as shipped.
//!
//! UNPAINTED MATERIAL, a section of its own under it, holds the material of
//! every body where it is unpainted, and the colours of the two that take
//! one, each kept apart from the other; and a Reset of its own, which puts
//! back the clay and the two colours and leaves the lights alone (issue
//! 345: "345 each gets its own").
//!
//! A light that is off is kept in its place, its colour nought in the
//! block, so that the first light stays the first (a material's `key`
//! colour is lit by it).
//!
//! # Kept
//!
//! All of it, in `lighting.conf` under the configuration directory, a
//! `key = value` file (`paths::entries`). Written half a second after the
//! last change, from the frame tick, so a slider's drag or a field typed
//! into is one write and not sixty a second. Read at start, in
//! `Hani::new` and not in what the tests build through. What cannot be read
//! (a number that is not one or out of its range, more than four lights, a
//! name nobody knows) is the default for that value, and a missing file is
//! the defaults. The lit preset is kept by its name, and each preset whose
//! lights are not as shipped has them kept under its name
//! (`overhead.global`, `overhead.light1.strength`). A preset as shipped is
//! kept by its name alone and read back as that preset, so a preset whose
//! numbers a later build tunes follows the build, unless its lights have
//! been changed. *Reset* is how a changed preset follows the build again:
//! the numbers shown are rounded (a light's angles to the degree, a colour
//! to a level of 255), so a preset set back by hand is in general not
//! what it shipped with, and keeps its own block. A file from before issue 372 kept one
//! rig: a preset's name is read as that preset as shipped, and `preset =
//! own` with its lights as Studio with those lights. In a browser there is
//! no file, and nothing is kept (`docs/WEB.md`).

use std::ops::RangeInclusive;

use contracts::debug_ensures;
use hani_gpu::lights::{
    Light, LightBlock, MAX_LIGHTS, Material, POLYSTYRENE_GREY, RESIN_GREY, RESIN_TAN, RESIN_WHITE,
    Rig,
};
use hani_gpu::rigs;
use iced::widget::{checkbox, column, container, pick_list, row, space, text};
use iced::{Alignment, Element, Length};
use web_time::Instant;

use super::Hani;
use super::colour_field;
use crate::message::{DockTab, Message, PanelSection};
use crate::theme;

/// The settings file.
const FILE: &str = "lighting.conf";

/// How long after the last change the file is written.
const STILL_FOR: f32 = 0.5;

/// How strong the global light can be set.
pub(super) const GLOBAL: RangeInclusive<f32> = 0.0..=2.0;

/// A ready-made rig, each one press. See `hani_gpu::rigs`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Preset {
    Studio,
    Lightbox,
    Overhead,
    Sky,
}

impl Preset {
    pub const ALL: [Preset; 4] = [Preset::Studio, Preset::Lightbox, Preset::Overhead, Preset::Sky];

    pub fn label(self) -> &'static str {
        match self {
            Preset::Studio => "Studio",
            Preset::Lightbox => "Lightbox",
            Preset::Overhead => "Overhead",
            Preset::Sky => "Sky",
        }
    }

    /// Its name in the file.
    fn slug(self) -> &'static str {
        match self {
            Preset::Studio => "studio",
            Preset::Lightbox => "lightbox",
            Preset::Overhead => "overhead",
            Preset::Sky => "sky",
        }
    }

    fn from_slug(slug: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|preset| preset.slug() == slug)
    }

    pub fn rig(self) -> Rig {
        match self {
            Preset::Studio => rigs::studio(),
            Preset::Lightbox => rigs::lightbox(),
            Preset::Overhead => rigs::overhead(),
            Preset::Sky => rigs::sky(),
        }
    }

    /// What it does to the picture, on hover.
    fn tip(self) -> &'static str {
        match self {
            Preset::Studio => "The usual lights, turning with the view",
            Preset::Lightbox => "Key, fill and rim fixed round the model: turning moves the shine",
            Preset::Overhead => "One strong light from above, and a sky",
            Preset::Sky => "Only the sky and the ground, no light of its own",
        }
    }
}

/// The material of every body where it is unpainted. The two that take a
/// colour take it from [`Setting::polystyrene`] and [`Setting::resin`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Unpainted {
    #[default]
    Clay,
    Polystyrene,
    GreenStuff,
    Pewter,
    Resin,
}

impl Unpainted {
    pub const ALL: [Unpainted; 5] = [
        Unpainted::Clay,
        Unpainted::Polystyrene,
        Unpainted::GreenStuff,
        Unpainted::Pewter,
        Unpainted::Resin,
    ];

    fn slug(self) -> &'static str {
        match self {
            Unpainted::Clay => "clay",
            Unpainted::Polystyrene => "polystyrene",
            Unpainted::GreenStuff => "green-stuff",
            Unpainted::Pewter => "pewter",
            Unpainted::Resin => "resin",
        }
    }

    fn from_slug(slug: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|each| each.slug() == slug)
    }
}

impl std::fmt::Display for Unpainted {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let material = match self {
            Unpainted::Clay => Material::Clay,
            Unpainted::Polystyrene => Material::Polystyrene(POLYSTYRENE_GREY),
            Unpainted::GreenStuff => Material::GreenStuff,
            Unpainted::Pewter => Material::Pewter,
            Unpainted::Resin => Material::Resin(RESIN_WHITE),
        };
        f.write_str(material.label())
    }
}

/// A colour the block sets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tint {
    /// The light at this place in the rig.
    Light(usize),
    Sky,
    Ground,
    Polystyrene,
    Resin,
}

/// One of a light's numbers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LampNumber {
    /// Degrees round the model: 0 in front, 90 to the right.
    Round,
    /// Degrees up from level.
    Up,
    Strength,
    /// How far past side-on it reaches, as a cosine.
    Wrap,
    /// The power its light fades by toward side-on.
    Falloff,
    /// How much of a highlight it casts, 0..=1.
    Highlight,
}

impl LampNumber {
    pub const ALL: [LampNumber; 6] = [
        LampNumber::Round,
        LampNumber::Up,
        LampNumber::Strength,
        LampNumber::Wrap,
        LampNumber::Falloff,
        LampNumber::Highlight,
    ];

    pub fn range(self) -> RangeInclusive<f32> {
        match self {
            LampNumber::Round => 0.0..=360.0,
            LampNumber::Up => -90.0..=90.0,
            LampNumber::Strength => 0.0..=3.0,
            LampNumber::Wrap => 0.0..=1.0,
            LampNumber::Falloff => 0.5..=4.0,
            LampNumber::Highlight => 0.0..=1.0,
        }
    }

    /// Its draft's key, and its name in the file.
    fn key(self) -> &'static str {
        match self {
            LampNumber::Round => "lighting.round",
            LampNumber::Up => "lighting.up",
            LampNumber::Strength => "lighting.strength",
            LampNumber::Wrap => "lighting.wrap",
            LampNumber::Falloff => "lighting.falloff",
            LampNumber::Highlight => "lighting.highlight",
        }
    }

    fn label(self) -> &'static str {
        match self {
            LampNumber::Round => "Round",
            LampNumber::Up => "Up",
            LampNumber::Strength => "Strength",
            LampNumber::Wrap => "Wrap",
            LampNumber::Falloff => "Falloff",
            LampNumber::Highlight => "Highlight",
        }
    }

    fn tip(self) -> &'static str {
        match self {
            LampNumber::Round => "0 in front, 90 right, 180 behind, 270 left",
            LampNumber::Up => "0 level, 90 straight above, -90 straight below",
            LampNumber::Strength => "1 is a full light",
            LampNumber::Wrap => "How far round past side-on it lights the form",
            LampNumber::Falloff => "How fast it fades toward side-on",
            LampNumber::Highlight => "How much of a shine it puts on the surface",
        }
    }
}

/// One light as the block sets it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Lamp {
    pub on: bool,
    pub with_camera: bool,
    pub round: f32,
    pub up: f32,
    pub strength: f32,
    /// Linear RGB, 0..=1, as the rig holds it.
    pub colour: [f32; 3],
    pub wrap: f32,
    pub falloff: f32,
    pub highlight: f32,
}

impl Lamp {
    /// A rig's light.
    pub fn of(light: &Light) -> Self {
        let (round, up) = rigs::angles(light.direction);
        Self {
            on: true,
            with_camera: light.with_camera,
            round,
            up,
            strength: light.strength,
            colour: light.colour,
            wrap: light.wrap,
            falloff: light.falloff,
            highlight: light.highlight,
        }
    }

    /// The light it is in the rig. One that is off has no strength.
    pub fn light(&self) -> Light {
        Light {
            wrap: self.wrap,
            falloff: self.falloff,
            highlight: self.highlight,
            ..Light::new(
                rigs::toward(self.round, self.up),
                self.colour,
                if self.on { self.strength } else { 0.0 },
                self.with_camera,
            )
        }
    }

    /// What Add puts in: a plain white light fixed in the world, high on
    /// the front right, at half strength. Also what a light's value that
    /// cannot be read from the file is.
    pub fn added() -> Self {
        Self::of(&Light::new(rigs::toward(45.0, 30.0), [1.0; 3], 0.5, false))
    }

    pub fn number(&self, which: LampNumber) -> f32 {
        match which {
            LampNumber::Round => self.round,
            LampNumber::Up => self.up,
            LampNumber::Strength => self.strength,
            LampNumber::Wrap => self.wrap,
            LampNumber::Falloff => self.falloff,
            LampNumber::Highlight => self.highlight,
        }
    }

    fn set(&mut self, which: LampNumber, value: f32) {
        let value = value.clamp(*which.range().start(), *which.range().end());
        match which {
            LampNumber::Round => self.round = value,
            LampNumber::Up => self.up = value,
            LampNumber::Strength => self.strength = value,
            LampNumber::Wrap => self.wrap = value,
            LampNumber::Falloff => self.falloff = value,
            LampNumber::Highlight => self.highlight = value,
        }
    }
}

/// One preset's lights: its lamps and its global light (issue 372).
#[derive(Debug, Clone, PartialEq)]
pub struct Lights {
    /// At most [`MAX_LIGHTS`].
    pub lamps: Vec<Lamp>,
    pub global: f32,
    /// Linear RGB, 0..=1.
    pub sky: [f32; 3],
    pub ground: [f32; 3],
}

impl Lights {
    /// A preset's lights as shipped.
    pub fn shipped(preset: Preset) -> Self {
        let rig = preset.rig();
        Self {
            lamps: rig.lights.iter().take(MAX_LIGHTS).map(Lamp::of).collect(),
            global: rig.global,
            sky: rig.sky,
            ground: rig.ground,
        }
    }
}

/// Everything the block sets, which is everything kept.
#[derive(Debug, Clone, PartialEq)]
pub struct Setting {
    /// The preset lit, whose lights the next four are, changed or not.
    pub preset: Preset,
    /// At most [`MAX_LIGHTS`].
    pub lamps: Vec<Lamp>,
    pub global: f32,
    /// Linear RGB, 0..=1.
    pub sky: [f32; 3],
    pub ground: [f32; 3],
    /// The lights of each preset that is not lit, in the order of
    /// [`Preset::ALL`], as they were left: `None` for one as shipped, and
    /// always for the one lit.
    pub others: [Option<Lights>; 4],
    pub material: Unpainted,
    /// sRGB, as `hani_gpu::lights::Material` takes them.
    pub polystyrene: [u8; 3],
    pub resin: [u8; 3],
}

impl Default for Setting {
    /// Studio as shipped and the clay: the viewport as it has always been.
    fn default() -> Self {
        let studio = Lights::shipped(Preset::Studio);
        Self {
            preset: Preset::Studio,
            lamps: studio.lamps,
            global: studio.global,
            sky: studio.sky,
            ground: studio.ground,
            others: Default::default(),
            material: Unpainted::Clay,
            polystyrene: POLYSTYRENE_GREY,
            resin: RESIN_WHITE,
        }
    }
}

impl Setting {
    /// The lit preset's lights, as they are.
    pub fn lights(&self) -> Lights {
        Lights {
            lamps: self.lamps.clone(),
            global: self.global,
            sky: self.sky,
            ground: self.ground,
        }
    }

    /// Show `lights` as the lit preset's.
    fn put(&mut self, lights: Lights) {
        self.lamps = lights.lamps;
        self.global = lights.global;
        self.sky = lights.sky;
        self.ground = lights.ground;
    }

    /// A preset's lights: the lit one's as they are, another's as it was
    /// left, or as shipped.
    pub fn lights_of(&self, preset: Preset) -> Lights {
        if preset == self.preset {
            self.lights()
        } else {
            self.others[preset as usize].clone().unwrap_or_else(|| Lights::shipped(preset))
        }
    }

    /// Light `preset`. The one lit keeps its lights as they are, and
    /// `preset`'s are shown as it was left, or as shipped if it never was
    /// changed. The one lit pressed again changes nothing. Lights left as
    /// shipped (never changed, or reset) are kept as `None`.
    #[debug_ensures(self.preset == preset && self.others[preset as usize].is_none())]
    fn choose(&mut self, preset: Preset) {
        if preset == self.preset {
            return;
        }
        let left = self.lights();
        self.others[self.preset as usize] = (left != Lights::shipped(self.preset)).then_some(left);
        let shown = self.others[preset as usize].take().unwrap_or_else(|| Lights::shipped(preset));
        self.preset = preset;
        self.put(shown);
    }

    /// LIGHTING's Reset: the lit preset's lights as shipped. The other
    /// presets' and the material are as they are.
    fn reset_lights(&mut self) {
        self.put(Lights::shipped(self.preset));
    }

    /// UNPAINTED MATERIAL's Reset: the clay, and each colour its own
    /// default, the lights as they are.
    fn reset_material(&mut self) {
        let usual = Self::default();
        self.material = usual.material;
        self.polystyrene = usual.polystyrene;
        self.resin = usual.resin;
    }

    /// The rig the renderer is given.
    pub fn rig(&self) -> Rig {
        Rig {
            lights: self.lamps.iter().map(Lamp::light).collect(),
            global: self.global,
            sky: self.sky,
            ground: self.ground,
        }
    }

    /// The material the renderer is given.
    pub fn material(&self) -> Material {
        match self.material {
            Unpainted::Clay => Material::Clay,
            Unpainted::Polystyrene => Material::Polystyrene(self.polystyrene),
            Unpainted::GreenStuff => Material::GreenStuff,
            Unpainted::Pewter => Material::Pewter,
            Unpainted::Resin => Material::Resin(self.resin),
        }
    }

    pub fn block(&self) -> LightBlock {
        LightBlock::new(&self.rig(), self.material())
    }

    /// A colour, in sRGB as the colour control shows it. `None` for a light
    /// there is not.
    pub fn tint(&self, tint: Tint) -> Option<[u8; 3]> {
        let srgb = hani_core::paint::srgb;
        Some(match tint {
            Tint::Light(at) => srgb(self.lamps.get(at)?.colour),
            Tint::Sky => srgb(self.sky),
            Tint::Ground => srgb(self.ground),
            Tint::Polystyrene => self.polystyrene,
            Tint::Resin => self.resin,
        })
    }

    fn set_tint(&mut self, tint: Tint, rgb: [u8; 3]) {
        let linear = hani_core::paint::linear(rgb);
        match tint {
            Tint::Light(at) => {
                if let Some(lamp) = self.lamps.get_mut(at) {
                    lamp.colour = linear;
                }
            }
            Tint::Sky => self.sky = linear,
            Tint::Ground => self.ground = linear,
            Tint::Polystyrene => self.polystyrene = rgb,
            Tint::Resin => self.resin = rgb,
        }
    }

    /// The file.
    pub fn to_text(&self) -> String {
        let three = |c: [f32; 3]| format!("{} {} {}", c[0], c[1], c[2]);
        let mut text = String::new();
        let mut line = |key: &str, value: String| {
            text.push_str(key);
            text.push_str(" = ");
            text.push_str(&value);
            text.push('\n');
        };
        line("preset", self.preset.slug().to_string());
        line("material", self.material.slug().to_string());
        line("polystyrene", colour_field::hex_of(self.polystyrene));
        line("resin", colour_field::hex_of(self.resin));
        // Each preset's lights, under its name, where they are not as
        // shipped: one as shipped is kept by its name alone and follows
        // the build.
        for preset in Preset::ALL {
            let lights = self.lights_of(preset);
            if lights == Lights::shipped(preset) {
                continue;
            }
            let key = |name: &str| format!("{}.{name}", preset.slug());
            line(&key("global"), lights.global.to_string());
            line(&key("sky"), three(lights.sky));
            line(&key("ground"), three(lights.ground));
            line(&key("lights"), lights.lamps.len().to_string());
            for (at, lamp) in lights.lamps.iter().enumerate() {
                let key = |name: &str| format!("{}.light{}.{name}", preset.slug(), at + 1);
                line(&key("on"), lamp.on.to_string());
                line(&key("camera"), lamp.with_camera.to_string());
                for which in LampNumber::ALL {
                    line(&key(file_name(which)), lamp.number(which).to_string());
                }
                line(&key("colour"), three(lamp.colour));
            }
        }
        text
    }

    /// What a file says, the default for whatever in it cannot be read.
    ///
    /// A file from before issue 372 kept one rig: `preset = studio` and the
    /// like, read as that preset as shipped, or `preset = own` and its
    /// lights unprefixed, read as Studio's lights so that nobody's rig is
    /// lost.
    pub fn from_text(text: &str) -> Self {
        let entries: std::collections::HashMap<&str, &str> = crate::paths::entries(text).collect();
        let mut setting = Self::default();
        let usual = setting.clone();
        let number = |key: &str, range: RangeInclusive<f32>| {
            entries
                .get(key)
                .and_then(|value| value.parse::<f32>().ok())
                .filter(|value| value.is_finite() && range.contains(value))
        };
        let colour = |key: &str| {
            let parts: Vec<f32> = entries
                .get(key)?
                .split_whitespace()
                .map(|part| part.parse::<f32>().ok().filter(|c| (0.0..=1.0).contains(c)))
                .collect::<Option<_>>()?;
            <[f32; 3]>::try_from(parts).ok()
        };
        let flag = |key: &str| match entries.get(key).copied() {
            Some("true") => Some(true),
            Some("false") => Some(false),
            _ => None,
        };
        setting.material =
            entries.get("material").and_then(|slug| Unpainted::from_slug(slug)).unwrap_or_default();
        let hex = |key: &str| entries.get(key).and_then(|value| crate::paint_index::hex(value));
        setting.polystyrene = hex("polystyrene").unwrap_or(usual.polystyrene);
        setting.resin = hex("resin").unwrap_or(usual.resin);

        // The lights under `prefix`, each value that cannot be read the
        // preset's own as shipped (a light it has not, `Lamp::added`); none
        // where their number cannot be read or is more than four.
        let lights = |prefix: &str, shipped: Lights| {
            let count = entries
                .get(format!("{prefix}lights").as_str())
                .and_then(|value| value.parse::<usize>().ok())
                .filter(|count| *count <= MAX_LIGHTS)?;
            let lamps = (0..count)
                .map(|at| {
                    let key = |name: &str| format!("{prefix}light{}.{name}", at + 1);
                    let mut lamp = shipped.lamps.get(at).copied().unwrap_or_else(Lamp::added);
                    lamp.on = flag(&key("on")).unwrap_or(lamp.on);
                    lamp.with_camera = flag(&key("camera")).unwrap_or(lamp.with_camera);
                    for which in LampNumber::ALL {
                        if let Some(value) = number(&key(file_name(which)), which.range()) {
                            lamp.set(which, value);
                        }
                    }
                    lamp.colour = colour(&key("colour")).unwrap_or(lamp.colour);
                    lamp
                })
                .collect();
            Some(Lights {
                lamps,
                global: number(&format!("{prefix}global"), GLOBAL).unwrap_or(shipped.global),
                sky: colour(&format!("{prefix}sky")).unwrap_or(shipped.sky),
                ground: colour(&format!("{prefix}ground")).unwrap_or(shipped.ground),
            })
        };

        let lit = entries.get("preset").and_then(|slug| Preset::from_slug(slug));
        for preset in Preset::ALL {
            let shipped = Lights::shipped(preset);
            let mut read = lights(&format!("{}.", preset.slug()), shipped.clone());
            if read.is_none() && preset == Preset::Studio && lit.is_none() {
                // `preset = own`, or no preset that can be read, from
                // before issue 372: its lights, unprefixed, are Studio's.
                read = lights("", shipped.clone());
            }
            let read = read.filter(|read| *read != shipped);
            if preset == lit.unwrap_or(Preset::Studio) {
                setting.put(read.unwrap_or(shipped));
            } else {
                setting.others[preset as usize] = read;
            }
        }
        setting.preset = lit.unwrap_or(Preset::Studio);
        setting
    }

    /// The file at `path`, or the defaults.
    pub fn read_from(path: Option<&std::path::Path>) -> Self {
        path.and_then(|path| std::fs::read_to_string(path).ok())
            .map_or_else(Self::default, |text| Self::from_text(&text))
    }

    /// Write the file at `path`. Nothing, and no fault, where there is no
    /// settings directory, as in a browser.
    pub fn keep_in(&self, path: Option<&std::path::Path>) -> Result<(), String> {
        let Some(path) = path else {
            return Ok(());
        };
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|why| why.to_string())?;
        }
        std::fs::write(path, self.to_text()).map_err(|why| why.to_string())
    }
}

/// A light's number's name in the file.
fn file_name(which: LampNumber) -> &'static str {
    which.key().trim_start_matches("lighting.")
}

/// A change in the block.
#[derive(Debug, Clone, PartialEq)]
pub enum LightingMessage {
    /// View > Lighting: the block shown in the dock, or shut.
    Shown(bool),
    Preset(Preset),
    /// Show this light's controls.
    Chosen(usize),
    Added,
    Removed(usize),
    On(usize, bool),
    WithCamera(usize, bool),
    Lamp(usize, LampNumber, f32),
    /// The global light's strength.
    Global(f32),
    Colour(Tint, [u8; 3]),
    /// One channel of a colour, red 0, green 1, blue 2.
    Channel(Tint, usize, u8),
    /// A colour's hex field, as typed.
    Hex(Tint, String),
    /// Show this colour's red, green and blue, or none.
    Opened(Option<Tint>),
    /// A light's Shape, shown or folded.
    Shaped(bool),
    Material(Unpainted),
    /// LIGHTING's Reset: the lit preset's lights as shipped. The other
    /// presets' and the material are left alone (issue 372; until then it
    /// put back Studio's).
    Reset,
    /// UNPAINTED MATERIAL's Reset: the clay and the two colours. The lights
    /// are left alone (issue 345).
    MaterialReset,
}

/// The block's state: the setting, and how the block is showing it.
#[derive(Debug, Clone, Default)]
pub(super) struct LightingState {
    pub setting: Setting,
    /// The light whose controls are shown.
    pub chosen: usize,
    /// The colour whose channels are shown.
    pub open: Option<Tint>,
    /// A hex field being typed into, and what is in it.
    pub typed: Option<(Tint, String)>,
    /// A light's Shape is unfolded.
    pub shaped: bool,
    /// When the setting last changed and has not been kept since.
    changed: Option<Instant>,
}

impl LightingState {
    /// The setting kept in `places`, or the defaults.
    pub(super) fn kept(places: &crate::paths::Places) -> Self {
        let setting = Setting::read_from(places.config_file(FILE).as_deref());
        Self { setting, ..Self::default() }
    }
}

impl Hani {
    /// Hand the setting to the renderer.
    pub(super) fn publish_lighting(&self) {
        self.shared.set_lights(self.lighting.setting.block());
    }

    /// Whether the block is on screen: its tab up and its section open.
    pub(super) fn lighting_shown(&self) -> bool {
        self.desk.memory[self.desk.now as usize].tab == DockTab::Scene
            && self.expanded[PanelSection::Lighting as usize]
    }

    pub(super) fn lighting_changed(&mut self, message: LightingMessage) {
        let before = self.lighting.setting.clone();
        let state = &mut self.lighting;
        let setting = &mut state.setting;
        match message {
            LightingMessage::Shown(shown) => {
                if shown {
                    self.desk.memory[self.desk.now as usize].tab = DockTab::Scene;
                }
                self.expanded[PanelSection::Lighting as usize] = shown;
                return;
            }
            LightingMessage::Preset(preset) => {
                if preset != setting.preset {
                    setting.choose(preset);
                    state.chosen = 0;
                    // What was typed or opened for the lights was the other
                    // preset's (and the light open may be one this preset
                    // has not).
                    forget_what_the_lights_had_open(state, &mut self.drafts);
                }
                self.status = format!("{} lights", preset.label());
            }
            LightingMessage::Chosen(at) => {
                if at < setting.lamps.len() {
                    state.chosen = at;
                    state.typed = None;
                    for which in LampNumber::ALL {
                        self.drafts.remove(which.key());
                    }
                    if matches!(state.open, Some(Tint::Light(_))) {
                        state.open = Some(Tint::Light(at));
                    }
                }
            }
            LightingMessage::Added => {
                if setting.lamps.len() >= MAX_LIGHTS {
                    self.status = format!("{MAX_LIGHTS} lights at most");
                    return;
                }
                setting.lamps.push(Lamp::added());
                state.chosen = setting.lamps.len() - 1;
            }
            LightingMessage::Removed(at) => {
                if at < setting.lamps.len() {
                    setting.lamps.remove(at);
                    state.chosen = state.chosen.min(setting.lamps.len().saturating_sub(1));
                    state.open = None;
                    state.typed = None;
                }
            }
            LightingMessage::On(at, on) => {
                if let Some(lamp) = setting.lamps.get_mut(at) {
                    lamp.on = on;
                }
            }
            LightingMessage::WithCamera(at, with) => {
                if let Some(lamp) = setting.lamps.get_mut(at) {
                    lamp.with_camera = with;
                }
            }
            LightingMessage::Lamp(at, which, value) => {
                if let Some(lamp) = setting.lamps.get_mut(at)
                    && value.is_finite()
                {
                    lamp.set(which, value);
                }
            }
            LightingMessage::Global(value) => {
                if value.is_finite() {
                    setting.global = value.clamp(*GLOBAL.start(), *GLOBAL.end());
                }
            }
            LightingMessage::Colour(tint, rgb) => {
                setting.set_tint(tint, rgb);
                state.typed = None;
            }
            LightingMessage::Channel(tint, channel, level) => {
                if let Some(mut rgb) = setting.tint(tint)
                    && let Some(slot) = rgb.get_mut(channel)
                {
                    *slot = level;
                    setting.set_tint(tint, rgb);
                }
                state.typed = None;
            }
            LightingMessage::Hex(tint, typed) => {
                if let Some(rgb) = crate::paint_index::hex(&typed) {
                    setting.set_tint(tint, rgb);
                }
                state.typed = Some((tint, typed));
            }
            LightingMessage::Opened(open) => {
                state.open = open;
                for key in CHANNEL_KEYS {
                    self.drafts.remove(key);
                }
            }
            LightingMessage::Shaped(shaped) => state.shaped = shaped,
            LightingMessage::Material(material) => setting.material = material,
            LightingMessage::Reset => {
                setting.reset_lights();
                state.chosen = 0;
                forget_what_the_lights_had_open(state, &mut self.drafts);
                self.status = format!("{} lights reset", state.setting.preset.label());
            }
            LightingMessage::MaterialReset => {
                setting.reset_material();
                let material = |tint: &Tint| matches!(tint, Tint::Polystyrene | Tint::Resin);
                if state.open.as_ref().is_some_and(material) {
                    state.open = None;
                }
                if state.typed.as_ref().is_some_and(|(tint, _)| material(tint)) {
                    state.typed = None;
                }
                self.status = "material reset".to_string();
            }
        }
        if self.lighting.setting == before {
            return;
        }
        // Whatever of the rig changed is the lit preset's, which stays lit
        // (issue 372; until then a change left no preset lit).
        // The chosen light's fields show its own numbers.
        for which in LampNumber::ALL {
            self.drafts.remove(which.key());
        }
        self.lighting.changed = Some(Instant::now());
        self.publish_lighting();
    }

    /// When the setting will have been still for [`STILL_FOR`], if it has
    /// changed and not been kept: when a window drawing nothing must look
    /// again (`app/redraw.rs`).
    pub(super) fn lighting_kept_at(&self) -> Option<Instant> {
        self.lighting.changed.map(|changed| changed + std::time::Duration::from_secs_f32(STILL_FOR))
    }

    /// From the frame tick, or the timer when no frames come: keep the
    /// setting once it has been still for [`STILL_FOR`].
    pub(super) fn keep_lighting_when_still(&mut self) {
        let Some(changed) = self.lighting.changed else {
            return;
        };
        if changed.elapsed().as_secs_f32() < STILL_FOR {
            return;
        }
        self.keep_lighting();
    }

    /// Keep the setting now, if it has changed and not been kept: once it
    /// is still, and at a close (`app/flush.rs`, issue 425).
    pub(super) fn keep_lighting(&mut self) {
        if self.lighting.changed.take().is_none() {
            return;
        }
        if let Err(why) = self.lighting.setting.keep_in(self.places.config_file(FILE).as_deref()) {
            self.status = format!("the lighting was not kept: {why}");
        }
    }

    /// LIGHTING, the dock's section.
    pub(super) fn lighting_section(&self) -> super::folds::Panel<'_> {
        self.section(PanelSection::Lighting, || self.lighting_block())
    }

    /// The block's controls.
    pub(super) fn lighting_block(&self) -> Element<'_, Message> {
        let send = Message::Lighting;
        let state = &self.lighting;
        let setting = &state.setting;

        let presets = crate::ui::segmented_tips(
            Preset::ALL.into_iter().map(|preset| (preset, preset.label(), preset.tip())),
            setting.preset,
            move |preset| send(LightingMessage::Preset(preset)),
        );

        let mut tabs = row![crate::ui::sub_label("Lights").width(Length::Fill)]
            .spacing(theme::S1)
            .align_y(Alignment::Center);
        for (at, name) in ["1", "2", "3", "4"].into_iter().enumerate().take(setting.lamps.len()) {
            tabs = tabs.push(
                container(crate::ui::tip(
                    crate::ui::toggle(name, at == state.chosen, send(LightingMessage::Chosen(at))),
                    "This light's settings",
                ))
                .width(Length::Fixed(26.0)),
            );
        }
        if setting.lamps.len() < MAX_LIGHTS {
            tabs = tabs.push(crate::ui::tip(
                crate::ui::button_secondary("Add", Some(send(LightingMessage::Added))),
                "Another light, fixed in place",
            ));
        }

        let mut block = column![presets, tabs].spacing(theme::S3);
        if let Some(lamp) = setting.lamps.get(state.chosen) {
            block = block.push(self.lamp_controls(state.chosen, lamp));
        }

        block = block.push(crate::ui::sub_label("Global light")).push(
            crate::ui::number(
                &self.drafts,
                GLOBAL_KEY,
                "Strength",
                setting.global,
                GLOBAL,
                |value| Message::Lighting(LightingMessage::Global(value)),
            )
            .shown(format!("{:.2}", setting.global))
            .tip("The sky above and the ground below, all round"),
        );
        block = block
            .push(self.colour_line("Sky", Tint::Sky))
            .push(self.colour_line("Ground", Tint::Ground));
        block = block.push(crate::ui::tip(
            crate::ui::button_secondary("Reset", Some(send(LightingMessage::Reset))),
            "This preset's lights as shipped, the other presets and the material as they are",
        ));
        block.into()
    }

    /// UNPAINTED MATERIAL, the Scene tab's section: what a body with no
    /// paint on it is shown as. Was the foot of LIGHTING until issue 270's
    /// piece 2; each has had a Reset of its own since issue 345.
    pub(super) fn unpainted_material_section(&self) -> super::folds::Panel<'_> {
        self.section(PanelSection::UnpaintedMaterial, || self.unpainted_material_block())
    }

    fn unpainted_material_block(&self) -> Element<'_, Message> {
        let send = Message::Lighting;
        let setting = &self.lighting.setting;
        let mut block = column![
            row![
                text("Material").size(theme::LABEL_SIZE).color(theme::TEXT_DIM),
                space().width(Length::Fill),
                pick_list(Unpainted::ALL, Some(setting.material), |material| {
                    Message::Lighting(LightingMessage::Material(material))
                })
                .text_size(theme::LABEL_SIZE),
            ]
            .spacing(theme::S2)
            .align_y(Alignment::Center),
        ]
        .spacing(theme::S2);
        match setting.material {
            Unpainted::Polystyrene => {
                block = block.push(self.colour_line("Colour", Tint::Polystyrene));
            }
            Unpainted::Resin => {
                block = block.push(self.colour_line("Colour", Tint::Resin));
                let mut ready = row![space().width(Length::Fixed(LABEL_WIDTH))].spacing(theme::S1);
                for (rgb, name) in
                    [(RESIN_WHITE, "Milky white"), (RESIN_GREY, "Grey"), (RESIN_TAN, "Light tan")]
                {
                    ready = ready.push(crate::ui::tip(
                        iced::widget::button(
                            container(text(""))
                                .width(18)
                                .height(14)
                                .style(theme::swatch(colour_field::swatch(rgb))),
                        )
                        .padding(2)
                        .style(theme::tool_button)
                        .on_press(send(LightingMessage::Colour(Tint::Resin, rgb))),
                        name,
                    ));
                }
                block = block.push(ready);
            }
            Unpainted::Clay | Unpainted::GreenStuff | Unpainted::Pewter => {}
        }
        block = block.push(crate::ui::tip(
            crate::ui::button_secondary("Reset", Some(send(LightingMessage::MaterialReset))),
            "Back to clay, and both colours to theirs, the lights as they are",
        ));
        block.into()
    }

    /// One light's controls.
    fn lamp_controls(&self, at: usize, lamp: &Lamp) -> Element<'_, Message> {
        let send = Message::Lighting;
        let switches = row![
            checkbox(lamp.on)
                .label("On")
                .on_toggle(move |on| send(LightingMessage::On(at, on)))
                .text_size(theme::LABEL_SIZE),
            crate::ui::tip(
                checkbox(lamp.with_camera)
                    .label("With the camera")
                    .on_toggle(move |with| send(LightingMessage::WithCamera(at, with)))
                    .text_size(theme::LABEL_SIZE),
                "Off: fixed in place, so turning the view moves its shine",
            ),
            space().width(Length::Fill),
            crate::ui::tip(
                crate::ui::button_secondary("Remove", Some(send(LightingMessage::Removed(at)))),
                "This light only; the others stay",
            ),
        ]
        .spacing(theme::S3)
        .align_y(Alignment::Center);
        let number = |which: LampNumber| {
            let value = lamp.number(which);
            let shown = match which {
                LampNumber::Round | LampNumber::Up => format!("{value:.0}°"),
                _ => format!("{value:.2}"),
            };
            crate::ui::number(&self.drafts, which.key(), which.label(), value, which.range(), {
                move |value| Message::Lighting(LightingMessage::Lamp(at, which, value))
            })
            .step(if matches!(which, LampNumber::Round | LampNumber::Up) { 1.0 } else { 0.01 })
            .shown(shown)
            .tip(which.tip())
        };
        let mut controls = column![
            switches,
            number(LampNumber::Round),
            number(LampNumber::Up),
            number(LampNumber::Strength),
            self.colour_line("Colour", Tint::Light(at)),
            crate::ui::disclosure(
                "Shape",
                self.lighting.shaped,
                send(LightingMessage::Shaped(!self.lighting.shaped))
            ),
        ]
        .spacing(theme::S2);
        if self.lighting.shaped {
            controls = controls
                .push(number(LampNumber::Wrap))
                .push(number(LampNumber::Falloff))
                .push(number(LampNumber::Highlight));
        }
        container(controls).padding(iced::Padding { left: theme::S3, ..iced::Padding::ZERO }).into()
    }

    /// A colour's line: its label, the swatch and the hex field, and its
    /// channels under them while it is the one open.
    fn colour_line(&self, label: &'static str, tint: Tint) -> Element<'_, Message> {
        let state = &self.lighting;
        let rgb = state.setting.tint(tint).unwrap_or([0; 3]);
        let typed = match &state.typed {
            Some((typing, typed)) if *typing == tint => typed.clone(),
            _ => colour_field::hex_of(rgb),
        };
        let open = state.open == Some(tint);
        let line = row![
            text(label).size(theme::LABEL_SIZE).color(theme::TEXT_DIM).width(LABEL_WIDTH),
            colour_field::hex_row(
                rgb,
                typed,
                move |typed| Message::Lighting(LightingMessage::Hex(tint, typed)),
                Some((
                    Message::Lighting(LightingMessage::Opened((!open).then_some(tint))),
                    "Red, green and blue",
                )),
            ),
        ]
        .spacing(theme::S2)
        .align_y(Alignment::Center);
        if !open {
            return line.into();
        }
        column![
            line,
            colour_field::channels(&self.drafts, CHANNEL_KEYS, rgb, move |channel, level| {
                Message::Lighting(LightingMessage::Channel(tint, channel, level))
            }),
        ]
        .spacing(theme::S2)
        .into()
    }
}

/// The open colour's channels' draft keys. One colour is open at a time.
const CHANNEL_KEYS: [&str; 3] = ["lighting.red", "lighting.green", "lighting.blue"];

/// The global light's strength field.
const GLOBAL_KEY: &str = "lighting.global";

/// A colour of the lights, and not of the material.
fn lights_tint(tint: &Tint) -> bool {
    matches!(tint, Tint::Light(_) | Tint::Sky | Tint::Ground)
}

/// Shut a colour of the lights that is open, and drop whatever was typed
/// into the lights' fields and not entered: the global light's strength,
/// each number of a light, a colour's hex and, when a colour of the lights
/// was open, its three channels. On a press on another preset and on
/// Reset, which put lights in that none of it was typed for (issue 372).
/// The material's colour, open or typed, is not the lights' and stays.
fn forget_what_the_lights_had_open(state: &mut LightingState, drafts: &mut crate::ui::Drafts) {
    if state.open.as_ref().is_some_and(lights_tint) {
        state.open = None;
        for key in CHANNEL_KEYS {
            drafts.remove(key);
        }
    }
    if state.typed.as_ref().is_some_and(|(tint, _)| lights_tint(tint)) {
        state.typed = None;
    }
    drafts.remove(GLOBAL_KEY);
    for which in LampNumber::ALL {
        drafts.remove(which.key());
    }
}

/// The width of a colour's label, so the swatches line up.
const LABEL_WIDTH: f32 = 56.0;

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec3;

    fn update(app: &mut Hani, message: Message) {
        drop(app.update(message));
    }

    fn light(app: &mut Hani, message: LightingMessage) {
        update(app, Message::Lighting(message));
    }

    /// Folders of its own: the lights changed are kept once still or at a
    /// close, and an application built after it on the thread would read
    /// them.
    fn app() -> Hani {
        crate::app::test_support::app_of_its_own()
    }

    /// What the renderer was handed.
    fn handed(app: &Hani) -> LightBlock {
        app.shared.lights()
    }

    /// Two rigs the same, a light's direction to within rounding.
    fn same_rig(a: &Rig, b: &Rig) -> bool {
        a.lights.len() == b.lights.len()
            && a.global == b.global
            && a.sky == b.sky
            && a.ground == b.ground
            && a.lights.iter().zip(&b.lights).all(|(a, b)| {
                (a.direction.normalize() - b.direction.normalize()).length() < 1.0e-5
                    && (a.colour, a.strength, a.with_camera, a.wrap, a.falloff, a.highlight)
                        == (b.colour, b.strength, b.with_camera, b.wrap, b.falloff, b.highlight)
            })
    }

    /// The block handed is `wanted`, a light's direction to within rounding.
    fn assert_handed(got: &LightBlock, wanted: &LightBlock) {
        for at in 0..MAX_LIGHTS {
            for c in 0..4 {
                assert!((got.direction[at][c] - wanted.direction[at][c]).abs() < 1.0e-5);
            }
        }
        assert_eq!((got.colour, got.sky, got.ground), (wanted.colour, wanted.sky, wanted.ground));
    }

    /// Each preset gives the rig it says, and the renderer is handed it;
    /// the start is Studio, which is the default rig, and the clay.
    #[test]
    fn each_preset_gives_the_rig_it_says() {
        let mut app = app();
        assert_eq!(app.lighting.setting.preset, Preset::Studio);
        assert!(same_rig(&app.lighting.setting.rig(), &Rig::default()));
        // Handed at the start, through the setting (`with_devices`).
        assert_handed(&handed(&app), &LightBlock::default());
        for preset in [Preset::Lightbox, Preset::Overhead, Preset::Sky, Preset::Studio] {
            light(&mut app, LightingMessage::Preset(preset));
            let setting = &app.lighting.setting;
            assert_eq!(setting.preset, preset);
            assert!(same_rig(&setting.rig(), &preset.rig()), "{preset:?}");
            assert_handed(&handed(&app), &LightBlock::new(&preset.rig(), Material::Clay));
        }
        assert!(app.lighting.setting.rig().lights.iter().all(|light| light.with_camera));
        light(&mut app, LightingMessage::Preset(Preset::Lightbox));
        assert!(app.lighting.setting.lamps.iter().all(|lamp| !lamp.with_camera));
        light(&mut app, LightingMessage::Preset(Preset::Sky));
        assert!(app.lighting.setting.lamps.is_empty());

        // Until issue 372 this held that changing a number after made the
        // rig the user's own, no preset lit. Now the preset stays lit with
        // the number changed, and the material is not its lights.
        light(&mut app, LightingMessage::Preset(Preset::Overhead));
        light(&mut app, LightingMessage::Material(Unpainted::Pewter));
        assert_eq!(app.lighting.setting.preset, Preset::Overhead);
        assert_eq!(app.lighting.setting.lights(), Lights::shipped(Preset::Overhead));
        light(&mut app, LightingMessage::Lamp(0, LampNumber::Strength, 0.7));
        assert_eq!(app.lighting.setting.preset, Preset::Overhead);
        assert_eq!(app.lighting.setting.lamps[0].strength, 0.7);
    }

    /// Each kind of change the block makes to a preset's lights, made to
    /// Overhead (one light, a sky and a ground).
    fn each_change() -> Vec<(&'static str, Vec<LightingMessage>)> {
        vec![
            ("the global light's strength", vec![LightingMessage::Global(0.42)]),
            ("a light's number", vec![LightingMessage::Lamp(0, LampNumber::Up, 12.5)]),
            ("a light's colour", vec![LightingMessage::Colour(Tint::Light(0), [200, 10, 10])]),
            ("a light's channel", vec![LightingMessage::Channel(Tint::Light(0), 2, 3)]),
            ("the sky's hex", vec![LightingMessage::Hex(Tint::Sky, "#102030".to_string())]),
            ("the ground's colour", vec![LightingMessage::Colour(Tint::Ground, [1, 2, 3])]),
            ("a light added", vec![LightingMessage::Added]),
            ("a light removed", vec![LightingMessage::Removed(0)]),
            ("a light switched off", vec![LightingMessage::On(0, false)]),
            ("a light with the camera", vec![LightingMessage::WithCamera(0, true)]),
            (
                "a light added and moved",
                vec![LightingMessage::Added, LightingMessage::Lamp(1, LampNumber::Round, 200.0)],
            ),
        ]
    }

    /// Issue 372, by the application's messages. The maintainer: "Adjusting
    /// sliders in lighting causes lighting button to become deselected.
    /// Selecting the lighting button again causes the changes to be
    /// forgotten". For each kind of change: the preset stays lit; pressed
    /// again, its lights are as they were left; another preset is shown as
    /// shipped, and the first, come back to, is as it was left. Before the
    /// mend the first assertion failed (the preset was `None`), and with
    /// that taken alone, the second (the global light back at Overhead's
    /// 0.18 where 0.42 was set).
    #[test]
    fn a_preset_changed_stays_lit_and_remembers() {
        for (what, change) in each_change() {
            let mut app = app();
            light(&mut app, LightingMessage::Preset(Preset::Overhead));
            for message in change {
                light(&mut app, message);
            }
            let changed = app.lighting.setting.lights();
            assert_ne!(changed, Lights::shipped(Preset::Overhead), "{what} changed nothing");
            assert_eq!(
                app.lighting.setting.preset,
                Preset::Overhead,
                "{what}: the preset went dark"
            );
            let block = handed(&app);

            light(&mut app, LightingMessage::Preset(Preset::Overhead));
            assert_eq!(app.lighting.setting.lights(), changed, "{what}: pressed again, forgotten");
            assert_eq!(
                handed(&app),
                block,
                "{what}: pressed again, the renderer was handed another"
            );
            assert_eq!(app.status, "Overhead lights");

            light(&mut app, LightingMessage::Preset(Preset::Sky));
            assert_eq!(app.lighting.setting.lights(), Lights::shipped(Preset::Sky), "{what}");
            light(&mut app, LightingMessage::Preset(Preset::Overhead));
            assert_eq!(app.lighting.setting.preset, Preset::Overhead);
            assert_eq!(app.lighting.setting.lights(), changed, "{what}: there and back, forgotten");
            assert_eq!(handed(&app), block, "{what}: there and back, not what the renderer had");
        }
    }

    /// What is typed into a colour of the lights, and not yet a colour, is
    /// the preset's it was typed in: choosing another drops it, and the lit
    /// one pressed again keeps it, as it keeps one typed into the
    /// material's.
    #[test]
    fn what_was_typed_stays_with_its_preset() {
        let mut app = app();
        light(&mut app, LightingMessage::Hex(Tint::Sky, "12".to_string()));
        light(&mut app, LightingMessage::Preset(Preset::Studio));
        assert_eq!(app.lighting.typed, Some((Tint::Sky, "12".to_string())));
        light(&mut app, LightingMessage::Preset(Preset::Sky));
        assert_eq!(app.lighting.typed, None, "Studio's sky, typed, was shown as Sky's");
        light(&mut app, LightingMessage::Hex(Tint::Resin, "ab".to_string()));
        light(&mut app, LightingMessage::Preset(Preset::Overhead));
        assert_eq!(app.lighting.typed, Some((Tint::Resin, "ab".to_string())));
    }

    /// A number typed into a field of the lights and not entered is the
    /// preset's it was typed in. A press on another preset, or Reset, drops
    /// it: the field shows the lit preset's own number, and Enter there
    /// changes nothing. Found in review of pull request 373: under Overhead
    /// "1.9" typed into the global light's strength, then Sky, and Enter
    /// gave Sky 1.9.
    #[test]
    fn a_number_typed_and_not_entered_stays_with_its_preset() {
        let enter_global = |app: &mut Hani| {
            let submitted = crate::ui::number(
                &app.drafts,
                GLOBAL_KEY,
                "Strength",
                app.lighting.setting.global,
                GLOBAL,
                |value| Message::Lighting(LightingMessage::Global(value)),
            )
            .submitted();
            update(app, submitted);
        };
        let mut app = app();
        light(&mut app, LightingMessage::Preset(Preset::Overhead));
        update(&mut app, Message::FieldEdited(GLOBAL_KEY, "1.9".to_string()));
        update(&mut app, Message::FieldEdited(LampNumber::Strength.key(), "2.5".to_string()));
        let before = Preset::ALL.map(|preset| app.lighting.setting.lights_of(preset));
        light(&mut app, LightingMessage::Preset(Preset::Sky));
        assert_eq!(app.drafts.get(GLOBAL_KEY), None, "Overhead's draft shown under Sky");
        assert_eq!(app.drafts.get(LampNumber::Strength.key()), None);
        enter_global(&mut app);
        assert_eq!(
            Preset::ALL.map(|preset| app.lighting.setting.lights_of(preset)),
            before,
            "Enter under Sky put Overhead's draft somewhere"
        );

        // Reset, on a preset changed and on one as shipped (where Reset
        // changes no lights, and the foot of `lighting_changed` drops
        // nothing).
        for changed in [true, false] {
            let mut app = Hani::with_tablet(crate::tablet::Tablet::inert());
            if changed {
                light(&mut app, LightingMessage::Global(0.3));
            }
            update(&mut app, Message::FieldEdited(GLOBAL_KEY, "1.7".to_string()));
            update(&mut app, Message::FieldEdited(LampNumber::Round.key(), "90".to_string()));
            light(&mut app, LightingMessage::Reset);
            assert_eq!(
                app.drafts.get(GLOBAL_KEY),
                None,
                "a draft outlived Reset (changed {changed})"
            );
            assert_eq!(app.drafts.get(LampNumber::Round.key()), None, "changed {changed}");
            enter_global(&mut app);
            assert_eq!(app.lighting.setting, Setting::default(), "changed {changed}");
        }
    }

    /// A press on another preset shuts a colour of the lights that is open
    /// and drops its channels' drafts, and the light shown is one the
    /// preset has. The material's colour, open, stays open with its
    /// drafts, as Reset leaves it. Found in review of pull request 373:
    /// Lightbox's third light's colour open, then Overhead, which has one
    /// light, left `open` naming a light Overhead has not.
    #[test]
    fn a_switch_shuts_the_lights_colour_and_shows_a_light_the_preset_has() {
        let red = CHANNEL_KEYS[0];
        let mut app = app();
        light(&mut app, LightingMessage::Preset(Preset::Lightbox));
        light(&mut app, LightingMessage::Chosen(2));
        light(&mut app, LightingMessage::Opened(Some(Tint::Light(2))));
        update(&mut app, Message::FieldEdited(red, "3".to_string()));
        light(&mut app, LightingMessage::Preset(Preset::Overhead));
        assert_eq!(app.lighting.open, None, "Lightbox's third light's colour open under Overhead");
        assert_eq!(app.drafts.get(red), None);
        assert!(
            app.lighting.chosen < app.lighting.setting.lamps.len(),
            "light {} shown of {}",
            app.lighting.chosen + 1,
            app.lighting.setting.lamps.len()
        );
        drop(app.lighting_block());

        // The sky's colour, open, is the lights'.
        light(&mut app, LightingMessage::Opened(Some(Tint::Sky)));
        update(&mut app, Message::FieldEdited(red, "3".to_string()));
        light(&mut app, LightingMessage::Preset(Preset::Lightbox));
        assert_eq!(app.lighting.open, None);
        assert_eq!(app.drafts.get(red), None);

        // The material's is not.
        light(&mut app, LightingMessage::Material(Unpainted::Resin));
        light(&mut app, LightingMessage::Opened(Some(Tint::Resin)));
        update(&mut app, Message::FieldEdited(red, "3".to_string()));
        light(&mut app, LightingMessage::Preset(Preset::Sky));
        assert_eq!(app.lighting.open, Some(Tint::Resin));
        assert_eq!(app.drafts.get(red).map(String::as_str), Some("3"));
    }

    /// The same through a restart: each preset's lights as they were left
    /// are written to the file and read back, the lit preset among them,
    /// and one never changed is kept by its name alone.
    #[test]
    fn a_preset_changed_is_remembered_through_a_restart() {
        let scratch = super::super::test_support::scratch("presets-remember");
        let path = scratch.join(FILE);
        let mut app = app();
        light(&mut app, LightingMessage::Preset(Preset::Overhead));
        light(&mut app, LightingMessage::Added);
        light(&mut app, LightingMessage::Global(0.42));
        let overhead = app.lighting.setting.lights();
        light(&mut app, LightingMessage::Preset(Preset::Lightbox));
        light(&mut app, LightingMessage::On(2, false));
        let lightbox = app.lighting.setting.lights();
        light(&mut app, LightingMessage::Preset(Preset::Studio));
        app.lighting.setting.keep_in(Some(&path)).expect("kept");
        let back = Setting::read_from(Some(&path));
        assert_eq!(back, app.lighting.setting);
        assert_eq!(back.preset, Preset::Studio);
        assert_eq!(back.lights_of(Preset::Overhead), overhead);
        assert_eq!(back.lights_of(Preset::Lightbox), lightbox);

        // The lit preset changed, and two never changed, which the file
        // keeps by name alone.
        light(&mut app, LightingMessage::Lamp(1, LampNumber::Strength, 0.05));
        app.lighting.setting.keep_in(Some(&path)).expect("kept");
        let text = std::fs::read_to_string(&path).expect("read");
        assert!(text.contains("preset = studio\n"), "{text}");
        assert!(text.contains("studio.light2.strength = 0.05\n"), "{text}");
        assert!(!text.contains("sky."), "a preset never changed was written: {text}");
        assert!(!text.lines().any(|line| line.starts_with("global")), "{text}");
        let mut back = Setting::read_from(Some(&path));
        assert_eq!(back, app.lighting.setting);
        // Read back, pressed and come back to as before.
        back.choose(Preset::Overhead);
        assert_eq!(back.lights(), overhead);
        std::fs::remove_dir_all(&scratch).ok();
    }

    /// The presets as drawn: pressing the lit one, by its button on the
    /// dock, forgets nothing, and pressing another and the first again
    /// brings back what was left.
    #[test]
    fn the_preset_pressed_on_the_dock_forgets_nothing() {
        if super::super::pressing::stands_down("a preset pressed") {
            return;
        }
        let mut app = app();
        on_the_scene_tab(&mut app);
        assert_eq!(press_tip(&mut app, Preset::Overhead.tip()), 1, "Overhead sent nothing");
        light(&mut app, LightingMessage::Global(0.42));
        assert_eq!(press_tip(&mut app, Preset::Overhead.tip()), 1);
        assert_eq!(
            (app.lighting.setting.preset, app.lighting.setting.global),
            (Preset::Overhead, 0.42)
        );
        assert_eq!(press_tip(&mut app, Preset::Sky.tip()), 1);
        assert_eq!(app.lighting.setting.global, Lights::shipped(Preset::Sky).global);
        assert_eq!(press_tip(&mut app, Preset::Overhead.tip()), 1);
        assert_eq!(
            (app.lighting.setting.preset, app.lighting.setting.global),
            (Preset::Overhead, 0.42)
        );
    }

    /// LIGHTING's Reset puts the lit preset back as shipped, that one
    /// alone: the other presets' changes and the material are as they
    /// were, in hand and in the file (issue 372).
    #[test]
    fn reset_puts_back_the_lit_preset_alone() {
        let mut app = app();
        light(&mut app, LightingMessage::Lamp(0, LampNumber::Strength, 0.3));
        let studio = app.lighting.setting.lights();
        light(&mut app, LightingMessage::Preset(Preset::Sky));
        light(&mut app, LightingMessage::Global(1.5));
        let sky = app.lighting.setting.lights();
        light(&mut app, LightingMessage::Preset(Preset::Overhead));
        light(&mut app, LightingMessage::Added);
        light(&mut app, LightingMessage::Material(Unpainted::Pewter));
        let material = material_of(&app.lighting.setting);

        light(&mut app, LightingMessage::Reset);
        let setting = &app.lighting.setting;
        assert_eq!(setting.preset, Preset::Overhead, "Reset lit another preset");
        assert_eq!(setting.lights(), Lights::shipped(Preset::Overhead));
        assert_eq!(setting.lights_of(Preset::Studio), studio, "Reset reached Studio's changes");
        assert_eq!(setting.lights_of(Preset::Sky), sky, "Reset reached Sky's changes");
        assert_eq!(material_of(setting), material, "Reset reached the material");
        assert_eq!(app.status, "Overhead lights reset");
        let text = setting.to_text();
        assert!(!text.contains("overhead."), "a preset reset was kept with its lights: {text}");
        assert_eq!(&Setting::from_text(&text), setting);
    }

    /// A file from before issue 372 still reads: a preset's name as that
    /// preset as shipped, whatever lights were written beside it (every
    /// file then had them); `preset = own` as Studio with its lights, which
    /// Reset gives back as shipped; and an own rig that cannot be read, or
    /// a preset's lights that cannot, as shipped.
    #[test]
    fn a_file_from_before_still_reads() {
        let own = "preset = own\nmaterial = pewter\nglobal = 0.5\nsky = 0.1 0.2 0.3\n\
                   ground = 0 0 0\nlights = 1\nlight1.on = true\nlight1.camera = false\n\
                   light1.round = 10\nlight1.up = 20\nlight1.strength = 0.7\nlight1.wrap = 0\n\
                   light1.falloff = 1\nlight1.highlight = 1\nlight1.colour = 1 1 1\n";
        let read = Setting::from_text(own);
        assert_eq!(read.preset, Preset::Studio);
        assert_eq!(read.material, Unpainted::Pewter);
        assert_eq!((read.global, read.sky, read.lamps.len()), (0.5, [0.1, 0.2, 0.3], 1));
        assert_eq!(read.lamps[0].round, 10.0);
        assert_eq!(read.lamps[0].strength, 0.7);
        assert!(!read.lamps[0].with_camera);
        assert_eq!(read.others, Setting::default().others, "another preset was given the rig");
        let mut reset = read.clone();
        reset.reset_lights();
        assert_eq!(reset.lights(), Lights::shipped(Preset::Studio));
        // Kept again, it is Studio's lights under Studio's name.
        let again = read.to_text();
        assert!(again.contains("preset = studio\n") && again.contains("studio.global = 0.5\n"));
        assert_eq!(Setting::from_text(&again), read);

        let named = own.replace("preset = own", "preset = sky");
        let read = Setting::from_text(&named);
        assert_eq!(read.preset, Preset::Sky);
        assert_eq!(read.lights(), Lights::shipped(Preset::Sky), "a named preset took the old rig");
        assert_eq!(read.lights_of(Preset::Studio), Lights::shipped(Preset::Studio));

        let five = "preset = own\nlights = 5\nlight1.strength = 1\n";
        assert_eq!(Setting::from_text(five).lights(), Lights::shipped(Preset::Studio));
        let rubbish = "preset = sky\noverhead.lights = 9\noverhead.global = 1\n\
                       lightbox.lights = 1\nlightbox.light1.strength = bright\n\
                       lightbox.light1.up = 12\nlightbox.global = -3\n";
        let read = Setting::from_text(rubbish);
        assert_eq!(read.lights_of(Preset::Overhead), Lights::shipped(Preset::Overhead));
        let lightbox = read.lights_of(Preset::Lightbox);
        let shipped = Lights::shipped(Preset::Lightbox);
        assert_eq!(lightbox.lamps.len(), 1);
        assert_eq!(lightbox.lamps[0], Lamp { up: 12.0, ..shipped.lamps[0] });
        assert_eq!(lightbox.global, shipped.global);
    }

    /// A light's two angles give the direction they should, with the
    /// camera and fixed alike: straight up, level and to the left, and 0
    /// and 360 degrees round are one light.
    #[test]
    fn a_lights_angles_give_its_direction() {
        let mut app = app();
        let toward = |app: &Hani| {
            let d = handed(app).direction[0];
            Vec3::new(d[0], d[1], d[2])
        };
        light(&mut app, LightingMessage::Lamp(0, LampNumber::Up, 90.0));
        assert!((toward(&app) - Vec3::Y).length() < 1.0e-5, "{:?}", toward(&app));
        light(&mut app, LightingMessage::Lamp(0, LampNumber::Up, 0.0));
        light(&mut app, LightingMessage::Lamp(0, LampNumber::Round, 270.0));
        assert!((toward(&app) - Vec3::NEG_X).length() < 1.0e-5, "{:?}", toward(&app));
        light(&mut app, LightingMessage::Lamp(0, LampNumber::Round, 0.0));
        let front = toward(&app);
        assert!((front - Vec3::Z).length() < 1.0e-5);
        light(&mut app, LightingMessage::Lamp(0, LampNumber::Round, 360.0));
        assert!((toward(&app) - front).length() < 1.0e-5);
        light(&mut app, LightingMessage::Lamp(0, LampNumber::Round, 90.0));
        assert!((toward(&app) - Vec3::X).length() < 1.0e-5, "90 is not to the right");
    }

    /// "With the camera" reaches the rig's flag and the block's.
    #[test]
    fn with_the_camera_reaches_the_rig() {
        let mut app = app();
        assert!(app.lighting.setting.rig().lights[0].with_camera);
        light(&mut app, LightingMessage::WithCamera(0, false));
        assert!(!app.lighting.setting.rig().lights[0].with_camera);
        assert_eq!(handed(&app).direction[0][3], 1.0, "the shader was not told it is fixed");
        light(&mut app, LightingMessage::WithCamera(0, true));
        assert_eq!(handed(&app).direction[0][3], 0.0);
        // Off is no light, kept in its place.
        light(&mut app, LightingMessage::On(0, false));
        assert_eq!(handed(&app).colour[0][..3], [0.0; 3]);
        assert_eq!(app.lighting.setting.lamps.len(), 2);
    }

    /// Lights are added to four and no more, and removed.
    #[test]
    fn a_fifth_light_is_refused() {
        let mut app = app();
        assert_eq!(app.lighting.setting.lamps.len(), 2);
        light(&mut app, LightingMessage::Added);
        light(&mut app, LightingMessage::Added);
        assert_eq!(app.lighting.setting.lamps.len(), 4);
        assert_eq!(app.lighting.chosen, 3);
        light(&mut app, LightingMessage::Added);
        assert_eq!(app.lighting.setting.lamps.len(), 4);
        assert_eq!(app.status, "4 lights at most");
        light(&mut app, LightingMessage::Removed(3));
        light(&mut app, LightingMessage::Removed(0));
        assert_eq!(app.lighting.setting.lamps.len(), 2);
        assert!(app.lighting.chosen < 2);
        light(&mut app, LightingMessage::Removed(9));
        assert_eq!(app.lighting.setting.lamps.len(), 2);
    }

    /// Strengths and colours are held to their ranges, and a value that is
    /// not a number changes nothing; nor does a hex that is not one.
    #[test]
    fn values_are_held_to_their_ranges() {
        let mut app = app();
        light(&mut app, LightingMessage::Lamp(0, LampNumber::Strength, 99.0));
        assert_eq!(app.lighting.setting.lamps[0].strength, 3.0);
        light(&mut app, LightingMessage::Lamp(0, LampNumber::Up, -400.0));
        assert_eq!(app.lighting.setting.lamps[0].up, -90.0);
        light(&mut app, LightingMessage::Global(-1.0));
        assert_eq!(app.lighting.setting.global, 0.0);
        let before = app.lighting.setting.clone();
        light(&mut app, LightingMessage::Lamp(0, LampNumber::Strength, f32::NAN));
        light(&mut app, LightingMessage::Lamp(1, LampNumber::Round, f32::INFINITY));
        light(&mut app, LightingMessage::Global(f32::NAN));
        light(&mut app, LightingMessage::Hex(Tint::Sky, "blue".to_string()));
        light(&mut app, LightingMessage::Channel(Tint::Sky, 7, 10));
        light(&mut app, LightingMessage::Lamp(7, LampNumber::Strength, 1.0));
        assert_eq!(app.lighting.setting, before);
        // A typed field that is not a number is dropped by the field
        // (`ui::Number::submitted`), and the light is as it was.
        app.drafts.insert(LampNumber::Strength.key(), "bright".to_string());
        let submitted = crate::ui::number(
            &app.drafts,
            LampNumber::Strength.key(),
            "Strength",
            1.0,
            LampNumber::Strength.range(),
            |value| Message::Lighting(LightingMessage::Lamp(0, LampNumber::Strength, value)),
        )
        .submitted();
        update(&mut app, submitted);
        assert_eq!(app.lighting.setting, before);
        // A colour channel, and a hex.
        light(&mut app, LightingMessage::Channel(Tint::Light(0), 0, 255));
        light(&mut app, LightingMessage::Channel(Tint::Light(0), 1, 0));
        light(&mut app, LightingMessage::Channel(Tint::Light(0), 2, 0));
        assert_eq!(app.lighting.setting.lamps[0].colour, [1.0, 0.0, 0.0]);
        light(&mut app, LightingMessage::Hex(Tint::Ground, "#808080".to_string()));
        assert_eq!(app.lighting.setting.tint(Tint::Ground), Some([128, 128, 128]));
    }

    /// Each material reaches the renderer, and Polystyrene's colour and
    /// Resin's are each their own.
    #[test]
    fn each_material_reaches_the_renderer() {
        let mut app = app();
        for (unpainted, material) in [
            (Unpainted::Polystyrene, Material::Polystyrene(POLYSTYRENE_GREY)),
            (Unpainted::GreenStuff, Material::GreenStuff),
            (Unpainted::Pewter, Material::Pewter),
            (Unpainted::Resin, Material::Resin(RESIN_WHITE)),
            (Unpainted::Clay, Material::Clay),
        ] {
            light(&mut app, LightingMessage::Material(unpainted));
            assert_eq!(handed(&app).surface(), material.surface(), "{unpainted}");
        }
        light(&mut app, LightingMessage::Material(Unpainted::Polystyrene));
        light(&mut app, LightingMessage::Colour(Tint::Polystyrene, [200, 30, 30]));
        assert_eq!(handed(&app).surface(), Material::Polystyrene([200, 30, 30]).surface());
        light(&mut app, LightingMessage::Material(Unpainted::Resin));
        assert_eq!(app.lighting.setting.resin, RESIN_WHITE, "resin took polystyrene's colour");
        assert_eq!(handed(&app).surface(), Material::Resin(RESIN_WHITE).surface());
        light(&mut app, LightingMessage::Colour(Tint::Resin, RESIN_TAN));
        assert_eq!(app.lighting.setting.polystyrene, [200, 30, 30]);
        assert_eq!(handed(&app).surface(), Material::Resin(RESIN_TAN).surface());
    }

    /// What is kept is read back the same, through a scratch directory and
    /// never the user's: a preset as shipped by its name, and a preset's
    /// lights changed value by value. Until issue 372 the second was "a rig
    /// of the user's own", no preset lit, and choosing Sky after lost it;
    /// now it is Lightbox's lights, Lightbox lit, and kept with Sky lit.
    #[test]
    fn what_is_kept_is_read_back_the_same() {
        let scratch = std::env::temp_dir().join(format!("hani-lighting-{}", std::process::id()));
        let path = scratch.join(FILE);
        let mut app = app();
        light(&mut app, LightingMessage::Preset(Preset::Lightbox));
        light(&mut app, LightingMessage::Material(Unpainted::Resin));
        light(&mut app, LightingMessage::Colour(Tint::Resin, RESIN_GREY));
        light(&mut app, LightingMessage::Colour(Tint::Polystyrene, [10, 20, 30]));
        app.lighting.setting.keep_in(Some(&path)).expect("kept");
        let back = Setting::read_from(Some(&path));
        assert_eq!(back.preset, Preset::Lightbox);
        assert_eq!(back, app.lighting.setting);

        light(&mut app, LightingMessage::Lamp(1, LampNumber::Round, 123.25));
        light(&mut app, LightingMessage::On(2, false));
        light(&mut app, LightingMessage::WithCamera(0, true));
        light(&mut app, LightingMessage::Lamp(0, LampNumber::Falloff, 2.5));
        light(&mut app, LightingMessage::Hex(Tint::Sky, "102030".to_string()));
        light(&mut app, LightingMessage::Global(0.42));
        assert_eq!(app.lighting.setting.preset, Preset::Lightbox);
        let lightbox = app.lighting.setting.lights();
        app.lighting.setting.keep_in(Some(&path)).expect("kept");
        assert_eq!(Setting::read_from(Some(&path)), app.lighting.setting);
        light(&mut app, LightingMessage::Preset(Preset::Sky));
        app.lighting.setting.keep_in(Some(&path)).expect("kept");
        let back = Setting::read_from(Some(&path));
        assert_eq!(back, app.lighting.setting);
        assert_eq!(back.lights_of(Preset::Lightbox), lightbox, "Lightbox's lights were lost");
        std::fs::remove_dir_all(&scratch).ok();

        assert_eq!(Setting::read_from(Some(&scratch.join("not-there"))), Setting::default());
        assert_eq!(Setting::read_from(None), Setting::default());
        assert_eq!(Setting::default().keep_in(None), Ok(()));
    }

    /// A kept file of nonsense gives the defaults for what cannot be read,
    /// and what can be read is read.
    #[test]
    fn a_file_of_nonsense_gives_the_defaults() {
        assert_eq!(Setting::from_text(""), Setting::default());
        assert_eq!(Setting::from_text("\u{0}\u{1}garbage\n= =\n=="), Setting::default());
        let five = "preset = own\nlights = 5\nlight1.strength = 1\nmaterial = pewter\n";
        let read = Setting::from_text(five);
        assert_eq!(read.lamps, Setting::default().lamps, "five lights were read");
        assert_eq!(read.material, Unpainted::Pewter);
        let bad = "preset = banana\nmaterial = wood\npolystyrene = #GGGGGG\nresin = 12\n\
                   lights = 2\nglobal = lots\nsky = 1 2 3\nground = 0.5 0.5\n\
                   light1.round = 999\nlight1.up = NaN\nlight1.strength = 0.25\n\
                   light1.on = maybe\nlight1.colour = 0.1 0.2 x\nlight2.falloff = inf\n";
        // A preset nobody knows, with lights unprefixed, is read as a file
        // from before issue 372 with `preset = own` was. Until that issue
        // the rig was no preset's, and a light's value that could not be
        // read was `Lamp::added`'s; now it is Studio's lights, and such a
        // value Studio's own light's.
        let read = Setting::from_text(bad);
        let usual = Setting::default();
        assert_eq!(read.preset, Preset::Studio);
        assert_eq!(read.material, Unpainted::Clay);
        assert_eq!((read.polystyrene, read.resin), (usual.polystyrene, usual.resin));
        assert_eq!((read.global, read.sky, read.ground), (usual.global, usual.sky, usual.ground));
        assert_eq!(read.lamps.len(), 2);
        assert_eq!(read.lamps[0], Lamp { strength: 0.25, ..usual.lamps[0] });
        assert_eq!(read.lamps[1], usual.lamps[1]);
        // The same under a preset's name, with a third light it has not.
        let bad = "preset = overhead\noverhead.lights = 2\noverhead.light1.up = NaN\n\
                   overhead.light2.strength = 0.25\noverhead.light2.on = maybe\n";
        let read = Setting::from_text(bad);
        let shipped = Lights::shipped(Preset::Overhead);
        assert_eq!(read.preset, Preset::Overhead);
        assert_eq!(read.lamps, vec![shipped.lamps[0], Lamp { strength: 0.25, ..Lamp::added() }]);
        // A block that reads as the preset shipped is no change kept: the
        // preset is as shipped, and follows the build.
        assert_eq!(
            Setting::from_text("preset = studio\noverhead.lights = 1\n"),
            Setting::default()
        );
    }

    /// The Scene tab with LIGHTING and UNPAINTED MATERIAL open, each of
    /// them shut at the start.
    fn on_the_scene_tab(app: &mut Hani) {
        update(app, Message::DockTabChosen(DockTab::Scene));
        for which in [PanelSection::Lighting, PanelSection::UnpaintedMaterial] {
            if !app.expanded[which as usize] {
                update(app, Message::SectionToggled(which));
            }
        }
    }

    /// Press the control whose tip is `tip` on the dock, as drawn, and
    /// hand the application what it sent.
    fn press_tip(app: &mut Hani, tip: &str) -> usize {
        let said = super::super::pressing::Screen::of(app.dock()).press_tip(tip);
        let sent = said.len();
        for message in said {
            update(app, message);
        }
        sent
    }

    const LIGHTS_RESET: &str =
        "This preset's lights as shipped, the other presets and the material as they are";
    const MATERIAL_RESET: &str = "Back to clay, and both colours to theirs, the lights as they are";

    /// A setting with nothing of it the default: Overhead lit with its
    /// lights changed (until issue 372, "a rig of the user's own", no preset
    /// lit), resin of their colour, polystyrene of theirs.
    fn all_changed(app: &mut Hani) {
        light(app, LightingMessage::Preset(Preset::Overhead));
        light(app, LightingMessage::Added);
        light(app, LightingMessage::Global(0.42));
        light(app, LightingMessage::Colour(Tint::Sky, [9, 8, 7]));
        light(app, LightingMessage::Colour(Tint::Polystyrene, [1, 2, 3]));
        light(app, LightingMessage::Material(Unpainted::Resin));
        light(app, LightingMessage::Colour(Tint::Resin, RESIN_TAN));
        let usual = Setting::default();
        let setting = &app.lighting.setting;
        assert_eq!(setting.preset, Preset::Overhead);
        assert_ne!(setting.lights(), Lights::shipped(Preset::Overhead));
        assert_ne!(setting.lamps, usual.lamps);
        assert_ne!((setting.global, setting.sky), (usual.global, usual.sky));
        assert_ne!(setting.material, usual.material);
        assert_ne!((setting.polystyrene, setting.resin), (usual.polystyrene, usual.resin));
    }

    /// The rig's half of a setting, and the material's.
    fn lights_half(setting: &Setting) -> (Preset, Lights, [Option<Lights>; 4]) {
        (setting.preset, setting.lights(), setting.others.clone())
    }

    fn material_of(setting: &Setting) -> (Unpainted, [u8; 3], [u8; 3]) {
        (setting.material, setting.polystyrene, setting.resin)
    }

    /// LIGHTING's Reset, pressed on the dock, puts back the lit preset's
    /// lights as shipped and leaves the material and both its colours as
    /// they were: in hand, in what the renderer is handed, and in the file
    /// (issue 345). Until issue 372 the lights put back were Studio's, and
    /// the status line "lights reset"; now they are Overhead's, the preset
    /// lit, which stays lit, and the status line names it.
    #[test]
    fn lightings_reset_leaves_the_material_alone() {
        if super::super::pressing::stands_down("LIGHTING's Reset") {
            return;
        }
        let scratch = super::super::test_support::scratch("lights-reset");
        let path = scratch.join(FILE);
        let mut app = app();
        all_changed(&mut app);
        on_the_scene_tab(&mut app);
        let material = material_of(&app.lighting.setting);
        light(&mut app, LightingMessage::Opened(Some(Tint::Resin)));

        assert_eq!(press_tip(&mut app, LIGHTS_RESET), 1, "LIGHTING's Reset sent nothing");
        let setting = &app.lighting.setting;
        let shipped = (Preset::Overhead, Lights::shipped(Preset::Overhead), Default::default());
        assert_eq!(lights_half(setting), shipped, "the lights");
        assert_eq!(material_of(setting), material, "LIGHTING's Reset reached the material");
        assert_eq!(app.lighting.open, Some(Tint::Resin), "the resin's colour was shut");
        assert_eq!(handed(&app).surface(), Material::Resin(RESIN_TAN).surface());
        assert_eq!(app.status, "Overhead lights reset");

        app.lighting.setting.keep_in(Some(&path)).expect("kept");
        let back = Setting::read_from(Some(&path));
        assert_eq!(material_of(&back), material, "the file lost the material");
        assert_eq!(lights_half(&back), shipped, "the file's lights");

        // A preset chosen after is that preset, the material still kept.
        light(&mut app, LightingMessage::Preset(Preset::Lightbox));
        assert_eq!(app.lighting.setting.preset, Preset::Lightbox);
        assert_eq!(material_of(&app.lighting.setting), material);
        std::fs::remove_dir_all(&scratch).ok();
    }

    /// UNPAINTED MATERIAL's Reset, pressed on the dock, puts back the clay
    /// and both colours, and leaves the lights as they were, the lit
    /// preset's changes still made (until issue 372, "a rig of the user's
    /// own still their own"): in hand, in what the renderer is handed, and
    /// in the file (issue 345).
    #[test]
    fn the_materials_reset_leaves_the_lights_alone() {
        if super::super::pressing::stands_down("the material's Reset") {
            return;
        }
        let scratch = super::super::test_support::scratch("material-reset");
        let path = scratch.join(FILE);
        let mut app = app();
        all_changed(&mut app);
        on_the_scene_tab(&mut app);
        let lights = lights_half(&app.lighting.setting);
        let rig = app.lighting.setting.rig();
        light(&mut app, LightingMessage::Opened(Some(Tint::Sky)));

        assert_eq!(press_tip(&mut app, MATERIAL_RESET), 1, "the material's Reset sent nothing");
        let setting = &app.lighting.setting;
        assert_eq!(material_of(setting), material_of(&Setting::default()), "the material");
        assert_eq!(lights_half(setting), lights, "the material's Reset reached the lights");
        assert_eq!(app.lighting.open, Some(Tint::Sky), "the sky's colour was shut");
        assert_eq!(handed(&app), LightBlock::new(&rig, Material::Clay));
        assert_eq!(app.status, "material reset");

        app.lighting.setting.keep_in(Some(&path)).expect("kept");
        let back = Setting::read_from(Some(&path));
        assert_eq!(lights_half(&back), lights, "the file lost the lights");
        assert_eq!(material_of(&back), material_of(&Setting::default()), "the file's material");

        // A preset chosen after is that preset, the material still clay.
        light(&mut app, LightingMessage::Preset(Preset::Sky));
        assert_eq!(app.lighting.setting.preset, Preset::Sky);
        assert_eq!(material_of(&app.lighting.setting), material_of(&Setting::default()));
        std::fs::remove_dir_all(&scratch).ok();
    }

    /// LIGHTING's Reset hands the renderer the lit preset as shipped.
    /// Until issue 372 it put back Studio's lights from any preset (this
    /// test, then `lightings_reset_hands_the_renderer_studio`, changed
    /// Overhead's lights and Reset gave the default setting); now from
    /// Overhead it gives Overhead as shipped, which is
    /// `reset_puts_back_the_lit_preset_alone`, and from Studio, Studio.
    #[test]
    fn lightings_reset_hands_the_renderer_the_lit_preset_as_shipped() {
        let mut app = app();
        light(&mut app, LightingMessage::Preset(Preset::Overhead));
        light(&mut app, LightingMessage::Added);
        light(&mut app, LightingMessage::Reset);
        assert_eq!(app.lighting.setting.preset, Preset::Overhead);
        assert!(same_rig(&app.lighting.setting.rig(), &Preset::Overhead.rig()));
        assert_eq!(handed(&app), app.lighting.setting.block());
        light(&mut app, LightingMessage::Preset(Preset::Studio));
        light(&mut app, LightingMessage::Added);
        light(&mut app, LightingMessage::Reset);
        assert_eq!(app.lighting.setting, Setting::default());
        // The default block, the lights' directions to within the rounding
        // of their two angles.
        let (got, wanted) = (handed(&app), LightBlock::default());
        for at in 0..MAX_LIGHTS {
            for c in 0..4 {
                assert!((got.direction[at][c] - wanted.direction[at][c]).abs() < 1.0e-5);
            }
        }
        assert_eq!(LightBlock { direction: wanted.direction, ..got }, wanted);
    }

    /// View > Lighting brings the block into view: the dock's pane is sent
    /// to its head, where the block is. Shutting it asks nothing of the
    /// pane. The same fault as the soft joins' chip had
    /// (`app/booleans.rs`), found in review of its fix.
    #[test]
    fn view_lighting_comes_up_in_view() {
        let mut app = app();
        let asked = |app: &mut Hani, message: LightingMessage| {
            app.update(Message::Lighting(message)).units()
        };
        assert_eq!(asked(&mut app, LightingMessage::Shown(true)), 1);
        assert!(app.lighting_shown());
        assert_eq!(asked(&mut app, LightingMessage::Shown(false)), 0);
        assert_eq!(asked(&mut app, LightingMessage::Global(0.5)), 0);
    }

    /// View > Lighting shows the block in the dock and shuts it; every
    /// state of the block draws, and the window with it.
    #[test]
    fn every_state_of_the_block_draws() {
        let mut app = app();
        assert!(!app.lighting_shown());
        light(&mut app, LightingMessage::Shown(true));
        assert!(app.lighting_shown());
        drop(app.view());
        for preset in Preset::ALL {
            light(&mut app, LightingMessage::Preset(preset));
            for material in Unpainted::ALL {
                light(&mut app, LightingMessage::Material(material));
                drop(app.unpainted_material_block());
            }
        }
        light(&mut app, LightingMessage::Preset(Preset::Lightbox));
        light(&mut app, LightingMessage::Added);
        for at in 0..MAX_LIGHTS {
            light(&mut app, LightingMessage::Chosen(at));
            for shaped in [false, true] {
                light(&mut app, LightingMessage::Shaped(shaped));
                drop(app.lighting_block());
            }
        }
        for tint in [Tint::Light(1), Tint::Sky, Tint::Ground, Tint::Polystyrene, Tint::Resin] {
            light(&mut app, LightingMessage::Opened(Some(tint)));
            light(&mut app, LightingMessage::Hex(tint, "12".to_string()));
            drop(app.lighting_block());
            drop(app.unpainted_material_block());
        }
        for workspace in crate::message::Workspace::ALL {
            update(&mut app, Message::WorkspaceChosen(workspace));
            light(&mut app, LightingMessage::Shown(true));
            drop(app.view());
        }
        light(&mut app, LightingMessage::Shown(false));
        assert!(!app.lighting_shown());
    }

    use proptest::prelude::*;

    /// Any light the block can set.
    fn a_lamp() -> impl Strategy<Value = Lamp> {
        let numbers = (0.0f32..=360.0, -90.0f32..=90.0, 0.0f32..=3.0, 0.0f32..=1.0, 0.5f32..=4.0);
        (any::<bool>(), any::<bool>(), numbers, 0.0f32..=1.0, prop::array::uniform3(0.0f32..=1.0))
            .prop_map(
                |(on, with_camera, (round, up, strength, wrap, falloff), highlight, colour)| Lamp {
                    on,
                    with_camera,
                    round,
                    up,
                    strength,
                    colour,
                    wrap,
                    falloff,
                    highlight,
                },
            )
    }

    /// Any lights of a preset.
    fn some_lights() -> impl Strategy<Value = Lights> {
        let colour = || prop::array::uniform3(0.0f32..=1.0);
        (prop::collection::vec(a_lamp(), 0..=MAX_LIGHTS), 0.0f32..=2.0, colour(), colour())
            .prop_map(|(lamps, global, sky, ground)| Lights { lamps, global, sky, ground })
    }

    /// Any setting: any preset lit with any lights, each other preset as
    /// shipped or with any lights, any material and colours.
    fn a_setting() -> impl Strategy<Value = Setting> {
        let colour = || prop::array::uniform3(any::<u8>());
        (
            prop::sample::select(Preset::ALL.to_vec()),
            prop::option::of(some_lights()),
            prop::array::uniform4(prop::option::of(some_lights())),
            prop::sample::select(Unpainted::ALL.to_vec()),
            colour(),
            colour(),
        )
            .prop_map(|(preset, lit, others, material, polystyrene, resin)| {
                let mut setting =
                    Setting { preset, material, polystyrene, resin, ..Setting::default() };
                setting.put(lit.unwrap_or_else(|| Lights::shipped(preset)));
                for (at, lights) in others.into_iter().enumerate() {
                    let other = Preset::ALL[at];
                    setting.others[at] = lights
                        .filter(|lights| other != preset && *lights != Lights::shipped(other));
                }
                setting
            })
    }

    /// A colour the block sets, of a light there may not be.
    fn a_tint() -> impl Strategy<Value = Tint> {
        prop_oneof![
            (0..MAX_LIGHTS + 1).prop_map(Tint::Light),
            Just(Tint::Sky),
            Just(Tint::Ground),
            Just(Tint::Polystyrene),
            Just(Tint::Resin),
        ]
    }

    /// Any press or change the block sends, Reset among them, with places
    /// past the lights there are and numbers past their ranges.
    fn a_message() -> impl Strategy<Value = LightingMessage> {
        let at = || 0..MAX_LIGHTS + 1;
        let typed = prop::sample::select(vec!["#102030", "12", "abcdef", "zz", ""]);
        prop_oneof![
            3 => prop::sample::select(Preset::ALL.to_vec()).prop_map(LightingMessage::Preset),
            2 => (-1.0f32..3.0).prop_map(LightingMessage::Global),
            3 => (at(), prop::sample::select(LampNumber::ALL.to_vec()), -100.0f32..400.0)
                .prop_map(|(at, which, value)| LightingMessage::Lamp(at, which, value)),
            1 => (a_tint(), prop::array::uniform3(any::<u8>()))
                .prop_map(|(tint, rgb)| LightingMessage::Colour(tint, rgb)),
            1 => (a_tint(), 0..4usize, any::<u8>())
                .prop_map(|(tint, channel, level)| LightingMessage::Channel(tint, channel, level)),
            1 => (a_tint(), typed)
                .prop_map(|(tint, typed)| LightingMessage::Hex(tint, typed.to_string())),
            1 => Just(LightingMessage::Added),
            1 => at().prop_map(LightingMessage::Removed),
            1 => (at(), any::<bool>()).prop_map(|(at, on)| LightingMessage::On(at, on)),
            1 => (at(), any::<bool>()).prop_map(|(at, with)| LightingMessage::WithCamera(at, with)),
            1 => at().prop_map(LightingMessage::Chosen),
            1 => prop::option::of(a_tint()).prop_map(LightingMessage::Opened),
            1 => prop::sample::select(Unpainted::ALL.to_vec()).prop_map(LightingMessage::Material),
            1 => Just(LightingMessage::Reset),
            1 => Just(LightingMessage::MaterialReset),
        ]
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(64))]

        /// Any setting is read back from its file as it was: the preset
        /// lit, its lights, each other preset's, the material.
        #[test]
        fn any_setting_is_read_back_from_its_file(setting in a_setting()) {
            prop_assert_eq!(Setting::from_text(&setting.to_text()), setting);
        }

        /// Issue 372: no sequence of presses and changes other than Reset
        /// changes a preset that is not lit; a preset pressed changes no
        /// preset's lights, its own included; Reset puts the lit one back
        /// as shipped and no other; and whatever the sequence left is read
        /// back from the file as it is.
        #[test]
        fn only_the_lit_preset_changes_and_only_reset_unmakes_it(
            messages in prop::collection::vec(a_message(), 1..40),
        ) {
            let mut app = app();
            for message in messages {
                let setting = &app.lighting.setting;
                let lit = setting.preset;
                let before = Preset::ALL.map(|preset| setting.lights_of(preset));
                light(&mut app, message.clone());
                let setting = &app.lighting.setting;
                prop_assert!(setting.others[setting.preset as usize].is_none());
                for (at, preset) in Preset::ALL.into_iter().enumerate() {
                    let after = setting.lights_of(preset);
                    match &message {
                        LightingMessage::Reset if preset == lit => {
                            prop_assert_eq!(&after, &Lights::shipped(preset));
                        }
                        LightingMessage::Preset(_) => {
                            prop_assert_eq!(&after, &before[at], "{:?} pressed changed {:?}", message, preset);
                        }
                        _ if preset == lit => {}
                        _ => prop_assert_eq!(&after, &before[at], "{:?} changed {:?}, {:?} lit", message, preset, lit),
                    }
                }
                if let LightingMessage::Preset(preset) = message {
                    prop_assert_eq!(setting.preset, preset);
                } else {
                    prop_assert_eq!(setting.preset, lit, "{:?} lit another preset", message);
                }
            }
            let setting = &app.lighting.setting;
            prop_assert_eq!(&Setting::from_text(&setting.to_text()), setting);
        }
    }
}
