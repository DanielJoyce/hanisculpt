// SPDX-License-Identifier: AGPL-3.0-only

//! Part (issue 270, piece 3c): Transform's tool that parts a body, and
//! never takes any of it away.
//!
//! Until this piece the cut did two jobs, told apart by the workspace it
//! was in and by Alt: in Sculpt it carved, or proposed a ring; in Print it
//! parted along a line, with keys. Each job has one home now:
//!
//! - **Cut**, Sculpt's ([`super::Tool::Cut`]): the line, curve or loop that
//!   takes material away, Ctrl to mask. It never parts, and never reads a
//!   drag as a ring.
//! - **Part**, Transform's ([`super::Tool::Part`]), here: the ring
//!   (`app/ring_cut.rs`), with *Split in two*, *Part with pegs*, its
//!   handles, *See-through*, the bend and *Flat*; or a straight line that
//!   parts the body in two with keys where the cut is wide enough
//!   (`Hani::part_along`). C arms it in Transform, through
//!   [`crate::app::Workspace::key_in`].
//!
//! Which a drag does is read from the tool in hand alone: `parting_cut()`,
//! which asked the workspace and Alt, is gone, and so is its Alt arm,
//! which no road reached once Print's rail was Measure alone. The
//! workspace is asked once, by [`crate::app::Workspace::holds`], when a tool is
//! taken up: Cut only in Sculpt, Part only in Transform.
//!
//! On the Tool tab, while Part is in hand, **PART** holds what the bar over
//! the view holds, built by the same function (`Hani::ring_cut_controls`),
//! and **PARTING KEY** the key a parting uses, with the fit test: what was
//! PARTING KEYS on Print's Export tab. Its numbers, which keep a draft,
//! are here alone and not on the bar (issue 348).

use crate::ui::Spec;
use iced::widget::{button, column, pick_list, text};
use iced::{Element, Length};

use super::folds::Panel;
use super::{Hani, Tool};
use crate::app::{FitTestMessage, PanelSection};
use crate::message::Message;
use crate::theme;

/// How wide a key is, how far it goes in and how loosely it fits.
pub(super) const KEY_RADIUS_SPEC: Spec = Spec::millimetres(0.5..=6.0);
pub(super) const KEY_DEPTH_SPEC: Spec = Spec::millimetres(0.5..=8.0);
pub(super) const KEY_CLEARANCE_SPEC: Spec = Spec::millimetres(0.0..=0.6);

/// What a left drag of the cut or of Part does when the button comes up,
/// settled at the press by the tool in hand then, and carried in the drag.
///
/// **Not read from the tool at the release.** A key pressed during the drag
/// can change the tool (W, C, M), and a release that asked the tool then
/// carved a body in Transform with Part's line: Part put down by W left
/// `Tool::Transform`, which is not Part, so the line went to the carving
/// cut (the review of pull request 352, H1). A ring's drag had the same
/// road, and its press was never let go.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum CutDrag {
    /// Sculpt's cut: what the line or loop cuts off goes, or is masked.
    Carve,
    /// Part's straight line: the body in two, keyed.
    Line,
    /// Part's ring: a cut proposed (`app/ring_cut.rs`).
    Ring,
    /// The mask's shapes: what the line or loop takes is masked, or
    /// unmasked (`app/sketch_mask.rs`). Begun by the mask with a shape
    /// chosen on its strip, and never by [`Hani::cut_drag`].
    Mask,
    /// The revolve's profile: spun round the axis into a body
    /// (`app/revolve.rs`). Begun while the revolve is armed, and never by
    /// [`Hani::cut_drag`].
    Revolve,
    /// A brush's stroke laid along a line (`app/sketch_stroke.rs`). Begun
    /// in Sculpt or Paint with a shape chosen on the brush's Stroke strip,
    /// and never by [`Hani::cut_drag`].
    Stroke,
}

/// One setting of the key a parting puts between two parts: one message with
/// a payload, so that four controls are four values of one thing and not four
/// entries in the message table. Settings of the application and not of the
/// document: the clearance in particular belongs to the printer.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum KeySetting {
    Kind(hani_core::part::KeyKind),
    /// Radius at the cut face, in millimetres.
    Radius(f32),
    /// How far it reaches into the second part, in millimetres.
    Depth(f32),
    /// The gap left per side, in millimetres.
    Clearance(f32),
    /// Round or square.
    Shape(hani_core::part::KeyShape),
}

