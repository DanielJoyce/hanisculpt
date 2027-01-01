// SPDX-License-Identifier: AGPL-3.0-only

//! The fold and the bake of combining folders, from the review of pull
//! request 246: soft rows among others, nested folders, a refresh against
//! a rebuild, one thread against many, and the bake against what the
//! folder showed, which is the same to the bit.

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

/// A folder's rows under its base: each a shape, how it joins, and how
/// softly, in half voxels.
pub(super) type Rows = Vec<(Volume, BoolOp, u8)>;

pub(super) fn folder_of(base: Volume, rows: Rows) -> (Document, NodeId, Vec<NodeId>) {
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
/// many voxels differ at all, to the bit.
fn shown_against_baked(doc: &mut Document, folder: NodeId, base: NodeId) -> usize {
    let (lo, hi) = (IVec3::splat(-24), IVec3::splat(24));
    let shown: Vec<u32> = every_voxel(lo, hi)
        .map(|v| doc.boolean_result(folder).expect("a result").sample_voxel(v).to_bits())
        .collect();
    doc.bake_boolean(folder).expect("baked");
    let baked = doc.volume(base).expect("the body");
    every_voxel(lo, hi)
        .zip(&shown)
        .filter(|(v, shown)| baked.sample_voxel(*v).to_bits() != **shown)
        .count()
}

/// A folder of four rows of mixed operations and softness, crossing each
/// other, is baked as it is shown, to the bit.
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
        assert_eq!(shown_against_baked(&mut doc, folder, ids[0]), 0, "{config:?}");
    }
}

/// A nested combining folder is baked as it is shown, to the bit: cut or
/// added by its own row, softly or not. It was baked by the row of its
/// base, an add, whatever the folder's row said.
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
        let differ = shown_against_baked(&mut doc, outer, a);
        assert_eq!(differ, 0, "nested {op:?} outer soft {outer_blend} inner soft {inner_blend}");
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
        volume.mark_where_it_was(doc.volume(id).expect("a row").brick_coords());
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

/// A soft join is baked as the folder showed it, to the bit, at every
/// width: two balls from crossing two voxels deep to two apart, added, cut
/// and kept, hard, by one voxel and by three. Its values beside the crease
/// are the smooth minimum's, not distances; printed for the pull request,
/// the ghosts that leaves (the same shown and baked), against the hard
/// join's.
#[test]
fn a_soft_join_is_baked_as_shown() {
    let voxel = 0.5;
    let along = Vec3::new(1.0, 0.31, -0.17).normalize();
    let (lo, hi) = (IVec3::splat(-4), IVec3::splat(36));
    let mut totals = [0usize; 3];
    for op in BoolOp::ALL {
        for gap in [-2.0f32, -0.5, 0.0, 0.3, 0.7, 1.0, 2.0] {
            let centre = Vec3::splat(7.9);
            let other = centre + along * (3.0 + 2.0 + gap * voxel);
            for (at, blend) in [0u8, 2, 6].into_iter().enumerate() {
                let (mut doc, folder, ids) = folder_of(
                    ball_on(voxel, centre, 3.0),
                    vec![(ball_on(voxel, other, 2.0), op, blend)],
                );
                let shown = doc.boolean_result(folder).expect("a result").shape_only();
                doc.bake_boolean(folder).expect("baked");
                let baked = doc.volume(ids[0]).expect("the body");
                let differ = every_voxel(lo, hi)
                    .filter(|v| {
                        shown.sample_voxel(*v).to_bits() != baked.sample_voxel(*v).to_bits()
                    })
                    .count();
                assert_eq!(differ, 0, "{op:?} gap {gap} soft {blend}: baked otherwise than shown");
                totals[at] += ghosts(&|v| baked.sample_voxel(v), lo, hi);
            }
        }
    }
    eprintln!(
        "ghosts over add, cut and keep at seven gaps: {} hard, {} by one voxel, {} by three",
        totals[0], totals[1], totals[2]
    );
}

