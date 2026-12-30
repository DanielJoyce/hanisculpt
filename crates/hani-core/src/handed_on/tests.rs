// SPDX-License-Identifier: AGPL-3.0-only

//! What a row's mesh is handed on for, on two bodies apart in one folder. That
//! what is drawn is what meshing afresh gives, over a session, is the
//! application's (`app/let_go_tests.rs`).

use glam::Vec3;

use super::*;
use crate::combine::BoolState;
use crate::paint::Finish;
use crate::paint::layers::Blend;
use crate::testing::mesh_bytes;
use crate::{BrickMesh, MeshScratch, PrimitiveKind, primitive};

/// Two balls further apart than a brick, in a folder: painted over in stripes
/// of two voxels, the second added to the first.
fn apart() -> (Document, NodeId, [NodeId; 2]) {
    let ball = |x: f32, rgba: [u8; 4]| {
        let mut ball = primitive::build(PrimitiveKind::Sphere, 0.5, Vec3::X * x, 6.0);
        ball.edit_paint(IVec3::splat(-200), IVec3::splat(200), move |voxel, _, _, _| {
            let stripe = if (voxel.x + voxel.y) & 2 == 0 { 0 } else { 180 };
            [rgba[0], stripe, rgba[2], rgba[3]]
        });
        ball
    };
    let mut doc = Document::from_volume(ball(-36.0, [200, 0, 0, 255]));
    let first = doc.active();
    let second = doc.insert_body(1, 0, "Second", ball(36.0, [0, 0, 200, 90]));
    let (folder, _) = doc.group(first, "Pair").expect("room for a folder");
    doc.move_to_folder(second, Some(folder)).expect("moved");
    doc.set_bool_state(folder, BoolState { combines: true, ..BoolState::default() });
    (doc, folder, [first, second])
}

/// Which rows hand meshes on when everything is meshed, each of them the mesh
/// the result has when it is meshed itself, and how many surface bricks of the
/// result are left to mesh.
fn handed_on(doc: &mut Document) -> (Vec<NodeId>, usize) {
    let mut dirty = Vec::new();
    doc.mark_everything_dirty();
    doc.take_dirty(&mut dirty);
    let all = dirty.len();
    let handed = doc.take_handed_on(&mut dirty);
    assert_eq!(dirty.len() + handed.len(), all, "a brick is one or the other");
    let mesh = |work: &[(NodeId, BrickCoord)], cavity: bool| {
        let mut out = vec![BrickMesh::default(); work.len()];
        if cavity {
            doc.mesh_dirty_with_cavity(work, &mut out);
        } else {
            doc.mesh_dirty(work, &mut out);
        }
        out
    };
    for cavity in [false, true] {
        for HandedOn { folder, coord, row } in &handed {
            let [result, own] = &mesh(&[(*folder, *coord), (*row, *coord)], cavity)[..] else {
                unreachable!("two were asked for");
            };
            assert!(mesh_bytes(result) == mesh_bytes(own), "{coord:?} of {row:?}, {cavity}");
        }
    }
    dirty.retain(|(id, _)| doc.boolean_result(*id).is_some());
    let made = mesh(&dirty, false).iter().filter(|mesh| !mesh.is_empty()).count();
    let mut rows: Vec<NodeId> = handed.iter().map(|brick| brick.row).collect();
    rows.sort_unstable_by_key(|row| row.0);
    rows.dedup();
    (rows, made)
}

#[test]
fn a_row_that_nothing_reaches_hands_on_every_mesh_it_has() {
    let (mut doc, folder, [first, second]) = apart();
    assert_eq!(handed_on(&mut doc), (vec![first, second], 0));

    // Through a folder in the folder, combining or plain.
    let (inner, _) = doc.group(second, "Inner").expect("room for a folder");
    for combines in [false, true] {
        doc.set_bool_state(inner, BoolState { combines, ..BoolState::default() });
        assert_eq!(handed_on(&mut doc), (vec![first, second], 0), "inner combines: {combines}");
    }
    doc.set_bool_state(folder, BoolState::default());
    doc.set_bool_state(inner, BoolState::default());
    assert_eq!(handed_on(&mut doc), (Vec::new(), 0), "no folder combines");
}

/// The mesh of a brick reads the bricks round it: with one voxel at the face of
/// a brick changed in one of the two, the brick beside it, which both share,
/// is not drawn the same.
#[test]
fn a_brick_beside_one_that_differs_is_not_the_same() {
    let row = primitive::build(PrimitiveKind::Sphere, 0.5, Vec3::ZERO, 20.0);
    let mut result = row.shape_only();
    // On the surface, at the first voxel of the brick from x = 0 up.
    result.edit_voxels(IVec3::new(0, 0, 39), IVec3::new(0, 0, 39), |_, _, sdf| sdf + 1.0);
    let beside = BrickCoord(IVec3::new(-1, 0, 1));
    assert!(Brick::is_the_very(row.brick(beside), result.brick(beside)));
    assert!(!draws_the_same(&row, &result, beside));

    let mesh = |volume: &Volume, coord| {
        let mut out = BrickMesh::default();
        volume.mesh_brick(coord, &mut MeshScratch::default(), &mut out);
        mesh_bytes(&out)
    };
    assert!(mesh(&row, beside) != mesh(&result, beside), "the change does not show there");
    let same: Vec<BrickCoord> =
        row.brick_coords().filter(|coord| draws_the_same(&row, &result, *coord)).collect();
    assert!(!same.is_empty());
    for coord in same {
        assert!(mesh(&row, coord) == mesh(&result, coord), "{coord:?}");
    }
}

/// A result shows no mask: a row with one keeps its mesh to itself, and the
/// other's is handed on as before. It shows a finish, so a varnished row's
/// goes on, and the other's, which has none.
#[test]
fn a_masked_row_keeps_its_mesh_and_a_varnished_one_does_not() {
    let (mut doc, _, [first, second]) = apart();
    let volume = doc.volume_mut(first).expect("the first");
    volume.edit_mask(IVec3::splat(-200), IVec3::splat(200), |_, _, _| 90);
    let (rows, made) = handed_on(&mut doc);
    assert_eq!(rows, [second]);
    assert!(made > 0);

    let (mut doc, _, [first, second]) = apart();
    let volume = doc.volume_mut(first).expect("the first");
    volume.add_layer("Coat", Blend::Varnish);
    volume.edit_paint(IVec3::splat(-200), IVec3::splat(200), |_, _, _, _| Finish::Gloss.coat(255));
    let (rows, made) = handed_on(&mut doc);
    assert!(doc.volume(first).is_some_and(Volume::shows_a_finish), "no varnish was laid");
    assert_eq!((rows, made), (vec![first, second], 0));
}

/// A body copied where it stands holds the very same bricks. One that is
/// hidden, or cuts, is none of what is shown, whatever its paint.
#[test]
fn a_copy_that_is_not_shown_hands_nothing_on() {
    for hidden in [false, true] {
        let (mut doc, _, [first, second]) = apart();
        let copy = doc.volume(second).expect("the second").shape_only();
        // In the row before the second.
        let copy = doc.insert_body(2, 1, "Copy", copy);
        if hidden {
            let mut meta = doc.meta(copy).expect("the copy");
            meta.visible = false;
            doc.set_meta(&meta);
        } else {
            doc.set_bool_state(copy, BoolState { op: BoolOp::Cut, ..BoolState::default() });
        }
        assert_eq!(handed_on(&mut doc), (vec![first, second], 0), "hidden: {hidden}");
    }
}
