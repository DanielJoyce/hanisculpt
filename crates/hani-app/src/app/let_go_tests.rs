// SPDX-License-Identifier: AGPL-3.0-only

//! What is meshed again when a body leaves the document, moves or comes back
//! (issue 713): what was marked, meshed alone, gives the picture that meshing
//! everything gives, and a body nothing touched is not meshed.
//!
//! Through the application's messages, onto a stand-in for the mesh pool
//! ([`SharedFrame::apply_for_tests`]).
//!
//! [`SharedFrame::apply_for_tests`]: crate::viewport::SharedFrame::apply_for_tests

use std::collections::BTreeSet;

use proptest::prelude::*;

use hani_core::PrimitiveKind;
use hani_core::combine::BoolOp;

use super::gizmo_ops::gizmo_tests::{arm, drag_the_x_arrow, turn_a_ring};
use super::ring_cut::tests::set_proposal;
use super::test_support::*;
use super::*;
use crate::message::{PointerButton, PointerEvent};
use crate::viewport::DrawnForTests;

/// Everything of the document meshed afresh, each brick of a folder's result
/// too, and none handed on from a row ([`hani_core::HandedOn`]). Of a copy,
/// whose results are built from nothing: those of the document itself may be
/// what is wrong.
fn meshed_whole(app: &Hani) -> DrawnForTests {
    let mut doc = app.doc.snapshot();
    let mut work = Vec::new();
    doc.mark_everything_dirty();
    doc.take_dirty(&mut work);
    let mut meshes = vec![hani_core::BrickMesh::default(); work.len()];
    if app.show_cavity {
        doc.mesh_dirty_with_cavity(&work, &mut meshes);
    } else {
        doc.mesh_dirty(&work, &mut meshes);
    }
    let drawn = work.into_iter().zip(&meshes).filter(|(_, mesh)| !mesh.is_empty());
    drawn.map(|(brick, mesh)| (brick, hani_core::testing::mesh_bytes(mesh))).collect()
}

/// The renderer's side: what it has drawn so far.
pub(super) struct Screen(DrawnForTests);

impl Screen {
    /// Showing `app` as it stands, with nothing owed.
    pub(super) fn of(app: &mut Hani) -> Self {
        let mut unread = DrawnForTests::new();
        app.shared.apply_for_tests(&mut unread);
        Screen(meshed_whole(app))
    }

    /// Draw a frame, and hold it to everything meshed again. The bodies that
    /// were meshed for it.
    pub(super) fn draws(&mut self, app: &mut Hani, after: &str) -> BTreeSet<NodeId> {
        let meshed = app.shared.apply_for_tests(&mut self.0);
        for (id, volume) in app.doc.bodies() {
            assert_eq!(volume.voxel_size(), app.doc.voxel_size(), "after {after}, {id:?}");
        }
        let whole = meshed_whole(app);
        let keys = self.0.keys().chain(whole.keys());
        let wrong: BTreeSet<_> =
            keys.filter(|key| self.0.get(key) != whole.get(key)).copied().collect();
        assert!(
            wrong.is_empty(),
            "after {after}, {} bricks are not drawn as they are, of {:?}: {}",
            wrong.len(),
            wrong.iter().map(|(body, _)| *body).collect::<BTreeSet<_>>(),
            app.status
        );
        meshed.into_iter().map(|(body, _)| body).collect()
    }
}

/// The radius of a ball of some hundred bricks, most of which a shape set down
/// on it is nowhere near.
const LARGE: f32 = 20.0;

/// The starting ball, small, painted all over, with a cube or none beside it.
fn ball(creases: bool) -> (Hani, NodeId) {
    ball_of(6.0, creases)
}

/// [`ball`], of another size.
fn ball_of(radius_mm: f32, creases: bool) -> (Hani, NodeId) {
    let mut app = with_ball(radius_mm);
    app.show_cavity = creases;
    let ball = app.doc.active();
    let volume = app.doc.active_volume_mut();
    let coords: Vec<_> = volume.brick_coords().collect();
    volume.begin_stroke();
    for coord in coords {
        volume.edit_paint(coord.origin(), coord.max_voxel(), |cell, _, _, _| {
            [cell.x as u8, cell.y as u8, cell.z as u8, u8::MAX]
        });
    }
    volume.end_stroke();
    app.remesh_dirty();
    (app, ball)
}