impl Hani {
    /// Clamped on arrival to the sliders' own ranges, so a value from
    /// anywhere else cannot ask the engine for a key of no size.
    pub(super) fn key_setting_changed(&mut self, setting: KeySetting) {
        match setting {
            KeySetting::Kind(kind) => self.key_spec.kind = kind,
            KeySetting::Radius(mm) => self.key_spec.radius_mm = KEY_RADIUS_SPEC.held(mm),
            KeySetting::Depth(mm) => self.key_spec.depth_mm = KEY_DEPTH_SPEC.held(mm),
            KeySetting::Clearance(mm) => {
                self.key_spec.clearance_mm = KEY_CLEARANCE_SPEC.held(mm);
            }
            KeySetting::Shape(shape) => self.key_spec.shape = shape,
        }
        // A ring cut's pegs are planned when it is proposed: planned
        // again, so the change shows. See `app/ring_cut.rs`.
        self.replan_ring_keys();
    }

    /// What a press of the cut or of Part begins.
    pub(super) fn cut_drag(&self) -> CutDrag {
        match self.tool {
            Tool::Part if self.rings() => CutDrag::Ring,
            Tool::Part => CutDrag::Line,
            _ => CutDrag::Carve,
        }
    }
}

impl Hani {
    /// PART and PARTING KEY, while Part is in hand, and nothing otherwise.
    pub(super) fn part_sections(&self) -> Vec<Panel<'_>> {
        if self.tool != Tool::Part {
            return Vec::new();
        }
        vec![
            self.section_of(PanelSection::Part, theme::S2, || self.ring_cut_controls(false)),
            self.section(PanelSection::PartingKey, || self.parting_keys()),
        ]
    }

    /// Part put down once it has parted, one shot as the cut is: the
    /// gizmo is lit again in its place, which `update_once` arms on the
    /// active body after the message, writing nothing on the status line.
    /// Put down to the brush instead, as the cut is, the workspace took
    /// the gizmo up again by its rail button (`keep_to_the_mode`), and its
    /// hint was written over what the parting said: issue 327's fault, as
    /// a parting in Print met it.
    ///
    /// Only if Part is still in hand: a key pressed during the line's drag
    /// that took another tool up is not undone by the release, which parts
    /// because the press began a parting (`CutDrag`).
    pub(super) fn put_part_down(&mut self) {
        if self.tool == Tool::Part {
            self.tool = Tool::Transform;
        }
    }

    /// What the status line says when Part is taken up, by the way it
    /// reads a drag.
    pub(super) fn part_armed_status(&self) -> &'static str {
        if self.rings() {
            "part armed: drag a ring round the part, then Split in two or Part with pegs"
        } else {
            "part armed: drag a straight line across the body to part it in two"
        }
    }

    /// The key a parting uses: a property of the print, for the clearance
    /// is the printer's and a pin or a magnet is a decision about how the
    /// printed parts go together. Its heading's hover line says how a
    /// parting is made (`app/help.rs`). Moved from Print's Export tab.
    fn parting_keys(&self) -> Element<'_, Message> {
        let key = self.key_spec;
        column![
            pick_list(hani_core::part::KeyKind::ALL, Some(key.kind), |kind| {
                Message::KeySettingChanged(KeySetting::Kind(kind))
            })
            .text_size(theme::LABEL_SIZE)
            .width(Length::Fill),
            crate::ui::segmented_tips(
                hani_core::part::KeyShape::ALL.map(|shape| (
                    shape,
                    shape.label(),
                    super::tips::key_shape(shape)
                )),
                key.shape,
                |shape| Message::KeySettingChanged(KeySetting::Shape(shape)),
            ),
            crate::ui::number(
                &self.drafts,
                "key.radius",
                "Radius",
                key.radius_mm,
                KEY_RADIUS_SPEC,
                |mm| { Message::KeySettingChanged(KeySetting::Radius(mm)) }
            ),
            crate::ui::number(
                &self.drafts,
                "key.depth",
                "Depth",
                key.depth_mm,
                KEY_DEPTH_SPEC,
                |mm| { Message::KeySettingChanged(KeySetting::Depth(mm)) }
            ),
            // The one that belongs to the machine. About 0.2 for filament and
            // under 0.1 for resin; a test print is the only real answer.
            crate::ui::number(
                &self.drafts,
                "key.clearance",
                "Clearance a side",
                key.clearance_mm,
                KEY_CLEARANCE_SPEC,
                |mm| { Message::KeySettingChanged(KeySetting::Clearance(mm)) }
            ),
            // The real answer: a plate of sockets at six clearances and a
            // peg, to print and try. See `app/fit_test.rs`.
            crate::ui::tip(
                button(text("Print a fit test\u{2026}").size(theme::LABEL_SIZE))
                    .style(theme::tool_button)
                    .on_press(Message::FitTest(FitTestMessage::Requested)),
                "A plate of sockets at six clearances and a peg to try them",
            ),
        ]
        .spacing(theme::S1)
        .into()
    }
}

#[cfg(test)]
mod tests;
