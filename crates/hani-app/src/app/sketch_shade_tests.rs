// SPDX-License-Identifier: AGPL-3.0-only

//! The layer of a closed sketch shades what its cut takes of what is seen
//! (issue 399, `app/sketch_shade.rs`), driven by the application's pointer
//! events in a new document:
//!
//! * the loops the ticket was found with, in perspective, with Flip and
//!   Through each off and on: a circle of 60 px, a figure of eight, a loop
//!   half off the body and the review's U;
//! * a body seen at a grazing angle, its far end behind its near one;
//! * a spur in front of a wall, partly hiding it;
//! * a view turned while the line is drawn, which is looked at afresh.
//!
//! Each is judged as the closed-loop property judges
//! (`the_shading_is_the_cut_for_any_closed_loop`): at points just under the
//! surface seen, further than 8 px from every edge of the region, which is
//! the tolerance; none shaded may stay and none not shaded may go.

use super::sketch_cut_tests::{
    Drawn, armed_as, c_drawn, closed_loop_cut_as_shaded, closed_loop_cut_as_shaded_in, cut_armed,
    the_review_s_u,
};
use super::test_support::*;
use super::*;
use crate::sketch::Shape;
use iced::Vector;

/// A circle of `radius` px round `centre`, closed.
fn circle(centre: Vec2, radius: f32) -> Vec<Vector> {
    let mut ring = c_drawn(centre, radius, 0.0, 0.05);
    ring.push(ring[0]);
    ring
}

/// A figure of eight round `centre`, `width` by `height` px, its two lobes
/// side by side, crossing itself at the centre.
fn figure_of_eight(centre: Vec2, width: f32, height: f32) -> Vec<Vector> {
    let steps = 240;
    (0..=steps)
        .map(|step| {
            let turn = std::f32::consts::TAU * step as f32 / steps as f32;
            let at =
                centre + Vec2::new(width / 2.0 * turn.sin(), height / 2.0 * (2.0 * turn).sin());
            Vector::new(at.x, at.y)
        })
        .collect()
}

/// The middle of the view.
fn middle() -> Vec2 {
    Vec2::new(SIZE.x / 2.0, SIZE.y / 2.0)
}

/// The last pixel of the middle row, going right, through which the body
/// is seen in `app`'s view.
fn right_edge_of_the_body(app: &Hani) -> Vec2 {
    let size = Vec2::new(SIZE.x, SIZE.y);
    let bodies = app.drawn_bodies();
    let volumes: Vec<&hani_core::Volume> =
        bodies.iter().filter_map(|body| app.doc.volume(*body)).collect();
    let seen = |x: f32| {
        let (origin, ray) = app.camera.ray_through_pixel(Vec2::new(x, middle().y), size);
        super::cutting::first_surface_of(&volumes, origin, ray, app.camera.reach()).is_some()
    };
    let x = (middle().x as i32..SIZE.x as i32).map(|x| x as f32).take_while(|x| seen(*x)).last();
    Vec2::new(x.expect("the body is not seen in the middle of the view"), middle().y)
}

/// The loops issue 399 was found with: a circle of 60 px round the middle
/// of a new document's view, a figure of eight, a loop half off the body
/// and the review's U (`the_review_s_u`).
pub(super) fn the_ticket_s_loops() -> Vec<(&'static str, Vec<Vector>)> {
    let edge = right_edge_of_the_body(&app());
    vec![
        ("a circle of 60 px", circle(middle(), 60.0)),
        ("a figure of eight", figure_of_eight(middle(), 320.0, 180.0)),
        ("a loop half off the body", circle(edge, 90.0)),
        ("the review's U", the_review_s_u()),
    ]
}

/// **The ticket's loops are cut as they are shaded**, in perspective, with
/// Flip and Through each off and on. The loop half off the body keeps the
/// anchor its rule gives it, and the layer shades what that prism takes.
#[test]
fn the_ticket_s_loops_are_cut_as_shaded_in_perspective() {
    for (case, path) in the_ticket_s_loops() {
        for how in Drawn::in_perspective() {
            closed_loop_cut_as_shaded(case, &path, how).unwrap();
        }
    }
}