/// Mask what is left of the middle of the body in hand.
fn mask_a_half(app: &mut Hani) {
    let volume = app.doc.active_volume_mut();
    let Some((low, high)) = volume.world_bounds() else {
        return;
    };
    let middle = ((low + high) / 2.0 / volume.voxel_size()).x as i32;
    let coords: Vec<_> = volume.brick_coords().collect();
    volume.begin_stroke();
    for coord in coords {
        volume.edit_mask(coord.origin(), coord.max_voxel(), |cell, _, _| {
            if cell.x < middle { u8::MAX } else { 0 }
        });
    }
    volume.end_stroke();
    app.remesh_dirty();
}

fn part_through_the_middle(app: &mut Hani) {
    let middle = app.doc.active_volume().world_bounds().map(|(low, high)| (low + high) / 2.0);
    if let Some(plane) = middle.and_then(|at| hani_core::ClipPlane::new(at, Vec3::Y)) {
        app.part_along(plane);
        land_what_was_begun(app);
        // As `update` does after every message.
        app.publish_visibility();
    }
}

/// The pool as the last frame left it, having refused `overflowed` bricks.
fn refused(app: &Hani, overflowed: usize) {
    app.shared
        .set_stats_for_tests(hani_gpu::PoolStats { overflowed, ..hani_gpu::PoolStats::default() });
}

/// A body that nothing touched is not meshed for another's having gone, come
/// or moved. With the pool having refused some of it, all of it is.
#[test]
fn a_body_that_stays_is_meshed_only_when_the_pool_refused_some() {
    for full in [false, true] {
        let (mut app, ball) = ball(true);
        update(&mut app, Message::Outliner(OutlinerMessage::PrimitiveAdded(PrimitiveKind::Cube)));
        let mut screen = Screen::of(&mut app);
        refused(&app, usize::from(full));
        let mut does = |app: &mut Hani, message: Message, what: &str| {
            update(app, message);
            let meshed = screen.draws(app, what);
            assert_eq!(meshed.contains(&ball), full, "{what}, refused {full}: {meshed:?}");
        };
        does(&mut app, Message::Outliner(OutlinerMessage::Deleted), "a delete");
        // Nothing goes when it comes back, and there is no more room.
        refused(&app, 0);
        update(&mut app, Message::Undo);
        assert!(!screen.draws(&mut app, "the undo of a delete").contains(&ball));
        refused(&app, usize::from(full));
        let mut does = |app: &mut Hani, message: Message, what: &str| {
            update(app, message);
            let meshed = screen.draws(app, what);
            assert_eq!(meshed.contains(&ball), full, "{what}, refused {full}: {meshed:?}");
        };
        does(&mut app, Message::Redo, "the redo of a delete");
        update(&mut app, Message::Undo);
        does(&mut app, Message::Undo, "the undo of a body added");
    }
}

/// The same of a body moved by the gizmo, and of one put back by it, and of a
/// folder.
#[test]
fn a_body_beside_one_that_moves_is_meshed_only_when_the_pool_refused_some() {
    for full in [false, true] {
        let (mut app, ball) = ball(true);
        update(&mut app, Message::Outliner(OutlinerMessage::PrimitiveAdded(PrimitiveKind::Cube)));
        // The arrows are on the cube, which stands beside so small a ball
        // and out of view.
        update(&mut app, Message::View(ViewMessage::FramedOnActive));
        arm(&mut app);
        let mut screen = Screen::of(&mut app);
        refused(&app, usize::from(full));
        for (pixels, what) in [(40.0, "a move"), (-40.0, "a move back")] {
            drag_the_x_arrow(&mut app, pixels);
            let meshed = screen.draws(&mut app, what);
            assert_eq!(meshed.contains(&ball), full, "{what}, refused {full}: {meshed:?}");
        }
        update(&mut app, Message::ToolChanged(Tool::Sculpt));

        let cube = app.doc.active();
        let (folder, _) = app.doc.group(cube, "Alone").expect("room for a folder");
        app.group_gizmo.folder_in_hand = Some(folder);
        arm(&mut app);
        let mut screen = Screen::of(&mut app);
        drag_the_x_arrow(&mut app, 40.0);
        let meshed = screen.draws(&mut app, "a folder's move");
        assert_eq!(meshed.contains(&ball), full, "a folder's move, refused {full}: {meshed:?}");
        app.disarm_gizmo(false);
        assert_eq!(app.status, "put the folder back where it was");
        let meshed = screen.draws(&mut app, "a folder put back");
        assert_eq!(meshed.contains(&ball), full, "a folder put back, refused {full}: {meshed:?}");
    }
}

