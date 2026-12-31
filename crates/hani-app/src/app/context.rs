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

use crate::ui::Spec;
use hani_core::{BrushKind, FalloffCurve, MirrorAxis};
use iced::widget::{container, row, text};
use iced::{Alignment, Element, Length};

use super::takes::{Edge, Greyable, State};
use super::{Hani, Tool};
use crate::app::{BrushMessage, PaintTouch, Rail, StudioMessage};
use crate::message::Message;
use crate::theme;

/// The radius's tip where the S drag moves it.
const SIZE_DRAG_TIP: &str = "Or hold S and drag in the view";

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

    /// Whether the weight of the tool in hand is the paint's opacity: what
    /// every touch lays by but Smooth, which lays nothing and blends by a
    /// strength of its own.
    pub(super) fn weighs_opacity(&self) -> bool {
        self.painting_now() && self.catch.kind != PaintTouch::Smooth
    }

    /// Whether the paint brush lays, or takes off, at full strength whatever
    /// the opacity: a varnish's finish (`Hani::pigment`). A decal is a
    /// colour's unless it stamps the varnish in hand.
    pub(super) fn varnishes_at_full_strength(&self) -> bool {
        self.weighs_opacity()
            && self.on_a_varnish_layer()
            && (self.catch.kind != PaintTouch::Decal || self.stamps_a_finish())
    }

    /// What the radius can be, on every surface and from any sender: as far
    /// as the voxel lets a brush reach ([`Hani::max_radius`]).
    pub(super) fn radius_spec(&self) -> Spec {
        Spec::millimetres(super::MIN_RADIUS_MM..=self.max_radius())
    }

    /// What the strength of the tool in hand can be, a range a kind
    /// (`Owner::strength_spec`): Move and Paint start at 1, and go back to it.
    pub(super) fn strength_spec(&self) -> Spec {
        self.owners().strength.strength_spec()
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
            self.radius_spec(),
            |value| Message::Brush(BrushMessage::Radius(value)),
        )
        .on_release(Message::Brush(BrushMessage::NumberReleased))
        // Live, the S drag moves it (issue 442).
        .tip(SIZE_DRAG_TIP)
        .greyed(self.greyed_why(greyed, Greyable::Radius));
        Some(if inline { number.inline().into() } else { number.into() })
    }

    /// The tool's weight: strength, or the paint's opacity, drawn as `on`
    /// says.
    pub(super) fn weight_number(&self, inline: bool, on: State) -> Option<Element<'_, Message>> {
        let number = self.weight(on)?;
        Some(if inline { number.inline().into() } else { number.into() })
    }

    /// What [`Hani::weight_number`] lays out, before it is laid out: the
    /// one builder of the opacity, for the bar, SIZE and the card's colour
    /// picker, and of the strength. Live, the U drag moves it (issue 442),
    /// and its tip says so.
    pub(super) fn weight(&self, on: State) -> Option<crate::ui::Number<'_>> {
        let greyed = on.drawn()?;
        let greyed = self.greyed_why(greyed, Greyable::Weight);
        if self.weighs_opacity() {
            return Some(self.opacity_number(greyed).tip(WEIGHT_DRAG_TIP));
        }
        Some(
            crate::ui::number(
                &self.drafts,
                STRENGTH_KEY,
                "Strength",
                self.brush.strength,
                self.strength_spec(),
                |value| Message::Brush(BrushMessage::Strength(value)),
            )
            .on_release(Message::Brush(BrushMessage::NumberReleased))
            .tip(WEIGHT_DRAG_TIP)
            .greyed(greyed),
        )
    }

    /// The paint's opacity, wherever it is drawn: greyed for the reason
    /// given, if any.
    pub(super) fn opacity_number(&self, greyed: Option<&'static str>) -> crate::ui::Number<'_> {
        crate::ui::number(
            &self.drafts,
            OPACITY_KEY,
            "Opacity",
            self.painting.opacity,
            super::painting::OPACITY_SPEC,
            |opacity| Message::Painting(crate::app::PaintingMessage::Opacity(opacity)),
        )
        .greyed(greyed)
    }

    /// How the tool's edge falls away, drawn as `on` says: the five shapes
    /// of a profile for the mask and every brush that shapes the field, and
    /// upstream's four curves for the paint brush (`Takes::falloff`).
    pub(super) fn falloff_choice(&self, offers: Edge, on: State) -> Option<Element<'_, Message>> {
        let greyed = self.greyed_why(on.drawn()?, Greyable::Falloff);
        if offers == Edge::Curves {
            let curves =
                FalloffCurve::ALL.map(|curve| (curve, curve.label(), super::tips::falloff(curve)));
            return Some(crate::ui::segmented_unless(
                curves,
                self.brush.falloff,
                |value| Message::Brush(BrushMessage::Falloff(value)),
                greyed,
            ));
        }
        use hani_core::brush::compound::Shape;
        let live = self.profile_in_hand().shape;
        let shapes = Shape::ALL.map(|shape| (shape, shape.label(), super::tips::profile(shape)));
        Some(crate::ui::segmented_unless(
            shapes,
            live,
            |shape| match shape.curve() {
                Some(curve) => Message::Brush(BrushMessage::Falloff(curve)),
                None => Message::Studio(StudioMessage::RoundChosen),
            },
            greyed,
        ))
    }

    /// The bar over the viewport.
    pub(super) fn context_bar(&self) -> Element<'_, Message> {
        let line = self
            .drafts
            .drawing(crate::ui::Surface::Bar, || self.context_bar_items())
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
            items.push(self.mirror_planes(self.greyed_why(greyed, Greyable::Symmetry), |axis| {
                match axis {
                    MirrorAxis::X => "Mirror across X  X",
                    MirrorAxis::Y => "Mirror across Y  Y",
                    MirrorAxis::Z => "Mirror across Z  Z",
                }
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
    use crate::app::WorkspaceMessage;

    fn app() -> Hani {
        let mut app = Hani::with_tablet(crate::tablet::Tablet::inert());
        app.page = None;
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
        drop(app.update(Message::Workspace(WorkspaceMessage::Chosen(
            crate::app::Workspace::Transform,
        ))));
        drop(app.update(Message::RailChosen(Rail::Place)));
        assert_eq!(numbers(&app), []);
        assert_eq!(app.context_bar_items().len(), 2, "the bar has more than the name and mirror");
        drop(
            app.update(Message::Workspace(WorkspaceMessage::Chosen(crate::app::Workspace::Sculpt))),
        );
        // Paint, by colour: an opacity and a falloff.
        drop(app.update(Message::Brush(BrushMessage::Kind(BrushKind::Paint))));
        assert_eq!(numbers(&app), [(RADIUS_KEY, false), (OPACITY_KEY, false)]);
        assert_eq!(app.takes().falloff.offers, Edge::Curves);
    }
}
