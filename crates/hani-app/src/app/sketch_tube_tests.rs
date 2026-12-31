// SPDX-License-Identifier: AGPL-3.0-only

//! A cable laid along a sketch, and its tube drawn while the sketch is up
//! (issue 571), driven by the application's messages and pointer events,
//! looking straight down -Z at the ball of a new document, 30 mm across
//! its radius.
//!
//! * With a cable in hand the Stroke strip is live, and Apply lays it.
//! * For each shape, laid and hung, the cable is where the line says: laid
//!   on the ball under each pixel (worked out from the sphere, not read
//!   from the field), hung between the knots with its sag, or through
//!   space at the depth of the model under the line.
//! * The tube drawn while the line is up is the surface of what Apply
//!   adds; it follows a knot dragged and the view turned.
//! * One undo entry; a closed line is a loop; the mirror; Escape; the strip
//!   at Drawn is the drag's as it was.

use super::adding::{HUNG_RUNS, Insert};
use super::sketch_cut_tests::v;
use super::sketch_stroke::stroke_pixels;
use super::sketch_stroke_tests::{ball, brushing, clicked, key, moved, pressed, released};
use super::test_support::{self, escape, same_field, tips_of, update};
use super::*;
use crate::pen::{PenAction, PenButton};
use crate::sketch::Shape;
use hani_core::MirrorAxis;
use iced::keyboard::key::Named;

/// The cable's radius in these tests, in millimetres: a tenth of the ball's.
const RADIUS: f32 = 3.0;

/// A new document in Sculpt looking straight down -Z at the ball, with
/// `cable` in hand at [`RADIUS`].
fn cabling(cable: Insert) -> Hani {
    let mut app = brushing(Workspace::Sculpt);
    update(&mut app, Message::Add(AddMessage::Chosen(Some(cable))));
    update(&mut app, Message::Brush(BrushMessage::Radius(RADIUS)));
    assert_eq!(app.inserts.what, Some(cable), "the cable was not taken up");
    assert_eq!(app.tool, Tool::Sculpt, "no cable in hand");
    assert!((app.brush.radius - RADIUS).abs() < 1.0e-4, "the radius is {}", app.brush.radius);
    app
}

/// `cable` in hand on Transform's Place, at [`RADIUS`].
fn placing(cable: Insert) -> Hani {
    let mut app = brushing(Workspace::Sculpt);
    update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Transform)));
    update(&mut app, Message::Add(AddMessage::Chosen(Some(cable))));
    update(&mut app, Message::Brush(BrushMessage::Radius(RADIUS)));
    assert!(app.placing_a_cable() && app.inserts.separate, "no cable on Place");
    assert!((app.brush.radius - RADIUS).abs() < 1.0e-4, "the radius is {}", app.brush.radius);
    app
}

/// As [`cabling`], with `shape` chosen on the Stroke strip and Edit on, so
/// that a line drawn stays up until Enter.
fn sketching(cable: Insert, shape: Shape) -> Hani {
    let mut app = cabling(cable);
    update(&mut app, Message::Sketch(SketchMessage::StrokeShape(Some(shape))));
    update(&mut app, Message::Sketch(SketchMessage::StrokeEdit(true)));
    assert_eq!(app.sketch.stroke_shape, Some(shape), "{shape:?} was not chosen");
    assert!(app.stroke_sketches(), "{shape:?} was chosen and a press would not sketch");
    app
}

/// A point of the screen, as a share of the ball's radius there from its
/// middle.
fn on_ball(app: &Hani, x: f32, y: f32) -> Vec2 {
    let (middle, radius) = ball(app);
    middle + v(x * radius, y * radius)
}

/// `shape` drawn through `points` and left up in Edit: a Line pressed at
/// the first and let go at the last, Freehand dragged through them, a
/// Polyline or a Curve a click at each, closed by a click on the first
/// again or ended by Enter.
fn draw_up(app: &mut Hani, shape: Shape, points: &[Vec2], closed: bool) -> crate::sketch::Sketch {
    match shape {
        Shape::Line | Shape::Freehand => {
            pressed(app, points[0]);
            for pair in points.windows(2) {
                for step in 1..=8 {
                    moved(app, pair[0].lerp(pair[1], step as f32 / 8.0));
                }
            }
            released(app);
        }
        Shape::Polyline | Shape::Curve => {
            for at in points {
                clicked(app, *at);
            }
            if closed {
                clicked(app, points[0]);
            } else {
                key(app, Named::Enter);
            }
        }
    }
    assert!(app.sketch.sketcher.editing(), "{shape:?}: no line is up in Edit: {}", app.status);
    let sketch = app.sketch.sketcher.picture().expect("nothing is drawn").sketch;
    assert_eq!(sketch.closed, closed, "{shape:?}: closed is {}", sketch.closed);
    sketch
}

/// Where the ray through `pixel` meets the ball as it was made, worked out
/// from the sphere and not from the field: the surface, and its normal.
fn on_sphere(app: &Hani, pixel: Vec2) -> Option<(Vec3, Vec3)> {
    let (origin, ray) = app.ray_through(pixel);
    let along = -origin.dot(ray);
    let near = origin + ray * along;
    let inside = MODEL_RADIUS_MM * MODEL_RADIUS_MM - near.length_squared();
    (inside > 0.0).then(|| {
        let at = origin + ray * (along - inside.sqrt());
        (at, at / MODEL_RADIUS_MM)
    })
}

/// Where a cable's centre is over the ball at `pixel`: the surface lifted
/// by Lift of the radius.
fn centre_over(app: &Hani, pixel: Vec2) -> Option<Vec3> {
    on_sphere(app, pixel).map(|(at, normal)| at + normal * app.brush.radius * app.inserts.lift)
}

/// The cable hung, placed as a body of its own beside the ball.
fn hung_cable(app: &Hani) -> &hani_core::Volume {
    let node = app.doc.nodes().iter().find(|node| node.name == "Cable");
    node.and_then(|node| node.volume()).expect("no cable was hung")
}

fn inside(volume: &hani_core::Volume, at: Vec3) -> bool {
    volume.sample_world(at) < 0.0
}

// --- the reproduction ----------------------------------------------------------------

/// **With a cable in hand the strip is live, and a line lays the cable**:
/// what the maintainer found was the strip greyed with a cable in hand and
/// a Line drawn laying nothing. A Line across the ball, released, is laid
/// at once, as one undo entry, and the cable is along it.
#[test]
fn a_cable_in_hand_takes_the_strip_and_a_line_lays_it() {
    let mut app = cabling(Insert::Laid);
    assert!(app.stroke_live(), "the strip is greyed with a cable in hand");
    update(&mut app, Message::Sketch(SketchMessage::StrokeShape(Some(Shape::Line))));
    assert!(app.stroke_sketches(), "a press with a cable and a Line would not sketch");
    let (from, to) = (on_ball(&app, -0.6, -0.1), on_ball(&app, 0.6, 0.1));
    let entries = app.history.stats().undo_entries;
    pressed(&mut app, from);
    moved(&mut app, to);
    released(&mut app);
    assert!(!app.sketch.sketcher.is_up(), "the Line is still up: {}", app.status);
    assert_eq!(app.history.stats().undo_entries, entries + 1, "not one undo entry");
    let middle = centre_over(&app, from.lerp(to, 0.5)).expect("the middle is off the ball");
    assert!(inside(app.doc.active_volume(), middle), "no cable over the middle of the line");
}

// --- where the cable is ----------------------------------------------------------------

/// **A laid cable lies on the ball under the line, for every shape**: over
/// each pixel of the line, the surface lifted by Lift of the radius is
/// inside the cable after Apply and was outside the ball before it; and
/// twice the radius further out is still outside, so that the cable is no
/// thicker than it should be. The surface is worked out from the sphere.
#[test]
fn a_laid_cable_lies_on_the_model_under_the_line_for_every_shape() {
    for shape in Shape::ALL {
        let mut app = sketching(Insert::Laid, shape);
        let points = [on_ball(&app, -0.6, 0.2), on_ball(&app, -0.1, -0.4), on_ball(&app, 0.6, 0.1)];
        let sketch = draw_up(&mut app, shape, &points, false);
        key(&mut app, Named::Enter);
        assert!(!app.sketch.sketcher.is_up(), "{shape:?}: Enter left the line up");
        let volume = app.doc.active_volume();
        let mut tried = 0;
        for pixel in stroke_pixels(&sketch.line(), false) {
            let Some((surface, normal)) = on_sphere(&app, pixel) else {
                continue;
            };
            let centre = surface + normal * RADIUS * app.inserts.lift;
            assert!(inside(volume, centre), "{shape:?}: no cable over {pixel} at {centre}");
            let beyond = centre + normal * RADIUS * 2.0;
            assert!(!inside(volume, beyond), "{shape:?}: the cable is too thick at {pixel}");
            tried += 1;
        }
        assert!(tried > 50, "{shape:?}: only {tried} pixels of the line over the ball");
    }
}

