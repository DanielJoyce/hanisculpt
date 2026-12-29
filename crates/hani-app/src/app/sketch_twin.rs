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
//! is drawn where it lands on the glass. An open line's cut goes on past its
//! two ends along the straight line through them, and those parts are
//! followed with it, as far as a body reaches.
//!
//! The twin breaks where a point has no surface on its line, and where the
//! surface jumps in depth between two points: the step between them is
//! halved until it is seen to be a slope or a jump ([`between`]). What of it
//! the model hides from the eye is drawn dotted (issue 401).
//!
//! The twin was first the line taken onto the plane through the target and
//! mirrored there, with a region rebuilt round it on the glass. The review
//! of the second round found that region wrong in any view turned off the
//! mirror plane: a region mirrored on the glass is not what the mirrored
//! cut takes, which is a wedge from the mirrored eye. So the twin is a
//! line and no region.

use rayon::prelude::*;

use super::cutting::first_surface_of;
use super::part_tool::CutDrag;
use super::sketching::ViewAxes;
use super::*;

/// The most points the drawn line is followed at: each is a ray into the
/// model, and every pointer move draws every twin again.
pub(super) const MOST_TWIN_POINTS: usize = 64;

/// The points each carried-on part of an open line is followed at.
const TAIL_POINTS: usize = 24;

/// More points than a twin of a plain line has with the parts it is carried
/// on by, and what is looked for between them.
#[cfg(test)]
pub(super) const MOST_DRAWN: usize = MOST_TWIN_POINTS + 2 * TAIL_POINTS + 48;

/// How many times a step between two points is halved to find where the
/// surface ends or jumps in it.
const HALVINGS: usize = 4;

/// How much further along the view than across it two neighbouring points
/// are, for the step to be looked at: a surface at 72 degrees to the glass.
const STEEP: f32 = 3.0;

/// The most rays asked, over all the twins, whether the model hides a point.
/// With more points than that, some answer for those next to them.
const MOST_HIDING_RAYS: usize = 128;

/// How far in front of a point, in voxels, a surface has to be to hide it.
/// The point is on a surface itself, to within a fraction of a voxel, and
/// more along the sight line where that surface is seen edge on.
const HIDES_VOXELS: f32 = 2.0;

/// A stretch of a twin on the glass, seen or hidden by the model throughout.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct TwinPiece {
    pub points: Vec<Vec2>,
    pub hidden: bool,
}

