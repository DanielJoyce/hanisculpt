// SPDX-License-Identifier: AGPL-3.0-only

//! Shift smooths, and what a stroke is is taken at its press (issues 570,
//! 576 and 601).
//!
//! Shift, or a pen's button set to smooth (`Hani::smooth_held`), makes a
//! stroke of the brush the Smooth brush at its own strength
//! (`Hani::effective_brush`), and a stroke of the mask its Blur
//! (`Hani::mask_op`). Over an insert, a cable or the stamp in Sculpt it
//! smooths in place of setting the thing down. The maintainer, 2026-12-20:
//! "Shift should switch to the smooth brush in sculpt while active."
//!
//! In Paint it blends paint and never touches the shape (issue 575). The
//! maintainer, 2026-12-21: "Smooth in paint should be blend instead. I mean
//! you can still call it smooth but it should blend." There a stroke under
//! Shift is the Smooth touch of the paint brush
//! ([`hani_core::paint::smooth`]) at the touch's own strength, whatever
//! touch is picked. [`Hani::stroke_touch`] is the touch a stroke lays with,
//! and what a paint stroke does asks that and not the touch picked. The paint
//! brush taken up in Sculpt is one of Sculpt's: Shift smooths the shape
//! there.
//!
//! A stroke is what it began as. Whether it smooths is taken at its press,
//! carried in its drag (`Begun`, in `DragKind::Sculpt` and the sketch's
//! `DragKind::Cutting`) and held until the button comes up: Shift going
//! down in the middle of a stroke of Draw does not make it a smoothing, and
//! let go in the middle of a smoothing does not make it Draw again. The
//! maintainer, 2026-12-21: "In general shift should be disabled while in a
//! stroke." Which way it goes is taken with it, from Ctrl, Alt, the pen's
//! Invert and its eraser: the maintainer, 2026-12-29, of Ctrl and Alt:
//! "same for shift". Carried in the drag, the choice goes with it, by
//! whatever road the drag ends.
//!
//! A line drawn on the Stroke strip or the mask's strip that applies at its
//! release (Edit off: a Line, Freehand, the mask's shapes) is laid with
//! what its drag began as: the key is read at the press of the gesture
//! that ends in the Apply. An Apply that is a press of its own (the button,
//! Enter, the closing click of a Polyline or a Curve, Edit on) reads the
//! keys at that press, even with a knot of the sketch held. Which it is,
//! `Hani::sketch_event` is told by its caller, and passes on as a `Begun`:
//! the Apply asks no drag. What a cut does with Ctrl held is another
//! question, a selection in place of a cut, read at its Apply
//! (`app/cutting.rs`). While a line's drag is held, the ring and the bar
//! show what its release would apply; while a knot's is, whose release
//! applies nothing, what an Apply now would.
//!
//! Here is the rule, once: [`Hani::smoothing`], [`Hani::smooths_over`],
//! [`Hani::mask_op`] and [`Hani::stroke_direction`], each the stroke's while
//! one is under way and the keys' otherwise. They are asked by the press
//! (`Hani::sculpt_to`), the brush a stroke runs with, what the tool in hand
//! reads (`Hani::tool_in_hand`, and through it
//! the bar, the Space card, the ring, the S and U drags and the brackets),
//! and the prompts. The Tool tab stays the tool in hand's, as it stays
//! Draw's under Shift.
//!
//! Over something to set down, in Sculpt only: in Transform's Place a part
//! in hand is set down whatever keys are held, as before, and Shift begins
//! nothing else there ([`Hani::begun_now`]). In Paint nothing of the kind
//! is ever in hand (`Hani::keep_to_the_mode`).

use super::picture_in_hand::Bench;
use super::{DragKind, Hani, Tool};
use crate::app::{PaintTouch, PenButtonMessage, Workspace};
use crate::message::{Message, PointerEvent};
use hani_core::{BrushDirection, MaskOp};

/// What a stroke is by the keys and the pen, taken at its press and held to
/// its release.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Begun {
    pub(super) smooths: Smooths,
    /// The other way about, for what has one: carve, erase, unmask.
    pub(super) inverted: bool,
}

/// Whether a stroke smooths.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Smooths {
    /// Nothing that smooths was held: the tool in hand, as it is.
    No,
    /// Shift or the pen's Smooth was held: the Smooth brush, in Paint the
    /// Smooth touch, or for the mask its Blur.
    Yes,
    /// Held over an insert, a cable or the stamp in Sculpt: a smoothing,
    /// and nothing in hand set down.
    Over,
}

impl Begun {
    /// What a stroke of the mask begun so does. Shift outranks the
    /// direction, as on the field: Smooth there whatever is inverted, Blur
    /// here.
    pub(super) fn mask_op(self) -> MaskOp {
        match (self.smooths, self.inverted) {
            (Smooths::Yes | Smooths::Over, _) => MaskOp::Blur,
            (Smooths::No, true) => MaskOp::Lower,
            (Smooths::No, false) => MaskOp::Raise,
        }
    }
}

impl Hani {
    /// What a press now would begin: asked of the keys and the pen's
    /// buttons, and of what is in hand.
    ///
    /// The two inverts combine rather than override: a modifier held while
    /// using the eraser gives back the additive brush, as every drawing
    /// application has it. The modifiers do not (`Hani::inverting`).
    pub(super) fn begun_now(&self) -> Begun {
        Begun { smooths: self.smooths_now(), inverted: self.inverting() != self.eraser_in_use() }
    }

