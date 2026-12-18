// SPDX-License-Identifier: AGPL-3.0-only

//! The context bar over the viewport, and the controls it shares with the
//! tool menu.
//!
//! `docs/WORKSPACES.md` is the design (stage U3). What is changed every
//! few strokes for the tool in hand (its size, its strength or opacity,
//! its falloff, the mirror planes) is on one line over the viewport,
//! always in the same place. The tool menu is the same controls in
//! a card at the pointer, built here by the same functions, so the two
//! cannot come to offer different things: before this, the panel offered
//! five falloff shapes and a flat middle while the menu offered four, and
//! the menu's typed fields were its own. Whether each is drawn, and live
//! or greyed, on each surface is [`Hani::takes`]'s to say (issue 443).

use hani_core::{BrushKind, FalloffCurve, MirrorAxis};
use iced::widget::{container, row, text};
use iced::{Alignment, Element, Length};

use super::takes::{Edge, Heeds, State, ToolInHand};
use super::{Hani, Tool};
use crate::message::{Message, Rail, StudioMessage};
use crate::theme;

/// The tip of the brush's numbers while the mask draws a shape.
const SHAPE_HAS_NO_BRUSH: &str = "A shape masks what it takes, with no radius, strength or falloff";

/// The tip of a brush's number greyed with a part in hand.
const PART_HAS_NO_BRUSH: &str = "A part in hand goes on whole: it has no strength or falloff";

/// The tip of a brush's control greyed for the tool in hand.
pub(super) const NOT_TAKEN: &str = "The tool in hand does not take this";

/// The radius's tip where the S drag moves it.
pub(super) const SIZE_DRAG_TIP: &str = "Or hold S and drag in the view";

/// The weight's tip where the U drag moves it.
const WEIGHT_DRAG_TIP: &str = "Or hold U and drag in the view";

/// The radius's draft key, on every surface that draws it.
pub(super) const RADIUS_KEY: &str = "brush.radius";

/// The strength's draft key, the mask's strength's too.
pub(super) const STRENGTH_KEY: &str = "brush.strength";

/// The opacity's draft key: the bar's, the card's and SIZE's.
pub(super) const OPACITY_KEY: &str = "paint.opacity";

impl Hani {
    /// Whether the tool in hand lays colour rather than shaping the field.
    pub(super) fn painting_now(&self) -> bool {
        self.brush.kind == BrushKind::Paint && self.tool != Tool::Mask
    }

