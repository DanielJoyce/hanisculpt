// SPDX-License-Identifier: AGPL-3.0-only

//! What reading the field between its voxels costs the work that does it
//! most: the pick under the pointer, a body lent as an insert shape and
//! set down, a vector displacement stamp, and the walk a layer stroke's
//! aim takes along the pointer's ray (issue 54).
//!
//! ```text
//! cargo run --release -p hani-core --example sample_costs
//! ```
//!
//! On a figure 30 mm tall at 0.1 mm a voxel (the one `shape_costs`
//! builds) and on the ball the application opens with (30 mm across its
//! radius, 0.25 mm a voxel), in a pool of four threads. Each row is the
//! least and the median of fifteen runs. Written against the public
//! interface; the rows not marked "in turn" were timed on the tree before
//! the sampler from this file without those rows, and the rows marked "in
//! turn" time the old reading and the new in one process.
//!
//! Each row also prints a sum of what it found, every bit of it: the same
//! sum before and after a change is the same answer.

use glam::{Mat3, Vec3};
use web_time::Instant;

use hani_core::solid::{BuiltInMap, Draped, Heights, How, Join, Lent, Relief, Solid};
use hani_core::voxelise::{VoxeliseOptions, voxelise};
use hani_core::{Volume, raycast};

/// A capsule from `a` to `b` of radius `r`, signed distance in mm.
fn capsule(p: Vec3, a: Vec3, b: Vec3, r: f32) -> f32 {
    let ab = b - a;
    let t = ((p - a).dot(ab) / ab.length_squared()).clamp(0.0, 1.0);
    (p - (a + ab * t)).length() - r
}

/// A figure 30 mm tall: legs, a body, arms and a head, the body ringed with
/// folds half a millimetre deep and the head with fine grooves. The same
/// as `shape_costs`.
fn figure(voxel: f32) -> Volume {
    let mut volume = Volume::new(voxel);
    let lo = Vec3::new(-11.0, -1.5, -6.5);
    let hi = Vec3::new(11.0, 31.0, 6.5);
    volume.edit_box(lo, hi, move |p, _| {
        let legs = capsule(p, Vec3::new(-2.5, 1.5, 0.0), Vec3::new(-2.0, 11.0, 0.0), 2.0)
            .min(capsule(p, Vec3::new(2.5, 1.5, 0.0), Vec3::new(2.0, 11.0, 0.0), 2.0));
        let body = capsule(p, Vec3::new(0.0, 11.0, 0.0), Vec3::new(0.0, 19.0, 0.0), 4.5);
        let arms = capsule(p, Vec3::new(-4.0, 19.0, 0.0), Vec3::new(-9.0, 12.0, 1.5), 1.4)
            .min(capsule(p, Vec3::new(4.0, 19.0, 0.0), Vec3::new(9.0, 12.0, 1.5), 1.4));
        let head = (p - Vec3::new(0.0, 25.0, 0.0)).length() - 4.0;
        let mut d = legs.min(body).min(arms).min(head);
        for ring in 0..5 {
            let y = 12.0 + ring as f32 * 1.6;
            let q = Vec3::new(p.x, p.y - y, p.z);
            let torus = (Vec3::new(q.x, 0.0, q.z).length() - 4.6).hypot(q.y) - 0.45;
            d = d.max(-torus);
        }
        for groove in 0..4 {
            let turn = groove as f32 * 0.8;
            let n = Vec3::new(turn.cos(), 0.3, turn.sin()).normalize();
            let q = p - Vec3::new(0.0, 25.0, 0.0);
            let ring = (q - n * q.dot(n)).length() - 4.0;
            let cut = ring.hypot(q.dot(n)) - 0.15;
            d = d.max(-cut);
        }
        (d / voxel).clamp(hani_core::brick::INSIDE, hani_core::brick::OUTSIDE)
    });
    volume.take_dirty(&mut Vec::new());
    volume
}

/// The ball the application opens with.
fn opening_ball() -> Volume {
    let mut volume = Volume::new(0.25);
    volume.seed_sphere(Vec3::ZERO, 30.0);
    volume.take_dirty(&mut Vec::new());
    volume
}

const RUNS: usize = 15;

