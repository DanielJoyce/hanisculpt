// SPDX-License-Identifier: AGPL-3.0-only

//! What it costs to rebuild a body's field on another lattice: a resample
//! finer, a little finer and coarser, a quarter turn and a free one, a scale,
//! a shift by part of a brick, and a twist (issue 667). And what it costs to
//! put the distances back after one of them ([`Volume::redistance`], issue
//! 687): the rows that begin "distances after".
//!
//! ```text
//! cargo run --release -p hani-core --example rebuild_costs
//! RAYON_NUM_THREADS=1 cargo run --release -p hani-core --example rebuild_costs -- 2 half turn
//! ```
//!
//! The first word after it is how many runs of each row are timed, seven if
//! there is none, and the rest pick the rows with any of them in the name.
//!
//! On three balls at 0.125 mm a voxel: one 30 mm in radius with no mask and no
//! paint, so that what is timed is the field; the same one painted all over
//! and half masked, the rows that begin "painted"; and one of 3 mm painted and
//! masked the same way, "small". And a taper of a plate half a voxel thick
//! (issue 682). The rows that begin "coarser" take the first ball, and the same
//! one sculpted, to a larger voxel, and smooth what came of it (issue 681); and
//! a rippled one of 0.0625 mm, to a larger voxel alone (issue 729).
//! Each row is the least and the median of the
//! runs, and beside them the processor time a run took over every thread
//! (Linux only, from the kernel's count of hundredths of a second). It uses
//! the public interface alone, so the same file times the tree before a
//! change.
//!
//! Each row also prints how many bricks it made of each kind, full and of one
//! value, and a sum of every bit in them: the same before and after a change
//! is the same answer.

use glam::{IVec3, Quat, Vec3};
use web_time::Instant;

use hani_core::brick::{BrickCoord, INSIDE, OUTSIDE};
use hani_core::deform::{Axis, DeformKind, Deformation};
use hani_core::form::level_for;
use hani_core::orientation::{AxisRotation, Facing};
use hani_core::paint::field::PaintRegion;
use hani_core::pyramid::FormPyramid;
use hani_core::region::FieldRegion;
use hani_core::{Brush, BrushDirection, BrushKind, BrushScratch, Similarity, Stamp, Volume};

/// Every bit of `value` into `sum`.
fn fold(sum: &mut u64, value: u32) {
    *sum = (*sum ^ u64::from(value)).wrapping_mul(0x0000_0100_0000_01b3);
}