/// The body of `app` made a rod of 8 mm radius and 90 mm long through the
/// point the view turns round, lying 12 degrees off the line of sight: its
/// side is seen at a grazing angle, and its far end is behind its near one.
fn a_rod_nearly_end_on(app: &mut Hani) {
    let toward_camera = (app.camera.eye() - app.camera.target).normalize();
    let (across, _) = toward_camera.any_orthonormal_pair();
    let along = (toward_camera + across * 12.0_f32.to_radians().tan()).normalize();
    let target = app.camera.target;
    {
        let volume = app.doc.active_volume_mut();
        *volume = hani_core::Volume::new(volume.voxel_size());
        volume.seed_sphere(target - along * 45.0, 8.0);
        for step in 0..=45 {
            super::cut_tests::union_sphere(
                volume,
                target + along * (step as f32 * 2.0 - 45.0),
                8.0,
            );
        }
        volume.mark_everything_dirty();
    }
    app.rebuild_everything();
}

/// **A body seen at a grazing angle is cut as it is shaded**: a rod lying
/// nearly along the line of sight, in perspective, with Flip and Through
/// each off and on, under a loop round its middle, one over its side, and
/// a figure of eight across it.
#[test]
fn a_body_seen_at_a_grazing_angle_is_cut_as_shaded() {
    let loops = [
        ("round the rod's middle", circle(middle(), 80.0)),
        ("over the rod's side", circle(middle() + Vec2::new(50.0, 20.0), 45.0)),
        ("a figure of eight", figure_of_eight(middle(), 300.0, 140.0)),
    ];
    for (case, path) in &loops {
        for how in Drawn::in_perspective() {
            let mut app = cut_armed(Shape::Freehand);
            armed_as(&mut app, how);
            a_rod_nearly_end_on(&mut app);
            closed_loop_cut_as_shaded_in(app, case, path, how).unwrap();
        }
    }
}

/// The body of `app` made the cut's spur in front of a wall, seen straight
/// on: a ball of 30 mm 34 mm behind the point the view turns round, and one
/// of 7 mm 6 mm in front of it, both `aside` mm to the right of it.
fn a_spur_before_a_wall(app: &mut Hani, aside: f32) {
    app.camera.yaw = 0.0;
    app.camera.pitch = 0.0;
    app.publish_camera();
    let axes = app.view_axes().expect("the view has no direction");
    let (toward_camera, right) = (-axes.forward, axes.right * aside);
    {
        let volume = app.doc.active_volume_mut();
        *volume = hani_core::Volume::new(volume.voxel_size());
        volume.seed_sphere(right - toward_camera * 34.0, 30.0);
        super::cut_tests::union_sphere(volume, right + toward_camera * 6.0, 7.0);
        volume.mark_everything_dirty();
    }
    app.rebuild_everything();
}

/// What is seen through each pixel of the middle row of `app`'s view: how
/// far from the point the view turns round towards the camera its first
/// surface lies, or nothing.
fn the_middle_row_seen(app: &Hani) -> Vec<Option<f32>> {
    let size = Vec2::new(SIZE.x, SIZE.y);
    let bodies = app.drawn_bodies();
    let volumes: Vec<&hani_core::Volume> =
        bodies.iter().filter_map(|body| app.doc.volume(*body)).collect();
    let toward_camera = (app.camera.eye() - app.camera.target).normalize();
    (0..SIZE.x as i32)
        .map(|x| {
            let (origin, ray) = app.camera.ray_through_pixel(Vec2::new(x as f32, middle().y), size);
            super::cutting::first_surface_of(&volumes, origin, ray, app.camera.reach())
                .map(|along| (origin + ray * along - app.camera.target).dot(toward_camera))
        })
        .collect()
}

/// **A body partly behind itself is cut as it is shaded**: the spur in
/// front of a wall, in perspective, with Flip and Through each off and on,
/// under a loop round the spur alone, one round the spur and the wall about
/// it, and one half over the spur. With Through off the cut stops short of
/// the wall behind the spur, and what is seen of the wall round it is not
/// shaded where it is not taken.
#[test]
fn a_body_partly_behind_itself_is_cut_as_shaded() {
    let loops = [
        ("round the spur", circle(middle(), 36.0)),
        ("round the spur and the wall", circle(middle(), 120.0)),
        ("half over the spur", circle(middle() + Vec2::new(40.0, 0.0), 40.0)),
    ];
    for (case, path) in &loops {
        for how in Drawn::in_perspective() {
            let mut app = cut_armed(Shape::Freehand);
            armed_as(&mut app, how);
            a_spur_before_a_wall(&mut app, 0.0);
            closed_loop_cut_as_shaded_in(app, case, path, how).unwrap();
        }
    }
}

