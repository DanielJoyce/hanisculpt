// SPDX-License-Identifier: AGPL-3.0-only
//! What a combining folder costs on large bodies, hard and soft: built,
//! brought up to date after its shape is moved, a stroke of twenty dabs
//! on the body at the crease, and baked. Written by the review of pull
//! request 246, against the public interface, so that the same file runs
//! on any tree: `docs/PERFORMANCE.md` has its figures.
//!
//! ```text
//! cargo run --release -p hani-core --example soft_join_costs
//! ```

use glam::Vec3;
use web_time::Instant;

use hani_core::combine::{BoolOp, BoolState};
use hani_core::{Document, NodeId, Volume};

fn ball(voxel: f32, centre: Vec3, radius: f32) -> Volume {
    let mut volume = Volume::new(voxel);
    volume.seed_sphere(centre, radius);
    volume.mark_everything_dirty();
    volume
}

/// A box of half sizes `half` about `centre`, as a distance in voxels.
fn cuboid(voxel: f32, centre: Vec3, half: Vec3) -> Volume {
    let mut volume = Volume::new(voxel);
    let reach = half + Vec3::splat(4.0 * voxel);
    volume.edit_box(centre - reach, centre + reach, move |p, _| {
        let q = (p - centre).abs() - half;
        let outside = q.max(Vec3::ZERO).length();
        let inside = q.max_element().min(0.0);
        ((outside + inside) / voxel).clamp(-3.0, 3.0)
    });
    volume.mark_everything_dirty();
    volume
}

fn placed(base: Volume, shape: Volume, blend: u8) -> (Document, NodeId, NodeId, NodeId) {
    let mut doc = Document::from_volume(base);
    let body = doc.active();
    let shape = doc.insert_body(1, 0, "Shape", shape);
    let (folder, _) = doc.group(body, "Body 1").expect("room for a folder");
    doc.move_to_folder(shape, Some(folder)).expect("moved");
    doc.set_bool_state(folder, BoolState { combines: true, op: BoolOp::Add, blend: 0 });
    doc.set_bool_state(shape, BoolState { combines: false, op: BoolOp::Add, blend });
    let mut dirty = Vec::new();
    doc.take_dirty(&mut dirty);
    (doc, folder, body, shape)
}

fn ms(started: Instant) -> f64 {
    started.elapsed().as_secs_f64() * 1000.0
}

/// The time every thread of this process has spent on a core, in
/// milliseconds, where the system says (Linux): less moved by other work on
/// the machine than the time on the clock.
fn on_cores() -> Option<f64> {
    let mut nanoseconds = 0u64;
    for task in std::fs::read_dir("/proc/self/task").ok()? {
        let stat = std::fs::read_to_string(task.ok()?.path().join("schedstat")).ok()?;
        nanoseconds += stat.split_whitespace().next()?.parse::<u64>().ok()?;
    }
    Some(nanoseconds as f64 / 1e6)
}

fn median(mut times: Vec<f64>) -> f64 {
    times.sort_by(f64::total_cmp);
    times[times.len() / 2]
}

