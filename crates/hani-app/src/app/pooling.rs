// SPDX-License-Identifier: AGPL-3.0-only

//! How strongly washes and contrasts pool: one number for the paint
//! engine, set on every body. See `hani_core::paint::occlusion`.
//!
//! Asked for by the maintainer on 2026-11-25: "Contrast / speed paints /
//! washes tend to pull in and around details ... I think maybe we just need
//! a AO intensity slider for the paint engine." It is *Pooling* in Paint's
//! FILM block, on the Layers tab, which sets it on every body at once,
//! with how far it reaches round a recess beside it; a body made later (a
//! split, a new body, a file opened) is given it on the next frame. It is
//! a setting, `paint.conf`, kept when the slider is let go. FILM is the one
//! place the three numbers here are drawn (issue 270, piece 4). Before
//! that they were in LAYERS, the pooling in the Wash and Contrast touches'
//! settings too, and all three in a PAINT block of Preferences, which
//! piece 4 took out: Preferences has no PAINT since.
//!
//! *Pooling reach* is, since the rolling ball (`hani_core::paint::ball`),
//! the radius of the ball films pool under, in millimetres. It was a scale
//! on the rays' steps, a quarter to four with one the usual; the same
//! numbers are read as millimetres, so a `paint.conf` kept before reads as
//! a ball about the size of the reach it had, and the usual is unchanged.
//!
//! Beside them in the same file, since 2026-11-28, *Sparkle*: how big a
//! metallic paint's flakes are drawn, in millimetres, one size for every
//! metallic. Asked for by the maintainer: "Oh and maybe a slider to adjust
//! sparkle size in metallic paints. Just a global is fine for now." It is a
//! view setting, handed to the shader each frame
//! (`hani_gpu::Uniforms::sparkle`), and changes no paint. In FILM under
//! the pooling.

use iced::Element;

use super::Hani;
use crate::message::{Message, PaintingMessage};

/// The setting's file.
const FILE: &str = "paint.conf";

/// One number the settings hold, or `usual`: within `range`, and never
/// read by a test, which must not depend on the user's files.
fn kept_value(key: &str, usual: f32, range: std::ops::RangeInclusive<f32>) -> f32 {
    if cfg!(test) {
        return usual;
    }
    crate::paths::config_file(FILE)
        .and_then(|path| std::fs::read_to_string(path).ok())
        .map_or(usual, |text| read(&text, key, usual, range))
}

/// One number out of the file's text, or `usual` where the file has none
/// (a file kept before the number was), within `range`.
fn read(text: &str, key: &str, usual: f32, range: std::ops::RangeInclusive<f32>) -> f32 {
    crate::paths::entries(text)
        .find(|(each, _)| *each == key)
        .and_then(|(_, value)| value.parse::<f32>().ok())
        .filter(|value| value.is_finite())
        .map_or(usual, |value| value.clamp(*range.start(), *range.end()))
}

/// The file's text, for the three numbers it keeps.
fn written(pooling: f32, reach: f32, sparkle: f32) -> String {
    format!("pooling = {pooling}\nreach = {reach}\nsparkle = {sparkle}\n")
}

/// The pooling the settings hold, or the usual.
pub(super) fn kept() -> f32 {
    use hani_core::paint::occlusion::{POOLING, POOLING_RANGE};
    kept_value("pooling", POOLING, POOLING_RANGE)
}

/// How far the pooling reaches, as the settings hold it, or the usual.
pub(super) fn kept_reach() -> f32 {
    use hani_core::paint::occlusion::{POOLING_REACH, POOLING_REACH_RANGE};
    kept_value("reach", POOLING_REACH, POOLING_REACH_RANGE)
}

/// How big a metallic paint's flakes are drawn, as the settings hold it,
/// or the usual.
pub(super) fn kept_sparkle() -> f32 {
    use hani_gpu::lights::{FLAKE_SIZE, FLAKE_SIZE_RANGE};
    kept_value("sparkle", FLAKE_SIZE, FLAKE_SIZE_RANGE)
}

fn keep(pooling: f32, reach: f32, sparkle: f32) -> Result<(), String> {
    if cfg!(test) {
        return Ok(());
    }
    let path = crate::paths::config_file(FILE).ok_or("no settings directory")?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|why| why.to_string())?;
    }
    std::fs::write(path, written(pooling, reach, sparkle)).map_err(|why| why.to_string())
}

impl Hani {
    /// A new pooling from the slider: on every body now, and the bricks
    /// that pool put together again.
    pub(super) fn pool(&mut self, pooling: f32) {
        use hani_core::paint::occlusion::POOLING_RANGE;
        self.painting.pooling = pooling.clamp(*POOLING_RANGE.start(), *POOLING_RANGE.end());
        self.keep_pooling();
        self.remesh_dirty();
    }

