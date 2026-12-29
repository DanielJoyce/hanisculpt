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

/// A hold-and-drag gesture adjusting one brush number, for as long as S, U
/// or both are held.
///
/// Holds where the pointer was anchored and what the number was there, so
/// the gesture is absolute: a drag out and back returns to exactly where it
/// began, where accumulating per-event deltas would drift.
#[derive(Debug, Clone, Copy)]
pub(super) struct Sizing {
    /// The key held, and the other held since, if it is. The pointer is the
    /// first's that the tool in hand takes; letting go of one leaves the
    /// other (issue 539).
    first: SizingTarget,
    second: Option<SizingTarget>,
    /// Where the pointer last was, which is where a drag is anchored afresh.
    at: Vec2,
    /// `None` while the tool in hand refuses the drag, and until the first
    /// move.
    anchor: Option<Anchor>,
}

/// What a drag goes on from.
#[derive(Debug, Clone, Copy)]
struct Anchor {
    pixel: Vec2,
    /// The number the drag moves, whose it was, and what it was at `pixel`.
    moved: Moved,
    whose: Owners,
    original: f32,
    /// What the drag last set it to. If it is anything else now, something
    /// else set it: a brush of the palette, an undo, a slider.
    left_at: f32,
}

impl Hani {
    /// S or U pressed: the gesture begins where the pointer is, if the
    /// tool in hand takes it, or goes on with this key held besides.
    ///
    /// Nothing to anchor the gesture to until the pointer has been seen;
    /// and a key already held must not start it again, or holding the key
    /// through a drag would reset it every event. A refused gesture does
    /// not take the pointer, so a press with the key held does what it
    /// does without it.
    pub(super) fn sizing_started(&mut self, what: SizingTarget) {
        let Some(at) = self.cursor else {
            return;
        };
        if self.takes().drags(what).is_none() {
            return;
        }
        match &mut self.sizing {
            Some(sizing) if sizing.first == what => {}
            Some(sizing) => sizing.second = Some(what),
            None => {
                self.sizing = Some(Sizing { first: what, second: None, at, anchor: None });
            }
        }
    }

    /// S or U let go: the gesture is the other key's if that is held, and
    /// over if not.
    pub(super) fn sizing_ended(&mut self, what: SizingTarget) {
        let Some(sizing) = &mut self.sizing else {
            return;
        };
        if sizing.second == Some(what) {
            sizing.second = None;
        } else if sizing.first == what {
            match sizing.second.take() {
                Some(other) => sizing.first = other,
                None => self.sizing = None,
            }
        }
    }

    /// The number the gesture held moves now, and how far it may go: the
    /// first key's that the tool in hand takes.
    fn sizing_moves(&self) -> Option<(Moved, std::ops::RangeInclusive<f32>)> {
        let sizing = self.sizing?;
        let takes = self.takes();
        [Some(sizing.first), sizing.second].into_iter().flatten().find_map(|what| takes.drags(what))
    }

    /// Whether a sizing gesture is held and the tool in hand takes it now:
    /// what decides that a press, or a move, is the gesture's. A gesture
    /// refused part way, by a tool taken up under the key, does not take
    /// the pointer, as one refused at the start does not; so a press with
    /// S held and the cut in hand cuts, whichever key went down first.
    pub(super) fn sizing_heeded(&self) -> bool {
        self.sizing_moves().is_some()
    }

    /// Move the number a sizing gesture is holding, from how far the
    /// pointer has travelled since it was anchored. Horizontal only.
    /// Whether the move was the gesture's: not while it is refused, so
    /// that the move goes on to what the press began.
    ///
    /// Asked again at each move, since anything can happen between two with
    /// the key held. The drag goes on from its anchor only while the number
    /// it moves is the same one, the same tool's, and what the drag last
    /// left it at. Otherwise it is anchored afresh where the pointer last
    /// was, so that it goes on by this move's travel from what the number is
    /// now: a tool that refused the drag for a while (issue 333), another
    /// tool's number (each tool has its own, issue 446), and a brush of the
    /// palette, a slider or an undo that set this one (issue 539).
    pub(super) fn apply_sizing(&mut self, to: Vec2) -> bool {
        let moves = self.sizing_moves();
        let Some(mut sizing) = self.sizing else {
            return false;
        };
        let last = std::mem::replace(&mut sizing.at, to);
        let Some((moved, range)) = moves else {
            sizing.anchor = None;
            self.sizing = Some(sizing);
            return false;
        };
        let (whose, now) = (self.owners(), self.sized(moved));
        let anchor = sizing
            .anchor
            .filter(|anchor| {
                anchor.moved == moved && anchor.whose == whose && anchor.left_at == now
            })
            .unwrap_or(Anchor { pixel: last, moved, whose, original: now, left_at: now });
        let travel = to.x - anchor.pixel.x;
        let value = match moved {
            Moved::Radius => anchor.original * (travel * RADIUS_PER_PIXEL).exp(),
            Moved::Weight(_) => anchor.original + travel * WEIGHT_PER_PIXEL,
        };
        // The pointer's moves let what is owed wait, and this one changes
        // the brush it is laid with. See `app/rows.rs`.
        self.finish_owed_rows();
        self.set_sized(moved, value.clamp(*range.start(), *range.end()));
        sizing.anchor = Some(Anchor { left_at: self.sized(moved), ..anchor });
        self.sizing = Some(sizing);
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
