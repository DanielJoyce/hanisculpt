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
fn cut_armed(shape: Shape) -> Hani {
    let mut app = app();
    update(&mut app, Message::ToolChanged(Tool::Cut));
    assert_eq!(app.tool, Tool::Cut, "the cut did not arm");
    update(&mut app, Message::Sketch(SketchMessage::Shape(shape)));
    assert_eq!(app.sketch.settings.cut_shape, shape, "the shape was not chosen");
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
                if let Some(pixel) = super::measure::to_pixels(&app.camera, at, size) {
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
struct Agreement {
    left: usize,
    shaded: usize,
    lost: usize,
    plain: usize,
}

/// `path` drawn with the cut and released, in `app` as it is: what was
/// shaded just before the release, how it agrees with what went, and the
/// status.
fn shaded_and_cut(app: Hani, path: &[Vector]) -> (SketchDrawing, Agreement, Hani) {
    shaded_and_cut_of(app, path, |_| true)
}

/// As [`shaded_and_cut`], of the points of the ball `judged` keeps.
fn shaded_and_cut_of(
    mut app: Hani,
    path: &[Vector],
    judged: impl Fn(Vec3) -> bool,
) -> (SketchDrawing, Agreement, Hani) {
    let mut points = inside_the_ball(&app);
    points.retain(|(at, _)| judged(*at));
    press(&mut app, path[0]);
    for at in &path[1..] {
        app.on_pointer(PointerEvent::Moved { position: *at, size: SIZE });
    }
    let shown = app.sketch_drawing().expect("nothing was drawn during the drag");
    release(&mut app);
    let volume = app.doc.active_volume();
    let mut agreement = Agreement::default();
    for (at, pixel) in &points {
        // A point is judged only clear of every edge of the region: the
        // surface between what goes and what stays runs along the edges,
        // and a sliver narrower than the margin is not judged at all.
        if distance_to_edges(&shown.region, *pixel) <= JUDGE_MARGIN_PX {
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

/// How far a twin point's mirror image may be seen from the cutter's
/// surface. The surface is found by stepping the volume's samples along
/// each ray, and the ball's surface is a fraction of a voxel off the
/// sphere, so an image is not exactly on the cutter; a pixel is about a
/// quarter of a millimetre on the ball here (arithmetic from the view).
const TWIN_OFF_CUTTER_PX: f32 = 1.0;

/// How far `pixel` is from the nearest edge of any of `outlines`, each
/// closed.
pub(super) fn distance_to_edges(outlines: &[Vec<Vec2>], pixel: Vec2) -> f32 {
    outlines
        .iter()
        .flat_map(|outline| {
            (0..outline.len()).map(move |index| {
                let (a, b) = (outline[index], outline[(index + 1) % outline.len()]);
                let along = b - a;
                let t =
                    ((pixel - a).dot(along) / along.length_squared().max(1.0e-12)).clamp(0.0, 1.0);
                pixel.distance(a + along * t)
            })
        })
        .fold(f32::INFINITY, f32::min)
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
            let along = Vec2::from_angle(turn);
            let across = Vec2::new(along.y, -along.x);
            let points: Vec<Vec2> = (0..=120)
                .map(|step| {
                    let t = step as f32 / 120.0;
                    middle + along * chord * (t - 0.5) + across * bow * 4.0 * t * (1.0 - t)
                })
                .collect();
            (format!("bow {bow:.0} on {chord:.0} at {turn:.2}"), points)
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

/// How many of `points` the line `path` would shade, worked straight on the
/// screen and not through the camera: an open line's region with
/// `sketch::through_ends`, a `closed` one's inside, or with `flip` its
/// outside; those in it more than [`SURELY_INSIDE_PX`] from its edges.
/// What the layer shades is worked through the camera's picture, so a
/// picture that put every pixel in one place would shade nothing where
/// this says there is something to shade.
pub(super) fn surely_shaded(
    path: &[Vector],
    closed: bool,
    flip: bool,
    points: &[(Vec3, Vec2)],
) -> usize {
    let line = pixels(path);
    let (outline, outside) = if closed {
        (line, flip)
    } else {
        let reach = crate::sketch::least_reach(&line, Vec2::new(SIZE.x, SIZE.y));
        let Some(region) = crate::sketch::through_ends(&line, reach, flip) else {
            return 0;
        };
        (region, false)
    };
    let outlines = [outline];
    points
        .iter()
        .filter(|(_, pixel)| {
            hani_core::outline::contains(&outlines[0], *pixel) != outside
                && distance_to_edges(&outlines, *pixel) > SURELY_INSIDE_PX
        })
        .count()
}

/// Fewer points than this surely shaded and a case is not asked to have
/// shaded anything: a sliver of the ball at the edge of a region.
pub(super) const ENOUGH_TO_SHADE: usize = 20;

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

    /// **What is shaded is what goes, for any closed loop**, in an
    /// orthographic view: the lines of [`any_open_line`] with their ends
    /// joined, drawn Freehand with Through on and Flip on or off, and
    /// released in a new document's view. A point further than 8 px from
    /// every edge of the region goes if it is shaded and stays if it is not.
    ///
    /// Orthographic alone. In perspective the layer shades a closed shape
    /// as its outline on the glass, which is a cone from the eye, and the
    /// cut sweeps it along the view, a prism of one width front and back,
    /// by the maintainer's decision of 2026-12-14 (issue 399,
    /// `docs/SKETCH.md` 5.1 and 5.3). The two agree at the anchor's depth,
    /// which [`at_the_anchor_s_depth_a_closed_loop_is_cut_as_shaded`]
    /// holds, and nowhere else; orthographic, sight lines are parallel and
    /// the two are one prism.
    #[test]
    fn the_shading_is_the_cut_for_any_closed_loop(
        (case, path) in any_closed_loop(),
        flip in any::<bool>(),
    ) {
        closed_loop_cut_as_shaded(&case, &path, flip)?;
    }
}

/// [`the_shading_is_the_cut_for_any_open_line`] for one line, `case` its
/// name, in an orthographic view or in perspective.
fn open_line_cut_as_shaded(case: &str, path: &[Vector], orthographic: bool) -> TestCaseResult {
    // Ends that meet close the line, which is then a loop and not open:
    // closed loops are [`the_shading_is_the_cut_for_any_closed_loop`]'s,
    // in an orthographic view alone.
    let (first, last) = (pixels(&path[..1])[0], pixels(&path[path.len() - 1..])[0]);
    prop_assume!(first.distance(last) > crate::sketch::CLOSE_REACH_PX + 4.0);
    prop_assume!(!on_the_cube(first));
    let mut app = cut_armed(Shape::Freehand);
    update(&mut app, Message::Lens(crate::message::LensMessage::Perspective(!orthographic)));
    let to_shade = surely_shaded(path, false, false, &inside_the_ball(&app));
    let (shown, agreement, app) = shaded_and_cut(app, path);
    prop_assert!(!shown.closed, "{}: the line closed", case);
    cut_as_shaded(&format!("{case} ortho {orthographic}"), to_shade, &agreement, &app)
}

/// [`the_shading_is_the_cut_for_any_closed_loop`] for one loop, `case` its
/// name, with Flip on or off.
fn closed_loop_cut_as_shaded(case: &str, path: &[Vector], flip: bool) -> TestCaseResult {
    prop_assume!(!on_the_cube(pixels(&path[..1])[0]));
    let mut app = cut_armed(Shape::Freehand);
    update(&mut app, Message::Lens(crate::message::LensMessage::Perspective(false)));
    update(&mut app, Message::Sketch(SketchMessage::Through(true)));
    update(&mut app, Message::Sketch(SketchMessage::Flip(flip)));
    let to_shade = surely_shaded(path, true, flip, &inside_the_ball(&app));
    let (shown, agreement, app) = shaded_and_cut(app, path);
    prop_assert!(shown.closed, "{}: the loop did not close", case);
    cut_as_shaded(&format!("{case} flip {flip}"), to_shade, &agreement, &app)
}

/// Whether a cut agreed with its shading: no point shaded and left, none
/// not shaded and gone, and something shaded and cut where the line,
/// worked on the screen, has `to_shade` points to shade.
fn cut_as_shaded(case: &str, to_shade: usize, agreement: &Agreement, app: &Hani) -> TestCaseResult {
    prop_assert_eq!(agreement.left, 0, "{}: shaded and left: {:?} ({})", case, agreement, app.status);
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
    if to_shade >= ENOUGH_TO_SHADE {
        prop_assert!(
            agreement.shaded > 0 && app.unsaved,
            "{}: {} points to shade, and shaded {:?}, unsaved {} ({})",
            case,
            to_shade,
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
/// Drawn in perspective, 176 of its 325 shaded points stayed and 76 points
/// not shaded went (issue 554), which is the prism of issue 399.
pub(super) fn the_review_s_u() -> Vec<Vector> {
    let path = u_turned(v(250.0, 200.0), 0.0, 25.92, 0.4);
    path.into_iter().map(|p| Vector::new(p.x, p.y)).collect()
}

/// [`the_review_s_u`], closed, is cut as it is shaded in an orthographic
/// view, with Flip off and on.
#[test]
fn the_review_s_closed_u_is_cut_as_shaded() {
    let path = the_review_s_u();
    let (first, last) = (pixels(&path[..1])[0], pixels(&path[path.len() - 1..])[0]);
    assert!(first.distance(last) < 4.5, "the U's ends are {} px apart", first.distance(last));
    for flip in [false, true] {
        closed_loop_cut_as_shaded("the review's U", &path, flip).unwrap();
    }
}

/// How far from the anchor's depth a point is judged by
/// [`at_the_anchor_s_depth_a_closed_loop_is_cut_as_shaded`], in mm. The
/// prism is off the cone by the offset from the view's axis times the
/// change of depth over the distance to the eye (`docs/SKETCH.md` 5.1):
/// for the ball, under 30 mm off the axis about 60 mm from the eye, at
/// most half a millimetre at one millimetre from the anchor (arithmetic),
/// well inside [`JUDGE_MARGIN_PX`].
const ANCHOR_SLAB_MM: f32 = 1.0;

/// **At the anchor's depth, a closed loop in perspective is cut as it is
/// shaded**: [`the_review_s_u`], closed, Through on, in a new document's
/// perspective view, judged at the points within [`ANCHOR_SLAB_MM`] of the
/// depth the outline is laid at. Off that depth the prism along the view
/// and the cone the glass shows part (issue 399, the maintainer's to
/// decide), and nothing is judged there.
#[test]
fn at_the_anchor_s_depth_a_closed_loop_is_cut_as_shaded() {
    let path = the_review_s_u();
    let perspective = || {
        let mut app = cut_armed(Shape::Freehand);
        update(&mut app, Message::Lens(crate::message::LensMessage::Perspective(true)));
        update(&mut app, Message::Sketch(SketchMessage::Through(true)));
        app
    };
    // The anchor of the line as drawn, in an application of its own that
    // is never released.
    let (eye, forward, anchor) = {
        let mut app = perspective();
        press(&mut app, path[0]);
        for at in &path[1..] {
            app.on_pointer(PointerEvent::Moved { position: *at, size: SIZE });
        }
        let shown = app.sketch_drawing().expect("nothing was drawn");
        assert!(shown.closed, "the U did not close");
        let axes = app.view_axes().expect("the view has no direction");
        (axes.eye, axes.forward, app.sketch_anchor(&axes, &shown.line))
    };
    let at_anchor = |at: Vec3| ((at - eye).dot(forward) - anchor).abs() <= ANCHOR_SLAB_MM;
    let (_, agreement, app) = shaded_and_cut_of(perspective(), &path, at_anchor);
    assert!(agreement.shaded >= ENOUGH_TO_SHADE, "too few judged: {agreement:?}");
    assert_eq!(
        (agreement.left, agreement.lost),
        (0, 0),
        "anchor {anchor:.1} mm: {agreement:?} ({})",
        app.status
    );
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
    let middle = super::measure::to_pixels(&app.camera, Vec3::ZERO, size).expect("off the view");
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
    let seen = super::measure::to_pixels(&app.camera, facing_point_at(app, x), size)
        .expect("off the view");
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
/// [`super::sketch_twin::MOST_TWIN_POINTS`].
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
                let middle =
                    super::measure::to_pixels(&app.camera, on, size).expect("off the view");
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
            assert!(twin.at.len() <= super::sketch_twin::MOST_TWIN_POINTS + 1, "{case}: too many");
            if !closed {
                let drawn: Vec<Vec2> = twin.pieces.concat();
                assert_eq!(drawn.len(), twin.at.len(), "{case}: points and pieces differ");
                for (at, pixel) in twin.at.iter().zip(&drawn) {
                    let seen = super::measure::to_pixels(&app.camera, *at, size).expect("behind");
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
            let drawn = [shown.line.clone()];
            for at in &twin.at {
                let image = Vec3::new(-at.x, at.y, at.z);
                let on_cutter = if closed {
                    let plane = axes.eye + axes.forward * anchor;
                    image - axes.forward * (image - plane).dot(axes.forward)
                } else {
                    image
                };
                let seen = super::measure::to_pixels(&app.camera, on_cutter, size).expect("behind");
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

/// The loose parts `path` leaves, drawn as `shape` and released in `app`,
/// in voxels, largest first; the first is the body.
fn parts_left(mut app: Hani, shape: Shape, path: &[Vector]) -> Vec<u64> {
    update(&mut app, Message::Sketch(SketchMessage::Shape(shape)));
    press(&mut app, path[0]);
    for at in &path[1..] {
        app.on_pointer(PointerEvent::Moved { position: *at, size: SIZE });
    }
    release(&mut app);
    assert!(app.unsaved, "nothing was cut: {}", app.status);
    let plan = app.doc.split_plan(app.doc.active()).expect("the body is there");
    plan.parts.iter().map(|part| part.voxels).collect()
}

/// **The loose pieces** the review counted after the first round's open
/// cuts: 44 after the U at no lean, 6 after the C with a 30 degree gap.
///
/// * The U, seen down the ball's z axis, leaves none.
/// * The C, in a new document's view, leaves pieces of 5, 1, 1, 1 and 1
///   voxels on the ball's far surface, all on the straight line through its
///   ends; a Line drawn up that straight line, which is one plane through
///   the eye, leaves the very same. They are the plane's, where it grazes
///   the surface and the wedge left between them is thinner than a voxel,
///   not the sketch's.
/// * A U whose ends are past the ball leaves the ball's sides beyond its
///   arms, of 3461 and 1967 voxels, and six fragments of their rims: what
///   the rule keeps outside the U, which nothing joins to the body below.
#[test]
fn the_pieces_an_open_line_leaves_are_the_planes_or_the_rules() {
    let straight_on = || {
        let mut app = cut_armed(Shape::Freehand);
        app.camera.yaw = 0.0;
        app.camera.pitch = 0.0;
        app.publish_camera();
        app
    };
    let u = parts_left(straight_on(), Shape::Freehand, &u_drawn(0.0));
    assert_eq!(u.len(), 1, "the U left loose parts of {:?} voxels", &u[1..]);

    let gap = 30.0_f32.to_radians();
    let c = c_drawn(Vec2::new(400.0, 300.0), 150.0, gap / 2.0, gap);
    let crumbs = parts_left(cut_armed(Shape::Freehand), Shape::Freehand, &c);
    assert!(crumbs[1..].iter().all(|voxels| *voxels <= 8), "the C left {:?} voxels", &crumbs[1..]);
    let along = [c[0], c[c.len() - 1]];
    let plane = parts_left(cut_armed(Shape::Line), Shape::Line, &along);
    assert_eq!(crumbs[1..], plane[1..], "the C left other crumbs than its plane");

    let past = dense(&[v(150.0, 20.0), v(150.0, 500.0), v(650.0, 500.0), v(650.0, 20.0)]);
    let caps = parts_left(straight_on(), Shape::Freehand, &past);
    assert!(caps.len() >= 3 && caps[2] > 1000, "the U past the ball left {caps:?}");
}

/// What a cut costs at its release, by what is drawn, in a new document
/// seen as it opens: the best of three, in milliseconds. A Line across the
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
    let cases = [
        ("line", Shape::Line, false, bowed_drag(0.35, 0.6, 0.5, 0.0)),
        ("bowed", Shape::Freehand, false, bowed_drag(0.35, 0.6, 0.5, 45.0)),
        ("loop, to depth", Shape::Freehand, false, round.clone()),
        ("loop, through", Shape::Freehand, true, round),
    ];
    for (name, shape, through, path) in cases {
        let (mut best, mut status) = (f32::INFINITY, String::new());
        for _ in 0..3 {
            let mut app = cut_armed(shape);
            update(&mut app, Message::Sketch(SketchMessage::Through(through)));
            press(&mut app, path[0]);
            for at in &path[1..] {
                app.on_pointer(PointerEvent::Moved { position: *at, size: SIZE });
            }
            let started = web_time::Instant::now();
            release(&mut app);
            best = best.min(started.elapsed().as_secs_f32() * 1000.0);
            status = app.status.clone();
        }
        eprintln!("{name}: {best:.1} ms ({status})");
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

// PROBE 554
fn probe554(case: &str, path: &[Vector], orthographic: bool) {
    let mut app = cut_armed(Shape::Freehand);
    update(&mut app, Message::Lens(crate::message::LensMessage::Perspective(!orthographic)));
    let points = inside_the_ball(&app);
    press(&mut app, path[0]);
    for at in &path[1..] {
        app.on_pointer(PointerEvent::Moved { position: *at, size: SIZE });
    }
    let shown = app.sketch_drawing().expect("drawn");
    let axes = app.view_axes().unwrap();
    let anchor = app.sketch_anchor(&axes, &shown.line);
    let camera = app.camera.clone();
    release(&mut app);
    let volume = app.doc.active_volume();
    let size = Vec2::new(SIZE.x, SIZE.y);
    let (mut left, mut shaded, mut lost, mut plain) = (0, 0, 0, 0);
    let (mut pleft, mut pshaded, mut plost, mut pplain) = (0, 0, 0, 0);
    for (at, pixel) in &points {
        let gone = volume.sample_world(*at) > 0.0;
        if distance_to_edges(&shown.region, *pixel) > JUDGE_MARGIN_PX {
            if shown.shades(*pixel) { shaded += 1; left += usize::from(!gone); } else { plain += 1; lost += usize::from(gone); }
        }
        // The prism: the point moved along the view to the anchor's depth.
        let depth = (*at - axes.eye).dot(axes.forward);
        let on_anchor = *at + axes.forward * (anchor - depth);
        let Some(p) = super::measure::to_pixels(&camera, on_anchor, size) else { continue };
        if distance_to_edges(&shown.region, p) > JUDGE_MARGIN_PX {
            if shown.shades(p) { pshaded += 1; pleft += usize::from(!gone); } else { pplain += 1; plost += usize::from(gone); }
        }
    }
    eprintln!("PROBE554 {case} ortho {orthographic} closed {} anchor {anchor:.1}: by the shading left {left} of {shaded}, lost {lost} of {plain}; by the prism left {pleft} of {pshaded}, lost {plost} of {pplain} ({})", shown.closed, app.status);
}

#[test]
fn probe554_u() {
    let path: Vec<Vector> = [(252.10307, 132.0), (250.80695, 134.66666), (249.51079, 137.33334), (248.21466, 140.0), (246.91853, 142.66667), (245.62238, 145.33333), (244.32625, 148.0), (243.0301, 150.66667), (241.73396, 153.33334), (240.43784, 156.0), (239.1417, 158.66666), (237.84555, 161.33333), (236.54942, 164.0), (235.25327, 166.66666), (233.95714, 169.33334), (232.66098, 172.0), (231.36487, 174.66669), (230.06871, 177.33333), (228.77258, 180.0), (227.47644, 182.66666), (226.18031, 185.33334), (224.88416, 188.0), (223.58804, 190.66667), (222.29187, 193.33333), (220.99576, 196.0), (219.6996, 198.66666), (218.40347, 201.33334), (217.10733, 204.0), (215.81119, 206.66667), (214.51505, 209.33334), (213.2189, 212.0), (211.92278, 214.66666), (210.62663, 217.33334), (209.33049, 220.0), (208.03436, 222.66667), (206.73822, 225.33333), (205.44208, 228.0), (204.14594, 230.66667), (202.84981, 233.33334), (201.55365, 236.0), (200.25752, 238.66666), (198.9614, 241.33334), (197.66524, 244.0), (196.36911, 246.66667), (195.07297, 249.33333), (193.77682, 252.0), (192.4807, 254.66667), (191.18454, 257.33334), (189.88841, 260.0), (188.59229, 262.6667), (187.29613, 265.3333), (186.0, 268.0), (188.97675, 267.99997), (191.95348, 268.0), (194.93024, 268.0), (197.90698, 268.0), (200.88373, 268.0), (203.86047, 268.0), (206.83722, 268.0), (209.81396, 268.0), (212.79071, 268.0), (215.76744, 268.0), (218.7442, 268.0), (221.72093, 268.0), (224.69766, 268.0), (227.67441, 268.0), (230.65115, 268.0), (233.6279, 268.0), (236.60464, 268.0), (239.5814, 268.0), (242.55814, 268.0), (245.53488, 268.0), (248.51163, 268.0), (251.48837, 268.0), (254.46512, 268.0), (257.44186, 268.0), (260.4186, 268.0), (263.39536, 268.0), (266.3721, 268.0), (269.34885, 268.0), (272.3256, 268.0), (275.30234, 268.0), (278.27905, 268.0), (281.25583, 268.0), (284.23254, 268.0), (287.20932, 268.0), (290.18604, 268.0), (293.1628, 268.0), (296.13953, 268.0), (299.11627, 268.0), (302.09302, 268.0), (305.06976, 268.0), (308.0465, 268.0), (311.02325, 268.0), (314.0, 268.0), (312.70386, 265.3333), (311.4077, 262.6667), (310.1116, 260.0), (308.81546, 257.33334), (307.51932, 254.66667), (306.22318, 252.00002), (304.92706, 249.33333), (303.6309, 246.66667), (302.33475, 244.0), (301.03864, 241.33334), (299.7425, 238.66666), (298.44635, 236.0), (297.15018, 233.33333), (295.85406, 230.66667), (294.55792, 227.99998), (293.26178, 225.33334), (291.96564, 222.66666), (290.66953, 220.00002), (289.37335, 217.33333), (288.07724, 214.66667), (286.78107, 212.0), (285.48495, 209.33334), (284.1888, 206.66666), (282.8927, 204.0), (281.59653, 201.33331), (280.30038, 198.66666), (279.00427, 196.0), (277.70813, 193.33333), (276.412, 190.66666), (275.11584, 188.0), (273.8197, 185.33333), (272.52356, 182.66666), (271.22742, 180.0), (269.93127, 177.33333), (268.63513, 174.66667), (267.339, 172.0), (266.04288, 169.33334), (264.74673, 166.66666), (263.4506, 164.0), (262.15445, 161.33333), (260.8583, 158.66666), (259.56216, 156.0), (258.26605, 153.33334), (256.9699, 150.66667), (255.67377, 148.0), (254.37762, 145.33333), (253.08148, 142.66666), (251.78534, 140.0), (250.4892, 137.33334), (249.19307, 134.66666), (247.89693, 132.0)].iter().map(|&(x, y)| Vector::new(x, y)).collect();
    let pinned = the_review_s_u();
    let far = path.iter().map(|p| pinned.iter().map(|q| Vec2::new(p.x - q.x, p.y - q.y).length()).fold(f32::MAX, f32::min)).fold(0.0f32, f32::max);
    let back = pinned.iter().map(|p| path.iter().map(|q| Vec2::new(p.x - q.x, p.y - q.y).length()).fold(f32::MAX, f32::min)).fold(0.0f32, f32::max);
    eprintln!("PROBE554 pinned U: {} points, first {:?} last {:?}, farthest from the review's {far:.2} px, back {back:.2} px", pinned.len(), pinned[0], pinned[pinned.len()-1]);
    probe554("U of 829f50da", &path, false);
    probe554("U of 829f50da", &path, true);
}
