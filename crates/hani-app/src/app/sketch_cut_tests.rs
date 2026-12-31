// SPDX-License-Identifier: AGPL-3.0-only

//! The cut drawn with the sketch (issue 387, stage K2 of `docs/SKETCH.md`):
//! the faults the maintainer reported on 2026-12-14, driven by the
//! application's pointer events with the cut armed in a new document, seen
//! from where a new document's view starts.
//!
//! * A drag that bows past the old straightness tolerance, with no sharp
//!   turn, left material behind on the side it took: read as a curve, it
//!   was cut as a bounded hull, and what lay past the hull stayed.
//! * The side shaded while the drag was under way changed as the bow
//!   crossed the tolerance: a line takes the left of the drawn direction, a
//!   curve took its hollow side, whichever that was.
//!
//! With the cut's defaults (a Line, Through off, Flip off) a drag is a
//! straight line from the press to the release: it takes the whole of one
//! side, all the way through, and the side shaded does not change during a
//! drag that does not turn back. Drawn as a Freehand line it is the bow as
//! drawn with the straight line through its ends carried on past each: it
//! takes everything on the left of the line through its ends, the bow as
//! drawn between them, at every depth.
//!
//! The review of the first round (pull request 396) found the layer and
//! the cut built from two reaches, and a U leaning in by a degree shaded
//! one side and cut the other; and a hook at the release turned the side.
//! The layer and the cut now take one region from one function, and the
//! tests below hold the shading to the cut over the reviewer's lines and
//! over random ones.

use super::sketching::SketchDrawing;
use super::test_support::*;
use super::*;
use crate::message::SketchMessage;
use crate::sketch::Shape;
use iced::Vector;
use proptest::prelude::*;
use proptest::test_runner::TestCaseResult;

/// A drag left to right from `from` to `to` (fractions of the view's
/// width) along the row `row` (a fraction of its height), whose middle
/// bows `bow` pixels down the screen (up for a negative `bow`), as a
/// parabola: it turns gently the whole way, so nothing in it is a corner.
pub(super) fn bowed_drag(from: f32, to: f32, row: f32, bow: f32) -> Vec<Vector> {
    let (from, to, y) = (SIZE.x * from, SIZE.x * to, SIZE.y * row);
    let steps = 120;
    (0..=steps)
        .map(|step| {
            let t = step as f32 / steps as f32;
            let across = 2.0 * t - 1.0;
            Vector::new(from + (to - from) * t, y + bow * (1.0 - across * across))
        })
        .collect()
}

/// The shapes the drag is drawn as: the default, and the one that follows
/// the pointer.
const SHAPES: [Shape; 2] = [Shape::Line, Shape::Freehand];

/// The cut taken up in a new document, its view as it opens, drawing
/// `shape`.
pub(super) fn cut_armed(shape: Shape) -> Hani {
    let mut app = app();
    update(&mut app, Message::ToolChanged(Tool::Cut));
    assert_eq!(app.tool, Tool::Cut, "the cut did not arm");
    update(&mut app, Message::Sketch(SketchMessage::Shape(shape)));
    assert_eq!(app.sketch_settings().cut_shape, shape, "the shape was not chosen");
    app
}

/// What the layer shades at `pixel` while the cut is being drawn: `true`
/// where material would go, `false` where it would stay, nothing when no
/// region is drawn yet.
impl Hani {
    fn shaded_at(&self, pixel: Vec2) -> Option<bool> {
        let drawing = self.sketch_drawing()?;
        (!drawing.region.is_empty()).then(|| drawing.shades(pixel))
    }
}

/// Points of the ball the new document opens with, a few millimetres inside
/// its surface, and where each is on the screen.
pub(super) fn inside_the_ball(app: &Hani) -> Vec<(Vec3, Vec2)> {
    let size = Vec2::new(SIZE.x, SIZE.y);
    let mut points = Vec::new();
    let step = 2.0;
    let reach = (MODEL_RADIUS_MM / step) as i32;
    for x in -reach..=reach {
        for y in -reach..=reach {
            for z in -reach..=reach {
                let at = Vec3::new(x as f32, y as f32, z as f32) * step;
                if at.length() > MODEL_RADIUS_MM - 3.0 {
                    continue;
                }
                if let Some(pixel) = app.camera.pixel_of(at, size) {
                    points.push((at, pixel));
                }
            }
        }
    }
    points
}

/// What the layer shaded just before the release, and what went, of points
/// further than [`JUDGE_MARGIN_PX`] from every edge of the region: those
/// shaded that stayed (`left`, of `shaded`), and those not shaded that went
/// (`lost`, of `plain`).
#[derive(Debug, Default)]
pub(super) struct Agreement {
    pub(super) left: usize,
    pub(super) shaded: usize,
    pub(super) lost: usize,
    plain: usize,
    /// Those the line surely shades ([`surely_shaded`]), judged or not, and
    /// how many of them the layer shaded.
    surely: usize,
    pub(super) of_surely: usize,
}

/// `path` drawn with the cut and released, in `app` as it is: what was
/// shaded just before the release, how it agrees with what went, and the
/// status.
fn shaded_and_cut(app: Hani, path: &[Vector]) -> (SketchDrawing, Agreement, Hani) {
    let points = inside_the_ball(&app);
    shaded_and_cut_of(app, path, &points)
}

/// As [`shaded_and_cut`], judged at `points`, each with its pixel.
pub(super) fn shaded_and_cut_of(
    mut app: Hani,
    path: &[Vector],
    points: &[(Vec3, Vec2)],
) -> (SketchDrawing, Agreement, Hani) {
    press(&mut app, path[0]);
    for at in &path[1..] {
        app.on_pointer(PointerEvent::Moved { position: *at, size: SIZE });
    }
    let shown = app.sketch_drawing().expect("nothing was drawn during the drag");
    let mut walls = Vec::new();
    if shown.closed {
        let carve = super::part_tool::CutDrag::Carve;
        let (flip, through) = (app.sketch_flip(carve), app.sketch_through(carve));
        if let Ok((sweep, _)) = app.closed_cutter(&shown.line, flip, through) {
            let twins = app.framed_symmetry().twins(MIRROR_CENTRE);
            walls.extend(twins.copies().iter().map(|flip| sweep.mirrored(*flip)));
            walls.push(sweep);
        }
    }
    let near = NEAR_THE_WALL_VOXELS * app.doc.voxel_size();
    let flip = app.sketch_flip(super::part_tool::CutDrag::Carve);
    let surely = surely_shaded(&app, &shown, path, flip, points);
    release(&mut app);
    let volume = app.doc.active_volume();
    let mut agreement = Agreement {
        surely: surely.len(),
        of_surely: surely.iter().filter(|(_, pixel)| shown.shades(*pixel)).count(),
        ..Agreement::default()
    };
    for (at, pixel) in points {
        // A point is judged only clear of every edge of the region: the
        // surface between what goes and what stays runs along the edges,
        // and a sliver narrower than the margin is not judged at all. And
        // only clear of a closed cut's wall.
        if !judged(&shown, *pixel) || walls.iter().any(|wall| wall.value(*at).abs() <= near) {
            continue;
        }
        let gone = volume.sample_world(*at) > 0.0;
        if shown.shades(*pixel) {
            agreement.shaded += 1;
            agreement.left += usize::from(!gone);
        } else {
            agreement.plain += 1;
            agreement.lost += usize::from(gone);
        }
    }
    (shown, agreement, app)
}

/// How far from every edge of the region a point must be to be judged.
pub(super) const JUDGE_MARGIN_PX: f32 = 8.0;

/// How near a closed cut's wall, in voxels, a point is not judged. The
/// wall is written into a field of voxels, so a point near it may go or
/// stay. Most such points are inside [`JUDGE_MARGIN_PX`] of the region's
/// edge already; not where the surface seen grazes the wall, as the edge of
/// a spur off the middle of a perspective view can: there two points 8.4
/// and 8.9 px from the edge were 0.017 and 0.027 mm from the wall, and one
/// of them, outside, went.
///
/// Two voxels, where it was one: a loop drawn at random on CI had one point
/// in 3,258 at 1.054 voxels, not shaded, and gone (issue 657). The
/// maintainer of such bounds: "I ain't gonna be mad if you set the delta to
/// 2 voxels or something".
const NEAR_THE_WALL_VOXELS: f32 = 2.0;

/// How far a twin point's mirror image may be seen from the cutter's
/// surface. The surface is found by stepping the volume's samples along
/// each ray, and the ball's surface is a fraction of a voxel off the
/// sphere, so an image is not exactly on the cutter; a pixel is about a
/// quarter of a millimetre on the ball here (arithmetic from the view).
const TWIN_OFF_CUTTER_PX: f32 = 1.0;

/// Whether `pixel` is clear enough of the edge of what `shown` shades to be
/// judged: further than [`JUDGE_MARGIN_PX`] from every edge of the region
/// and, for a closed line, from the line itself. A closed region is traced
/// on a grid ([`super::sketch_shade::STEP_PX`]) and its edge is within a
/// step of the cut's: a sliver narrower than a step may be traced as
/// nothing, and then has no edge of its own to be kept clear of. Where the
/// cut's edge meets the surface it was anchored on, it is the line.
pub(super) fn judged(shown: &SketchDrawing, pixel: Vec2) -> bool {
    clear_of_edges(&shown.region, pixel, JUDGE_MARGIN_PX)
        && (!shown.closed
            || clear_of_edges(std::slice::from_ref(&shown.line), pixel, JUDGE_MARGIN_PX))
}

