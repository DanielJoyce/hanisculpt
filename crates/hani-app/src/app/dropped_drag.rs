// SPDX-License-Identifier: AGPL-3.0-only

//! How a drag ends: with its button let go, or without (issues 583, 584
//! and 609).
//!
//! A drag is over when its button comes up. It is also over when something
//! takes it out of the hand first: another button's press, a brush or a
//! tool chosen by a key, another workspace, a sculpt opened, a card that
//! takes the pointer. Each of those once ended it in its own way, or let
//! it run on, and each forgot something: a stroke left open and its work
//! in no undo entry, a shape's press left for the next drag to set down,
//! its preview left on the screen.
//!
//! [`Hani::end_the_drag`] is the one end of a drag, in each of its ways
//! ([`Ending`]). It matches every kind and names each, so a new kind has to
//! say what becomes of it.
//!
//! # What becomes of a drag taken from the hand
//!
//! * **A stroke** of the brush, the mask, the paint, a stamp or a smoothing
//!   ends as letting go ends it: what was seen on the model is kept, and is
//!   one undo entry.
//! * **A shape or a cable being dragged out** is given up: the body is as
//!   it was, with no press and no preview left (`Hani::give_up_the_insert`).
//! * **A line half drawn** is dropped and applies nothing; the points a
//!   Polyline has, and a sketch up in Edit, stay (`Sketcher::let_go`).
//! * **A ring half drawn** is dropped, and one proposed stays
//!   (`Hani::ring_let_go`).
//! * **The gizmo's handle** is let go where it was dragged to.
//! * A turn, a pan and a size being dragged are where they are.
//!
//! Escape abandons what it finds in the hand, which is not the same: the
//! gizmo goes back to where it stood at the press, as it does at a second
//! button's, and the line goes with its points
//! ([`Hani::abandon_a_line_in_hand`]).
//!
//! # Out of the window
//!
//! One rule for every drag (issue 398). While a button is down the system
//! goes on telling the window where the pointer is when it is outside it, and
//! tells it of the release: the drag goes on out there, and ends where it is
//! let go. The system may stop telling it: another window took the pointer,
//! the desktop was changed. Then the drag holds at the last place the pointer
//! was seen. What comes next says which it was:
//!
//! * a move: the window hears the pointer still, and the drag goes on;
//! * the pointer coming in at the window's edge, with nothing heard of it
//!   since it left ([`Hani::a_release_unheard`]): a release out there was
//!   not heard either, and the drag ended where it was last seen, as letting
//!   go there ends it.
//!
//! No toolkit says whether a button is down as the pointer comes in, so one
//! held through all of that ends its drag too: the other mistake is a brush
//! that sculpts with no button down.
//!
//! # Who asks
//!
//! The doors everything goes through, and no road by its own name:
//!
//! * **every message**, before it is acted on: a stroke ends unless the
//!   message's class lets it go on ([`lets_a_stroke_go_on`]);
//! * **every message**, after it: any drag ends once a card has the
//!   pointer, for its moves and its release are then the card's
//!   ([`Hani::end_a_drag_under_a_card`]);
//! * **every press** of the viewport (`Hani::on_pointer`): one button is
//!   the drag's, and a press while a drag is held is another button's, or
//!   the same one's after a release that was never heard;
//! * **a document put aside** or the window closed (`Hani::end_gestures`),
//!   **a workspace entered** (`Hani::workspace_entered`) and **the lens
//!   thrown** (`Hani::project`), which are also reached with no message;
//! * **undo and redo**, which a button of the puck or the pen reaches past
//!   the messages' guards ([`Hani::settled_for_a_history_step`]). A shape or
//!   a cable in hand is the step taken back, and the history is not touched.
//!
//! The release that arrives after any of these finds no drag, and does
//! nothing.

use super::part_tool::CutDrag;
use super::status::Status;
use super::{DragKind, Hani};
use crate::message::{Message, PointerButton, PointerEvent};

