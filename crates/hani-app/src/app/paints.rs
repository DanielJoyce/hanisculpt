// SPDX-License-Identifier: AGPL-3.0-only

//! How the paint brush touches the model (loaded, a wash, a drybrush, a
//! sponge, a fill), the brush's settings for each, and the exports that
//! carry colour.

use glam::Vec3;
use hani_core::paint::catch::{Coat, Drybrush, Sponge};
use iced::widget::{button, checkbox, column, row, text};
use iced::{Element, Length};

use super::Hani;
use crate::message::{Message, PaintTouch, PanelSection, TouchSetting};
use crate::theme;

/// The sizes a baked texture can be, in texels on a side. The middle one is
/// what the application starts on: at a 28 mm figure it is a texel every 30
/// microns or so, which is finer than the voxels the paint is in.
pub(super) const TEXTURE_SIZES: [u32; 3] = [1024, 2048, 4096];

/// How far a drybrush goes on one load by default, in millimetres. About the
/// height of a 28 mm figure and a bit: one pass down a cloak.
const DEFAULT_LOAD_MM: f32 = 40.0;

/// The ranges of the touch sliders, which are also what a setting is clamped
/// to on arrival.
pub(super) const CATCH_RANGE: std::ops::RangeInclusive<f32> = 0.05..=1.0;
pub(super) const STREAK_RANGE: std::ops::RangeInclusive<f32> = 0.0..=1.0;
pub(super) const BRISTLE_RANGE: std::ops::RangeInclusive<f32> = 0.1..=2.0;
pub(super) const LOAD_RANGE: std::ops::RangeInclusive<f32> = 0.0..=200.0;
pub(super) const DENSITY_RANGE: std::ops::RangeInclusive<f32> = 0.02..=1.0;
pub(super) const GRAIN_RANGE: std::ops::RangeInclusive<f32> = 0.1..=4.0;
pub(super) const EDGES_RANGE: std::ops::RangeInclusive<f32> = 0.0..=1.0;
pub(super) const SHARPNESS_RANGE: std::ops::RangeInclusive<f32> = 0.05..=1.0;

/// The most surface voxels one click of a fill may flood.
///
/// A fill costs about a microsecond and a half a voxel it paints, measured
/// in `hani_core::paint::fill`, and paints about six through the band for
/// each one on the surface. So this is about a second and a half at worst,
/// which is as long as a click should ever take, and is a patch 7 cm across
/// at a quarter millimetre. A model with no lines on it at all is what the
/// *Coat the body* button is for.
pub(super) const FILL_LIMIT: usize = 150_000;

/// How the paint brush touches the model, and the stroke in progress.
///
/// One struct on the application and not seven fields, since they travel
/// together. The settings are the brush's: they are not
/// saved with a document and no document changes when they do.
#[derive(Debug)]
pub(super) struct TouchState {
    pub kind: PaintTouch,
    pub dry: Drybrush,
    pub sponge: Sponge,
    /// Whether a fill stops at creases, at edges, and how sharp a line has
    /// to be to count, as a share of a full crease.
    pub fill_stops_at_creases: bool,
    pub fill_stops_at_edges: bool,
    pub fill_sharpness: f32,
    /// How far a drybrush goes before it runs out, in millimetres. Zero for
    /// one that never does.
    pub load_mm: LoadMm,
    /// The streak the bristle marks' box was unticked at, which it brings
    /// back when it is ticked again; the drybrush's default until it is
    /// first unticked. In memory only, as the rest of the touch is.
    marks_streak: f32,
    /// How many strokes have begun, which is where each one's seed comes
    /// from: a second stroke has to leave a different speckle from the
    /// first, and the same one every time the same session is replayed.
    strokes: u32,
    /// Where the stroke in progress began, and its seed.
    origin: Vec3,
    seed: u32,
    /// How far it has gone, and from where the next step is measured.
    travelled: f32,
    last: Vec3,
}

/// A length in millimetres, named so that a bare number in a test is not
/// mistaken for a share.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct LoadMm(pub f32);

impl Default for TouchState {
    fn default() -> Self {
        Self {
            kind: PaintTouch::default(),
            dry: Drybrush::default(),
            sponge: Sponge::default(),
            // Both on: a fill that stops at nothing is the whole body, and
            // there is a button for that.
            fill_stops_at_creases: true,
            fill_stops_at_edges: true,
            fill_sharpness: 0.3,
            load_mm: LoadMm(DEFAULT_LOAD_MM),
            marks_streak: Drybrush::default().streak,
            strokes: 0,
            origin: Vec3::ZERO,
            seed: 0,
            travelled: 0.0,
            last: Vec3::ZERO,
        }
    }
}

impl TouchState {
    /// Change one setting, clamped to its slider's range.
    pub(super) fn set(&mut self, setting: TouchSetting) {
        match setting {
            TouchSetting::DryCatch(value) => self.dry.catch = clamped(value, CATCH_RANGE),
            // The slider keeps nothing for the box: a drag sends every
            // value it passes, and the last above nothing on the way down
            // is a sliver (found in review of pull request 337).
            TouchSetting::DryStreak(value) => self.dry.streak = clamped(value, STREAK_RANGE),
            TouchSetting::DryMarks(false) => {
                if self.dry.streak > 0.0 {
                    self.marks_streak = self.dry.streak;
                }
                self.dry.streak = 0.0;
            }
            TouchSetting::DryMarks(true) => {
                if self.dry.streak == 0.0 {
                    self.dry.streak = self.marks_streak;
                }
            }
            TouchSetting::DryBristle(mm) => self.dry.bristle_mm = clamped(mm, BRISTLE_RANGE),
            TouchSetting::DryLoad(mm) => self.load_mm = LoadMm(clamped(mm, LOAD_RANGE)),
            TouchSetting::SpongeDensity(value) => {
                self.sponge.density = clamped(value, DENSITY_RANGE);
            }
            TouchSetting::SpongeGrain(mm) => self.sponge.grain_mm = clamped(mm, GRAIN_RANGE),
            TouchSetting::SpongeEdges(value) => self.sponge.edges = clamped(value, EDGES_RANGE),
            TouchSetting::SpongeReach(value) => self.sponge.reach = value.clamp(0.0, 1.0),
            TouchSetting::SpongeLight(value) => self.sponge.toward_light = value.clamp(0.0, 1.0),
            TouchSetting::SpongeFoam(foam) => self.sponge.foam = foam,
            TouchSetting::FillStopsAtCreases(on) => self.fill_stops_at_creases = on,
            TouchSetting::FillStopsAtEdges(on) => self.fill_stops_at_edges = on,
            TouchSetting::FillSharpness(value) => {
                self.fill_sharpness = clamped(value, SHARPNESS_RANGE);
            }
        }
    }