fn run(name: &str, make: &dyn Fn() -> (Volume, Volume), moved: &dyn Fn(f32) -> Volume, lump: Vec3) {
    for blend in [0u8, 2, 6] {
        let (base, shape) = make();
        let started = Instant::now();
        let (mut doc, folder, body, shape_id) = placed(base, shape, blend);
        let first = ms(started);
        let mut moves = Vec::new();
        for step in 0..5 {
            let along = if step % 2 == 0 { 0.3 } else { -0.3 };
            doc.replace_volume(shape_id, moved(along));
            let mut dirty = Vec::new();
            let started = Instant::now();
            doc.take_dirty(&mut dirty);
            moves.push(ms(started));
        }
        // A stroke on the body: 20 dabs, a 1 mm lump each, along the join.
        let mut dabs = Vec::new();
        let voxel = doc.voxel_size();
        doc.volume_mut(body).expect("body").begin_stroke();
        for step in 0..20 {
            let at = lump + Vec3::new(step as f32 * 0.25, 0.0, 0.0);
            doc.volume_mut(body).expect("body").edit_box(
                at - Vec3::splat(1.5),
                at + Vec3::splat(1.5),
                move |p, before| before.min(((p.distance(at) - 1.0) / voxel).clamp(-3.0, 3.0)),
            );
            let mut dirty = Vec::new();
            let started = Instant::now();
            doc.take_dirty(&mut dirty);
            dabs.push(ms(started));
        }
        drop(doc.volume_mut(body).expect("body").end_stroke());
        let (mut bakes, mut worked) = (Vec::new(), Vec::new());
        for _ in 0..9 {
            let (base, shape) = make();
            let (mut doc, folder, _, _) = placed(base, shape, blend);
            // Worker threads that have just folded spin a while before they
            // sleep, and would be counted on the cores against the bake.
            std::thread::sleep(std::time::Duration::from_millis(50));
            let (started, cores) = (Instant::now(), on_cores());
            doc.bake_boolean(folder).expect("baked");
            bakes.push(ms(started));
            if let (Some(before), Some(after)) = (cores, on_cores()) {
                worked.push(after - before);
            }
        }
        let _ = folder;
        println!(
            "{name}, blend {blend} halves: placed and built {first:.1} ms; after a move {:.1} ms \
             (median of 5, max {:.1}); a dab {:.1} ms (median of 20, max {:.1}, total {:.0}); \
             baked {:.1} ms (median of 9, least {:.1}; on the cores, median {:.1}, least {:.1})",
            median(moves.clone()),
            moves.iter().cloned().fold(0.0, f64::max),
            median(dabs.clone()),
            dabs.iter().cloned().fold(0.0, f64::max),
            dabs.iter().sum::<f64>(),
            median(bakes.clone()),
            bakes.iter().cloned().fold(f64::INFINITY, f64::min),
            if worked.is_empty() { f64::NAN } else { median(worked.clone()) },
            worked.iter().cloned().fold(f64::INFINITY, f64::min),
        );
    }
}

fn main() {
    // A 30 mm figure (15 mm radius) at 0.1 mm, and a 4 mm ball half sunk.
    let voxel = 0.1;
    let r = 15.0;
    run(
        "figure 15 mm radius at 0.1 mm, 4 mm ball",
        &|| (ball(voxel, Vec3::ZERO, r), ball(voxel, Vec3::new(3.0, 2.0, r), 4.0)),
        &|along| ball(voxel, Vec3::new(3.0 + along, 2.0, r), 4.0),
        Vec3::new(3.0 - 4.0, 2.0, r - 0.3),
    );
    // The same with a 10 mm ball.
    run(
        "figure 15 mm radius at 0.1 mm, 10 mm ball",
        &|| (ball(voxel, Vec3::ZERO, r), ball(voxel, Vec3::new(3.0, 2.0, r), 10.0)),
        &|along| ball(voxel, Vec3::new(3.0 + along, 2.0, r), 10.0),
        Vec3::new(3.0 - 8.0, 2.0, r - 3.0),
    );
    // A large flush face: a 16 x 16 mm plate set flat on a block's top.
    run(
        "flush plate 16 x 16 mm on a block at 0.1 mm",
        &|| {
            (
                cuboid(voxel, Vec3::ZERO, Vec3::new(12.0, 12.0, 5.0)),
                cuboid(voxel, Vec3::new(0.03, 0.02, 5.0 + 1.0), Vec3::new(8.0, 8.0, 1.0)),
            )
        },
        &|along| cuboid(voxel, Vec3::new(0.03 + along, 0.02, 5.0 + 1.0), Vec3::new(8.0, 8.0, 1.0)),
        Vec3::new(-8.0, 0.0, 5.0),
    );
}
