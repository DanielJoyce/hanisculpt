// SPDX-License-Identifier: AGPL-3.0-only

//! The fold and the bake of combining folders, from the review of pull
//! request 246: soft rows among others, nested folders, a refresh against
//! a rebuild, one thread against many, and what the bake's distances move.

use glam::{IVec3, Vec3};

use super::*;
use crate::brick::{INSIDE, OUTSIDE};

fn ball_on(voxel: f32, centre: Vec3, radius: f32) -> Volume {
    let mut volume = Volume::new(voxel);
    let reach = Vec3::splat(radius + 2.0);
    volume.edit_box(centre - reach, centre + reach, move |position, _| {
        ((position.distance(centre) - radius) / voxel).clamp(INSIDE, OUTSIDE)
    });
    volume
}

fn refresh(doc: &mut Document) {
    let mut dirty = Vec::new();
    doc.take_dirty(&mut dirty);
}

/// A folder of `base` and `rows`, each (volume, op, blend halves).
fn folder_of(base: Volume, rows: Vec<(Volume, BoolOp, u8)>) -> (Document, NodeId, Vec<NodeId>) {
    let mut doc = Document::from_volume(base);
    let first = doc.active();
    let mut ids = vec![first];
    for (index, (volume, _, _)) in rows.iter().enumerate() {
        let id = doc.insert_body(index + 1, 0, format!("R{index}"), volume.shape_only());
        ids.push(id);
    }
    let (folder, _) = doc.group(first, "Group").expect("room");
    for id in &ids[1..] {
        doc.move_to_folder(*id, Some(folder)).expect("moved");
    }
    doc.set_bool_state(folder, BoolState { combines: true, op: BoolOp::Add, blend: 0 });
    for (id, (_, op, blend)) in ids[1..].iter().zip(&rows) {
        doc.set_bool_state(*id, BoolState { combines: false, op: *op, blend: *blend });
    }
    refresh(&mut doc);
    (doc, folder, ids)
}

fn every_voxel(lo: IVec3, hi: IVec3) -> impl Iterator<Item = IVec3> {
    (lo.z..=hi.z).flat_map(move |z| {
        (lo.y..=hi.y).flat_map(move |y| (lo.x..=hi.x).map(move |x| IVec3::new(x, y, z)))
    })
}

/// What the folder shows against what the bake leaves, over a box: how
/// many voxels differ at all, how many in sign, and by how much at most.
fn shown_against_baked(doc: &mut Document, folder: NodeId, base: NodeId) -> (usize, usize, f32) {
    let (lo, hi) = (IVec3::splat(-24), IVec3::splat(24));
    let shown: Vec<f32> = every_voxel(lo, hi)
        .map(|v| doc.boolean_result(folder).expect("a result").sample_voxel(v))
        .collect();
    doc.bake_boolean(folder).expect("baked");
    let baked = doc.volume(base).expect("the body");
    let (mut differ, mut sign, mut most) = (0, 0, 0.0f32);
    for (v, shown) in every_voxel(lo, hi).zip(&shown) {
        let now = baked.sample_voxel(v);
        differ += usize::from(now.to_bits() != shown.to_bits());
        sign += usize::from((now < 0.0) != (*shown < 0.0));
        most = most.max((now - shown).abs());
    }
    (differ, sign, most)
}

