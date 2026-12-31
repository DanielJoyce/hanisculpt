// SPDX-License-Identifier: AGPL-3.0-only

//! The dock's Tool tab (issue 270, piece 3a): the settings of what is in
//! hand, in Sculpt, Transform and Paint. Print has no Tool tab, and
//! nothing in hand.
//!
//! BRUSH held the controls of five jobs. It is split here, and each
//! of its controls has one home on the tab:
//!
//! - **The head row**, loose over the panels and not one of them: Save,
//!   Save as new and Revert (`app/keeping.rs`), shown by the rule they were
//!   shown by inside BRUSH (`Hani::keeping_bar`): for any tool but the mask.
//! - **SIZE**: the radius; the brush sizes, in Paint with the paint
//!   brush; Strength, or Opacity while painting; *scale with model*. Its
//!   heading carries what was BRUSH's: the name of the brush in hand, or
//!   *Mask*.
//! - **FALLOFF**: the edge drawn; for a brush that shapes the field and for
//!   the mask its profile and *Flat middle*, for the paint tools the
//!   falloff's curves.
//! - **EFFECT**: what was *What it does*, the brush's amounts. It is a
//!   panel now, where it was a disclosure inside BRUSH, and starts shut,
//!   as the disclosure did.
//! - **TIP**: *Picture across the tip*, and while it is across, which
//!   picture. It starts open, as BRUSH, which held the toggle, did.
//! - **STROKE** takes *Builds up* or *One layer*, and *Set down every*,
//!   under the stamp and over the lead.
//!
//! EFFECT, TIP and STROKE's half from BRUSH are drawn for the brushes they
//! were drawn for there: a brush on the field (`Hani::field_brush`) whose
//! make-up is in hand and that is not pressing a stamp
//! (`Hani::made_of_in_hand`). While a stamp is pressed the picture is
//! chosen in STROKE, with the stamp, so the picker is never in two panels.
//!
//! Beside them, while the tool is in hand:
//!
//! - **PAINT IN HAND** and **TOUCH** (Paint, issue 270, piece 4), first
//!   under the head row: the ways of painting, the colour in hand, *flat
//!   colour, no light* and *Coat the body*, with the brush and with the
//!   mask, since a coat honours the mask; then, with the brush alone, the
//!   touch buttons and the chosen touch's settings. The paint's Opacity is
//!   SIZE's alone. See `app/painting.rs` and `app/paints.rs`.
//! - **MASK** (Sculpt and Paint): the Space card's mask controls, built by
//!   the card's own function (`Hani::mask_controls`), less *Show mask*,
//!   whose home in the dock is DISPLAY on the Scene tab.
//! - **PART** and **PARTING KEY** (Transform, issue 270, piece 3c): what
//!   the bar offers for Part, built by the bar's own function
//!   (`Hani::ring_cut_controls`), and the key a parting uses, with the fit
//!   test. See `app/part_tool.rs`. Sculpt's cut has nothing to set, and no
//!   panel: the CUT it had held only Ring or Line, which is Part's now.
//!
//! And last in Sculpt, **WORKBENCH**, from the Model tab.
//!
//! With a part in hand, in Sculpt and in Transform, the tab is **PLACE**
//! and **MODELS**, what was ADD (piece 3b, `app/place.rs`); in Sculpt
//! WORKBENCH after them, in Transform **SYMMETRY**, which is there always,
//! after PART and PARTING KEY while Part is in hand.

use hani_core::BrushKind;
use iced::widget::{column, text};

use super::folds::{Block, Panel};
use super::takes::{Edge, Greyable};
use super::{Hani, Tool};
use crate::app::{BrushMessage, PanelSection, Workspace};
use crate::message::Message;
use crate::theme;

/// What "scale with model" does, on hover (`Hani::rescale_radius`).
pub(super) const SCALE_WITH_MODEL_TIP: &str = "Every tool's size grows and shrinks with the model";