/// A twin of the line through a mirror plane.
#[derive(Debug, Clone, PartialEq, Default)]
pub(super) struct SketchTwin {
    pub pieces: Vec<TwinPiece>,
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
        let twins = self.framed_symmetry().twins(MIRROR_CENTRE);
        if twins.copies().is_empty() {
            return Vec::new();
        }
        let Some(axes) = self.view_axes() else {
            return Vec::new();
        };
        let runs = self.cut_meets_surface(&axes, line, closed);
        let points: usize = runs.iter().map(Vec::len).sum();
        let stride = (points * twins.copies().len()).div_ceil(MOST_HIDING_RAYS).max(1);
        twins.copies().iter().map(|flip| self.sketch_twin(&runs, flip, stride)).collect()
    }

    /// `runs` through one `flip`, with every `stride`th point asked whether
    /// the model hides it.
    fn sketch_twin(&self, runs: &[Vec<Vec3>], flip: &hani_core::Flip, stride: usize) -> SketchTwin {
        let mut twin = SketchTwin::default();
        for run in runs {
            let landed: Vec<Option<(Vec3, Vec2)>> = run
                .iter()
                .map(|at| {
                    let at = flip.point(*at);
                    let pixel = super::measure::to_pixels(&self.camera, at, self.viewport_size);
                    pixel.map(|pixel| (at, pixel))
                })
                .collect();
            for part in landed.split(Option::is_none).filter(|part| part.len() > 1) {
                let part: Vec<(Vec3, Vec2)> = part.iter().flatten().copied().collect();
                let asked: Vec<(Vec3, Vec2)> = part.iter().step_by(stride).copied().collect();
                let hidden = self.hidden_by_the_model(&asked);
                // A step is hidden if either end is.
                let steps = (0..part.len() - 1)
                    .map(|step| hidden[step / stride] || hidden[(step + 1) / stride]);
                for (step, hidden) in steps.enumerate() {
                    match twin.pieces.last_mut() {
                        Some(piece) if step > 0 && piece.hidden == hidden => {}
                        _ => {
                            twin.pieces.push(TwinPiece { points: vec![part[step].1], hidden });
                            #[cfg(test)]
                            twin.at.push(part[step].0);
                        }
                    }
                    let piece = twin.pieces.last_mut().expect("one was put there");
                    piece.points.push(part[step + 1].1);
                    #[cfg(test)]
                    twin.at.push(part[step + 1].0);
                }
            }
        }
        twin
    }

    /// Whether each of `points`, in the world and on the glass, has the model
    /// between it and the eye.
    fn hidden_by_the_model(&self, points: &[(Vec3, Vec2)]) -> Vec<bool> {
        let volumes = self.drawn_volumes();
        let (camera, size) = (&self.camera, self.viewport_size);
        let slack = HIDES_VOXELS * self.doc.voxel_size();
        points
            .par_iter()
            .map(|(at, pixel)| {
                let (origin, ray) = camera.ray_through_pixel(*pixel, size);
                let reach = (*at - origin).dot(ray) / ray.length_squared() - slack / ray.length();
                reach > 0.0 && first_surface_of(&volumes, origin, ray, reach).is_some()
            })
            .collect()
    }

    /// The drawn bodies' volumes, for work spread over the cores.
    fn drawn_volumes(&self) -> Vec<&hani_core::Volume> {
        self.drawn_bodies().into_iter().filter_map(|body| self.doc.volume(body)).collect()
    }

    /// Where the cut of `line` meets the first surface of a drawn body, as
    /// runs of points with nothing missing between them: along the sight
    /// lines for an open line, whose cut is carried along them, with the
    /// parts it is carried on by; and along the view from the anchor's depth
    /// for a closed one, whose cut is swept along the view (see
    /// `Hani::closed_cutter`).
    fn cut_meets_surface(&self, axes: &ViewAxes, line: &[Vec2], closed: bool) -> Vec<Vec<Vec3>> {
        let mut pixels = thinned(line);
        // From the whole line, as the cut takes it at the release.
        let anchor = if closed { self.sketch_anchor(axes, line) } else { 0.0 };
        if closed {
            pixels.push(pixels[0]);
        } else {
            let (before, after) = self.carried_on(line);
            pixels.splice(0..0, before.into_iter().rev());
            pixels.extend(after);
        }
        let volumes = self.drawn_volumes();
        let (camera, size, reach) = (&self.camera, self.viewport_size, self.camera.reach());
        let meets = |pixel: Vec2| {
            let (origin, ray) = if closed {
                let on_anchor =
                    axes.on_facing_plane(camera.ray_through_pixel(pixel, size), anchor)?;
                // From the plane sight lines start at, so that the whole of
                // the model in front of the anchor is on the ray.
                (on_anchor - axes.forward * (anchor - axes.front), axes.forward)
            } else {
                camera.ray_through_pixel(pixel, size)
            };
            first_surface_of(&volumes, origin, ray, reach).map(|enter| origin + ray * enter)
        };
        let met: Vec<(Vec2, Option<Vec3>)> =
            pixels.par_iter().map(|pixel| (*pixel, meets(*pixel))).collect();
        let steps: Vec<Vec<Option<Vec3>>> =
            met.par_windows(2).map(|pair| between(pair[0], pair[1], axes.forward, meets)).collect();
        let mut all = vec![met[0].1];
        for (step, (_, at)) in steps.into_iter().zip(&met[1..]) {
            all.extend(step);
            all.push(*at);
        }
        let whole = all.iter().all(Option::is_some);
        let round = closed && !whole && all[0].is_some();
        let mut runs: Vec<Vec<Vec3>> = all
            .split(Option::is_none)
            .filter(|run| !run.is_empty())
            .map(|run| run.iter().flatten().copied().collect())
            .collect();
        if round {
            // Round past the first point, which the last run ends with: the
            // last run goes on into the first.
            let first = runs.remove(0);
            match runs.last_mut() {
                Some(last) => last.extend(&first[1..]),
                None => runs.push(first),
            }
        }
        runs
    }

    /// The two parts an open cut goes on by past the ends of `line`, along
    /// the straight line through them (`sketch::through_ends`), each from the
    /// end outward, as far as the box of a drawn body reaches on the glass.
    fn carried_on(&self, line: &[Vec2]) -> (Vec<Vec2>, Vec<Vec2>) {
        let (first, last) = (line[0], line[line.len() - 1]);
        let Some(along) = (last - first).try_normalize() else {
            return (Vec::new(), Vec::new());
        };
        let corners: Vec<Option<Vec2>> = self
            .drawn_volumes()
            .iter()
            .filter_map(|volume| volume.world_bounds())
            .flat_map(|(low, high)| {
                (0..8).map(move |bits| {
                    let pick =
                        |bit: u8, low: f32, high: f32| if bits & bit == 0 { low } else { high };
                    Vec3::new(
                        pick(1, low.x, high.x),
                        pick(2, low.y, high.y),
                        pick(4, low.z, high.z),
                    )
                })
            })
            .map(|corner| super::measure::to_pixels(&self.camera, corner, self.viewport_size))
            .collect();
        let on = |end: Vec2, way: Vec2| -> Vec<Vec2> {
            // A corner behind the eye has no place on the glass: as far as
            // the view goes.
            let far = corners.iter().fold(0.0f32, |far, corner| {
                far.max(
                    corner.map_or(self.viewport_size.length(), |corner| (corner - end).dot(way)),
                )
            });
            if far <= 0.0 {
                return Vec::new();
            }
            (1..=TAIL_POINTS).map(|k| end + way * far * (k as f32 / TAIL_POINTS as f32)).collect()
        };
        (on(first, -along), on(last, along))
    }
}