/// How a drag ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Ending {
    /// Its button came up.
    Released,
    /// Something else took it out of the hand.
    Dropped,
    /// The person gave it up: Escape, or a second button on the gizmo.
    Abandoned,
}

/// Whether a stroke of the brush or of the mask goes on past `message`: the
/// pointer, the frame, an answer nobody is waiting on, and what a hand does
/// in the middle of a stroke (`Class::InAStroke`). Anything else
/// finds the stroke ended.
pub(super) fn lets_a_stroke_go_on(message: &Message) -> bool {
    message.class().lets_a_stroke_go_on()
}

impl DragKind {
    /// Whether this drag writes the model as it goes, with an undo record
    /// open to its end.
    pub(super) fn is_a_stroke(self) -> bool {
        match self {
            Self::Sculpt(..) | Self::Masking(_) => true,
            Self::Orbit
            | Self::Pan
            | Self::Sizing
            | Self::Cutting(..)
            | Self::Selecting
            | Self::Transforming(_)
            | Self::Refused => false,
        }
    }

    /// Whether this drag is measured through the camera it began under, and
    /// cannot go on through another projection. The camera's own drags can,
    /// and the gizmo's is pinned again (`Hani::publish_camera`).
    fn is_drawn_through_the_lens(self) -> bool {
        match self {
            Self::Sculpt(..) | Self::Masking(_) | Self::Sizing | Self::Cutting(..) => true,
            Self::Orbit | Self::Pan | Self::Selecting | Self::Transforming(_) | Self::Refused => {
                false
            }
        }
    }
}

impl Hani {
    /// The drag in hand is over. Does nothing with none.
    pub(super) fn end_the_drag(&mut self, how: Ending) {
        let Some(drag) = self.drag else {
            return;
        };
        let dropped = how != Ending::Released;
        match drag.kind {
            // A stamp and a smoothing hold no press of an insert, and are
            // strokes in either arm.
            DragKind::Sculpt(..) => {
                if dropped {
                    self.give_up_the_insert();
                } else {
                    // A cable's far end, or a body of its own.
                    self.add_released();
                }
                self.finish_the_stroke_now(dropped);
            }
            // One gesture is one entry, whichever of the two maps it wrote.
            DragKind::Masking(_) => self.finish_the_stroke_now(dropped),
            DragKind::Cutting(CutDrag::Ring, _) => {
                if dropped {
                    self.ring_let_go();
                } else {
                    self.ring_released();
                }
            }
            // What the release does was recorded at the press, and whether
            // it smooths. See `app/sketching.rs`.
            DragKind::Cutting(
                what @ (CutDrag::Carve
                | CutDrag::Line
                | CutDrag::Mask
                | CutDrag::Revolve
                | CutDrag::Stroke),
                begun,
            ) => {
                if dropped {
                    self.sketch.sketcher.let_go();
                } else {
                    self.sketch_released(drag.origin, what, begun);
                }
            }
            // **The one place the field is rebuilt**, and it is the end of
            // the drag rather than its motion: a bake per frame would be
            // hundreds of trilinear passes for one gesture, and the preview
            // box is what stands in for the model in the meantime.
            //
            // Abandoned, there is nothing to bake: the field is still the
            // one of the press, and the placement goes back to it.
            DragKind::Transforming(_) => {
                let abandoned = how == Ending::Abandoned;
                if let Some(live) = &mut self.gizmo {
                    live.grabbed = None;
                    if abandoned {
                        live.placement = live.pinned;
                    }
                }
                if abandoned {
                    self.status = Status::told("cancelled the drag");
                } else {
                    self.rebake_gizmo();
                }
                self.refresh_gizmo();
            }
            // Nothing waits on the end of these. A right click opens
            // nothing: the tool's own controls are Space's, at the pointer
            // (issue 240, `app/at_pointer.rs`).
            DragKind::Orbit
            | DragKind::Pan
            | DragKind::Sizing
            | DragKind::Selecting
            | DragKind::Refused => {}
        }
        self.drag = None;
        self.refresh_overlay();
    }