/// **A laid line that leaves the model goes straight on to where it comes
/// back**, as the drag does: both sides of a Polyline out past the ball's
/// edge and back are laid, as one undo entry.
#[test]
fn a_laid_line_off_the_model_bridges_to_where_it_comes_back() {
    let mut app = sketching(Insert::Laid, Shape::Polyline);
    let points = [
        on_ball(&app, -0.5, -0.2),
        on_ball(&app, 1.4, -0.2),
        on_ball(&app, 1.4, 0.2),
        on_ball(&app, -0.5, 0.25),
    ];
    draw_up(&mut app, Shape::Polyline, &points, false);
    let entries = app.history.stats().undo_entries;
    key(&mut app, Named::Enter);
    assert_eq!(app.history.stats().undo_entries, entries + 1, "not one undo entry");
    let volume = app.doc.active_volume();
    for (x, y) in [(0.0, -0.2), (0.0, 0.225)] {
        let centre = centre_over(&app, on_ball(&app, x, y)).expect("off the ball");
        assert!(inside(volume, centre), "the side at {y} was not laid");
    }
}

/// **A laid line keeps its ends that are off the model** (issue 592): one
/// begun beside the ball and ended beyond it is laid from end to end, the
/// parts in the air at the depth where the cable meets the ball, and it
/// never turns back on itself. One undo entry.
#[test]
fn a_laid_line_keeps_its_ends_off_the_model() {
    let mut app = sketching(Insert::Laid, Shape::Line);
    let ends = [on_ball(&app, -1.6, -0.1), on_ball(&app, 1.5, 0.1)];
    draw_up(&mut app, Shape::Line, &ends, false);
    let sketch = app.sketch.sketcher.picture().expect("no line").sketch;
    let line = app.cable_line(&sketch).expect("a cable");
    let size = Vec2::new(super::test_support::SIZE.x, super::test_support::SIZE.y);
    let seen: Vec<Vec2> = line
        .points
        .iter()
        .map(|at| app.camera.pixel_of(*at, size).expect("off the view"))
        .collect();
    let (first, last) = (seen[0], seen[seen.len() - 1]);
    assert!(first.distance(ends[0]) < 3.0, "it begins at {first}, not {}", ends[0]);
    assert!(last.distance(ends[1]) < 3.0, "it ends at {last}, not {}", ends[1]);
    for pair in seen.windows(2) {
        assert!(pair[1].x > pair[0].x - 0.5, "it turns back at {}", pair[0]);
    }
    let entries = app.history.stats().undo_entries;
    key(&mut app, Named::Enter);
    assert_eq!(app.history.stats().undo_entries, entries + 1, "not one undo entry");
    let volume = app.doc.active_volume();
    for at in [line.points[1], line.points[line.points.len() - 2]] {
        assert!(inside(volume, at), "nothing was laid in the air at {at}");
    }
}

/// A line wholly beside the model still lays nothing, and says so.
#[test]
fn a_laid_line_that_never_meets_the_model_lays_nothing() {
    let mut app = sketching(Insert::Laid, Shape::Line);
    let ends = [on_ball(&app, -1.5, 1.3), on_ball(&app, 1.5, 1.4)];
    draw_up(&mut app, Shape::Line, &ends, false);
    let before = app.history.stats().undo_entries;
    key(&mut app, Named::Enter);
    assert_eq!(app.history.stats().undo_entries, before, "{}", app.status);
}

/// **A hung Line or Polyline hangs between its knots with its sag**: each
/// knot is a point on the ball lifted by Lift, worked out from the sphere,
/// and each span is `hani_core::solid::hang` between two of them. Every
/// point of the hang is inside the cable placed, and twice the radius
/// toward the view from it is not.
#[test]
fn a_hung_cable_hangs_between_the_knots_with_its_sag() {
    for shape in [Shape::Line, Shape::Polyline] {
        let mut app = sketching(Insert::Hung, shape);
        update(&mut app, Message::Add(AddMessage::SagChanged(0.4)));
        let points: Vec<Vec2> = match shape {
            Shape::Line => vec![on_ball(&app, -0.6, 0.3), on_ball(&app, 0.6, 0.3)],
            _ => vec![on_ball(&app, -0.6, 0.3), on_ball(&app, 0.0, -0.3), on_ball(&app, 0.6, 0.3)],
        };
        draw_up(&mut app, shape, &points, false);
        let knots: Vec<Vec3> =
            points.iter().map(|at| centre_over(&app, *at).expect("off the ball")).collect();
        key(&mut app, Named::Enter);
        let cable = hung_cable(&app);
        for span in knots.windows(2) {
            let hang = hani_core::solid::hang(span[0], span[1], 0.4, -Vec3::Y, HUNG_RUNS);
            let low = hang.iter().map(|at| at.y).fold(f32::MAX, f32::min);
            assert!(low < span[0].y.min(span[1].y) - 1.0, "{shape:?}: the fixture does not sag");
            for at in hang {
                assert!(inside(cable, at), "{shape:?}: no cable at {at}");
                assert!(
                    !inside(cable, at + Vec3::Z * RADIUS * 2.0),
                    "{shape:?}: too thick at {at}"
                );
            }
        }
    }
}

/// **A hung Curve or Freehand goes through space as drawn**, at the depth
/// of the model under it: the ray through each pixel of the line passes
/// through the cable, at a depth between the nearest and the furthest of
/// the ball under the line, give or take the radius.
#[test]
fn a_hung_curve_goes_through_space_at_the_depth_of_the_model_under_it() {
    for shape in [Shape::Curve, Shape::Freehand] {
        let mut app = sketching(Insert::Hung, shape);
        let points = [on_ball(&app, -0.6, 0.2), on_ball(&app, -0.1, -0.5), on_ball(&app, 0.6, 0.1)];
        let sketch = draw_up(&mut app, shape, &points, false);
        let pixels = stroke_pixels(&sketch.line(), false);
        let depths: Vec<f32> =
            pixels.iter().filter_map(|pixel| on_sphere(&app, *pixel)).map(|(at, _)| at.z).collect();
        let (low, high) =
            depths.iter().fold((f32::MAX, f32::MIN), |(low, high), z| (low.min(*z), high.max(*z)));
        let rays: Vec<(Vec3, Vec3)> =
            pixels.iter().step_by(4).map(|pixel| app.ray_through(*pixel)).collect();
        key(&mut app, Named::Enter);
        let cable = hung_cable(&app);
        for (origin, ray) in rays {
            let along = (0..4000)
                .map(|step| step as f32 * 0.05)
                .find(|along| inside(cable, origin + ray * *along))
                .unwrap_or_else(|| panic!("{shape:?}: the ray from {origin} misses the cable"));
            let z = (origin + ray * along).z;
            assert!(
                z <= high + RADIUS * 1.5 && z >= low - RADIUS * 1.5,
                "{shape:?}: met at depth {z}, the ball under the line from {low} to {high}"
            );
        }
    }
}

/// **A hung knot off the model hangs nothing**, and says so.
#[test]
fn a_hung_knot_off_the_model_hangs_nothing() {
    let mut app = sketching(Insert::Hung, Shape::Polyline);
    let points = [on_ball(&app, -0.5, 0.0), on_ball(&app, 1.5, 0.0)];
    draw_up(&mut app, Shape::Polyline, &points, false);
    let nodes = app.doc.node_count();
    let entries = app.history.stats().undo_entries;
    key(&mut app, Named::Enter);
    assert_eq!(app.doc.node_count(), nodes, "a body was added");
    assert_eq!(app.history.stats().undo_entries, entries, "an undo entry was pushed");
    assert_eq!(app.status, "no cable: every point of a hung cable must be on the model");
}

// --- a closed line ---------------------------------------------------------------------

/// **A closed line is a loop**: laid, the ball under the middle of the
/// step from the last corner back to the first is inside the cable, and an
/// open line through the same corners leaves it outside; hung, the closing
/// span hangs, whole.
///
/// Hung, the line's points end one run short of the first corner, and the
/// cable's last step closes it. At half a millimetre across a span of 48 mm
/// that run is 2 mm long (48 / 24, arithmetic), and its middle is a
/// millimetre from either end of it, twice the radius: only the closing
/// step holds it.
#[test]
fn a_closed_line_lays_a_loop() {
    let corners =
        |app: &Hani| [on_ball(app, -0.5, 0.3), on_ball(app, 0.0, -0.5), on_ball(app, 0.5, 0.3)];
    for closed in [true, false] {
        let mut app = sketching(Insert::Laid, Shape::Polyline);
        let points = corners(&app);
        draw_up(&mut app, Shape::Polyline, &points, closed);
        key(&mut app, Named::Enter);
        let closing = centre_over(&app, points[2].lerp(points[0], 0.5)).expect("off the ball");
        assert_eq!(
            inside(app.doc.active_volume(), closing),
            closed,
            "closed {closed}: the step back to the first corner"
        );
    }
    let mut app = sketching(Insert::Hung, Shape::Polyline);
    update(&mut app, Message::Brush(BrushMessage::Radius(0.5)));
    let points = [on_ball(&app, -0.8, 0.4), on_ball(&app, 0.0, -0.7), on_ball(&app, 0.8, 0.4)];
    draw_up(&mut app, Shape::Polyline, &points, true);
    let (last, first) = (centre_over(&app, points[2]), centre_over(&app, points[0]));
    key(&mut app, Named::Enter);
    let hang = hani_core::solid::hang(
        last.expect("off the ball"),
        first.expect("off the ball"),
        app.inserts.sag,
        -Vec3::Y,
        HUNG_RUNS,
    );
    let cable = hung_cable(&app);
    for (run, ends) in hang.windows(2).enumerate() {
        for at in [ends[0], ends[0].lerp(ends[1], 0.5), ends[1]] {
            assert!(inside(cable, at), "run {run} of the closing span was not hung at {at}");
        }
    }
}

