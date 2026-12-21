// SPDX-License-Identifier: AGPL-3.0-only

//! Shift smooths over an insert and the stamp in Sculpt (issue 570).
//!
//! Shift, or a pen's button set to smooth (`Hani::smoothing`), makes every
//! stroke of Sculpt the Smooth brush at its own strength
//! (`Hani::effective_brush`). An insert, a cable or the stamp in hand took
//! the press before the brush was asked, so a Shift drag over one of them
//! set the thing down, or did nothing, and smoothed nothing. The
//! maintainer, 2026-12-20: "Shift should switch to the smooth brush in
//! sculpt while active."
//!
//! Here is the rule, once: [`Hani::smooths_over`]. The press asks it
//! (`Hani::sculpt_to`), and so do the brush a stamp runs with, what the
//! tool in hand reads (`Hani::tool_in_hand`, and through it the bar, the
//! Space card, the ring, the S and U drags and the brackets) and the
//! prompts, and the release (`Hani::sets_down_at_release`). The Tool tab
//! stays the tool in hand's, as it stays Draw's under Shift. In Sculpt only: in Transform's Place a part in hand is set down
//! whatever keys are held, as before.
//!
//! A gesture is what it began as. Shift going down in the middle of an
//! insert's drag does not make it a smoothing, and Shift let go in the
//! middle of a smoothing does not set the insert down: the answer is taken
//! at the press and held until the button comes up (`Over`).

use super::{DragKind, Hani, Tool};
use crate::message::Workspace;

/// What a drag of Sculpt begun with an insert or the stamp in hand is,
/// taken at its press.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Over {
    /// Shift was held: the drag smooths.
    Smooths,
    /// The insert or the stamp in hand, set down as it is.
    InHand,
}

impl Hani {
    /// Whether a stroke of Sculpt smooths in place of the insert, cable or
    /// stamp in hand: while a drag of Sculpt is down, what it began as;
    /// otherwise whether one would now. False with nothing of the kind in
    /// hand, where Shift smooths by `Hani::effective_brush` alone.
    pub(super) fn smooths_over(&self) -> bool {
        match self.begun_over() {
            Some(over) => over == Over::Smooths,
            None => self.would_smooth_over(),
        }
    }

    /// What the drag of Sculpt that is down began as, if it began with an
    /// insert or the stamp in hand.
    pub(super) fn begun_over(&self) -> Option<Over> {
        let sculpting =
            self.drag.as_ref().is_some_and(|drag| matches!(drag.kind, DragKind::Sculpt(_)));
        self.over.filter(|_| sculpting)
    }

    /// Take what a drag of Sculpt begins as, at its press: `None` with no
    /// insert or stamp in hand, so that Shift over every other brush is
    /// asked at each move as it always was.
    ///
    /// A drag taken as a smoothing stops drawing the preview of an insert's
    /// press that an earlier drag left behind: at a press any press still
    /// held is stale, left by a drag that ended without its release (a
    /// number key, a new document, a card opened over it). The press
    /// itself is let go at the release (`Hani::release_the_press`).
    pub(super) fn take_what_the_drag_is(&mut self) {
        self.over = self
            .over_in_hand()
            .then(|| if self.would_smooth_over() { Over::Smooths } else { Over::InHand });
        if std::env::var("MEND_OUT").as_deref() != Ok("preview") && self.over == Some(Over::Smooths) && !self.inserts.preview.is_empty() {
            self.inserts.preview.clear();
            self.refresh_overlay();
        }
    }

    /// What the release of a drag of Sculpt or of the mask does with an
    /// insert's press: sets down what it holds (`Hani::add_released`),
    /// unless the drag was taken as a smoothing. A smoothing sets nothing
    /// down and lets go of whatever press another drag left behind, by
    /// whatever road that drag ended. Its stroke was closed on that road,
    /// so nothing is put back.
    pub(super) fn release_the_press(&mut self) {
        if std::env::var("MEND_OUT").as_deref() != Ok("release") && self.begun_over() == Some(Over::Smooths) {
            self.let_go_of_the_press();
        } else {
            self.add_released();
        }
    }

    /// An insert, a cable or the stamp in hand, in Sculpt itself: what a
    /// press sets down unless Shift is held.
    fn over_in_hand(&self) -> bool {
        self.tool == Tool::Sculpt
            && self.desk.now == Workspace::Sculpt
            && (self.inserting() || self.stamping())
    }

    fn would_smooth_over(&self) -> bool {
        self.smoothing() && self.over_in_hand()
    }
}

#[cfg(test)]
mod tests;