/// What goes between two neighbouring points of a cut, each a pixel and
/// where the surface is there: nothing where the surface runs on between
/// them. Where it ends, or where it goes off along the view, the step is
/// halved [`HALVINGS`] times toward the end or the steepest half, and the
/// points found are put in, with a `None` where the twin is to break: a slope
/// shortens as its step does, and a jump does not.
fn between(
    one: (Vec2, Option<Vec3>),
    other: (Vec2, Option<Vec3>),
    forward: Vec3,
    meets: impl Fn(Vec2) -> Option<Vec3>,
) -> Vec<Option<Vec3>> {
    let step = |one: Vec3, other: Vec3| {
        let way = other - one;
        let deep = way.dot(forward);
        (way.length(), deep.abs() > STEEP * (way - forward * deep).length())
    };
    let whole = match (one.1, other.1) {
        (None, None) => return Vec::new(),
        (Some(a), Some(b)) => match step(a, b) {
            (_, false) => return Vec::new(),
            (length, true) => Some(length),
        },
        _ => None,
    };
    let (mut near, mut far) = (one, other);
    let (mut before, mut after) = (Vec::new(), Vec::new());
    for _ in 0..HALVINGS {
        let pixel = near.0.midpoint(far.0);
        let middle = meets(pixel);
        let goes_to_the_near = match (near.1, middle, far.1) {
            (Some(a), Some(m), Some(b)) => step(m, b).0 > step(a, m).0,
            // To the half with a surface at one end and none at the other.
            (a, m, _) => a.is_some() == m.is_some(),
        };
        if goes_to_the_near {
            near = (pixel, middle);
            before.push(middle);
        } else {
            far = (pixel, middle);
            after.push(middle);
        }
    }
    let jumps = match (whole, near.1, far.1) {
        (Some(whole), Some(a), Some(b)) => step(a, b).0 > 0.5 * whole,
        _ => false,
    };
    if jumps {
        before.push(None);
    }
    before.extend(after.into_iter().rev());
    before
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
    use iced::Vector;
    use proptest::prelude::*;

    use super::*;
    use crate::app::MODEL_RADIUS_MM;
    use crate::app::sketch_cut_tests::{bowed_drag, cut_armed, down_the_ball_at, facing_point_at};
    use crate::app::test_support::{SIZE, press, update};
    use crate::message::PointerEvent;
    use hani_core::brush::MirrorAxis;

    /// The cut armed for a Freehand line with the mirror across x on, looked
    /// at from `yaw`.
    fn mirrored(yaw: f32) -> Hani {
        let mut app = cut_armed(crate::sketch::Shape::Freehand);
        app.camera.yaw = yaw;
        app.camera.pitch = 0.2;
        app.publish_camera();
        update(&mut app, Message::SymmetryAxisToggled(MirrorAxis::X));
        app
    }

    /// The one twin of a line drawn along `path`, its button still down.
    fn twin_of(app: &mut Hani, path: &[Vector]) -> SketchTwin {
        press(app, path[0]);
        for at in &path[1..] {
            app.on_pointer(PointerEvent::Moved { position: *at, size: SIZE });
        }
        let mut shown = app.sketch_drawing().expect("nothing was drawn");
        assert_eq!(shown.twins.len(), 1, "one mirror, one twin");
        shown.twins.remove(0)
    }

    /// Each step of `twin`: its two ends in the world, and whether it is
    /// drawn as hidden.
    fn steps(twin: &SketchTwin) -> Vec<(Vec3, Vec3, bool)> {
        let mut at = &twin.at[..];
        let mut out = Vec::new();
        for piece in &twin.pieces {
            let (these, rest) = at.split_at(piece.points.len());
            out.extend(these.windows(2).map(|pair| (pair[0], pair[1], piece.hidden)));
            at = rest;
        }
        assert!(at.is_empty(), "points of no piece");
        out
    }

    /// **The twin is the whole cut's** (issue 401): a bow with both ends on
    /// the ball cuts on past them along the straight line through its ends,
    /// and the twin goes on with it to the ball's edge.
    #[test]
    fn the_twin_goes_on_with_the_cut_past_the_ends_of_the_line() {
        for yaw in [0.0, 0.3, -0.3] {
            let mut app = mirrored(yaw);
            let path = bowed_drag(0.45, 0.55, 0.5, 30.0);
            let twin = twin_of(&mut app, &path);
            let size = Vec2::new(SIZE.x, SIZE.y);
            let mut asked = 0;
            for x in (0..SIZE.x as i32).step_by(5) {
                let x = x as f32;
                if (SIZE.x * 0.45..=SIZE.x * 0.55).contains(&x) {
                    continue;
                }
                let (origin, ray) = app.camera.ray_through_pixel(Vec2::new(x, SIZE.y * 0.5), size);
                let bodies = app.drawn_bodies();
                let Some(enter) = app.first_surface(&bodies, origin, ray, app.camera.reach())
                else {
                    continue;
                };
                asked += 1;
                let at = (origin + ray * enter) * Vec3::new(-1.0, 1.0, 1.0);
                let near = steps(&twin)
                    .iter()
                    .map(|(a, b, _)| {
                        let along = *b - *a;
                        let t = (at - *a).dot(along) / along.length_squared().max(1.0e-9);
                        at.distance(*a + along * t.clamp(0.0, 1.0))
                    })
                    .fold(f32::INFINITY, f32::min);
                assert!(near < 1.5, "yaw {yaw}: {near} mm from the twin at column {x}");
            }
            assert!(asked > 20, "yaw {yaw}: {asked} columns of the ball");
        }
    }

    /// **What the model hides of the twin is drawn as hidden** (issue 401),
    /// and what faces the eye is not: on a ball, which side of its edge a
    /// point is on says which.
    #[test]
    fn the_twin_is_drawn_as_hidden_where_the_model_hides_it() {
        let (mut seen, mut behind) = (0, 0);
        for yaw in [0.0, 0.3, 0.6, 0.9, 1.2] {
            let mut app = mirrored(yaw);
            let path = down_the_ball_at(&app, 15.0);
            let twin = twin_of(&mut app, &path);
            let eye = app.camera.eye();
            for (a, b, hidden) in steps(&twin) {
                let out = |at: Vec3| at.normalize().dot(eye - at) / (eye - at).length();
                let (a, b) = (out(a), out(b));
                // A step near the ball's edge is either's.
                if a.min(b) > 0.2 {
                    seen += 1;
                    assert!(!hidden, "yaw {yaw}: a step that faces the eye is dotted");
                } else if a.max(b) < -0.2 {
                    behind += 1;
                    assert!(hidden, "yaw {yaw}: a step behind the ball is drawn whole");
                }
            }
        }
        assert!(seen > 50 && behind > 50, "{seen} seen, {behind} behind");
    }

    /// **The twin breaks where the surface jumps in depth** (issue 401): a
    /// line across a ball and a small one hung in front of it has no step
    /// from the one to the other, and has both.
    #[test]
    fn the_twin_breaks_where_the_surface_jumps_in_depth() {
        let mut app = mirrored(0.0);
        let on = facing_point_at(&app, 6.0);
        let mut small = hani_core::Volume::new(app.doc.voxel_size());
        let hung = on * 1.6;
        small.seed_sphere(hung, 4.0);
        small.mark_everything_dirty();
        app.doc.add_body("Hung", small);
        app.publish_visibility();
        app.remesh_dirty();
        let size = Vec2::new(SIZE.x, SIZE.y);
        let through = super::super::measure::to_pixels(&app.camera, hung, size).expect("in view");
        let path: Vec<Vector> =
            (0..=60).map(|step| Vector::new(through.x, 40.0 + 9.0 * step as f32)).collect();
        let twin = twin_of(&mut app, &path);
        let image = hung * Vec3::new(-1.0, 1.0, 1.0);
        let (mut on_the_small, mut on_the_ball) = (0, 0);
        for (a, b, _) in steps(&twin) {
            assert!(a.distance(b) < 0.3 * MODEL_RADIUS_MM, "a step from {a} to {b}");
            on_the_small += usize::from(a.distance(image) < 5.0);
            on_the_ball += usize::from((a.length() - MODEL_RADIUS_MM).abs() < 1.0);
        }
        assert!(on_the_small > 2 && on_the_ball > 10, "{on_the_small}, {on_the_ball}");
    }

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