// --- the tube drawn while the line is up ----------------------------------------------

/// **A cable along a line has the ends of the card**, drawn and added: a
/// Ball at the start and a Flange at the end, laid and hung. The tube
/// drawn has corners round the start further from the cable's centre
/// line than the cable is thick, and after Enter the cable holds a point
/// that far out beside its start that it did not hold before.
#[test]
fn a_cable_along_a_line_has_the_ends_of_the_card() {
    for cable in [Insert::Laid, Insert::Hung] {
        let mut app = sketching(cable, Shape::Line);
        update(&mut app, Message::Add(AddMessage::StartChosen(hani_core::solid::End::Ball)));
        update(&mut app, Message::Add(AddMessage::EndChosen(hani_core::solid::End::Flange)));
        let line = [on_ball(&app, -0.6, 0.0), on_ball(&app, 0.6, 0.0)];
        let sketch = draw_up(&mut app, Shape::Line, &line, false);
        let path = app.cable_line(&sketch).expect("no cable along the line").points;
        let (start, along) = (path[0], (path[1] - path[0]).normalize());
        let side = along.cross(Vec3::Z).normalize();
        let wide = app.inserts.preview.iter().flatten().filter(|corner| {
            let off = **corner - start;
            let ahead = off.dot(along);
            ahead.abs() < RADIUS * 0.3 && (off - along * ahead).length() > RADIUS * 1.4
        });
        assert!(wide.count() > 10, "{cable:?}: the tube drawn has no ball at its start");
        let beside = start + side * RADIUS * 1.5;
        assert!(!inside(app.doc.active_volume(), beside), "{cable:?}: beside the start was held");
        key(&mut app, Named::Enter);
        let body = if cable == Insert::Hung { hung_cable(&app) } else { app.doc.active_volume() };
        assert!(inside(body, beside), "{cable:?}: no ball at the start of the cable added");
    }
}

/// **The tube drawn is the surface of what Apply adds** (issue 592): laid
/// and hung, of a Line, a loop, a line that crosses itself, one with a sharp
/// turn, and one over the edge of the ball and back, with the mirror that
/// each crosses on. The line is up in Edit with its tube drawn, and after
/// Enter every corner of the tube is on the body, joined with the cable, to
/// half a voxel: none outside it, none inside it where the line meets itself,
/// and none off the join, which is as soft as it goes.
#[test]
fn the_tube_drawn_is_the_surface_of_what_apply_adds() {
    /// What it is called, its shape, whether it is closed, and its points.
    type Line = (&'static str, Shape, bool, &'static [(f32, f32)]);
    let cases: [Line; 5] = [
        ("line", Shape::Line, false, &[(-0.6, 0.3), (0.6, 0.2)]),
        ("loop", Shape::Polyline, true, &[(-0.5, 0.3), (0.0, -0.5), (0.5, 0.3)]),
        ("crossing", Shape::Polyline, false, &[(-0.5, 0.3), (0.5, 0.3), (0.3, -0.4), (0.0, 0.6)]),
        ("sharp", Shape::Polyline, false, &[(-0.5, 0.3), (0.5, 0.0), (-0.5, 0.2)]),
        ("edge", Shape::Freehand, false, &[(0.2, 0.2), (1.3, 0.1), (0.3, -0.3)]),
    ];
    for cable in [Insert::Laid, Insert::Hung] {
        for (case, shape, closed, points) in cases {
            let mut app = sketching(cable, shape);
            update(
                &mut app,
                Message::Add(AddMessage::BlendChanged(super::adding::BLEND_SPEC.most())),
            );
            update(&mut app, Message::SymmetryAxisToggled(MirrorAxis::X));
            let points: Vec<Vec2> = points.iter().map(|(x, y)| on_ball(&app, *x, *y)).collect();
            draw_up(&mut app, shape, &points, closed);
            assert!(app.inserts.sketched.is_some(), "{cable:?} {case}: no tube is drawn");
            let tube = app.inserts.preview.clone();
            let before = app.doc.active_volume().duplicated(glam::IVec3::ZERO);
            key(&mut app, Named::Enter);
            assert!(app.inserts.preview.is_empty(), "{cable:?} {case}: the tube stayed");
            assert!(app.inserts.sketched.is_none(), "{cable:?} {case}: its key stayed");
            assert_is_what_was_added(&mut app, &tube, &before, &format!("{cable:?} {case}"));
        }
    }
}

/// Every corner of `tube` outside the body as it was `before` is on the body
/// as it is, to half a voxel: the join at its softest moves the surface by
/// three quarters of one. A hung cable is placed, and joined when it is done.
fn assert_is_what_was_added(
    app: &mut Hani,
    tube: &[[Vec3; 3]],
    before: &hani_core::Volume,
    case: &str,
) {
    // One as soft as this may be long, and be laid beside the window.
    test_support::land_what_was_begun(app);
    app.finish_placed();
    let after = app.doc.active_volume();
    let mut tried = 0;
    // What dips into the body is behind its surface, and not seen.
    for corner in tube.iter().flatten().filter(|at| before.sample_world(**at) > 0.0) {
        let off = after.sample_world(*corner);
        assert!(off.abs() < 0.5, "{case}: {corner} is {off} voxels off");
        tried += 1;
    }
    assert!(tried > 2000, "{case}: only {tried} corners tried");
}

/// A line drawn while a hung cable still waits is drawn joined to that cable
/// too: it is done when the line is begun, as it is at the press of a drag,
/// and not at Apply, which would add another shape than was drawn.
#[test]
fn a_line_over_a_hung_cable_is_drawn_joined_to_it() {
    for cable in [Insert::Laid, Insert::Hung] {
        let mut app = sketching(Insert::Hung, Shape::Line);
        update(&mut app, Message::Add(AddMessage::BlendChanged(super::adding::BLEND_SPEC.most())));
        let line = |app: &Hani, from: (f32, f32), to: (f32, f32)| {
            [on_ball(app, from.0, from.1), on_ball(app, to.0, to.1)]
        };
        let first = line(&app, (-0.5, 0.0), (0.5, 0.0));
        draw_up(&mut app, Shape::Line, &first, false);
        key(&mut app, Named::Enter);
        assert_eq!(app.inserts.placed.len(), 1, "the hung cable does not wait");
        update(&mut app, Message::Add(AddMessage::Chosen(Some(cable))));
        assert_eq!(app.inserts.placed.len(), 1, "it was done before the line");
        let second = line(&app, (0.0, 0.5), (0.0, -0.5));
        draw_up(&mut app, Shape::Line, &second, false);
        let tube = app.inserts.preview.clone();
        let before = app.doc.active_volume().duplicated(glam::IVec3::ZERO);
        key(&mut app, Named::Enter);
        assert_is_what_was_added(&mut app, &tube, &before, &format!("{cable:?} over a hung one"));
    }
}

/// With radial copies a short cable's are each drawn where it is, joined. A
/// long thin one's are drawn from the first, without the join: as many
/// triangles for each, and none further from what Apply adds than the join
/// moves it.
#[test]
fn every_radial_copy_is_drawn() {
    let ways = [(None, 5.0, 0.5, 5), (Some(0.25), 16.0, 1.0, 16)];
    for (radius, copies, off_by, drawn) in ways {
        let mut app = sketching(Insert::Laid, Shape::Polyline);
        if let Some(radius) = radius {
            update(&mut app, Message::Brush(BrushMessage::Radius(radius)));
        }
        update(&mut app, Message::Radial(super::RadialMessage::Copies(copies)));
        update(&mut app, Message::Radial(super::RadialMessage::CopiesDone));
        // The thin one goes to and fro, to be long as well.
        let line = [(-0.5, 0.3), (0.5, 0.2), (0.1, -0.4), (-0.5, 0.0), (0.5, 0.4), (-0.5, -0.4)];
        let knots = if radius.is_some() { 6 } else { 3 };
        let points: Vec<Vec2> = line[..knots].iter().map(|(x, y)| on_ball(&app, *x, *y)).collect();
        draw_up(&mut app, Shape::Polyline, &points, false);
        let tube = app.inserts.preview.clone();
        let twins = app.framed_symmetry().twins(super::MIRROR_CENTRE);
        assert_eq!(twins.copies().len() + 1, drawn);
        // The thin one is drawn from the first of them: its last corner is
        // the first one's, carried.
        let one = tube.len() / drawn;
        let last = twins.copies().last().expect("a copy").point(tube[one - 1][2]);
        assert_eq!(tube[tube.len() - 1][2] == last, radius.is_some(), "drawn the other way");
        let before = app.doc.active_volume().duplicated(glam::IVec3::ZERO);
        key(&mut app, Named::Enter);
        test_support::land_what_was_begun(&mut app);
        let after = app.doc.active_volume();
        let shown: Vec<Vec3> =
            tube.iter().flatten().copied().filter(|at| before.sample_world(*at) > 0.0).collect();
        // Copies cross, and what of one is in another is inside what is added.
        let beyond = shown.iter().filter(|at| after.sample_world(**at) > off_by).count();
        assert!(shown.len() > 2000 && beyond == 0, "{beyond} of {} are beyond", shown.len());
        // Every copy is there: as much is drawn in the place of each.
        for flip in twins.copies() {
            let at = flip.point(tube[0][0]);
            let near = tube.iter().flatten().any(|corner| corner.distance(at) < app.brush.radius);
            assert!(near, "no copy at {at}");
        }
    }
}

