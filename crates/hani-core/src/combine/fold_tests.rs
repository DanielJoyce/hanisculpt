// SPDX-License-Identifier: AGPL-3.0-only

//! The fold and the bake of combining folders, from the review of pull
//! request 246: soft rows among others, nested folders, a refresh against
//! a rebuild, one thread against many, and measurements.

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

/// The maintainer's case at the insert brush's defaults: a body, a ball
/// already set into it (baked), and a second ball set down beside the
/// first, `gap` voxels off it, both at the default lift of 0.5 (half the
/// radius out), joined by the default 3 voxels. The two balls do not
/// touch. How much new solid appears between them, away from the body.
#[test]
#[ignore = "review measurement"]
fn review_neighbours_on_a_body_at_the_default_lift() {
    let voxel = 0.25;
    let big = 15.0;
    for radius_voxels in [4.0f32, 6.0, 8.0, 12.0, 16.0] {
        for gap in [1.0f32, 2.0] {
            let r = radius_voxels * voxel;
            let lift = 0.5;
            let out = big + r * lift;
            let dir1 = Vec3::new(0.02, 0.03, 1.0).normalize();
            // The second centre: same height, turned about y until the gap is right.
            let want = 2.0 * r + gap * voxel;
            let angle = 2.0 * (want / (2.0 * out)).asin();
            let dir2 = glam::Quat::from_axis_angle(dir1.cross(Vec3::Y).normalize(), angle) * dir1;
            let (c1, c2) = (dir1 * out, dir2 * out);
            assert!((c1.distance(c2) - want).abs() < 1e-4);
            // The body with the first ball set into it, baked with the default join.
            let (mut doc, folder, ids) = folder_of(
                ball_on(voxel, Vec3::ZERO, big),
                vec![(ball_on(voxel, c1, r), BoolOp::Add, 6)],
            );
            doc.bake_boolean(folder).expect("baked");
            let body = doc.volume(ids[0]).expect("body").shape_only();
            let second = ball_on(voxel, c2, r);
            let (doc, folder, _) =
                folder_of(body.shape_only(), vec![(second.shape_only(), BoolOp::Add, 6)]);
            let shown = doc.boolean_result(folder).expect("result");
            let lo = ((c1.min(c2) - Vec3::splat(r + 2.0)) / voxel).floor().as_ivec3();
            let hi = ((c1.max(c2) + Vec3::splat(r + 2.0)) / voxel).ceil().as_ivec3();
            let first_alone = ball_on(voxel, c1, r);
            let (mut bridged_new, mut bridged_old, mut off_new, mut off_old) = (0, 0, 0, 0);
            let (mut crease_new, mut crease_old) = (0, 0);
            for v in every_voxel(lo, hi) {
                let p = v.as_vec3() * voxel;
                let d1 = (p.distance(c1) - r) / voxel;
                let d2 = (p.distance(c2) - r) / voxel;
                let db = (p.length() - big) / voxel;
                // The second's crease with the body, on its far side from the first.
                if d2 < 4.0 && db.abs() < 4.0 && d1 > d2 + r / voxel {
                    let (a, b) = (body.sample_voxel(v), second.sample_voxel(v));
                    let hard = a.min(b);
                    crease_new += usize::from(hard >= 0.0 && shown.sample_voxel(v) < 0.0);
                    crease_old +=
                        usize::from(hard >= 0.0 && BoolOp::Add.apply_soft(a, b, 3.0, 1.0) < 0.0);
                }
            }
            let mut deepest_new = 0.0f32;
            for v in every_voxel(lo, hi) {
                let p = v.as_vec3() * voxel;
                // Between the two balls: within 1.5 voxels of both, and more
                // than a voxel off the body's own surface (outside it).
                let d1 = (p.distance(c1) - r) / voxel;
                let d2 = (p.distance(c2) - r) / voxel;
                let db = (p.length() - big) / voxel;
                if !(d1 > 0.0 && d2 > 0.0 && d1 < 1.5 + gap && d2 < 1.5 + gap && db > 1.0) {
                    continue;
                }
                let _ = &first_alone;
                let (a, b) = (body.sample_voxel(v), second.sample_voxel(v));
                let hard = a.min(b);
                let now = shown.sample_voxel(v);
                let old = BoolOp::Add.apply_soft(a, b, 3.0, 1.0);
                off_new += usize::from(now.to_bits() != hard.to_bits());
                off_old += usize::from(old.to_bits() != hard.to_bits());
                if hard >= 0.0 && now < 0.0 {
                    bridged_new += 1;
                    deepest_new = deepest_new.max(db);
                }
                bridged_old += usize::from(hard >= 0.0 && old < 0.0);
            }
            eprintln!(
                "ball radius {radius_voxels} voxels ({r} mm), gap {gap} voxel: between the two, \
                 off the hard join: old {off_old}, now {off_new}; voxels outside both turned \
                 solid (a bridge): old {bridged_old}, now {bridged_new}, the highest of them \
                 {deepest_new:.1} voxels off the body; the far crease with the body filled: \
                 old {crease_old}, now {crease_new}"
            );
        }
    }
}

