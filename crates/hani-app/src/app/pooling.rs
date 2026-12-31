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
//! a setting, `paint.conf`, kept when the slider is let go or a number is
//! entered. FILM is the one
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

use super::Hani;
use super::status::Status;
use crate::message::{Message, PaintingMessage};

/// The setting's file.
const FILE: &str = "paint.conf";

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

/// What the settings in `places` hold: the pooling, how far it reaches and
/// how big a metallic's flakes are, each the usual where the file has none.
pub(super) fn kept(places: &crate::paths::Places) -> Kept {
    use hani_core::paint::occlusion::{POOLING, POOLING_RANGE, POOLING_REACH, POOLING_REACH_RANGE};
    use hani_gpu::lights::{FLAKE_SIZE, FLAKE_SIZE_RANGE};
    let text = places
        .config_file(FILE)
        .and_then(|path| std::fs::read_to_string(path).ok())
        .unwrap_or_default();
    Kept {
        pooling: read(&text, "pooling", POOLING, POOLING_RANGE),
        reach: read(&text, "reach", POOLING_REACH, POOLING_REACH_RANGE),
        sparkle: read(&text, "sparkle", FLAKE_SIZE, FLAKE_SIZE_RANGE),
    }
}

/// The three numbers of the file.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Kept {
    pub pooling: f32,
    pub reach: f32,
    pub sparkle: f32,
}