/// **The tube follows the line**: drawn while the Line is still being
/// dragged out, made again when a knot is dragged in Edit, and when the
/// view is turned; and the same tube while nothing has changed.
#[test]
fn the_tube_follows_the_line_a_knot_dragged_and_the_view() {
    let mut app = sketching(Insert::Laid, Shape::Line);
    let (from, to) = (on_ball(&app, -0.6, 0.0), on_ball(&app, 0.2, 0.0));
    pressed(&mut app, from);
    moved(&mut app, to);
    // The moves are taken in at the next frame, as the window's are.
    update(&mut app, Message::Frame);
    assert!(!app.inserts.preview.is_empty(), "no tube while the Line is dragged out");
    released(&mut app);
    let first = app.inserts.preview.clone();
    update(&mut app, Message::Frame);
    assert_eq!(app.inserts.preview, first, "the tube changed with nothing else");
    let furthest =
        |tube: &[[Vec3; 3]]| tube.iter().flatten().map(|corner| corner.x).fold(f32::MIN, f32::max);
    let reach = furthest(&first);
    // The end knot dragged further right.
    let further = on_ball(&app, 0.6, 0.0);
    pressed(&mut app, to);
    moved(&mut app, further);
    update(&mut app, Message::Frame);
    let dragging = app.inserts.preview.clone();
    released(&mut app);
    assert!(
        furthest(&dragging) > reach + 5.0,
        "the tube did not follow the knot while it was dragged: {reach} to {}",
        furthest(&dragging)
    );
    let knotted = app.inserts.preview.clone();
    app.camera.yaw = 0.3;
    app.publish_camera();
    update(&mut app, Message::Frame);
    assert_ne!(app.inserts.preview, knotted, "the tube stayed when the view turned");
}

/// The most copies the controls allow, 120 places, of a line that `main` drew
/// and of one it did not, are drawn with no more triangles than the renderer
/// has room for (issue 592): it panicked at 2.8 million. The shorter is drawn
/// in every place.
#[test]
fn the_most_copies_of_a_cable_are_not_too_much_to_draw() {
    for (radius, turns, whole) in [(0.5, 6, true), (0.25, 40, false)] {
        let mut app = sketching(Insert::Laid, Shape::Freehand);
        update(&mut app, Message::Brush(BrushMessage::Radius(radius)));
        let points: Vec<Vec2> = (0..=turns)
            .map(|step| {
                let share = step as f32 / 40.0;
                on_ball(&app, 0.75 * (share * 44.0).sin(), 0.7 - 1.4 * share)
            })
            .collect();
        draw_up(&mut app, Shape::Freehand, &points, false);
        for axis in [MirrorAxis::X, MirrorAxis::Y, MirrorAxis::Z] {
            update(&mut app, Message::SymmetryAxisToggled(axis));
        }
        update(&mut app, Message::Radial(super::RadialMessage::Copies(15.0)));
        update(&mut app, Message::Radial(super::RadialMessage::CopiesDone));
        let copies = app.framed_symmetry().twins(super::MIRROR_CENTRE).copies().to_vec();
        assert_eq!(copies.len(), 119);
        let tube = &app.inserts.preview;
        let most = super::insert_preview::MOST_CARRIED;
        assert!((500_000..=most).contains(&tube.len()), "{radius} mm: {}", tube.len());
        let first = tube[0][0];
        let drawn = copies.iter().filter(|flip| {
            let at = flip.point(first);
            tube.iter().any(|triangle| triangle[0] == at)
        });
        let drawn = drawn.count();
        assert_eq!(drawn == copies.len(), whole, "{radius} mm: {drawn} copies are drawn");
    }
}

/// The tube drawn now, against one made afresh from the line up and the
/// settings as they are.
fn tube_is_fresh(app: &mut Hani) -> bool {
    let held = app.inserts.preview.clone();
    app.inserts.sketched = None;
    app.inserts.dropped = Default::default();
    app.tube_follows_the_sketch();
    held == app.inserts.preview
}

/// **The tube follows every setting it is made from**: with a Polyline up,
/// each change of a setting by its control makes the tube again, and the
/// tube is then the one a fresh start makes. The radius by its slider and
/// by `]`, Lift, Sag (hung: a laid cable lies on the surface and has none),
/// each end, a mirror, and an undo that changes the surface under the line.
#[test]
fn the_tube_follows_each_setting_changed_with_the_line_up() {
    type Change = fn(&mut Hani);
    let cases: [(&str, Insert, Change); 13] = [
        ("radius, laid", Insert::Laid, |app| {
            update(app, Message::Brush(BrushMessage::Radius(5.0)))
        }),
        ("radius, hung", Insert::Hung, |app| {
            update(app, Message::Brush(BrushMessage::Radius(5.0)))
        }),
        ("radius by ]", Insert::Laid, |app| {
            test_support::key_down(app, "]");
            test_support::key_up(app, "]");
        }),
        ("lift", Insert::Laid, |app| update(app, Message::Add(AddMessage::LiftChanged(0.0)))),
        ("sag", Insert::Hung, |app| update(app, Message::Add(AddMessage::SagChanged(0.8)))),
        ("start, laid", Insert::Laid, |app| {
            update(app, Message::Add(AddMessage::StartChosen(hani_core::solid::End::Ball)));
        }),
        ("end, hung", Insert::Hung, |app| {
            update(app, Message::Add(AddMessage::EndChosen(hani_core::solid::End::Flange)));
        }),
        ("mirror, laid", Insert::Laid, |app| {
            update(app, Message::SymmetryAxisToggled(MirrorAxis::X));
        }),
        ("mirror, hung", Insert::Hung, |app| {
            update(app, Message::SymmetryAxisToggled(MirrorAxis::X));
        }),
        ("soft join", Insert::Laid, |app| update(app, Message::Add(AddMessage::BlendChanged(4.0)))),
        ("a body of its own", Insert::Hung, |app| {
            update(app, Message::Add(AddMessage::SeparateToggled(true)));
        }),
        ("the invert key", Insert::Laid, |app| {
            let down = PointerEvent::Modifiers { shift: false, control: true, alt: false };
            update(app, Message::Pointer(down));
        }),
        ("undo", Insert::Laid, |app| update(app, Message::Undo)),
    ];
    // Every case is tried, and those that fail are named together.
    let mut stale = Vec::new();
    for (case, cable, change) in cases {
        let mut app = cabling(cable);
        if case == "undo" {
            // A groove cut by a drag across the ball with the invert key,
            // under the line. A groove leaves the ball's bounds as they
            // were, and with them the view's depth, which is in the key:
            // only the document's revision says that the undo changed it.
            let invert = |app: &mut Hani, down: bool| {
                let event = PointerEvent::Modifiers { shift: false, control: down, alt: false };
                update(app, Message::Pointer(event));
            };
            let (from, to) = (on_ball(&app, -0.6, 0.0), on_ball(&app, 0.6, 0.0));
            invert(&mut app, true);
            pressed(&mut app, from);
            for step in 1..=10 {
                moved(&mut app, from.lerp(to, step as f32 / 10.0));
            }
            released(&mut app);
            invert(&mut app, false);
        }
        update(&mut app, Message::Sketch(SketchMessage::StrokeShape(Some(Shape::Polyline))));
        update(&mut app, Message::Sketch(SketchMessage::StrokeEdit(true)));
        let points = [on_ball(&app, -0.6, 0.3), on_ball(&app, 0.0, -0.5), on_ball(&app, 0.6, 0.25)];
        draw_up(&mut app, Shape::Polyline, &points, false);
        let before = app.inserts.preview.clone();
        assert!(!before.is_empty(), "{case}: no tube is drawn");
        let bounds = app.doc.active_volume().world_bounds();
        change(&mut app);
        assert!(app.sketch.sketcher.editing(), "{case}: the line was taken down");
        if case == "undo" {
            assert_eq!(app.doc.active_volume().world_bounds(), bounds, "the undo moved the bounds");
        }
        let followed = app.inserts.preview != before;
        if !followed || !tube_is_fresh(&mut app) {
            stale.push(case);
        }
    }
    assert!(stale.is_empty(), "the tube is not the one the settings make after: {stale:?}");
}