/// Shown against baked for a folder of four rows, mixed operations and
/// softness, crossing each other.
#[test]
fn review_four_rows_mixed_shown_is_baked() {
    let voxel = 0.5;
    let configs: [[(BoolOp, u8); 3]; 4] = [
        [(BoolOp::Add, 6), (BoolOp::Cut, 3), (BoolOp::Add, 0)],
        [(BoolOp::Cut, 6), (BoolOp::Add, 6), (BoolOp::Keep, 4)],
        [(BoolOp::Add, 0), (BoolOp::Add, 6), (BoolOp::Cut, 6)],
        [(BoolOp::Keep, 6), (BoolOp::Cut, 1), (BoolOp::Add, 5)],
    ];
    for config in configs {
        let rows = vec![
            (ball_on(voxel, Vec3::new(5.0, 0.4, -0.3), 2.5), config[0].0, config[0].1),
            (ball_on(voxel, Vec3::new(2.0, 3.1, 0.7), 2.0), config[1].0, config[1].1),
            (ball_on(voxel, Vec3::new(3.6, 1.6, 2.2), 1.7), config[2].0, config[2].1),
        ];
        let (mut doc, folder, ids) = folder_of(ball_on(voxel, Vec3::ZERO, 4.0), rows);
        let lo = IVec3::splat(-24);
        let hi = IVec3::splat(24);
        let shown: Vec<u32> = every_voxel(lo, hi)
            .map(|v| doc.boolean_result(folder).expect("r").sample_voxel(v).to_bits())
            .collect();
        doc.bake_boolean(folder).expect("baked");
        let baked = doc.volume(ids[0]).expect("body");
        let differ = every_voxel(lo, hi)
            .zip(&shown)
            .filter(|(v, s)| baked.sample_voxel(*v).to_bits() != **s)
            .count();
        eprintln!("{config:?}: {differ} voxels differ shown and baked");
        assert_eq!(differ, 0, "{config:?}");
    }
}

/// A nested combining folder that is cut, softly, from the rows above it.
#[test]
fn review_nested_folder_cut_shown_is_baked() {
    for (op, outer_blend, inner_blend) in [
        (BoolOp::Cut, 6, 4),
        (BoolOp::Cut, 0, 0),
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
        let lo = IVec3::splat(-24);
        let hi = IVec3::splat(24);
        let shown: Vec<f32> = every_voxel(lo, hi)
            .map(|v| doc.boolean_result(outer).expect("r").sample_voxel(v))
            .collect();
        doc.bake_boolean(outer).expect("baked");
        let baked = doc.volume(a).expect("body");
        let mut differ = 0;
        let mut sign = 0;
        for (v, s) in every_voxel(lo, hi).zip(&shown) {
            let b = baked.sample_voxel(v);
            differ += usize::from(b.to_bits() != s.to_bits());
            sign += usize::from((b < 0.0) != (*s < 0.0));
        }
        eprintln!(
            "nested {op:?} outer soft {outer_blend} inner soft {inner_blend}: {differ} voxels differ, {sign} differ in sign"
        );
    }
}