    /// The coat for the stamp at `centre`. `first` is whether it is the
    /// first stamp of a stroke, which is when the seed and the origin are
    /// fixed and the load is full.
    fn coat(&mut self, centre: Vec3, first: bool) -> Coat {
        if first {
            self.strokes = self.strokes.wrapping_add(1);
            // Spread, so that stroke 1 and stroke 2 do not differ in one bit
            // of a hash's input.
            self.seed = self.strokes.wrapping_mul(0x9e37_79b1) ^ 0x5bd1_e995;
            self.origin = centre;
            self.travelled = 0.0;
        } else {
            self.travelled += centre.distance(self.last);
        }
        self.last = centre;

        let load = if self.load_mm.0 > 0.0 {
            (1.0 - self.travelled / self.load_mm.0).clamp(0.0, 1.0)
        } else {
            1.0
        };
        Coat { seed: self.seed, origin: self.origin, load }
    }
}

impl Hani {
    /// The machine's filaments as colours, slot 1 first.
    pub(super) fn filament_colours(&self) -> Vec<[u8; 3]> {
        self.palette
            .slots
            .iter()
            .map(|slot| {
                let colour = slot.colour.swatch().into_rgba8();
                [colour[0], colour[1], colour[2]]
            })
            .collect()
    }

    /// What the paints have to become for a file of this format.
    ///
    /// For a PLY, one colour a vertex of each body, in the bodies' order.
    /// For a 3MF, nothing is returned and each body's triangles are given
    /// the filament nearest the colour painted on them; a body nobody
    /// painted names none. STL and OBJ carry neither.
    pub(super) fn bake_for(
        &self,
        format: crate::message::ExportFormat,
        bodies: &mut [hani_core::ExportedBody],
    ) -> Vec<Vec<[u8; 3]>> {
        use crate::message::ExportFormat;
        let filaments = self.filament_colours();
        let bake =
            hani_core::paint::bake::Bake { filaments: &filaments, unpainted: self.bare_colour() };
        match format {
            ExportFormat::Ply => bodies
                .iter()
                .map(|(meta, mesh, _)| match self.doc.volume(meta.id) {
                    Some(volume) => bake.vertex_colours(volume, mesh),
                    // A body the document no longer holds cannot have been
                    // exported in the first place. Bare, and not a panic.
                    None => vec![self.bare_colour(); mesh.positions.len()],
                })
                .collect(),
            ExportFormat::ThreeMf => {
                // What is painted prints in the filament nearest it.
                for (meta, mesh, _) in bodies.iter_mut() {
                    if let Some(volume) = self.doc.volume(meta.id) {
                        mesh.slots = bake.printed_slots(volume, mesh);
                    }
                }
                Vec::new()
            }
            // A texture is baked from the model, by `textures_for`.
            ExportFormat::Stl | ExportFormat::Obj | ExportFormat::Textured | ExportFormat::Glb => {
                Vec::new()
            }
        }
    }

    /// Each body laid out flat, and its paint as a picture on that.
    ///
    /// Each body is unwrapped and baked here, from the mesh that is being
    /// written, whatever detail it was exported at: the texture is read off
    /// the model and not off the mesh, so a decimated export keeps its
    /// fine paint. See `hani_core::export::texture`.
    fn textures_for(
        &self,
        bodies: &[hani_core::ExportedBody],
    ) -> Vec<(hani_core::export::unwrap::Unwrap, hani_core::export::texture::Texture)> {
        use hani_core::export::texture::Texture;
        use hani_core::export::unwrap::UnwrapSpec;

        let filaments = self.filament_colours();
        let bake =
            hani_core::paint::bake::Bake { filaments: &filaments, unpainted: self.bare_colour() };
        let spec = UnwrapSpec { size: self.texture_size, ..UnwrapSpec::default() };
        bodies
            .iter()
            .map(|(meta, mesh, _)| {
                let unwrap = mesh.unwrapped(spec);
                let texture = match self.doc.volume(meta.id) {
                    Some(volume) => unwrap.baked(mesh, volume, &bake, spec.margin),
                    // As for a PLY in `bake_for`: bare, and not a panic.
                    None => {
                        let [red, green, blue] = self.bare_colour();
                        let texels = spec.size as usize * spec.size as usize;
                        Texture { size: spec.size, rgba: [red, green, blue, 255].repeat(texels) }
                    }
                };
                (unwrap, texture)
            })
            .collect()
    }

    /// Write the bodies as an OBJ with a material file and a picture each.
    ///
    /// The OBJ goes to `obj`, which the caller has open at `path`. The
    /// material file and the pictures go beside it under the same name:
    /// `figure.obj`, `figure.mtl`, `figure_1.png`, `figure_2.png`.
    pub(super) fn write_textured(
        &self,
        bodies: &[hani_core::ExportedBody],
        path: &std::path::Path,
        obj: &mut impl std::io::Write,
    ) -> std::io::Result<()> {
        use hani_core::export::textured::{Textured, write_mtl, write_obj};
        use std::io::Write;

        let stem =
            path.file_stem().map(|stem| stem.to_string_lossy().into_owned()).unwrap_or_default();
        let textures = self.textures_for(bodies);
        let mut pictures = Vec::with_capacity(bodies.len());
        for (index, (_, texture)) in textures.iter().enumerate() {
            let picture = format!("{stem}_{}.png", index + 1);
            // Made in memory and written through `files.rs`, so that in a
            // browser each picture is a download of its own.
            let mut png = Vec::new();
            image::write_buffer_with_format(
                &mut std::io::Cursor::new(&mut png),
                &texture.rgba,
                texture.size,
                texture.size,
                image::ExtendedColorType::Rgba8,
                image::ImageFormat::Png,
            )
            .map_err(std::io::Error::other)?;
            crate::files::replace(&path.with_file_name(&picture), |file| file.write_all(&png))?;
            pictures.push(picture);
        }
        let textured: Vec<Textured<'_>> = bodies
            .iter()
            .zip(&textures)
            .zip(&pictures)
            .map(|(((meta, mesh, _), (unwrap, _)), picture)| Textured {
                name: meta.name.as_str(),
                mesh,
                unwrap,
                picture,
            })
            .collect();
        let materials = format!("{stem}.mtl");
        write_obj(&textured, &materials, obj)?;
        crate::files::replace(&path.with_file_name(&materials), |file| write_mtl(&textured, file))
    }

