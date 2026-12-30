// SPDX-License-Identifier: AGPL-3.0-only

//! The mask's shapes (issue 388, stage K3 of `docs/SKETCH.md`), driven by
//! the application's messages and pointer events with the mask taken up in
//! a new document, seen from where a new document's view starts.
//!
//! * What the layer shades is what is masked, for any open line, with Flip
//!   on or off; for any closed loop, with Flip and Through on or off, in
//!   perspective and orthographic, of what is seen (issue 399); and for a
//!   closed shape through, on the near half in perspective.
//! * Brush is the mask as it was: the same pointer events lay the same
//!   bytes whether or not a shape was ever chosen.
//! * Add, Erase (Ctrl) and Soften (Shift) across the region's edge, for an
//!   open line and a closed shape; erase where nothing was masked; a mask
//!   already full.
//! * One undo entry an apply, and no voxel of the body changed.
//! * The sketch put down whenever the shape, the tool, the workspace or the
//!   document changes under it.
//! * The mirror's twin masked; the shapes in Paint as in Sculpt.

use super::sketch_cut_tests::{
    Drawn, any_closed_loop, any_open_line, any_way_of_drawing, c_drawn, closed_loop_cut_as_shaded,
    dense, down_the_ball_at, facing_point_at, judged, on_the_cube, pixels, under_the_surface_seen,
    v,
};
use super::takes::why;
use super::test_support::*;
use super::*;
use crate::message::{SketchMessage, Workspace};
use crate::sketch::Shape;
use iced::Vector;
use proptest::prelude::*;
use proptest::test_runner::TestCaseResult;

/// The mask taken up in a new document, its view as it opens, with `shape`
/// chosen on its strip (`None` for Brush).
fn mask_armed(shape: Option<Shape>) -> Hani {
    let mut app = app();
    update(&mut app, Message::ToolChanged(Tool::Mask));
    assert_eq!(app.tool, Tool::Mask, "the mask was not taken up");
    update(&mut app, Message::Sketch(SketchMessage::MaskShape(shape)));
    assert_eq!(app.sketch.settings.mask_shape, shape, "the shape was not chosen");
    app
}

/// As [`mask_armed`], looking straight down -Z at the ball.
fn mask_straight_on(shape: Option<Shape>) -> Hani {
    let mut app = mask_armed(shape);
    app.camera.yaw = 0.0;
    app.camera.pitch = 0.0;
    app.publish_camera();
    app
}

/// `path` pressed and moved along, the button still down.
fn drawn(app: &mut Hani, path: &[Vector]) {
    press(app, path[0]);
    for at in &path[1..] {
        app.on_pointer(PointerEvent::Moved { position: *at, size: SIZE });
    }
}

/// `path` drawn and released.
fn drawn_and_released(app: &mut Hani, path: &[Vector]) {
    drawn(app, path);
    release(app);
}

/// The mask's protection at the world point `at`, as the brush and the
/// filters read it: 255 masked, 0 free.
fn protection(app: &Hani, at: Vec3) -> u8 {
    let cell = (at / app.doc.voxel_size()).round().as_ivec3();
    app.doc.active_volume().mask().at(cell)
}