/// Where the bricks fall does not change a bake: the same fields shifted
/// a whole number of voxels against them bake to the same values.
#[test]
fn a_bake_does_not_depend_on_where_the_bricks_fall() {
    let voxel = 0.5;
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
            .map(|v| body.sample_voxel(v + shift).to_bits())
            .collect::<Vec<u32>>()
    };
    for op in BoolOp::ALL {
        let reference = baked(IVec3::ZERO, op);
        for shift in [IVec3::new(1, 0, 0), IVec3::new(5, 2, 0), IVec3::new(7, 7, 7)] {
            assert!(baked(shift, op) == reference, "{op:?} shifted {shift}");
        }
    }
}

/// The shapes the second review of pull request 246 found a solve at the
/// bake moving the surface on, and the third its normals: a soft cut
/// leaving a wall a third of a voxel to two voxels thick, a soft keep
/// leaving a sliver, a soft add across a thin wall, a soft add and then a
/// HARD cut through where it softened, and a nested soft folder added hard
/// under a body's surface. Each is baked as it is shown, to the bit: the base
/// is masked, so that the crumbs of the thin walls stay (`crumb_tests.rs`).
#[test]
fn the_reviews_shapes_are_baked_as_shown() {
    let voxel = 0.5;
    let cases: Vec<(&str, Rows)> = vec![
        (
            "cut to a thin wall",
            vec![(ball_on(voxel, Vec3::new(0.4, 0.1, 0.0), 3.5), BoolOp::Cut, 6)],
        ),
        (
            "cut to a thin wall, soft 2",
            vec![(ball_on(voxel, Vec3::new(0.4, 0.1, 0.0), 3.5), BoolOp::Cut, 2)],
        ),
        ("keep a sliver", vec![(ball_on(voxel, Vec3::new(7.6, 0.1, 0.0), 3.8), BoolOp::Keep, 6)]),
        (
            "add across a thin wall",
            vec![
                (ball_on(voxel, Vec3::new(0.4, 0.1, 0.0), 3.5), BoolOp::Cut, 0),
                (ball_on(voxel, Vec3::new(4.0, 0.3, 0.2), 1.5), BoolOp::Add, 6),
            ],
        ),
        (
            "cut a thin wall, then add across it softly",
            vec![
                (ball_on(voxel, Vec3::new(0.25, 0.1, 0.0), 3.6), BoolOp::Cut, 6),
                (ball_on(voxel, Vec3::new(-4.0, 0.3, 0.2), 1.2), BoolOp::Add, 6),
            ],
        ),
        (
            "a soft add, then a hard cut through it",
            vec![
                (ball_on(voxel, Vec3::new(5.0, 0.4, -0.3), 2.5), BoolOp::Add, 6),
                (ball_on(voxel, Vec3::new(4.6, 1.2, 0.3), 1.6), BoolOp::Cut, 0),
            ],
        ),
    ];
    for (name, rows) in cases {
        let mut base = ball_on(voxel, Vec3::ZERO, 4.0);
        crate::testing::mask_where(&mut base, |_| true);
        let (mut doc, folder, ids) = folder_of(base, rows);
        assert_eq!(shown_against_baked(&mut doc, folder, ids[0]), 0, "{name}");
    }
    // A nested soft folder added hard under a body that covers its crease.
    let mut doc = Document::from_volume(ball_on(voxel, Vec3::ZERO, 6.0));
    let a = doc.active();
    let b = doc.insert_body(1, 0, "B", ball_on(voxel, Vec3::new(4.4, 0.0, 0.1), 0.8));
    let c = doc.insert_body(2, 0, "C", ball_on(voxel, Vec3::new(4.4, 1.0, 0.0), 0.8));
    let (outer, _) = doc.group(a, "Outer").expect("room");
    doc.move_to_folder(b, Some(outer)).expect("moved");
    let (inner, _) = doc.group(b, "Inner").expect("room");
    doc.move_to_folder(c, Some(inner)).expect("moved");
    doc.set_bool_state(outer, BoolState { combines: true, op: BoolOp::Add, blend: 0 });
    doc.set_bool_state(inner, BoolState { combines: true, op: BoolOp::Add, blend: 0 });
    doc.set_bool_state(c, BoolState { combines: false, op: BoolOp::Add, blend: 6 });
    refresh(&mut doc);
    assert_eq!(shown_against_baked(&mut doc, outer, a), 0, "nested soft under hard");
}