/// Two soft rows; the base changed near a brick face; refreshed against a
/// rebuild. And a row moved (replaced) against a rebuild.
#[test]
fn review_two_soft_rows_change_and_move_refresh_is_rebuild() {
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
        eprintln!("{what}: {differ} differ refreshed and rebuilt");
        assert_eq!(differ, 0, "{what}");
    };
    doc.volume_mut(ids[0]).expect("A").edit_box(
        Vec3::new(13.5, 4.5, 1.5),
        Vec3::new(15.0, 6.5, 4.0),
        |_, before| before.min(-1.0),
    );
    refresh(&mut doc);
    compare(&mut doc, "base edited");
    // The first row moved half a voxel.
    doc.replace_volume(ids[1], ball_on(voxel, Vec3::new(16.1, 3.4, 2.7), 2.5));
    refresh(&mut doc);
    compare(&mut doc, "first row moved");
    // The last row moved across a brick face.
    doc.replace_volume(ids[3], ball_on(voxel, Vec3::new(15.8, 1.0, 5.5), 1.8));
    refresh(&mut doc);
    compare(&mut doc, "last row moved");
    // The cutter moved away entirely, then back.
    doc.replace_volume(ids[2], ball_on(voxel, Vec3::new(40.0, 40.0, 40.0), 2.0));
    refresh(&mut doc);
    compare(&mut doc, "cutter moved away");
}

/// The same fields shifted a whole number of voxels, so that they sit
/// differently against the bricks: is the soft join the same, shifted?
#[test]
#[ignore = "review measurement"]
fn review_seams_at_brick_faces() {
    let voxel = 0.5;
    // Fields written by voxel index, so a shift moves them exactly.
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
    let centre_a = Vec3::new(12.0, 12.0, 12.0);
    let centre_b = Vec3::new(17.0, 12.4, 11.7);
    let lo = IVec3::splat(4);
    let hi = IVec3::splat(48);
    let joined = |shift: IVec3, op: BoolOp| {
        let (doc, folder, _) =
            folder_of(field(centre_a, 4.0, shift), vec![(field(centre_b, 2.5, shift), op, 6)]);
        every_voxel(lo, hi)
            .map(|v| doc.boolean_result(folder).expect("r").sample_voxel(v + shift))
            .collect::<Vec<f32>>()
    };
    for op in BoolOp::ALL {
        let reference = joined(IVec3::ZERO, op);
        for shift in
            [IVec3::new(1, 0, 0), IVec3::new(3, 0, 0), IVec3::new(5, 2, 0), IVec3::new(7, 7, 7)]
        {
            let other = joined(shift, op);
            let (mut differ, mut sign, mut most) = (0, 0, 0.0f32);
            for (a, b) in reference.iter().zip(&other) {
                differ += usize::from(a.to_bits() != b.to_bits());
                sign += usize::from((*a < 0.0) != (*b < 0.0));
                most = most.max((a - b).abs());
            }
            eprintln!(
                "{op:?} shifted {shift}: {differ} voxels differ, {sign} in sign, most {most}"
            );
        }
    }
}

/// One thread against many: the same bits.
#[test]
fn review_one_thread_is_many() {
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
    for _ in 0..3 {
        assert!(build() == many, "a second run differs");
    }
}