/// **No tube with Shift held**: Shift with a cable in hand smooths, and
/// Apply would lay no cable, so none is drawn; let go, it is again.
#[test]
fn shift_held_draws_no_tube_and_let_go_draws_it_again() {
    let shift = |app: &mut Hani, down: bool| {
        let event = PointerEvent::Modifiers { shift: down, control: false, alt: false };
        update(app, Message::Pointer(event));
    };
    for cable in [Insert::Laid, Insert::Hung] {
        let mut app = sketching(cable, Shape::Line);
        let line = [on_ball(&app, -0.6, 0.0), on_ball(&app, 0.6, 0.0)];
        draw_up(&mut app, Shape::Line, &line, false);
        let tube = app.inserts.preview.clone();
        assert!(!tube.is_empty(), "{cable:?}: no tube is drawn");
        shift(&mut app, true);
        assert!(app.inserts.preview.is_empty(), "{cable:?}: a tube is drawn with Shift held");
        shift(&mut app, false);
        assert_eq!(app.inserts.preview, tube, "{cable:?}: the tube did not come back");
    }
}

/// **Shift at Apply smooths along the line** (issue 570), as a Shift drag
/// over a cable does, and so does the pen's button set to smooth: the
/// field is what the Smooth brush itself, at the cable's own thickness,
/// lays along the same line; no body is added and nothing placed; and it
/// is one undo entry, which takes the smoothing away to the bit.
#[test]
fn shift_at_apply_smooths_along_the_line_and_adds_nothing() {
    fn smoothing(app: &mut Hani, pen: bool, down: bool) {
        if pen {
            update(
                app,
                Message::PenButton(PenButtonMessage::Pressed(
                    PenButton::Upper,
                    crate::pen::PenPress::of(down),
                )),
            );
        } else {
            let event = PointerEvent::Modifiers { shift: down, control: false, alt: false };
            update(app, Message::Pointer(event));
        }
    }
    let line =
        |app: &Hani| [on_ball(app, -0.6, 0.3), on_ball(app, 0.0, -0.5), on_ball(app, 0.6, 0.25)];
    // The Smooth brush itself laid along the line by the brush's road.
    let mut by_the_brush = brushing(Workspace::Sculpt);
    update(&mut by_the_brush, Message::Brush(BrushMessage::Kind(BrushKind::Smooth)));
    update(&mut by_the_brush, Message::Brush(BrushMessage::Radius(RADIUS)));
    update(&mut by_the_brush, Message::Sketch(SketchMessage::StrokeShape(Some(Shape::Polyline))));
    update(&mut by_the_brush, Message::Sketch(SketchMessage::StrokeEdit(true)));
    let points = line(&by_the_brush);
    draw_up(&mut by_the_brush, Shape::Polyline, &points, false);
    update(&mut by_the_brush, Message::Sketch(SketchMessage::Apply));
    for (cable, pen) in [(Insert::Laid, false), (Insert::Hung, false), (Insert::Laid, true)] {
        let cable = (cable, if pen { "the pen's button" } else { "Shift" });
        let mut app = sketching(cable.0, Shape::Polyline);
        update(
            &mut app,
            Message::PenButton(PenButtonMessage::Set(PenButton::Upper, PenAction::Smooth)),
        );
        let points = line(&app);
        draw_up(&mut app, Shape::Polyline, &points, false);
        let (nodes, entries) = (app.doc.node_count(), app.history.stats().undo_entries);
        let fresh = super::test_support::digest(&app);
        smoothing(&mut app, pen, true);
        update(&mut app, Message::Sketch(SketchMessage::Apply));
        smoothing(&mut app, pen, false);
        assert!(!app.sketch.sketcher.is_up(), "{cable:?}: Apply left the line up");
        assert_ne!(super::test_support::digest(&app), fresh, "{cable:?}: nothing was smoothed");
        assert!(same_field(&app, &by_the_brush), "{cable:?}: not the Smooth brush along the line");
        assert_eq!(app.doc.node_count(), nodes, "{cable:?}: a body was added");
        assert!(app.waiting_shape().is_none(), "{cable:?}: a cable was placed");
        assert!(app.inserts.press.is_none(), "{cable:?}: a press is held");
        assert_eq!(app.history.stats().undo_entries, entries + 1, "{cable:?}: not one entry");
        update(&mut app, Message::Undo);
        assert_eq!(super::test_support::digest(&app), fresh, "{cable:?}: the undo left a change");
        assert_eq!(app.doc.node_count(), nodes, "{cable:?}: the undo took away a body");
    }
}

/// **The cable's thickness is its own** (issue 446): with another tool
/// taken up and given another size, and the cable taken up again, the tube
/// is drawn and Apply adds the cable at the cable's own thickness, as where
/// nothing else was taken up.
#[test]
fn the_tube_and_apply_keep_the_cables_own_thickness_past_another_tool() {
    let line =
        |app: &Hani| [on_ball(app, -0.6, 0.3), on_ball(app, 0.0, -0.5), on_ball(app, 0.6, 0.25)];
    fn applied(app: &Hani, cable: Insert) -> &hani_core::Volume {
        if cable == Insert::Hung { hung_cable(app) } else { app.doc.active_volume() }
    }
    for cable in [Insert::Laid, Insert::Hung] {
        let mut kept = sketching(cable, Shape::Polyline);
        let points = line(&kept);
        draw_up(&mut kept, Shape::Polyline, &points, false);
        let mut app = cabling(cable);
        update(&mut app, Message::Add(AddMessage::Chosen(None)));
        assert!(!app.cable_in_hand(), "{cable:?}: the cable was not put down");
        update(&mut app, Message::Brush(BrushMessage::Radius(RADIUS * 3.0)));
        update(&mut app, Message::Add(AddMessage::Chosen(Some(cable))));
        update(&mut app, Message::Sketch(SketchMessage::StrokeShape(Some(Shape::Polyline))));
        update(&mut app, Message::Sketch(SketchMessage::StrokeEdit(true)));
        draw_up(&mut app, Shape::Polyline, &points, false);
        assert!(!app.inserts.preview.is_empty(), "{cable:?}: no tube is drawn");
        assert!(app.inserts.preview == kept.inserts.preview, "{cable:?}: another tube");
        update(&mut kept, Message::Sketch(SketchMessage::Apply));
        update(&mut app, Message::Sketch(SketchMessage::Apply));
        let (one, other) = (applied(&app, cable), applied(&kept, cable));
        assert!(hani_core::testing::same_field(one, other), "{cable:?}: another cable added");
    }
}

/// **No tube over a body not drawn**: with the ball outside the solo scope
/// Apply lays nothing, so no tube is drawn; out of solo, it is again.
#[test]
fn no_tube_is_drawn_while_the_body_in_hand_is_not() {
    let mut app = sketching(Insert::Laid, Shape::Line);
    let line = [on_ball(&app, -0.6, 0.0), on_ball(&app, 0.6, 0.0)];
    draw_up(&mut app, Shape::Line, &line, false);
    let mut volume = hani_core::Volume::new(app.doc.voxel_size());
    volume.seed_sphere(Vec3::new(60.0, 0.0, 0.0), 6.0);
    volume.mark_everything_dirty();
    let other = app.doc.add_body("Other", volume);
    app.remesh_dirty();
    update(&mut app, Message::Frame);
    let tube = app.inserts.preview.clone();
    assert!(!tube.is_empty(), "no tube is drawn");
    update(&mut app, Message::Outliner(OutlinerMessage::SoloEntered(other)));
    assert!(!app.active_is_drawn(), "the ball is still drawn");
    assert!(app.sketch.sketcher.editing(), "solo took the line down");
    assert!(app.inserts.preview.is_empty(), "a tube is drawn over a body not drawn");
    update(&mut app, Message::Outliner(OutlinerMessage::SoloExited));
    assert_eq!(app.inserts.preview, tube, "the tube did not come back");
}

/// **The tube is mirrored as the cable is**: with the X mirror on, a laid
/// Line on the right of the ball draws a tube on the left too, and lays
/// its twin there.
#[test]
fn the_tube_and_the_cable_are_mirrored() {
    let mut app = sketching(Insert::Laid, Shape::Line);
    update(&mut app, Message::SymmetryAxisToggled(MirrorAxis::X));
    let points = [on_ball(&app, 0.2, -0.3), on_ball(&app, 0.7, 0.2)];
    draw_up(&mut app, Shape::Line, &points, false);
    let left = app.inserts.preview.iter().flatten().filter(|corner| corner.x < -5.0).count();
    let right = app.inserts.preview.iter().flatten().filter(|corner| corner.x > 5.0).count();
    // The two are cut into cells of one grid, and a corner may fall either
    // side of the 5 mm.
    assert!(
        left > 1000 && left.abs_diff(right) * 100 < left,
        "the tube has {left} corners on the left, {right} right"
    );
    let middle = centre_over(&app, points[0].lerp(points[1], 0.5)).expect("off the ball");
    key(&mut app, Named::Enter);
    let twin = Vec3::new(-middle.x, middle.y, middle.z);
    assert!(inside(app.doc.active_volume(), middle), "no cable");
    assert!(inside(app.doc.active_volume(), twin), "no twin of the cable");
}

// --- the gesture ---------------------------------------------------------------------

