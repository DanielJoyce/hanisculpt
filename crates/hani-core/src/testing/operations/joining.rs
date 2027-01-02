// SPDX-License-Identifier: AGPL-3.0-only

//! Shapes joined to a body: what a drag that adds does on each move, and the
//! fold of a folder that combines its rows. On the bumpy block.

use std::f32::consts::TAU;
use std::sync::Arc;

use glam::{Mat3, Vec3};

use super::actions::brush;
use super::samples::{Coat, Shape, VOXEL, sample};
use super::{Case, RADII};
use crate::body::Document;
use crate::brush::BrushScratch;
use crate::brush::compound::Actions;
use crate::combine::{BoolOp, BoolState};
use crate::solid::{
    self, BuiltInMap, Draped, Form, Heights, How, Join, Placed, Relief, Solid, Step, VectorMap,
};
use crate::volume::Volume;

/// How soft a join begins as in the application, in voxels: done in the same
/// pass as a hard one.
const SOFT: f32 = 1.0;

/// The softest the application gives: past what the field's own distances say,
/// and so a road of its own (`solid/wide.rs`).
const SOFTEST: f32 = 3.0;

/// The runs a hung cable is made of in the application.
const RUNS: usize = 24;

fn top() -> Vec3 {
    Shape::Bumpy.stamp(0.0).centre
}

/// A body at the press of a drag.
fn pressed() -> (Volume, Join) {
    let mut volume = sample(Shape::Bumpy, Coat::Bare);
    volume.begin_stroke();
    (volume, Join::new())
}

fn placed(form: Form, at: Vec3, voxels: f32) -> Placed {
    Placed::on(form, at, Vec3::Y, Vec3::X, voxels * VOXEL, 0.5).expect("a shape of some size")
}

fn built(map: &VectorMap) -> Arc<Relief> {
    let relief = Relief::of(map).expect("a shape");
    relief.build();
    Arc::new(relief)
}

/// Four by four bumps, each by itself: a hide's.
fn bumps() -> VectorMap {
    VectorMap::from_fn(129, |u, v| {
        let wave = |at: f32| (at * TAU).sin().powi(2);
        Vec3::Z * (0.3 * wave(u) * wave(v) - 0.05).max(0.0)
    })
}

/// A map's square on a surface that faces up.
fn lying() -> Mat3 {
    Mat3::from_cols(Vec3::X, Vec3::NEG_Z, Vec3::Y)
}

/// A map set down with its middle at `at`, over the ground measured there.
fn map(name: &str, relief: Arc<Relief>, at: Vec3, voxels: f32) -> Case {
    let (frame, half) = (lying(), voxels * VOXEL);
    let ready = Arc::clone(&relief);
    Case::new(
        format!("join/{name}/bumpy/{voxels}"),
        move || {
            let (volume, join) = pressed();
            let heights = Heights::under(&volume, &ready, at, frame, half);
            (volume, join, heights)
        },
        move |(volume, join, heights)| {
            let stamp =
                Draped::on(&relief, heights, at, frame, half, VOXEL, false).expect("a stamp");
            join.stamp_all(volume, &[stamp]).expect("a stamp this size fits");
            volume.take_dirty(&mut Vec::new());
        },
    )
}

/// The block with a ball cut out of its top, softly, and a box joined on
/// beside it: a folder that combines them, folded already.
fn folder(voxels: f32) -> Document {
    let mut doc = Document::from_volume(sample(Shape::Bumpy, Coat::Bare));
    let base = doc.active();
    let aside = Vec3::X * voxels * VOXEL;
    let rows = [(Form::Ball, top(), BoolOp::Cut, 2), (Form::Box, top() + aside, BoolOp::Add, 0)];
    let rows = rows.map(|(form, at, op, blend)| {
        let body = solid::body(VOXEL, &[&placed(form, at, voxels)]);
        (doc.insert_body(doc.nodes().len(), 0, "Row", body), op, blend)
    });
    let (folder, _) = doc.group(base, "Folder").expect("room for a folder");
    for (id, op, blend) in rows {
        doc.move_to_folder(id, Some(folder)).expect("moved");
        doc.set_bool_state(id, BoolState { combines: false, op, blend });
    }
    doc.set_bool_state(folder, BoolState { combines: true, ..BoolState::default() });
    doc.take_dirty(&mut Vec::new());
    assert!(doc.boolean_result(folder).is_some_and(|result| result.brick_count() > 0));
    doc
}