/// Whether [`distance_to_edges`] is over `margin`, without measuring to an
/// edge whose box is further than that already: most are, of the hundreds
/// that a region has, for each of some 10,000 points.
fn clear_of_edges(outlines: &[Vec<Vec2>], pixel: Vec2, margin: f32) -> bool {
    // A pixel more, so that no rounding of the box decides.
    let near = Vec2::splat(margin + 1.0);
    outlines.iter().all(|outline| {
        (0..outline.len()).all(|index| {
            let edge = [outline[index], outline[(index + 1) % outline.len()]];
            pixel.cmplt(edge[0].min(edge[1]) - near).any()
                || pixel.cmpgt(edge[0].max(edge[1]) + near).any()
                || distance_to_edge(edge, pixel) > margin
        })
    })
}

/// How far `pixel` is from the nearest edge of any of `outlines`, each
/// closed.
pub(super) fn distance_to_edges(outlines: &[Vec<Vec2>], pixel: Vec2) -> f32 {
    outlines
        .iter()
        .flat_map(|outline| {
            (0..outline.len()).map(move |index| {
                distance_to_edge([outline[index], outline[(index + 1) % outline.len()]], pixel)
            })
        })
        .fold(f32::INFINITY, f32::min)
}

fn distance_to_edge([a, b]: [Vec2; 2], pixel: Vec2) -> f32 {
    let along = b - a;
    let t = ((pixel - a).dot(along) / along.length_squared().max(1.0e-12)).clamp(0.0, 1.0);
    pixel.distance(a + along * t)
}

/// `corners` as the pointer reports a hand drawing straight between them:
/// a point every 3 px.
pub(super) fn dense(corners: &[Vec2]) -> Vec<Vector> {
    let mut out = vec![corners[0]];
    for pair in corners.windows(2) {
        let steps = (pair[0].distance(pair[1]) / 3.0).ceil().max(1.0) as usize;
        out.extend((1..=steps).map(|step| pair[0].lerp(pair[1], step as f32 / steps as f32)));
    }
    out.into_iter().map(|p| Vector::new(p.x, p.y)).collect()
}

/// The reviewer's U across the ball: down, across and up, its arms leaning
/// in by `lean` degrees at the top.
fn u_drawn(lean: f32) -> Vec<Vector> {
    let slant = lean.to_radians().tan();
    let (top, bottom) = (120.0, 460.0);
    let rise = bottom - top;
    dense(&[
        Vec2::new(240.0 + rise * slant, top),
        Vec2::new(240.0, bottom),
        Vec2::new(560.0, bottom),
        Vec2::new(560.0 - rise * slant, top),
    ])
}

/// `path` with a hook of `length` pixels at its end, turned `degrees` from
/// the way it was going.
fn hooked(mut path: Vec<Vector>, length: f32, degrees: f32) -> Vec<Vector> {
    let pixel = |at: Vector| Vec2::new(at.x, at.y);
    let (before, last) = (pixel(path[path.len() - 2]), pixel(path[path.len() - 1]));
    let way = Vec2::from_angle(degrees.to_radians()).rotate((last - before).normalize());
    let steps = (length / 2.0).ceil() as usize;
    path.extend((1..=steps).map(|step| {
        let at = last + way * length * step as f32 / steps as f32;
        Vector::new(at.x, at.y)
    }));
    path
}

/// A C round `centre`, from the angle `from` the long way round to `from`
/// less `gap` radians, which leaves its ends `2 r sin(gap / 2)` apart.
pub(super) fn c_drawn(centre: Vec2, radius: f32, from: f32, gap: f32) -> Vec<Vector> {
    let steps = 200;
    (0..=steps)
        .map(|step| {
            let angle = from + (std::f32::consts::TAU - gap) * step as f32 / steps as f32;
            let at = centre + Vec2::from_angle(angle) * radius;
            Vector::new(at.x, at.y)
        })
        .collect()
}

/// **What is shaded is what goes**, for the lines the review of the first
/// round drew: the U leaning in by 0 to 10 degrees (seen down the ball's z
/// axis, as the review saw it), which at 1 to 3 degrees shaded one side
/// and cut the other; the long bow and the short one with a hook at the
/// release; and a C whose gap is 77.6, 155.3 and 212.1 px, and 30 px, just
/// over the reach at which a release closes the line.
#[test]
fn the_shading_is_the_cut_for_the_reviewers_lines() {
    let mut cases: Vec<(String, Hani, Vec<Vector>)> = Vec::new();
    for lean in 0..=10 {
        let mut app = cut_armed(Shape::Freehand);
        app.camera.yaw = 0.0;
        app.camera.pitch = 0.0;
        app.publish_camera();
        cases.push((format!("U leaning in {lean} degrees"), app, u_drawn(lean as f32)));
    }
    let long = bowed_drag(0.05, 0.95, 0.5, -45.0);
    for (length, degrees) in
        [(0.0, 0.0), (6.0, 90.0), (16.0, 90.0), (10.0, -90.0), (10.0, 150.0), (20.0, 180.0)]
    {
        let path = hooked(long.clone(), length, degrees);
        cases.push((
            format!("long bow, hook {length} px at {degrees}"),
            cut_armed(Shape::Freehand),
            path,
        ));
    }
    let short = bowed_drag(0.35, 0.6, 0.5, 45.0);
    for (length, degrees) in [(10.0, 90.0), (10.0, -90.0), (12.0, 180.0)] {
        let path = hooked(short.clone(), length, degrees);
        cases.push((
            format!("short bow, hook {length} px at {degrees}"),
            cut_armed(Shape::Freehand),
            path,
        ));
    }
    let middle = Vec2::new(400.0, 300.0);
    for gap in [30.0_f32, 60.0, 90.0] {
        let path = c_drawn(middle, 150.0, (gap / 2.0).to_radians(), gap.to_radians());
        cases.push((format!("C, gap {gap} degrees"), cut_armed(Shape::Freehand), path));
    }
    let narrow = 2.0 * (15.0_f32 / 150.0).asin();
    cases.push((
        "C, gap 30 px".into(),
        cut_armed(Shape::Freehand),
        c_drawn(middle, 150.0, narrow / 2.0, narrow),
    ));
    for (case, app, path) in cases {
        let (_, agreement, app) = shaded_and_cut(app, &path);
        assert!(app.unsaved, "{case}: nothing was cut: {}", app.status);
        assert!(agreement.shaded + agreement.plain > 1000, "{case}: the probes missed the ball");
        assert_eq!(agreement.left, 0, "{case}: shaded and left: {agreement:?} ({})", app.status);
        assert_eq!(
            agreement.lost, 0,
            "{case}: not shaded and gone: {agreement:?} ({})",
            app.status
        );
    }
}

/// An open line of any of the kinds the review drew, anywhere in the view.
pub(super) fn any_open_line() -> impl Strategy<Value = (String, Vec<Vector>)> {
    use std::f32::consts::TAU;
    let centre = (250.0f32..550.0, 200.0f32..400.0).prop_map(|(x, y)| Vec2::new(x, y));
    let bow = (centre.clone(), 0.0..TAU, 60.0f32..700.0, -150.0f32..150.0).prop_map(
        |(middle, turn, chord, bow)| {
            (format!("bow {bow:.0} on {chord:.0} at {turn:.2}"), bowed(middle, turn, chord, bow))
        },
    );
    let u = (centre.clone(), 0.0..TAU, -10.0f32..45.0, hani_core::testing::float_in(0.4..1.1))
        .prop_map(|(middle, turn, lean, scale)| {
            (format!("U leaning {lean:.1} turned {turn:.2}"), u_turned(middle, turn, lean, scale))
        });
    let c = (centre.clone(), 80.0f32..200.0, 0.0..TAU, 30.0f32..150.0, any::<bool>()).prop_map(
        |(middle, radius, from, apart, backwards)| {
            let gap = 2.0 * (apart / (2.0 * radius)).min(1.0).asin();
            let mut path = pixels(&c_drawn(middle, radius, from, gap));
            if backwards {
                path.reverse();
            }
            (format!("C r {radius:.0} gap {apart:.0} px from {from:.2}"), path)
        },
    );
    let hook = (bow.clone(), 2.0f32..20.0, -180.0f32..180.0).prop_map(
        |((name, points), length, degrees)| {
            let path =
                hooked(points.iter().map(|p| Vector::new(p.x, p.y)).collect(), length, degrees);
            (format!("{name}, hook {length:.0} px at {degrees:.0}"), pixels(&path))
        },
    );
    let crossing =
        prop::collection::vec((40.0f32..760.0, 40.0f32..560.0), 3..7).prop_map(|corners| {
            let corners: Vec<Vec2> = corners.into_iter().map(|(x, y)| v(x, y)).collect();
            (format!("crossing {corners:?}"), pixels(&dense(&corners)))
        });
    prop_oneof![bow.prop_map(|(name, points)| (name, points)), u, c, hook, crossing].prop_map(
        |(name, points)| {
            // Kept inside the view: the pointer leaving it is ticket 398.
            let inside = points
                .iter()
                .map(|p| Vector::new(p.x.clamp(2.0, SIZE.x - 2.0), p.y.clamp(2.0, SIZE.y - 2.0)))
                .collect();
            (name, inside)
        },
    )
}

/// The bow of [`any_open_line`] round `middle`: 121 points along a chord of
/// `chord` px turned `turn` radians, whose middle stands `bow` px off the
/// chord to its left (to its right for a negative `bow`), as a parabola.
fn bowed(middle: Vec2, turn: f32, chord: f32, bow: f32) -> Vec<Vec2> {
    let along = Vec2::from_angle(turn);
    let across = Vec2::new(along.y, -along.x);
    (0..=120)
        .map(|step| {
            let t = step as f32 / 120.0;
            middle + along * chord * (t - 0.5) + across * bow * 4.0 * t * (1.0 - t)
        })
        .collect()
}