/// Points of the ball's shell, a millimetre or so under its surface on a
/// grid of a millimetre, and where each is seen: where a mask lies on the
/// surface, which is what a mask is for. Those not seen are left out.
fn on_the_shell(app: &Hani) -> Vec<(Vec3, Vec2)> {
    let size = Vec2::new(SIZE.x, SIZE.y);
    let reach = MODEL_RADIUS_MM as i32;
    let mut points = Vec::new();
    for x in -reach..=reach {
        for y in -reach..=reach {
            for z in -reach..=reach {
                let at = Vec3::new(x as f32, y as f32, z as f32);
                let depth = MODEL_RADIUS_MM - at.length();
                if !(0.5..=1.5).contains(&depth) {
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

/// What the layer shaded just before the release, and what was masked, of
/// points of the shell further than [`JUDGE_MARGIN_PX`] from every edge of
/// the region: those shaded that are not masked (`bare`, of `shaded`), and
/// those not shaded that are (`stray`, of `plain`).
#[derive(Debug, Default)]
struct Agreement {
    bare: usize,
    shaded: usize,
    stray: usize,
    plain: usize,
    /// Those the line surely shades (`sketch_cut_tests::surely_shaded`),
    /// judged or not, and how many of them the layer shaded.
    surely: usize,
    of_surely: usize,
}

/// `path` drawn with the mask and released, in `app` as it is: how what was
/// shaded just before the release agrees with what was masked at `points`,
/// each with its pixel.
///
/// Not judged, besides what [`judged`] leaves: for a closed line, a point
/// within the mask's feather of the wall of the prism it is masked by, and
/// one voxel more. The feather (`HALFSPACE_FEATHER_VOXELS`, 2 voxels each
/// way) is partly masked by design; the voxel is for `protection`, which
/// reads the nearest voxel and not the point. On the screen the feather is
/// usually inside the 8 px margin, but not where the surface is seen at a
/// slant: on the loop half off the body, with Flip on, a point 9.6 px from
/// the region's edge was 0.36 mm from the wall, masked 23 of 255.
fn shaded_and_masked_of(
    mut app: Hani,
    path: &[Vector],
    points: &[(Vec3, Vec2)],
    how: Drawn,
) -> (Agreement, Hani) {
    drawn(&mut app, path);
    let shown = app.sketch_drawing().expect("nothing was drawn during the drag");
    let wall = shown
        .closed
        .then(|| app.closed_cutter(&shown.line, how.flip, how.through).ok())
        .flatten()
        .map(|(sweep, _)| sweep);
    let feathered = (HALFSPACE_FEATHER_VOXELS + 1.0) * app.doc.voxel_size();
    let surely = super::sketch_cut_tests::surely_shaded(&app, &shown, path, how.flip, points);
    release(&mut app);
    let mut agreement = Agreement {
        surely: surely.len(),
        of_surely: surely.iter().filter(|(_, pixel)| shown.shades(*pixel)).count(),
        ..Agreement::default()
    };
    for (at, pixel) in points {
        if !judged(&shown, *pixel)
            || wall.as_ref().is_some_and(|wall| wall.value(*at).abs() <= feathered)
        {
            continue;
        }
        let masked = protection(&app, *at);
        if shown.shades(*pixel) {
            agreement.shaded += 1;
            agreement.bare += usize::from(masked < 255);
        } else {
            agreement.plain += 1;
            agreement.stray += usize::from(masked > 0);
        }
    }
    (agreement, app)
}

// --- shaded is masked -----------------------------------------------------

proptest! {
    #![proptest_config(ProptestConfig { cases: 16, ..ProptestConfig::default() })]

    /// **What is shaded is what is masked, for any open line**, the lines
    /// the cut's property test draws, drawn Freehand with the mask, with
    /// Flip on or off, in perspective and orthographic (issue 416). A
    /// point of the shell further than 8 px from every edge of the region
    /// is masked outright if it is shaded and is free if it is not.
    #[test]
    fn the_shading_is_the_mask_for_any_open_line(
        (case, path) in any_open_line(),
        flip in any::<bool>(),
        orthographic in any::<bool>(),
    ) {
        // Ends that meet close the line, which is then a loop and not open:
        // closed loops are `the_shading_is_the_mask_for_any_closed_loop`'s.
        let (first, last) = (pixels(&path[..1])[0], pixels(&path[path.len() - 1..])[0]);
        prop_assume!(first.distance(last) > crate::sketch::CLOSE_REACH_PX + 4.0);
        let how = Drawn { flip, through: true, orthographic };
        masked_as_shaded(&case, &path, false, how)?;
    }

    /// **What is shaded is what is masked, for any closed loop**: the loops
    /// the cut's closed-loop property draws, drawn Freehand with the mask,
    /// with Flip and Through each on or off, in perspective and
    /// orthographic. Judged at the points of the shell just under the
    /// surface seen, and where the loop masks the same at every depth at
    /// the whole shell besides; in perspective a closed shape is masked as
    /// the cut takes it, a prism along the view, and the layer shades what
    /// the prism takes of what is seen (issue 399;
    /// `the_shading_is_the_cut_for_any_closed_loop` says more). A loop
    /// within 3 px of a line out and back encloses nothing and is asked to
    /// shade and mask nothing, by the release's own measure, as the cut's
    /// is; [`a_loop_that_encloses_nothing_masks_nothing`] holds the rule.
    #[test]
    fn the_shading_is_the_mask_for_any_closed_loop(
        (case, path) in any_closed_loop(),
        how in any_way_of_drawing(),
    ) {
        masked_as_shaded(&case, &path, true, how)?;
    }
}

/// The mask's shading properties for one line, `case` its name, `closed`
/// or open, drawn as `how`. An open line is judged on the whole shell, as a
/// closed one is where it masks the same at every depth; and every line at
/// the points just under the surface seen.
pub(super) fn masked_as_shaded(
    case: &str,
    path: &[Vector],
    closed: bool,
    how: Drawn,
) -> TestCaseResult {
    prop_assume!(!on_the_cube(pixels(&path[..1])[0]));
    masked_as_shaded_in(freehand_mask_armed(how), case, path, closed, how)
}

/// As [`masked_as_shaded`], in `app` as it is, armed as `how`.
pub(super) fn masked_as_shaded_in(
    app: Hani,
    case: &str,
    path: &[Vector],
    closed: bool,
    how: Drawn,
) -> TestCaseResult {
    let case = format!("{case} {how:?}");
    let body = field_kept(&app);
    let mut points = under_the_surface_seen(&app);
    if !closed || how.alike_at_every_depth() {
        points.extend(on_the_shell(&app));
    }
    let (agreement, app) = shaded_and_masked_of(app, path, &points, how);
    prop_assert_eq!(
        agreement.bare,
        0,
        "{}: shaded and not masked: {:?} ({})",
        case,
        agreement,
        app.status
    );
    prop_assert_eq!(
        agreement.stray,
        0,
        "{}: masked and not shaded: {:?} ({})",
        case,
        agreement,
        app.status
    );
    prop_assert!(field_kept(&app) == body, "{}: the mask changed the body", case);
    // Agreeing is not enough: a layer that shades nothing agrees with a
    // mask that masks nothing. Where the line, worked on the screen,
    // surely shades the shell, the layer shaded it and the mask took it.
    if agreement.surely >= super::sketch_cut_tests::ENOUGH_TO_SHADE {
        prop_assert!(
            super::sketch_cut_tests::shaded_as_worked(agreement.surely, agreement.of_surely)
                && app.unsaved,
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

/// [`the_shading_is_the_mask_for_any_closed_loop`] for the U the re-check
/// of pull request 549 drew, whose ends are 4.2 px apart, in perspective
/// and orthographic, with Flip and Through each off and on.
#[test]
fn the_review_s_closed_u_is_masked_as_shaded() {
    let path = super::sketch_cut_tests::the_review_s_u();
    for how in Drawn::every() {
        masked_as_shaded("the review's U", &path, true, how).unwrap();
    }
}

/// The triangle CI drew at the edge of the ball (issue 746): its prism goes
/// past most of what is seen inside it on the glass, 78 points of the
/// surface, and neither the layer nor the mask nor the cut takes those.
#[test]
fn a_triangle_whose_prism_goes_past_the_ball_is_taken_as_shaded() {
    let corners = [v(530.47, 40.0), v(684.12, 40.0), v(712.53, 512.07), v(530.47, 40.0)];
    let path = dense(&corners);
    let how = Drawn { flip: false, through: false, orthographic: false };
    masked_as_shaded("the triangle", &path, true, how).unwrap();
    closed_loop_cut_as_shaded("the triangle", &path, how).unwrap();
}

/// **The loops issue 399 was found with are masked as they are shaded**,
/// in perspective, with Flip and Through each off and on
/// (`sketch_shade_tests::the_ticket_s_loops`).
#[test]
fn the_ticket_s_loops_are_masked_as_shaded_in_perspective() {
    for (case, path) in super::sketch_shade_tests::the_ticket_s_loops() {
        for how in Drawn::in_perspective() {
            masked_as_shaded(case, &path, true, how).unwrap();
        }
    }
}

/// The mask armed as the mask's shading properties draw: Freehand, and
/// Flip, Through and the projection as `how`.
pub(super) fn freehand_mask_armed(how: Drawn) -> Hani {
    let mut app = mask_armed(Some(Shape::Freehand));
    update(&mut app, Message::Sketch(SketchMessage::MaskThrough(how.through)));
    update(&mut app, Message::Sketch(SketchMessage::MaskFlip(how.flip)));
    ball_seen(&mut app, how.orthographic);
    app
}

/// **A loop that encloses nothing masks nothing**, with Flip off or on:
/// the layer shades nothing while `loops_of_no_area` are drawn, and the
/// release refuses each as it refuses a click. The mask and the body are as
/// they were, nothing is recorded for undo and the document is not
/// changed. And [`the_shading_is_the_mask_for_any_closed_loop`] holds for
/// them.
#[test]
fn a_loop_that_encloses_nothing_masks_nothing() {
    for (case, path) in super::sketch_cut_tests::loops_of_no_area() {
        for flip in [false, true] {
            let how = Drawn { flip, through: true, orthographic: true };
            let mut app = freehand_mask_armed(how);
            let (mask, field) = (mask_bytes(&app), digest(&app));
            let entries = app.history.stats().undo_entries;
            drawn(&mut app, &path);
            let shown = app.sketch_drawing().expect("nothing was drawn during the drag");
            assert!(shown.closed, "{case} flip {flip}: the loop did not close");
            assert!(shown.region.is_empty(), "{case} flip {flip}: the layer shaded the loop");
            release(&mut app);
            assert_eq!(
                app.status, "mask cancelled: the shape encloses nothing",
                "{case} flip {flip}"
            );
            assert!(mask_bytes(&app) == mask, "{case} flip {flip}: the mask was changed");
            assert_eq!(digest(&app), field, "{case} flip {flip}: the body was changed");
            assert!(!app.unsaved, "{case} flip {flip}: the document was changed");
            assert_eq!(app.history.stats().undo_entries, entries, "{case} flip {flip}");
            masked_as_shaded(case, &path, true, how).unwrap();
        }
    }
}

/// A ring of 120 px round the middle of the view, closed.
fn ring_round_the_middle() -> Vec<Vector> {
    let mut ring = c_drawn(Vec2::new(SIZE.x / 2.0, SIZE.y / 2.0), 120.0, 0.0, 0.05);
    ring.push(ring[0]);
    ring
}

/// **A closed shape, through, masks what it shades** on the near half of
/// the ball, and the far half straight behind it.
///
/// Not judged: the far half near the ring's edge. A closed shape is swept
/// as a prism along the view, the cut's as the mask's, and the layer shades
/// what the prism takes of what is seen (issue 399); in perspective the
/// prism is narrower on the screen behind than in front, and the far half
/// is not seen.
#[test]
fn a_closed_shape_through_masks_what_it_shades_on_the_near_half() {
    let ring = ring_round_the_middle();
    let mut app = mask_straight_on(Some(Shape::Freehand));
    update(&mut app, Message::Sketch(SketchMessage::MaskThrough(true)));
    let mut points = on_the_shell(&app);
    points.retain(|(at, _)| at.z > 0.0);
    let how = Drawn { flip: false, through: true, orthographic: false };
    let (agreement, app) = shaded_and_masked_of(app, &ring, &points, how);
    assert!(agreement.shaded > 200 && agreement.plain > 1000, "{agreement:?}");
    assert_eq!((agreement.bare, agreement.stray), (0, 0), "{agreement:?} ({})", app.status);
    assert!(app.status.contains("through"), "{}", app.status);
    assert_eq!(protection(&app, Vec3::new(0.0, 0.0, -29.0)), 255, "the far side behind");
}

/// **To its depth, a closed shape masks what the cut would take and no
/// more**: the cut's spur in front of a wall, circled, masks the spur's
/// face and leaves the back of the wall; with Through, it masks the back of
/// the wall too. (On the ball alone the depth is behind the ball, which is
/// through it.)
#[test]
fn a_closed_shape_masks_to_the_depth_the_cut_stops_at() {
    for through in [false, true] {
        let mut app = mask_straight_on(Some(Shape::Freehand));
        let toward_camera = (app.camera.eye() - app.camera.target).normalize();
        {
            let volume = app.doc.active_volume_mut();
            *volume = hani_core::Volume::new(volume.voxel_size());
            volume.seed_sphere(-toward_camera * 34.0, 30.0);
            super::cut_tests::union_sphere(volume, toward_camera * 6.0, 7.0);
            volume.mark_everything_dirty();
        }
        app.rebuild_everything();
        update(&mut app, Message::Sketch(SketchMessage::MaskThrough(through)));
        super::cut_tests::drag_loop(&mut app, &super::cut_tests::loop_around(SIZE.y * 0.06, 20));
        let (spur, back) = (toward_camera * 12.5, -toward_camera * 63.5);
        assert_eq!(protection(&app, spur), 255, "through {through}: the spur: {}", app.status);
        let want = if through { 255 } else { 0 };
        assert_eq!(
            protection(&app, back),
            want,
            "through {through}: the wall's back: {}",
            app.status
        );
    }
}

/// **A new document's closed mask goes right through**, with nothing on the
/// bar touched but the shape, as the cut does: on the ball the document
/// opens with, the far side behind the ring; over the spur before a wall,
/// the back of the wall.
#[test]
fn a_new_document_s_closed_mask_goes_right_through() {
    let ring = ring_round_the_middle();
    let mut app = mask_straight_on(Some(Shape::Freehand));
    assert!(app.sketch.settings.mask_through, "Through is not on in a new document");
    drawn_and_released(&mut app, &ring);
    assert!(app.status.contains("all the way through"), "{}", app.status);
    assert_eq!(protection(&app, Vec3::new(0.0, 0.0, -29.0)), 255, "the far side behind");

    let mut app = mask_straight_on(Some(Shape::Freehand));
    let toward_camera = (app.camera.eye() - app.camera.target).normalize();
    {
        let volume = app.doc.active_volume_mut();
        *volume = hani_core::Volume::new(volume.voxel_size());
        volume.seed_sphere(-toward_camera * 34.0, 30.0);
        super::cut_tests::union_sphere(volume, toward_camera * 6.0, 7.0);
        volume.mark_everything_dirty();
    }
    app.rebuild_everything();
    super::cut_tests::drag_loop(&mut app, &super::cut_tests::loop_around(SIZE.y * 0.06, 20));
    assert_eq!(protection(&app, -toward_camera * 63.5), 255, "the wall's back: {}", app.status);
}

// --- Brush is the mask as it was ------------------------------------------

/// A mask brush stroke across the middle of the ball, as a hand moves it.
fn brush_stroke() -> Vec<Vector> {
    dense(&[v(250.0, 280.0), v(400.0, 320.0), v(550.0, 290.0)])
}

/// **Brush is the mask as it always was**: the same pointer events, with
/// nothing held, with Ctrl and with Shift, lay the same bytes, the same
/// status and the same undo entries whether the strip was never touched or
/// a shape was chosen and then Brush again.
#[test]
fn brush_lays_the_same_bytes_as_a_mask_that_never_had_a_shape() {
    for (control, shift) in [(false, false), (true, false), (false, true)] {
        let run = |touched: bool| {
            let mut app = mask_armed(None);
            if touched {
                update(&mut app, Message::Sketch(SketchMessage::MaskShape(Some(Shape::Curve))));
                update(&mut app, Message::Sketch(SketchMessage::MaskShape(None)));
            }
            // Something to erase and to soften.
            drawn_and_released(&mut app, &brush_stroke());
            app.control = control;
            app.shift = shift;
            drawn_and_released(&mut app, &dense(&[v(400.0, 200.0), v(400.0, 400.0)]));
            assert!(app.sketch_drawing().is_none(), "Brush drew a sketch");
            (mask_bytes(&app), app.status.clone(), app.history.stats().undo_entries)
        };
        let (never, touched) = (run(false), run(true));
        assert!(never.0.iter().any(|byte| *byte > 0), "the brush masked nothing");
        assert_eq!(never.1, touched.1, "ctrl {control} shift {shift}: the status differs");
        assert_eq!(never.2, touched.2, "ctrl {control} shift {shift}: the undo entries differ");
        assert!(never.0 == touched.0, "ctrl {control} shift {shift}: the bytes differ");
    }
}

// --- add, erase and soften ------------------------------------------------

/// The facing points of the ball either side of x = 0, at 10 mm.
fn right_and_left(app: &Hani) -> (u8, u8) {
    (protection(app, facing_point_at(app, 10.0)), protection(app, facing_point_at(app, -10.0)))
}

/// **Add and Erase across an open line's edge**: a line down the middle
/// masks the side it takes and leaves the other; the same with Ctrl, over
/// Mask All, frees the side it takes and leaves the other masked.
#[test]
fn an_open_line_adds_and_with_ctrl_erases_its_side() {
    let mut app = mask_straight_on(Some(Shape::Line));
    let line = down_the_ball_at(&app, 0.0);
    drawn_and_released(&mut app, &line);
    assert_eq!(right_and_left(&app), (255, 0), "{}", app.status);
    assert!(app.status.starts_with("masked"), "{}", app.status);

    let mut app = mask_straight_on(Some(Shape::Line));
    update(&mut app, Message::MaskAllApplied);
    assert_eq!(right_and_left(&app), (255, 255), "Mask All");
    app.control = true;
    drawn_and_released(&mut app, &line);
    assert_eq!(right_and_left(&app), (0, 255), "{}", app.status);
    assert!(app.status.starts_with("unmasked"), "{}", app.status);
}

/// **Add and Erase across a closed shape's edge**: the inside masked and the
/// outside left; with Ctrl over Mask All, the inside freed.
#[test]
fn a_closed_shape_adds_and_with_ctrl_erases_its_inside() {
    let ring = ring_round_the_middle();
    let (inside, outside) = (Vec3::new(0.0, 0.0, 29.0), Vec3::new(0.0, 28.0, 8.0));
    let mut app = mask_straight_on(Some(Shape::Freehand));
    drawn_and_released(&mut app, &ring);
    assert_eq!((protection(&app, inside), protection(&app, outside)), (255, 0), "{}", app.status);

    let mut app = mask_straight_on(Some(Shape::Freehand));
    update(&mut app, Message::MaskAllApplied);
    app.control = true;
    drawn_and_released(&mut app, &ring);
    assert_eq!((protection(&app, inside), protection(&app, outside)), (0, 255), "{}", app.status);
}

/// **Nothing to do is no undo entry**: Ctrl where nothing was masked, and a
/// plain apply over Mask All, change no byte, leave the document saved, and
/// say why.
#[test]
fn erasing_nothing_and_adding_to_a_full_mask_change_nothing() {
    let mut app = mask_straight_on(Some(Shape::Line));
    let line = down_the_ball_at(&app, 0.0);
    app.control = true;
    drawn_and_released(&mut app, &line);
    assert!(app.doc.active_volume().mask().is_free(), "{}", app.status);
    assert!(!app.unsaved, "erasing nothing left the document unsaved");
    assert_eq!(app.history.stats().undo_entries, 0);
    assert!(app.status.starts_with("nothing to unmask"), "{}", app.status);

    let mut app = mask_straight_on(Some(Shape::Line));
    update(&mut app, Message::MaskAllApplied);
    let (bytes, entries) = (mask_bytes(&app), app.history.stats().undo_entries);
    drawn_and_released(&mut app, &line);
    assert!(mask_bytes(&app) == bytes, "adding to a full mask changed it");
    assert_eq!(app.history.stats().undo_entries, entries);
    assert!(app.status.starts_with("already masked"), "{}", app.status);
}

/// The mask across x = 0 on the facing surface, a millimetre every way of
/// the edge in quarters.
fn the_edge(app: &Hani) -> Vec<u8> {
    (-8..=8).map(|step| protection(app, facing_point_at(app, step as f32 * 0.25))).collect()
}

/// **Shift softens across the edge**, for an open line and a closed shape:
/// a mask with its edge at x = 0, softened by a region that covers the edge,
/// is blurred there and left as it was outside the region.
#[test]
fn shift_softens_the_edge_inside_the_region_and_nothing_outside() {
    for closed in [false, true] {
        let mut app = mask_straight_on(Some(Shape::Freehand));
        let line = down_the_ball_at(&app, 0.0);
        drawn_and_released(&mut app, &line);
        let (edge, far) = (the_edge(&app), protection(&app, facing_point_at(&app, 20.0)));
        assert_eq!(far, 255, "the fixture: the right was not masked");
        let entries = app.history.stats().undo_entries;
        let field = digest(&app);
        let soften = if closed {
            let size = Vec2::new(SIZE.x, SIZE.y);
            let seen = app.camera.pixel_of(facing_point_at(&app, 0.0), size).expect("off the view");
            let mut ring = c_drawn(seen, 40.0, 0.0, 0.05);
            ring.push(ring[0]);
            ring
        } else {
            down_the_ball_at(&app, -5.0)
        };
        app.shift = true;
        drawn_and_released(&mut app, &soften);
        let softened = the_edge(&app);
        assert!(softened != edge, "closed {closed}: the edge was not softened ({})", app.status);
        assert!(app.status.starts_with("softened"), "{}", app.status);
        assert_eq!(app.history.stats().undo_entries, entries + 1);
        assert_eq!(digest(&app), field, "softening changed the body");
        assert_eq!(protection(&app, facing_point_at(&app, 20.0)), 255, "softened far off");
        assert_eq!(protection(&app, facing_point_at(&app, -20.0)), 0, "softened far off");
    }
}

/// **The mask's Line is not stepped by Shift**, where the cut's is: with the
/// mask in hand Shift softens, and a Line drawn a few degrees off level is
/// drawn as it was drawn.
#[test]
fn shift_does_not_step_the_mask_s_line() {
    let mut app = mask_straight_on(Some(Shape::Line));
    press(&mut app, Vector::new(80.0, 300.0));
    app.shift = true;
    app.on_pointer(PointerEvent::Moved { position: Vector::new(720.0, 330.0), size: SIZE });
    let line = app.sketch_drawing().expect("a line drawn").line;
    let (first, last) = (line[0], line[line.len() - 1]);
    assert!((last.y - first.y - 30.0).abs() < 1.0e-3, "Shift stepped it: {first} to {last}");
}

// --- undo -----------------------------------------------------------------

/// **One apply is one undo entry**, of the mask alone: undo puts every byte
/// back, redo lays it again, and no voxel of the body changes.
#[test]
fn an_apply_is_one_undo_entry_and_changes_no_voxel() {
    for (case, shape, path) in
        [("line", Shape::Line, None), ("ring", Shape::Freehand, Some(ring_round_the_middle()))]
    {
        let mut app = mask_straight_on(Some(shape));
        let path = path.unwrap_or_else(|| down_the_ball_at(&app, 0.0));
        let (before, field) = (mask_bytes(&app), digest(&app));
        let entries = app.history.stats().undo_entries;
        drawn_and_released(&mut app, &path);
        let after = mask_bytes(&app);
        assert!(after != before, "{case}: nothing was masked: {}", app.status);
        assert!(app.unsaved, "{case}: the mask left the document saved");
        assert_eq!(app.history.stats().undo_entries, entries + 1, "{case}");
        assert_eq!(digest(&app), field, "{case}: the mask changed the body");
        assert_eq!(app.tool, Tool::Mask, "{case}: the mask was put down");
        update(&mut app, Message::Undo);
        assert!(mask_bytes(&app) == before, "{case}: undo left a byte");
        assert_eq!(app.history.stats().undo_entries, entries, "{case}");
        update(&mut app, Message::Redo);
        assert!(mask_bytes(&app) == after, "{case}: redo did not lay it again");
        assert_eq!(digest(&app), field, "{case}: undo and redo changed the body");
    }
}

// --- the mirror -----------------------------------------------------------

/// **The twin is masked**: with the mirror across x on, a line down the
/// view at x = 15 mm masks x > 15 and its image x < -15, draws its twin, and
/// leaves the middle free.
#[test]
fn the_mirror_s_twin_is_masked() {
    let mut app = mask_armed(Some(Shape::Freehand));
    update(&mut app, Message::SymmetryAxisToggled(MirrorAxis::X));
    let line = down_the_ball_at(&app, 15.0);
    drawn(&mut app, &line);
    let shown = app.sketch_drawing().expect("nothing was drawn");
    assert_eq!(shown.twins.len(), 1, "the twin was not drawn");
    release(&mut app);
    assert_eq!(protection(&app, facing_point_at(&app, 22.0)), 255, "{}", app.status);
    assert_eq!(protection(&app, facing_point_at(&app, -22.0)), 255, "the twin: {}", app.status);
    assert_eq!(protection(&app, facing_point_at(&app, 0.0)), 0, "the middle: {}", app.status);
    assert!(app.status.contains("mirror"), "{}", app.status);
}

// --- the state machine ----------------------------------------------------

/// The mask with `shape` and Edit on, a line drawn down the middle and
/// left up.
fn a_line_up_in_edit(shape: Shape) -> Hani {
    let mut app = mask_straight_on(Some(shape));
    update(&mut app, Message::Sketch(SketchMessage::MaskEdit(true)));
    let line = down_the_ball_at(&app, 0.0);
    drawn_and_released(&mut app, &line);
    assert!(app.sketch.sketcher.editing(), "the line did not stay up in Edit");
    assert!(app.doc.active_volume().mask().is_free(), "Edit masked at once");
    app
}

/// Whether a sketch is up, or its purpose kept.
fn sketch_gone(app: &Hani) -> bool {
    !app.sketch.sketcher.is_up() && app.sketch.purpose.is_none() && app.sketch_drawing().is_none()
}

/// **With Edit on, the line stays up until it is applied**, the mask stays
/// in hand after it, and Drop puts it away unmasked.
#[test]
fn in_edit_the_line_masks_on_apply_and_drop_masks_nothing() {
    let mut app = a_line_up_in_edit(Shape::Line);
    update(&mut app, Message::Sketch(SketchMessage::Apply));
    assert_eq!(right_and_left(&app), (255, 0), "{}", app.status);
    assert!(sketch_gone(&app));
    assert_eq!(app.tool, Tool::Mask);

    let mut app = a_line_up_in_edit(Shape::Line);
    update(&mut app, Message::Sketch(SketchMessage::Drop));
    assert!(sketch_gone(&app));
    assert!(app.doc.active_volume().mask().is_free(), "Drop masked");
    assert!(app.status.contains("cancelled the mask"), "{}", app.status);
}

/// **The line up is put down, unmasked, whatever changes under it**: the
/// mask put down, another shape, Brush, the other workspace, a new
/// document. After Brush, a press paints with the brush.
#[test]
fn a_line_up_is_put_down_when_the_tool_strip_workspace_or_document_changes() {
    let changes: [(&str, Message); 5] = [
        ("tool", Message::ToolChanged(Tool::Sculpt)),
        ("shape", Message::Sketch(SketchMessage::MaskShape(Some(Shape::Freehand)))),
        ("brush", Message::Sketch(SketchMessage::MaskShape(None))),
        ("workspace", Message::WorkspaceChosen(Workspace::Paint)),
        ("document", Message::NewSculpt),
    ];
    for (case, change) in changes {
        let mut app = a_line_up_in_edit(Shape::Line);
        update(&mut app, change);
        assert!(sketch_gone(&app), "{case}: the line stayed up");
        assert!(app.doc.active_volume().mask().is_free(), "{case}: masked as it went");
        update(&mut app, Message::Sketch(SketchMessage::Apply));
        assert!(app.doc.active_volume().mask().is_free(), "{case}: Apply masked after");
    }
    // The workspace again, with the mask in hand in Paint as well, so that
    // the tool does not change on the way and drop the line itself.
    let mut app = a_line_up_in_edit(Shape::Line);
    update(&mut app, Message::Sketch(SketchMessage::Drop));
    update(&mut app, Message::WorkspaceChosen(Workspace::Paint));
    update(&mut app, Message::ToolChanged(Tool::Mask));
    update(&mut app, Message::WorkspaceChosen(Workspace::Sculpt));
    assert_eq!(app.tool, Tool::Mask, "Sculpt did not find the mask it was left with");
    let line = down_the_ball_at(&app, 0.0);
    drawn_and_released(&mut app, &line);
    assert!(!sketch_gone(&app), "the line is not up in Edit");
    update(&mut app, Message::WorkspaceChosen(Workspace::Paint));
    assert_eq!(app.tool, Tool::Mask, "Paint did not find the mask it was left with");
    assert!(sketch_gone(&app), "workspace, the mask still in hand: the line stayed up");
    update(&mut app, Message::Sketch(SketchMessage::Apply));
    assert!(app.doc.active_volume().mask().is_free(), "Apply masked in the other workspace");

    let mut app = a_line_up_in_edit(Shape::Freehand);
    update(&mut app, Message::Sketch(SketchMessage::MaskShape(None)));
    press(&mut app, Vector::new(400.0, 300.0));
    assert!(
        app.drag.is_some_and(|drag| matches!(drag.kind, DragKind::Masking(_))),
        "after Brush, a press did not paint with the brush"
    );
}

/// **The shapes in Paint as in Sculpt**: the mask taken up in Paint draws
/// its shape and masks what it takes.
#[test]
fn the_mask_s_shapes_work_in_paint() {
    let mut app = app();
    app.camera.yaw = 0.0;
    app.camera.pitch = 0.0;
    app.publish_camera();
    update(&mut app, Message::WorkspaceChosen(Workspace::Paint));
    update(&mut app, Message::ToolChanged(Tool::Mask));
    assert_eq!(app.tool, Tool::Mask, "the mask was not taken up in Paint");
    update(&mut app, Message::Sketch(SketchMessage::MaskShape(Some(Shape::Line))));
    let line = down_the_ball_at(&app, 0.0);
    drawn_and_released(&mut app, &line);
    assert_eq!(right_and_left(&app), (255, 0), "{}", app.status);
}

/// **Flip is not kept, and Through is greyed for a Line and with Flip**, as
/// the cut's are.
#[test]
fn the_mask_s_flip_is_not_kept_and_through_greys_as_the_cut_s() {
    let mut app = mask_armed(Some(Shape::Line));
    // The cut's own shape is no Line, and its Flip is off: the reasons are
    // the mask's.
    update(&mut app, Message::Sketch(SketchMessage::Shape(Shape::Freehand)));
    let said = |app: &Hani| {
        let greyed = crate::ui::greyed_tips_drawn_by(|| app.mask_sketch_bar());
        greyed.into_iter().map(|greyed| greyed.why).collect::<Vec<_>>()
    };
    assert!(!app.mask_through_is_live(), "Through is live for a Line");
    assert_eq!(said(&app), [why::A_LINE_GOES_THROUGH]);
    update(&mut app, Message::Sketch(SketchMessage::MaskShape(Some(Shape::Freehand))));
    assert!(app.mask_through_is_live(), "Through is greyed for Freehand");
    update(&mut app, Message::Sketch(SketchMessage::MaskFlip(true)));
    assert!(!app.mask_through_is_live(), "Through is live with Flip on");
    assert_eq!(said(&app), [why::THE_OUTSIDE_GOES_THROUGH]);
    update(&mut app, Message::ToolChanged(Tool::Sculpt));
    update(&mut app, Message::ToolChanged(Tool::Mask));
    assert!(!app.sketch.mask_flip, "Flip outlived the mask");
}

// --- the brush's Through --------------------------------------------------

/// A wall 2 mm thick across the view, with the mask's brush in hand, and
/// the middle of its near face and of its far one.
fn before_a_wall() -> (Hani, Vec3, Vec3) {
    let mut app = mask_straight_on(None);
    let near = (app.camera.eye() - app.camera.target).normalize();
    let volume = app.doc.active_volume_mut();
    let voxel = volume.voxel_size();
    *volume = hani_core::Volume::new(voxel);
    volume.edit_box(Vec3::splat(-20.0), Vec3::splat(20.0), |at, _| {
        let half = Vec3::splat(18.0) - near.abs() * 17.0;
        ((at.abs() - half).max_element() / voxel).clamp(hani_core::INSIDE, hani_core::OUTSIDE)
    });
    volume.mark_everything_dirty();
    app.rebuild_everything();
    (app, near, -near)
}

/// **The brush's Through**: on, as it comes, a stroke masks both sides of a
/// wall; off, the one it is pressed on; and Ctrl takes it off one side of a
/// wall masked through. A stroke has what it was pressed with, whatever the
/// toggle is put to before it is let go, and is one entry to undo.
#[test]
fn the_brush_s_through_masks_both_sides_and_off_only_the_one_pressed_on() {
    let through = |on| Message::Sketch(SketchMessage::MaskBrushThrough(on));
    let middle = Vector::new(SIZE.x * 0.5, SIZE.y * 0.5);
    let path = [middle, middle + Vector::new(12.0, 0.0), middle + Vector::new(24.0, 0.0)];
    let held = |app: &Hani, near, far| (protection(app, near), protection(app, far));
    for on in [true, false] {
        let (mut app, near, far) = before_a_wall();
        update(&mut app, through(on));
        let entries = app.history.stats().undo_entries;
        drawn(&mut app, &path[..2]);
        update(&mut app, through(!on));
        app.on_pointer(PointerEvent::Moved { position: path[2], size: SIZE });
        release(&mut app);
        let (front, back) = held(&app, near, far);
        assert!(front > 200, "Through {on}: {front} in front");
        assert_eq!(back > 0, on, "Through {on}: {back} behind");
        assert_eq!(app.history.stats().undo_entries, entries + 1);
        app.undo();
        assert_eq!(held(&app, near, far), (0, 0), "undone");
    }

    let (mut app, near, far) = before_a_wall();
    drawn(&mut app, &path);
    release(&mut app);
    let (_, behind) = held(&app, near, far);
    update(&mut app, through(false));
    app.control = true;
    drawn(&mut app, &path);
    release(&mut app);
    let (front, back) = held(&app, near, far);
    assert!(front < 60, "{front} in front, lowered");
    assert!(behind > 0 && back == behind, "{behind} behind, and then {back}");
}

/// **Feather sets how far a shape's mask fades** (issue 407): across a
/// Line's edge, the voxels partly masked are as many as it says either side,
/// it starts at the two a cut's mask has, and the half line stays put.
#[test]
fn feather_sets_how_far_a_shape_s_mask_fades() {
    let across = |feather: Option<f32>| {
        let mut app = mask_straight_on(Some(Shape::Line));
        if let Some(voxels) = feather {
            update(&mut app, Message::Sketch(SketchMessage::MaskFeather(voxels)));
            update(&mut app, Message::Sketch(SketchMessage::MaskFeatherKept));
        }
        let x = SIZE.x * 0.5;
        drawn_and_released(&mut app, &[Vector::new(x, SIZE.y - 60.0), Vector::new(x, 60.0)]);
        let voxel = app.doc.voxel_size();
        let row: Vec<u8> = (-40..=40)
            .map(|step| {
                protection(&app, Vec3::new(step as f32 * voxel, 0.0, MODEL_RADIUS_MM - 1.0))
            })
            .collect();
        let partly = row.iter().filter(|held| (1..255).contains(*held)).count();
        let held = row.iter().filter(|held| hani_core::mask::masked(**held)).count();
        (partly, held)
    };
    let usual = across(None);
    assert_eq!(usual, across(Some(HALFSPACE_FEATHER_VOXELS)), "the start is not a cut's");
    for voxels in [1.0_f32, 2.0, 8.0, 20.0] {
        let (partly, held) = across(Some(voxels));
        // The curve rounds to an end within a voxel or two of it.
        let wanted = 2.0 * voxels;
        assert!((partly as f32 - wanted).abs() <= 3.0, "{voxels}: {partly} voxels fade");
        assert_eq!(held, usual.1, "{voxels}: the half line moved");
    }
}

/// **A wide Feather is the line's, and not the depth's** (issue 407): with
/// Through off a ball circled before a wall is masked as it is with Through
/// on, to its back, and the wall's skin is left free, at every feather and
/// with hardly more room between them than the cut asks for.
#[test]
fn a_wide_feather_leaves_the_wall_behind_a_closed_shape_free() {
    const GAP_VOXELS: f32 = 7.0;
    let (ball, ball_radius, wall_radius) = (Vec3::Z * 6.0, 6.0, 30.0);
    for voxels in [1.0_f32, 2.0, 5.0, 20.0] {
        let masked = |through: bool| {
            let mut app = mask_straight_on(Some(Shape::Freehand));
            let voxel = app.doc.voxel_size();
            let wall = -Vec3::Z * (wall_radius + GAP_VOXELS * voxel);
            {
                let volume = app.doc.active_volume_mut();
                *volume = hani_core::Volume::new(voxel);
                volume.seed_sphere(wall, wall_radius);
                super::cut_tests::union_sphere(volume, ball, ball_radius);
                volume.mark_everything_dirty();
            }
            app.rebuild_everything();
            update(&mut app, Message::Sketch(SketchMessage::MaskThrough(through)));
            update(&mut app, Message::Sketch(SketchMessage::MaskFeather(voxels)));
            let size = Vec2::new(SIZE.x, SIZE.y);
            let on_screen = |at| app.camera.pixel_of(at, size).unwrap();
            let (middle, side) = (on_screen(Vec3::Z * 12.0), on_screen(Vec3::new(5.0, 0.0, 12.0)));
            let ring: Vec<Vector> = (0..=40)
                .map(|step| Vec2::from_angle(step as f32 / 40.0 * std::f32::consts::TAU))
                .map(|turn| middle + turn * middle.distance(side))
                .map(|at| Vector::new(at.x, at.y))
                .collect();
            drawn_and_released(&mut app, &ring);
            (app, wall)
        };
        let (through, wall) = masked(true);
        let (app, _) = masked(false);
        assert!(app.status.contains("mm deep"), "{voxels}: {}", app.status);
        let volume = app.doc.active_volume();
        let voxel = volume.voxel_size();
        let (mut whole, mut skin) = (0, 0);
        for coord in volume.brick_coords() {
            for z in coord.origin().z..=coord.max_voxel().z {
                for y in coord.origin().y..=coord.max_voxel().y {
                    for x in coord.origin().x..=coord.max_voxel().x {
                        let cell = glam::IVec3::new(x, y, z);
                        let at = cell.as_vec3() * voxel;
                        let held = volume.mask().at(cell);
                        if at.distance(ball) <= ball_radius - voxel {
                            let on = through.doc.active_volume().mask().at(cell);
                            assert_eq!(held, on, "feather {voxels}: the ball at {at}");
                            whole += usize::from(held == 255);
                        } else if at.distance(wall) <= wall_radius {
                            assert_eq!(held, 0, "feather {voxels}: the wall at {at}");
                            skin += 1;
                        }
                    }
                }
            }
        }
        assert!(whole > 0 && skin > 1000, "the fixture: {whole}, {skin}");
    }
}

// --- kept -----------------------------------------------------------------

/// **The mask's settings are kept and read back**, nonsense reads as the
/// default, and the cut's are untouched by the mask's controls.
#[test]
fn the_mask_s_settings_are_kept_beside_the_cut_s() {
    use super::sketching::SketchSettings;
    let default = SketchSettings::default();
    for text in ["mask_shape = spiral\nmask_edit = maybe\nmask_through = 2\n", "mask_shape =\n"] {
        assert_eq!(SketchSettings::from_setting(text), default, "{text:?}");
    }
    let read = SketchSettings::from_setting("mask_shape = curve\nmask_shape = brush\n");
    assert_eq!(read.mask_shape, None, "brush did not read as Brush");
    for shape in std::iter::once(None).chain(Shape::ALL.map(Some)) {
        for bits in 0..4_u8 {
            let settings = SketchSettings {
                mask_shape: shape,
                mask_edit: bits & 1 != 0,
                mask_through: bits & 2 != 0,
                ..default
            };
            assert_eq!(SketchSettings::from_setting(&settings.setting()), settings);
        }
    }

    let mut app = mask_armed(Some(Shape::Polyline));
    let cut = app.sketch.settings;
    update(&mut app, Message::Sketch(SketchMessage::MaskEdit(true)));
    // Off, since it is on by default: a change, for the cut's to be
    // compared across.
    update(&mut app, Message::Sketch(SketchMessage::MaskThrough(false)));
    update(&mut app, Message::Sketch(SketchMessage::MaskFlip(true)));
    let now = app.sketch.settings;
    assert_eq!(
        (now.cut_shape, now.cut_edit, now.cut_through, now.part_edit),
        (cut.cut_shape, cut.cut_edit, cut.cut_through, cut.part_edit),
        "the mask's controls changed the cut's settings"
    );
    assert!(!app.sketch.flip, "the mask's Flip flipped the cut");
    assert_eq!(
        (now.mask_shape, now.mask_edit, now.mask_through),
        (Some(Shape::Polyline), true, false)
    );
}

// --- the bar --------------------------------------------------------------

/// What the tips `draw` makes say, in the order made.
fn tips_of<T>(draw: impl FnOnce() -> T) -> Vec<String> {
    crate::ui::DRAWN_TIPS.with(|tips| tips.borrow_mut().clear());
    drop(draw());
    crate::ui::DRAWN_TIPS.with(|tips| tips.take())
}

/// **The mask's bar**: Brush and the four shapes on its strip, each with a
/// tip; with a shape, Edit, Flip, Through and Feather; with Brush, its own
/// Through.
#[test]
fn the_mask_s_bar_has_its_strip_and_with_a_shape_its_own_controls() {
    let app = mask_armed(None);
    let tips = tips_of(|| app.sketch_bar());
    assert_eq!(tips.len(), 1 + Shape::ALL.len() + 1, "the strip and Through: {tips:?}");
    assert!(tips.last().is_some_and(|tip| tip.contains("thin part")), "{tips:?}");
    let app = mask_armed(Some(Shape::Curve));
    let tips = tips_of(|| app.sketch_bar());
    assert_eq!(tips.len(), 1 + Shape::ALL.len() + 4, "Edit, Flip, Through, Feather: {tips:?}");
    assert!(tips.iter().all(|tip| !tip.is_empty()));
}

/// **With a shape the brush's numbers are greyed and no ring is drawn**:
/// a shape masks what it takes, so its radius, strength and falloff would
/// promise what it does not do. With Brush they are live and the ring is
/// back under the pointer.
#[test]
fn with_a_shape_the_brush_s_numbers_are_greyed_and_no_ring_is_drawn() {
    let middle = Vector::new(SIZE.x * 0.5, SIZE.y * 0.5);
    for (shape, live) in [(Some(Shape::Freehand), false), (None, true)] {
        let mut app = mask_armed(shape);
        app.on_pointer(PointerEvent::Moved { position: middle, size: SIZE });
        assert_eq!(app.hover.is_some(), live, "the ring under the pointer with {shape:?}");
        let weight = app.takes().weight.number.on.bar;
        assert_eq!(
            weight == super::takes::State::Live,
            live,
            "strength and falloff with {shape:?}"
        );
        let tips = tips_of(|| app.radius_number(false, app.takes().radius.number.on.bar));
        let says_no_brush = tips.iter().any(|tip| tip.contains("no radius"));
        assert_eq!(says_no_brush, !live, "the radius's tip with {shape:?}: {tips:?}");
    }
}

// --- the cost -------------------------------------------------------------

/// What a mask drawn with a shape costs at its release, in a new document
/// seen as it opens: the best of three, in milliseconds. A Line across the
/// middle of the ball, a bowed Freehand line, and a Freehand loop 100 px
/// round its middle, to its depth and through, each added, and the loop
/// softened over a mask already laid. Not a claim: run by hand,
/// `cargo test --release -p hani-app -- --ignored what_a_sketched_mask_costs --nocapture`.
#[test]
#[ignore = "a measurement, run by hand"]
fn what_a_sketched_mask_costs() {
    use super::sketch_cut_tests::bowed_drag;
    let middle = Vector::new(SIZE.x / 2.0, SIZE.y / 2.0);
    let round: Vec<Vector> = (0..=64)
        .map(|step| {
            let angle = std::f32::consts::TAU * step as f32 / 64.0;
            middle + Vector::new(angle.cos(), angle.sin()) * 100.0
        })
        .collect();
    let cases = [
        ("line", Shape::Line, false, false, bowed_drag(0.35, 0.6, 0.5, 0.0)),
        ("bowed", Shape::Freehand, false, false, bowed_drag(0.35, 0.6, 0.5, 45.0)),
        ("loop, to depth", Shape::Freehand, false, false, round.clone()),
        ("loop, through", Shape::Freehand, true, false, round.clone()),
        ("loop, softened", Shape::Freehand, false, true, round),
    ];
    for (name, shape, through, soften, path) in cases {
        let (mut best, mut status) = (f32::INFINITY, String::new());
        for _ in 0..3 {
            let mut app = mask_armed(Some(shape));
            update(&mut app, Message::Sketch(SketchMessage::MaskThrough(through)));
            if soften {
                drawn_and_released(&mut app, &bowed_drag(0.2, 0.8, 0.5, 0.0));
                app.shift = true;
            }
            drawn(&mut app, &path);
            let started = web_time::Instant::now();
            release(&mut app);
            best = best.min(started.elapsed().as_secs_f32() * 1000.0);
            status = app.status.clone();
        }
        eprintln!("{name}: {best:.1} ms ({status})");
    }
}
