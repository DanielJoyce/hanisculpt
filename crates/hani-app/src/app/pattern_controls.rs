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

use crate::ui::Spec;
use hani_core::PatternKind;
use iced::Element;
use iced::widget::{column, row};

use super::Hani;
use super::takes::{Greyable, State};
use crate::app::BrushMessage;
use crate::icon::IconName;
use crate::message::Message;
use crate::theme;

/// The feature size's draft key, on the card and the dock.
pub(super) const FEATURE_KEY: &str = "pattern.feature";

/// The depth's draft key, on the card and the dock.
pub(super) const DEPTH_KEY: &str = "pattern.depth";

/// The feature size a kept brush can have, whatever voxel it is used at: in
/// hand it is held to [`Hani::pattern_feature_spec`] besides.
pub(super) const KEPT_FEATURE_SPEC: Spec =
    Spec::millimetres(super::MIN_RADIUS_MM..=hani_core::MAX_SCALE_MM);

/// How deep a pattern goes, a share of what it can.
pub(super) const DEPTH_SPEC: Spec = Spec::share(0.0..=1.0);

impl Hani {
    /// What the feature size can be. The lower bound follows the voxel size: a
    /// feature finer than a few voxels cannot be represented, and offering
    /// it would only produce a model the exporter then refuses.
    pub(super) fn pattern_feature_spec(&self) -> Spec {
        Spec::millimetres(
            self.doc.voxel_size() * hani_core::MIN_SCALE_VOXELS..=hani_core::MAX_SCALE_MM,
        )
    }

    /// The pattern's two numbers, drawn as `on` says: greyed while no
    /// pattern is chosen, and for a tool that does not read it.
    pub(super) fn pattern_numbers(&self, on: State) -> Option<Element<'_, Message>> {
        let greyed = on.drawn()?;
        let pattern = self.brush.pattern;
        let why = self.greyed_why(greyed, Greyable::PatternNumber);
        Some(
            column![
                crate::ui::number(
                    &self.drafts,
                    FEATURE_KEY,
                    "Feature size",
                    self.pattern_feature_spec().held(pattern.scale_mm),
                    self.pattern_feature_spec(),
                    |value| Message::Brush(BrushMessage::PatternScale(value)),
                )
                .greyed(why),
                crate::ui::number(
                    &self.drafts,
                    DEPTH_KEY,
                    "Depth",
                    pattern.depth,
                    DEPTH_SPEC,
                    |value| Message::Brush(BrushMessage::PatternDepth(value)),
                )
                .greyed(why),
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
        let greyed = self.greyed_why(pattern.choice.on.dock == State::Greyed, Greyable::Pattern);
        let kinds =
            PatternKind::ALL.into_iter().fold(column![].spacing(theme::S1), |assembled, kind| {
                assembled.push(
                    crate::ui::icon_button(IconName::for_pattern(kind), super::tips::pattern(kind))
                        .drawing(crate::ui::Drawing::Chrome)
                        .label(kind.label())
                        .lit(kind == self.brush.pattern.kind)
                        .greyed(greyed)
                        .on_press(Message::Brush(BrushMessage::Pattern(kind))),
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
        let greyed = self.greyed_why(pattern.choice.on.card.drawn()?, Greyable::Pattern);
        let kinds =
            PatternKind::ALL.into_iter().fold(row![].spacing(theme::S1), |assembled, kind| {
                assembled.push(
                    crate::ui::icon_button(IconName::for_pattern(kind), super::tips::pattern(kind))
                        .across()
                        .lit(kind == self.brush.pattern.kind)
                        .greyed(greyed)
                        .on_press(Message::Brush(BrushMessage::Pattern(kind))),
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
