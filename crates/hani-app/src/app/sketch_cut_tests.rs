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
//! drawn, carried on past its ends: it takes everything on the left of the
//! line as drawn, at every depth, and keeps the same side throughout.

use super::test_support::*;
use super::*;
use crate::message::SketchMessage;
use crate::sketch::Shape;
use iced::Vector;

/// A drag left to right from `from` to `to` (fractions of the view's
/// width) along the row `row` (a fraction of its height), whose middle
/// bows `bow` pixels down the screen (up for a negative `bow`), as a
/// parabola: it turns gently the whole way, so nothing in it is a corner.
fn bowed_drag(from: f32, to: f32, row: f32, bow: f32) -> Vec<Vector> {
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
fn inside_the_ball(app: &Hani) -> Vec<(Vec3, Vec2)> {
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

/// **The leftovers.** Drags across the ball that bow past the old
/// straightness tolerance (10 px, or 6% of the chord) and turn nowhere
/// sharply: one bowed down across the middle of the ball, its ends on the
/// ball, and one bowed up across the whole view.
///
/// Two judgements, each of points more than 8 px on the screen from where
/// it changes, at every depth:
///
/// * what the layer shaded at the release goes, and what it did not stays.
///   This is the rule for any shape: a Freehand line is carried on along
///   the way it was going at its ends, so the short bow, whose ends leave at
///   a slope of 4 * 45 / 200 = 0.9 (42 degrees), shades a wedge above it and
///   not the ball beside the wedge, and that is what was drawn;
/// * where the side is the whole half of the view, for a Line (a chord) and
///   for a bow whose ends are past the ball's sides, everything above the
///   drag goes and everything below stays: the side a left-to-right drag
///   takes (`a_left_to_right_drag_removes_a_consistent_side`). The band
///   between the chord and the bow is not judged.
#[test]
fn a_bowed_drag_takes_the_whole_of_its_side() {
    let cases = [(0.35_f32, 0.6_f32, 45.0_f32), (0.05, 0.95, -45.0)];
    for (shape, (from, to, bow)) in
        SHAPES.into_iter().flat_map(|shape| cases.map(|case| (shape, case)))
    {
        let case = format!("{} {from} to {to}, bow {bow}", shape.name());
        let mut app = cut_armed(shape);
        let points = inside_the_ball(&app);
        let path = bowed_drag(from, to, 0.5, bow);
        press(&mut app, path[0]);
        for at in &path[1..] {
            app.on_pointer(PointerEvent::Moved { position: *at, size: SIZE });
        }
        let shown = app.sketch_drawing().expect("nothing was drawn during the drag");
        release(&mut app);
        assert!(app.unsaved, "{case}: nothing was cut: {}", app.status);

        let margin = 8.0;
        let volume = app.doc.active_volume();
        let around = |pixel: Vec2| {
            [Vec2::ZERO, Vec2::X, -Vec2::X, Vec2::Y, -Vec2::Y, Vec2::ONE, -Vec2::ONE]
                .map(|way| shown.shades(pixel + way * margin))
        };
        let (mut left, mut shaded, mut lost, mut plain) = (0, 0, 0, 0);
        for (at, pixel) in &points {
            let gone = volume.sample_world(*at) > 0.0;
            let seen = around(*pixel);
            if seen.iter().all(|shade| *shade) {
                shaded += 1;
                left += usize::from(!gone);
            } else if seen.iter().all(|shade| !*shade) {
                plain += 1;
                lost += usize::from(gone);
            }
        }
        assert!(shaded > 100 && plain > 100, "{case}: the probes missed the ball");
        assert_eq!(
            left, 0,
            "{case}: {left} of {shaded} points shaded were left behind ({})",
            app.status
        );
        assert_eq!(lost, 0, "{case}: {lost} of {plain} points not shaded went");

        let whole_half = shape == Shape::Line || to - from > 0.8;
        if !whole_half {
            continue;
        }
        let chord_y = SIZE.y / 2.0;
        let (high, low) = (chord_y.min(chord_y + bow), chord_y.max(chord_y + bow));
        let (mut left, mut taken, mut judged_kept, mut lost) = (0, 0, 0, 0);
        for (at, pixel) in &points {
            let gone = volume.sample_world(*at) > 0.0;
            if pixel.y < high - margin {
                taken += 1;
                left += usize::from(!gone);
            } else if pixel.y > low + margin {
                judged_kept += 1;
                lost += usize::from(gone);
            }
        }
        assert!(taken > 100 && judged_kept > 100, "{case}: the probes missed the ball");
        assert_eq!(
            left, 0,
            "{case}: {left} of {taken} points above the drag were left behind ({})",
            app.status
        );
        assert_eq!(lost, 0, "{case}: {lost} of {judged_kept} points below the drag went");
    }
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

/// **A short line divides the whole view.** An open Polyline 30 px long,
/// straight, across the middle of the ball, ended by a double click on its
/// last point: it is carried on far past its ends, so everything above it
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
/// drag that does not turn back never changes the side it takes.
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