    /// A new reach from the slider, on every body as the pooling is.
    pub(super) fn pool_reach(&mut self, reach: f32) {
        use hani_core::paint::occlusion::{POOLING_REACH, POOLING_REACH_RANGE};
        let reach = if reach.is_nan() { POOLING_REACH } else { reach };
        self.painting.pooling_reach =
            reach.clamp(*POOLING_REACH_RANGE.start(), *POOLING_REACH_RANGE.end());
        self.keep_pooling();
        self.remesh_dirty();
    }

    /// A new flake size from *Sparkle*: drawn from the next frame, on
    /// every metallic.
    pub(super) fn sparkle(&mut self, size: f32) {
        use hani_gpu::lights::{FLAKE_SIZE, FLAKE_SIZE_RANGE};
        let size = if size.is_nan() { FLAKE_SIZE } else { size };
        self.painting.sparkle = size.clamp(*FLAKE_SIZE_RANGE.start(), *FLAKE_SIZE_RANGE.end());
    }

    /// The slider let go: keep the setting.
    pub(super) fn pooling_kept(&mut self) {
        let painting = &self.painting;
        if let Err(why) = keep(painting.pooling, painting.pooling_reach, painting.sparkle) {
            self.status = format!("the pooling was not kept: {why}");
        }
    }

    /// Give every body the pooling in hand, where one has another: run on
    /// every frame, so that a body made since is given it. A comparison a
    /// body when nothing changed.
    pub(super) fn keep_pooling(&mut self) {
        let (pooling, reach) = (self.painting.pooling, self.painting.pooling_reach);
        for (_, volume) in self.doc.bodies_mut() {
            if volume.pooling() != pooling {
                volume.set_pooling(pooling);
            }
            if volume.pooling_reach() != reach {
                volume.set_pooling_reach(reach);
            }
        }
    }