/// The U of [`any_open_line`] round `middle`: down, across and up, 320 px
/// wide and 340 px high times `scale`, its arms leaning in by `lean`
/// degrees at the top, turned `turn` radians.
fn u_turned(middle: Vec2, turn: f32, lean: f32, scale: f32) -> Vec<Vec2> {
    let slant = lean.to_radians().tan();
    let corners = [
        v(-160.0 + 340.0 * slant, -170.0),
        v(-160.0, 170.0),
        v(160.0, 170.0),
        v(160.0 - 340.0 * slant, -170.0),
    ];
    let along = Vec2::from_angle(turn);
    let points = corners.map(|corner| middle + along.rotate(corner * scale));
    pixels(&dense(&points))
}

/// A closed loop of any of the kinds [`any_open_line`] draws: the line with
/// a straight run from its last point back to its first, so that its ends
/// meet and the release closes it.
pub(super) fn any_closed_loop() -> impl Strategy<Value = (String, Vec<Vector>)> {
    any_open_line().prop_map(|(name, path)| (format!("{name}, closed"), closed_loop(path)))
}

/// `path` with a straight run from its last point back to its first.
fn closed_loop(mut path: Vec<Vector>) -> Vec<Vector> {
    let (first, last) = (pixels(&path[..1])[0], pixels(&path[path.len() - 1..])[0]);
    path.extend(dense(&[last, first]).into_iter().skip(1));
    path
}

/// Whether a press at `at` lands on the navigation cube, which turns the
/// view and draws nothing: CI's run 49394364757 pressed at (715, 40),
/// inside it.
pub(super) fn on_the_cube(at: Vec2) -> bool {
    let (corner, side) = crate::navcube::corner_rect(Vec2::new(SIZE.x, SIZE.y));
    at.cmpge(corner).all() && at.cmple(corner + side).all()
}

pub(super) fn v(x: f32, y: f32) -> Vec2 {
    Vec2::new(x, y)
}

pub(super) fn pixels(path: &[Vector]) -> Vec<Vec2> {
    path.iter().map(|p| Vec2::new(p.x, p.y)).collect()
}

/// How far inside the region an open line would shade, worked straight on
/// the screen, a point must be to count as one the layer has to shade: three
/// judging margins, which is more than the drawn line and the sketch the
/// application makes of it are apart.
const SURELY_INSIDE_PX: f32 = 3.0 * JUDGE_MARGIN_PX;

/// Those of `points` the line `path`, drawn in `app` as `shown` and not yet
/// released, would shade, each with its pixel, worked straight on the screen
/// and not through the camera's picture: an open line's region with
/// `sketch::through_ends`, a closed one's inside, or with `flip` its
/// outside; those in it more than [`SURELY_INSIDE_PX`] from its edges. What
/// the layer shades is worked through the camera's picture, so a picture
/// that put every pixel in one place would shade nothing where this says
/// there is something to shade.
///
/// A closed loop takes a prism along the view and not what is inside it on
/// the glass, so a point is looked for in it where the prism has it:
/// [`on_the_anchor_s_plane`].
///
/// Nothing to shade for a closed loop the release takes for a click, asked
/// as the release asks it ([`takes_for_a_click`]): one that encloses
/// nothing.
pub(super) fn surely_shaded(
    app: &Hani,
    shown: &SketchDrawing,
    path: &[Vector],
    flip: bool,
    points: &[(Vec3, Vec2)],
) -> Vec<(Vec3, Vec2)> {
    let line = pixels(path);
    let (outline, outside) = if shown.closed {
        if takes_for_a_click(app) {
            return Vec::new();
        }
        (line, flip)
    } else {
        let reach = crate::sketch::least_reach(&line, Vec2::new(SIZE.x, SIZE.y));
        let Some(region) = crate::sketch::through_ends(&line, reach, flip) else {
            return Vec::new();
        };
        (region, false)
    };
    let looked_for: Vec<Vec2> = if shown.closed {
        on_the_anchor_s_plane(app, &shown.line, points)
    } else {
        points.iter().map(|(_, pixel)| *pixel).collect()
    };
    let outlines = [outline];
    points
        .iter()
        .zip(looked_for)
        .filter(|(_, pixel)| {
            hani_core::outline::contains(&outlines[0], *pixel) != outside
                && clear_of_edges(&outlines, *pixel, SURELY_INSIDE_PX)
        })
        .map(|(point, _)| *point)
        .collect()
}

/// The pixel at which each of `points` would be seen if it were moved along
/// the view to the depth the closed loop `line` is anchored at: inside the
/// loop there, the prism has it, whatever its own pixel is. The same pixel
/// orthographic; in perspective, further from the middle of the view the
/// further the point is behind the anchor. By the edge of the ball the two
/// are far apart: a triangle drawn on CI had 78 points of the surface seen
/// well inside it on the glass, and its prism went past most of them (issue
/// 746).
fn on_the_anchor_s_plane(app: &Hani, line: &[Vec2], points: &[(Vec3, Vec2)]) -> Vec<Vec2> {
    let axes = app.view_axes().expect("a view to draw in");
    let anchor = app.sketch_anchor(&axes, line);
    let middle = Vec2::new(SIZE.x, SIZE.y) * 0.5;
    points
        .iter()
        .map(|(at, pixel)| {
            let depth = (*at - axes.eye).dot(axes.forward);
            let further = if axes.orthographic { 1.0 } else { depth / anchor };
            middle + (*pixel - middle) * further
        })
        .collect()
}

/// Whether the release will take the Freehand loop drawn in `app` for a
/// click, and refuse it: the sketch as the release will take it spans less
/// than `CLICK_SLOP_PX`, the question `Sketcher::finished` asks. A loop that
/// strays no more than `sketch::FIT_PX` (3 px) from a line out and back is
/// fitted as that line, whose out and back `sketch::cleaned` takes away,
/// leaving one point: it encloses nothing, and shades and takes nothing
/// (issue 563). Asked of the sketch and not of the path drawn, of which the
/// application keeps the points `sketch::PATH_SPACING_PX` apart alone: for a
/// loop as thin as that, which points they are decides it (issue 746).
fn takes_for_a_click(app: &Hani) -> bool {
    let picture = app.sketch.sketcher.picture().expect("nothing is being drawn");
    !picture.sketch.spans(CLICK_SLOP_PX)
}

/// Fewer points than this surely shaded and a case is not asked to have
/// shaded anything: a sliver of the ball at the edge of a region.
pub(super) const ENOUGH_TO_SHADE: usize = 20;

/// Whether the layer shaded what the line, worked on the screen, surely
/// shades: nine in ten of those points. Not every one, as a point by the
/// edge of the ball may be on a side of the layer's grid with no surface at
/// its other end: of 1,349 closed loops drawn at random the worst missed one
/// of 170 (measured). Some of them would not be enough: worked on the glass
/// alone, 5 of the 78 of issue 746 are shaded.
pub(super) fn shaded_as_worked(surely: usize, of_surely: usize) -> bool {
    10 * of_surely >= 9 * surely
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 16, ..ProptestConfig::default() })]

    /// **What is shaded is what goes, for any open line**: bows, a U at
    /// any lean and turn, a C either way round with its gap from just over
    /// the closing reach, a hook of up to 20 px at any angle, and lines
    /// that cross themselves, drawn Freehand and released in a new
    /// document's view, in perspective and orthographic (issue 416). A
    /// point further than 8 px from every edge of the region goes if it is
    /// shaded and stays if it is not.
    #[test]
    fn the_shading_is_the_cut_for_any_open_line(
        (case, path) in any_open_line(),
        orthographic in any::<bool>(),
    ) {
        open_line_cut_as_shaded(&case, &path, orthographic)?;
    }

    /// **What is shaded is what goes, for any closed loop**: the lines of
    /// [`any_open_line`] with their ends joined, drawn Freehand with Flip
    /// and Through each on or off, in perspective and orthographic, and
    /// released in a new document's view. Judged at the points
    /// [`judged_for_a_closed_loop`] gives, those just under the surface
    /// seen: one further than 8 px from every edge of the region goes if it
    /// is shaded and stays if it is not. In perspective the cut is a prism
    /// along the view and the outline on the glass is a cone from the eye,
    /// so the layer shades what the prism takes of what is seen (issue
    /// 399), and the far side, which is not seen, is not judged.
    ///
    /// A loop within 3 px of a line out and back encloses nothing and is
    /// asked to shade and take nothing: the measure is the release's own,
    /// [`takes_for_a_click`], and
    /// [`a_loop_that_encloses_nothing_cuts_nothing`] holds the rule.
    #[test]
    fn the_shading_is_the_cut_for_any_closed_loop(
        (case, path) in any_closed_loop(),
        how in any_way_of_drawing(),
    ) {
        closed_loop_cut_as_shaded(&case, &path, how)?;
    }
}