/// After the solve: does any voxel change sign, and how far does the
/// surface (the crossing on each lattice edge, as the mesher reads it)
/// move against the softened join before the solve? For each operation.
#[test]
#[ignore = "review measurement"]
fn review_the_solve_moves_the_surface() {
    let voxel = 0.5;
    let a = ball_on(voxel, Vec3::new(7.9, 7.9, 7.9), 3.0);
    let along = Vec3::new(1.0, 0.31, -0.17).normalize();
    for gap in [-2.0f32, -0.5, 0.3, 0.7] {
        let b = ball_on(voxel, Vec3::splat(7.9) + along * (3.0 + 2.0 + gap * voxel), 2.0);
        for op in BoolOp::ALL {
            let so_far = |coord: BrickCoord| Tile::of(a.brick(coord));
            let operand = |coord: BrickCoord| Tile::of(b.brick(coord));
            let held: Vec<BrickCoord> = a.brick_coords().chain(b.brick_coords()).collect();
            let coords = around(&held);
            let mut before = Volume::new(voxel);
            let mut after = Volume::new(voxel);
            for coord in &coords {
                let tile = match contact::soften(*coord, op, 3.0, &so_far, &operand) {
                    None => {
                        let mut t = Tile::owned(so_far(*coord));
                        t.apply(op, operand(*coord));
                        t
                    }
                    Some(s) => {
                        let mut out = Box::new([0.0f32; BRICK_VOXELS]);
                        let o = coord.origin();
                        for z in 0..BRICK_DIM {
                            for y in 0..BRICK_DIM {
                                for x in 0..BRICK_DIM {
                                    let v = o + IVec3::new(x as i32, y as i32, z as i32);
                                    out[crate::brick::brick_index(x, y, z)] = s.joined[s.index(v)];
                                }
                            }
                        }
                        Tile::Dense(out)
                    }
                };
                if let Some(brick) = tile.into_brick() {
                    before.insert_brick(*coord, brick);
                }
                if let Some(brick) =
                    contact::soft_step(*coord, op, 3.0, &so_far, &operand).into_brick()
                {
                    after.insert_brick(*coord, brick);
                }
            }
            let (mut sign, mut most_t, mut edges) = (0, 0.0f32, 0);
            for coord in &coords {
                let o = coord.origin();
                for v in every_voxel(o, o + IVec3::splat(BRICK_DIM as i32 - 1)) {
                    let (p, q) = (before.sample_voxel(v), after.sample_voxel(v));
                    sign += usize::from((p < 0.0) != (q < 0.0));
                    for step in [IVec3::X, IVec3::Y, IVec3::Z] {
                        let (p2, q2) =
                            (before.sample_voxel(v + step), after.sample_voxel(v + step));
                        if (p < 0.0) != (p2 < 0.0) && (q < 0.0) != (q2 < 0.0) {
                            let t0 = p / (p - p2);
                            let t1 = q / (q - q2);
                            edges += 1;
                            most_t = most_t.max((t0 - t1).abs());
                        }
                    }
                }
            }
            eprintln!(
                "{op:?} gap {gap}: {sign} voxels change sign in the solve; over {edges} edges \
                 the crossing moved up to {most_t:.3} voxel"
            );
        }
    }
}

/// Fields that are not quite distances (a gradient under one, as a brush's
/// drift or a scale leaves): shapes a voxel or more apart, still hard?
#[test]
#[ignore = "review measurement"]
fn review_fields_off_a_distance() {
    let voxel = 0.5;
    let along = Vec3::new(1.0, 0.07, 0.03).normalize();
    let squashed = |centre: Vec3, radius: f32, by: f32| {
        let mut volume = Volume::new(voxel);
        let reach = Vec3::splat(radius + 3.0);
        volume.edit_box(centre - reach, centre + reach, move |position, _| {
            ((position.distance(centre) - radius) / voxel * by).clamp(INSIDE, OUTSIDE)
        });
        volume
    };
    for by in [0.95f32, 0.9, 0.8, 0.7] {
        for gap in [1.0f32, 1.25, 1.5] {
            let at = along * (4.0 + 2.0 + gap * voxel);
            let a = squashed(Vec3::ZERO, 4.0, by);
            let b = squashed(at, 2.0, by);
            let (doc, folder, _) =
                folder_of(a.shape_only(), vec![(b.shape_only(), BoolOp::Add, 6)]);
            let result = doc.boolean_result(folder).expect("r");
            let (mut off, mut bridged, mut most) = (0, 0, 0.0f32);
            for v in every_voxel(IVec3::splat(-20), IVec3::splat(24)) {
                let hard = a.sample_voxel(v).min(b.sample_voxel(v));
                let now = result.sample_voxel(v);
                off += usize::from(hard.to_bits() != now.to_bits());
                bridged += usize::from(hard >= 0.0 && now < 0.0);
                most = most.max(hard - now);
            }
            eprintln!(
                "gradient {by}, gap {gap} voxels: {off} voxels off the hard join, {bridged} turned solid, lowered by up to {most:.3}"
            );
        }
    }
}