    /// What a brush's control greyed by [`Hani::takes`] says on hover.
    pub(super) fn greyed_says(&self) -> &'static str {
        if self.mask_sketches() {
            return SHAPE_HAS_NO_BRUSH;
        }
        match self.tool_in_hand() {
            ToolInHand::Shape | ToolInHand::Cable => PART_HAS_NO_BRUSH,
            _ => NOT_TAKEN,
        }
    }

    /// The tool's size, as a number, drawn as `on` says (`Hani::takes`).
    /// `inline` for the bar.
    pub(super) fn radius_number(&self, inline: bool, on: State) -> Option<Element<'_, Message>> {
        let greyed = on.drawn()?;
        let number = crate::ui::number(
            &self.drafts,
            RADIUS_KEY,
            "Radius",
            self.brush.radius,
            super::MIN_RADIUS_MM..=self.max_radius(),
            Message::BrushRadiusChanged,
        )
        .step(0.05)
        .shown(format!("{:.2} mm", self.brush.radius))
        .greyed(greyed);
        // The S drag is named where the tool in hand takes it (issue 442).
        let number = if greyed {
            number.tip(self.greyed_says())
        } else if self.takes().radius.drag == Heeds::Heeded {
            number.tip(SIZE_DRAG_TIP)
        } else {
            number
        };
        Some(if inline { number.inline().into() } else { number.into() })
    }

    /// The tool's weight: strength, or the paint's opacity, drawn as `on`
    /// says, with the U drag named where it is heeded.
    pub(super) fn weight_number(&self, inline: bool, on: State) -> Option<Element<'_, Message>> {
        let number = self.weight(on)?;
        // The U drag is named where the tool in hand takes it (issue 442):
        // asked here and not in `weight`, which the card's opacity shares.
        let number = if on == State::Live && self.takes().weight.drag == Heeds::Heeded {
            number.tip(WEIGHT_DRAG_TIP)
        } else {
            number
        };
        Some(if inline { number.inline().into() } else { number.into() })
    }

    /// What [`Hani::weight_number`] lays out, before it is laid out: the
    /// one builder of the opacity, for the bar, SIZE and the card's colour
    /// picker, and of the strength.
    pub(super) fn weight(&self, on: State) -> Option<crate::ui::Number<'_>> {
        let greyed = on.drawn()?;
        let number = if self.painting_now() {
            crate::ui::number(
                &self.drafts,
                OPACITY_KEY,
                "Opacity",
                self.painting.opacity,
                super::painting::OPACITY_RANGE,
                |opacity| Message::Painting(crate::message::PaintingMessage::Opacity(opacity)),
            )
            .shown(format!("{:.2}", self.painting.opacity))
        } else {
            crate::ui::number(
                &self.drafts,
                STRENGTH_KEY,
                "Strength",
                self.brush.strength,
                super::MIN_STRENGTH..=self.max_strength(),
                Message::BrushStrengthChanged,
            )
            .step(0.01)
            .shown(format!("{:.2}", self.brush.strength))
        };
        Some(number.greyed_saying(greyed, self.greyed_says()))
    }

    /// How the tool's edge falls away, drawn as `on` says: the five shapes
    /// of a profile for a brush on the field, upstream's four curves for
    /// the mask, Move and the paint brush (`Takes::falloff`).
    pub(super) fn falloff_choice(&self, offers: Edge, on: State) -> Option<Element<'_, Message>> {
        let greyed = on.drawn()?;
        if offers == Edge::Curves {
            let curves =
                FalloffCurve::ALL.map(|curve| (curve, curve.label(), super::tips::falloff(curve)));
            return Some(crate::ui::segmented_unless(
                curves,
                self.brush.falloff,
                Message::FalloffChanged,
                greyed,
            ));
        }
        use hani_core::brush::compound::Shape;
        let live = self.studio.profile(self.brush.falloff).shape;
        let shapes = Shape::ALL.map(|shape| (shape, shape.label(), super::tips::profile(shape)));
        Some(crate::ui::segmented_unless(
            shapes,
            live,
            |shape| match shape.curve() {
                Some(curve) => Message::FalloffChanged(curve),
                None => Message::Studio(StudioMessage::RoundChosen),
            },
            greyed,
        ))
    }

    /// The bar over the viewport.
    pub(super) fn context_bar(&self) -> Element<'_, Message> {
        let line = self
            .context_bar_items()
            .into_iter()
            .fold(row![].spacing(theme::S3).align_y(Alignment::Center), |line, item| {
                line.push(item)
            });
        container(line.wrap().vertical_spacing(theme::S1))
            .padding(iced::Padding { top: 3.0, bottom: 3.0, left: theme::S3, right: theme::S3 })
            .width(Length::Fill)
            .style(theme::panel)
            .into()
    }

    /// What the bar lays out, in order: the name of what is in hand; its
    /// size, weight and falloff, live or greyed as [`Hani::takes`] says;
    /// Part's buttons; the sketch's; and the mirror planes.
    pub(super) fn context_bar_items(&self) -> Vec<Element<'_, Message>> {
        let lit = self.rail_lit();
        let name = text(match lit {
            Rail::Measure => "MEASURE".to_string(),
            Rail::Place => self.live_brush_name(),
            _ => self.live_tool_label(),
        })
        .size(theme::LABEL_SIZE)
        .color(theme::TEXT);
        let takes = self.takes();
        let mut items = vec![container(name).width(Length::Fixed(NAME_WIDTH)).into()];
        items.extend(self.radius_number(true, takes.radius.number.on.bar));
        items.extend(self.weight_number(true, takes.weight.number.on.bar));
        if let Some(falloff) = self.falloff_choice(takes.falloff.offers, takes.falloff.on.bar) {
            items.push(container(falloff).width(Length::Fixed(FALLOFF_WIDTH)).into());
        }
        // With Place in hand the bar has the part's name and the mirror
        // planes, and a cable's thickness: *Soft join* and *Held off* are
        // PLACE's, on the Tool tab (issue 270, piece 3b, `app/place.rs`).
        // Ring or Line, and Split in two: Part's (issue 270, piece 3c, see
        // `app/ring_cut.rs`). Then the sketch's, for the cut and for Part's
        // Line (issue 387, `app/sketching.rs`).
        if self.tool == Tool::Part {
            items.push(self.ring_cut_bar());
        }
        items.extend(self.sketch_bar());
        if let Some(greyed) = takes.symmetry.on.bar.drawn() {
            items.push(self.mirror_planes(greyed, |axis| match axis {
                MirrorAxis::X => "Mirror across X  X",
                MirrorAxis::Y => "Mirror across Y  Y",
                MirrorAxis::Z => "Mirror across Z  Z",
            }));
        }
        items
    }
}
/// How wide the tool's name is on the bar, so that the controls after it do
/// not move as it changes from DRAW to CLAY STRIPS.
const NAME_WIDTH: f32 = 96.0;