    /// Write the bodies as one GLB, each with its picture inside the file.
    ///
    /// The same unwrap and the same bake as [`Self::write_textured`]. The
    /// pictures are PNGs here too, made in memory.
    pub(super) fn write_glb(
        &self,
        bodies: &[hani_core::ExportedBody],
        out: &mut impl std::io::Write,
    ) -> std::io::Result<()> {
        let textures = self.textures_for(bodies);
        let encoded = |texture: &hani_core::export::texture::Texture| {
            let mut png = Vec::new();
            image::write_buffer_with_format(
                &mut std::io::Cursor::new(&mut png),
                &texture.rgba,
                texture.size,
                texture.size,
                image::ExtendedColorType::Rgba8,
                image::ImageFormat::Png,
            )
            .map_err(std::io::Error::other)
            .map(|()| png)
        };
        let mut pictures = Vec::with_capacity(bodies.len());
        for (_, texture) in &textures {
            pictures.push(encoded(texture)?);
        }
        // Every body's occlusion, roughness and metal, as a second picture.
        // See `hani_core::export::glb`.
        let margin = hani_core::export::unwrap::UnwrapSpec::default().margin;
        let mut finishes = Vec::with_capacity(bodies.len());
        // And the sculpt's own surface direction, so that a thinned mesh is
        // lit as the model is. See `hani_core::export::normal_map`.
        let mut normal_maps = Vec::with_capacity(bodies.len());
        for ((meta, mesh, _), (unwrap, _)) in bodies.iter().zip(&textures) {
            match self.doc.volume(meta.id) {
                Some(volume) => {
                    finishes.push(Some(encoded(&unwrap.finish_baked(mesh, volume, margin))?));
                    normal_maps.push(Some(encoded(&unwrap.normals_baked(mesh, volume, margin))?));
                }
                None => {
                    finishes.push(None);
                    normal_maps.push(None);
                }
            }
        }
        let parts: Vec<hani_core::export::glb::Body<'_>> = bodies
            .iter()
            .zip(&textures)
            .zip(&pictures)
            .zip(&finishes)
            .zip(&normal_maps)
            .map(|(((((meta, mesh, _), (unwrap, _)), png), finish), normal)| {
                hani_core::export::glb::Body {
                    name: meta.name.as_str(),
                    mesh,
                    unwrap,
                    png,
                    finish_png: finish.as_deref(),
                    normal_png: normal.as_deref(),
                }
            })
            .collect();
        hani_core::export::glb::write(&parts, out)
    }

