// SPDX-License-Identifier: AGPL-3.0-only

//! Shift smooths, and what a stroke is is taken at its press (issues 570
//! and 576).
//!
//! Shift, or a pen's button set to smooth (`Hani::smooth_held`), makes a
//! stroke of Sculpt the Smooth brush at its own strength
//! (`Hani::effective_brush`), and a stroke of the mask its Blur
//! (`Hani::mask_op`). Over an insert, a cable or the stamp in Sculpt it
//! smooths in place of setting the thing down. The maintainer, 2026-12-20:
//! "Shift should switch to the smooth brush in sculpt while active."
//!
//! A stroke is what it began as. Whether it smooths is taken at its press,
//! carried in its drag (`Begun`, in `DragKind::Sculpt`, `DragKind::Masking`
//! and the sketch's `DragKind::Cutting`) and held until the button comes
//! up: Shift going
//! down in the middle of a stroke of Draw does not make it a smoothing, and
//! let go in the middle of a smoothing does not make it Draw again. The
//! maintainer, 2026-12-21: "In general shift should be disabled while in a
//! stroke." Carried in the drag, the choice goes with it, by whatever road
//! the drag ends.
//!
//! A line drawn on the Stroke strip or the mask's strip that applies at its
//! release (Edit off: a Line, Freehand, the mask's shapes) is laid with
//! what its drag began as: the key is read at the press of the gesture
//! that ends in the Apply. An Apply that is a press of its own (the button,
//! Enter, the closing click of a Polyline or a Curve, Edit on) reads the
//! keys at that press, even with a knot of the sketch held. Which it is,
//! `Hani::sketch_event` is told by its caller, and passes on as a `Begun`:
//! the Apply asks no drag. While the sketch's drag is held, the ring and
//! the bar show what its release would apply.
//!
//! Here is the rule, once: [`Hani::smoothing`] and [`Hani::smooths_over`],
//! each the stroke's while one is under way and the keys' otherwise. They
//! are asked by the press (`Hani::sculpt_to`), the brush a stroke runs
//! with, what the tool in hand reads (`Hani::tool_in_hand`, and through it
//! the bar, the Space card, the ring, the S and U drags and the brackets),
//! the prompts and the release (`Hani::release_the_press`). The Tool tab
//! stays the tool in hand's, as it stays Draw's under Shift.
//!
//! In Sculpt only: in Transform's Place a part in hand is set down whatever
//! keys are held, as before, and Shift begins nothing else there
//! ([`Hani::begun_now`]).

use super::{DragKind, Hani, Tool};
use crate::message::{Message, PointerEvent, Workspace};

/// Whether a stroke smooths, taken at its press and held to its release.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Begun {
    /// Nothing that smooths was held: the tool in hand, as it is.
    AsItIs,
    /// Shift or the pen's Smooth was held: the Smooth brush, or for the
    /// mask its Blur.
    Smooths,
    /// Held over an insert, a cable or the stamp in Sculpt: a smoothing,
    /// and nothing in hand set down.
    SmoothsOver,
}

impl Hani {
    /// What a press now would begin: asked of the keys and the pen's
    /// buttons, and of what is in hand. An insert, a cable or the stamp in
    /// hand outside Sculpt is set down whatever is held (`Hani::sculpt_to`),
    /// so there nothing smooths and nothing says it does.
    pub(super) fn begun_now(&self) -> Begun {
        if !self.smooth_held() {
            Begun::AsItIs
        } else if !self.sets_down_in_hand() {
            Begun::Smooths
        } else if self.desk.now == Workspace::Sculpt {
            Begun::SmoothsOver
        } else {
            Begun::AsItIs
        }
    }

    /// What the stroke or the sketch's drag under way began as, if one is.
    fn begun(&self) -> Option<Begun> {
        match self.drag?.kind {
            DragKind::Sculpt(_, begun) | DragKind::Masking(begun) | DragKind::Cutting(_, begun) => {
                Some(begun)
            }
            _ => None,
        }
    }

    /// What the drag under way began as; with none, what a press now would
    /// begin.
    pub(super) fn begun_or_now(&self) -> Begun {
        self.begun().unwrap_or_else(|| self.begun_now())
    }

    /// Whether a stroke smooths: the stroke under way's, taken at its
    /// press; with none, whether a press now would.
    pub(super) fn smoothing(&self) -> bool {
        self.begun_or_now() != Begun::AsItIs
    }

    /// Whether a stroke of Sculpt smooths in place of the insert, cable or
    /// stamp in hand: the stroke under way's, taken at its press; with none,
    /// whether a press now would. False with nothing of the kind in hand,
    /// where Shift smooths by `Hani::effective_brush` alone.
    pub(super) fn smooths_over(&self) -> bool {
        self.begun_or_now() == Begun::SmoothsOver
    }

    /// At the press of a stroke that smooths over what is in hand: stop
    /// drawing the preview of an insert's press that an earlier drag left
    /// behind. At a press any press still held is stale, left by a drag that
    /// ended without its release (a number key, a new document, a card
    /// opened over it). The press itself is let go at the release
    /// (`Hani::release_the_press`).
    pub(super) fn drop_a_stale_preview(&mut self) {
        if self.smooths_over() && !self.inserts.preview.is_empty() {
            self.inserts.preview.clear();
            self.refresh_overlay();
        }
    }

    /// What the release of a drag of Sculpt or of the mask does with an
    /// insert's press: sets down what it holds (`Hani::add_released`),
    /// unless the drag smoothed over it. A smoothing sets nothing down and
    /// lets go of whatever press another drag left behind, by whatever road
    /// that drag ended. Its stroke was closed on that road, so nothing is
    /// put back.
    pub(super) fn release_the_press(&mut self) {
        if self.smooths_over() {
            self.let_go_of_the_press();
        } else {
            self.add_released();
        }
    }

    /// Whether the pointer's moves kept for the frame (`Hani::pointer_in`)
    /// go on waiting for it past `message`: a move, and, while a stroke of
    /// Sculpt is under way, the keys changing or a button of the pen set to
    /// Smooth or Invert pressed or let go. That stroke reads neither until
    /// its release, and handling its moves early, in two lots where the
    /// frame would have made one, lays a different stroke. Any other button
    /// of the pen may run an action, so the moves are handled first.
    pub(super) fn moves_wait_for(&self, message: &Message) -> bool {
        let stroking = self.drag.is_some_and(|drag| matches!(drag.kind, DragKind::Sculpt(..)));
        match message {
            Message::Pointer(PointerEvent::Moved { .. }) => true,
            Message::Pointer(PointerEvent::Modifiers { .. }) => stroking,
            Message::PenButton(button, _) => stroking && self.pen_button_is_a_key(*button),
            _ => false,
        }
    }

    /// An insert, a cable or the stamp in hand: what a press of Sculpt sets
    /// down, in Sculpt unless Shift is held.
    fn sets_down_in_hand(&self) -> bool {
        self.tool == Tool::Sculpt && (self.inserting() || self.stamping())
    }
}

#[cfg(test)]
mod at_the_press_tests;
#[cfg(test)]
mod tests;
