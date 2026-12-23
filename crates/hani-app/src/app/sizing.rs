// SPDX-License-Identifier: AGPL-3.0-only

//! The S and U drags and the `[` and `]` keys (issue 442).
//!
//! What each moves is asked of what the tool in hand takes
//! ([`Hani::takes`]) and of nothing else: the S drag and the brackets move
//! the radius, and the U drag the weight the bar shows (the strength, the
//! mask's strength, or the paint's opacity), and each only where the bar
//! shows that number live, a cable's thickness on Transform's Place too.
//! A refused gesture leaves the pointer to the tool
//! ([`Hani::sizing_heeded`]). Before this, `SizingStarted` and
//! `apply_sizing` decided by a rule of their own (`Hani::weightless`), so U moved the
//! sculpt strength in Paint (issue 351) and S the radius under the cut and
//! with a sketched mask up (issue 407).
//!
//! A refusal is silent, as the one refusal before this was: the bar's
//! greyed or missing number is what says so, and there is no status line
//! for a key that did nothing.

use glam::Vec2;

use super::takes::{Moved, Weighs};
use super::tool_own::Owners;
use super::{Hani, SizingTarget};
use crate::message::PaintingMessage;

/// How fast the S drag moves the radius: in log space, so the same drag
/// is the same proportion at any size. About 250 px covers the whole
/// range, which is a comfortable sweep.
const RADIUS_PER_PIXEL: f32 = 0.006;

/// How fast the U drag moves the weight: additive, as each weight is a
/// small linear range.
const WEIGHT_PER_PIXEL: f32 = 0.002;

/// A hold-and-drag gesture adjusting one brush number.
///
/// Holds where the pointer was anchored and what the number was there, so
/// the gesture is absolute: a drag out and back returns to exactly where it
/// began, where accumulating per-event deltas would drift.
#[derive(Debug, Clone, Copy)]
pub(super) struct Sizing {
    what: SizingTarget,
    from_pixel: Vec2,
    /// The number the drag moves, whose it was, and what it was at
    /// `from_pixel`; `None` while the tool in hand refuses the drag.
    anchor: Option<(Moved, Owners, f32)>,
}

impl Hani {
    /// S or U pressed: the gesture begins where the pointer is, if the
    /// tool in hand takes it.
    ///
    /// Nothing to anchor the gesture to until the pointer has been seen;
    /// and a gesture already running must not restart, or holding the key
    /// through a drag would reset it every event. A refused gesture does
    /// not take the pointer, so a press with the key held does what it
    /// does without it.
    pub(super) fn sizing_started(&mut self, what: SizingTarget) {
        if self.sizing.is_some() {
            return;
        }
        let Some(from_pixel) = self.cursor else {
            return;
        };
        let Some((moved, _)) = self.takes().drags(what) else {
            return;
        };
        let anchor = Some((moved, self.owners(), self.sized(moved)));
        self.sizing = Some(Sizing { what, from_pixel, anchor });
    }

    /// Whether a sizing gesture is held and the tool in hand takes it now:
    /// what decides that a press, or a move, is the gesture's. A gesture
    /// refused part way, by a tool taken up under the key, does not take
    /// the pointer, as one refused at the start does not; so a press with
    /// S held and the cut in hand cuts, whichever key went down first.
    pub(super) fn sizing_heeded(&self) -> bool {
        self.sizing.is_some_and(|sizing| self.takes().drags(sizing.what).is_some())
    }

    /// Move the number a sizing gesture is holding, from how far the
    /// pointer has travelled since it was anchored. Horizontal only.
    /// Whether the move was the gesture's: not while it is refused, so
    /// that the move goes on to what the press began.
    ///
    /// Asked again at each move: a part taken up, or a tool changed, while
    /// the key is held can refuse the drag or change what it moves. While
    /// refused the drag follows the pointer and moves nothing; heeded again,
    /// it is anchored where the pointer last was, so that it goes on by the
    /// next move's travel and not by all the way travelled before (issue
    /// 333). A drag that comes to move another number, or another tool's
    /// (each tool has its own, issue 446), is anchored afresh where the
    /// pointer is: Draw's radius dragged and Smooth taken up under the key
    /// goes on from Smooth's own, and does not set Smooth to Draw's.
    pub(super) fn apply_sizing(&mut self, to: Vec2) -> bool {
        let Some(sizing) = self.sizing else {
            return false;
        };
        let Some((moved, range)) = self.takes().drags(sizing.what) else {
            self.sizing = Some(Sizing { from_pixel: to, anchor: None, ..sizing });
            return false;
        };
        let owners = self.owners();
        let (from_pixel, original) = match sizing.anchor {
            Some((anchored, whose, original)) if anchored == moved && whose == owners => {
                (sizing.from_pixel, original)
            }
            anchor => {
                let from_pixel = if anchor.is_none() { sizing.from_pixel } else { to };
                let original = self.sized(moved);
                self.sizing =
                    Some(Sizing { from_pixel, anchor: Some((moved, owners, original)), ..sizing });
                (from_pixel, original)
            }
        };
        let travel = to.x - from_pixel.x;
        let value = match moved {
            Moved::Radius => original * (travel * RADIUS_PER_PIXEL).exp(),
            Moved::Weight(_) => original + travel * WEIGHT_PER_PIXEL,
        };
        // The pointer's moves let what is owed wait, and this one changes
        // the brush it is laid with. See `app/rows.rs`.
        self.finish_owed_rows();
        self.set_sized(moved, value.clamp(*range.start(), *range.end()));
        true
    }

    /// `[` or `]`: the radius times `factor`, where the tool in hand takes
    /// the keys.
    pub(super) fn radius_stepped(&mut self, factor: f32) {
        if let Some(range) = self.takes().steps_radius() {
            self.set_sized(
                Moved::Radius,
                (self.brush.radius * factor).clamp(*range.start(), *range.end()),
            );
        }
    }

    /// The number `moved` is now.
    fn sized(&self, moved: Moved) -> f32 {
        match moved {
            Moved::Radius => self.brush.radius,
            // Each number in hand is the tool in hand's own: the mask's
            // while the mask is (`app/tool_own.rs`).
            Moved::Weight(Weighs::Strength | Weighs::MaskStrength) => self.brush.strength,
            Moved::Weight(Weighs::Opacity) => self.painting.opacity,
        }
    }

    /// Set `moved` to `value`, as its control sets it.
    fn set_sized(&mut self, moved: Moved, value: f32) {
        match moved {
            Moved::Radius => self.brush.radius = value,
            Moved::Weight(Weighs::Strength | Weighs::MaskStrength) => self.strength_set(value),
            Moved::Weight(Weighs::Opacity) => {
                self.painting_changed(PaintingMessage::Opacity(value));
            }
        }
    }
}

#[cfg(test)]
#[path = "sizing_tests.rs"]
mod sizing_tests;
