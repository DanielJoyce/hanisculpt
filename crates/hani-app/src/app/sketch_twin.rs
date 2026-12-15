// SPDX-License-Identifier: AGPL-3.0-only

//! The sketch's twin through each mirror plane: where the mirrored cut
//! meets the surface, drawn as a faint line (issue 387, third round of
//! pull request 396).
//!
//! Each point of the drawn line is followed along the line the cut is
//! swept along (from the eye for an open line, along the view at the
//! anchor's depth for a closed one) to the first surface it meets. That
//! point is on the cut's surface, since the cut's surface holds the whole
//! of that line; so its mirror image is on the mirrored cut's surface, and
//! is drawn where it lands on the glass. A point with no surface on its
//! line is not drawn, and the twin breaks there.
//!
//! The twin was first the line taken onto the plane through the target and
//! mirrored there, with a region rebuilt round it on the glass. The review
//! of the second round found that region wrong in any view turned off the
//! mirror plane: a region mirrored on the glass is not what the mirrored
//! cut takes, which is a wedge from the mirrored eye. So the twin is a
//! line and no region.

use super::part_tool::CutDrag;
use super::sketching::ViewAxes;
use super::*;

/// The most points a twin is drawn with: each is a ray into the model, and
/// every pointer move draws every twin again.
pub(super) const MOST_TWIN_POINTS: usize = 64;

/// A twin of the line through a mirror plane, as runs of points on the
/// glass: a run breaks where a point has no surface under it.
#[derive(Debug, Clone, PartialEq, Default)]
pub(super) struct SketchTwin {
    pub pieces: Vec<Vec<Vec2>>,
    /// Each drawn point in the world, in the order of `pieces`.
    #[cfg(test)]
    pub at: Vec<Vec3>,
}

impl Hani {
    /// The line's twins through the mirror planes, as [`SketchTwin`]s:
    /// nothing for Part's Line, which takes nothing, nor for the revolve's
    /// profile, which makes one body (issue 389), nor for a brush's stroke,
    /// whose mirror is the brush's own (issue 390), or with no mirror on.
    pub(super) fn sketch_twins(&self, line: &[Vec2], closed: bool) -> Vec<SketchTwin> {
        if matches!(self.sketch.purpose, Some(CutDrag::Line | CutDrag::Revolve | CutDrag::Stroke))
            || line.len() < 2
        {
            return Vec::new();
        }
        let mut flips = [hani_core::Flip::IDENTITY; hani_core::Symmetry::MAX_MIRRORS];
        let count = self.framed_symmetry().flips(MIRROR_CENTRE, &mut flips);
        if count == 0 {
            return Vec::new();
        }
        let Some(axes) = self.view_axes() else {
            return Vec::new();
        };
        let hits = self.cut_meets_surface(&axes, line, closed);
        flips[..count]
            .iter()
            .map(|flip| {
                let landed: Vec<Option<(Vec3, Vec2)>> = hits
                    .iter()
                    .map(|hit| {
                        let at = flip.point((*hit)?);
                        let pixel = super::measure::to_pixels(&self.camera, at, self.viewport_size);
                        pixel.map(|pixel| (at, pixel))
                    })
                    .collect();
                let mut twin = SketchTwin::default();
                #[cfg(test)]
                twin.at.extend(landed.iter().flatten().map(|(at, _)| *at));
                let mut pieces: Vec<Vec<Vec2>> = landed
                    .split(Option::is_none)
                    .filter(|run| !run.is_empty())
                    .map(|run| run.iter().flatten().map(|(_, pixel)| *pixel).collect())
                    .collect();
                if closed && landed.iter().all(Option::is_some) {
                    // All the way round: back to where it began.
                    let first = pieces[0][0];
                    pieces[0].push(first);
                } else if closed
                    && pieces.len() > 1
                    && landed.first().is_some_and(Option::is_some)
                    && landed.last().is_some_and(Option::is_some)
                {
                    // Round past the first point: the last run goes on into
                    // the first.
                    let first = pieces.remove(0);
                    pieces.last_mut().expect("more than one run").extend(first);
                }
                twin.pieces = pieces;
                twin
            })
            .collect()
    }