    /// The stroke ended. What a stroke let go still owes is laid in the
    /// frames after it, which the stroke waits for; `now` is for a stroke
    /// that what comes next must find whole.
    fn finish_the_stroke_now(&mut self, now: bool) {
        self.finish_stroke();
        if now {
            self.finish_waiting_stamps();
            self.finish_owed_rows();
        }
    }

    /// End a stroke in hand, if that is what the drag is.
    pub(super) fn finish_a_stroke_in_hand(&mut self) {
        if self.drag.is_some_and(|drag| drag.kind.is_a_stroke()) {
            self.end_the_drag(Ending::Dropped);
        }
    }

    /// Before a step of the history, whoever asks for it: what is not yet
    /// an entry becomes one, so that the step is over the whole of what was
    /// done. A stroke in hand, stamps that wait, what the gizmo moved, and a
    /// drag of Radial copies.
    ///
    /// `false` when the step is already taken: a shape or a cable was being
    /// dragged out, and is given up. It was in no entry, so the entry on top
    /// is the stroke before it, which nobody asked to have back.
    #[must_use]
    pub(super) fn settled_for_a_history_step(&mut self) -> bool {
        let a_part_in_hand =
            self.drag.is_some_and(|drag| drag.kind.is_a_stroke()) && self.inserts.press.is_some();
        self.finish_a_stroke_in_hand();
        self.finish_waiting_stamps();
        self.disarm_gizmo(true);
        self.finish_symmetry_drag();
        // See `app/said.rs`.
        self.unsay();
        !a_part_in_hand
    }

    /// Give up a line, a sketch or a ring being drawn, by Escape or by the
    /// tool that owns it being put down. What was drawn before the drag is
    /// the caller's to drop.
    pub(super) fn abandon_a_line_in_hand(&mut self) {
        if self.drag.is_some_and(|drag| matches!(drag.kind, DragKind::Cutting(..))) {
            self.end_the_drag(Ending::Abandoned);
        }
    }

    /// End a drag measured through the camera, which is about to project
    /// another way. A sketch being drawn goes whole, the points it has
    /// already with it: they were taken through the projection that goes.
    pub(super) fn end_a_drag_through_the_lens(&mut self) {
        let Some(drag) = self.drag.filter(|drag| drag.kind.is_drawn_through_the_lens()) else {
            return;
        };
        self.end_the_drag(Ending::Dropped);
        if matches!(drag.kind, DragKind::Cutting(..)) {
            self.drop_the_sketch();
        }
    }

    /// `message`, or the release it stands for: the pointer coming into the
    /// window with a drag held and nothing heard of it since it left. See
    /// "Out of the window". Asked before anything reads the message, so that
    /// the drag ends through every guard a release goes through.
    ///
    /// The viewport's drag, a row's of the body list and the dock's handle
    /// alike. A finger's drag is not this pointer's.
    pub(super) fn a_release_unheard(&mut self, message: Message) -> Message {
        match message {
            Message::Pointer(PointerEvent::Left) => self.out_of_sight = true,
            Message::Pointer(PointerEvent::Entered) => {
                let unseen = std::mem::take(&mut self.out_of_sight) && !self.touches.any();
                let held = self.drag.map(|drag| drag.button).or_else(|| {
                    let other = self.row_drag.is_some() || self.dock_width.held();
                    other.then_some(PointerButton::Left)
                });
                if unseen && let Some(button) = held {
                    return Message::Pointer(PointerEvent::Released { button });
                }
            }
            // A key says nothing of where the pointer is.
            Message::Pointer(PointerEvent::Modifiers { .. }) => {}
            Message::Pointer(_) => self.out_of_sight = false,
            _ => {}
        }
        message
    }

    /// End any drag once a card has the pointer: `Hani::on_pointer` refuses
    /// the moves and the release that would have ended it.
    pub(super) fn end_a_drag_under_a_card(&mut self) {
        if self.modal_open() {
            self.end_the_drag(Ending::Dropped);
        }
    }
}

#[cfg(test)]
mod tests;