/// A folder of four rows of mixed operations and softness, crossing each
/// other: the bake has the folder's surface, every voxel on the side the
/// folder showed it; with every join hard, every voxel to the bit.
#[test]
fn four_rows_mixed_are_baked_as_shown() {
    let voxel = 0.5;
    let configs: [[(BoolOp, u8); 3]; 5] = [
        [(BoolOp::Add, 6), (BoolOp::Cut, 3), (BoolOp::Add, 0)],
        [(BoolOp::Cut, 6), (BoolOp::Add, 6), (BoolOp::Keep, 4)],
        [(BoolOp::Add, 0), (BoolOp::Add, 6), (BoolOp::Cut, 6)],
        [(BoolOp::Keep, 6), (BoolOp::Cut, 1), (BoolOp::Add, 5)],
        [(BoolOp::Add, 0), (BoolOp::Cut, 0), (BoolOp::Keep, 0)],
    ];
    for config in configs {
        let rows = vec![
            (ball_on(voxel, Vec3::new(5.0, 0.4, -0.3), 2.5), config[0].0, config[0].1),
            (ball_on(voxel, Vec3::new(2.0, 3.1, 0.7), 2.0), config[1].0, config[1].1),
            (ball_on(voxel, Vec3::new(3.6, 1.6, 2.2), 1.7), config[2].0, config[2].1),
        ];
        let (mut doc, folder, ids) = folder_of(ball_on(voxel, Vec3::ZERO, 4.0), rows);
        let (differ, sign, most) = shown_against_baked(&mut doc, folder, ids[0]);
        eprintln!("{config:?}: {differ} voxels differ shown and baked, {sign} in sign, by {most}");
        assert_eq!(sign, 0, "{config:?}");
        if config.iter().all(|(_, blend)| *blend == 0) {
            assert_eq!(differ, 0, "{config:?}");
        }
    }
}

/// A nested combining folder is baked as it is shown: cut or added by its
/// own row, softly or not. It was baked by the row of its base, an add,
/// whatever the folder's row said.
#[test]
fn a_nested_folder_is_baked_as_its_row_joins_it() {
    for (op, outer_blend, inner_blend) in [
        (BoolOp::Cut, 6, 4),
        (BoolOp::Cut, 0, 0),
        (BoolOp::Keep, 0, 0),
        (BoolOp::Add, 6, 4),
        (BoolOp::Add, 0, 4),
        (BoolOp::Add, 6, 0),
    ] {
        let voxel = 0.5;
        let mut doc = Document::from_volume(ball_on(voxel, Vec3::ZERO, 4.0));
        let a = doc.active();
        let b = doc.insert_body(1, 0, "B", ball_on(voxel, Vec3::new(4.5, 0.4, -0.3), 2.0));
        let c = doc.insert_body(2, 0, "C", ball_on(voxel, Vec3::new(5.0, 2.0, 0.3), 1.5));
        let (outer, _) = doc.group(a, "Outer").expect("room");
        doc.move_to_folder(b, Some(outer)).expect("moved");
        let (inner, _) = doc.group(b, "Inner").expect("room");
        doc.move_to_folder(c, Some(inner)).expect("moved");
        doc.set_bool_state(outer, BoolState { combines: true, op: BoolOp::Add, blend: 0 });
        doc.set_bool_state(inner, BoolState { combines: true, op, blend: outer_blend });
        doc.set_bool_state(c, BoolState { combines: false, op: BoolOp::Add, blend: inner_blend });
        refresh(&mut doc);
        assert_eq!(doc.operands(outer).len(), 2);
        let (differ, sign, most) = shown_against_baked(&mut doc, outer, a);
        eprintln!(
            "nested {op:?} outer soft {outer_blend} inner soft {inner_blend}: {differ} voxels \
             differ, {sign} in sign, by {most}"
        );
        assert_eq!(sign, 0, "{op:?} {outer_blend} {inner_blend}");
        if outer_blend == 0 && inner_blend == 0 {
            assert_eq!(differ, 0, "{op:?}");
        }
    }
}

