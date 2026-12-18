// SPDX-License-Identifier: AGPL-3.0-only

//! The surface pattern's controls: its choice and its two numbers, on the
//! Space card and in PATTERN on the dock.
//!
//! Moved out of `app/panel.rs` (issue 457), where the card and the dock
//! each drew the two numbers under keys of their own, with a range each,
//! and hid them while no pattern was chosen. Issue 443 drew them once:
//! one builder for the numbers, under one draft key each, greyed and not
//! hidden with no pattern, and the whole of it greyed for a tool that does
//! not read the pattern, as [`Hani::takes`] says.

use hani_core::PatternKind;
use iced::Element;
use iced::widget::{column, row};

use super::Hani;
use super::takes::State;
use crate::icon::IconName;
use crate::message::Message;
use crate::theme;

/// The feature size's draft key, on the card and the dock.
pub(super) const FEATURE_KEY: &str = "pattern.feature";

/// The depth's draft key, on the card and the dock.
pub(super) const DEPTH_KEY: &str = "pattern.depth";

/// How deep a pattern goes, a share of what it can.
pub(super) const DEPTH_RANGE: std::ops::RangeInclusive<f32> = 0.0..=1.0;

/// What a greyed pattern's choice says on hover where no pattern is
/// chosen, for its numbers.
const NO_PATTERN: &str = "Choose a pattern first";

impl Hani {
    /// The feature size's range. The lower bound follows the voxel size: a
    /// feature finer than a few voxels cannot be represented, and offering
    /// it would only produce a model the exporter then refuses.
    pub(super) fn pattern_feature_range(&self) -> std::ops::RangeInclusive<f32> {
        (self.doc.voxel_size() * hani_core::MIN_SCALE_VOXELS)..=hani_core::MAX_SCALE_MM
    }

    /// The pattern's two numbers, drawn as `on` says: greyed while no
    /// pattern is chosen, and for a tool that does not read it.
    pub(super) fn pattern_numbers(&self, on: State) -> Option<Element<'_, Message>> {
        let greyed = on.drawn()?;
        let pattern = self.brush.pattern;
        let feature = self.pattern_feature_range();
        let says = if pattern.kind == PatternKind::None { NO_PATTERN } else { self.greyed_says() };
        Some(
            column![
                crate::ui::number(
                    &self.drafts,
                    FEATURE_KEY,
                    "Feature size",
                    pattern.scale_mm.clamp(*feature.start(), *feature.end()),
                    feature,
                    Message::PatternScaleChanged,
                )
                .step(0.05)
                .shown(format!("{:.2} mm", pattern.scale_mm))
                .greyed_saying(greyed, says),
                crate::ui::number(
                    &self.drafts,
                    DEPTH_KEY,
                    "Depth",
                    pattern.depth,
                    DEPTH_RANGE,
                    Message::PatternDepthChanged,
                )
                .step(0.02)
                .shown(format!("{:.2}", pattern.depth))
                .greyed_saying(greyed, says),
            ]
            .spacing(theme::S1)
            .into(),
        )
    }

    /// PATTERN on the dock: the surface pattern, which multiplies into
    /// whichever brush is selected, and its numbers.
    ///
    /// One control rather than a brush per pattern: Clay plus Scales and
    /// Inflate plus Hair are both useful, and enumerating the product of two
    /// lists is exactly the complexity the brief asks to avoid.
    pub(super) fn pattern_panel(&self) -> Element<'_, Message> {
        let pattern = &self.takes().pattern;
        let greyed = pattern.choice.on.dock == State::Greyed;
        let kinds =
            PatternKind::ALL.into_iter().fold(column![].spacing(theme::S1), |assembled, kind| {
                assembled.push(
                    crate::ui::icon_button(IconName::for_pattern(kind), super::tips::pattern(kind))
                        .drawing(crate::ui::Drawing::Chrome)
                        .label(kind.label())
                        .lit(kind == self.brush.pattern.kind)
                        .greyed(greyed)
                        .on_press(Message::PatternChanged(kind)),
                )
            });
        column![kinds].push(self.pattern_numbers(pattern.feature.on.dock)).spacing(theme::S2).into()
    }

    /// The Space card's pattern: a row of the patterns, each taking its
    /// share of the row, and the two numbers under it.
    ///
    /// Each pattern is an icon button made by the one component
    /// (`ui::icon_button`). They were bare drawings in a button with
    /// iced's own padding, so six in a row of 186 had 6 pixels each for a
    /// drawing of 14.
    pub(super) fn pattern_card(&self) -> Option<Element<'_, Message>> {
        let pattern = &self.takes().pattern;
        let greyed = pattern.choice.on.card.drawn()?;
        let kinds =
            PatternKind::ALL.into_iter().fold(row![].spacing(theme::S1), |assembled, kind| {
                assembled.push(
                    crate::ui::icon_button(IconName::for_pattern(kind), super::tips::pattern(kind))
                        .across()
                        .lit(kind == self.brush.pattern.kind)
                        .greyed(greyed)
                        .on_press(Message::PatternChanged(kind)),
                )
            });
        Some(
            column![crate::ui::sub_label("Pattern"), kinds]
                .push(self.pattern_numbers(pattern.feature.on.card))
                .spacing(theme::S1)
                .into(),
        )
    }
}
