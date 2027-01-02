// SPDX-License-Identifier: AGPL-3.0-only

//! What the relief of a wash takes of the memory and of the time, on a ball
//! of 30 mm in a coat with a wash over the whole of it: worked out here and
//! now, and in the background as entering the Paint workspace asks for it.
//!
//! ```text
//! cargo run --release -p hani-core --example what_a_relief_takes -- VOXEL REACH [RADIUS]
//! ```
//!
//! Millimetres each. Counted at the allocator.

use std::time::{Duration, Instant};

use glam::Vec3;
use hani_core::Volume;
use hani_core::paint::ball::{Relief, set_relief_in_background};
use hani_core::paint::layers::Blend;

#[path = "../tests/counting/mod.rs"]
mod counting;

use counting::{Took, counted};

const FRAME: Duration = Duration::from_micros(16_667);

fn mb(bytes: u64) -> f64 {
    bytes as f64 / f64::from(1 << 20)
}

fn say(what: &str, began: Instant, took: Took) {
    let ms = began.elapsed().as_secs_f64() * 1000.0;
    println!("  {what}: {ms:.0} ms, most {:.0} MB, kept {:.0} MB", mb(took.most), mb(took.kept));
}

/// The ball in a light coat with a dark wash over the whole of it.
fn washed(voxel: f32, radius: f32) -> Volume {
    let mut volume = Volume::new(voxel);
    volume.seed_sphere(Vec3::ZERO, radius);
    let (lo, hi) = volume.voxel_bounds(Vec3::splat(-radius - 1.0), Vec3::splat(radius + 1.0));
    volume.edit_paint(lo, hi, |_, _, _, _| [230, 225, 215, 255]);
    volume.add_layer("Wash", Blend::Wash).expect("room");
    volume.edit_paint(lo, hi, |_, _, _, _| [40, 30, 20, 255]);
    volume
}

fn main() {
    let mut words = std::env::args().skip(1);
    let mut number =
        |usual: f32| words.next().map_or(usual, |word| word.parse().expect("a number"));
    let (voxel, reach, radius) = (number(0.1), number(0.5), number(30.0));
    let mut volume = washed(voxel, radius);
    volume.set_pooling_reach(reach);
    let stats = volume.stats();
    let charge = hani_core::project::charged_body(&volume);
    println!(
        "a ball of {radius} mm at {voxel} mm, a rolling ball of {} mm: {} bricks of field, {:.0} MB \
         charged ({:.0} of them paint)",
        volume.pooling_reach(),
        stats.dense_bricks,
        mb(charge.total()),
        mb(charge.paint)
    );
    for _ in 0..2 {
        let began = Instant::now();
        let (relief, took) = counted(|| Relief::build(&volume, reach));
        say("the whole of it here and now", began, took);
        println!("    {:.0} MB by its own count", mb(relief.resident_bytes() as u64));
    }

    // As entering the Paint workspace asks for it, with the pooling's ball
    // alone and with those of three touches that read the shape besides.
    set_relief_in_background(true);
    entered(&mut volume, "entering Paint, in the background");
    drop(volume);
    let mut volume = washed(voxel, radius);
    volume.set_pooling_reach(reach);
    for more in [1.25, 1.5, 2.0] {
        let at = Vec3::new(0.0, radius, 0.0);
        let _ = volume.relief_ready(reach * more, at, at + Vec3::splat(voxel));
    }
    entered(&mut volume, "with the balls of three touches besides");
}

fn entered(volume: &mut Volume, what: &str) {
    let mut longest = 0.0_f64;
    let began = Instant::now();
    let ((), took) = counted(|| {
        volume.ask_relief_ahead();
        loop {
            let frame = Instant::now();
            let news = volume.pump_relief(1);
            longest = longest.max(frame.elapsed().as_secs_f64() * 1000.0);
            if !news.waiting {
                break;
            }
            std::thread::sleep(FRAME.saturating_sub(frame.elapsed()));
        }
    });
    say(what, began, took);
    println!("    the longest frame {longest:.1} ms");
}