/// Two soft rows and a cut; the base changed near a brick face, rows moved
/// and a cutter taken away: each refreshed is what building again gives,
/// to the bit.
#[test]
fn a_refresh_is_a_rebuild() {
    let voxel = 0.5;
    let rows = vec![
        (ball_on(voxel, Vec3::new(16.6, 3.4, 2.7), 2.5), BoolOp::Add, 6),
        (ball_on(voxel, Vec3::new(14.0, 6.5, 3.0), 2.0), BoolOp::Cut, 6),
        (ball_on(voxel, Vec3::new(13.0, 1.0, 5.5), 1.8), BoolOp::Add, 5),
    ];
    let (mut doc, folder, ids) = folder_of(ball_on(voxel, Vec3::new(11.0, 3.0, 3.0), 4.0), rows);
    let lo = IVec3::splat(-8);
    let hi = IVec3::splat(56);
    let compare = |doc: &mut Document, what: &str| {
        let refreshed: Vec<u32> = every_voxel(lo, hi)
            .map(|v| doc.boolean_result(folder).expect("r").sample_voxel(v).to_bits())
            .collect();
        let state = doc.bool_state(folder);
        doc.set_bool_state(folder, BoolState { combines: false, ..state });
        refresh(doc);
        doc.set_bool_state(folder, state);
        refresh(doc);
        let differ = every_voxel(lo, hi)
            .zip(&refreshed)
            .filter(|(v, r)| {
                doc.boolean_result(folder).expect("r").sample_voxel(*v).to_bits() != **r
            })
            .count();
        assert_eq!(differ, 0, "{what}");
    };
    // A row put somewhere else: its bricks where it was are changed too,
    // as the gizmo's release marks them.
    let replace = |doc: &mut Document, id: NodeId, mut volume: Volume| {
        let was: Vec<BrickCoord> = doc.volume(id).expect("a row").brick_coords().collect();
        for coord in was {
            volume.mark_dirty(coord);
        }
        doc.replace_volume(id, volume);
    };
    doc.volume_mut(ids[0]).expect("A").edit_box(
        Vec3::new(13.5, 4.5, 1.5),
        Vec3::new(15.0, 6.5, 4.0),
        |_, before| before.min(-1.0),
    );
    refresh(&mut doc);
    compare(&mut doc, "base edited");
    replace(&mut doc, ids[1], ball_on(voxel, Vec3::new(16.1, 3.4, 2.7), 2.5));
    refresh(&mut doc);
    compare(&mut doc, "first row moved");
    replace(&mut doc, ids[3], ball_on(voxel, Vec3::new(15.8, 1.0, 5.5), 1.8));
    refresh(&mut doc);
    compare(&mut doc, "last row moved");
    replace(&mut doc, ids[2], ball_on(voxel, Vec3::new(40.0, 40.0, 40.0), 2.0));
    refresh(&mut doc);
    compare(&mut doc, "cutter moved away");
}

/// One thread and many give the same bits, shown and baked.
#[test]
fn one_thread_is_many() {
    let voxel = 0.5;
    let build = || {
        let rows = vec![
            (ball_on(voxel, Vec3::new(5.0, 0.4, -0.3), 2.5), BoolOp::Add, 6),
            (ball_on(voxel, Vec3::new(2.0, 3.1, 0.7), 2.0), BoolOp::Cut, 5),
        ];
        let (doc, folder, ids) = folder_of(ball_on(voxel, Vec3::ZERO, 4.0), rows);
        let shown: Vec<u32> = every_voxel(IVec3::splat(-24), IVec3::splat(24))
            .map(|v| doc.boolean_result(folder).expect("r").sample_voxel(v).to_bits())
            .collect();
        let mut doc = doc;
        doc.bake_boolean(folder).expect("baked");
        let baked: Vec<u32> = every_voxel(IVec3::splat(-24), IVec3::splat(24))
            .map(|v| doc.volume(ids[0]).expect("b").sample_voxel(v).to_bits())
            .collect();
        (shown, baked)
    };
    let many = build();
    let one = rayon::ThreadPoolBuilder::new().num_threads(1).build().expect("pool").install(build);
    assert!(many == one, "one thread differs from many");
    assert!(build() == many, "a second run differs");
}

/// How many voxels hold a value within half a voxel of nought with no
/// change of sign among their six neighbours: a surface the field says is
/// near and is not. A distance that small always has a neighbour across.
fn ghosts(value: &dyn Fn(IVec3) -> f32, lo: IVec3, hi: IVec3) -> usize {
    every_voxel(lo, hi)
        .filter(|voxel| {
            let here = value(*voxel);
            here.abs() < 0.5
                && [IVec3::X, IVec3::Y, IVec3::Z, -IVec3::X, -IVec3::Y, -IVec3::Z]
                    .iter()
                    .all(|step| (value(*voxel + *step) < 0.0) == (here < 0.0))
        })
        .count()
}

