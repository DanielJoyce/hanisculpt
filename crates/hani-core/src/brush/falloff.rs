// SPDX-License-Identifier: AGPL-3.0-only

//! A brush's falloff: how its weight falls from the centre to the rim.

/// Shape of the brush's radial weighting.
///
/// Every curve is 1 at the centre, 0 at the rim and monotonic in between, so
/// swapping between them changes the shape of a stroke without changing how far
/// it reaches.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FalloffCurve {
    /// Smoothstep. Zero slope at both ends, so repeated strokes leave no ring
    /// at the brush edge. The default for good reason.
    #[default]
    Smooth,
    /// Straight line. Predictable, with a faint edge where the slope stops.
    Linear,
    /// Concentrated at the centre, for detail work and small features.
    Sharp,
    /// Broad and flat with a quick roll off at the rim, for filling areas.
    Wide,
}

impl FalloffCurve {
    /// Weight at a distance from the centre, given as a fraction of the radius.
    #[inline]
    pub fn weight(self, normalised_distance: f32) -> f32 {
        let t = (1.0 - normalised_distance).clamp(0.0, 1.0);
        match self {
            FalloffCurve::Smooth => t * t * (3.0 - 2.0 * t),
            FalloffCurve::Linear => t,
            FalloffCurve::Sharp => t * t * t,
            FalloffCurve::Wide => {
                let inverse = 1.0 - t;
                1.0 - inverse * inverse * inverse
            }
        }
    }

    pub const ALL: [FalloffCurve; 4] =
        [FalloffCurve::Smooth, FalloffCurve::Linear, FalloffCurve::Sharp, FalloffCurve::Wide];

    /// Steepest the weight ever changes, per unit of normalised distance.
    ///
    /// Read off the derivative of each curve rather than measured: smoothstep
    /// peaks at three halves in the middle, a line is 1 the whole way, and both
    /// cubics reach 3 at the end where they are steepest.
    ///
    /// Only [`MoveStroke`] needs it, and it needs it because a displacement
    /// spread over a falloff steeper than this folds the field through itself.
    ///
    /// [`MoveStroke`]: super::MoveStroke
    #[inline]
    pub fn max_slope(self) -> f32 {
        match self {
            FalloffCurve::Smooth => 1.5,
            FalloffCurve::Linear => 1.0,
            FalloffCurve::Sharp | FalloffCurve::Wide => 3.0,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            FalloffCurve::Smooth => "Smooth",
            FalloffCurve::Linear => "Linear",
            FalloffCurve::Sharp => "Sharp",
            FalloffCurve::Wide => "Wide",
        }
    }
}

impl std::fmt::Display for FalloffCurve {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.label())
    }
}
