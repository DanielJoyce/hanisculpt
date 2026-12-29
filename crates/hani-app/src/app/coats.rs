// SPDX-License-Identifier: AGPL-3.0-only

//! COATS, on the Paint mode's Layers tab: a base coat, a zenithal and a
//! spongechop in one press each, on layers of their own; and VARNISH after
//! it, the varnish coat, a panel of its own since issue 270, piece 4. Stage 4 of
//! `docs/PAINT-RACK.md`, section 7; the coats themselves are
//! [`hani_core::paint::coats`].
//!
//! Each colour of a coat is a swatch: pressing it takes the colour in
//! hand, so a coat's colours come from the rack. Each Apply is one undo
//! entry holding the stack as it was. The light the zenithal and the
//! spongechop come from is also the sponge's, which prefers what faces
//! it.

use hani_core::paint::coats::{ABOVE, Spongechop, Zenithal, light_from};
use hani_core::paint::growth::PaintChange;
use hani_core::paint::layers::{Blend, LayerMeta};
use iced::widget::{button, checkbox, column, container, row, text};
use iced::{Alignment, Element, Length};

use super::Hani;
use crate::message::{CoatColour, CoatsMessage, Message, PanelSection};
use crate::theme;

/// How wide a zenithal's cone may be, in degrees.
const CONE_RANGE: std::ops::RangeInclusive<f32> = 5.0..=90.0;

/// The coats' settings.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct CoatsState {
    /// Where the light is: degrees round from the front, and up from level.
    pub azimuth: f32,
    pub height: f32,
    pub zenithal: Zenithal,
    /// The zenithal's middle primer, kept while it is off.
    pub middle: [u8; 3],
    pub chop: Spongechop,
    /// The spongechop's contrast, kept while it is off.
    pub contrast: [u8; 3],
    /// The finish a varnish coat lays, and a stroke on a Varnish layer.
    pub varnish: hani_core::paint::Finish,
}

impl Default for CoatsState {
    fn default() -> Self {
        Self {
            azimuth: ABOVE.0,
            height: ABOVE.1,
            zenithal: Zenithal::default(),
            middle: [128, 128, 124],
            chop: Spongechop::default(),
            contrast: [150, 24, 20],
            varnish: hani_core::paint::Finish::Matte,
        }
    }
}

impl CoatsState {
    fn light(&self) -> glam::Vec3 {
        light_from(self.azimuth, self.height)
    }
}

impl Hani {
    /// What is on the brush, for a stroke in `direction`: on a Varnish
    /// layer, the finish chosen, and not the colour in hand. See
    /// `hani_core::paint::layers`.
    pub(super) fn pigment(
        &self,
        direction: hani_core::BrushDirection,
    ) -> hani_core::paint::stroke::Pigment {
        let pigment = self.painting.pigment(direction);
        let layers = self.doc.active_volume().layers();
        let varnish = layers
            .metas()
            .get(layers.active())
            .is_some_and(|meta| meta.blend == hani_core::paint::layers::Blend::Varnish);
        if !varnish {
            return pigment;
        }
        let lays = hani_core::paint::stroke::Lays::Finish(self.painting.coats.varnish);
        hani_core::paint::stroke::Pigment { lays, opacity: 1.0, ..pigment }
    }