/// `work` run [`RUNS`] times: the least and the median, in milliseconds.
fn timed(mut work: impl FnMut()) -> (f64, f64) {
    let mut times: Vec<f64> = (0..RUNS)
        .map(|_| {
            let began = Instant::now();
            work();
            began.elapsed().as_secs_f64() * 1000.0
        })
        .collect();
    times.sort_by(f64::total_cmp);
    (times[0], times[RUNS / 2])
}

/// Every bit of `value` into `sum`.
fn fold(sum: &mut u64, value: f32) {
    *sum = (*sum ^ u64::from(value.to_bits())).wrapping_mul(0x0000_0100_0000_01b3);
}

/// Rays from a camera three times the model's size away, through a grid of
/// 24 by 24 points over the model's box: what a pointer swept over the
/// model asks.
fn rays(volume: &Volume) -> Vec<(Vec3, Vec3, f32)> {
    let (low, high) = volume.surface_bounds().expect("a surface");
    let middle = (low + high) * 0.5;
    let size = (high - low).length();
    let back = Vec3::new(0.35, 0.25, 1.0).normalize();
    let eye = middle + back * size * 1.5;
    let (right, up) = {
        let right = Vec3::Y.cross(back).normalize();
        (right, back.cross(right))
    };
    let mut out = Vec::new();
    for row in 0..24 {
        for column in 0..24 {
            let (u, v) = (column as f32 / 23.0 - 0.5, row as f32 / 23.0 - 0.5);
            let aim = middle + (right * u + up * v) * size * 0.9;
            out.push((eye, (aim - eye).normalize(), size * 3.0));
        }
    }
    out
}

fn main() {
    let pool = rayon::ThreadPoolBuilder::new().num_threads(4).build().expect("a pool");
    pool.install(run);
}