/// A soft join, baked, is a distance again round the join, and the bake
/// has the surface the folder showed: no voxel changes sign. Printed for
/// the pull request: how far the crossing on a cell's edge, which is where
/// the mesher puts the surface, moves between the folder and the bake, for
/// each operation; how many voxels say a surface is near where none is,
/// before and after; and, the same fields shifted against the bricks, how
/// far the bake's values differ.
#[test]
fn the_bake_puts_back_distances() {
    let voxel = 0.5;
    let along = Vec3::new(1.0, 0.31, -0.17).normalize();
    let (lo, hi) = (IVec3::splat(-4), IVec3::splat(36));
    for op in BoolOp::ALL {
        for gap in [-2.0f32, -0.5, 0.7, 2.0] {
            let centre = Vec3::splat(7.9);
            let other = centre + along * (3.0 + 2.0 + gap * voxel);
            let (mut doc, folder, ids) =
                folder_of(ball_on(voxel, centre, 3.0), vec![(ball_on(voxel, other, 2.0), op, 6)]);
            let shown = doc.boolean_result(folder).expect("a result").shape_only();
            doc.bake_boolean(folder).expect("baked");
            let baked = doc.volume(ids[0]).expect("the body");
            let (mut sign, mut most, mut edges) = (0, 0.0f32, 0);
            for v in every_voxel(lo, hi) {
                let (p, q) = (shown.sample_voxel(v), baked.sample_voxel(v));
                sign += usize::from((p < 0.0) != (q < 0.0));
                for step in [IVec3::X, IVec3::Y, IVec3::Z] {
                    let (p2, q2) = (shown.sample_voxel(v + step), baked.sample_voxel(v + step));
                    if (p < 0.0) != (p2 < 0.0) {
                        edges += 1;
                        most = most.max((p / (p - p2) - q / (q - q2)).abs());
                    }
                }
            }
            let before = ghosts(&|v| shown.sample_voxel(v), lo, hi);
            let after = ghosts(&|v| baked.sample_voxel(v), lo, hi);
            eprintln!(
                "{op:?} gap {gap}: {sign} voxels change sign; over {edges} edges the crossing \
                 moved up to {most:.3} voxel; ghosts {before} shown, {after} baked"
            );
            assert_eq!(sign, 0, "{op:?} gap {gap}");
            assert!(after <= before, "{op:?} gap {gap}: {before} then {after}");
        }
    }
    // The same fields shifted a whole number of voxels against the bricks.
    let field = |centre: Vec3, radius: f32, shift: IVec3| {
        let mut volume = Volume::new(voxel);
        let reach = Vec3::splat(radius + 2.0);
        let shifted = centre + shift.as_vec3() * voxel;
        volume.edit_box(shifted - reach, shifted + reach, move |position, _| {
            let v = (position / voxel).round().as_ivec3() - shift;
            let p = v.as_vec3() * voxel;
            ((p.distance(centre) - radius) / voxel).clamp(INSIDE, OUTSIDE)
        });
        volume
    };
    let baked = |shift: IVec3, op: BoolOp| {
        let (mut doc, folder, ids) = folder_of(
            field(Vec3::new(12.0, 12.0, 12.0), 4.0, shift),
            vec![(field(Vec3::new(17.0, 12.4, 11.7), 2.5, shift), op, 6)],
        );
        doc.bake_boolean(folder).expect("baked");
        let body = doc.volume(ids[0]).expect("the body");
        every_voxel(IVec3::splat(4), IVec3::splat(48))
            .map(|v| body.sample_voxel(v + shift))
            .collect::<Vec<f32>>()
    };
    for op in BoolOp::ALL {
        let reference = baked(IVec3::ZERO, op);
        for shift in [IVec3::new(1, 0, 0), IVec3::new(5, 2, 0), IVec3::new(7, 7, 7)] {
            let other = baked(shift, op);
            let (mut differ, mut sign, mut most) = (0, 0, 0.0f32);
            for (a, b) in reference.iter().zip(&other) {
                differ += usize::from(a.to_bits() != b.to_bits());
                sign += usize::from((*a < 0.0) != (*b < 0.0));
                most = most.max((a - b).abs());
            }
            eprintln!("{op:?} shifted {shift}: {differ} voxels differ, {sign} in sign, by {most}");
            assert_eq!(sign, 0);
        }
    }
}