/// [`the_shading_is_the_cut_for_any_open_line`] for one line, `case` its
/// name, in an orthographic view or in perspective.
fn open_line_cut_as_shaded(case: &str, path: &[Vector], orthographic: bool) -> TestCaseResult {
    // Ends that meet close the line, which is then a loop and not open:
    // closed loops are [`the_shading_is_the_cut_for_any_closed_loop`]'s.
    let (first, last) = (pixels(&path[..1])[0], pixels(&path[path.len() - 1..])[0]);
    prop_assume!(first.distance(last) > crate::sketch::CLOSE_REACH_PX + 4.0);
    prop_assume!(!on_the_cube(first));
    let mut app = cut_armed(Shape::Freehand);
    update(&mut app, Message::Lens(crate::message::LensMessage::Perspective(!orthographic)));
    let (shown, agreement, app) = shaded_and_cut(app, path);
    prop_assert!(!shown.closed, "{}: the line closed", case);
    cut_as_shaded(&format!("{case} ortho {orthographic}"), &agreement, &app)
}

/// How a closed loop is drawn by the closed-loop tests: Flip, Through and
/// the view's projection.
#[derive(Debug, Clone, Copy)]
pub(super) struct Drawn {
    pub flip: bool,
    pub through: bool,
    pub orthographic: bool,
}

impl Drawn {
    /// Each of the eight ways.
    pub(super) fn every() -> impl Iterator<Item = Drawn> {
        (0..8).map(|bits| Drawn {
            flip: bits & 1 != 0,
            through: bits & 2 != 0,
            orthographic: bits & 4 != 0,
        })
    }

    /// The four ways in perspective.
    pub(super) fn in_perspective() -> impl Iterator<Item = Drawn> {
        Self::every().filter(|how| !how.orthographic)
    }

    /// Whether the closed loop takes the same at every depth along a sight
    /// line: sight lines parallel, and the prism endless.
    pub(super) fn alike_at_every_depth(self) -> bool {
        self.orthographic && (self.through || self.flip)
    }
}

/// Any of [`Drawn::every`].
pub(super) fn any_way_of_drawing() -> impl Strategy<Value = Drawn> {
    (any::<bool>(), any::<bool>(), any::<bool>()).prop_map(|(flip, through, orthographic)| Drawn {
        flip,
        through,
        orthographic,
    })
}

/// How far under the surface seen a point is judged, in voxels: deep
/// enough to be solid before a cut, shallow enough to be where the surface
/// is seen.
const BENEATH_VOXELS: f32 = 1.5;

/// Pixels between the points [`under_the_surface_seen`] looks through,
/// off the layer's own grid (`sketch_shade::STEP_PX`) so that most lie
/// between its points.
const SEEN_STEP_PX: f32 = 5.0;

/// A point [`BENEATH_VOXELS`] under the first surface of the drawn bodies
/// seen through each of a grid of pixels over the view, with its pixel,
/// where the point is solid: what is seen, which is all a layer over the
/// view can show (issue 399).
///
/// Some 19,000 rays, the same ones for every line drawn over the same bodies
/// in the same view: the last few answers are kept, each with what it was
/// worked out from, and one is given again only where all of that is the same,
/// the field to the bit (issue 631).
pub(super) fn under_the_surface_seen(app: &Hani) -> Vec<(Vec3, Vec2)> {
    use hani_core::testing::same_bricks_and_field;
    struct Seen {
        camera: crate::camera::OrbitCamera,
        bodies: Vec<hani_core::Volume>,
        points: Vec<(Vec3, Vec2)>,
    }
    const KEPT: usize = 6;
    static KNOWN: std::sync::Mutex<Vec<Seen>> = std::sync::Mutex::new(Vec::new());
    let bodies = app.drawn_bodies();
    let volumes: Vec<&hani_core::Volume> =
        bodies.iter().filter_map(|body| app.doc.volume(*body)).collect();
    // Held while the points are worked out, so that two tests at one time do
    // not both work out the same.
    let mut known = KNOWN.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let same = |seen: &Seen| {
        seen.camera == app.camera
            && seen.bodies.len() == volumes.len()
            && seen.bodies.iter().zip(&volumes).all(|(was, now)| {
                was.voxel_size() == now.voxel_size() && same_bricks_and_field(was, now)
            })
    };
    if let Some(seen) = known.iter().find(|seen| same(seen)) {
        return seen.points.clone();
    }
    let points = look_under_the_surface(app);
    if known.len() == KEPT {
        known.remove(0);
    }
    let bodies = volumes.iter().map(|volume| volume.shape_only()).collect();
    known.push(Seen { camera: app.camera, bodies, points: points.clone() });
    points
}

/// [`under_the_surface_seen`], worked out.
fn look_under_the_surface(app: &Hani) -> Vec<(Vec3, Vec2)> {
    let bodies = app.drawn_ray_bodies();
    let size = Vec2::new(SIZE.x, SIZE.y);
    let below = BENEATH_VOXELS * app.doc.voxel_size();
    let mut points = Vec::new();
    let (columns, rows) = ((SIZE.x / SEEN_STEP_PX) as i32, (SIZE.y / SEEN_STEP_PX) as i32);
    for row in 0..rows {
        for column in 0..columns {
            let pixel = (Vec2::new(column as f32, row as f32) + 0.5) * SEEN_STEP_PX;
            let (origin, ray) = app.camera.ray_through_pixel(pixel, size);
            let Some(enter) =
                super::cutting::first_surface_of(&bodies, origin, ray, app.camera.reach())
            else {
                continue;
            };
            let at = origin + ray * (enter + below);
            if bodies.iter().any(|body| body.volume().sample_world(at) < 0.0) {
                points.push((at, pixel));
            }
        }
    }
    points
}

/// The points kept are for the field they were found in: with one voxel
/// under the view changed, they are what a look over it finds and not what
/// was kept.
#[test]
fn one_voxel_changed_gives_other_points_under_the_surface() {
    let how = Drawn { flip: false, through: false, orthographic: false };
    let mut app = closed_cut_armed(how);
    let before = under_the_surface_seen(&app);
    let voxel = app.doc.voxel_size();
    // The point nearest a voxel, which it is then read from most.
    let from_a_voxel = |at: Vec3| (at / voxel - (at / voxel).round()).length_squared();
    let (at, _) = *before
        .iter()
        .min_by(|(one, _), (other, _)| from_a_voxel(*one).total_cmp(&from_a_voxel(*other)))
        .expect("the ball is in the view");
    let changed = (at / voxel).round() * voxel;
    let volume = app.doc.active_volume_mut();
    volume.edit_box(changed, changed, |position, was| {
        if position.distance(changed) < voxel * 0.5 { hani_core::brick::OUTSIDE } else { was }
    });
    let after = under_the_surface_seen(&app);
    assert_ne!(after, before, "a voxel taken away under the view changed no point");
    assert_eq!(after, look_under_the_surface(&app), "points of another field");
}

/// The points a closed loop drawn as `how` is judged at, each with its
/// pixel: those [`under_the_surface_seen`]; and where the loop takes the
/// same at every depth, the inside of the ball besides.
pub(super) fn judged_for_a_closed_loop(app: &Hani, how: Drawn) -> Vec<(Vec3, Vec2)> {
    let mut points = under_the_surface_seen(app);
    if how.alike_at_every_depth() {
        points.extend(inside_the_ball(app));
    }
    points
}

/// [`the_shading_is_the_cut_for_any_closed_loop`] for one loop, `case` its
/// name, drawn as `how`.
pub(super) fn closed_loop_cut_as_shaded(case: &str, path: &[Vector], how: Drawn) -> TestCaseResult {
    prop_assume!(!on_the_cube(pixels(&path[..1])[0]));
    closed_loop_cut_as_shaded_in(closed_cut_armed(how), case, path, how)
}

/// As [`closed_loop_cut_as_shaded`], in `app` as it is, armed as `how`.
pub(super) fn closed_loop_cut_as_shaded_in(
    app: Hani,
    case: &str,
    path: &[Vector],
    how: Drawn,
) -> TestCaseResult {
    let points = judged_for_a_closed_loop(&app, how);
    let (shown, agreement, app) = shaded_and_cut_of(app, path, &points);
    prop_assert!(shown.closed, "{}: the loop did not close", case);
    cut_as_shaded(&format!("{case} {how:?}"), &agreement, &app)
}

/// The cut armed as [`the_shading_is_the_cut_for_any_closed_loop`] draws:
/// Freehand, and Flip, Through and the projection as `how`.
pub(super) fn closed_cut_armed(how: Drawn) -> Hani {
    let mut app = cut_armed(Shape::Freehand);
    armed_as(&mut app, how);
    ball_seen(&mut app, how.orthographic);
    app
}

/// The cut in `app` set as `how` says.
pub(super) fn armed_as(app: &mut Hani, how: Drawn) {
    update(app, Message::Lens(crate::message::LensMessage::Perspective(!how.orthographic)));
    update(app, Message::Sketch(SketchMessage::Through(how.through)));
    update(app, Message::Sketch(SketchMessage::Flip(how.flip)));
}

/// Whether a cut agreed with its shading: no point shaded and left, none
/// not shaded and gone, and something shaded and cut where the line,
/// worked on the screen, has `to_shade` points to shade.
fn cut_as_shaded(case: &str, agreement: &Agreement, app: &Hani) -> TestCaseResult {
    prop_assert_eq!(
        agreement.left,
        0,
        "{}: shaded and left: {:?} ({})",
        case,
        agreement,
        app.status
    );
    prop_assert_eq!(
        agreement.lost,
        0,
        "{}: not shaded and gone: {:?} ({})",
        case,
        agreement,
        app.status
    );
    // Agreeing is not enough: a layer that shades nothing agrees with a
    // cut that takes nothing. Where the line, worked on the screen,
    // surely shades the ball, the layer shaded it and the cut took it.
    if agreement.surely >= ENOUGH_TO_SHADE {
        prop_assert!(
            shaded_as_worked(agreement.surely, agreement.of_surely) && app.unsaved,
            "{}: {} points to shade, and shaded {:?}, unsaved {} ({})",
            case,
            agreement.surely,
            agreement,
            app.unsaved,
            app.status
        );
    }
    Ok(())
}