/// How wide the falloff choice is on the bar: five shapes at the label
/// size, which is what a profile has.
pub(crate) const FALLOFF_WIDTH: f32 = 236.0;

#[cfg(test)]
mod tests {
    use super::*;

    fn app() -> Hani {
        let mut app = Hani::with_tablet(crate::tablet::Tablet::inert());
        app.welcome = false;
        app
    }

    /// The brush's size, weight and falloff on the bar, as `Hani::takes`
    /// gives them: greyed in Sculpt under a tool that reads none of them
    /// (the cut), and not laid out in a workspace that never has them
    /// (Transform's Place, where the bar is the part's name and the mirror
    /// planes). `takes_tests` holds every tool to it; this is the bar's
    /// own count of what it lays out.
    #[test]
    fn the_bar_lays_out_what_the_tool_takes() {
        let mut app = app();
        let numbers = |app: &Hani| {
            crate::ui::numbers_drawn_by(|| app.context_bar_items())
                .into_iter()
                .map(|drawn| (drawn.key, drawn.greyed))
                .filter(|(key, _)| [RADIUS_KEY, STRENGTH_KEY, OPACITY_KEY].contains(key))
                .collect::<Vec<_>>()
        };
        assert_eq!(numbers(&app), [(RADIUS_KEY, false), (STRENGTH_KEY, false)]);
        drop(app.update(Message::ToolChanged(Tool::Cut)));
        assert_eq!(numbers(&app), [(RADIUS_KEY, true), (STRENGTH_KEY, true)]);
        assert_eq!(app.takes().falloff.on.bar, State::Greyed);
        drop(app.update(Message::ToolChanged(Tool::Cut)));
        drop(app.update(Message::WorkspaceChosen(crate::message::Workspace::Transform)));
        drop(app.update(Message::RailChosen(Rail::Place)));
        assert_eq!(numbers(&app), []);
        assert_eq!(app.context_bar_items().len(), 2, "the bar has more than the name and mirror");
        drop(app.update(Message::WorkspaceChosen(crate::message::Workspace::Sculpt)));
        // Paint, by colour: an opacity and a falloff.
        drop(app.update(Message::BrushKindChanged(BrushKind::Paint)));
        assert_eq!(numbers(&app), [(RADIUS_KEY, false), (OPACITY_KEY, false)]);
        assert_eq!(app.takes().falloff.offers, Edge::Curves);
    }
}