/// **One undo puts the cable back**: laid, the ball is as it was to the
/// bit; hung, the body placed is gone.
#[test]
fn one_undo_takes_the_cable_back() {
    for cable in [Insert::Laid, Insert::Hung] {
        let mut app = sketching(cable, Shape::Polyline);
        let points = [on_ball(&app, -0.6, 0.2), on_ball(&app, -0.1, -0.4), on_ball(&app, 0.6, 0.1)];
        draw_up(&mut app, Shape::Polyline, &points, false);
        let (field, nodes) =
            (app.doc.active_volume().duplicated(glam::IVec3::ZERO), app.doc.node_count());
        key(&mut app, Named::Enter);
        assert!(
            !hani_core::testing::same_field(&field, app.doc.active_volume())
                || app.doc.node_count() > nodes,
            "{cable:?}: nothing was added"
        );
        update(&mut app, Message::Undo);
        assert!(
            hani_core::testing::same_field(&field, app.doc.active_volume()),
            "{cable:?}: one undo did not put the body back"
        );
        assert_eq!(app.doc.node_count(), nodes, "{cable:?}: one undo left a body");
    }
}

/// **On Transform's Place a line lays the cable as a body of its own**, laid
/// or hung and by every shape: the body in hand is as it was to the bit, the
/// tube drawn is the surface of the new body, mirrored, and one undo takes it
/// away (issue 592).
#[test]
fn on_place_a_line_lays_a_cable_that_is_a_body_of_its_own() {
    for cable in [Insert::Laid, Insert::Hung] {
        for shape in Shape::ALL {
            let case = format!("{cable:?} {shape:?}");
            let mut app = placing(cable);
            update(&mut app, Message::Sketch(SketchMessage::StrokeShape(Some(shape))));
            update(&mut app, Message::Sketch(SketchMessage::StrokeEdit(true)));
            update(&mut app, Message::SymmetryAxisToggled(MirrorAxis::X));
            let ball = app.doc.active();
            let line = [on_ball(&app, 0.2, 0.3), on_ball(&app, 0.5, -0.3), on_ball(&app, 0.7, 0.2)];
            draw_up(&mut app, shape, &line, false);
            let tube = app.inserts.preview.clone();
            let field = app.doc.active_volume().duplicated(glam::IVec3::ZERO);
            let (nodes, entries) = (app.doc.node_count(), app.history.stats().undo_entries);
            key(&mut app, Named::Enter);
            assert_eq!(app.doc.node_count(), nodes + 1, "{case}: {}", app.status);
            assert_eq!(app.history.stats().undo_entries, entries + 1, "{case}: undo entries");
            let volume = |app: &Hani, id| {
                let node = app.doc.node(id).expect("no such body");
                node.volume().expect("not a body").duplicated(glam::IVec3::ZERO)
            };
            assert!(
                hani_core::testing::same_field(&field, &volume(&app, ball)),
                "{case}: the body in hand was changed"
            );
            let added = hung_cable(&app);
            assert!(tube.len() > 1000, "{case}: a tube of {} triangles", tube.len());
            for corner in tube.iter().flatten() {
                let off = added.sample_world(*corner);
                assert!(off.abs() < 0.5, "{case}: {corner} is {off} voxels off");
            }
            assert!(tube.iter().flatten().any(|corner| corner.x < -2.0), "{case}: no twin");
            update(&mut app, Message::Undo);
            assert_eq!(app.doc.node_count(), nodes, "{case}: one undo left a body");
        }
    }
}

/// On Place the strip is a cable's alone: a part of another kind has none,
/// and taking one up, or another tool, puts away a line that is up.
#[test]
fn on_place_the_strip_is_shown_for_a_cable_alone() {
    let ball = AddMessage::Chosen(Some(Insert::Shape(hani_core::solid::Form::Ball)));
    for away in [Message::Add(ball), Message::RailChosen(crate::app::Rail::Transform)] {
        let mut app = placing(Insert::Laid);
        assert!(app.stroke_strip_shown() && app.stroke_live(), "a cable has no live strip");
        update(&mut app, Message::Sketch(SketchMessage::StrokeShape(Some(Shape::Freehand))));
        update(&mut app, Message::Sketch(SketchMessage::StrokeEdit(true)));
        let line = [on_ball(&app, -0.6, 0.0), on_ball(&app, 0.6, 0.0)];
        draw_up(&mut app, Shape::Freehand, &line, false);
        let nodes = app.doc.node_count();
        update(&mut app, away.clone());
        assert!(!app.stroke_strip_shown(), "{away:?}: the strip is shown");
        assert!(!app.sketch.sketcher.is_up(), "{away:?}: the line stayed up");
        assert!(app.inserts.preview.is_empty(), "{away:?}: the tube stayed");
        assert_eq!(app.doc.node_count(), nodes, "{away:?}: a body was added");
    }
}

/// Shift on Place does not smooth, there as in a drag: the cable is drawn and
/// added. Nor does the invert key take anything away, or draw it in red: a
/// body of its own is added whatever is held.
#[test]
fn on_place_shift_and_the_invert_key_do_what_they_do_to_a_drag() {
    for (shift, control) in [(true, false), (false, true)] {
        let held = if shift { "Shift" } else { "Ctrl" };
        let modifiers = PointerEvent::Modifiers { shift, control, alt: false };
        // What a drag along the same pixels adds.
        let mut dragged = placing(Insert::Laid);
        let line = [on_ball(&dragged, -0.6, 0.1), on_ball(&dragged, 0.6, 0.1)];
        update(&mut dragged, Message::Pointer(modifiers));
        pressed(&mut dragged, line[0]);
        for step in 1..=300 {
            moved(&mut dragged, line[0].lerp(line[1], step as f32 / 300.0));
        }
        assert!(!dragged.preview_cuts(), "{held}: the drag is drawn as a cut");
        released(&mut dragged);

        let mut app = placing(Insert::Laid);
        update(&mut app, Message::Sketch(SketchMessage::StrokeShape(Some(Shape::Line))));
        update(&mut app, Message::Sketch(SketchMessage::StrokeEdit(true)));
        draw_up(&mut app, Shape::Line, &line, false);
        update(&mut app, Message::Pointer(modifiers));
        assert!(!app.inserts.preview.is_empty(), "{held}: no tube is drawn");
        let tips = tips_of(|| app.sketch_bar());
        assert!(!tips.iter().any(|tip| tip.contains("Shift")), "a tip has Shift in it: {tips:?}");
        assert!(tips.iter().any(|tip| tip.contains("a body of its own")), "{tips:?}");
        assert!(!app.preview_cuts(), "{held}: it is drawn as a cut");
        key(&mut app, Named::Enter);
        assert_eq!(app.doc.node_count(), dragged.doc.node_count(), "{held}: bodies");
        for along in [0.05, 0.5, 0.95] {
            let middle = centre_over(&app, line[0].lerp(line[1], along)).expect("off the ball");
            for (which, app) in [("the line", &app), ("the drag", &dragged)] {
                assert!(inside(hung_cable(app), middle), "{held}: {which} has none at {along}");
            }
        }
    }
}

/// **Escape puts the line away and adds nothing**, and says so; and the
/// cable put down takes the line and its tube with it, and a Freehand only
/// a cable is offered back to Drawn.
#[test]
fn escape_and_the_cable_put_down_add_nothing() {
    let untouched = sketching(Insert::Laid, Shape::Line);
    let mut app = sketching(Insert::Laid, Shape::Line);
    let line = [on_ball(&app, -0.6, 0.0), on_ball(&app, 0.6, 0.0)];
    draw_up(&mut app, Shape::Line, &line, false);
    escape(&mut app);
    assert!(!app.sketch.sketcher.is_up(), "Escape left the line up");
    assert_eq!(app.status, "cancelled the cable");
    assert!(app.inserts.preview.is_empty() && app.inserts.sketched.is_none(), "the tube stayed");
    assert!(same_field(&app, &untouched), "Escape added a cable");

    let mut app = sketching(Insert::Laid, Shape::Freehand);
    draw_up(&mut app, Shape::Freehand, &line, false);
    update(&mut app, Message::Add(AddMessage::Chosen(None)));
    assert!(!app.inserting(), "the cable is still in hand");
    assert!(!app.sketch.sketcher.is_up(), "the line stayed up with the cable put down");
    assert!(app.inserts.preview.is_empty() && app.inserts.sketched.is_none(), "the tube stayed");
    assert_eq!(app.sketch.stroke_shape, None, "Freehand is still chosen for a brush");
    assert!(same_field(&app, &untouched), "putting the cable down added one");
}

/// **With the strip at Drawn the drag is the cable's, as it was**: a
/// press over the ball draws no line, and the drag lays the cable. Shown
/// after a Line was chosen and put back.
#[test]
fn with_the_strip_at_drawn_the_drag_lays_the_cable() {
    for cable in [Insert::Laid, Insert::Hung] {
        let mut app = sketching(cable, Shape::Line);
        update(&mut app, Message::Sketch(SketchMessage::StrokeShape(None)));
        assert!(!app.stroke_sketches(), "{cable:?}: Drawn sketches");
        let untouched = sketching(cable, Shape::Line);
        let (nodes, entries) = (app.doc.node_count(), app.history.stats().undo_entries);
        let (from, to) = (on_ball(&app, -0.5, 0.3), on_ball(&app, 0.5, 0.3));
        pressed(&mut app, from);
        assert!(!app.sketch.sketcher.is_up(), "{cable:?}: the press drew a line");
        for step in 1..=12 {
            moved(&mut app, from.lerp(to, step as f32 / 12.0));
        }
        released(&mut app);
        assert!(app.inserts.sketched.is_none(), "{cable:?}: a drag drew a sketch's tube");
        assert_eq!(app.history.stats().undo_entries, entries + 1, "{cable:?}: not one entry");
        assert!(
            !same_field(&app, &untouched) || app.doc.node_count() > nodes,
            "{cable:?}: the drag laid nothing"
        );
    }
}