/// **With Through off, what is seen behind the cut's depth is not
/// shaded**: the spur in front of a wall 36 mm to the right of the middle
/// of the view, in perspective, under a loop of 24 px round the spur's edge
/// nearest the middle. Every ray along the view under the loop meets the
/// spur, so the cut stops behind it; but from the eye the wall is seen just
/// past that edge, and some of what is seen there is inside the prism and
/// behind where the cut stops. Shaded as if Through were on, about 1000 px
/// of it were shaded and not cut.
#[test]
fn with_through_off_what_is_seen_behind_the_cut_s_depth_is_not_shaded() {
    for how in Drawn::in_perspective() {
        let mut app = cut_armed(Shape::Freehand);
        a_spur_before_a_wall(&mut app, 36.0);
        armed_as(&mut app, how);
        let edge = the_middle_row_seen(&app)
            .iter()
            .position(|seen| seen.is_some_and(|toward| toward > -1.5))
            .expect("the spur is not seen on the middle row");
        let path = circle(Vec2::new(edge as f32, middle().y), 24.0);
        closed_loop_cut_as_shaded_in(app, "round the spur's edge", &path, how).unwrap();
    }
}

/// **Nothing is shaded where nothing is seen**: the loop half off the
/// body, each of the eight ways. A pixel of the view whose ray, and the
/// rays 8 px each side of it, meet no body is not shaded, with Flip on as
/// with it off: nothing is there to go.
#[test]
fn nothing_is_shaded_where_nothing_is_seen() {
    let path = circle(right_edge_of_the_body(&app()), 90.0);
    for how in Drawn::every() {
        let mut app = cut_armed(Shape::Freehand);
        armed_as(&mut app, how);
        let size = Vec2::new(SIZE.x, SIZE.y);
        let bodies = app.drawn_bodies();
        let empty: Vec<Vec2> = {
            let volumes: Vec<&hani_core::Volume> =
                bodies.iter().filter_map(|body| app.doc.volume(*body)).collect();
            let missed = |at: Vec2| {
                let (origin, ray) = app.camera.ray_through_pixel(at, size);
                super::cutting::first_surface_of(&volumes, origin, ray, app.camera.reach())
                    .is_none()
            };
            let around = [Vec2::ZERO, Vec2::X * 8.0, -Vec2::X * 8.0, Vec2::Y * 8.0, -Vec2::Y * 8.0];
            (0..SIZE.y as i32 / 10)
                .flat_map(|row| (0..SIZE.x as i32 / 10).map(move |column| (row, column)))
                .map(|(row, column)| Vec2::new(column as f32 * 10.0 + 5.0, row as f32 * 10.0 + 5.0))
                .filter(|at| around.iter().all(|by| missed(*at + *by)))
                .collect()
        };
        assert!(empty.len() > 500, "{how:?}: only {} pixels see nothing", empty.len());
        press(&mut app, path[0]);
        for at in &path[1..] {
            app.on_pointer(PointerEvent::Moved { position: *at, size: SIZE });
        }
        let shown = app.sketch_drawing().expect("nothing was drawn");
        assert!(shown.closed && !shown.region.is_empty(), "{how:?}: the loop shaded nothing");
        let shaded = empty.iter().filter(|at| shown.shades(**at)).count();
        assert_eq!(shaded, 0, "{how:?}: {shaded} of {} pixels that see nothing shaded", empty.len());
    }
}

/// **A view turned while the line is drawn is looked at afresh**: the
/// region shaded after the view turns under a held loop is the region shaded
/// when the same loop is drawn in the turned view, and not the one before.
#[test]
fn a_view_turned_while_drawing_is_looked_at_afresh() {
    let path = circle(middle(), 90.0);
    let how = Drawn { flip: false, through: true, orthographic: false };
    let turned = |app: &mut Hani| {
        app.camera.yaw += 0.6;
        app.publish_camera();
    };
    let held = |app: &mut Hani| {
        press(app, path[0]);
        for at in &path[1..] {
            app.on_pointer(PointerEvent::Moved { position: *at, size: SIZE });
        }
        app.sketch_drawing().expect("nothing was drawn").region
    };
    let mut first = cut_armed(Shape::Freehand);
    armed_as(&mut first, how);
    let before = held(&mut first);
    turned(&mut first);
    let after = first.sketch_drawing().expect("nothing was drawn").region;
    let mut second = cut_armed(Shape::Freehand);
    armed_as(&mut second, how);
    turned(&mut second);
    let drawn_turned = held(&mut second);
    assert_ne!(before, drawn_turned, "turning the view changed nothing the layer shades");
    assert_eq!(after, drawn_turned, "the layer shaded the view as it was before it turned");
}

