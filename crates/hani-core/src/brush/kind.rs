// SPDX-License-Identifier: AGPL-3.0-only

//! What a brush does: its kind, and which way it moves the surface.

use super::compound::Actions;

/// Which way a brush moves the surface.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BrushDirection {
    /// Add clay: move the surface out along its normal.
    Add,
    /// Remove clay: move the surface in.
    Subtract,
}

impl BrushDirection {
    /// Sign to apply to a distance value to grow or shrink the solid.
    ///
    /// Distance is negative inside, so making a value more negative grows it.
    #[inline]
    pub fn field_sign(self) -> f32 {
        match self {
            BrushDirection::Add => -1.0,
            BrushDirection::Subtract => 1.0,
        }
    }

    /// Sign along the surface normal: outward when adding.
    #[inline]
    pub fn outward_sign(self) -> f32 {
        match self {
            BrushDirection::Add => 1.0,
            BrushDirection::Subtract => -1.0,
        }
    }

    #[inline]
    pub fn inverted(self) -> Self {
        match self {
            BrushDirection::Add => BrushDirection::Subtract,
            BrushDirection::Subtract => BrushDirection::Add,
        }
    }
}

/// Which operation a brush performs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BrushKind {
    /// Push the surface out along the stroke direction.
    #[default]
    Draw,
    /// Build material up toward a plane held just outside the surface.
    Clay,
    /// Blend toward the average of the surrounding field.
    Smooth,
    /// Offset the whole level set, moving every point along its own normal.
    Inflate,
    /// Squeeze the surface toward the brush axis, sharpening ridges into
    /// creases.
    Pinch,
    /// Blend toward the tangent plane under the cursor.
    Flatten,
    /// Drag the surface along with the pointer.
    ///
    /// The falloff region follows the drag: the field is resampled from behind
    /// along the direction of travel, so whatever was under the cursor arrives
    /// where the cursor now is, tapering to nothing at the rim.
    ///
    /// Unlike every other brush, one Move is a whole gesture rather than a
    /// stamp. It locks the field at the moment the button goes down and warps
    /// that locked copy by the TOTAL drag on every pointer event, which is what
    /// Nomad and ZBrush do with a locked vertex selection. See [`MoveStroke`]
    /// for why, and for what that costs.
    ///
    /// Dragging out and back therefore returns the form, near enough exactly:
    /// the second half of the gesture is not undoing the first, it is warping
    /// the same locked field by a drag that has shrunk back to nothing.
    ///
    /// How far one gesture can carry the surface is bounded -- see
    /// [`Brush::max_drag`]. Past that the surface stops following rather than
    /// tearing, and the way to move something further is a second gesture.
    ///
    /// It drags along the surface rather than through it, because the pointer
    /// direction comes from where the cursor meets the model. Pulling a form
    /// out toward the camera is draw's job, not this one's.
    ///
    /// A gesture is not a stamp, and its only path is [`MoveStroke`]:
    /// [`Brush::apply`] refuses this kind, as it does [`BrushKind::Paint`]
    /// (see [`BrushKind::stamps`]).
    ///
    /// [`Brush::max_drag`]: super::Brush::max_drag
    /// [`Brush::apply`]: super::Brush::apply
    /// [`MoveStroke`]: super::MoveStroke
    Move,
    /// Lay colour on the surface under the stamp, and nothing into the
    /// field.
    ///
    /// **A brush and not a tool, unlike the mask**, and the difference is what
    /// the user switches between. A mask is a mode with a standing card, three
    /// operations and a polarity; paint is one more thing a stroke can do,
    /// chosen between carving strokes as often as Clay is chosen between Draw
    /// strokes, which is what the digit keys are for. Every sculpting tool
    /// files it the same way.
    ///
    /// The colour, the touch and the layer are the CALLER's, and the stroke
    /// that lays them is [`crate::paint::stroke::PaintStroke`], the way the
    /// mask's operation is passed to [`crate::mask::stroke::MaskStroke`], and
    /// for the same reason: they are state of the interface, not of the
    /// brush.
    /// [`Brush::apply`] therefore refuses this kind: it is the field path,
    /// and there is no field work in a paint stroke.
    ///
    /// [`Brush::apply`]: super::Brush::apply
    Paint,
}

impl BrushKind {
    /// Appended and never reordered: the digits index this, so `1` to `7` have
    /// meant the same seven brushes since Move landed and must go on doing so.
    pub const ALL: [BrushKind; 8] = [
        BrushKind::Draw,
        BrushKind::Clay,
        BrushKind::Smooth,
        BrushKind::Inflate,
        BrushKind::Pinch,
        BrushKind::Flatten,
        BrushKind::Move,
        BrushKind::Paint,
    ];

    pub fn label(self) -> &'static str {
        match self {
            BrushKind::Draw => "Draw",
            BrushKind::Clay => "Clay",
            BrushKind::Smooth => "Smooth",
            BrushKind::Inflate => "Inflate",
            BrushKind::Pinch => "Pinch",
            BrushKind::Flatten => "Flatten",
            BrushKind::Move => "Move",
            BrushKind::Paint => "Paint",
        }
    }

    /// What strength this brush wants when it is first selected.
    ///
    /// One number for every brush was wrong in one specific way: for Move,
    /// strength is the FRACTION of the drag the surface follows, so the 0.15
    /// that suits Draw means the form crawls at a seventh of the pointer and
    /// reads as the tool barely working. A grab should follow the hand.
    pub fn default_strength(self) -> f32 {
        match self {
            // Follows the cursor essentially one to one.
            BrushKind::Move => 1.0,
            // Not read at all -- see the variant -- so the value that cannot
            // mislead a slider is the one that means "whole".
            BrushKind::Paint => 1.0,
            // Smoothing at full strength erases detail in one pass.
            BrushKind::Smooth => 0.4,
            _ => 0.15,
        }
    }

    /// Whether inverting the stroke means anything for this brush.
    ///
    /// Smooth and flatten are their own opposite: there is no such thing as
    /// unsmoothing toward a plane. Move already takes its direction from the
    /// pointer, so inverting it would drag the surface the opposite way from
    /// the hand doing the dragging, which is not an operation anybody wants.
    /// Holding the invert key with any of the three selected does nothing,
    /// which is worth saying in the interface rather than leaving the user to
    /// wonder.
    ///
    /// Paint is directional: its opposite is the eraser. A brush on the field
    /// is as what it does is ([`Actions::is_directional`]).
    pub fn is_directional(self) -> bool {
        match Actions::of(self) {
            Some(actions) => actions.is_directional(),
            None => self == BrushKind::Paint,
        }
    }

    /// Whether this brush is laid in stamps through [`Brush::apply`].
    ///
    /// Move is a gesture of its own ([`MoveStroke`]) and Paint has no field
    /// work ([`crate::paint::stroke::PaintStroke`]). `apply` and
    /// `apply_symmetric` require a brush that stamps, so a caller that sends
    /// either of the two there is told in the dev profile rather than given
    /// a stroke that silently does nothing.
    ///
    /// [`Brush::apply`]: super::Brush::apply
    /// [`MoveStroke`]: super::MoveStroke
    pub fn stamps(self) -> bool {
        match self {
            BrushKind::Draw
            | BrushKind::Clay
            | BrushKind::Smooth
            | BrushKind::Inflate
            | BrushKind::Pinch
            | BrushKind::Flatten => true,
            BrushKind::Move | BrushKind::Paint => false,
        }
    }
}

impl std::fmt::Display for BrushKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.label())
    }
}