    /// Where the cut of each of `line`'s points, [`thinned`], meets the
    /// first surface of a drawn body: along the sight line for an open
    /// line, whose cut is carried along the sight lines, and along the view from the
    /// anchor's depth for a closed one, whose cut is swept along the view
    /// (see `Hani::closed_cutter`).
    fn cut_meets_surface(&self, axes: &ViewAxes, line: &[Vec2], closed: bool) -> Vec<Option<Vec3>> {
        let pixels = thinned(line);
        let bodies = self.drawn_bodies();
        let reach = self.camera.reach();
        if !closed {
            return pixels
                .iter()
                .map(|pixel| {
                    let (origin, ray) = self.ray_through(*pixel);
                    self.first_surface(&bodies, origin, ray, reach).map(|t| origin + ray * t)
                })
                .collect();
        }
        // From the whole line, as the cut takes it at the release.
        let anchor = self.sketch_anchor(axes, line);
        pixels
            .iter()
            .map(|pixel| {
                let on_anchor = self.onto_facing_plane(axes, *pixel, anchor)?;
                // From the plane sight lines start at, so that the whole of
                // the model in front of the anchor is on the ray.
                let origin = on_anchor - axes.forward * (anchor - axes.front);
                let t = self.first_surface(&bodies, origin, axes.forward, reach)?;
                Some(origin + axes.forward * t)
            })
            .collect()
    }
}

/// `line` as at most [`MOST_TWIN_POINTS`] points spread along its length.
/// A line of fewer points keeps every one of them and has points set
/// between them, the longest pieces taking the most, since a straight
/// Freehand or Polyline stroke is two points however far it runs. A line
/// of more is taken at even steps along its length, its ends kept.
fn thinned(line: &[Vec2]) -> Vec<Vec2> {
    let (Some(first), Some(last)) = (line.first(), line.last()) else {
        return Vec::new();
    };
    let length: f32 = line.windows(2).map(|pair| pair[0].distance(pair[1])).sum();
    if length <= 0.0 {
        return vec![*first];
    }
    let mut out = Vec::with_capacity(MOST_TWIN_POINTS);
    if line.len() < MOST_TWIN_POINTS {
        // Between the points: never more than the spare, in all.
        let step = length / (MOST_TWIN_POINTS - line.len()) as f32;
        for pair in line.windows(2) {
            let between = (pair[0].distance(pair[1]) / step).floor() as usize;
            out.extend(
                (0..=between).map(|k| pair[0].lerp(pair[1], k as f32 / (between + 1) as f32)),
            );
        }
        out.push(*last);
        return out;
    }
    // At even steps along the length.
    let step = length / (MOST_TWIN_POINTS - 1) as f32;
    let mut walked = 0.0;
    let mut next = 0.0;
    for pair in line.windows(2) {
        let piece = pair[0].distance(pair[1]);
        while next <= walked + piece && out.len() < MOST_TWIN_POINTS - 1 {
            out.push(
                pair[0].lerp(pair[1], if piece > 0.0 { (next - walked) / piece } else { 0.0 }),
            );
            next += step;
        }
        walked += piece;
    }
    out.push(*last);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    proptest! {
        /// For a line of any number of points, the twin's points are at
        /// most [`MOST_TWIN_POINTS`] and keep both ends. A line of fewer
        /// points has no gap wider than its length over the points it has
        /// to spare; a longer one none wider than two even shares of it.
        #[test]
        fn thinned_is_few_keeps_its_ends_and_spreads(
            line in prop::collection::vec((0.0f32..800.0, 0.0f32..600.0), 2..400),
        ) {
            let line: Vec<Vec2> = line.into_iter().map(|(x, y)| Vec2::new(x, y)).collect();
            let length: f32 = line.windows(2).map(|pair| pair[0].distance(pair[1])).sum();
            prop_assume!(length > 1.0);
            let out = thinned(&line);
            prop_assert!(out.len() <= MOST_TWIN_POINTS, "{} points", out.len());
            prop_assert_eq!(out[0], line[0]);
            prop_assert_eq!(out[out.len() - 1], line[line.len() - 1]);
            let widest = out.windows(2).map(|pair| pair[0].distance(pair[1])).fold(0.0, f32::max);
            let most = if line.len() < MOST_TWIN_POINTS {
                length / (MOST_TWIN_POINTS - line.len()) as f32
            } else {
                2.0 * length / (MOST_TWIN_POINTS - 1) as f32
            };
            prop_assert!(widest <= most * 1.001 + 1.0e-3, "a gap of {widest} px of {most}");
        }
    }

    /// A straight stroke of two points is spread along its length.
    #[test]
    fn a_line_of_two_points_is_spread() {
        let out = thinned(&[Vec2::ZERO, Vec2::new(630.0, 0.0)]);
        assert!(out.len() >= MOST_TWIN_POINTS - 1, "{} points", out.len());
        let even = 630.0 / (out.len() - 1) as f32;
        assert!(out.windows(2).all(|pair| (pair[1].x - pair[0].x - even).abs() < 1.0e-3));
    }
}