/// **Two knots a pixel apart** lay a ball of the cable, or say there is
/// too little line; nothing worse.
#[test]
fn two_knots_a_pixel_apart() {
    for cable in [Insert::Laid, Insert::Hung] {
        let mut app = sketching(cable, Shape::Polyline);
        let at = on_ball(&app, 0.1, 0.1);
        clicked(&mut app, at);
        clicked(&mut app, at + v(1.0, 0.0));
        key(&mut app, Named::Enter);
        if app.sketch.sketcher.editing() {
            key(&mut app, Named::Enter);
        }
        assert!(!app.sketch.sketcher.is_up(), "{cable:?}: the line stayed up: {}", app.status);
    }
}

// --- the cost -----------------------------------------------------------------------

/// What making the tube again costs when a knot of a long line is dragged,
/// in a new document seen straight on: a Curve of twelve knots looping over
/// the ball, laid and hung, at a radius of 3 mm and of 12 mm, with the X
/// and Y mirrors on. The best and the worst of 20 moves of a knot, in
/// milliseconds, each move one pointer event and the frame after it, and
/// each seen to make the tube again. Not a
/// claim: run by hand,
/// `cargo test --release -p hani-app -- --ignored what_a_move_of_a_knot_costs --nocapture`.
#[test]
#[ignore = "a measurement, run by hand"]
fn what_a_move_of_a_knot_costs() {
    for cable in [Insert::Laid, Insert::Hung] {
        for radius in [3.0, 12.0] {
            let mut app = sketching(cable, Shape::Curve);
            update(&mut app, Message::Brush(BrushMessage::Radius(radius)));
            update(&mut app, Message::SymmetryAxisToggled(MirrorAxis::X));
            update(&mut app, Message::SymmetryAxisToggled(MirrorAxis::Y));
            let points: Vec<Vec2> = (0..12)
                .map(|step| {
                    let angle = std::f32::consts::TAU * step as f32 / 13.0;
                    on_ball(&app, 0.8 * angle.cos(), 0.8 * angle.sin() * (0.5 + step as f32 / 24.0))
                })
                .collect();
            let sketch = draw_up(&mut app, Shape::Curve, &points, false);
            let pixels = stroke_pixels(&sketch.line(), false).len();
            let knot = points[5];
            pressed(&mut app, knot);
            // Past the click's slop first, so that each move timed moves the
            // knot and makes the tube again.
            moved(&mut app, knot + v(8.0, 0.0));
            update(&mut app, Message::Frame);
            let (mut best, mut worst) = (f32::INFINITY, 0.0_f32);
            for step in 1..=20 {
                let before = app.inserts.preview.clone();
                let started = web_time::Instant::now();
                moved(&mut app, knot + v(8.0 + step as f32, 0.5 * step as f32));
                update(&mut app, Message::Frame);
                let took = started.elapsed().as_secs_f32() * 1000.0;
                assert_ne!(app.inserts.preview, before, "move {step} made no new tube");
                best = best.min(took);
                worst = worst.max(took);
            }
            released(&mut app);
            let triangles = app.inserts.preview.len();
            eprintln!(
                "{cable:?} radius {radius} mm: best {best:.2} ms, worst {worst:.2} ms a move, \
                 {pixels} pixels of line, {triangles} triangles"
            );
        }
    }
}

/// What drawing a long Freehand line with a cable in hand costs (issue
/// 586): a scribble over the ball in 300 moves, each a pointer event and
/// the frame after it, laid and hung, at 0.25 mm and 1 mm. Not a claim: run
/// by hand,
/// `cargo test --release -p hani-app -- --ignored what_a_long_freehand_cable_costs --nocapture`.
#[test]
#[ignore = "a measurement, run by hand"]
fn what_a_long_freehand_cable_costs() {
    for cable in [Insert::Laid, Insert::Hung] {
        for radius in [0.25, 1.0] {
            let mut app = sketching(cable, Shape::Freehand);
            update(&mut app, Message::Brush(BrushMessage::Radius(radius)));
            let at = |app: &Hani, step: usize| {
                let share = step as f32 / 300.0;
                let across = 0.75 * (share * 44.0).sin();
                on_ball(app, across, 0.7 - 1.4 * share)
            };
            let start = at(&app, 0);
            pressed(&mut app, start);
            let (mut worst, mut all, mut line) = (0.0_f32, 0.0_f32, 0.0_f32);
            for step in 1..=300 {
                let to = at(&app, step);
                line += to.distance(at(&app, step - 1));
                let started = web_time::Instant::now();
                moved(&mut app, to);
                update(&mut app, Message::Frame);
                let took = started.elapsed().as_secs_f32() * 1000.0;
                worst = worst.max(took);
                all += took;
            }
            released(&mut app);
            let new = std::mem::take(&mut app.inserts.dropped).into_inner().asked;
            let sketch = app.sketch.sketcher.picture().expect("a line").sketch;
            let triangles = app.inserts.preview.len();
            let started = web_time::Instant::now();
            let path = app.cable_line(&sketch).expect("a cable");
            let path_ms = started.elapsed().as_secs_f32() * 1000.0;
            let started = web_time::Instant::now();
            app.preview_cable(&path.points, path.closed);
            let tube_ms = started.elapsed().as_secs_f32() * 1000.0;
            let mut copied = String::new();
            for copies in [2.0, 16.0] {
                update(&mut app, Message::Radial(super::RadialMessage::Copies(copies)));
                update(&mut app, Message::Radial(super::RadialMessage::CopiesDone));
                let started = web_time::Instant::now();
                app.preview_cable(&path.points, path.closed);
                let took = started.elapsed().as_secs_f32() * 1000.0;
                copied += &format!(", {took:.1} ms with {copies:.0} radial copies");
            }
            update(&mut app, Message::Radial(super::RadialMessage::Copies(1.0)));
            update(&mut app, Message::Radial(super::RadialMessage::CopiesDone));
            let started = web_time::Instant::now();
            key(&mut app, Named::Enter);
            let apply = started.elapsed().as_secs_f32() * 1000.0;
            eprintln!(
                "{cable:?} {radius} mm: {line:.0} px, {} points, {triangles} triangles; a move \
                 {:.1} ms mean, {worst:.1} worst, {new} pixels dropped; at the end all of the path {path_ms:.1} ms, the tube \
                 {tube_ms:.1} ms{copied}; Apply {apply:.0} ms",
                path.points.len(),
                all / 300.0,
            );
        }
    }
}

/// **A long cable laid beside the window is the one laid in the press**, to
/// the byte: along a line that crosses itself, in a mirror and three radial
/// copies, added and taken away, with a narrow join and the softest, joined and
/// as a body of its own, under a mask. One undo takes it back. And past the
/// memory ceiling it is refused at Apply, with the line left up in Edit.
#[test]
fn a_long_cable_is_the_one_laid_in_the_press() {
    let bytes = |app: &Hani| {
        let mut bytes = Vec::new();
        hani_core::project::write(&mut bytes, &app.doc, &app.project_state()).expect("in memory");
        bytes
    };
    for (place, blend, cuts) in [(false, 1.0, true), (false, 8.0, false), (true, 1.0, false)] {
        let what = format!("Place {place}, join {blend}, cut {cuts}");
        let left = [u64::MAX, 0].map(|long| {
            let mut app = if place { placing(Insert::Laid) } else { cabling(Insert::Laid) };
            app.inserts.blend = blend;
            app.inserts.long_join = long;
            update(&mut app, Message::SymmetryAxisToggled(MirrorAxis::X));
            update(&mut app, Message::Radial(super::RadialMessage::Copies(3.0)));
            update(&mut app, Message::Radial(super::RadialMessage::CopiesDone));
            update(&mut app, Message::Sketch(SketchMessage::StrokeShape(Some(Shape::Polyline))));
            update(&mut app, Message::Sketch(SketchMessage::StrokeEdit(true)));
            let line = [(-0.5, -0.4), (0.5, 0.4), (0.5, -0.4), (-0.5, 0.4)];
            let line = line.map(|(x, y)| on_ball(&app, x, y));
            draw_up(&mut app, Shape::Polyline, &line, false);
            // Under a mask in grades the order of the pieces tells.
            let (lo, hi) = (glam::IVec3::splat(-200), glam::IVec3::splat(200));
            app.doc
                .active_volume_mut()
                .edit_mask(lo, hi, |voxel, _, _| (voxel.x * 3 + voxel.y * 2).clamp(0, 200) as u8);
            let before = bytes(&app);
            let body = app.doc.active_volume().duplicated(glam::IVec3::ZERO);
            let bodies = app.doc.body_count();
            if cuts {
                let down = PointerEvent::Modifiers { shift: false, control: true, alt: false };
                update(&mut app, Message::Pointer(down));
            }
            if long == 0 {
                let ceiling = std::mem::replace(&mut app.ceiling, 1);
                key(&mut app, Named::Enter);
                assert!(app.status.contains("ceiling"), "{what}: {}", app.status);
                assert!(app.sketch.sketcher.editing(), "{what}: the line went");
                app.ceiling = ceiling;
            }
            key(&mut app, Named::Enter);
            assert_eq!(app.long_work.is_running(), long == 0, "{what}: {}", app.status);
            test_support::land_what_was_begun(&mut app);
            let after = bytes(&app);
            assert!(after != before, "{what}: nothing was laid: {}", app.status);
            update(&mut app, Message::Undo);
            // The field, and not how each brick of it is kept.
            let back = hani_core::testing::same_field(app.doc.active_volume(), &body);
            assert!(back && app.doc.body_count() == bodies, "{what}: one undo leaves some of it");
            after
        });
        assert!(left[0] == left[1], "{what}: another cable beside the window");
    }
}