    /// The exports that carry the paint as a picture: how big the picture
    /// is, the three sizes with the one in use lit, and under it a button
    /// for each format that has one.
    pub(super) fn textured_exports(&self) -> Element<'_, Message> {
        let sizes = TEXTURE_SIZES.into_iter().fold(row![].spacing(theme::S1), |assembled, size| {
            assembled.push(crate::ui::tip(
                button(text(format!("{size}")).size(theme::LABEL_SIZE))
                    .width(Length::Fill)
                    .style(if size == self.texture_size {
                        theme::tool_button_active
                    } else {
                        theme::tool_button
                    })
                    .on_press(Message::TextureSizeChanged(size)),
                format!("A picture {size} pixels square for each body"),
            ))
        });
        let formats = crate::message::ExportFormat::ALL
            .into_iter()
            .filter(|format| format.has_texture())
            .fold(row![].spacing(theme::S2), |assembled, format| {
                assembled.push(crate::ui::tip(
                    button(text(format.label()).size(theme::LABEL_SIZE))
                        .style(theme::tool_button)
                        .on_press(Message::Export(format)),
                    super::tips::export(format),
                ))
            });
        column![text("Texture size").size(theme::LABEL_SIZE).color(theme::TEXT_DIM), sizes, formats]
            .spacing(theme::S1)
            .into()
    }

    /// The coat the paint stroke lays with the stamp at `centre`. What of
    /// the shape a drybrush or a sponge catches is the brush's own ball's
    /// to say (`hani_core::paint::catch`), and not the view's crease gain.
    pub(super) fn coat_for(&mut self, centre: Vec3, first: bool) -> Coat {
        self.touch.coat(centre, first)
    }

    /// The lines a fill stops at and how far it may run, as the panel has
    /// them set.
    pub(super) fn fill_lines(&self) -> hani_core::paint::fill::Fill {
        let sharpness = Some(self.touch.fill_sharpness);
        hani_core::paint::fill::Fill {
            stop_at_creases: sharpness.filter(|_| self.touch.fill_stops_at_creases),
            stop_at_edges: sharpness.filter(|_| self.touch.fill_stops_at_edges),
            crease_gain: super::CAVITY_FEATURE_MM / self.doc.voxel_size() / 4.0,
            limit: FILL_LIMIT,
            into_the_line: hani_core::paint::fill::INTO_THE_LINE,
            // Asked for each pour, so a drag of the fill is held to what the
            // pours before it laid. See `app/ceiling.rs`.
            room: self.room(),
        }
    }

    /// What the drag of a Fill has done, on the status line: all its fills
    /// together, and after it what stops the last, `filled`, where the
    /// pointer is now. That one of them stopped at the limit stays said, for
    /// it is why some of the area is bare.
    pub(super) fn say_what_was_filled(&mut self, filled: hani_core::paint::fill::Filled) {
        use hani_core::paint::fill::Ended;
        let poured = &mut self.painting.poured;
        poured.voxels += filled.voxels;
        poured.at_the_limit |= filled.ended == Ended::AtTheLimit;
        // Any refusal that comes this far is of the ceiling itself, a copy's
        // share having been given back (`Hani::pour_colour`).
        if let (Ended::PastTheCeiling(past), Some(area)) = (filled.ended, filled.refused) {
            poured.refused = Some((past, area));
        }
        let at_the_limit = poured.at_the_limit;
        let stands = !poured.said.is_empty() && poured.said == self.status;
        let did = (poured.voxels > 0).then(|| format!("filled {} voxels", poured.voxels));
        let refused = match filled.ended {
            Ended::PastTheCeiling(past) => Some(super::ceiling::past_words("the fill", past)),
            Ended::OnTheMask => Some(format!(
                "a fill stops where the mask is half or more, as on {} here",
                self.active_body_name()
            )),
            Ended::RanOut | Ended::AtTheLimit => at_the_limit.then(|| {
                format!(
                    "the fill stopped at {FILL_LIMIT} voxels of surface: nothing on the model \
                     stopped it sooner. Coat the body paints all of it"
                )
            }),
        };
        self.status = match (did, refused) {
            (Some(did), Some(refused)) => format!("{did}; {refused}"),
            (Some(said), None) | (None, Some(said)) => said,
            // Off what stopped it, with nothing filled.
            (None, None) if stands => String::new(),
            (None, None) => return,
        };
        self.painting.poured.said.clone_from(&self.status);
    }

    /// TOUCH, on Paint's Tool tab under PAINT IN HAND while the paint brush
    /// is in hand (issue 270, piece 4): the touch buttons, and the chosen
    /// touch's settings. What it holds is the session's and is kept in no
    /// file.
    pub(super) fn touch_block(&self) -> super::folds::Panel<'_> {
        self.section(PanelSection::Touch, || self.touch_picker(true))
    }

    /// How the brush touches: a button each, and the settings of the one
    /// chosen. With `settings` false the buttons alone, for the Space card
    /// and the PAINTS menu.
    pub(super) fn touch_picker(&self, settings: bool) -> Element<'_, Message> {
        let offered: Vec<PaintTouch> = PaintTouch::ALL.to_vec();
        // Four to a row and no more: five in one row, seen on a screen,
        // cut the end off "Loaded". Five are laid out as three and two.
        // Nine are three rows of three: four in a row clipped "Wash", seen
        // on a screen.
        let rows: Vec<&[PaintTouch]> = match offered.len() {
            0..=4 => vec![&offered[..]],
            _ => offered.chunks(3).collect(),
        };
        // What is lit follows the layer as well as the touch chosen.
        let in_hand = self.touch_in_hand();
        let mut picker = column![].spacing(theme::S1);
        for line in rows {
            let kinds = line.iter().fold(row![].spacing(theme::S1), |assembled, kind| {
                assembled.push(crate::ui::tip(
                    button(text(kind.label()).size(theme::LABEL_SIZE))
                        // A share of the row for each letter and two for
                        // the padding: in four equal buttons, seen on a
                        // screen, "Drybrush" ran into its own edge.
                        .width(Length::FillPortion(kind.label().len() as u16 + 2))
                        .style(if *kind == in_hand {
                            theme::tool_button_active
                        } else {
                            theme::tool_button
                        })
                        .on_press(Message::PaintTouchChosen(*kind)),
                    super::tips::touch(*kind),
                ))
            });
            picker = picker.push(kinds);
        }
        if !settings {
            return picker.into();
        }
        let changed = |setting: TouchSetting| Message::PaintTouchChanged(setting);
        match in_hand {
            // No settings: the buttons alone. Wash and Contrast showed
            // Pooling and Pooling reach until issue 270, piece 4 made FILM,
            // on the Layers tab, the one place they are drawn.
            PaintTouch::Loaded | PaintTouch::Wash | PaintTouch::Contrast | PaintTouch::Smooth => {}
            PaintTouch::Airbrush => picker = picker.push(self.airbrush_settings()),
            PaintTouch::Decal => picker = picker.push(self.decal_settings()),
            PaintTouch::Drybrush => {
                let dry = self.touch.dry;
                let load = self.touch.load_mm.0;
                picker = picker
                    .push(
                        crate::ui::number(
                            &self.drafts,
                            "paints.catches",
                            "Catches",
                            dry.catch,
                            CATCH_RANGE,
                            move |v| changed(TouchSetting::DryCatch(v)),
                        )
                        .step(0.01)
                        .shown(format!("{:.2}", dry.catch))
                        .tip("How convex, at half the brush's size, the surface must be to take paint"),
                    )
                    // Bristle marks off is no streaks at all: asked for by the
                    // maintainer on 2026-11-27, "You should be able to turn off
                    // the sponge and drybrush speckles/bristles/etc entirely".
                    // On again is the streak it had (issue 269, item 8).
                    .push(
                        checkbox(dry.streak > 0.0)
                            .label("bristle marks")
                            .on_toggle(move |on| changed(TouchSetting::DryMarks(on)))
                            .text_size(theme::LABEL_SIZE),
                    );
                if dry.streak > 0.0 {
                    picker = picker
                        .push(
                            crate::ui::number(
                                &self.drafts,
                                "paints.streaks",
                                "Streaks",
                                dry.streak,
                                STREAK_RANGE,
                                move |v| changed(TouchSetting::DryStreak(v)),
                            )
                            .step(0.01)
                            .shown(format!("{:.2}", dry.streak)),
                        )
                        .push(
                            crate::ui::number(
                                &self.drafts,
                                "paints.bristle",
                                "Bristle",
                                dry.bristle_mm,
                                BRISTLE_RANGE,
                                move |v| changed(TouchSetting::DryBristle(v)),
                            )
                            .step(0.1)
                            .shown(format!("{:.1}", dry.bristle_mm))
                            .unit(" mm"),
                        );
                }
                picker = picker.push(
                    crate::ui::number(
                        &self.drafts,
                        "paints.runs_out",
                        "Runs out after",
                        load,
                        LOAD_RANGE,
                        move |v| changed(TouchSetting::DryLoad(v)),
                    )
                    .step(5.0)
                    .shown(if load > 0.0 { format!("{load:.0}") } else { "never".to_string() })
                    .unit(" mm"),
                );
            }
            PaintTouch::Sponge => {
                let sponge = self.touch.sponge;
                picker = picker
                    .push(
                        crate::ui::number(
                            &self.drafts,
                            "paints.covers",
                            "Covers",
                            sponge.density,
                            DENSITY_RANGE,
                            move |v| changed(TouchSetting::SpongeDensity(v)),
                        )
                        .step(0.01)
                        .percent(),
                    )
                    // A smooth sponge has no specks to size.
                    .extend((sponge.foam != hani_core::paint::catch::Foam::Smooth).then(|| {
                        crate::ui::number(
                            &self.drafts,
                            "paints.speck",
                            "Speck",
                            sponge.grain_mm,
                            GRAIN_RANGE,
                            move |v| changed(TouchSetting::SpongeGrain(v)),
                        )
                        .step(0.1)
                        .shown(format!("{:.1}", sponge.grain_mm))
                        .unit(" mm")
                        .into()
                    }))
                    .push(
                        crate::ui::number(
                            &self.drafts,
                            "paints.more_on_edges",
                            "More on edges",
                            sponge.edges,
                            EDGES_RANGE,
                            move |v| changed(TouchSetting::SpongeEdges(v)),
                        )
                        .step(0.01)
                        .shown(format!("{:.2}", sponge.edges)),
                    )
                    // The reworked sponge: stage 4 of `docs/PAINT-RACK.md`.
                    .push(
                        crate::ui::number(
                            &self.drafts,
                            "paints.reach",
                            "Into recesses",
                            sponge.reach,
                            0.0..=1.0,
                            move |v| changed(TouchSetting::SpongeReach(v)),
                        )
                        .step(0.01)
                        .percent()
                        .tip("How far the foam gives: at none, recesses its half-size ball cannot reach stay clean"),
                    )
                    .push(
                        crate::ui::number(
                            &self.drafts,
                            "paints.toward_light",
                            "Toward the light",
                            sponge.toward_light,
                            0.0..=1.0,
                            move |v| changed(TouchSetting::SpongeLight(v)),
                        )
                        .step(0.01)
                        .shown(format!("{:.2}", sponge.toward_light)),
                    )
                    .push(crate::ui::segmented_tips(
                        hani_core::paint::catch::Foam::ALL
                            .map(|foam| (foam, foam.label(), super::tips::foam(foam))),
                        sponge.foam,
                        move |foam| changed(TouchSetting::SpongeFoam(foam)),
                    ));
            }
            PaintTouch::Fill => {
                let touch = &self.touch;
                picker = picker
                    .push(
                        checkbox(touch.fill_stops_at_creases)
                            .label("stops at creases")
                            .on_toggle(move |on| changed(TouchSetting::FillStopsAtCreases(on)))
                            .text_size(theme::LABEL_SIZE),
                    )
                    .push(
                        checkbox(touch.fill_stops_at_edges)
                            .label("stops at edges")
                            .on_toggle(move |on| changed(TouchSetting::FillStopsAtEdges(on)))
                            .text_size(theme::LABEL_SIZE),
                    )
                    .push(
                        crate::ui::number(
                            &self.drafts,
                            "paints.a_line_is_sharper_than",
                            "A line is sharper than",
                            touch.fill_sharpness,
                            SHARPNESS_RANGE,
                            move |v| changed(TouchSetting::FillSharpness(v)),
                        )
                        .step(0.01)
                        .shown(format!("{:.2}", touch.fill_sharpness)),
                    );
                // How alike is alike. See `app/painting.rs`.
                picker = self.fill_likeness(picker);
            }
        }
        picker.into()
    }
}

