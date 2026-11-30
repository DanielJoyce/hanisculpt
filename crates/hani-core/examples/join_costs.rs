// SPDX-License-Identifier: AGPL-3.0-only

//! What a boolean folder's join costs: a ball set down on the default
//! model's ball, in a folder that combines them, as the insert brush in
//! Sculpt leaves it. The folder's result built again from nothing (a chip,
//! an undo), brought up to date after the ball is moved (the gizmo's
//! release, or a stroke on it), and baked; with a hard join and with the
//! insert brush's default soft join of three voxels.
//!
//! ```text
//! cargo run --release -p hani-core --example join_costs
//! ```
//!
//! Written against the public interface, so that the same file run on the
//! tree before issue 240 timed the smooth minimum at every voxel that the
//! join weighted by where two meet replaced: `docs/PERFORMANCE.md` has
//! both.

use glam::Vec3;
use web_time::Instant;

use hani_core::combine::{BoolOp, BoolState};
use hani_core::{Document, NodeId, Volume};

const VOXEL: f32 = 0.25;
const MODEL: f32 = 30.0;
const SHAPE: f32 = 4.0;

fn ball(centre: Vec3, radius: f32) -> Volume {
    let mut volume = Volume::new(VOXEL);
    volume.seed_sphere(centre, radius);
    volume.mark_everything_dirty();
    volume
}

/// The model's ball and a ball half sunk into it, in a folder joined by
/// `blend` half voxels, built.
fn placed(blend: u8) -> (Document, NodeId, NodeId) {
    let mut doc = Document::from_volume(ball(Vec3::ZERO, MODEL));
    let body = doc.active();
    let shape = doc.insert_body(1, 0, "Ball", ball(Vec3::new(3.0, 2.0, MODEL), SHAPE));
    let (folder, _) = doc.group(body, "Body 1").expect("room for a folder");
    doc.move_to_folder(shape, Some(folder)).expect("moved");
    doc.set_bool_state(folder, BoolState { combines: true, op: BoolOp::Add, blend: 0 });
    doc.set_bool_state(shape, BoolState { combines: false, op: BoolOp::Add, blend });
    let mut dirty = Vec::new();
    doc.take_dirty(&mut dirty);
    (doc, folder, shape)
}

/// The median of five, in milliseconds.
fn median(mut run: impl FnMut() -> f64) -> f64 {
    let mut times: Vec<f64> = (0..5).map(|_| run()).collect();
    times.sort_by(f64::total_cmp);
    times[2]
}

fn main() {
    for (name, blend) in [("hard", 0u8), ("soft, 3 voxels", 6)] {
        let (mut doc, _, shape) = placed(blend);
        // Built again from nothing: the join's width nudged and put back.
        let rebuild = median(|| {
            let state = doc.bool_state(shape);
            doc.set_bool_state(shape, BoolState { blend: state.blend ^ 1, ..state });
            let mut dirty = Vec::new();
            let started = Instant::now();
            doc.take_dirty(&mut dirty);
            let took = started.elapsed().as_secs_f64() * 1000.0;
            doc.set_bool_state(shape, state);
            doc.take_dirty(&mut dirty);
            took
        });
        // The ball moved a little, every brick of it changed: what the
        // gizmo's release hands the folder.
        let mut step = 0;
        let moved = median(|| {
            step += 1;
            let along = if step % 2 == 0 { 0.3 } else { -0.3 };
            doc.replace_volume(shape, ball(Vec3::new(3.0 + along, 2.0, MODEL), SHAPE));
            let mut dirty = Vec::new();
            let started = Instant::now();
            doc.take_dirty(&mut dirty);
            started.elapsed().as_secs_f64() * 1000.0
        });
        let bake = median(|| {
            let (mut doc, folder, _) = placed(blend);
            let started = Instant::now();
            doc.bake_boolean(folder).expect("baked");
            started.elapsed().as_secs_f64() * 1000.0
        });
        println!(
            "{name}: built again {rebuild:.1} ms, brought up to date after a move {moved:.1} ms, \
             baked {bake:.1} ms"
        );
    }
}
