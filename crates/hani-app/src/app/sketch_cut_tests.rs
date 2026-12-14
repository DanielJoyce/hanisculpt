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
//! drag that does not turn back.

use super::test_support::*;
use super::*;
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

/// The cut taken up in a new document, its view as it opens.
fn cut_armed() -> Hani {
    let mut app = app();
    update(&mut app, Message::ToolChanged(Tool::Cut));
    assert_eq!(app.tool, Tool::Cut, "the cut did not arm");
    app
}

/// What the layer shades at `pixel` while the cut is being drawn: `true`
/// where material would go, `false` where it would stay, nothing when no
/// shape is drawn yet. Read from the gesture as the preview reads it.
impl Hani {
    fn shaded_at(&self, pixel: Vec2) -> Option<bool> {
        let gesture = crate::cut::read_stroke(&self.cut_path, CLICK_SLOP_PX)?;
        Some(match gesture.shape {
            crate::cut::CutShape::Line => {
                let (from, to) = (gesture.hull[0], gesture.hull[1]);
                // The left of the drawn direction on a y-down screen.
                (to - from).perp_dot(pixel - from) < 0.0
            }
            _ => hani_core::outline::contains(&gesture.hull, pixel),
        })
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
/// ball, and one bowed up across the whole view. Everything above the drag
/// on the screen is the side a left-to-right drag takes
/// (`a_left_to_right_drag_removes_a_consistent_side`), and all of it must
/// go, at every depth; everything below the drag must stay. The band
/// between the chord and the bow is not judged.
#[test]
fn a_bowed_drag_takes_the_whole_of_its_side() {
    for (from, to, bow) in [(0.35_f32, 0.6_f32, 45.0_f32), (0.05, 0.95, -45.0)] {
        let case = format!("{from} to {to}, bow {bow}");
        let mut app = cut_armed();
        let points = inside_the_ball(&app);
        let path = bowed_drag(from, to, 0.5, bow);
        press(&mut app, path[0]);
        for at in &path[1..] {
            app.on_pointer(PointerEvent::Moved { position: *at, size: SIZE });
        }
        release(&mut app);
        assert!(app.unsaved, "{case}: nothing was cut: {}", app.status);

        let chord_y = SIZE.y / 2.0;
        let (high, low) = (chord_y.min(chord_y + bow), chord_y.max(chord_y + bow));
        let margin = 8.0;
        let volume = app.doc.active_volume();
        let (mut left, mut taken, mut judged_kept, mut lost) = (0, 0, 0, 0);
        for (at, pixel) in &points {
            let gone = volume.sample_world(*at) > 0.0;
            if pixel.y < high - margin {
                taken += 1;
                if !gone {
                    left += 1;
                }
            } else if pixel.y > low + margin {
                judged_kept += 1;
                if gone {
                    lost += 1;
                }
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

/// **The side that flips.** A drag across the view fed a point at a time,
/// bowed down and then up: a pixel far above the drag is shaded at every
/// step, and one far below it never is, whatever the bow has reached. A
/// drag that does not turn back never changes the side it takes.
#[test]
fn the_side_shaded_does_not_change_during_a_drag() {
    for bow in [60.0_f32, -60.0] {
        let mut app = cut_armed();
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
            assert!(over, "bow {bow}, step {step}: the pixel above the drag is not shaded");
            assert!(!under, "bow {bow}, step {step}: the pixel below the drag is shaded");
        }
        assert!(seen > 100, "bow {bow}: the drag was shaded at only {seen} steps");
        release(&mut app);
    }
}