/// A folder moved and put back: every body in it is drawn where it is.
#[test]
fn a_folder_moved_and_put_back_is_drawn_where_it_is() {
    for combines in [false, true] {
        let (mut app, ball) = ball(true);
        update(&mut app, Message::Outliner(OutlinerMessage::PrimitiveAdded(PrimitiveKind::Cube)));
        let cube = app.doc.active();
        let (folder, _) = app.doc.group(ball, "Pair").expect("room for a folder");
        app.doc.move_to_folder(cube, Some(folder)).expect("moved");
        if combines {
            update(&mut app, Message::Boolean(BooleanMessage::Combine(folder)));
        }
        app.group_gizmo.folder_in_hand = Some(folder);
        update(&mut app, Message::View(ViewMessage::FramedOnActive));
        arm(&mut app);
        let mut screen = Screen::of(&mut app);
        // Further than a brick, so that none it left is one it comes back to.
        drag_the_x_arrow(&mut app, 400.0);
        assert!(screen.draws(&mut app, "a folder's move").is_superset(&[ball, cube].into()));
        app.disarm_gizmo(false);
        assert_eq!(app.status, "put the folder back where it was");
        assert!(screen.draws(&mut app, "a folder put back").is_superset(&[ball, cube].into()));
    }
}

/// A delete that leaves nothing to mesh is told all the same: the totals no
/// longer count the body.
#[test]
fn the_totals_are_taken_again_when_a_body_goes() {
    let (mut app, _) = ball(false);
    let alone = app.doc_stats.dense_bricks;
    update(&mut app, Message::Outliner(OutlinerMessage::PrimitiveAdded(PrimitiveKind::Cube)));
    assert!(app.doc_stats.dense_bricks > alone);
    update(&mut app, Message::Outliner(OutlinerMessage::Deleted));
    assert_eq!(app.doc_stats.dense_bricks, alone);
}

/// One thing done to the document.
#[derive(Debug, Clone, Copy)]
enum Step {
    Add(PrimitiveKind),
    Select(usize),
    Mask,
    Merge,
    SplitLoose,
    SplitMasked,
    Part,
    /// Of the arm [`an_arm`] gives the ball.
    Ring,
    Delete,
    Combine(BoolOp),
    /// The operation of the row in hand, the next one.
    Op,
    Eye,
    Ungroup,
    /// A shape dragged out on the model, and left there to be joined.
    SetDown,
    /// What was set down joined, its brush put away.
    PutAway,
    Bake,
    Stroke,
    Move(f32),
    Turn(f32),
    Creases,
    /// The whole model at this many times the voxel, up to twice the voxel it
    /// began with and down to half.
    Resample(f32),
    /// The working size, this many times the body in hand's.
    Resize(f32),
    /// The whole model a quarter turn over.
    Over,
    Undo,
    Redo,
}