/// The U the re-check of pull request 549 drew (seed 829f50da): the U of
/// [`any_open_line`] round (250, 200), leaning in 25.92 degrees at a
/// scale of 0.4, which leaves its ends 4.2 px apart, so that it closes.
/// Drawn in perspective while the layer shaded the outline on the glass,
/// 176 of its 325 shaded points stayed and 76 points not shaded went
/// (issues 554 and 399).
pub(super) fn the_review_s_u() -> Vec<Vector> {
    let path = u_turned(v(250.0, 200.0), 0.0, 25.92, 0.4);
    path.into_iter().map(|p| Vector::new(p.x, p.y)).collect()
}

/// The properties above ask a line to have shaded something only where it
/// surely shades [`ENOUGH_TO_SHADE`] points, so they would pass, asking
/// nothing, if no line did. Of the lines they draw, most do (issue 420).
#[test]
fn most_lines_drawn_are_asked_to_shade() {
    use proptest::strategy::ValueTree;
    let mut runner = proptest::test_runner::TestRunner::deterministic();
    let mut asked = [0; 2];
    const DRAWN: usize = 12;
    for at in 0..DRAWN {
        let how = Drawn { flip: false, through: true, orthographic: at % 2 == 0 };
        let open = any_open_line().new_tree(&mut runner).expect("a line").current().1;
        let closed = any_closed_loop().new_tree(&mut runner).expect("a loop").current().1;
        for (kind, path) in [open, closed].into_iter().enumerate() {
            let (_, agreement, _) = shaded_and_cut(closed_cut_armed(how), &path);
            asked[kind] += usize::from(agreement.surely >= ENOUGH_TO_SHADE);
        }
    }
    assert!(asked.iter().all(|asked| 3 * asked >= 2 * DRAWN), "{asked:?} of {DRAWN} asked");
}

/// [`the_review_s_u`], closed, is cut as it is shaded, in perspective and
/// orthographic, with Flip and Through each off and on.
#[test]
fn the_review_s_closed_u_is_cut_as_shaded() {
    let path = the_review_s_u();
    let (first, last) = (pixels(&path[..1])[0], pixels(&path[path.len() - 1..])[0]);
    assert!(first.distance(last) < 4.5, "the U's ends are {} px apart", first.distance(last));
    for how in Drawn::every() {
        closed_loop_cut_as_shaded("the review's U", &path, how).unwrap();
    }
}