    /// FILM, on Paint's Layers tab after LAYERS (issue 270, piece 4):
    /// Pooling, Pooling reach and Sparkle, and the one place they are
    /// drawn. Before piece 4 they were in LAYERS, the first two in the Wash
    /// and Contrast touches' settings as well, and all three in a PAINT
    /// block of Preferences, which Preferences no longer has.
    pub(super) fn film_block(&self) -> super::folds::Panel<'_> {
        self.section(crate::message::PanelSection::Film, || {
            iced::widget::column![self.pooling_numbers(), self.sparkle_number()]
                .spacing(crate::theme::S2)
                .into()
        })
    }

    /// How strongly and how far washes and contrasts pool: two numbers of
    /// FILM, one setting on every body.
    fn pooling_numbers(&self) -> Element<'_, Message> {
        use hani_core::paint::occlusion::{POOLING_RANGE, POOLING_REACH_RANGE};
        iced::widget::column![
            crate::ui::number(
                &self.drafts,
                "paint.pooling",
                "Pooling",
                self.painting.pooling,
                POOLING_RANGE,
                |pooling| Message::Painting(PaintingMessage::Pooling(pooling)),
            )
            .on_release(Message::Painting(PaintingMessage::PoolingKept))
            .shown(format!("{:.2}", self.painting.pooling))
            .tip("How fast glazes, washes and contrasts darken with depth, and pale on edges"),
            crate::ui::number(
                &self.drafts,
                "paint.pooling_reach",
                "Pooling reach",
                self.painting.pooling_reach,
                POOLING_REACH_RANGE,
                |reach| Message::Painting(PaintingMessage::PoolingReach(reach)),
            )
            .step(0.05)
            .on_release(Message::Painting(PaintingMessage::PoolingKept))
            .shown(format!("{:.2} mm", self.painting.pooling_reach))
            .tip("The radius of the ball films pool under: folds narrower than twice it fill"),
        ]
        .spacing(crate::theme::S2)
        .into()
    }

    /// How big a metallic paint's flakes are drawn: *Sparkle*, in FILM
    /// under the pooling.
    fn sparkle_number(&self) -> Element<'_, Message> {
        crate::ui::number(
            &self.drafts,
            "paint.sparkle",
            "Sparkle",
            self.painting.sparkle,
            hani_gpu::lights::FLAKE_SIZE_RANGE,
            |size| Message::Painting(PaintingMessage::Sparkle(size)),
        )
        .step(0.01)
        .on_release(Message::Painting(PaintingMessage::PoolingKept))
        .shown(format!("{:.2} mm", self.painting.sparkle))
        .tip("How big a metallic paint's flakes are")
        .into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::message::LayersMessage;
    use hani_core::paint::layers::Blend;

    fn update(app: &mut Hani, message: Message) {
        drop(app.update(message));
    }

    /// The slider sets every body, and a body made after it is given it on
    /// the next frame; the LAYERS block draws with it.
    #[test]
    fn the_pooling_is_on_every_body() {
        let mut app = Hani::with_tablet(crate::tablet::Tablet::inert());
        update(&mut app, Message::BrushKindChanged(hani_core::BrushKind::Paint));
        update(&mut app, Message::Layers(LayersMessage::Added));
        update(&mut app, Message::Layers(LayersMessage::Blended(1, Blend::Wash)));
        update(&mut app, Message::Painting(PaintingMessage::Pooling(2.5)));
        update(&mut app, Message::Painting(PaintingMessage::PoolingKept));
        assert!(app.doc.bodies().all(|(_, volume)| volume.pooling() == 2.5));
        let mut other = hani_core::Volume::new(app.doc.voxel_size());
        other.seed_sphere(glam::Vec3::new(40.0, 0.0, 0.0), 5.0);
        app.doc.add_body("Other", other);
        update(&mut app, Message::Frame);
        assert!(app.doc.bodies().all(|(_, volume)| volume.pooling() == 2.5));
        update(&mut app, Message::Painting(PaintingMessage::Pooling(99.0)));
        assert_eq!(app.painting.pooling, 3.0);
        update(&mut app, Message::Painting(PaintingMessage::PoolingReach(2.0)));
        assert!(app.doc.bodies().all(|(_, volume)| volume.pooling_reach() == 2.0));
        update(&mut app, Message::Painting(PaintingMessage::PoolingReach(50.0)));
        assert_eq!(app.painting.pooling_reach, 4.0);
        drop(app.pooling_numbers());
    }

    /// *Sparkle* sets the flake size the viewport is handed, within its
    /// range, and is drawn.
    #[test]
    fn sparkle_is_the_flake_size_drawn() {
        use hani_gpu::lights::{FLAKE_SIZE, FLAKE_SIZE_RANGE};
        let mut app = Hani::with_tablet(crate::tablet::Tablet::inert());
        assert_eq!(app.painting.sparkle, FLAKE_SIZE, "a test reads no settings file");
        update(&mut app, Message::Painting(PaintingMessage::Sparkle(0.5)));
        update(&mut app, Message::Painting(PaintingMessage::PoolingKept));
        update(&mut app, Message::Frame);
        assert_eq!(app.painting.sparkle, 0.5);
        assert_eq!(app.shared.paint_view().sparkle, 0.5, "the viewport was not handed it");
        update(&mut app, Message::Painting(PaintingMessage::Sparkle(9.0)));
        assert_eq!(app.painting.sparkle, *FLAKE_SIZE_RANGE.end());
        update(&mut app, Message::Painting(PaintingMessage::Sparkle(0.0)));
        assert_eq!(app.painting.sparkle, *FLAKE_SIZE_RANGE.start());
        update(&mut app, Message::Painting(PaintingMessage::Sparkle(f32::NAN)));
        assert_eq!(app.painting.sparkle, FLAKE_SIZE);
        drop(app.sparkle_number());
    }

    /// The file keeps all three numbers and reads them back as they were;
    /// one kept before *Sparkle* was reads the usual size; a number out of
    /// range is brought into it.
    #[test]
    fn the_file_round_trips() {
        use hani_core::paint::occlusion::{POOLING, POOLING_RANGE, POOLING_REACH_RANGE};
        use hani_gpu::lights::{FLAKE_SIZE, FLAKE_SIZE_RANGE};
        let text = written(2.5, 1.75, 0.35);
        assert_eq!(read(&text, "pooling", POOLING, POOLING_RANGE), 2.5);
        assert_eq!(read(&text, "reach", 1.0, POOLING_REACH_RANGE), 1.75);
        assert_eq!(read(&text, "sparkle", FLAKE_SIZE, FLAKE_SIZE_RANGE), 0.35);
        let older = "pooling = 2.5\nreach = 1.75\n";
        assert_eq!(read(older, "sparkle", FLAKE_SIZE, FLAKE_SIZE_RANGE), FLAKE_SIZE);
        assert_eq!(read(older, "pooling", POOLING, POOLING_RANGE), 2.5);
        let wild = written(2.5, 1.75, 40.0);
        assert_eq!(read(&wild, "sparkle", FLAKE_SIZE, FLAKE_SIZE_RANGE), *FLAKE_SIZE_RANGE.end());
        assert_eq!(read("sparkle = nan\n", "sparkle", FLAKE_SIZE, FLAKE_SIZE_RANGE), FLAKE_SIZE);
    }
}