fn take(app: &mut Hani, step: Step) {
    match step {
        Step::Add(kind) => update(app, Message::Outliner(OutlinerMessage::PrimitiveAdded(kind))),
        Step::Select(which) => {
            let bodies: Vec<NodeId> = app.doc.bodies().map(|(id, _)| id).collect();
            update(app, Message::Outliner(OutlinerMessage::Selected(bodies[which % bodies.len()])));
        }
        Step::Mask => mask_a_half(app),
        Step::Merge => {
            update(app, Message::Outliner(OutlinerMessage::MergedDown));
            update(app, Message::Outliner(OutlinerMessage::MergeConfirmed));
            land_what_was_begun(app);
        }
        Step::SplitLoose => {
            split_into_parts(app);
        }
        Step::SplitMasked => split_the_mask_off(app),
        Step::Part => part_through_the_middle(app),
        Step::Ring => {
            let disc = hani_core::sever::Disc::round(Vec3::X * 10.0, Vec3::X, 4.0);
            let body = app.doc.active();
            set_proposal(app, body, &disc);
            update(app, Message::Ring(crate::app::RingMessage::Split));
            land_what_was_begun(app);
        }
        Step::Delete => {
            update(app, Message::Outliner(OutlinerMessage::Deleted));
            update(app, Message::Outliner(OutlinerMessage::DeleteConfirmed));
        }
        Step::Combine(op) => update(app, Message::Boolean(BooleanMessage::WithBelow(op))),
        Step::Op => update(app, Message::Boolean(BooleanMessage::Op(app.doc.active()))),
        Step::Eye => update(app, Message::Outliner(OutlinerMessage::ActiveVisibilityToggled)),
        Step::Ungroup => update(app, Message::Outliner(OutlinerMessage::Ungrouped)),
        Step::SetDown => {
            let ball = super::adding::Insert::Shape(hani_core::solid::Form::Ball);
            update(app, Message::Add(AddMessage::Chosen(Some(ball))));
            let (button, from, size) = (PointerButton::Left, centre_of_viewport(), SIZE);
            let position = from + iced::Vector::new(12.0, 0.0);
            update(app, Message::Pointer(PointerEvent::Pressed { button, position: from, size }));
            update(app, Message::Pointer(PointerEvent::Moved { position, size }));
            update(app, Message::Pointer(PointerEvent::Released { button }));
        }
        Step::PutAway => update(app, Message::Add(AddMessage::Chosen(None))),
        Step::Bake => update(app, Message::Boolean(BooleanMessage::Bake)),
        Step::Stroke => {
            let (button, position, size) = (PointerButton::Left, centre_of_viewport(), SIZE);
            update(app, Message::Pointer(PointerEvent::Pressed { button, position, size }));
            update(app, Message::Pointer(PointerEvent::Released { button }));
        }
        // In view first, and with the arrows put away after, so that the
        // whole of it is one entry of the history.
        Step::Move(pixels) => with_the_gizmo(app, |app| drag_the_x_arrow(app, pixels)),
        Step::Turn(degrees) => with_the_gizmo(app, |app| turn_a_ring(app, degrees.to_radians())),
        Step::Creases => update(app, Message::View(ViewMessage::CavityToggled)),
        Step::Resample(times) => {
            let voxel_size = app.doc.voxel_size() * times;
            if (0.12..1.1).contains(&voxel_size) {
                update(app, Message::Size(SizeMessage::Resample(voxel_size)));
                land_what_was_begun(app);
            }
        }
        Step::Resize(times) => {
            let bounds = app.doc.active_volume().surface_bounds();
            if let Some((low, high)) = bounds {
                let longest = (high - low).max_element() * times;
                update(app, Message::Size(SizeMessage::Longest(longest)));
            }
        }
        Step::Over => {
            use hani_core::{AxisRotation, Facing};
            app.orient(AxisRotation::taking(Facing::Front, Facing::Up));
            app.publish_visibility();
        }
        Step::Undo => update(app, Message::Undo),
        Step::Redo => update(app, Message::Redo),
    }
}

fn with_the_gizmo(app: &mut Hani, does: impl FnOnce(&mut Hani)) {
    update(app, Message::View(ViewMessage::FramedOnActive));
    update(app, Message::ToolChanged(Tool::Transform));
    if app.gizmo.is_some() {
        does(app);
    }
    update(app, Message::ToolChanged(Tool::Sculpt));
}

