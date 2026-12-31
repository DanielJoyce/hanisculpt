// SPDX-License-Identifier: AGPL-3.0-only

//! What each coat of COATS takes, on a ball whose shape nobody has read yet
//! and on one whose relief is worked out, and what the relief itself takes.
//!
//! ```text
//! cargo run --release -p hani-core --example coat_costs -- [VOXEL [RADIUS]]
//! ```
//!
//! Millimetres each. The least of three.

use std::time::Instant;

use glam::Vec3;
use hani_core::Volume;
use hani_core::paint::coats::{Spongechop, Zenithal};

fn ball(voxel: f32, radius: f32) -> Volume {
    let mut volume = Volume::new(voxel);
    volume.seed_sphere(Vec3::ZERO, radius);
    volume
}

fn least(what: &str, mut once: impl FnMut() -> f64) {
    let least = (0..3).map(|_| once()).fold(f64::MAX, f64::min);
    println!("  {what}: {least:.0} ms");
}

fn timed<T>(work: impl FnOnce() -> T) -> f64 {
    let began = Instant::now();
    let made = work();
    let took = began.elapsed().as_secs_f64() * 1000.0;
    drop(made);
    took
}

fn main() {
    let mut words = std::env::args().skip(1);
    let mut number =
        |usual: f32| words.next().map_or(usual, |word| word.parse().expect("a number"));
    let (voxel, radius) = (number(0.1), number(30.0));
    let source = ball(voxel, radius);
    println!(
        "a ball of {radius} mm at {voxel} mm: {} bricks of field, {} threads",
        source.stats().dense_bricks,
        rayon::current_num_threads()
    );
    let fresh = || ball(voxel, radius);
    let read = || {
        let volume = ball(voxel, radius);
        drop(volume.relief(volume.pooling_reach()));
        volume
    };
    least("the relief", || {
        let volume = fresh();
        timed(|| volume.relief(volume.pooling_reach()))
    });
    let of = |volume: Volume, coat: &dyn Fn(&mut Volume) -> bool| {
        let mut volume = volume;
        timed(|| assert!(coat(&mut volume), "no room"))
    };
    least("a base coat", || of(fresh(), &|volume| volume.base_coat([90, 20, 20])));
    least("a zenithal", || of(fresh(), &|volume| volume.zenithal(&Zenithal::default())));
    let chop = Spongechop { contrast: Some([150, 20, 20]), ..Spongechop::default() };
    least("a spongechop, the shape not read", || of(fresh(), &|volume| volume.spongechop(&chop)));
    least("a spongechop, the shape read", || of(read(), &|volume| volume.spongechop(&chop)));
}