impl Hani {
    /// The Tool tab: the head row, when there is one, and then the panels,
    /// in order. Print has no Tool tab (`DockTab::of`), and nothing here.
    pub(super) fn tool_tab(&self, now: Workspace) -> Vec<Block<'_>> {
        let mut blocks: Vec<Block<'_>> = Vec::new();
        let panels = match now {
            // A shape baked into the body is a Sculpt brush, and how it
            // meets the surface is its setting there. Taking up the mask
            // or the cut leaves it held, and the tab is then the mask's or
            // the cut's, as the rail is (`rail_lit`). See `app/place.rs`.
            Workspace::Sculpt if self.holding_a_part() => {
                let mut panels = self.place_panels();
                panels.push(self.section(PanelSection::Workbench, || self.workbench_panel()));
                panels
            }
            Workspace::Sculpt => {
                blocks.extend(self.head_row());
                let mut panels = self.brush_panels();
                panels.extend([
                    self.section(PanelSection::Stroke, || self.stroke_panel()),
                    // See `app/radial.rs`.
                    self.section(PanelSection::Symmetry, || self.symmetry_panel()),
                    self.section(PanelSection::Pattern, || self.pattern_panel()),
                ]);
                panels.extend(self.mask_section());
                // Tries the brush in hand. See `app/workbench.rs`.
                panels.push(self.section(PanelSection::Workbench, || self.workbench_panel()));
                panels
            }
            // PLACE and MODELS while a part is in hand, and SYMMETRY last
            // always, which mirrors a part set down (`flips` in
            // `app/adding.rs`) and is the frame the gizmo carries. The
            // gizmo keeps no settings to show, and the revolve none but
            // the button that puts its axis up, which is on the Pick tab
            // (`Hani::library`): neither has a panel here.
            Workspace::Transform => {
                let mut panels = self.place_panels();
                // See `app/part_tool.rs`.
                panels.extend(self.part_sections());
                // See `app/radial.rs`.
                panels.push(self.section(PanelSection::Symmetry, || self.symmetry_panel()));
                panels
            }
            Workspace::Paint => {
                blocks.extend(self.head_row());
                // PAINT IN HAND first (issue 270, piece 4), with the mask in
                // hand too: *Coat the body* honours the mask, so a mask
                // drawn and then a coat is one way of working (the review
                // of pull request 354). TOUCH is the brush's alone, as the
                // head row is. See `app/painting.rs` and `app/paints.rs`.
                let mut panels =
                    vec![self.section(PanelSection::PaintInHand, || self.paint_in_hand())];
                if self.tool != Tool::Mask {
                    panels.push(self.touch_block());
                }
                panels.extend(self.brush_panels());
                panels.extend([
                    self.section(PanelSection::Stroke, || self.stroke_panel()),
                    // See `app/radial.rs`.
                    self.section(PanelSection::Symmetry, || self.symmetry_panel()),
                    // The pattern stencils what the paint brush lays
                    // (`paint/stroke.rs`, `paint/catch.rs`); the airbrush,
                    // a Fill and a decal pass it by, as Move does.
                    self.section(PanelSection::Pattern, || self.pattern_panel()),
                ]);
                panels.extend(self.mask_section());
                panels
            }
            Workspace::Print => Vec::new(),
        };
        blocks.extend(panels.into_iter().map(Block::Panel));
        blocks
    }

    /// Whether the Tool tab is the brush's, with SIZE, FALLOFF, STROKE and
    /// PATTERN: Sculpt's, unless a part is held, and Paint's. The arms of
    /// [`Hani::tool_tab`], asked by [`Hani::takes`] for what the dock draws.
    pub(super) fn brush_docked(&self) -> bool {
        match self.desk.now {
            Workspace::Sculpt => !self.holding_a_part(),
            Workspace::Paint => true,
            Workspace::Transform | Workspace::Print => false,
        }
    }

    /// Whether the brush in hand is one on the field, whose profile, amounts
    /// and tip are its own: Sculpt's tool, and neither the paint brush nor
    /// Move.
    pub(super) fn field_brush(&self) -> bool {
        self.tool == Tool::Sculpt && !matches!(self.brush.kind, BrushKind::Paint | BrushKind::Move)
    }

    /// Save, Save as new and Revert, or the name to keep a new brush under:
    /// the one block of the tab that does not fold. See `app/keeping.rs`.
    fn head_row(&self) -> Option<Block<'_>> {
        self.keeping_bar().map(Block::Control)
    }

    /// What BRUSH was, in the panels it was split into: SIZE and FALLOFF
    /// always, EFFECT and TIP for a brush whose make-up is in hand, greyed
    /// where the tool in hand does not read it ([`Hani::takes`]).
    fn brush_panels(&self) -> Vec<Panel<'_>> {
        let mut panels = vec![self.size_section(), self.falloff_section()];
        let effect = self.takes().effect.on.dock.drawn();
        if let (Some(actions), Some(greyed)) = (self.made_of_in_hand(), effect) {
            panels.push(
                self.section(PanelSection::Effect, move || self.amounts_panel(actions, greyed)),
            );
            panels.push(self.section(PanelSection::Tip, move || self.tip_controls(greyed)));
        }
        panels
    }

    /// SIZE: how big the tool in hand is and how strongly it works, under
    /// a heading that names it.
    pub(super) fn size_section(&self) -> Panel<'_> {
        let in_hand = text(match self.tool {
            Tool::Mask => "Mask".to_string(),
            _ => self.live_brush_name(),
        })
        .size(theme::LABEL_SIZE)
        .color(theme::TEXT_DIM);
        // The heading's hover line is in `app/help.rs`.
        self.section_with(PanelSection::Size, Some(in_hand.into()), move || {
            // Each drawn as `Hani::takes` says of the dock (issue 443).
            let takes = self.takes();
            let radius = takes.radius.number.on.dock;
            let mut block = column![].push(self.radius_number(false, radius)).spacing(theme::S3);
            // A painter's brush sizes, greyed with the radius. See
            // `app/airbrush.rs`.
            if let Some(greyed) = takes.radius.sizes.dock.drawn() {
                block = block.push(self.paint_sizes(self.greyed_why(greyed, Greyable::Radius)));
            }
            block = block.push(self.weight_number(false, takes.weight.number.on.dock));
            let scale = takes.scale_with_model.on.dock;
            let checkbox =
                iced::widget::checkbox(self.settings.get(&crate::settings::DYNAMIC_RADIUS))
                    .label("scale with model")
                    .style(theme::tick)
                    .text_size(theme::LABEL_SIZE);
            block
                .push(match scale.drawn() {
                    None => None,
                    Some(true) => Some(crate::ui::tip_greyed(
                        checkbox,
                        SCALE_WITH_MODEL_TIP,
                        self.why_greyed(Greyable::Radius),
                    )),
                    Some(false) => Some(crate::ui::tip(
                        checkbox
                            .on_toggle(|value| Message::Brush(BrushMessage::DynamicRadius(value))),
                        SCALE_WITH_MODEL_TIP,
                    )),
                })
                .into()
        })
    }

    /// FALLOFF: the edge drawn, as a cross-section from rim to rim (the
    /// weight a stamp gives at each distance from its middle; see
    /// `curve.rs` and issue 78), and what shapes it.
    fn falloff_section(&self) -> Panel<'_> {
        self.section(PanelSection::Falloff, move || {
            let falloff = self.takes().falloff;
            let on = falloff.on.dock;
            let profile = self.profile_in_hand();
            let edge = crate::curve::curve(crate::curve::cross_section(move |distance| {
                profile.weight(distance)
            }));
            let block = column![edge].spacing(theme::S3);
            match falloff.offers {
                Edge::Profile => block.push(on.drawn().map(|greyed| self.profile_row(greyed))),
                Edge::Curves => block.push(self.falloff_choice(Edge::Curves, on)),
            }
            .into()
        })
    }

    /// MASK, while the mask is in hand: the card's controls but SHOW MASK.
    fn mask_section(&self) -> Option<Panel<'_>> {
        (self.tool == Tool::Mask)
            .then(|| self.section_of(PanelSection::Mask, theme::S1, || self.mask_controls(false)))
    }
}