    pub(super) fn coats_changed(&mut self, message: CoatsMessage) {
        let coats = &mut self.painting.coats;
        match message {
            CoatsMessage::Above => (coats.azimuth, coats.height) = ABOVE,
            CoatsMessage::FromView => {
                let toward = self.camera.backward();
                coats.height = toward.y.clamp(-1.0, 1.0).asin().to_degrees();
                coats.azimuth = toward.x.atan2(toward.z).to_degrees();
            }
            CoatsMessage::Azimuth(degrees) => coats.azimuth = degrees.clamp(-180.0, 180.0),
            CoatsMessage::Height(degrees) => coats.height = degrees.clamp(-90.0, 90.0),
            CoatsMessage::Take(which) => {
                let colour = self.painting.colour;
                match which {
                    CoatColour::Dark => coats.zenithal.dark = colour,
                    CoatColour::Middle => {
                        coats.middle = colour;
                        coats.zenithal.middle = Some(colour);
                    }
                    CoatColour::Bright => coats.zenithal.bright = colour,
                    CoatColour::ChopDark => coats.chop.dark = colour,
                    CoatColour::ChopMiddle => coats.chop.middle = colour,
                    CoatColour::ChopBright => coats.chop.bright = colour,
                    CoatColour::Contrast => {
                        coats.contrast = colour;
                        coats.chop.contrast = Some(colour);
                    }
                }
            }
            CoatsMessage::Middle(on) => {
                coats.zenithal.middle = on.then_some(coats.middle);
            }
            CoatsMessage::Cone(degrees) => {
                coats.zenithal.cone = degrees.clamp(*CONE_RANGE.start(), *CONE_RANGE.end());
            }
            CoatsMessage::Shadows(on) => coats.zenithal.shadows = on,
            CoatsMessage::Contrast(on) => coats.chop.contrast = on.then_some(coats.contrast),
            CoatsMessage::Varnish(finish) => coats.varnish = finish,
            CoatsMessage::BaseCoat
            | CoatsMessage::Zenithal
            | CoatsMessage::VarnishCoat
            | CoatsMessage::Spongechop => {
                if let Some(coat) = self.coat_of(message) {
                    self.apply_coat(coat);
                }
                // The varnish's layer is active: the varnish is in hand, as
                // a Varnish layer chosen puts it (`PaintingState::varnish`).
                if message == CoatsMessage::VarnishCoat {
                    self.painting.varnish = self.on_a_varnish_layer();
                }
            }
        }
        // The sponge prefers what faces the same light.
        self.touch.sponge.light = self.painting.coats.light();
    }

    /// The coat a button of COATS lays, as the coats in hand have it; none
    /// for a message that lays none. A spongechop takes a new speckle each
    /// time, so two are not the same.
    pub(super) fn coat_of(&mut self, message: CoatsMessage) -> Option<Coat> {
        let coats = &mut self.painting.coats;
        let (name, blends, lay): (_, &[Blend], Lay) = match message {
            CoatsMessage::BaseCoat => {
                let colour = self.painting.colour;
                ("base coat", &[Blend::Normal], Box::new(move |volume| volume.base_coat(colour)))
            }
            CoatsMessage::Zenithal => {
                let zenithal = Zenithal { light: coats.light(), ..coats.zenithal };
                ("zenithal", &[Blend::Normal], Box::new(move |volume| volume.zenithal(&zenithal)))
            }
            CoatsMessage::VarnishCoat => {
                let finish = coats.varnish;
                ("varnish", &[Blend::Varnish], Box::new(move |volume| volume.varnish_coat(finish)))
            }
            CoatsMessage::Spongechop => {
                coats.chop.seed = coats.chop.seed.wrapping_add(1);
                let chop =
                    Spongechop { light: coats.light(), sponge: self.touch.sponge, ..coats.chop };
                let blends: &[Blend] = match chop.contrast {
                    Some(_) => &[Blend::Normal, Blend::Normal, Blend::Normal, Blend::Contrast],
                    None => &[Blend::Normal, Blend::Normal, Blend::Normal],
                };
                ("spongechop", blends, Box::new(move |volume| volume.spongechop(&chop)))
            }
            _ => return None,
        };
        Some(Coat { name, blends: blends.to_vec(), lay })
    }

    /// What `coat` is asked of the memory ceiling (`app/ceiling.rs`): each
    /// of its layers laid in every brick that can hold paint. Exact for a
    /// coat that covers (the base coat, the zenithal, the varnish); early
    /// for the spongechop, whose two speckled layers leave bricks bare
    /// (measured, `docs/PERFORMANCE.md`), since to say which before it is
    /// laid is to run its catch over every paintable voxel.
    pub(super) fn coat_change(&self, coat: &Coat) -> PaintChange {
        let meta = |&blend| LayerMeta { blend, ..LayerMeta::plain(0, coat.name) };
        PaintChange::Added { metas: coat.blends.iter().map(meta).collect(), laid: self.paintable() }
    }

    /// Lay `coat` on the active body, as one undo entry, asked of the
    /// ceiling before it is laid.
    pub(super) fn apply_coat(&mut self, coat: Coat) {
        let name = coat.name;
        if self.no_room_to_paint(&format!("the {name}"), &self.coat_change(&coat)) {
            return;
        }
        let body = self.doc.active();
        let layers = self.doc.active_volume().layers();
        let before = super::layers::Before::Added(layers.metas(), layers.active_id());
        if !(coat.lay)(self.doc.active_volume_mut()) {
            self.status = format!(
                "no room for the {name}: a body holds {} layers at most",
                hani_core::paint::layers::MAX_LAYERS
            );
            return;
        }
        // The layers the coat added, which is all undoing it takes out.
        let done = format!("laid a {name}");
        self.status = done.clone();
        self.push_layers_entry(body, before, None, &done);
        self.remesh_dirty();
    }