/// A body added, cut up and merged, each undone and done again, at a new
/// working size too, drawn after every one: the steps the property below may
/// not come to in a run.
#[test]
fn every_way_a_body_goes_is_drawn_and_undone_and_done_again() {
    for creases in [false, true] {
        for way in [
            Step::Merge,
            Step::SplitMasked,
            Step::Part,
            Step::Delete,
            Step::Combine(BoolOp::Cut),
            Step::SetDown,
            Step::PutAway,
            Step::Ungroup,
            Step::Bake,
            Step::SplitLoose,
            Step::Ring,
        ] {
            let (mut app, _) = ball(creases);
            take(&mut app, Step::Add(PrimitiveKind::Cube));
            match way {
                Step::Merge
                | Step::Combine(_)
                | Step::Bake
                | Step::Ungroup
                | Step::SetDown
                | Step::PutAway => take(&mut app, Step::Select(0)),
                Step::SplitMasked => take(&mut app, Step::Mask),
                Step::Ring => an_arm(&mut app),
                _ => {}
            }
            if matches!(way, Step::Bake | Step::Ungroup) {
                take(&mut app, Step::Combine(BoolOp::Add));
            }
            if matches!(way, Step::PutAway) {
                take(&mut app, Step::SetDown);
            }
            if matches!(way, Step::SplitLoose) {
                loose_part(&mut app);
            }
            let mut screen = Screen::of(&mut app);
            let rows = app.doc.nodes().len();
            take(&mut app, way);
            assert_ne!(app.doc.nodes().len(), rows, "{way:?} did nothing: {}", app.status);
            screen.draws(&mut app, &format!("{way:?}"));
            // With a new working size between them (issue 769).
            let sized = [Step::Resize(0.5), Step::Redo, Step::Resize(1.5), Step::Undo];
            for again in [Step::Undo, Step::Redo, Step::Undo].into_iter().chain(sized) {
                take(&mut app, again);
                screen.draws(&mut app, &format!("{again:?} of {way:?}"));
            }
            assert_eq!(app.doc.nodes().len(), rows);
        }
    }
}

/// A shape set down on a body, and one of its rows sculpted: what a folder
/// shows of the body and nothing else is drawn with the body's meshes.
#[test]
fn a_shape_set_down_is_drawn_with_the_meshes_the_body_has() {
    for creases in [false, true] {
        let (mut app, body) = ball_of(LARGE, creases);
        let had = app.doc.volume(body).expect("the ball").brick_coords().count();
        let mut screen = Screen::of(&mut app);
        take(&mut app, Step::SetDown);
        let folder = app.doc.parent_of(body).expect("it was set down");

        let (mut made, mut handed_on) = (0, 0);
        app.shared.drain_queue_for_tests(|key, with| match with {
            Ok(mesh) => made += usize::from(key.body == folder && !mesh.is_empty()),
            Err(row) => {
                assert_eq!((key.body, row), (folder, body));
                handed_on += 1;
            }
        });
        assert!(handed_on > made && handed_on < had, "{handed_on} handed on, {made} made: {had}");

        // Drawn again from the start, since the queue was read above.
        screen.0 = meshed_whole(&app);
        take(&mut app, Step::Select(0));
        take(&mut app, Step::Undo);
        screen.draws(&mut app, "the undo");
        take(&mut app, Step::Redo);
        screen.draws(&mut app, "the redo");
        take(&mut app, Step::PutAway);
        screen.draws(&mut app, "the bake");
    }
}

/// The ball in hand, with an arm out of it along X to cut off.
fn an_arm(app: &mut Hani) {
    take(app, Step::Select(0));
    let volume = app.doc.active_volume_mut();
    let voxel = volume.voxel_size();
    volume.begin_stroke();
    volume.edit_box(Vec3::new(2.0, -4.0, -4.0), Vec3::new(18.0, 4.0, 4.0), |at, was| {
        let arm = ((at.x - 10.0).abs() - 6.0).max(Vec3::new(0.0, at.y, at.z).length() - 2.0);
        was.min(arm / voxel).clamp(hani_core::brick::INSIDE, hani_core::brick::OUTSIDE)
    });
    volume.end_stroke();
    app.remesh_dirty();
}

