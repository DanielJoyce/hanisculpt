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
//! And from the review of pull request 606: nothing shaded while the view
//! moves; what a fresh look shades after an undo, a body taken out of the
//! view and a new sketch; the mask spared by the cut, and the mask's own
//! sketch shading the same surface whatever it does; and the look done a
//! piece a frame.
//!
//! Each of the first is judged as the closed-loop property judges
//! (`the_shading_is_the_cut_for_any_closed_loop`): at points just under the
//! surface seen, further than 8 px from every edge of the region, which is
//! the tolerance; none shaded may stay and none not shaded may go.

use super::redraw::Why;
use super::sketch_cut_tests::{
    Drawn, armed_as, c_drawn, closed_loop_cut_as_shaded, closed_loop_cut_as_shaded_in, cut_armed,
    shaded_and_cut_of, the_review_s_u, under_the_surface_seen,
};
use super::test_support::*;
use super::*;
use crate::message::SketchMessage;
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
    let bodies = app.drawn_ray_bodies();
    let seen = |x: f32| {
        let (origin, ray) = app.camera.ray_through_pixel(Vec2::new(x, middle().y), size);
        super::cutting::first_surface_of(&bodies, origin, ray, app.camera.reach()).is_some()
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

/// A rod of 8 mm radius and 90 mm long through the point the view turns
/// round, lying 12 degrees off the line of sight: its side is seen at a
/// grazing angle, and its far end is behind its near one.
fn a_rod_nearly_end_on(app: &Hani) -> hani_core::Volume {
    let toward_camera = (app.camera.eye() - app.camera.target).normalize();
    let (across, _) = toward_camera.any_orthonormal_pair();
    let along = (toward_camera + across * 12.0_f32.to_radians().tan()).normalize();
    let target = app.camera.target;
    let mut volume = hani_core::Volume::new(app.doc.voxel_size());
    volume.seed_sphere(target - along * 45.0, 8.0);
    for step in 0..=45 {
        let middle = target + along * (step as f32 * 2.0 - 45.0);
        super::cut_tests::union_sphere(&mut volume, middle, 8.0);
    }
    volume
}

/// The body of `app` made `body`, which is made once for all the lines drawn
/// over it.
fn given_the_body(app: &mut Hani, body: &hani_core::Volume) {
    *app.doc.active_volume_mut() = body.shape_only();
    app.rebuild_everything();
}

/// `app` looking straight along -Z.
fn straight_on(app: &mut Hani) {
    app.camera.yaw = 0.0;
    app.camera.pitch = 0.0;
    app.publish_camera();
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
    let mut rod = None;
    for (case, path) in &loops {
        for how in Drawn::in_perspective() {
            let mut app = cut_armed(Shape::Freehand);
            armed_as(&mut app, how);
            let rod = rod.get_or_insert_with(|| a_rod_nearly_end_on(&app));
            given_the_body(&mut app, rod);
            closed_loop_cut_as_shaded_in(app, case, path, how).unwrap();
        }
    }
}

/// The cut's spur in front of a wall, for `app` looking [`straight_on`]: a
/// ball of 30 mm 34 mm behind the point the view turns round, and one of 7 mm
/// 6 mm in front of it, both `aside` mm to the right of it.
fn a_spur_before_a_wall(app: &Hani, aside: f32) -> hani_core::Volume {
    let axes = app.view_axes().expect("the view has no direction");
    let (toward_camera, right) = (-axes.forward, axes.right * aside);
    let mut volume = hani_core::Volume::new(app.doc.voxel_size());
    volume.seed_sphere(right - toward_camera * 34.0, 30.0);
    super::cut_tests::union_sphere(&mut volume, right + toward_camera * 6.0, 7.0);
    volume
}

/// What is seen through each pixel of the middle row of `app`'s view: how
/// far from the point the view turns round towards the camera its first
/// surface lies, or nothing.
fn the_middle_row_seen(app: &Hani) -> Vec<Option<f32>> {
    let size = Vec2::new(SIZE.x, SIZE.y);
    let bodies = app.drawn_ray_bodies();
    let toward_camera = (app.camera.eye() - app.camera.target).normalize();
    (0..SIZE.x as i32)
        .map(|x| {
            let (origin, ray) = app.camera.ray_through_pixel(Vec2::new(x as f32, middle().y), size);
            super::cutting::first_surface_of(&bodies, origin, ray, app.camera.reach())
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
    let mut spur = None;
    for (case, path) in &loops {
        for how in Drawn::in_perspective() {
            let mut app = cut_armed(Shape::Freehand);
            armed_as(&mut app, how);
            straight_on(&mut app);
            let spur = spur.get_or_insert_with(|| a_spur_before_a_wall(&app, 0.0));
            given_the_body(&mut app, spur);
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
    let mut spur = None;
    for how in Drawn::in_perspective() {
        let mut app = cut_armed(Shape::Freehand);
        straight_on(&mut app);
        let spur = spur.get_or_insert_with(|| a_spur_before_a_wall(&app, 36.0));
        given_the_body(&mut app, spur);
        armed_as(&mut app, how);
        let edge = the_middle_row_seen(&app)
            .iter()
            .position(|seen| seen.is_some_and(|toward| toward > -1.5))
            .expect("the spur is not seen on the middle row");
        let path = circle(Vec2::new(edge as f32, middle().y), 24.0);
        closed_loop_cut_as_shaded_in(app, "round the spur's edge", &path, how).unwrap();
    }
}

/// A rod of 3 mm radius and `length` mm, seen end on from the point the view
/// turns round, by `app` looking [`straight_on`], and a wall 10 mm behind its
/// far end.
fn a_rod_end_on_before_a_wall(app: &Hani, length: f32) -> hani_core::Volume {
    use hani_core::solid::{Form, Placed};
    let axes = app.view_axes().expect("the view has no direction");
    let away = axes.forward;
    let placed = |form, middle: f32, half| {
        Placed::on(form, app.camera.target + away * middle, away, axes.up, half, 0.0)
            .expect("a shape")
    };
    let rod = Placed { deep: length / 2.0 / 3.0, ..placed(Form::Cylinder, length / 2.0, 3.0) };
    let wall = placed(Form::Box, length + 10.0 + 8.0, 8.0);
    hani_core::solid::body(app.doc.voxel_size(), &[&rod, &wall])
}

/// **A rod seen end on is shaded, and cut no deeper than it is, however long
/// it is** (issues 608 and 614): 400 mm of it, 1600 voxels, under a loop
/// within its end with Through off. A ray was 512 steps of at most 3 voxels, so
/// one down the rod came out nowhere: the middle of the end was then not
/// shaded, and the cut, with no depth to stop at, went on through the wall
/// 10 mm behind.
#[test]
fn a_deep_rod_seen_end_on_is_shaded_and_cut_as_deep_as_it_is() {
    let mut app = cut_armed(Shape::Freehand);
    straight_on(&mut app);
    let rod = a_rod_end_on_before_a_wall(&app, 400.0);
    given_the_body(&mut app, &rod);
    armed_as(&mut app, Drawn { flip: false, through: false, orthographic: false });
    let behind = app.camera.target + app.camera.forward() * 418.0;
    assert!(rod.sample_world(behind) < 0.0, "the wall is not behind the rod");
    drawn_along(&mut app, &circle(middle(), 18.0));
    let shown = app.sketch_drawing().expect("nothing was drawn");
    for by in [Vec2::ZERO, Vec2::X * 8.0, Vec2::Y * -8.0] {
        assert!(shown.shades(middle() + by), "the rod's end is not shaded {by} from its middle");
    }
    release(&mut app);
    let volume = app.doc.active_volume();
    let half_way = app.camera.target + app.camera.forward() * 200.0;
    assert!(volume.sample_world(half_way) > 0.0, "the rod was not cut: {}", app.status);
    assert!(volume.sample_world(behind) < 0.0, "the wall behind was cut: {}", app.status);
    assert!(app.status.contains("mm deep"), "{}", app.status);
}

/// **A closed loop's twin through a mirror is shaded, as it is cut**: a loop
/// to one side of the ball under Mirror X, in a view turned off the mirror
/// plane, with Flip and Through each off and on.
#[test]
fn the_twin_of_a_closed_loop_is_cut_as_shaded() {
    let path = circle(middle() + Vec2::new(110.0, -20.0), 50.0);
    for how in Drawn::in_perspective() {
        let mut app = cut_armed(Shape::Freehand);
        app.camera.yaw += 0.4;
        app.camera.pitch += 0.2;
        app.publish_camera();
        armed_as(&mut app, how);
        update(&mut app, Message::SymmetryAxisToggled(MirrorAxis::X));
        closed_loop_cut_as_shaded_in(app, "a loop and its twin", &path, how).unwrap();
    }
}

/// And in an orthographic view from above: the twin across Z, and the copies
/// of a turn.
#[test]
fn the_twin_across_z_and_the_copies_of_a_turn_are_cut_as_shaded() {
    let how = Drawn { flip: false, through: true, orthographic: true };
    let path = circle(middle() + Vec2::new(90.0, 60.0), 30.0);
    let across_z = Message::SymmetryAxisToggled(MirrorAxis::Z);
    for symmetry in [across_z, Message::Radial(RadialMessage::Copies(5.0))] {
        let case = format!("{symmetry:?}");
        let mut app = cut_armed(Shape::Freehand);
        app.camera.pitch += 0.9;
        app.publish_camera();
        armed_as(&mut app, how);
        update(&mut app, symmetry);
        let points = under_the_surface_seen(&app);
        let (_, agreement, app) = shaded_and_cut_of(app, &path, &points);
        let said = format!("{case}: {agreement:?} ({})", app.status);
        assert!(agreement.left == 0 && agreement.lost == 0, "{said}");
        assert!(agreement.shaded > agreement.of_surely, "only the loop was shaded: {said}");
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
        let empty: Vec<Vec2> = {
            let bodies = app.drawn_ray_bodies();
            let missed = |at: Vec2| {
                let (origin, ray) = app.camera.ray_through_pixel(at, size);
                super::cutting::first_surface_of(&bodies, origin, ray, app.camera.reach()).is_none()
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
        assert_eq!(
            shaded,
            0,
            "{how:?}: {shaded} of {} pixels that see nothing shaded",
            empty.len()
        );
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
    // A ball turned about its middle looks the same.
    let rod = a_rod_nearly_end_on(&first);
    given_the_body(&mut first, &rod);
    let before = held(&mut first);
    turned(&mut first);
    let after = first.sketch_drawing().expect("nothing was drawn").region;
    let mut second = cut_armed(Shape::Freehand);
    armed_as(&mut second, how);
    given_the_body(&mut second, &rod);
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

/// What a closed line up in Edit costs a frame, at 1080p and at 4K, on the
/// ball of a new document and on one of 0.1 mm voxels: the frames that look
/// at the view, with the budget the application gives them, how many of
/// them there are before the shading lands, the frame that shades, and a
/// move of the line's knot once the view is looked at, each with what the
/// layer draws; the loop is a circle of 0.45 of the view's height. A
/// measurement and no test: run it by hand,
/// `--release -- --ignored what_a_closed_line_up_costs`.
#[test]
#[ignore = "a measurement, run by hand"]
fn what_a_closed_line_up_costs() {
    let middling = |mut took: Vec<f32>| {
        took.sort_by(f32::total_cmp);
        let over = took.iter().filter(|took| **took > 20.0).count();
        format!(
            "median {:.1}, worst {:.1} ms, {over} of {} over 20",
            took[took.len() / 2],
            took[took.len() - 1],
            took.len()
        )
    };
    for voxel in [0.25, 0.1] {
        for size in [Vector::new(1920.0, 1080.0), Vector::new(3840.0, 2160.0)] {
            for mirror in [false, true] {
                let mut app = cut_armed(Shape::Freehand);
                let mut ball = hani_core::Volume::new(voxel);
                ball.seed_sphere(app.camera.target, MODEL_RADIUS_MM);
                *app.doc.active_volume_mut() = ball;
                armed_as(&mut app, Drawn { flip: false, through: true, orthographic: false });
                update(&mut app, Message::Sketch(SketchMessage::Edit(true)));
                if mirror {
                    app.camera.yaw += 0.5;
                    update(&mut app, Message::SymmetryAxisToggled(MirrorAxis::X));
                }
                let moved = |app: &mut Hani, position| {
                    app.on_pointer(PointerEvent::Moved { position, size })
                };
                let button = PointerButton::Left;
                let path = circle(Vec2::new(size.x, size.y) / 2.0, 0.45 * size.y);
                app.on_pointer(PointerEvent::Pressed { button, position: path[0], size });
                path[1..].iter().for_each(|at| moved(&mut app, *at));
                app.on_pointer(PointerEvent::Released { button });
                assert!(app.sketch.sketcher.editing(), "not up in Edit: {}", app.status);
                app.sketch.look_budget = Some(rows::A_FRAMES_WORTH);
                let drawn = |app: &Hani| {
                    let started = web_time::Instant::now();
                    let drawing = app.sketch_drawing().expect("nothing was drawn");
                    (started.elapsed().as_secs_f32() * 1000.0, drawing)
                };
                let (mut looks, mut shades) = (Vec::new(), Vec::new());
                for _ in 0..5 {
                    app.sketch.seen.forget();
                    loop {
                        let (took, _) = drawn(&app);
                        if app.sketch.seen.owed() {
                            looks.push(took)
                        } else {
                            break shades.push(took);
                        }
                    }
                }
                let landed = looks.len() / 5 + 1;
                let knot = drawn(&app).1.knots[0];
                let position = Vector::new(knot.x, knot.y);
                app.on_pointer(PointerEvent::Pressed { button, position, size });
                let mut moves = Vec::new();
                for step in 0..60 {
                    let started = web_time::Instant::now();
                    let to = position.y - 40.0 * (step as f32 * 0.4).sin();
                    moved(&mut app, Vector::new(position.x, to));
                    drawn(&app);
                    moves.push(started.elapsed().as_secs_f32() * 1000.0);
                }
                eprintln!(
                    "{voxel} mm, {} by {}, mirror {mirror}: {landed} frames to land\n  \
                     looking: {}\n  shading: {}\n  a move: {}",
                    size.x,
                    size.y,
                    middling(looks),
                    middling(shades),
                    middling(moves)
                );
            }
        }
    }
}

// --- what changes under a line up (the review of pull request 606) --------

/// `path` drawn with the cut, Through on, and left up in Edit.
fn a_closed_line_up_in_edit(app: &mut Hani, path: &[Vector]) {
    // A second choice of the tool in hand puts it down.
    if app.tool != Tool::Cut {
        update(app, Message::ToolChanged(Tool::Cut));
    }
    update(app, Message::Sketch(SketchMessage::Shape(Shape::Freehand)));
    armed_as(app, Drawn { flip: false, through: true, orthographic: false });
    update(app, Message::Sketch(SketchMessage::Edit(true)));
    drawn_along(app, path);
    release(app);
    assert!(app.sketch.sketcher.editing(), "the line did not stay up in Edit: {}", app.status);
}

/// The left button pressed at the start of `path` and moved along it.
fn drawn_along(app: &mut Hani, path: &[Vector]) {
    press(app, path[0]);
    for at in &path[1..] {
        app.on_pointer(PointerEvent::Moved { position: *at, size: SIZE });
    }
}

/// What the layer shades now, and what it shades when it looks afresh.
fn shaded_and_fresh(app: &Hani) -> (Vec<Vec<Vec2>>, Vec<Vec<Vec2>>) {
    let shaded = app.sketch_drawing().expect("the line went down").region;
    app.sketch.seen.forget();
    let fresh = app.sketch_drawing().expect("the line went down").region;
    (shaded, fresh)
}

/// **While the view moves the layer shows the line alone, and once it
/// rests it shades what a fresh look shades**: a drag that turns the view,
/// and a flight from the navigation cube, under a closed line up in Edit.
/// What was seen is of the view before, and a shading of it would lie.
#[test]
fn while_the_view_moves_the_line_is_shown_alone_and_shaded_once_it_rests() {
    let mut app = app();
    a_closed_line_up_in_edit(&mut app, &circle(middle(), 150.0));
    let at = Vector::new(30.0, 30.0);
    app.on_pointer(PointerEvent::Pressed {
        button: PointerButton::Right,
        position: at,
        size: SIZE,
    });
    for step in 1..=10 {
        let to = Vector::new(at.x + step as f32 * 8.0, at.y);
        app.on_pointer(PointerEvent::Moved { position: to, size: SIZE });
    }
    let turning = app.sketch_drawing().expect("the line went down as the view turned");
    assert!(turning.closed && !turning.line.is_empty(), "the line is not shown");
    assert!(turning.region.is_empty(), "shaded while the view turned");
    app.on_pointer(PointerEvent::Released { button: PointerButton::Right });
    let (rested, fresh) = shaded_and_fresh(&app);
    assert!(!rested.is_empty(), "nothing shaded once the view rested");
    assert_eq!(rested, fresh, "once the view rested it shaded what was seen before");

    app.fly_to(crate::navcube::Part { direction: Vec3::Y, extremes: 1 });
    assert!(app.advance_flight(30.0), "the flight did not move the view");
    let flying = app.sketch_drawing().expect("the line went down as the view flew");
    assert!(flying.region.is_empty(), "shaded while the view flew");
    while app.flight.is_some() {
        app.advance_flight(50.0);
    }
    let (landed, fresh) = shaded_and_fresh(&app);
    assert!(!landed.is_empty(), "nothing shaded once the flight landed");
    assert_eq!(landed, fresh, "once the flight landed it shaded what was seen before");
}

/// **An undo under a line up changes what is shaded to what a fresh look
/// shades**: a hole cut through, then a ring round it left up in Edit,
/// then the hole undone, so that the ball is seen where the hole was.
#[test]
fn an_undo_under_a_line_up_shades_what_a_fresh_look_shades() {
    let mut app = cut_armed(Shape::Freehand);
    armed_as(&mut app, Drawn { flip: false, through: true, orthographic: false });
    drawn_along(&mut app, &circle(middle() + Vec2::new(-100.0, 0.0), 50.0));
    release(&mut app);
    assert!(app.status.starts_with("cut"), "the hole was not cut: {}", app.status);
    a_closed_line_up_in_edit(&mut app, &circle(middle(), 150.0));
    let before = app.sketch_drawing().expect("the line went down").region;
    update(&mut app, Message::Undo);
    assert!(app.sketch.sketcher.editing(), "the undo took the line down: {}", app.status);
    let (after, fresh) = shaded_and_fresh(&app);
    assert_ne!(before, fresh, "the undo changed nothing the layer shades");
    assert_eq!(after, fresh, "after the undo it shaded the hole that was cut");
}

/// **A body taken out of the view under a line up changes what is shaded
/// to what a fresh look shades**: a small ball beside a ball of 0.6 of the
/// new document's, so that a ring round both is on the screen,
/// inside a ring left up in Edit, and the big ball soloed, which records
/// nothing in the history, so that the small one is no longer seen.
#[test]
fn a_body_taken_out_of_the_view_under_a_line_up_shades_what_a_fresh_look_shades() {
    let radius = MODEL_RADIUS_MM * 0.6;
    let mut app = app();
    {
        // A smaller ball in the same view, which `with_ball` would frame.
        let volume = app.doc.active_volume_mut();
        *volume = hani_core::Volume::new(volume.voxel_size());
        volume.seed_sphere(app.camera.target, radius);
        volume.mark_everything_dirty();
    }
    app.rebuild_everything();
    let big = app.doc.active();
    let across = right_edge_of_the_body(&app).x - middle().x;
    assert!(across + 90.0 < middle().y, "no room beside the ball: {across} px across");
    let size = Vec2::new(SIZE.x, SIZE.y);
    let (origin, ray) =
        app.camera.ray_through_pixel(middle() + Vec2::new(across + 45.0, 0.0), size);
    let beside = origin + ray * app.camera.eye().distance(app.camera.target);
    let mut small = hani_core::Volume::new(app.doc.voxel_size());
    small.seed_sphere(beside, radius * 0.12);
    small.mark_everything_dirty();
    let small = app.doc.add_body("Beside", small);
    app.publish_visibility();
    app.remesh_dirty();
    app.doc.set_active(big);
    assert!(app.drawn_bodies().contains(&small), "the small ball is not drawn");
    a_closed_line_up_in_edit(&mut app, &circle(middle(), across + 90.0));
    let before = app.sketch_drawing().expect("the line went down").region;
    let revision = app.history.revision();
    update(&mut app, Message::Outliner(OutlinerMessage::SoloEntered(big)));
    assert!(!app.drawn_bodies().contains(&small), "the small ball is still drawn");
    assert_eq!(app.history.revision(), revision, "solo recorded something");
    let (after, fresh) = shaded_and_fresh(&app);
    assert_ne!(before, fresh, "soloing the big ball changed nothing the layer shades");
    assert_eq!(after, fresh, "after the solo it shaded the small ball");
}

/// **A new sketch looks afresh**: what is seen is forgotten at the press
/// that begins one, so a field changed by no recorded edit (as a test may
/// change it, or a write the history does not see) is seen as it is.
#[test]
fn a_new_sketch_looks_afresh() {
    let mut app = app();
    let ring = circle(middle(), 150.0);
    a_closed_line_up_in_edit(&mut app, &ring);
    let before = app.sketch_drawing().expect("the line went down").region;
    update(&mut app, Message::Sketch(SketchMessage::Drop));
    assert!(!app.sketch.sketcher.is_up(), "Drop left the line up");
    {
        let volume = app.doc.active_volume_mut();
        *volume = hani_core::Volume::new(volume.voxel_size());
        volume.seed_sphere(app.camera.target, MODEL_RADIUS_MM * 0.5);
        volume.mark_everything_dirty();
    }
    app.rebuild_everything();
    a_closed_line_up_in_edit(&mut app, &ring);
    let (after, fresh) = shaded_and_fresh(&app);
    assert_ne!(before, fresh, "the smaller ball changed nothing the layer shades");
    assert_eq!(after, fresh, "the new sketch shaded the ball as it was");
}

/// **The cut's layer does not shade what the mask spares**, for the cut
/// leaves it (the review of pull request 606, H2): a disc of 60 px masked
/// in the middle of the ball, then a cut's ring of 150 px round it, which
/// leaves the disc where it was. Held with Ctrl, which makes the cut a
/// selection of the mask, the disc is shaded, for it will be masked.
#[test]
fn the_cut_does_not_shade_what_the_mask_spares() {
    let mut app = app();
    update(&mut app, Message::ToolChanged(Tool::Mask));
    update(&mut app, Message::Sketch(SketchMessage::MaskShape(Some(Shape::Freehand))));
    drawn_along(&mut app, &circle(middle(), 60.0));
    release(&mut app);
    let at = |radius: f32, turn: f32| middle() + Vec2::from_angle(turn) * radius;
    let turns = (0..16).map(|step| step as f32 / 16.0 * std::f32::consts::TAU);
    let masked: Vec<Vec2> =
        turns.clone().flat_map(|turn| [0.0, 20.0, 40.0].map(|radius| at(radius, turn))).collect();
    let free: Vec<Vec2> =
        turns.flat_map(|turn| [90.0, 120.0].map(|radius| at(radius, turn))).collect();
    let size = Vec2::new(SIZE.x, SIZE.y);
    let seen = |app: &Hani, pixel: Vec2| {
        let (origin, ray) = app.camera.ray_through_pixel(pixel, size);
        super::cutting::first_surface_of(&app.drawn_ray_bodies(), origin, ray, app.camera.reach())
            .map(|enter| origin + ray * enter)
    };
    let protected = |app: &Hani, pixel: Vec2| {
        let volume = app.doc.active_volume();
        let point = seen(app, pixel).expect("the ball is not seen");
        hani_core::mask::masked(volume.mask().at((point / volume.voxel_size()).round().as_ivec3()))
    };
    assert!(masked.iter().all(|pixel| protected(&app, *pixel)), "the disc was not masked");
    assert!(!free.iter().any(|pixel| protected(&app, *pixel)), "round the disc was masked");
    let before: Vec<Option<Vec3>> = masked.iter().map(|pixel| seen(&app, *pixel)).collect();

    update(&mut app, Message::ToolChanged(Tool::Cut));
    update(&mut app, Message::Sketch(SketchMessage::Shape(Shape::Freehand)));
    armed_as(&mut app, Drawn { flip: false, through: true, orthographic: false });
    drawn_along(&mut app, &circle(middle(), 150.0));
    let count = |app: &Hani, points: &[Vec2]| {
        let shown = app.sketch_drawing().expect("nothing was drawn");
        points.iter().filter(|pixel| shown.shades(**pixel)).count()
    };
    assert_eq!(count(&app, &masked), 0, "the cut shades the masked disc");
    assert_eq!(count(&app, &free), free.len(), "the cut does not shade round the disc");
    app.control = true;
    assert_eq!(count(&app, &masked), masked.len(), "with Ctrl the masked disc is not shaded");
    app.control = false;

    release(&mut app);
    assert!(app.status.starts_with("cut"), "the ring did not cut: {}", app.status);
    let voxel = app.doc.voxel_size();
    for (pixel, before) in masked.iter().zip(before) {
        let (after, before) = (seen(&app, *pixel), before.expect("seen before"));
        let kept = after.is_some_and(|after| after.distance(before) < 2.0 * voxel);
        assert!(kept, "the cut took the masked disc at {pixel}: {before} then {after:?}");
    }
}

/// **An open line's shading leaves out what the mask spares**, for the cut
/// leaves it (issue 614): a disc of 60 px masked in the middle of the ball,
/// and a Line across the view under it, which takes all above. The masked
/// disc is not shaded, and the rest of the line's side is, the view past the
/// ball with it, as without a mask. With Ctrl held it will be masked, and is
/// shaded.
#[test]
fn an_open_line_does_not_shade_what_the_mask_spares() {
    let mut app = app();
    update(&mut app, Message::ToolChanged(Tool::Mask));
    update(&mut app, Message::Sketch(SketchMessage::MaskShape(Some(Shape::Freehand))));
    drawn_along(&mut app, &circle(middle(), 60.0));
    release(&mut app);
    update(&mut app, Message::ToolChanged(Tool::Cut));
    update(&mut app, Message::Sketch(SketchMessage::Shape(Shape::Line)));
    // Through the disc: its lower half is on the side that stays.
    // Between two rows of the look, which are 4 px apart.
    let level = middle().y + 21.0;
    let ends = [Vector::new(100.0, level), Vector::new(SIZE.x - 100.0, level)];
    drawn_along(&mut app, &ends);
    let shades = |app: &Hani, across: f32, down: f32| {
        let shown = app.sketch_drawing().expect("nothing was drawn");
        shown.shades(middle() + Vec2::new(across, down))
    };
    for (across, down, shaded, what) in [
        (0.0, 0.0, false, "the masked disc"),
        (0.0, -50.0, false, "the masked disc near its top"),
        (40.0, 14.0, false, "the masked disc just over the line"),
        (0.0, 21.5, false, "the masked disc half a pixel under the line"),
        (0.0, 100.0, false, "the ball under the line"),
        (0.0, -80.0, true, "the ball over the disc"),
        (90.0, 14.0, true, "the ball beside the disc"),
        (-380.0, -280.0, true, "the view past the ball"),
    ] {
        assert_eq!(shades(&app, across, down), shaded, "{what}");
    }
    // Until the look is done, the region whole, and frames asked for.
    app.sketch.seen.forget();
    app.sketch.look_budget = Some(std::time::Duration::ZERO);
    assert!(shades(&app, 0.0, 0.0) && shades(&app, 0.0, -80.0), "the region is not shown whole");
    assert!(app.frames_for(Why::Look), "no frame is asked for the look under way");
    app.sketch.look_budget = None;
    assert!(!shades(&app, 0.0, 0.0), "the disc is shaded once the look is done");
    app.control = true;
    assert!(shades(&app, 0.0, 0.0), "with Ctrl the masked disc is not shaded");
    assert!(!shades(&app, 0.0, 26.0), "with Ctrl the other side is shaded");
    app.control = false;
}

/// **The look is done a frame's worth to a frame, the line drawn alone
/// until it is finished and frames asked for by it until then, the shading
/// drawn in the frame after the last piece, and a change of view meanwhile
/// begins it again.** With no time to a frame each
/// drawing looks at one piece, so the pieces are counted without the clock
/// deciding anything. What is shaded at the end is what the whole look at
/// once shades in the turned view.
#[test]
fn the_look_is_done_a_piece_a_frame_and_begun_again_when_the_view_changes() {
    let mut app = app();
    app.sketch.look_budget = Some(std::time::Duration::ZERO);
    a_closed_line_up_in_edit(&mut app, &circle(middle(), 150.0));
    let under_way = |app: &Hani| {
        let drawing = app.sketch_drawing().expect("the line went down");
        assert!(drawing.closed && !drawing.line.is_empty(), "the line is not shown");
        assert!(drawing.region.is_empty(), "shaded before the look was done");
        assert!(app.frames_for(Why::Look), "no frame is asked for the look under way");
    };
    under_way(&app);
    under_way(&app);
    let at = Vector::new(30.0, 30.0);
    app.on_pointer(PointerEvent::Pressed {
        button: PointerButton::Right,
        position: at,
        size: SIZE,
    });
    app.on_pointer(PointerEvent::Moved { position: Vector::new(70.0, 30.0), size: SIZE });
    app.on_pointer(PointerEvent::Released { button: PointerButton::Right });
    let mut pieces = 0;
    let mut looked = app.sketch.seen.looked_at();
    let turned = loop {
        let drawing = app.sketch_drawing().expect("the line went down");
        pieces += 1;
        if !drawing.region.is_empty() {
            // The frame that finished the look left the shading, which costs
            // more, to the next, which looked at nothing.
            assert_eq!(app.sketch.seen.looked_at(), looked, "the shading came with the last piece");
            break drawing.region;
        }
        looked = app.sketch.seen.looked_at();
        assert!(app.frames_for(Why::Look), "no frame is asked for the look under way");
        assert!(pieces < 10_000, "the look never finished");
    };
    assert!(pieces > 2, "the look in the turned view took {pieces} frames: not begun again");
    assert!(!app.frames_for(Why::Look), "frames are asked for a look that is done");
    app.sketch.look_budget = None;
    app.sketch.seen.forget();
    let whole = app.sketch_drawing().expect("the line went down").region;
    assert_eq!(turned, whole, "a piece at a time shaded other than the whole look at once");

    update(&mut app, Message::Sketch(SketchMessage::Drop));
    app.sketch.seen.owe(true);
    assert!(!app.frames_for(Why::Look), "frames are asked for a look under no line");
}

/// **The look's budget is the frame's, from when the shading began**: with
/// the budget spent before the look, on the cutter and the window, one piece
/// is looked at and the rest is left to the frames after (issue 614).
#[test]
fn the_look_s_budget_counts_what_the_shading_did_before_it() {
    let mut app = app();
    let ring = circle(middle(), 150.0);
    a_closed_line_up_in_edit(&mut app, &ring);
    let line = app.sketch_drawing().expect("the line went down").line;
    let (sweep, _) = app.closed_cutter(&line, false, true).expect("a cutter");
    app.sketch.seen.forget();
    let budget = std::time::Duration::from_millis(20);
    app.sketch.look_budget = Some(budget);
    let began = web_time::Instant::now();
    while began.elapsed() < budget {
        std::hint::spin_loop();
    }
    let shaded = app.over_what_is_seen(&[sweep], began, |_, _, _| Vec::new());
    assert!(shaded.is_none(), "the whole look was done in a frame with no time left");
    assert_eq!(app.sketch.seen.looked_at(), super::sketch_shade::LOOK_PIECE);
}

/// **The mask's sketch shades the same surface whatever it will do to it**:
/// Shift held makes its Apply a softening (`mask_sketch_op`, by the same
/// `Begun` the Apply asks), and Ctrl a clearing, and each is laid on the
/// region the shape covers (`Volume::cutters_mask`), so the layer shades that
/// region for each. A ring of 100 px up in Edit, shaded with nothing held,
/// with Shift and with Ctrl, and applied with Shift, which softens.
#[test]
fn the_mask_s_sketch_shades_the_same_surface_for_every_thing_it_does() {
    let mut app = app();
    update(&mut app, Message::ToolChanged(Tool::Mask));
    update(&mut app, Message::Sketch(SketchMessage::MaskShape(Some(Shape::Freehand))));
    update(&mut app, Message::Sketch(SketchMessage::MaskEdit(true)));
    drawn_along(&mut app, &circle(middle(), 100.0));
    release(&mut app);
    assert!(app.sketch.sketcher.editing(), "the line did not stay up in Edit: {}", app.status);
    let plain = app.sketch_drawing().expect("the line went down").region;
    assert!(!plain.is_empty(), "the mask's ring shaded nothing");
    app.shift = true;
    assert_eq!(Hani::mask_sketch_op(app.begun_now()), hani_core::volume::RegionOp::Soften);
    let softening = app.sketch_drawing().expect("the line went down").region;
    app.shift = false;
    app.control = true;
    assert_eq!(Hani::mask_sketch_op(app.begun_now()), hani_core::volume::RegionOp::Erase);
    let clearing = app.sketch_drawing().expect("the line went down").region;
    app.control = false;
    assert_eq!(softening, plain, "Shift changed what the mask's sketch shades");
    assert_eq!(clearing, plain, "Ctrl changed what the mask's sketch shades");
    app.shift = true;
    update(&mut app, Message::Sketch(SketchMessage::Apply));
    assert!(app.status.contains("soften"), "the Apply under Shift did not soften: {}", app.status);
}