    /// Whether a press now would smooth. An insert, a cable or the stamp in
    /// hand outside Sculpt is set down whatever is held (`Hani::sculpt_to`),
    /// so there nothing smooths and nothing says it does.
    fn smooths_now(&self) -> Smooths {
        if !self.smooth_held() {
            Smooths::No
        } else if !self.sets_down_in_hand() {
            Smooths::Yes
        } else if self.desk.now == Workspace::Sculpt {
            Smooths::Over
        } else {
            Smooths::No
        }
    }

    /// What the stroke or the sketch's drag under way began as, if one is.
    /// None while a knot of a sketch up in Edit is dragged: the Apply is
    /// still to come, and reads the keys at its own press (issue 609).
    fn begun(&self) -> Option<Begun> {
        match self.drag?.kind {
            DragKind::Cutting(..) if self.sketch.sketcher.editing() => None,
            DragKind::Sculpt(_, begun) | DragKind::Cutting(_, begun) | DragKind::Masking(begun) => {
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
        self.begun_or_now().smooths != Smooths::No
    }

    /// Whether a stroke of Sculpt smooths in place of the insert, cable or
    /// stamp in hand: the stroke under way's, taken at its press; with none,
    /// whether a press now would. False with nothing of the kind in hand,
    /// where Shift smooths by `Hani::effective_brush` alone.
    pub(super) fn smooths_over(&self) -> bool {
        self.begun_or_now().smooths == Smooths::Over
    }

    /// Which way a stroke of the brush goes: the stroke under way's, taken
    /// at its press; with none, a press now's.
    pub(super) fn stroke_direction(&self) -> BrushDirection {
        match self.drag.map(|drag| drag.kind) {
            Some(DragKind::Sculpt(direction, _)) => direction,
            _ => self.direction_begun(self.begun_or_now()),
        }
    }

    /// Which way a stroke of the brush in hand begun as `begun` goes. Some
    /// brushes have no opposite, and one of those goes the one way there is,
    /// its ring with it.
    pub(super) fn direction_begun(&self, begun: Begun) -> BrushDirection {
        if begun.inverted && self.turns_round(begun) {
            BrushDirection::Subtract
        } else {
            BrushDirection::Add
        }
    }

    /// Whether a stroke begun as `begun` has an opposite. The brush in hand
    /// by what it is made of, and not by the classic brush it goes by: a
    /// pinch that also smooths goes by Pinch and has none (issue 440). An
    /// insert, a cable and the stamp have one whatever brush is under them,
    /// and a smoothing of the shape has none whatever brush it is held over.
    fn turns_round(&self, begun: Begun) -> bool {
        if self.bench() == Bench::Painting {
            return self.brush.kind.is_directional();
        }
        if begun.smooths != Smooths::No {
            return false;
        }
        self.inserting()
            || self.stamping()
            || match self.studio.custom {
                Some(actions) => actions.is_directional(),
                None => self.brush.kind.is_directional(),
            }
    }

    /// What a stroke of the mask does: raise, lower or blur. The stroke
    /// under way's, taken at its press; with none, a press now's.
    ///
    /// Not [`Hani::stroke_direction`]'s, which asks whether the brush has an
    /// opposite: Smooth, Flatten and Move have none, and with one of them
    /// in hand Ctrl would mask in place of unmasking.
    pub(super) fn mask_op(&self) -> MaskOp {
        self.begun_or_now().mask_op()
    }

    /// Whether a stroke in Paint blends paint because Shift was held at its
    /// press; with none under way, whether a press now would. No stroke
    /// under Shift there changes the shape.
    pub(super) fn blends_by_shift(&self) -> bool {
        self.tool == Tool::Sculpt && self.bench() == Bench::Painting && self.smoothing()
    }

    /// The touch a stroke of the paint brush lays with: Smooth where Shift
    /// makes it one, or the touch picked. What a stroke does asks this;
    /// `catch.kind` is what the panel shows picked, which Shift leaves
    /// alone.
    pub(super) fn stroke_touch(&self) -> PaintTouch {
        if self.blends_by_shift() { PaintTouch::Smooth } else { self.catch.kind }
    }

    /// Whether the pointer's moves kept for the frame (`Hani::pointer_in`)
    /// go on waiting for it past `message`: a move, and, while a stroke of
    /// Sculpt or the mask is under way, the keys changing or a button of the
    /// pen set to Smooth or Invert pressed or let go. That stroke reads
    /// neither until its release, and handling its moves early, in two lots
    /// where the frame would have made one, lays a different stroke. Any
    /// other button of the pen may run an action, so the moves are handled
    /// first.
    pub(super) fn moves_wait_for(&self, message: &Message) -> bool {
        let stroking = self.drag.is_some_and(|drag| drag.kind.is_a_stroke());
        match message {
            Message::Pointer(PointerEvent::Moved { .. }) => true,
            Message::Pointer(PointerEvent::Modifiers { .. }) => stroking,
            Message::PenButton(PenButtonMessage::Pressed(button, _)) => {
                stroking && self.pen_button_is_a_key(*button)
            }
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
mod in_paint_tests;
#[cfg(test)]
mod tests;