    /// A coat's colour: a swatch that takes the colour in hand.
    fn coat_swatch(&self, colour: [u8; 3], which: CoatColour) -> Element<'_, Message> {
        crate::ui::tip(
            button(
                container(text(""))
                    .width(18)
                    .height(18)
                    .style(theme::swatch(iced::Color::from_rgb8(colour[0], colour[1], colour[2]))),
            )
            .padding(2)
            .style(theme::tool_button)
            .on_press(Message::Coats(CoatsMessage::Take(which))),
            "Take the colour in hand",
        )
    }

    /// The COATS block, shut to begin with (issue 270).
    pub(super) fn coats_block(&self) -> super::folds::Panel<'_> {
        self.section(PanelSection::Coats, || self.coats_panel())
    }

    fn coats_panel(&self) -> Element<'_, Message> {
        let coats = &self.painting.coats;
        let send = |message: CoatsMessage| Message::Coats(message);
        let label =
            |words: &'static str| text(words).size(theme::LABEL_SIZE).color(theme::TEXT_DIM);
        // What each coat lays, on hover: `app/tips.rs`.
        let apply = |message: CoatsMessage| {
            let what = match message {
                CoatsMessage::BaseCoat => "Lay the base coat over the whole body, on a new layer",
                CoatsMessage::Zenithal => "Prime from the light: light where it faces the light",
                CoatsMessage::Spongechop => {
                    "Sponge a dark, a middle and a light by height and light"
                }
                _ => "Lay this coat on a new layer",
            };
            crate::ui::tip(
                button(text("Apply").size(theme::LABEL_SIZE))
                    .padding(theme::PAD_CHOICE)
                    .style(theme::tool_button)
                    .on_press(send(message)),
                what,
            )
        };
        let word = |words: &'static str, what: &'static str, message: CoatsMessage| {
            crate::ui::tip(
                button(
                    text(words)
                        .size(theme::LABEL_SIZE)
                        .align_x(Alignment::Center)
                        .width(Length::Fill),
                )
                .width(Length::Fill)
                .padding(theme::PAD_CHOICE)
                .style(theme::tool_button)
                .on_press(send(message)),
                what,
            )
        };

        let light = column![
            row![
                word("From above", "Put the light straight overhead", CoatsMessage::Above),
                word(
                    "From the view",
                    "Put the light where you are looking from",
                    CoatsMessage::FromView
                )
            ]
            .spacing(theme::S1),
            crate::ui::number(
                &self.drafts,
                "coats.azimuth",
                "Light round",
                coats.azimuth,
                -180.0..=180.0,
                |v| { Message::Coats(CoatsMessage::Azimuth(v)) }
            )
            .step(1.0)
            .shown(format!("{:.0}°", coats.azimuth)),
            crate::ui::number(
                &self.drafts,
                "coats.height",
                "Light up",
                coats.height,
                -90.0..=90.0,
                |v| { Message::Coats(CoatsMessage::Height(v)) }
            )
            .step(1.0)
            .shown(format!("{:.0}°", coats.height)),
        ]
        .spacing(theme::S2);

        let base = row![label("Base coat").width(Length::Fill), apply(CoatsMessage::BaseCoat)]
            .spacing(theme::S2)
            .align_y(Alignment::Center);

        let zenithal = &coats.zenithal;
        let mut stops = row![self.coat_swatch(zenithal.dark, CoatColour::Dark)].spacing(theme::S1);
        if let Some(middle) = zenithal.middle {
            stops = stops.push(self.coat_swatch(middle, CoatColour::Middle));
        }
        let zenithal_block = column![
            row![label("Zenithal").width(Length::Fill), apply(CoatsMessage::Zenithal)]
                .spacing(theme::S2)
                .align_y(Alignment::Center),
            row![
                stops.push(self.coat_swatch(zenithal.bright, CoatColour::Bright)),
                checkbox(zenithal.middle.is_some())
                    .label("Middle")
                    .on_toggle(|on| Message::Coats(CoatsMessage::Middle(on)))
                    .text_size(theme::LABEL_SIZE),
                checkbox(zenithal.shadows)
                    .label("Shadows")
                    .on_toggle(|on| Message::Coats(CoatsMessage::Shadows(on)))
                    .text_size(theme::LABEL_SIZE),
            ]
            .spacing(theme::S2)
            .align_y(Alignment::Center),
            crate::ui::number(
                &self.drafts,
                "coats.cone",
                "Spray cone",
                zenithal.cone,
                CONE_RANGE,
                |v| { Message::Coats(CoatsMessage::Cone(v)) }
            )
            .step(1.0)
            .shown(format!("{:.0}°", zenithal.cone)),
        ]
        .spacing(theme::S2);

        let chop = &coats.chop;
        let mut colours = row![
            self.coat_swatch(chop.dark, CoatColour::ChopDark),
            self.coat_swatch(chop.middle, CoatColour::ChopMiddle),
            self.coat_swatch(chop.bright, CoatColour::ChopBright),
        ]
        .spacing(theme::S1)
        .align_y(Alignment::Center);
        if let Some(contrast) = chop.contrast {
            colours = colours.push(self.coat_swatch(contrast, CoatColour::Contrast));
        }
        let chop_block = column![
            row![label("Spongechop").width(Length::Fill), apply(CoatsMessage::Spongechop)]
                .spacing(theme::S2)
                .align_y(Alignment::Center),
            row![
                colours,
                checkbox(chop.contrast.is_some())
                    .label("Contrast")
                    .on_toggle(|on| Message::Coats(CoatsMessage::Contrast(on)))
                    .text_size(theme::LABEL_SIZE),
            ]
            .spacing(theme::S2)
            .align_y(Alignment::Center),
        ]
        .spacing(theme::S2);

        column![light, base, zenithal_block, chop_block].spacing(theme::S3).into()
    }

    /// VARNISH, on Paint's Layers tab after COATS, shut to begin with: the
    /// varnish coat, which was the last block of COATS until issue 270,
    /// piece 4 made it a panel of its own. It reads nothing of COATS' light,
    /// which only the zenithal and the spongechop are laid from. The finish
    /// chosen is also what a stroke on a Varnish layer lays (`pigment`).
    pub(super) fn varnish_block(&self) -> super::folds::Panel<'_> {
        self.section(PanelSection::Varnish, || self.varnish_panel())
    }

    fn varnish_panel(&self) -> Element<'_, Message> {
        let coats = &self.painting.coats;
        column![
            row![
                text("Varnish").size(theme::LABEL_SIZE).color(theme::TEXT_DIM).width(Length::Fill),
                crate::ui::tip(
                    button(text("Apply").size(theme::LABEL_SIZE))
                        .padding(theme::PAD_CHOICE)
                        .style(theme::tool_button)
                        .on_press(Message::Coats(CoatsMessage::VarnishCoat)),
                    "Varnish the whole body with this finish",
                ),
            ]
            .spacing(theme::S2)
            .align_y(Alignment::Center),
            crate::ui::segmented_tips(
                [
                    hani_core::paint::Finish::Matte,
                    hani_core::paint::Finish::Satin,
                    hani_core::paint::Finish::Gloss,
                ]
                .map(|finish| (
                    finish,
                    finish.label(),
                    super::tips::finish(finish)
                )),
                coats.varnish,
                |finish| Message::Coats(CoatsMessage::Varnish(finish)),
            ),
        ]
        .spacing(theme::S2)
        .into()
    }
}