fn keep(places: &crate::paths::Places, kept: Kept) -> Result<(), String> {
    let text = written(kept.pooling, kept.reach, kept.sparkle);
    crate::files::keep(places.config_file(FILE).as_deref(), &text)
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

    /// The three numbers as the settings hold them, from `places`.
    pub(super) fn read_pooling(&mut self) {
        let kept = kept(&self.places);
        self.painting.pooling = kept.pooling;
        self.painting.pooling_reach = kept.reach;
        self.painting.sparkle = kept.sparkle;
    }

    /// The slider let go, or a number entered: keep the setting.
    pub(super) fn pooling_kept(&mut self) {
        let painting = &self.painting;
        let kept = Kept {
            pooling: painting.pooling,
            reach: painting.pooling_reach,
            sparkle: painting.sparkle,
        };
        if let Err(why) = keep(&self.places, kept) {
            self.status = Status::refused(crate::files::not_kept("the pooling", why));
        }
    }

    /// The colour of the surface nobody painted, as the material in hand
    /// shows it.
    pub(super) fn bare_colour(&self) -> [u8; 3] {
        self.lighting.setting.material().colour()
    }

    /// Give every body the pooling in hand, where one has another, and the
    /// colour of the bare surface with it unless that is still changing:
    /// run on every frame, so that a body made since is given them. A
    /// comparison a body when nothing changed. Whether a body took the
    /// colour, whose films are then to be drawn again.
    pub(super) fn keep_pooling(&mut self) -> bool {
        let (pooling, reach) = (self.painting.pooling, self.painting.pooling_reach);
        for (_, volume) in self.doc.bodies_mut() {
            if volume.pooling() != pooling {
                volume.set_pooling(pooling);
            }
            if volume.pooling_reach() != reach {
                volume.set_pooling_reach(reach);
            }
        }
        // Not at each step of a drag of the colour: a film over a whole
        // body takes over half a second to put together again.
        self.lighting_kept_at().is_none() && self.keep_bare_colour()
    }

    /// Give every body the colour a film over bare surface is seen over.
    /// Whether one had another.
    fn keep_bare_colour(&mut self) -> bool {
        let bare = self.bare_colour();
        let mut changed = false;
        for (_, volume) in self.doc.bodies_mut().filter(|(_, volume)| volume.bare() != bare) {
            volume.set_bare(bare);
            changed = true;
        }
        changed
    }

    /// Put the films together over the colour as it is now, still or not:
    /// before `message` is done, if a person did it and it is not a change
    /// of the lighting itself. A merge of layers or of bodies, a flatten and
    /// an export keep what the films look like, so none may find them over
    /// the colour of before. Not for what closes the window, which would
    /// wait for nothing.
    pub(super) fn settle_the_bare_colour_for(&mut self, message: &Message) {
        let kind = message.class();
        if self.lighting_kept_at().is_some()
            && kind.done_by_a_person()
            && kind != super::message_class::Class::LetsTheDocumentGo
            && !matches!(message, Message::Lighting(_))
        {
            self.settle_the_bare_colour();
        }
    }

    pub(super) fn settle_the_bare_colour(&mut self) {
        if self.keep_bare_colour() {
            self.remesh_dirty();
        }
    }

    /// FILM, on Paint's Layers tab after LAYERS (issue 270, piece 4):
    /// Pooling, Pooling reach and Sparkle, and the one place they are
    /// drawn. Before piece 4 they were in LAYERS, the first two in the Wash
    /// and Contrast touches' settings as well, and all three in a PAINT
    /// block of Preferences, which Preferences no longer has.
    pub(super) fn film_block(&self) -> super::folds::Panel<'_> {
        self.section(crate::message::PanelSection::Film, || {
            let [pooling, reach, sparkle] = self.film_numbers();
            iced::widget::column![pooling, reach, sparkle].spacing(crate::theme::S2).into()
        })
    }

    /// FILM's numbers: how strongly and how far washes and contrasts pool,
    /// one setting on every body, and how big a metallic paint's flakes are
    /// drawn. Each keeps the settings when it is let go or entered.
    pub(super) fn film_numbers(&self) -> [crate::ui::Number<'_>; 3] {
        use hani_core::paint::occlusion::{POOLING_RANGE, POOLING_REACH_RANGE};
        [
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
            .shown(format!("{:.2}", self.painting.pooling_reach))
            .unit(" mm")
            .tip("The radius of the ball films pool under: folds narrower than twice it fill"),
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
            .shown(format!("{:.2}", self.painting.sparkle))
            .unit(" mm")
            .tip("How big a metallic paint's flakes are"),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::message::LayersMessage;
    use hani_core::paint::layers::Blend;

    use crate::app::test_support::{app_of_its_own, app_over, update};

    /// The slider sets every body, and a body made after it is given it on
    /// the next frame; the LAYERS block draws with it.
    #[test]
    fn the_pooling_is_on_every_body() {
        // Folders of its own: `PoolingKept` writes the setting.
        let mut app = app_of_its_own();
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
        drop(app.film_block());
    }

    /// A body made from another pools as set from the message that makes it,
    /// and not from the frame after: drawn before that frame it was drawn with
    /// the usual pooling, and its films were put together twice (issue 703).
    #[test]
    fn a_deformed_body_pools_as_set_before_the_next_frame() {
        use crate::message::DeformMessage;
        let mut app = app_of_its_own();
        update(&mut app, Message::Painting(PaintingMessage::Pooling(2.5)));
        update(&mut app, Message::Painting(PaintingMessage::PoolingReach(2.0)));
        let before = app.doc.active_volume().brick_count();
        update(&mut app, Message::Deform(DeformMessage::Amount(0.5)));
        update(
            &mut app,
            Message::Deform(DeformMessage::Kind(hani_core::deform::DeformKind::Taper)),
        );
        update(&mut app, Message::Deform(DeformMessage::Amount(0.5)));
        update(&mut app, Message::Deform(DeformMessage::Applied));
        assert!(app.status.starts_with("tapered"), "{}", app.status);
        let volume = app.doc.active_volume();
        assert_ne!(volume.brick_count(), before, "the body is as it was");
        assert_eq!((volume.pooling(), volume.pooling_reach()), (2.5, 2.0));
    }

    /// *Sparkle* sets the flake size the viewport is handed, within its
    /// range, and is drawn.
    #[test]
    fn sparkle_is_the_flake_size_drawn() {
        use hani_gpu::lights::{FLAKE_SIZE, FLAKE_SIZE_RANGE};
        let mut app = app_of_its_own();
        assert_eq!(app.painting.sparkle, FLAKE_SIZE, "empty folders gave a size not the usual");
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
    }

    /// Each of FILM's numbers typed and entered is kept, as letting go of
    /// its slider keeps it, and an application started again over the same
    /// folders has it (issue 425: an entered number was applied and never
    /// written, so the next start had the value from before).
    #[test]
    fn a_number_entered_is_kept() {
        let mut app = app_of_its_own();
        let places = app.places.clone();
        for (which, typed) in [(0, "2.5"), (1, "1.75"), (2, "0.35")] {
            let typing = app.film_numbers()[which].typing(typed);
            update(&mut app, typing);
            let entered = app.film_numbers()[which].submitted();
            update(&mut app, entered);
        }
        let read = kept(&places);
        assert_eq!(read, Kept { pooling: 2.5, reach: 1.75, sparkle: 0.35 }, "not kept as entered");
        let again = app_over(places);
        let painting = &again.painting;
        assert_eq!((painting.pooling, painting.pooling_reach, painting.sparkle), (2.5, 1.75, 0.35));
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
