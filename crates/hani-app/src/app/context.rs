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
//! the menu's typed fields were its own.

use hani_core::{BrushKind, FalloffCurve, MirrorAxis};
use iced::widget::{button, container, row, text};
use iced::{Alignment, Element, Length};

use super::{Hani, Tool};
use crate::message::{Message, Rail, StudioMessage};
use crate::theme;

/// The tip of the brush's numbers while the mask draws a shape.
const SHAPE_HAS_NO_BRUSH: &str = "A shape masks what it takes, with no radius, strength or falloff";

/// The radius's tip where the S drag moves it.
const SIZE_DRAG_TIP: &str = "Or hold S and drag in the view";

/// The weight's tip where the U drag moves it.
const WEIGHT_DRAG_TIP: &str = "Or hold U and drag in the view";

impl Hani {
    /// Whether the tool in hand lays colour rather than shaping the field.
    pub(super) fn painting_now(&self) -> bool {
        self.brush.kind == BrushKind::Paint && self.tool != Tool::Mask
    }

    /// Whether the tool in hand is sized and weighted at all: the cut and
    /// the transform gizmo are neither.
    pub(super) fn sized_now(&self) -> bool {
        matches!(self.rail_lit(), Rail::Brush | Rail::Move | Rail::Paint | Rail::Mask)
    }