/// A coat of COATS ready to lay: its name, the layers it adds
/// (`hani_core::paint::coats`), bottom first, and what lays them.
pub(super) struct Coat {
    name: &'static str,
    blends: Vec<Blend>,
    lay: Lay,
}

/// How a coat is laid on a body: false, and nothing laid, where the body
/// already holds as many layers as it may.
type Lay = Box<dyn FnOnce(&mut hani_core::Volume) -> bool>;

#[cfg(test)]
mod tests {
    use super::*;

    fn update(app: &mut Hani, message: Message) {
        drop(app.update(message));
    }

    fn coats(app: &mut Hani, message: CoatsMessage) {
        update(app, Message::Coats(message));
    }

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
        update(&mut app, Message::BrushKindChanged(hani_core::BrushKind::Paint));
        update(&mut app, Message::WorkspaceChosen(crate::message::Workspace::Paint));
        app
    }

    fn names(app: &Hani) -> Vec<String> {
        app.doc.active_volume().layers().metas().into_iter().map(|meta| meta.name).collect()
    }

    /// Each coat is its layers, and one undo.
    #[test]
    fn each_coat_is_its_layers_and_one_undo() {
        let mut app = app_on_a_small_ball();
        coats(&mut app, CoatsMessage::BaseCoat);
        assert_eq!(names(&app), ["Base coat", "Paint"]);
        coats(&mut app, CoatsMessage::Zenithal);
        assert_eq!(names(&app)[1], "Zenithal");
        coats(&mut app, CoatsMessage::Contrast(true));
        coats(&mut app, CoatsMessage::Spongechop);
        assert_eq!(names(&app).len(), 7, "{:?}", names(&app));
        update(&mut app, Message::Undo);
        assert_eq!(names(&app).len(), 3, "the spongechop was not one undo");
        update(&mut app, Message::Undo);
        update(&mut app, Message::Undo);
        assert_eq!(names(&app), ["Paint"]);
    }

    /// A zenithal from above is seen light on top and dark underneath:
    /// what is drawn is the stack put together.
    #[test]
    fn a_zenithal_is_seen_light_above_and_dark_below() {
        let mut app = app();
        coats(&mut app, CoatsMessage::Zenithal);
        let volume = app.doc.active_volume();
        let (low, high) = volume.world_bounds().expect("a body");
        let middle = (low + high) * 0.5;
        let voxel_size = volume.voxel_size();
        let on_surface = |from: glam::Vec3, way: glam::Vec3| {
            let mut at = from;
            while volume.sample_world(at) < 0.0 {
                at += way * voxel_size * 0.5;
            }
            (at / voxel_size).round().as_ivec3()
        };
        let seen = |voxel: glam::IVec3| {
            let mut best = [0u8; 4];
            for dy in -2..=2 {
                let rgba = volume.display_paint().at(voxel + glam::IVec3::new(0, dy, 0));
                if rgba[3] > best[3] {
                    best = rgba;
                }
            }
            best
        };
        let top = seen(on_surface(middle, glam::Vec3::Y));
        let bottom = seen(on_surface(middle, -glam::Vec3::Y));
        assert!(top[0] > 200 && bottom[0] < 60, "top {top:?} and bottom {bottom:?}");
    }

    /// A varnish coat is a Varnish layer and one undo, and a stroke on a
    /// Varnish layer lays the finish chosen and not the colour in hand.
    #[test]
    fn a_varnish_is_a_layer_and_strokes_on_it_lay_the_finish() {
        use hani_core::paint::Finish;
        let mut app = app();
        coats(&mut app, CoatsMessage::Varnish(Finish::Gloss));
        coats(&mut app, CoatsMessage::VarnishCoat);
        assert_eq!(names(&app), ["Paint", "Varnish: Gloss"]);
        // An ordinary touch or Paint chosen leaves the Varnish layer be, its
        // strokes laying the finish (`suit_the_layer_to_the_brush`).
        update(&mut app, Message::PaintTouchChosen(crate::message::PaintTouch::Loaded));
        let paint = crate::message::PaintingMessage::Mode(crate::message::PaintMode::Paint);
        update(&mut app, Message::Painting(paint));
        assert_eq!(names(&app), ["Paint", "Varnish: Gloss"]);
        let pigment = app.pigment(hani_core::BrushDirection::Add);
        use hani_core::paint::stroke::Lays;
        assert_eq!(pigment.lays, Lays::Finish(Finish::Gloss));
        update(&mut app, Message::Layers(crate::message::LayersMessage::Chosen(0)));
        let colour = Lays::Colour(app.painting.colour);
        assert_eq!(app.pigment(hani_core::BrushDirection::Add).lays, colour);
        update(&mut app, Message::Undo);
        assert_eq!(names(&app), ["Paint"]);
    }

    /// A coat's swatch takes the colour in hand; the light from the view
    /// is the way back to the camera, and the sponge takes the light.
    #[test]
    fn a_swatch_takes_the_colour_and_the_light_follows_the_view() {
        let mut app = app();
        update(&mut app, Message::Painting(crate::message::PaintingMessage::Colour([1, 2, 3])));
        coats(&mut app, CoatsMessage::Take(CoatColour::Bright));
        assert_eq!(app.painting.coats.zenithal.bright, [1, 2, 3]);
        coats(&mut app, CoatsMessage::Take(CoatColour::Middle));
        assert_eq!(app.painting.coats.zenithal.middle, Some([1, 2, 3]));
        coats(&mut app, CoatsMessage::Middle(false));
        assert_eq!(app.painting.coats.zenithal.middle, None);
        coats(&mut app, CoatsMessage::FromView);
        let toward = (app.camera.eye() - app.camera.target).normalize();
        assert!((app.painting.coats.light() - toward).length() < 1e-3);
        assert!((app.touch.sponge.light - toward).length() < 1e-3);
        drop(app.coats_block());
        drop(app.varnish_block());
    }
}