/// What a move of the pointer costs while a closed Freehand loop is held,
/// in perspective, with Through on and off: a small loop on the ball, 40 px
/// in radius, and one round the whole of it, 300 px, each of 2001 points.
/// The first move that shades, which looks at the view, and the best and
/// worst of the moves after it, each timed alone with what the layer then
/// draws. A measurement and no test: run it by hand,
/// `--release -- --ignored what_a_closed_shading_costs`.
#[test]
#[ignore = "a measurement, run by hand"]
fn what_a_closed_shading_costs() {
    for (name, radius) in [("a small loop", 40.0), ("a loop round the model", 300.0)] {
        let path: Vec<Vector> = (0..=2000)
            .map(|step| {
                let turn = step as f32 / 2000.0 * std::f32::consts::TAU;
                let at = middle() + Vec2::from_angle(turn) * radius;
                Vector::new(at.x, at.y)
            })
            .collect();
        for through in [true, false] {
            let mut app = cut_armed(Shape::Freehand);
            armed_as(&mut app, Drawn { flip: false, through, orthographic: false });
            press(&mut app, path[0]);
            let (mut first, mut best, mut worst, mut later) = (None, f32::INFINITY, 0.0_f32, 0);
            for at in &path[1..] {
                let started = web_time::Instant::now();
                app.on_pointer(PointerEvent::Moved { position: *at, size: SIZE });
                let drawing = app.sketch_drawing().expect("nothing was drawn");
                let took = started.elapsed().as_secs_f32() * 1000.0;
                if !drawing.closed || drawing.region.is_empty() {
                    continue;
                }
                if first.is_none() {
                    first = Some(took);
                    continue;
                }
                (best, worst, later) = (best.min(took), worst.max(took), later + 1);
            }
            let first = first.expect("the loop never shaded");
            eprintln!(
                "{name}, through {}: first move {first:.2} ms, then {best:.2} to {worst:.2} ms \
                 over {later} moves",
                if through { "on" } else { "off" }
            );
        }
    }
}

#[test]
fn zz_probe_lost() {
    let how = Drawn { flip: false, through: false, orthographic: false };
    let mut app = cut_armed(Shape::Freehand);
    a_spur_before_a_wall(&mut app, 36.0);
    armed_as(&mut app, how);
    let edge = the_middle_row_seen(&app)
        .iter()
        .position(|seen| seen.is_some_and(|toward| toward > -1.5))
        .unwrap();
    let path = circle(Vec2::new(edge as f32, middle().y), 24.0);
    let points = super::sketch_cut_tests::judged_for_a_closed_loop(&app, how);
    press(&mut app, path[0]);
    for at in &path[1..] {
        app.on_pointer(PointerEvent::Moved { position: *at, size: SIZE });
    }
    let shown = app.sketch_drawing().unwrap();
    let (sweep, depth) = app.closed_cutter(&shown.line, false, false).unwrap();
    eprintln!("PROBE edge {edge} depth {depth:?} voxel {}", app.doc.voxel_size());
    let toward = (app.camera.eye() - app.camera.target).normalize();
    let before: Vec<f32> =
        points.iter().map(|(at, _)| app.doc.active_volume().sample_world(*at)).collect();
    release(&mut app);
    let volume = app.doc.active_volume();
    let size = Vec2::new(SIZE.x, SIZE.y);
    for ((at, pixel), was) in points.iter().zip(before) {
        if !super::sketch_cut_tests::judged(&shown, *pixel) || shown.shades(*pixel) {
            continue;
        }
        if volume.sample_world(*at) > 0.0 {
            let (origin, ray) = app.camera.ray_through_pixel(*pixel, size);
            let surface = origin + ray * ((*at - origin).length() - 1.5 * app.doc.voxel_size());
            eprintln!(
                "PROBE lost at {pixel} toward {:.2} was {was:.3} now {:.3} value at {:.3} at surface {:.3} region edge {:.1} line {:.1}",
                (*at - app.camera.target).dot(toward),
                volume.sample_world(*at),
                sweep.value(*at),
                sweep.value(surface),
                super::sketch_cut_tests::distance_to_edges(&shown.region, *pixel),
                super::sketch_cut_tests::distance_to_edges(
                    std::slice::from_ref(&shown.line),
                    *pixel
                ),
            );
        }
    }
}