/// Which bricks a volume stores, and every bit of its field, its mask and its
/// paint in them.
fn sum_of(volume: &Volume) -> u64 {
    let mut coords: Vec<BrickCoord> =
        volume.brick_coords().chain(volume.mask().brick_coords()).collect();
    coords.sort();
    coords.dedup();
    let masked = !volume.mask().is_free();
    let mut sum = 0xcbf2_9ce4_8422_2325_u64;
    let mut region = FieldRegion::new();
    let mut paint = PaintRegion::default();
    for coord in coords {
        coord.0.to_array().iter().for_each(|at| fold(&mut sum, *at as u32));
        let (lo, hi) = (coord.origin(), coord.max_voxel());
        volume.snapshot(lo, hi, &mut region);
        volume.snapshot_paint(lo, hi, &mut paint);
        for z in lo.z..=hi.z {
            for y in lo.y..=hi.y {
                for x in lo.x..=hi.x {
                    let voxel = IVec3::new(x, y, z);
                    fold(&mut sum, region.get(voxel).to_bits());
                    fold(&mut sum, u32::from_le_bytes(paint.get(voxel)));
                    if masked {
                        fold(&mut sum, u32::from(volume.mask().at(voxel)));
                    }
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

/// Whether the words after the first pick the row `what`.
fn wanted(what: &str) -> bool {
    let picked: Vec<String> = std::env::args().skip(2).collect();
    picked.is_empty() || picked.iter().any(|word| what.contains(word.as_str()))
}

fn row(what: &str, make: impl Fn() -> Volume) {
    row_of(what, || (), |()| make());
}

/// A row that times `make` alone, of what `ready` hands it: `ready` is run
/// again for each run and is not in the time.
fn row_of<T>(what: &str, ready: impl Fn() -> T, make: impl Fn(T) -> Volume) {
    if !wanted(what) {
        return;
    }
    let runs = std::env::args().nth(1).and_then(|word| word.parse().ok()).unwrap_or(7).max(1);
    let made = make(ready());
    let (stats, sum) = (made.stats(), sum_of(&made));
    drop(made);
    let mut times = Vec::new();
    let mut busy = 0.0;
    for _ in 0..runs {
        let from = ready();
        let (began, was) = (Instant::now(), processor());
        let made = std::hint::black_box(make(from));
        times.push(began.elapsed().as_secs_f64() * 1000.0);
        busy += processor() - was;
        drop(made);
    }
    times.sort_by(f64::total_cmp);
    println!(
        "{what}: {:.1} ms least, {:.1} median, {:.0} of processor (field {} + {}, mask {} + {}, \
         paint {} + {}), sum {sum:016x}",
        times[0],
        times[runs / 2],
        busy / runs as f64,
        stats.dense_bricks,
        stats.uniform_bricks,
        stats.mask_dense_bricks,
        stats.mask_bricks - stats.mask_dense_bricks,
        stats.paint_dense_bricks,
        stats.paint_bricks - stats.paint_dense_bricks
    );
}

fn ball(radius: f32) -> Volume {
    let mut ball = Volume::new(0.125);
    ball.seed_sphere(Vec3::ZERO, radius);
    ball
}

/// A ball with a colour of its own every eight voxels all over it, and masked
/// on one side of a feathered edge through its middle.
fn painted(radius: f32) -> Volume {
    let mut ball = ball(radius);
    let coords: Vec<BrickCoord> = ball.brick_coords().collect();
    ball.begin_stroke();
    for coord in &coords {
        ball.edit_paint(coord.origin(), coord.max_voxel(), |cell, _, _, _| {
            let level = |at: i32| (at.div_euclid(8).rem_euclid(510) - 255).unsigned_abs() as u8;
            [level(cell.x), level(cell.y), level(cell.z), u8::MAX]
        });
        ball.edit_mask(coord.origin(), coord.max_voxel(), |cell, _, _| {
            ((0.5 - cell.x as f32 / 8.0).clamp(0.0, 1.0) * 255.0) as u8
        });
    }
    ball.end_stroke();
    ball
}

/// A plate `thick` voxels through along Y and 40 mm square.
fn plate(thick: f32) -> Volume {
    let half = Vec3::new(20.0, thick * 0.0625, 20.0);
    let mut plate = Volume::new(0.125);
    plate.edit_box(Vec3::new(-21.0, -1.0, -21.0), Vec3::new(21.0, 1.0, 21.0), move |p, _| {
        let outside = p.abs() - half;
        let distance = outside.max(Vec3::ZERO).length() + outside.max_element().min(0.0);
        (distance / 0.125).clamp(INSIDE, OUTSIDE)
    });
    plate
}

fn main() {
    let bare = ball(30.0);
    println!("the ball: {} dense bricks", bare.stats().dense_bricks);
    rows("", &bare);
    let twist = Deformation { kind: DeformKind::Twist, axis: Axis::Y, amount: 90.0 };
    row("twist by 90 degrees", || bare.deformed(twist).expect("a surface"));

    // Shorter than a brick along the axis of the taper (issue 682).
    let plate = plate(0.5);
    let taper = Deformation { kind: DeformKind::Taper, axis: Axis::Y, amount: 0.5 };
    row("a plate of half a voxel, tapered", || plate.deformed(taper).expect("a surface"));

    let painted_ball = painted(30.0);
    rows("painted: ", &painted_ball);
    row("painted: twist by 90 degrees", || painted_ball.deformed(twist).expect("a surface"));

    rows("small: ", &painted(3.0));

    coarser("coarser: the ball", &bare);
    coarser("coarser: sculpted", &sculpted());
    if wanted("coarser: rippled") {
        let rippled = rippled();
        println!("the rippled ball: {} dense bricks", rippled.stats().dense_bricks);
        for ratio in [1.11, 1.5, 2.0, 3.0] {
            let to = rippled.voxel_size() * ratio;
            row(&format!("coarser: rippled, to {ratio} times"), || rippled.resampled(to));
        }
    }

    distances("distances after ", &bare);
    distances("small: distances after ", &ball(3.0));
}

/// A body to a larger voxel, and the whole of what that made smoothed once: a
/// pass over every brick it holds in detail (issue 681).
fn coarser(which: &str, body: &Volume) {
    for ratio in [1.11, 1.5, 2.0] {
        let to = body.voxel_size() * ratio;
        row(&format!("{which}, to {ratio} times"), || body.resampled(to));
        row_of(
            &format!("{which}, to {ratio} times, then smoothed"),
            || body.resampled(to),
            |mut coarse: Volume| {
                coarse.smooth_all_over(0.5);
                coarse
            },
        );
    }
}

/// A ball 30 mm in radius with ripples round it, at half the voxel of the
/// others: four times their surface (issue 729).
fn rippled() -> Volume {
    let mut ball = Volume::new(0.0625);
    ball.edit_box(Vec3::splat(-31.0), Vec3::splat(31.0), |at, _| {
        let surface = 30.0 + 0.25 * (at.y * 2.0).cos();
        ((at.length() - surface) / 0.0625).clamp(INSIDE, OUTSIDE)
    });
    // True distances, and an inside held as one value a brick.
    ball.redistance();
    ball
}

/// The ball with rings of Draw and of Crease laid round it.
fn sculpted() -> Volume {
    let mut body = ball(30.0);
    let mut scratch = BrushScratch::new();
    for ring in 0..5 {
        let up = (ring as f32 - 2.0) * 0.45;
        let kind = if ring % 2 == 0 { BrushKind::Draw } else { BrushKind::Pinch };
        let brush = Brush { kind, radius: 3.0, strength: 0.8, ..Brush::default() };
        for step in 0..60 {
            let turn = step as f32 / 60.0 * std::f32::consts::TAU;
            let normal = Vec3::new(turn.cos() * up.cos(), up.sin(), turn.sin() * up.cos());
            let stamp = Stamp::new(normal * 30.0, normal, BrushDirection::Add);
            brush.apply(&mut body, &stamp, &mut scratch);
        }
    }
    body
}

/// What the application does after each of these, and nothing of making them.
fn distances(which: &str, ball: &Volume) {
    let row = |what: &str, ready: &dyn Fn() -> Volume| {
        row_of(&format!("{which}{what}"), ready, |mut body: Volume| {
            body.redistance();
            body
        });
    };
    let twist = Deformation { kind: DeformKind::Twist, axis: Axis::Y, amount: 90.0 };
    let level = level_for(ball.voxel_size(), 2.0);
    let form = FormPyramid::build(ball, level + 2);
    row("a turn by 30 degrees", &|| ball.warped(placed(30.0, Vec3::ONE)));
    row("a scale by 1.5", &|| ball.warped(placed(0.0, Vec3::splat(1.5))));
    row("an uneven scale", &|| ball.warped(placed(0.0, Vec3::new(1.0, 0.6, 1.0))));
    row("a twist by 90 degrees", &|| ball.deformed(twist).expect("a surface"));
    row("an inflate by 0.5 mm", &|| ball.bulked(&form, level, 0.5).expect("a bulk"));
}

fn placed(turn: f32, scale: Vec3) -> Similarity {
    let axis = Vec3::new(1.0, 2.0, 3.0).normalize();
    let turn = Quat::from_axis_angle(axis, turn.to_radians());
    Similarity::about(Vec3::ZERO, turn, scale, Vec3::ZERO)
}

fn rows(which: &str, ball: &Volume) {
    let row = |what: &str, make: &dyn Fn() -> Volume| row(&format!("{which}{what}"), make);
    row("resample to half the voxel", &|| ball.resampled(0.0625));
    row("resample to nine tenths", &|| ball.resampled(0.1125));
    row("resample to twice the voxel", &|| ball.resampled(0.25));
    let quarter = AxisRotation::taking(Facing::Up, Facing::Front);
    row("turn by a quarter", &|| ball.rotated(quarter));
    row("turn by 30 degrees", &|| ball.warped(placed(30.0, Vec3::ONE)));
    row("scale by 1.5", &|| ball.warped(placed(0.0, Vec3::splat(1.5))));
    row("shift by part of a brick", &|| ball.shifted(IVec3::new(5, 3, 7)));
}