fn run() {
    let began = Instant::now();
    let fine = figure(0.1);
    eprintln!(
        "the figure at 0.1 mm: {} dense bricks, made in {:.0} ms",
        fine.stats().dense_bricks,
        began.elapsed().as_secs_f64() * 1000.0
    );
    let ball = opening_ball();
    eprintln!("the opening ball: {} dense bricks", ball.stats().dense_bricks);

    // ------------------------------------------------------------ the pick
    for (what, volume) in [("figure", &fine), ("ball", &ball)] {
        let rays = rays(volume);
        let mut sum = 0xcbf2_9ce4_8422_2325_u64;
        let mut hits = 0;
        for (origin, direction, reach) in &rays {
            if let Some(hit) = raycast(volume, *origin, *direction, *reach) {
                hits += 1;
                fold(&mut sum, hit.distance);
                for value in hit.normal.to_array() {
                    fold(&mut sum, value);
                }
            }
        }
        let (least, median) = timed(|| {
            for (origin, direction, reach) in &rays {
                std::hint::black_box(raycast(volume, *origin, *direction, *reach));
            }
        });
        let count = rays.len() as f64;
        println!(
            "pick, {what}: {:.2} us a ray least, {:.2} median ({} rays, {hits} hit), sum {sum:016x}",
            least * 1000.0 / count,
            median * 1000.0 / count,
            rays.len()
        );
    }

    // ------------------------------------------------- a lent body set down
    // The figure lent onto the ball, and the ball onto the figure, at two
    // sizes each, joined hard and three voxels soft.
    for (what, target, source, sizes) in [
        ("figure onto ball", &ball, &fine, [5.0_f32, 12.0]),
        ("ball onto figure", &fine, &ball, [2.0, 4.0]),
    ] {
        let extent = source.surface_bounds().expect("a surface");
        let (low, high) = target.surface_bounds().expect("a surface");
        let top = Vec3::new((low.x + high.x) * 0.5, high.y, (low.z + high.z) * 0.5);
        let hit = raycast(target, top + Vec3::Y * 10.0, -Vec3::Y, 40.0).expect("a top");
        for half in sizes {
            for blend in [0.0_f32, 3.0] {
                let mut volume = target.duplicated(glam::IVec3::ZERO);
                volume.take_dirty(&mut Vec::new());
                let lent = Lent::on(source, extent, hit.position, hit.normal, Vec3::X, half, 0.0)
                    .expect("a lent body");
                let solids: [&dyn Solid; 1] = [&lent];
                let how = How { cut: false, blend };
                let mut join = Join::new();
                volume.begin_stroke();
                let (least, median) = timed(|| join.set(&mut volume, &solids, how));
                let mut sum = 0xcbf2_9ce4_8422_2325_u64;
                let reach = Vec3::splat(half * 1.2);
                let (lo, hi) = volume.voxel_bounds(hit.position - reach, hit.position + reach);
                for z in lo.z..=hi.z {
                    for y in lo.y..=hi.y {
                        for x in lo.x..=hi.x {
                            fold(&mut sum, volume.sample_voxel(glam::IVec3::new(x, y, z)));
                        }
                    }
                }
                join.clear(&mut volume);
                drop(volume.end_stroke());
                println!(
                    "insert, {what}, {half} mm, {blend} soft: {least:.2} ms least, {median:.2} \
                     median, sum {sum:016x}"
                );
            }
        }
    }

    // ------------------------------------------- a vector displacement stamp
    let relief = Relief::of(&BuiltInMap::Stud.map()).expect("a relief");
    for (what, target, sizes) in [("figure", &fine, [1.0_f32, 3.0]), ("ball", &ball, [3.0, 8.0])] {
        let (low, high) = target.surface_bounds().expect("a surface");
        let top = Vec3::new((low.x + high.x) * 0.5, high.y, (low.z + high.z) * 0.5);
        let hit = raycast(target, top + Vec3::Y * 10.0, -Vec3::Y, 40.0).expect("a top");
        let out = hit.normal;
        let across = Vec3::X.reject_from(out).normalize();
        let frame = Mat3::from_cols(across, out.cross(across), out);
        for half in sizes {
            let mut volume = target.duplicated(glam::IVec3::ZERO);
            volume.take_dirty(&mut Vec::new());
            volume.begin_stroke();
            let (least, median) = timed(|| {
                std::hint::black_box(Heights::under(&volume, &relief, hit.position, frame, half));
            });
            println!("heights under, {what}, {half} mm: {least:.3} ms least, {median:.3} median");
            let heights = Heights::under(&volume, &relief, hit.position, frame, half);
            let stamp = Draped::on(
                &relief,
                &heights,
                hit.position,
                frame,
                half,
                volume.voxel_size(),
                false,
            )
            .expect("a stamp");
            let mut join = Join::new();
            let (least, median) = timed(|| {
                join.clear(&mut volume);
                join.stamp(&mut volume, &stamp).expect("a stamp this size fits");
            });
            let mut sum = 0xcbf2_9ce4_8422_2325_u64;
            let reach = Vec3::splat(half * 2.5);
            let (lo, hi) = volume.voxel_bounds(hit.position - reach, hit.position + reach);
            for z in lo.z..=hi.z {
                for y in lo.y..=hi.y {
                    for x in lo.x..=hi.x {
                        fold(&mut sum, volume.sample_voxel(glam::IVec3::new(x, y, z)));
                    }
                }
            }
            println!(
                "displacement stamp, {what}, {half} mm: {least:.2} ms least, {median:.2} median, \
                 sum {sum:016x}"
            );

            // ----------------------------------- a layer stroke's aim
            // With the stamp in the stroke, the field as it was before it
            // is read through the stroke's record: what `before_under` in
            // the application does, from where each ray of the pick lands
            // on along the ray, as far as 48 steps.
            if half == sizes[1] {
                let landed: Vec<(Vec3, Vec3)> = rays(&volume)
                    .into_iter()
                    .filter_map(|(origin, direction, reach)| {
                        raycast(&volume, origin, direction, reach)
                            .map(|hit| (hit.position, direction))
                    })
                    .collect();
                // As the application did it, and as it does it now, in turn.
                let aim = |read: &mut dyn FnMut(Vec3) -> f32| {
                    let mut sum = 0xcbf2_9ce4_8422_2325_u64;
                    for (from, ray) in &landed {
                        let mut at = *from;
                        for _ in 0..48 {
                            let off = read(at);
                            if off.abs() < 0.01 {
                                break;
                            }
                            at += *ray * (off * volume.voxel_size());
                        }
                        for value in at.to_array() {
                            fold(&mut sum, value);
                        }
                    }
                    sum
                };
                let by_volume = || aim(&mut |at| volume.sample_world_before(at));
                let by_sampler = || {
                    let mut sampler = volume.sampler_before();
                    aim(&mut |at| sampler.sample(at))
                };
                let count = landed.len() as f64;
                for (how, sum, (least, median)) in [
                    ("by the volume", by_volume(), timed(|| _ = std::hint::black_box(by_volume()))),
                    (
                        "by a sampler",
                        by_sampler(),
                        timed(|| _ = std::hint::black_box(by_sampler())),
                    ),
                ] {
                    println!(
                        "layer aim in turn, {what}, {how}: {:.3} us an aim least, {:.3} median \
                         ({} aims), sum {sum:016x}",
                        least * 1000.0 / count,
                        median * 1000.0 / count,
                        landed.len()
                    );
                }
            }
            join.clear(&mut volume);
            drop(volume.end_stroke());
        }
    }

    // ------------------------------------------------------------ an import
    // The figure's own surface read back in at its voxel: the import's
    // count of the triangles that left no trace reads the field twice a
    // triangle, a part of the whole that this times with it.
    let (mesh, _) = fine.export_mesh();
    let options = VoxeliseOptions {
        refine_to_resolve: false,
        coarsen_to_fit: false,
        ..VoxeliseOptions::at(fine.voxel_size())
    };
    let mut lost = 0;
    let (least, median) = timed(|| {
        let (_, report) = voxelise(&mesh, &options).expect("the figure voxelises");
        lost = report.lost_triangles;
    });
    println!(
        "import, figure ({} triangles, {lost} lost): {least:.1} ms least, {median:.1} median",
        mesh.triangles.len()
    );

    // ------------------------------------------------- one read, in turn
    // Points along the pick's rays near the surface, read each in turn by
    // the volume, by a sampler made for the read, and by one sampler kept
    // over all of them in the order the march would ask them.
    for (what, volume) in [("figure", &fine), ("ball", &ball)] {
        let mut points = Vec::new();
        for (origin, direction, reach) in rays(volume) {
            if let Some(hit) = raycast(volume, origin, direction, reach) {
                for step in -40..40 {
                    points.push(
                        hit.position + direction * (step as f32 * 0.07 * volume.voxel_size()),
                    );
                }
            }
        }
        let count = points.len() as f64;
        let reads: [(&str, &dyn Fn() -> u64); 3] = [
            ("by the volume", &|| {
                let mut sum = 0xcbf2_9ce4_8422_2325_u64;
                points.iter().for_each(|at| fold(&mut sum, volume.sample_world(*at)));
                sum
            }),
            ("by a sampler a read", &|| {
                let mut sum = 0xcbf2_9ce4_8422_2325_u64;
                points.iter().for_each(|at| fold(&mut sum, volume.sampler().sample(*at)));
                sum
            }),
            ("by one sampler kept", &|| {
                let mut sum = 0xcbf2_9ce4_8422_2325_u64;
                let mut sampler = volume.sampler();
                points.iter().for_each(|at| fold(&mut sum, sampler.sample(*at)));
                sum
            }),
        ];
        for (how, read) in reads {
            let sum = read();
            let (least, median) = timed(|| _ = std::hint::black_box(read()));
            println!(
                "a read in turn, {what}, {how}: {:.1} ns least, {:.1} median ({} reads), sum \
                 {sum:016x}",
                least * 1.0e6 / count,
                median * 1.0e6 / count,
                points.len()
            );
        }
        let gradients: [(&str, &dyn Fn() -> u64); 2] = [
            ("by the volume", &|| {
                let mut sum = 0xcbf2_9ce4_8422_2325_u64;
                for at in points.iter().step_by(8) {
                    volume.gradient_world(*at).to_array().iter().for_each(|v| fold(&mut sum, *v));
                }
                sum
            }),
            ("by one sampler kept", &|| {
                let mut sum = 0xcbf2_9ce4_8422_2325_u64;
                let mut sampler = volume.sampler();
                for at in points.iter().step_by(8) {
                    sampler.gradient(*at).to_array().iter().for_each(|v| fold(&mut sum, *v));
                }
                sum
            }),
        ];
        for (how, gradient) in gradients {
            let sum = gradient();
            let (least, median) = timed(|| _ = std::hint::black_box(gradient()));
            println!(
                "a gradient in turn, {what}, {how}: {:.1} ns least, {:.1} median, sum {sum:016x}",
                least * 1.0e6 / (count / 8.0),
                median * 1.0e6 / (count / 8.0),
            );
        }
    }
}