    /// The tool's size, as a number. `inline` for the bar.
    pub(super) fn radius_number(&self, inline: bool) -> Element<'_, Message> {
        let number = crate::ui::number(
            &self.drafts,
            "brush.radius",
            "Radius",
            self.brush.radius,
            super::MIN_RADIUS_MM..=self.max_radius(),
            Message::BrushRadiusChanged,
        )
        .step(0.05)
        .shown(format!("{:.2} mm", self.brush.radius))
        .greyed(self.mask_sketches());
        // The S drag is named where the tool in hand takes it (issue 442).
        let number = if self.mask_sketches() {
            number.tip(SHAPE_HAS_NO_BRUSH)
        } else if self.takes().radius.drag == super::takes::Heeds::Heeded {
            number.tip(SIZE_DRAG_TIP)
        } else {
            number
        };
        if inline { number.inline().into() } else { number.into() }
    }

    /// Whether the brush's strength and falloff are shown greyed and take
    /// nothing: with a part in hand in Sculpt, which is set down whole and
    /// reads neither (issue 333). Its size is still the part's size.
    /// And with a shape chosen on the mask's strip, which masks what it
    /// takes and reads none of the brush (issue 388).
    pub(super) fn weight_greyed(&self) -> bool {
        (self.holding_a_part() && !self.painting_now()) || self.mask_sketches()
    }

    /// The tool's weight: strength, or the paint's opacity. Always `Some`
    /// since painting by filament slot, which had no half, was taken out.
    /// Greyed with a part in hand (`weight_greyed`).
    pub(super) fn weight_number(&self, inline: bool) -> Option<Element<'_, Message>> {
        let number = self.weight();
        // The U drag is named where the tool in hand takes it (issue 442):
        // asked here and not in `weight`, which `takes` asks.
        let number = if self.takes().weight.drag == super::takes::Heeds::Heeded {
            number.tip(WEIGHT_DRAG_TIP)
        } else {
            number
        };
        Some(if inline { number.inline().into() } else { number.into() })
    }

    /// What [`Hani::weight_number`] lays out, before it is laid out.
    pub(super) fn weight(&self) -> crate::ui::Number<'_> {
        if self.painting_now() {
            return crate::ui::number(
                &self.drafts,
                "paint.opacity",
                "Opacity",
                self.painting.opacity,
                super::painting::OPACITY_RANGE,
                |opacity| Message::Painting(crate::message::PaintingMessage::Opacity(opacity)),
            )
            .shown(format!("{:.2}", self.painting.opacity));
        }
        let greyed = self.weight_greyed();
        let number = crate::ui::number(
            &self.drafts,
            "brush.strength",
            "Strength",
            self.brush.strength,
            super::MIN_STRENGTH..=self.max_strength(),
            Message::BrushStrengthChanged,
        )
        .step(0.01)
        .shown(format!("{:.2}", self.brush.strength))
        .greyed(greyed);
        if self.mask_sketches() {
            number.tip(SHAPE_HAS_NO_BRUSH)
        } else if greyed {
            number.tip("A part in hand goes on whole: it has no strength")
        } else {
            number
        }
    }

    /// Whether [`Hani::falloff_choice`] offers the four curves, and not the
    /// profile's shapes: for the mask and for the paint brush.
    pub(super) fn falloff_is_curves(&self) -> bool {
        self.painting_now() || self.tool == Tool::Mask
    }

    /// How the tool's edge falls away: the five shapes of a profile for a
    /// brush on the field, upstream's four curves for the mask and for the
    /// paint brush. Always `Some` since painting by filament slot, which
    /// had no edge, was taken out. The five shapes are greyed with a part
    /// in hand (`weight_greyed`).
    pub(super) fn falloff_choice(&self) -> Option<Element<'_, Message>> {
        if self.falloff_is_curves() {
            let curves =
                FalloffCurve::ALL.map(|curve| (curve, curve.label(), super::tips::falloff(curve)));
            if self.weight_greyed() {
                return Some(crate::ui::segmented_greyed(curves, self.brush.falloff));
            }
            return Some(crate::ui::segmented_tips(
                curves,
                self.brush.falloff,
                Message::FalloffChanged,
            ));
        }
        use hani_core::brush::compound::Shape;
        let live = self.studio.profile(self.brush.falloff).shape;
        let shapes = Shape::ALL.map(|shape| (shape, shape.label(), super::tips::profile(shape)));
        if self.weight_greyed() {
            return Some(crate::ui::segmented_greyed(shapes, live));
        }
        Some(crate::ui::segmented_tips(shapes, live, |shape| match shape.curve() {
            Some(curve) => Message::FalloffChanged(curve),
            None => Message::Studio(StudioMessage::RoundChosen),
        }))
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
    /// size, weight and falloff while it is sized; Part's buttons; the
    /// sketch's; and the mirror planes.
    pub(super) fn context_bar_items(&self) -> Vec<Element<'_, Message>> {
        let lit = self.rail_lit();
        let name = text(match lit {
            Rail::Measure => "MEASURE".to_string(),
            Rail::Place => self.live_brush_name(),
            _ => self.live_tool_label(),
        })
        .size(theme::LABEL_SIZE)
        .color(theme::TEXT);
        let mut items = vec![container(name).width(Length::Fixed(NAME_WIDTH)).into()];
        if self.sized_now() {
            items.push(self.radius_number(true));
            items.extend(self.weight_number(true));
            if let Some(falloff) = self.falloff_choice() {
                items.push(container(falloff).width(Length::Fixed(FALLOFF_WIDTH)).into());
            }
        }
        // With Place in hand the bar has the part's name and the mirror
        // planes: *Soft join* and *Held off* are PLACE's, on the Tool tab
        // (issue 270, piece 3b, `app/place.rs`).
        // Ring or Line, and Split in two: Part's (issue 270, piece 3c, see
        // `app/ring_cut.rs`). Then the sketch's, for the cut and for Part's
        // Line (issue 387, `app/sketching.rs`).
        if self.tool == Tool::Part {
            items.push(self.ring_cut_bar());
        }
        items.extend(self.sketch_bar());
        items.push(self.mirror_toggles());
        items
    }

    /// The three mirror planes, as letters that light. They were on the
    /// tool strip.
    fn mirror_toggles(&self) -> Element<'_, Message> {
        MirrorAxis::ALL
            .into_iter()
            .fold(
                row![text("Mirror").size(theme::LABEL_SIZE).color(theme::TEXT_DIM)]
                    .spacing(theme::S1)
                    .align_y(Alignment::Center),
                |assembled, axis| {
                    let (style, _) = theme::tool_toggle(self.symmetry_settings().axis(axis));
                    assembled.push(crate::ui::tip(
                        button(text(axis.label()).size(theme::LABEL_SIZE))
                            .padding(theme::PAD_BUTTON)
                            .style(style)
                            .on_press(Message::SymmetryAxisToggled(axis)),
                        match axis {
                            MirrorAxis::X => "Mirror across X  X",
                            MirrorAxis::Y => "Mirror across Y  Y",
                            MirrorAxis::Z => "Mirror across Z  Z",
                        },
                    ))
                },
            )
            .into()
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

    /// The bar and the tool menu offer the same falloff, for every
    /// kind of tool: they are built by one function, and this says which
    /// choice that function makes for each.
    #[test]
    fn the_falloff_offered_follows_the_tool() {
        let mut app = app();
        // A brush on the field: a profile's five shapes.
        assert!(app.falloff_choice().is_some());
        assert!(!app.painting_now());
        // The mask: upstream's four curves.
        drop(app.update(Message::ToolChanged(Tool::Mask)));
        assert!(app.falloff_choice().is_some());
        drop(app.update(Message::ToolChanged(Tool::Mask)));
        // The cut and the gizmo have no size, no weight and no falloff on
        // the bar; the bar still has the mirror planes.
        drop(app.update(Message::ToolChanged(Tool::Cut)));
        assert!(!app.sized_now());
        drop(app.update(Message::ToolChanged(Tool::Cut)));
        assert!(app.sized_now());
        // Measuring has no size either, and a part to add has none of a
        // brush's. Its own two numbers were on the bar until issue 270,
        // piece 3b: they are PLACE's now, and the bar is the part's name
        // and the mirror planes.
        drop(app.update(Message::RailChosen(Rail::Measure)));
        assert!(!app.sized_now());
        drop(app.update(Message::RailChosen(Rail::Measure)));
        drop(app.update(Message::WorkspaceChosen(crate::message::Workspace::Transform)));
        drop(app.update(Message::RailChosen(Rail::Place)));
        assert!(!app.sized_now());
        assert_eq!(app.placing_numbers().len(), 2);
        assert_eq!(app.context_bar_items().len(), 2, "the bar has more than the name and mirror");
        drop(app.update(Message::WorkspaceChosen(crate::message::Workspace::Sculpt)));
        // Paint, by colour: an opacity and a falloff.
        drop(app.update(Message::BrushKindChanged(BrushKind::Paint)));
        assert!(app.painting_now());
        assert!(app.weight_number(false).is_some());
        assert!(app.falloff_choice().is_some());
        let _ = app.context_bar();
    }
}