/// Into a slider's range, with a number that is not a number sent to the
/// bottom of it rather than through: `f32::clamp` passes a NaN, and a NaN in
/// a paint is a NaN in a uniform.
fn clamped(value: f32, range: std::ops::RangeInclusive<f32>) -> f32 {
    if value.is_nan() { *range.start() } else { value.clamp(*range.start(), *range.end()) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::test_support::covered_voxels;
    use hani_core::BrushKind;
    use hani_core::paint::layers::CLAY;
    use hani_core::testing::Scratch;

    fn update(app: &mut Hani, message: Message) {
        drop(app.update(message));
        // As if a frame followed: a move waits for one. See `pointer_in`.
        app.handle_moves();
    }

    /// The paint brush in hand.
    fn app() -> Hani {
        set_up(Hani::with_tablet(crate::tablet::Tablet::inert()))
    }

    /// The same over a 10 mm ball, for a test that coats the whole body or
    /// asks what holds whatever its size
    /// ([`with_ball`](crate::app::test_support::with_ball)).
    fn app_on_a_small_ball() -> Hani {
        set_up(crate::app::test_support::with_ball(10.0))
    }

    fn set_up(mut app: Hani) -> Hani {
        update(&mut app, Message::BrushKindChanged(BrushKind::Paint));
        app
    }

    const SIZE: iced::Vector = iced::Vector { x: 800.0, y: 600.0 };

    /// A short drag across the middle of the model.
    fn stroke(app: &mut Hani) {
        use crate::message::{PointerButton, PointerEvent};
        let centre = iced::Vector::new(SIZE.x / 2.0, SIZE.y / 2.0);
        update(
            app,
            Message::Pointer(PointerEvent::Pressed {
                button: PointerButton::Left,
                position: centre,
                size: SIZE,
            }),
        );
        for step in 1..=4 {
            let position = iced::Vector::new(centre.x + 12.0 * step as f32, centre.y);
            update(app, Message::Pointer(PointerEvent::Moved { position, size: SIZE }));
        }
        update(app, Message::Pointer(PointerEvent::Released { button: PointerButton::Left }));
    }

    /// The flat view is a view: it reaches the shader and touches nothing
    /// else.
    #[test]
    fn the_flat_view_reaches_the_shader_and_changes_no_document() {
        let mut app = app();
        app.unsaved = false;
        assert!(!app.shared.paint_view().flat, "paint starts lit");
        update(&mut app, Message::FlatPaintToggled);
        assert!(app.shared.paint_view().flat, "the toggle did not reach the shared frame");
        assert!(app.shared.paint_view().shown);
        assert!(!app.unsaved, "a view toggle dirtied the document");
        update(&mut app, Message::FlatPaintToggled);
        assert!(!app.shared.paint_view().flat);
    }

    /// The bristle marks' box, ticked again, brings back the streak the
    /// drybrush had, and not the default: after a paint is taken up from
    /// the rack and the touch changed in between, across Paint, Sculpt and
    /// Paint again, and after the slider was dragged down to nothing. It
    /// brought back 0.5 whatever the streak had been (issue 269, item 8).
    #[test]
    fn bristle_marks_ticked_again_bring_back_the_streak() {
        use crate::message::{RackMessage, Workspace};
        let mut app = app();
        let set = |app: &mut Hani, setting| update(app, Message::PaintTouchChanged(setting));
        update(&mut app, Message::WorkspaceChosen(Workspace::Paint));
        update(&mut app, Message::PaintTouchChosen(PaintTouch::Drybrush));
        set(&mut app, TouchSetting::DryStreak(0.8));
        assert_ne!(0.8, Drybrush::default().streak, "the default would pass for the streak");

        set(&mut app, TouchSetting::DryMarks(false));
        assert_eq!(app.touch.dry.streak, 0.0, "the box off left bristle marks");
        set(&mut app, TouchSetting::DryMarks(true));
        assert_eq!(app.touch.dry.streak, 0.8, "the box on again lost the streak");

        // Off, then another paint taken up and another touch, then on.
        set(&mut app, TouchSetting::DryMarks(false));
        update(&mut app, Message::Rack(RackMessage::Picked(1)));
        update(&mut app, Message::PaintTouchChosen(PaintTouch::Sponge));
        update(&mut app, Message::PaintTouchChosen(PaintTouch::Drybrush));
        set(&mut app, TouchSetting::DryMarks(true));
        assert_eq!(app.touch.dry.streak, 0.8, "a paint or a touch in between lost the streak");

        // The touch is the application's and not a bench's: it is not put
        // away with the paint brush when Sculpt is opened, and is as it was
        // when Paint is opened again, the box on or off.
        for on in [true, false] {
            set(&mut app, TouchSetting::DryMarks(on));
            update(&mut app, Message::WorkspaceChosen(Workspace::Sculpt));
            update(&mut app, Message::WorkspaceChosen(Workspace::Paint));
            assert_eq!(app.touch.dry.streak, if on { 0.8 } else { 0.0 }, "box {on}");
            set(&mut app, TouchSetting::DryMarks(true));
            assert_eq!(app.touch.dry.streak, 0.8, "Sculpt and back lost the streak");
        }

        // A drag of the slider sends every value it passes, and none is
        // kept for the box: dragged up and then down to nothing, the box
        // ticked brings back the streak it was last unticked at, and not
        // the sliver the drag passed last (found in review of pull request
        // 337, where it gave 0.03).
        for value in [0.9, 0.62, 0.41, 0.17, 0.03, 0.0] {
            set(&mut app, TouchSetting::DryStreak(value));
        }
        set(&mut app, TouchSetting::DryMarks(true));
        assert_eq!(app.touch.dry.streak, 0.8, "a drag to nothing set what the box brings back");

        // Never unticked, the box brings back the drybrush's default.
        let mut fresh = self::app();
        update(&mut fresh, Message::WorkspaceChosen(Workspace::Paint));
        update(&mut fresh, Message::PaintTouchChosen(PaintTouch::Drybrush));
        for value in [0.8, 0.62, 0.41, 0.17, 0.03, 0.0] {
            set(&mut fresh, TouchSetting::DryStreak(value));
        }
        set(&mut fresh, TouchSetting::DryMarks(true));
        assert_eq!(fresh.touch.dry.streak, Drybrush::default().streak, "never unticked");

        // Ticked while it is on, it leaves the streak alone; unticked, it
        // keeps the streak as clamped.
        set(&mut app, TouchSetting::DryStreak(0.3));
        set(&mut app, TouchSetting::DryMarks(true));
        assert_eq!(app.touch.dry.streak, 0.3, "the box on, ticked, moved the streak");
        set(&mut app, TouchSetting::DryStreak(7.0));
        set(&mut app, TouchSetting::DryMarks(false));
        set(&mut app, TouchSetting::DryMarks(true));
        assert_eq!(app.touch.dry.streak, *STREAK_RANGE.end());
        drop(app.touch_picker(true));
    }

    /// Each setting goes to its own field, clamped to its slider.
    #[test]
    fn touch_settings_land_where_they_say_and_are_clamped() {
        let mut app = app();
        let set = |app: &mut Hani, setting| update(app, Message::PaintTouchChanged(setting));
        set(&mut app, TouchSetting::DryCatch(0.31));
        set(&mut app, TouchSetting::DryStreak(0.32));
        set(&mut app, TouchSetting::DryBristle(0.33));
        set(&mut app, TouchSetting::DryLoad(34.0));
        set(&mut app, TouchSetting::SpongeDensity(0.35));
        set(&mut app, TouchSetting::SpongeGrain(0.36));
        set(&mut app, TouchSetting::SpongeEdges(0.37));
        let touch = &app.touch;
        assert_eq!((touch.dry.catch, touch.dry.streak, touch.dry.bristle_mm), (0.31, 0.32, 0.33));
        assert_eq!(touch.load_mm.0, 34.0);
        assert_eq!(
            (touch.sponge.density, touch.sponge.grain_mm, touch.sponge.edges),
            (0.35, 0.36, 0.37)
        );

        set(&mut app, TouchSetting::DryCatch(9.0));
        set(&mut app, TouchSetting::DryBristle(0.0));
        set(&mut app, TouchSetting::DryLoad(-5.0));
        set(&mut app, TouchSetting::SpongeDensity(f32::NAN));
        set(&mut app, TouchSetting::SpongeGrain(0.0));
        let touch = &app.touch;
        assert_eq!(touch.dry.catch, *CATCH_RANGE.end());
        assert_eq!(touch.dry.bristle_mm, *BRISTLE_RANGE.start(), "a bristle of no width");
        assert_eq!(touch.load_mm.0, 0.0);
        assert_eq!(touch.sponge.density, *DENSITY_RANGE.start(), "a NaN reached the sponge");
        assert_eq!(touch.sponge.grain_mm, *GRAIN_RANGE.start(), "a speck of no size");

        // The panel builds for each kind, with and without its sliders.
        for kind in PaintTouch::ALL {
            update(&mut app, Message::PaintTouchChosen(kind));
            assert_eq!(app.touch.kind, kind);
            drop(app.touch_picker(true));
            drop(app.touch_picker(false));
        }
    }

    /// Within a few levels a channel: the middle of a soft-edged stroke.
    fn near(one: [u8; 3], other: [u8; 3]) -> bool {
        one.iter().zip(&other).all(|(a, b)| a.abs_diff(*b) <= 6)
    }

    /// The colours of a PLY written by the application, read off its header
    /// and its vertex records: 27 bytes each, the last three the colour.
    fn ply_colours(bytes: &[u8]) -> Vec<[u8; 3]> {
        let end = b"end_header\n";
        let body =
            bytes.windows(end.len()).position(|w| w == end).expect("no end_header") + end.len();
        let header = std::str::from_utf8(&bytes[..body]).expect("the header is text");
        let vertices: usize = header
            .lines()
            .find_map(|line| line.strip_prefix("element vertex "))
            .expect("no vertex element")
            .parse()
            .expect("a count");
        (0..vertices)
            .map(|index| {
                let at = body + index * 27 + 24;
                [bytes[at], bytes[at + 1], bytes[at + 2]]
            })
            .collect()
    }

    /// A painted body exported as PLY: the stroke is in the file in the
    /// paint's own colour, and the rest is clay.
    #[test]
    fn a_painted_body_exports_as_a_ply_in_its_paints_colours() {
        let directory = Scratch::new("ply");
        let path = directory.join("painted.ply");
        let mut app = app();
        let colour = [20, 140, 200];
        update(&mut app, Message::Painting(crate::message::PaintingMessage::Colour(colour)));
        // A broad full middle, so that much of the stroke is the colour
        // itself and not its soft edge.
        update(&mut app, Message::FalloffChanged(hani_core::FalloffCurve::Wide));
        stroke(&mut app);

        app.export(crate::message::ExportFormat::Ply, &path);
        assert!(app.status.starts_with("exported"), "{}", app.status);
        let colours = ply_colours(&std::fs::read(&path).expect("the file should be there"));
        // Near the paint's colour, not exactly it: a stroke has a soft edge.
        let painted = colours.iter().filter(|c| near(**c, colour)).count();
        let clay = colours.iter().filter(|c| **c == CLAY).count();
        assert!(painted > 100, "only {painted} vertices of the PLY are the paint's colour");
        assert!(clay > painted, "the unpainted ball is not clay: {clay} of {}", colours.len());
    }

    /// A painted body exported with a texture: three files that name each
    /// other, and a picture with the paint in it.
    #[test]
    fn a_painted_body_exports_as_an_obj_a_material_file_and_a_picture() {
        let directory = Scratch::new("textured");
        let path = directory.join("figure.obj");
        let mut app = app();
        let colour = [20, 140, 200];
        update(&mut app, Message::Painting(crate::message::PaintingMessage::Colour(colour)));
        // A broad full middle, so that much of the stroke is the colour
        // itself and not its soft edge.
        update(&mut app, Message::FalloffChanged(hani_core::FalloffCurve::Wide));
        stroke(&mut app);

        // The size is one of those on offer, or it is not taken.
        update(&mut app, Message::TextureSizeChanged(1024));
        assert_eq!(app.texture_size, 1024);
        update(&mut app, Message::TextureSizeChanged(3000));
        assert_eq!(app.texture_size, 1024, "a size not on offer was taken");
        drop(app.textured_exports());

        app.export(crate::message::ExportFormat::Textured, &path);
        assert!(app.status.starts_with("exported"), "{}", app.status);

        let obj = std::fs::read_to_string(&path).expect("the OBJ should be there");
        assert!(obj.contains("mtllib figure.mtl"), "the OBJ does not name its material file");
        let places = obj.lines().filter(|line| line.starts_with("vt ")).count();
        let faces = obj.lines().filter(|line| line.starts_with("f ")).count();
        assert!(places > 1000 && faces > 1000, "{places} places and {faces} faces");
        assert!(obj.lines().filter(|line| line.starts_with("f ")).all(|line| line.contains('/')));

        let materials =
            std::fs::read_to_string(directory.join("figure.mtl")).expect("the material file");
        assert!(materials.contains("map_Kd figure_1.png"), "{materials}");

        let picture =
            image::open(directory.join("figure_1.png")).expect("the picture").into_rgba8();
        assert_eq!((picture.width(), picture.height()), (1024, 1024));
        let count = |wanted: [u8; 3]| {
            picture
                .pixels()
                .filter(|pixel| near([pixel.0[0], pixel.0[1], pixel.0[2]], wanted))
                .count()
        };
        let (painted, clay) = (count(colour), count(CLAY));
        assert!(painted > 200, "only {painted} texels are the paint's colour");
        assert!(clay > painted, "the unpainted ball is not clay: {clay} texels");
        assert!(picture.pixels().all(|pixel| pixel.0[3] == 255), "the picture is not opaque");
    }

    /// The unpainted material's colour is what a film over bare surface is
    /// seen over, on a body made since too, and what an export gives the
    /// surface nobody painted (issue 268).
    #[test]
    fn a_film_and_an_export_take_the_unpainted_materials_colour() {
        use crate::app::lighting::{LightingMessage, Tint, Unpainted};
        let directory = Scratch::new("bare-colour");
        let path = directory.join("figure.ply");
        let mut app = app_on_a_small_ball();
        let bare = [40, 90, 200];
        app.doc
            .active_volume_mut()
            .add_layer("Glaze", hani_core::paint::layers::Blend::Glaze)
            .unwrap();
        update(
            &mut app,
            Message::Painting(crate::message::PaintingMessage::Colour([240, 220, 60])),
        );
        stroke(&mut app);
        let seen = |app: &Hani| {
            let volume = app.doc.active_volume();
            hani_core::testing::painted_cells(volume, volume.display_paint())
        };
        let over_clay = seen(&app);
        update(&mut app, Message::Lighting(LightingMessage::Material(Unpainted::Resin)));
        update(&mut app, Message::Lighting(LightingMessage::Colour(Tint::Resin, [200, 60, 60])));
        // Not at each step of a drag of the colour, which stuttered, but once
        // it is still.
        update(&mut app, Message::Frame);
        assert_eq!(seen(&app), over_clay, "the film was put together during the drag");
        app.keep_lighting();
        update(&mut app, Message::Frame);
        assert_ne!(seen(&app), over_clay, "the glaze is still over clay");
        assert_eq!(app.doc.active_volume().dirty_count(), 0, "the glaze is not drawn again");
        // An export the moment the colour changed is over the new one.
        update(&mut app, Message::Lighting(LightingMessage::Colour(Tint::Resin, bare)));
        app.export(crate::message::ExportFormat::Ply, &path);
        assert!(app.status.starts_with("exported"), "{}", app.status);
        let colours = ply_colours(&std::fs::read(&path).expect("the file"));
        assert!(colours.contains(&bare), "the export's bare surface is another colour");
        assert!(!colours.contains(&CLAY), "the export is still clay");
        assert!(app.lighting_kept_at().is_some(), "the export kept the lighting, unsaid");
        app.keep_lighting();
        update(&mut app, Message::Frame);
        app.export(crate::message::ExportFormat::Ply, &path);
        let still = ply_colours(&std::fs::read(&path).expect("the file"));
        assert!(colours == still, "the export's glaze was over the colour of before");

        update(&mut app, Message::PrimitiveAdded(hani_core::PrimitiveKind::Cube));
        app.keep_lighting();
        update(&mut app, Message::Frame);
        assert!(app.doc.bodies_mut().all(|(_, volume)| volume.bare() == bare));
    }

    /// A body with a gloss varnish on it exports as a GLB whose material
    /// names a roughness and metal picture, smooth where the varnish is.
    /// Stage 6 of `docs/PAINT-RACK.md`.
    #[test]
    fn a_varnished_body_exports_its_roughness_in_the_glb() {
        let directory = Scratch::new("glb-varnish");
        let path = directory.join("figure.glb");
        let mut app = app_on_a_small_ball();
        update(&mut app, Message::TextureSizeChanged(512));
        update(
            &mut app,
            Message::Coats(crate::message::CoatsMessage::Varnish(hani_core::paint::Finish::Gloss)),
        );
        update(&mut app, Message::Coats(crate::message::CoatsMessage::VarnishCoat));
        app.export(crate::message::ExportFormat::Glb, &path);
        assert!(app.status.starts_with("exported"), "{}", app.status);

        let bytes = std::fs::read(&path).expect("the GLB should be there");
        let word =
            |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().expect("four")) as usize;
        let json_length = word(12);
        let json: serde_json::Value =
            serde_json::from_slice(&bytes[20..20 + json_length]).expect("the JSON chunk is JSON");
        let bin = &bytes[20 + json_length + 8..];
        let index = |value: &serde_json::Value| value.as_u64().expect("an index") as usize;
        let primitive = &json["meshes"][0]["primitives"][0];
        let material = &json["materials"][index(&primitive["material"])];
        let texture = &material["pbrMetallicRoughness"]["metallicRoughnessTexture"]["index"];
        let image = &json["images"][index(&json["textures"][index(texture)]["source"])];
        let view = &json["bufferViews"][index(&image["bufferView"])];
        let (offset, length) = (index(&view["byteOffset"]), index(&view["byteLength"]));
        let picture = image::load_from_memory(&bin[offset..offset + length])
            .expect("the picture inside is a picture")
            .into_rgba8();
        let (rough, _) = hani_core::paint::Finish::Gloss.roughness_and_metal();
        let gloss = (rough * 255.0).round() as u8;
        let smooth =
            picture.pixels().filter(|pixel| pixel.0[1] == gloss && pixel.0[2] == 0).count();
        assert!(smooth > 1000, "only {smooth} texels have the gloss's roughness");
    }

    /// A 3MF prints colour paint in the loaded filament nearest its colour:
    /// a stroke in filament 2's colour prints in filament 2 and in no other.
    #[test]
    fn a_3mf_prints_colour_paint_in_the_nearest_filament() {
        let directory = Scratch::new("paint-3mf");
        let path = directory.join("painted.3mf");
        let mut app = app();
        let second = app.palette.slots[1].colour.swatch().into_rgba8();
        let colour = [second[0], second[1], second[2]];
        update(&mut app, Message::Painting(crate::message::PaintingMessage::Colour(colour)));
        // A broad full middle, so that much of the stroke is the colour
        // itself and not its soft edge.
        update(&mut app, Message::FalloffChanged(hani_core::FalloffCurve::Wide));
        stroke(&mut app);
        assert!(covered_voxels(&app) > 0);
        app.export(crate::message::ExportFormat::ThreeMf, &path);
        assert!(app.status.starts_with("exported"), "{}", app.status);
        let written =
            String::from_utf8_lossy(&std::fs::read(&path).expect("the file should be there"))
                .into_owned();
        assert!(triangles_in(&written, 2) > 100, "the stroke did not print in filament 2");
        for other in [3, 4] {
            assert_eq!(triangles_in(&written, other), 0, "filament {other} prints something");
        }
    }

    /// A painted body exports as one GLB: one file, that a JSON parser
    /// which is not this application's own reads, with the mesh in metres
    /// and the picture inside it.
    #[test]
    fn a_painted_body_exports_as_a_glb_with_its_picture_inside() {
        let directory = Scratch::new("glb");
        let path = directory.join("figure.glb");
        let mut app = app();
        let colour = [20, 140, 200];
        update(&mut app, Message::Painting(crate::message::PaintingMessage::Colour(colour)));
        // A broad full middle, so that much of the stroke is the colour
        // itself and not its soft edge.
        update(&mut app, Message::FalloffChanged(hani_core::FalloffCurve::Wide));
        stroke(&mut app);
        update(&mut app, Message::TextureSizeChanged(1024));

        app.export(crate::message::ExportFormat::Glb, &path);
        assert!(app.status.starts_with("exported"), "{}", app.status);
        let files: Vec<_> = std::fs::read_dir(&directory)
            .expect("the directory")
            .map(|entry| entry.expect("an entry").file_name())
            .collect();
        assert_eq!(files.len(), 1, "a GLB is one file, and there are {files:?}");

        let bytes = std::fs::read(&path).expect("the GLB should be there");
        let word =
            |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().expect("four")) as usize;
        assert_eq!(&bytes[..4], b"glTF");
        assert_eq!(word(8), bytes.len(), "the header counts the whole file");
        let json_length = word(12);
        let json: serde_json::Value =
            serde_json::from_slice(&bytes[20..20 + json_length]).expect("the JSON chunk is JSON");
        let bin = &bytes[20 + json_length + 8..];
        assert_eq!(json["buffers"][0]["byteLength"].as_u64(), Some(bin.len() as u64));
        let index = |value: &serde_json::Value| value.as_u64().expect("an index") as usize;

        // The picture, found the way a viewer finds it: the mesh's
        // material, its texture, that texture's image, that image's bytes.
        let primitive = &json["meshes"][0]["primitives"][0];
        let material = &json["materials"][index(&primitive["material"])];
        let texture = &material["pbrMetallicRoughness"]["baseColorTexture"]["index"];
        let image = &json["images"][index(&json["textures"][index(texture)]["source"])];
        assert_eq!(image["mimeType"], "image/png");
        let view = &json["bufferViews"][index(&image["bufferView"])];
        let (offset, length) = (index(&view["byteOffset"]), index(&view["byteLength"]));
        let picture = image::load_from_memory(&bin[offset..offset + length])
            .expect("the picture inside is a picture")
            .into_rgba8();
        assert_eq!((picture.width(), picture.height()), (1024, 1024));
        let count = |wanted: [u8; 3]| {
            picture
                .pixels()
                .filter(|pixel| near([pixel.0[0], pixel.0[1], pixel.0[2]], wanted))
                .count()
        };
        let (painted, clay) = (count(colour), count(CLAY));
        assert!(painted > 200, "only {painted} texels are the paint's colour");
        assert!(clay > painted, "the unpainted ball is not clay: {clay} texels");

        // Its occlusion, in the red of its roughness and metal picture: a
        // ball is open to the sky everywhere, so the red is nearly full.
        let packed = &material["occlusionTexture"]["index"];
        assert_eq!(
            packed, &material["pbrMetallicRoughness"]["metallicRoughnessTexture"]["index"],
            "the occlusion is not the packed picture"
        );
        let image = &json["images"][index(&json["textures"][index(packed)]["source"])];
        let view = &json["bufferViews"][index(&image["bufferView"])];
        let (offset, length) = (index(&view["byteOffset"]), index(&view["byteLength"]));
        let occlusion = image::load_from_memory(&bin[offset..offset + length])
            .expect("the packed picture is a picture")
            .into_rgba8();
        // Its normal picture: on a ball exported at full detail the mesh is
        // the surface, so the baked texels are near the flat blue.
        let normal = &material["normalTexture"]["index"];
        let image = &json["images"][index(&json["textures"][index(normal)]["source"])];
        let view = &json["bufferViews"][index(&image["bufferView"])];
        let (offset, length) = (index(&view["byteOffset"]), index(&view["byteLength"]));
        let normals = image::load_from_memory(&bin[offset..offset + length])
            .expect("the normal picture is a picture")
            .into_rgba8();
        let flat = normals.pixels().filter(|pixel| pixel.0[2] >= 240).count();
        assert!(flat > 100_000, "only {flat} texels face along the mesh's normal");

        // Of the texels baked, which are the matte's roughness in green;
        // the rest of the picture is the unwrap's grey background.
        let matte = (hani_core::paint::Finish::Matte.roughness_and_metal().0 * 255.0).round();
        let baked: Vec<u8> = occlusion
            .pixels()
            .filter(|pixel| f32::from(pixel.0[1]) == matte)
            .map(|pixel| pixel.0[0])
            .collect();
        let open = baked.iter().filter(|red| **red >= 240).count();
        assert!(baked.len() > 100_000, "only {} texels were baked", baked.len());
        assert!(open * 10 > baked.len() * 9, "a ball reads shut in: {open} of {}", baked.len());

        // Metres. The body is as wide in the file, times a thousand, as
        // it is in the document, in millimetres.
        let positions = &json["accessors"][index(&primitive["attributes"]["POSITION"])];
        let across = |axis: usize| {
            positions["max"][axis].as_f64().expect("a number")
                - positions["min"][axis].as_f64().expect("a number")
        };
        let mut visible = Vec::new();
        app.doc.saved_visibility(&mut visible);
        let bodies = app.doc.export_bodies(&visible);
        let mesh = &bodies[0].1;
        let low = mesh.positions.iter().copied().fold(glam::Vec3::splat(f32::MAX), glam::Vec3::min);
        let high =
            mesh.positions.iter().copied().fold(glam::Vec3::splat(f32::MIN), glam::Vec3::max);
        for axis in 0..3 {
            let (file, document) = (across(axis) * 1000.0, f64::from((high - low)[axis]));
            assert!(document > 10.0, "the fixture is {document} mm across: too small to tell");
            assert!(
                (file - document).abs() < 0.5,
                "axis {axis}: {file} mm in the file and {document} mm in the document"
            );
        }
    }

    /// The 3MF's `paint_color` code for each filament slot, from the table in
    /// `hani_core::export::threemf`, for the slots these tests use.
    fn code(filament: u8) -> &'static str {
        ["4", "8", "0C", "1C", "2C", "3C"][usize::from(filament) - 1]
    }

    fn triangles_in(written: &str, filament: u8) -> usize {
        written.matches(&format!("paint_color=\"{}\"", code(filament))).count()
    }
}