/// What of a line lies where it lay is not dropped onto the model again: a
/// Freehand line drawn on drops its new end, and not the whole of it. A view
/// turned drops all of it.
#[test]
fn a_line_that_grows_is_dropped_only_where_it_is_new() {
    let mut app = sketching(Insert::Laid, Shape::Freehand);
    let at = |app: &Hani, step: usize| {
        let share = step as f32 / 150.0;
        on_ball(app, 0.6 * (share * 44.0).sin(), 0.6 - 1.2 * share)
    };
    let start = at(&app, 0);
    pressed(&mut app, start);
    // Over all its moves, and not at each: now and then the path is fitted
    // with other knots, and the line lies a little otherwise further back.
    let mut all = 0;
    for step in 1..=150 {
        let to = at(&app, step);
        moved(&mut app, to);
        update(&mut app, Message::Frame);
        all += stroke_pixels(&app.sketch.sketcher.picture().expect("a line").sketch.line(), false)
            .len();
    }
    let new = app.inserts.dropped.borrow().asked;
    assert!(all > 5000 && new * 4 < all, "{new} of {all} pixels were dropped again");
    app.camera.yaw = 0.3;
    app.publish_camera();
    update(&mut app, Message::Frame);
    assert!(tube_is_fresh(&mut app), "the tube of the view before");
}

/// Where the time of an Apply goes (issue 586): the scribble of
/// `what_a_long_freehand_cable_costs`, laid and hung, at 0.25 and 1 mm, in
/// Sculpt and on Place, and laid by a drag; and a laid line whose end is in
/// the air four windows outside. Not a claim: run by hand,
/// `cargo test --release -p hani-app -- --ignored what_an_apply_of_a_long_cable_costs --nocapture`.
///
/// The remesh, the measuring and the end of the stroke are the phase
/// timer's. The join is run again on a copy of the body, with and without
/// its wide part.
#[test]
#[ignore = "a measurement, run by hand"]
fn what_an_apply_of_a_long_cable_costs() {
    use super::phases::Phase;
    use hani_core::solid::{self, How, Join, Solid, Step};
    let at = |app: &Hani, step: usize| {
        let share = step as f32 / 300.0;
        on_ball(app, 0.75 * (share * 44.0).sin(), 0.7 - 1.4 * share)
    };
    let ms = |since: web_time::Instant| since.elapsed().as_secs_f32() * 1000.0;
    // What is done while `with` runs, and the frame after it.
    let timed = |app: &mut Hani, with: &dyn Fn(&mut Hani)| {
        update(app, Message::Frame);
        app.phases.begin_run();
        let started = web_time::Instant::now();
        with(app);
        let took = ms(started);
        // One that went beside the window: how long until it is there, and the
        // longest frame meanwhile, its landing's most likely.
        let mut beside = String::new();
        let mut longest = 0.0_f32;
        while app.long_work.is_running() {
            std::thread::sleep(std::time::Duration::from_millis(10));
            let frame = web_time::Instant::now();
            update(app, Message::Frame);
            longest = longest.max(ms(frame));
            beside = format!(", in place after {:.0}, frames to {longest:.0}", ms(started));
        }
        update(app, Message::Frame);
        let of = |frames: &[super::phases::Frame], phase| -> f32 {
            frames.iter().map(|frame| frame.of(phase)).sum()
        };
        let frames = app.phases.end_run();
        let meshed: u32 = frames.iter().map(|frame| frame.meshed).sum();
        let by = [Phase::Remesh, Phase::After, Phase::Finish].map(|phase| of(&frames, phase));
        format!(
            "{took:.0} ms{beside}, of it remesh {:.0} ({meshed} bricks), measuring {:.0}, finishing {:.0}",
            by[0], by[1], by[2]
        )
    };
    let shares = |app: &mut Hani, whole: String, what: String| {
        let sketch = app.sketch.sketcher.picture().expect("a line").sketch;
        let started = web_time::Instant::now();
        let path = app.cable_line(&sketch).expect("a cable");
        let path_ms = ms(started);
        let radius = app.brush.radius;
        let steps: Vec<Step> =
            (path.points.windows(2)).map(|run| Step { from: run[0], to: run[1], radius }).collect();
        let long: f32 = path.points.windows(2).map(|run| run[0].distance(run[1])).sum();
        let blend = app.inserts.blend;
        let join = if app.inserts.separate {
            let solids: Vec<&dyn Solid> = steps.iter().map(|step| step as &dyn Solid).collect();
            let started = web_time::Instant::now();
            let made = solid::body(app.doc.voxel_size(), &solids);
            format!("the body made {:.0} ms ({} bricks)", ms(started), made.brick_count())
        } else {
            let joined = |blend: f32| {
                let mut volume = app.doc.active_volume().duplicated(glam::IVec3::ZERO);
                volume.begin_stroke();
                let mut join = Join::new();
                join.begin();
                let started = web_time::Instant::now();
                let solids: Vec<&dyn Solid> = steps.iter().map(|step| step as &dyn Solid).collect();
                let how = How { cut: false, blend };
                join.add_all(&mut volume, &solids, how);
                let took = ms(started);
                let work = Join::work_of(app.doc.active_volume(), &solids, how);
                (took, work as f32 / 1.0e6)
            };
            let (narrow, both) = (joined(blend.min(2.0)), joined(blend));
            format!(
                "the join {:.0} ms ({:.1} million voxels), {:.0} ({:.1}) without its wide part",
                both.0, both.1, narrow.0, narrow.1
            )
        };
        let count = steps.len();
        eprintln!("{what}: {count} pieces, {long:.0} mm; {whole}; path {path_ms:.1} ms; {join}");
    };
    // The softest join there is as well, whose wide part is each piece's own.
    let softest = solid::MOST_BLEND;
    for (place, cable, blend) in [
        (false, Insert::Laid, None),
        (false, Insert::Laid, Some(softest)),
        (false, Insert::Hung, None),
        (false, Insert::Hung, Some(softest)),
        (true, Insert::Laid, None),
        (true, Insert::Hung, None),
    ] {
        for radius in [0.25, 1.0] {
            let mut app = if place { placing(cable) } else { cabling(cable) };
            app.inserts.blend = blend.unwrap_or(app.inserts.blend);
            update(&mut app, Message::Sketch(SketchMessage::StrokeShape(Some(Shape::Freehand))));
            update(&mut app, Message::Sketch(SketchMessage::StrokeEdit(true)));
            update(&mut app, Message::Brush(BrushMessage::Radius(radius)));
            let from = at(&app, 0);
            pressed(&mut app, from);
            for step in 1..=300 {
                let to = at(&app, step);
                moved(&mut app, to);
            }
            released(&mut app);
            let whole = timed(&mut app, &|app| key(app, Named::Enter));
            update(&mut app, Message::Undo);
            // The line again, for its shares: Apply puts it away.
            pressed(&mut app, from);
            for step in 1..=300 {
                let to = at(&app, step);
                moved(&mut app, to);
            }
            released(&mut app);
            let where_ = if place { "Place" } else { "Sculpt" };
            let what = format!("{where_}, {cable:?} {radius} mm, join {}", app.inserts.blend);
            shares(&mut app, whole, what);
        }
    }
    for radius in [0.25, 1.0] {
        let mut app = cabling(Insert::Laid);
        update(&mut app, Message::Brush(BrushMessage::Radius(radius)));
        let whole = timed(&mut app, &|app| {
            let from = at(app, 0);
            pressed(app, from);
            for step in 1..=300 {
                let to = at(app, step);
                moved(app, to);
                update(app, Message::Frame);
            }
            released(app);
        });
        eprintln!("a drag, laid {radius} mm, over 300 frames: {whole}");
    }
    for radius in [0.25, 3.0] {
        let mut app = sketching(Insert::Laid, Shape::Line);
        update(&mut app, Message::Brush(BrushMessage::Radius(radius)));
        let (from, wide) = (on_ball(&app, 0.0, 0.0), app.viewport_size.x);
        let draw = |app: &mut Hani| {
            pressed(app, from);
            moved(app, from + v(wide * 4.0, 0.0));
            released(app);
        };
        draw(&mut app);
        let whole = timed(&mut app, &|app| key(app, Named::Enter));
        update(&mut app, Message::Undo);
        draw(&mut app);
        shares(&mut app, whole, format!("ending four windows outside, laid {radius} mm"));
    }
}