/// The loop [`the_shading_is_the_cut_for_any_closed_loop`] failed on at
/// c63c8cd (seed 51473a33, issue 563), a bow of 2 px on a chord of 246 px
/// closed by its chord, and what it shrank to, a bow of none on 60 px: a
/// line out and back. Both are fitted as a line out and back and enclose
/// nothing.
pub(super) fn loops_of_no_area() -> [(&'static str, Vec<Vector>); 2] {
    let closed = |points: Vec<Vec2>| {
        closed_loop(points.into_iter().map(|p| Vector::new(p.x, p.y)).collect())
    };
    [
        ("bow -2 on 246 at 2.19, closed", closed(bowed(v(545.5, 277.3), 2.19, 246.0, -2.0))),
        ("bow 0 on 60 at 0.00, closed", closed(bowed(v(250.0, 200.0), 0.0, 60.0, 0.0))),
    ]
}

/// **A loop that encloses nothing cuts nothing**, with Flip off or on:
/// the layer shades nothing while [`loops_of_no_area`] are drawn, and the
/// release refuses each as it refuses a click. The body is as it was,
/// nothing is recorded for undo and the document is not changed. And
/// [`the_shading_is_the_cut_for_any_closed_loop`] holds for them.
#[test]
fn a_loop_that_encloses_nothing_cuts_nothing() {
    for (case, path) in loops_of_no_area() {
        for flip in [false, true] {
            let how = Drawn { flip, through: true, orthographic: true };
            let (app, untouched) = (closed_cut_armed(how), closed_cut_armed(how));
            let entries = app.history.stats().undo_entries;
            let (shown, agreement, app) = shaded_and_cut(app, &path);
            assert!(shown.closed, "{case} flip {flip}: the loop did not close");
            assert!(shown.region.is_empty(), "{case} flip {flip}: shaded {:?}", agreement);
            assert_eq!(
                app.status, "cut cancelled: the shape encloses nothing",
                "{case} flip {flip}"
            );
            assert!(!app.unsaved, "{case} flip {flip}: the document was changed");
            assert_eq!(app.history.stats().undo_entries, entries, "{case} flip {flip}");
            assert!(same_field(&app, &untouched), "{case} flip {flip}: the body was cut");
            closed_loop_cut_as_shaded(case, &path, how).unwrap();
        }
    }
}

/// The line [`the_shading_is_the_cut_for_any_open_line`] failed on when an
/// open line became the straight line through its ends, in pull request 396
/// (issue 387), as it shrank: a flat bow of 60 px, drawn in perspective,
/// which was then the only view the property drew in. Its seed drew it from
/// the strategy before `float_in`, which draws another from the same seed
/// (issue 534).
///
/// The other line recorded then, a U whose ends are 4.2 px apart, closes
/// since that pull request: it is [`the_review_s_closed_u_is_cut_as_shaded`].
#[test]
fn the_open_line_once_cut_wrong_is_cut_as_shaded() {
    let path: Vec<Vector> = FLAT_BOW.iter().map(|&(x, y)| Vector::new(x, y)).collect();
    open_line_cut_as_shaded("bow 0 on 60 at 0.00", &path, false).unwrap();
}

/// The path of the bow of [`the_open_line_once_cut_wrong_is_cut_as_shaded`].
const FLAT_BOW: [(f32, f32); 121] = [
    (220.0, 200.0),
    (220.5, 200.0),
    (221.0, 200.0),
    (221.5, 200.0),
    (222.0, 200.0),
    (222.5, 200.0),
    (223.0, 200.0),
    (223.5, 200.0),
    (224.0, 200.0),
    (224.5, 200.0),
    (225.0, 200.0),
    (225.5, 200.0),
    (226.0, 200.0),
    (226.5, 200.0),
    (227.0, 200.0),
    (227.5, 200.0),
    (228.0, 200.0),
    (228.5, 200.0),
    (229.0, 200.0),
    (229.5, 200.0),
    (230.0, 200.0),
    (230.5, 200.0),
    (231.0, 200.0),
    (231.5, 200.0),
    (232.0, 200.0),
    (232.5, 200.0),
    (233.0, 200.0),
    (233.5, 200.0),
    (234.0, 200.0),
    (234.5, 200.0),
    (235.0, 200.0),
    (235.5, 200.0),
    (236.0, 200.0),
    (236.5, 200.0),
    (237.0, 200.0),
    (237.5, 200.0),
    (238.0, 200.0),
    (238.5, 200.0),
    (239.0, 200.0),
    (239.5, 200.0),
    (240.0, 200.0),
    (240.5, 200.0),
    (241.0, 200.0),
    (241.5, 200.0),
    (242.0, 200.0),
    (242.5, 200.0),
    (243.0, 200.0),
    (243.5, 200.0),
    (244.0, 200.0),
    (244.5, 200.0),
    (245.0, 200.0),
    (245.5, 200.0),
    (246.0, 200.0),
    (246.5, 200.0),
    (247.0, 200.0),
    (247.5, 200.0),
    (248.0, 200.0),
    (248.5, 200.0),
    (249.0, 200.0),
    (249.5, 200.0),
    (250.0, 200.0),
    (250.5, 200.0),
    (251.0, 200.0),
    (251.5, 200.0),
    (252.0, 200.0),
    (252.5, 200.0),
    (253.0, 200.0),
    (253.5, 200.0),
    (254.0, 200.0),
    (254.5, 200.0),
    (255.0, 200.0),
    (255.5, 200.0),
    (256.0, 200.0),
    (256.5, 200.0),
    (257.0, 200.0),
    (257.5, 200.0),
    (258.0, 200.0),
    (258.5, 200.0),
    (259.0, 200.0),
    (259.5, 200.0),
    (260.0, 200.0),
    (260.5, 200.0),
    (261.0, 200.0),
    (261.5, 200.0),
    (262.0, 200.0),
    (262.5, 200.0),
    (263.0, 200.0),
    (263.5, 200.0),
    (264.0, 200.0),
    (264.5, 200.0),
    (265.0, 200.0),
    (265.5, 200.0),
    (266.0, 200.0),
    (266.5, 200.0),
    (267.0, 200.0),
    (267.5, 200.0),
    (268.0, 200.0),
    (268.5, 200.0),
    (269.0, 200.0),
    (269.5, 200.0),
    (270.0, 200.0),
    (270.5, 200.0),
    (271.0, 200.0),
    (271.5, 200.0),
    (272.0, 200.0),
    (272.5, 200.0),
    (273.0, 200.0),
    (273.5, 200.0),
    (274.0, 200.0),
    (274.5, 200.0),
    (275.0, 200.0),
    (275.5, 200.0),
    (276.0, 200.0),
    (276.5, 200.0),
    (277.0, 200.0),
    (277.5, 200.0),
    (278.0, 200.0),
    (278.5, 200.0),
    (279.0, 200.0),
    (279.5, 200.0),
    (280.0, 200.0),
];

/// **The leftovers, and the short bow.** Drags across the ball that bow
/// past the old straightness tolerance (10 px, or 6% of the chord) and turn
/// nowhere sharply: one bowed 45 px down on a chord of 200 px across the
/// middle of the ball, both its ends on the ball, and one bowed up across
/// the whole view, drawn as a Line and Freehand.
///
/// Two judgements, each of points more than 8 px on the screen from where
/// it changes, at every depth:
///
/// * what the layer shaded at the release goes, and what it did not stays;
/// * everything above the straight line through the drag's ends and outside
///   the bow goes, and nothing below it and outside the bow is touched; in
///   the bow, a Freehand line takes the other side from outside it, which
///   is all of a bow downwards and none of a bow upwards, and a Line,
///   which is straight, takes what is above its ends.
#[test]
fn a_bowed_drag_takes_the_whole_of_its_side() {
    let cases = [(0.35_f32, 0.6_f32, 45.0_f32), (0.05, 0.95, -45.0)];
    for (shape, (from, to, bow)) in
        SHAPES.into_iter().flat_map(|shape| cases.map(|case| (shape, case)))
    {
        let case = format!("{} {from} to {to}, bow {bow}", shape.name());
        let points = inside_the_ball(&cut_armed(shape));
        let path = bowed_drag(from, to, 0.5, bow);
        let (_, agreement, app) = shaded_and_cut(cut_armed(shape), &path);
        assert!(app.unsaved, "{case}: nothing was cut: {}", app.status);
        assert!(
            agreement.shaded > 100 && agreement.plain > 100,
            "{case}: the probes missed the ball"
        );
        assert_eq!(agreement.left, 0, "{case}: shaded and left: {agreement:?} ({})", app.status);
        assert_eq!(agreement.lost, 0, "{case}: not shaded and gone: {agreement:?}");

        let margin = 8.0;
        let drawn = pixels(&path);
        let chord_y = SIZE.y / 2.0;
        let volume = app.doc.active_volume();
        let (mut left, mut taken, mut lost, mut kept) = (0, 0, 0, 0);
        for (at, pixel) in &points {
            let near_bow = shape == Shape::Freehand
                && crate::sketch::distance_to_path(*pixel, &drawn) <= margin;
            if (pixel.y - chord_y).abs() <= margin || near_bow {
                continue;
            }
            // The bow closed by its chord, and only a Freehand line has one.
            let in_bow = shape == Shape::Freehand && hani_core::outline::contains(&drawn, *pixel);
            let above = pixel.y < chord_y;
            let gone = volume.sample_world(*at) > 0.0;
            if above != in_bow {
                taken += 1;
                left += usize::from(!gone);
            } else {
                kept += 1;
                lost += usize::from(gone);
            }
        }
        assert!(taken > 100 && kept > 100, "{case}: the probes missed the ball");
        assert_eq!(left, 0, "{case}: {left} of {taken} points to go were left ({})", app.status);
        assert_eq!(lost, 0, "{case}: {lost} of {kept} points to stay went");
    }
}

/// **An open line cuts in an orthographic view** (issue 416), off the
/// middle of the view: a Line straight across the row two fifths of the way
/// down takes everything of the ball above it on the screen and nothing
/// below, and the layer shaded what went. A view whose pixels all fell on
/// one point of the picture would shade nothing and cut nothing, which the
/// property test of the shading, agreeing with itself, does not see.
#[test]
fn an_open_line_cuts_in_an_orthographic_view() {
    let mut app = cut_armed(Shape::Line);
    update(&mut app, Message::Lens(crate::message::LensMessage::Perspective(false)));
    assert!(app.camera.orthographic, "the view did not turn orthographic");
    let row = 0.4;
    let points = inside_the_ball(&app);
    let (_, agreement, app) = shaded_and_cut(app, &bowed_drag(0.05, 0.95, row, 0.0));
    assert!(app.unsaved, "nothing was cut: {}", app.status);
    assert!(agreement.shaded > 100 && agreement.plain > 100, "{agreement:?} ({})", app.status);
    assert_eq!((agreement.left, agreement.lost), (0, 0), "{agreement:?} ({})", app.status);

    let chord_y = SIZE.y * row;
    let volume = app.doc.active_volume();
    let (mut left, mut taken, mut lost, mut kept) = (0, 0, 0, 0);
    for (at, pixel) in points.iter().filter(|(_, pixel)| (pixel.y - chord_y).abs() > 8.0) {
        let gone = volume.sample_world(*at) > 0.0;
        if pixel.y < chord_y {
            taken += 1;
            left += usize::from(!gone);
        } else {
            kept += 1;
            lost += usize::from(gone);
        }
    }
    assert!(taken > 100 && kept > 100, "the probes missed the ball: {taken} above, {kept} below");
    assert_eq!((left, lost), (0, 0), "{left} of {taken} above left, {lost} of {kept} below went");
}

/// **A press on the navigation cube draws nothing.** CI's run 49394364757
/// of `the_shading_is_the_cut_for_any_open_line` pressed at (715, 40),
/// inside the cube in the view's top right corner, and ran left along
/// y = 40: the cube took the press, as it should, and no sketch was drawn.
/// The property now presses off the cube; this holds what it found.
#[test]
fn a_press_on_the_navigation_cube_draws_no_sketch() {
    let mut app = cut_armed(Shape::Freehand);
    let path = dense(&[v(715.0599, 40.0), v(40.0, 40.0)]);
    press(&mut app, path[0]);
    for at in &path[1..] {
        app.on_pointer(PointerEvent::Moved { position: *at, size: SIZE });
    }
    assert!(app.sketch_drawing().is_none(), "a press on the cube drew a sketch");
    release(&mut app);
    assert!(!app.unsaved, "a press on the cube cut: {}", app.status);
}

/// **Ends within the closing reach close a Freehand line**, whether or not
/// the pointer ever left the reach. The review of the second round drew a
/// 12 px circle with its ends 2 px apart: it stayed open, its chord of
/// 2 px chose a side by chance, and it took 5555 of 10395 points of the
/// ball. Closed, it is a small pit or is refused for its area: the shading
/// says it is closed before the release, and the release takes less than a
/// hundredth of the ball. A short straight stroke inside the reach is a
/// loop of no area: refused, with its status line, and nothing cut.
#[test]
fn ends_within_the_closing_reach_close_the_line() {
    let app = cut_armed(Shape::Freehand);
    let size = Vec2::new(SIZE.x, SIZE.y);
    let middle = app.camera.pixel_of(Vec3::ZERO, size).expect("off the view");
    let gap = 2.0 * (1.0f32 / 12.0).asin();
    let small = c_drawn(middle, 12.0, 0.3, gap);
    let ends = pixels(&small[..1])[0].distance(pixels(&small[small.len() - 1..])[0]);
    assert!((ends - 2.0).abs() < 0.01, "the circle's ends are {ends} px apart");
    let points = inside_the_ball(&app);
    let mut app = app;
    press(&mut app, small[0]);
    for at in &small[1..] {
        app.on_pointer(PointerEvent::Moved { position: *at, size: SIZE });
    }
    let shown = app.sketch_drawing().expect("nothing was drawn");
    assert!(shown.closed, "the small circle is shaded open");
    assert!(shown.shades(middle), "the small circle's inside is not shaded");
    assert!(!shown.shades(middle + Vec2::X * 40.0), "the small circle shades outside itself");
    release(&mut app);
    let volume = app.doc.active_volume();
    let gone = points.iter().filter(|(at, _)| volume.sample_world(*at) > 0.0).count();
    assert!(
        gone * 100 < points.len(),
        "the small circle took {gone} of {} points ({})",
        points.len(),
        app.status
    );

    let mut app = cut_armed(Shape::Freehand);
    let short = dense(&[middle, middle + Vec2::new(20.0, 0.0)]);
    press(&mut app, short[0]);
    for at in &short[1..] {
        app.on_pointer(PointerEvent::Moved { position: *at, size: SIZE });
    }
    assert!(app.sketch_drawing().is_some_and(|shown| shown.closed), "the short stroke is open");
    release(&mut app);
    assert!(!app.unsaved, "the short stroke cut: {}", app.status);
    assert!(app.status.contains("cancelled"), "no status for the short stroke: {}", app.status);
}

/// The point of the ball at x = `x` mm that faces the eye most nearly.
pub(super) fn facing_point_at(app: &Hani, x: f32) -> Vec3 {
    let axes = app.view_axes().expect("the view has no direction");
    let facing = -Vec3::new(0.0, axes.forward.y, axes.forward.z).normalize();
    Vec3::X * x + facing * (MODEL_RADIUS_MM * MODEL_RADIUS_MM - x * x).sqrt()
}

/// A straight line down the view through where the ball's point at x = `x`
/// mm is seen, as the pointer reports it: from above the ball to below it,
/// so that what is shaded is the side of the view x grows towards.
pub(super) fn down_the_ball_at(app: &Hani, x: f32) -> Vec<Vector> {
    let size = Vec2::new(SIZE.x, SIZE.y);
    let seen = app.camera.pixel_of(facing_point_at(app, x), size).expect("off the view");
    dense(&[v(seen.x, 20.0), v(seen.x, SIZE.y - 20.0)])
}

/// **The mirror's twin lies where the mirrored cut meets the surface**, in
/// views turned off the mirror plane as well as along it (the review of
/// the second round found the twin's old region right only along it).
/// With the mirror across x on, a straight line down the view through
/// where the ball's point at x = 20 mm is seen, drawn top to bottom so
/// that it takes the side towards +x; and a loop round a patch at x = 15
/// mm, cut to depth. Each point of the twin is drawn where it is seen, is
/// on the ball's surface, has its mirror image within a pixel of the
/// cutter's surface, and has what went and what stayed within a
/// millimetre of it after the release; there are some, and at most
/// [`super::sketch_twin::MOST_DRAWN`].
#[test]
fn the_twin_lies_where_the_mirrored_cut_meets_the_surface() {
    let views = [(0.0, 0.0), (0.3, 0.0), (0.6, 0.0), (0.6, 0.4), (-0.3, 0.5), (0.6, 0.35)];
    let size = Vec2::new(SIZE.x, SIZE.y);
    for (yaw, pitch) in views {
        for closed in [false, true] {
            let case =
                format!("yaw {yaw}, pitch {pitch}, {}", if closed { "loop" } else { "line" });
            let mut app = cut_armed(Shape::Freehand);
            app.camera.yaw = yaw;
            app.camera.pitch = pitch;
            app.publish_camera();
            update(&mut app, Message::SymmetryAxisToggled(MirrorAxis::X));
            let path = if closed {
                let on = facing_point_at(&app, 15.0);
                let middle = app.camera.pixel_of(on, size).expect("off the view");
                let mut ring = c_drawn(middle, 30.0, 0.0, 0.05);
                ring.push(ring[0]);
                ring
            } else {
                down_the_ball_at(&app, 20.0)
            };
            press(&mut app, path[0]);
            for at in &path[1..] {
                app.on_pointer(PointerEvent::Moved { position: *at, size: SIZE });
            }
            let shown = app.sketch_drawing().expect("nothing was drawn");
            assert_eq!(shown.closed, closed, "{case}: the fixture closed or did not");
            assert_eq!(shown.twins.len(), 1, "{case}: the twin was not drawn");
            let twin = shown.twins[0].clone();
            assert!(twin.at.len() >= 8, "{case}: {} twin points", twin.at.len());
            assert!(twin.at.len() <= super::sketch_twin::MOST_DRAWN, "{case}: too many");
            if !closed {
                let drawn: Vec<Vec2> =
                    twin.pieces.iter().flat_map(|piece| piece.points.clone()).collect();
                assert_eq!(drawn.len(), twin.at.len(), "{case}: points and pieces differ");
                for (at, pixel) in twin.at.iter().zip(&drawn) {
                    let seen = app.camera.pixel_of(*at, size).expect("behind");
                    assert!(seen.distance(*pixel) < 1.0e-3, "{case}: {at} drawn at {pixel}");
                }
            }
            // Each point's mirror image lies on the cutter's surface: an open
            // line's is swept from the eye, so the image is seen on the line;
            // a closed one's is swept along the view from the outline laid on
            // the plane of its anchor, so the image, carried along the view
            // back to that plane, is seen on the outline.
            let axes = app.view_axes().expect("the view has no direction");
            let anchor = app.sketch_anchor(&axes, &shown.line);
            // An open line's with the parts its cut goes on by.
            let mut edge = shown.line.clone();
            if !closed {
                let along = (edge[edge.len() - 1] - edge[0]).normalize() * 2000.0;
                edge.insert(0, edge[0] - along);
                edge.push(edge[edge.len() - 1] + along);
            }
            let drawn = [edge];
            for at in &twin.at {
                let image = Vec3::new(-at.x, at.y, at.z);
                let on_cutter = if closed {
                    let plane = axes.eye + axes.forward * anchor;
                    image - axes.forward * (image - plane).dot(axes.forward)
                } else {
                    image
                };
                let seen = app.camera.pixel_of(on_cutter, size).expect("behind");
                let off = distance_to_edges(&drawn, seen);
                assert!(
                    off < TWIN_OFF_CUTTER_PX,
                    "{case}: {at}'s image is {off} px off the cutter"
                );
            }
            // Round each point, a millimetre every way in quarters: those
            // in the ball before the release.
            let volume = app.doc.active_volume();
            let offsets: Vec<Vec3> = (-4..=4)
                .flat_map(|x| (-4..=4).flat_map(move |y| (-4..=4).map(move |z| (x, y, z))))
                .map(|(x, y, z)| Vec3::new(x as f32, y as f32, z as f32) * 0.25)
                .filter(|offset| offset.length() <= 1.0)
                .collect();
            let inside: Vec<Vec<Vec3>> = twin
                .at
                .iter()
                .map(|at| {
                    offsets
                        .iter()
                        .map(|offset| *at + *offset)
                        .filter(|near| volume.sample_world(*near) < 0.0)
                        .collect()
                })
                .collect();
            release(&mut app);
            assert!(app.unsaved, "{case}: nothing was cut: {}", app.status);
            let volume = app.doc.active_volume();
            for (at, near) in twin.at.iter().zip(&inside) {
                // The fixture: the twin is on the far side of the mirror plane
                // from the line, further than the millimetre looked round, so
                // that the line's own cut is not what is seen.
                assert!(at.x < -2.0, "{case}: a twin point at {at} is near the plane");
                assert!(
                    (at.length() - MODEL_RADIUS_MM).abs() < 0.5,
                    "{case}: {at} is not on the ball's surface"
                );
                let gone = near.iter().filter(|p| volume.sample_world(**p) > 0.0).count();
                assert!(
                    gone > 0 && gone < near.len(),
                    "{case}: at {at}, {gone} of {} points round it went",
                    near.len()
                );
            }
        }
    }
}

/// `path` drawn as `shape` and released in `app`.
fn cut_along(app: &mut Hani, shape: Shape, path: &[Vector]) {
    update(app, Message::Sketch(SketchMessage::Shape(shape)));
    press(app, path[0]);
    for at in &path[1..] {
        app.on_pointer(PointerEvent::Moved { position: *at, size: SIZE });
    }
    release(app);
    assert!(app.unsaved, "nothing was cut: {}", app.status);
}

/// The loose parts of the body in hand, in voxels, largest first; the first
/// is the body.
fn parts_of(app: &Hani) -> Vec<u64> {
    let plan = app.doc.split_plan(app.doc.active()).expect("the body is there");
    plan.parts.iter().map(|part| part.voxels).collect()
}

/// The cut armed, seen straight down the ball's z axis.
fn straight_on() -> Hani {
    let mut app = cut_armed(Shape::Freehand);
    app.camera.yaw = 0.0;
    app.camera.pitch = 0.0;
    app.publish_camera();
    app
}

/// **A cut leaves no crumbs** (issue 400), and says nothing of them.
///
/// * A straight line up a new document's view grazes the ball's far side,
///   where the wedge left between plane and ball is thinner than a voxel. It
///   left pieces of 5, 1, 1, 1, 1 and 1 voxels, and the status line said
///   ", 6 loose pieces" of a cut that severed nothing.
/// * The C, whose ends are on that very line, left 5, 1, 1, 1 and 1.
#[test]
fn a_cut_leaves_no_crumbs_and_says_nothing_of_them() {
    let gap = 30.0_f32.to_radians();
    let c = c_drawn(Vec2::new(400.0, 300.0), 150.0, gap / 2.0, gap);
    let line = [v(544.9, 580.0), v(544.9, 20.0)].map(|at| Vector::new(at.x, at.y));
    for (what, shape, path) in [("line", Shape::Line, &line[..]), ("C", Shape::Freehand, &c)] {
        let mut app = cut_armed(shape);
        cut_along(&mut app, shape, path);
        let parts = parts_of(&app);
        assert_eq!(parts.len(), 1, "the {what} left crumbs of {:?} voxels", &parts[1..]);
        assert!(!app.status.contains("loose"), "the {what} told of crumbs: {}", app.status);
    }

    let mut app = straight_on();
    cut_along(&mut app, Shape::Freehand, &u_drawn(0.0));
    let u = parts_of(&app);
    assert_eq!(u.len(), 1, "the U left loose parts of {:?} voxels", &u[1..]);
}

/// A U whose ends are past the ball leaves the ball's sides beyond its arms:
/// two pieces, which stay and are what the line tells of. Their rims were left
/// with them, crumbs of 49, 30, 24, 20, 4 and 1 voxels.
#[test]
fn the_sides_a_u_leaves_stay_and_their_rims_go() {
    let past = dense(&[v(150.0, 20.0), v(150.0, 500.0), v(650.0, 500.0), v(650.0, 20.0)]);
    let mut app = straight_on();
    cut_along(&mut app, Shape::Freehand, &past);
    let caps = parts_of(&app);
    assert_eq!(caps[1..], [3464, 1967], "the U past the ball left {caps:?}");
    assert!(app.status.ends_with(", 2 loose pieces"), "the pieces were not told: {}", app.status);
}

/// **The crumbs go in the cut's own undo entry**: one undo has the body back
/// to the bit, and the next has nothing of the cut to take back.
#[test]
fn a_cut_and_its_crumbs_are_one_undo() {
    let mut app = cut_armed(Shape::Line);
    let before = app.doc.active_volume().duplicated(glam::IVec3::ZERO);
    let entries = app.history.stats().undo_entries;
    cut_along(&mut app, Shape::Line, &[Vector::new(544.9, 580.0), Vector::new(544.9, 20.0)]);
    assert_eq!(parts_of(&app).len(), 1, "crumbs were left");
    assert_eq!(app.history.stats().undo_entries, entries + 1, "the cut is not one entry");
    app.undo();
    hani_core::testing::assert_same_bits(app.doc.active_volume(), &before, "undone");
}

/// What a cut costs, by what is drawn, in a new document seen as it opens:
/// its release, the longest frame until it is in place and how long that
/// takes, each the worst of three, in milliseconds. The cut itself is worked
/// out beside the window (`app/long_work.rs`), and the release is sent as the
/// window sends it: [`release`] waits for the cut. A Line across the
/// middle of the ball, the bowed drag of the reproduction drawn Freehand, and
/// a Freehand loop 100 px round its middle, to its depth and through. Not a
/// claim: run by hand,
/// `cargo test --release -p hani-app -- --ignored what_a_sketched_cut_costs --nocapture`.
#[test]
#[ignore = "a measurement, run by hand"]
fn what_a_sketched_cut_costs() {
    let middle = Vector::new(SIZE.x / 2.0, SIZE.y / 2.0);
    let round: Vec<Vector> = (0..=64)
        .map(|step| {
            let angle = std::f32::consts::TAU * step as f32 / 64.0;
            middle + Vector::new(angle.cos(), angle.sin()) * 100.0
        })
        .collect();
    // A hand that shook: 4001 points with a tooth every other one, which no
    // thinning at a pixel takes out.
    let jagged: Vec<Vector> = (0..=4000)
        .map(|step| {
            let angle = std::f32::consts::TAU * step as f32 / 4000.0;
            let out = 150.0 + if step % 2 == 0 { 0.0 } else { 8.0 };
            middle + Vector::new(angle.cos(), angle.sin()) * out
        })
        .collect();
    // Strokes back and forth at 45 degrees, each a little bowed: long edges
    // that slant, which the box round one of them is mostly not (issue 393).
    let hatch: Vec<Vector> = (0..80)
        .flat_map(|stroke| {
            let x = 3.5 * stroke as f32 - 140.0;
            let bow = 6.0 * ((stroke * 7 % 11) as f32 / 5.0 - 1.0);
            (0..=60).map(move |step| {
                let along = step as f32 / 60.0;
                let y = if stroke % 2 == 0 { along } else { 1.0 - along } * 320.0 - 160.0;
                let at = Vec2::new(x + bow * 4.0 * along * (1.0 - along), y);
                let at = Vec2::from_angle(std::f32::consts::FRAC_PI_4).rotate(at);
                middle + Vector::new(at.x, at.y)
            })
        })
        .collect();
    let cases = [
        ("line", Shape::Line, false, bowed_drag(0.35, 0.6, 0.5, 0.0)),
        ("bowed", Shape::Freehand, false, bowed_drag(0.35, 0.6, 0.5, 45.0)),
        ("loop, to depth", Shape::Freehand, false, round.clone()),
        ("loop, through", Shape::Freehand, true, round),
        ("jagged loop of 4001, to depth", Shape::Freehand, false, jagged.clone()),
        ("jagged line of 3600, open", Shape::Freehand, false, jagged[..3600].to_vec()),
        ("slanting hatch of 80 strokes, through", Shape::Freehand, true, hatch),
    ];
    for (name, shape, through, path) in cases {
        let ms = |since: web_time::Instant| since.elapsed().as_secs_f32() * 1000.0;
        let (mut released, mut frame, mut placed) = (0.0_f32, 0.0_f32, 0.0_f32);
        let mut status = String::new();
        for _ in 0..3 {
            let mut app = cut_armed(shape);
            update(&mut app, Message::Sketch(SketchMessage::Through(through)));
            press(&mut app, path[0]);
            for at in &path[1..] {
                app.on_pointer(PointerEvent::Moved { position: *at, size: SIZE });
            }
            let started = web_time::Instant::now();
            update(
                &mut app,
                Message::Pointer(PointerEvent::Released { button: PointerButton::Left }),
            );
            released = released.max(ms(started));
            assert!(app.long_work.is_running(), "{name}: nothing was begun: {}", app.status);
            while app.long_work.is_running() {
                std::thread::sleep(std::time::Duration::from_millis(2));
                let drawn = web_time::Instant::now();
                update(&mut app, Message::Frame);
                frame = frame.max(ms(drawn));
            }
            placed = placed.max(ms(started));
            status = app.status.to_string();
        }
        eprintln!(
            "{name}: released in {released:.1} ms, frames to {frame:.1}, in place after \
             {placed:.0} ({status})"
        );
    }
}

/// What a move of the pointer costs late in a dense Freehand drag, with
/// what the layer then draws, without the mirror and with it: a loop of
/// 4001 points round the ball with a wiggle in it, whose ends meet at the
/// last move, and the same left open at 3600. The best of the last ten
/// moves, each timed alone. A measurement and no test: run it by hand,
/// `--release -- --ignored what_a_move_costs`.
#[test]
#[ignore = "a measurement, run by hand"]
fn what_a_move_costs() {
    let middle = Vec2::new(SIZE.x / 2.0, SIZE.y / 2.0);
    let wiggly: Vec<Vector> = (0..=4000)
        .map(|step| {
            let turn = step as f32 / 4000.0 * std::f32::consts::TAU;
            let at = middle + Vec2::from_angle(turn) * (150.0 + 10.0 * (200.0 * turn).sin());
            Vector::new(at.x, at.y)
        })
        .collect();
    for (name, path) in [("loop", &wiggly[..]), ("open", &wiggly[..3600])] {
        for mirror in [false, true] {
            let mut app = cut_armed(Shape::Freehand);
            if mirror {
                update(&mut app, Message::SymmetryAxisToggled(MirrorAxis::X));
            }
            press(&mut app, path[0]);
            let late = path.len() - 10;
            for at in &path[1..late] {
                app.on_pointer(PointerEvent::Moved { position: *at, size: SIZE });
            }
            let (mut best, mut shown) = (f32::INFINITY, None);
            for at in &path[late..] {
                let started = web_time::Instant::now();
                app.on_pointer(PointerEvent::Moved { position: *at, size: SIZE });
                let drawing = app.sketch_drawing();
                best = best.min(started.elapsed().as_secs_f32() * 1000.0);
                shown = drawing;
            }
            let shown = shown.expect("nothing was drawn");
            eprintln!(
                "{name}, mirror {}: {best:.2} ms a move ({} line points, closed {}, {} twin points)",
                if mirror { "on" } else { "off" },
                shown.line.len(),
                shown.closed,
                shown.twins.iter().map(|twin| twin.at.len()).sum::<usize>()
            );
        }
    }
}

/// **A short line divides the whole view.** An open Polyline 30 px long,
/// straight, across the middle of the ball, ended by a double click on its
/// last point: the straight line through its ends is carried on far past
/// them, so everything above it
/// goes, at every depth, to the edge of the ball 241 px away, and
/// everything below stays. A line closed near itself would take a disc
/// round its middle and leave the rest.
#[test]
fn a_short_open_line_takes_the_whole_of_its_side() {
    let mut app = cut_armed(Shape::Polyline);
    let points = inside_the_ball(&app);
    let row = SIZE.y / 2.0;
    let knots = [SIZE.x / 2.0 - 15.0, SIZE.x / 2.0, SIZE.x / 2.0 + 15.0];
    for x in knots.iter().chain([&knots[2]]) {
        let at = Vector::new(*x, row);
        app.on_pointer(PointerEvent::Moved { position: at, size: SIZE });
        press(&mut app, at);
        release(&mut app);
    }
    assert!(app.unsaved, "nothing was cut: {}", app.status);
    let margin = 8.0;
    let volume = app.doc.active_volume();
    let (mut left, mut taken, mut lost, mut kept) = (0, 0, 0, 0);
    for (at, pixel) in &points {
        let gone = volume.sample_world(*at) > 0.0;
        if pixel.y < row - margin {
            taken += 1;
            left += usize::from(!gone);
        } else if pixel.y > row + margin {
            kept += 1;
            lost += usize::from(gone);
        }
    }
    assert!(taken > 100 && kept > 100, "the probes missed the ball");
    assert_eq!(left, 0, "{left} of {taken} points above the line were left ({})", app.status);
    assert_eq!(lost, 0, "{lost} of {kept} points below the line went");
}

/// **The side that flips.** A drag across the view fed a point at a time,
/// bowed down and then up: a pixel far above the drag is shaded at every
/// step, and one far below it never is, whatever the bow has reached. A
/// drag that does not turn back never changes the side it takes. While a
/// Freehand line's ends are still within the closing reach it is shown
/// closed, as its release would take it, and is not judged.
#[test]
fn the_side_shaded_does_not_change_during_a_drag() {
    for (shape, bow) in SHAPES.into_iter().flat_map(|shape| [(shape, 60.0_f32), (shape, -60.0)]) {
        let mut app = cut_armed(shape);
        let path = bowed_drag(0.05, 0.95, 0.5, bow);
        let (above, below) =
            (Vec2::new(SIZE.x / 2.0, SIZE.y * 0.15), Vec2::new(SIZE.x / 2.0, SIZE.y * 0.85));
        press(&mut app, path[0]);
        let mut seen = 0;
        for (step, at) in path[1..].iter().enumerate() {
            app.on_pointer(PointerEvent::Moved { position: *at, size: SIZE });
            if app.sketch_drawing().is_some_and(|shown| shown.closed) {
                continue;
            }
            let (Some(over), Some(under)) = (app.shaded_at(above), app.shaded_at(below)) else {
                continue;
            };
            seen += 1;
            assert!(
                over,
                "{shape:?} bow {bow}, step {step}: the pixel above the drag is not shaded"
            );
            assert!(!under, "{shape:?} bow {bow}, step {step}: the pixel below the drag is shaded");
        }
        assert!(seen > 100, "{shape:?} bow {bow}: the drag was shaded at only {seen} steps");
        release(&mut app);
    }
}