/// A ball of a voxel or two that touches nothing, in the body in hand.
fn loose_part(app: &mut Hani) {
    let volume = app.doc.active_volume_mut();
    let (_, high) = volume.world_bounds().expect("a body");
    let (at, voxel) = (high + Vec3::splat(4.0), volume.voxel_size());
    volume.begin_stroke();
    volume.edit_box(at - Vec3::splat(4.0), at + Vec3::splat(4.0), |place, was| {
        was.min((place.distance(at) - 2.0) / voxel)
            .clamp(hani_core::brick::INSIDE, hani_core::brick::OUTSIDE)
    });
    volume.end_stroke();
    app.remesh_dirty();
}

fn any_step() -> impl Strategy<Value = Step> {
    prop_oneof![
        2 => prop::sample::select(PrimitiveKind::ALL.to_vec()).prop_map(Step::Add),
        2 => (0usize..4).prop_map(Step::Select),
        1 => Just(Step::Mask),
        2 => Just(Step::Merge),
        1 => Just(Step::SplitLoose),
        2 => Just(Step::SplitMasked),
        2 => Just(Step::Part),
        2 => Just(Step::Delete),
        1 => prop::sample::select(vec![BoolOp::Add, BoolOp::Cut, BoolOp::Keep])
            .prop_map(Step::Combine),
        2 => Just(Step::SetDown),
        1 => Just(Step::PutAway),
        1 => Just(Step::Op),
        1 => Just(Step::Eye),
        1 => Just(Step::Ungroup),
        1 => Just(Step::Bake),
        2 => Just(Step::Stroke),
        1 => prop::sample::select(vec![-60.0, 25.0, 90.0]).prop_map(Step::Move),
        1 => prop::sample::select(vec![20.0, 90.0]).prop_map(Step::Turn),
        1 => Just(Step::Creases),
        2 => prop::sample::select(vec![0.5, 2.0]).prop_map(Step::Resample),
        2 => prop::sample::select(vec![0.5, 1.5]).prop_map(Step::Resize),
        1 => Just(Step::Over),
        5 => Just(Step::Undo),
        3 => Just(Step::Redo),
    ]
}

/// A shape set down on the ball and not joined yet, and then the whole model
/// rewritten: what the folder shows is of the model as it is, where the two
/// meet too.
#[test]
fn a_folder_is_drawn_as_it_is_when_the_whole_model_is_rewritten() {
    let ways = [Step::Resample(0.5), Step::Resample(2.0), Step::Resize(1.5), Step::Over];
    for way in ways {
        for creases in [false, true] {
            let (mut app, _) = ball(creases);
            take(&mut app, Step::SetDown);
            assert!(app.doc.has_booleans(), "nothing combines: {}", app.status);
            let mut screen = Screen::of(&mut app);
            let before = meshed_whole(&app);
            take(&mut app, way);
            assert!(meshed_whole(&app) != before, "{way:?} did nothing: {}", app.status);
            screen.draws(&mut app, &format!("{way:?}, creases {creases}"));
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 12, ..ProptestConfig::default() })]

    /// **What is marked, meshed alone, gives the picture that everything
    /// meshed again gives**, after any of these in any order, whether a frame
    /// is drawn after each or only after several.
    #[test]
    fn what_is_marked_is_the_picture_of_everything(
        steps in prop::collection::vec((any_step(), prop::bool::weighted(0.7)), 1..14),
        creases in any::<bool>(),
        radius in prop::sample::select(vec![6.0, LARGE]),
    ) {
        let (mut app, _) = ball_of(radius, creases);
        take(&mut app, Step::Add(PrimitiveKind::Cube));
        let mut screen = Screen::of(&mut app);
        for (at, (step, drawn)) in steps.iter().enumerate() {
            take(&mut app, *step);
            if *drawn || at + 1 == steps.len() {
                screen.draws(&mut app, &format!("step {at}, {step:?}"));
            }
        }
    }
}
