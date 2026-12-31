// SPDX-License-Identifier: AGPL-3.0-only

//! What a touch of the paint brush lays by, worked out in one place (issue
//! 448): the brush as big as the pen's pressure makes it, the paint that is
//! on it, and the mirrors. Asked by a stroke, the airbrush and what the
//! drybrush and the sponge would catch, so that none of them can leave one
//! out, and a preview shows what a press lays.
//!
//! Whether the layer takes paint at all is asked before, in one place too:
//! `Hani::paint_to`, of `Hani::why_no_paint`.

use hani_core::paint::stroke::Pigment;
use hani_core::{Brush, BrushDirection, Symmetry};

use super::Hani;

/// What a touch lays by.
#[derive(Debug, Clone, Copy)]
pub(super) struct PaintHand {
    pub brush: Brush,
    pub pigment: Pigment,
    /// The body's mirrors and radial copies, about `MIRROR_CENTRE`.
    pub symmetry: Symmetry,
}

impl Hani {
    /// How hard the pen presses, through its curve: 1 for a mouse.
    pub(super) fn pen_pressure(&self) -> f32 {
        self.tablet.stamp_pressure(self.pressure_enabled, self.pressure_curve)
    }

    /// What a touch pressed as hard as `pressure` lays by, now.
    pub(super) fn paint_hand(&self, direction: BrushDirection, pressure: f32) -> PaintHand {
        PaintHand {
            brush: self.studio.sized(self.effective_brush(), pressure),
            pigment: self.pigment(direction),
            symmetry: self.framed_symmetry(),
        }
    }
}