fn fold(doc: &mut Document) {
    let mut dirty = Vec::new();
    doc.take_dirty(&mut dirty);
    assert!(dirty.iter().any(|(id, _)| doc.combines(*id)), "nothing was folded");
}

pub(super) fn cases() -> Vec<Case> {
    let mut cases = Vec::new();
    for (name, blend, voxels) in
        [("shape", SOFT, RADII[0]), ("shape", SOFT, RADII[1]), ("shape-softest", SOFTEST, RADII[1])]
    {
        cases.push(Case::new(
            format!("join/{name}/bumpy/{voxels}"),
            pressed,
            move |(volume, join)| {
                join.add(volume, &placed(Form::Ball, top(), voxels), How { cut: false, blend });
                volume.take_dirty(&mut Vec::new());
            },
        ));
    }
    // Softest, each run has a working space of its own (`solid/pass.rs`).
    for (name, blend) in [("cable", SOFT), ("cable-softest", SOFTEST)] {
        cases.push(Case::new(
            format!("join/{name}/bumpy/{}", RADII[0]),
            || {
                let (volume, join) = pressed();
                let end = Vec3::X * 2.0 * RADII[1] * VOXEL;
                let points = solid::hang(top() - end, top() + end, 0.15, Vec3::NEG_Y, RUNS);
                let radius = RADII[0] * VOXEL;
                let runs: Arc<[Step]> = points
                    .windows(2)
                    .map(|run| Step { from: run[0], to: run[1], radius })
                    .collect();
                (volume, join, runs)
            },
            move |(volume, join, runs)| {
                let solids: Vec<&dyn Solid> = runs.iter().map(|run| run as &dyn Solid).collect();
                join.add_all(volume, &solids, How { cut: false, blend });
                volume.take_dirty(&mut Vec::new());
            },
        ));
    }
    // A map made a shape when it is first wanted, at the coarsest size: the
    // finer are the same work, and more of it.
    cases.push(Case::new(
        "join/map-shape",
        || (BuiltInMap::Horn.map(), None),
        |(map, shape)| *shape = Some(Relief::of(map).expect("a shape")),
    ));
    // The ground under a map, looked for on each move of its drag.
    let horn = built(&BuiltInMap::Horn.map());
    cases.push(Case::new(
        format!("join/ground/bumpy/{}", RADII[1]),
        || (sample(Shape::Bumpy, Coat::Bare), None),
        move |(volume, heights)| {
            let found = Heights::under(volume, &horn, top(), lying(), RADII[1] * VOXEL);
            assert!(found != Heights::flat(), "the bumps are not seen");
            *heights = Some(found);
        },
    ));
    cases.push(map("map", built(&BuiltInMap::Horn.map()), top(), RADII[1]));
    // Half of it past the end of the block: the bumps that stand on nothing
    // there are taken off again.
    let (_, end) = sample(Shape::Bumpy, Coat::Bare).surface_bounds().expect("a surface");
    cases.push(map("map-at-the-end", built(&bumps()), Vec3::new(end.x, top().y, 0.0), RADII[1]));
    // After a stamp, the bricks it changed; after a row's setting, all.
    cases.push(Case::new(
        format!("join/fold/bumpy/{}", RADII[1]),
        || {
            let mut doc = folder(RADII[1]);
            let volume = doc.active_volume_mut();
            let mut scratch = BrushScratch::new();
            volume.begin_stroke();
            let stamp = Shape::Bumpy.stamp(-RADII[1] * VOXEL);
            brush(Actions::INFLATE, RADII[1]).apply(volume, &stamp, None, &mut scratch);
            scratch.settle(volume);
            doc
        },
        fold,
    ));
    cases.push(Case::new(
        "join/fold/bumpy/whole",
        || {
            let mut doc = folder(RADII[1]);
            let row = doc.nodes().last().expect("a row").id;
            doc.set_bool_state(
                row,
                BoolState { op: BoolOp::Add, blend: 2, ..BoolState::default() },
            )
            .expect("a row's setting changed");
            doc
        },
        fold,
    ));
    cases
}
