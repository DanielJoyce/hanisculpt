// SPDX-License-Identifier: AGPL-3.0-only

//! What it costs to rebuild a body's field on another lattice: a resample
//! finer, a little finer and coarser, a turn, a scale, a shift by part of a
//! brick, and a twist (issue 667).
//!
//! ```text
//! cargo run --release -p hani-core --example rebuild_costs
//! RAYON_NUM_THREADS=1 cargo run --release -p hani-core --example rebuild_costs -- 2 half turn
//! ```
//!
//! The first word after it is how many runs of each row are timed, seven if
//! there is none, and the rest pick the rows with any of them in the name.
//!
//! On a ball 30 mm in radius at 0.125 mm a voxel, with no mask and no paint,
//! so that what is timed is the field. Each row is the least and the median
//! of the runs, and beside them the processor time a run took over every
//! thread (Linux only, from the kernel's count of hundredths of a second). It
//! uses the public interface alone, so the same file times the tree before a
//! change.
//!
//! Each row also prints how many bricks it made of each kind and a sum of
//! every bit of the field in them: the same before and after a change is the
//! same answer.

use glam::{IVec3, Quat, Vec3};
use web_time::Instant;

use hani_core::brick::BrickCoord;
use hani_core::deform::{Axis, DeformKind, Deformation};
use hani_core::region::FieldRegion;
use hani_core::{Similarity, Volume};

/// Every bit of `value` into `sum`.
fn fold(sum: &mut u64, value: u32) {
    *sum = (*sum ^ u64::from(value)).wrapping_mul(0x0000_0100_0000_01b3);
}

/// Which bricks a volume stores, and every bit of its field in them.
fn sum_of(volume: &Volume) -> u64 {
    let mut coords: Vec<BrickCoord> = volume.brick_coords().collect();
    coords.sort();
    let mut sum = 0xcbf2_9ce4_8422_2325_u64;
    let mut region = FieldRegion::new();
    for coord in coords {
        coord.0.to_array().iter().for_each(|at| fold(&mut sum, *at as u32));
        let (lo, hi) = (coord.origin(), coord.max_voxel());
        volume.snapshot(lo, hi, &mut region);
        for z in lo.z..=hi.z {
            for y in lo.y..=hi.y {
                for x in lo.x..=hi.x {
                    fold(&mut sum, region.get(IVec3::new(x, y, z)).to_bits());
                }
            }
        }
    }
    sum
}

/// The processor time this process has taken, over all its threads, in
/// milliseconds; nought where the kernel does not say.
fn processor() -> f64 {
    let Ok(stat) = std::fs::read_to_string("/proc/self/stat") else { return 0.0 };
    // After the name in brackets: the state is field 3, and the user's and
    // the system's time are fields 14 and 15, in hundredths of a second.
    let fields: Vec<&str> =
        stat.rsplit(')').next().unwrap_or_default().split_whitespace().collect();
    let at = |index: usize| fields.get(index).and_then(|f| f.parse::<f64>().ok()).unwrap_or(0.0);
    (at(11) + at(12)) * 10.0
}

fn row(what: &str, make: impl Fn() -> Volume) {
    let mut words = std::env::args().skip(1);
    let runs = words.next().and_then(|word| word.parse().ok()).unwrap_or(7).max(1);
    let picked: Vec<String> = words.collect();
    if !picked.is_empty() && !picked.iter().any(|word| what.contains(word.as_str())) {
        return;
    }
    let made = make();
    let (stats, sum) = (made.stats(), sum_of(&made));
    drop(made);
    let mut times = Vec::new();
    let mut busy = 0.0;
    for _ in 0..runs {
        let (began, was) = (Instant::now(), processor());
        let made = std::hint::black_box(make());
        times.push(began.elapsed().as_secs_f64() * 1000.0);
        busy += processor() - was;
        drop(made);
    }
    times.sort_by(f64::total_cmp);
    println!(
        "{what}: {:.1} ms least, {:.1} median, {:.0} of processor ({} dense bricks, {} of one \
         value), sum {sum:016x}",
        times[0],
        times[runs / 2],
        busy / runs as f64,
        stats.dense_bricks,
        stats.uniform_bricks
    );
}

fn main() {
    let mut ball = Volume::new(0.125);
    ball.seed_sphere(Vec3::ZERO, 30.0);
    println!("the ball: {} dense bricks", ball.stats().dense_bricks);

    row("resample to half the voxel", || ball.resampled(0.0625));
    row("resample to nine tenths", || ball.resampled(0.1125));
    row("resample to twice the voxel", || ball.resampled(0.25));
    let placed = |turn: f32, scale: f32| {
        let axis = Vec3::new(1.0, 2.0, 3.0).normalize();
        let turn = Quat::from_axis_angle(axis, turn.to_radians());
        Similarity::about(Vec3::ZERO, turn, Vec3::splat(scale), Vec3::ZERO)
    };
    row("turn by 30 degrees", || ball.warped(placed(30.0, 1.0)));
    row("scale by 1.5", || ball.warped(placed(0.0, 1.5)));
    row("shift by part of a brick", || ball.shifted(IVec3::new(5, 3, 7)));
    let twist = Deformation { kind: DeformKind::Twist, axis: Axis::Y, amount: 90.0 };
    row("twist by 90 degrees", || ball.deformed(twist).expect("a surface"));
}
