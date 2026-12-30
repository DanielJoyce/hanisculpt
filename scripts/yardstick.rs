// SPDX-License-Identifier: AGPL-3.0-only

//! The yardstick of `scripts/test_cost.py`: a small fixed piece of work, and
//! the milliseconds of processor time it took, which say how fast a runner is
//! while the tests run on it (issue 881).
//!
//! CI builds it with `rustc -O`, on its own. **The caps are in its units.** A
//! change here, the order of the four pieces included, is another yardstick,
//! and the caps want measuring again: two of the pieces without the others
//! took a sixth less and a quarter more than among them (docs/PERFORMANCE.md,
//! "A yardstick for the caps").

use std::hint::black_box;

/// The processor time of this process so far, in seconds.
fn processor() -> f64 {
    #[repr(C)]
    struct Time {
        seconds: i64,
        nanoseconds: i64,
    }
    extern "C" {
        fn clock_gettime(clock: i32, time: *mut Time) -> i32;
    }
    const CLOCK_PROCESS_CPUTIME_ID: i32 = 2;
    let mut time = Time { seconds: 0, nanoseconds: 0 };
    // SAFETY: `Time` is the `timespec` of 64-bit Linux, and `time` is one.
    let failed = unsafe { clock_gettime(CLOCK_PROCESS_CPUTIME_ID, &mut time) };
    assert_eq!(failed, 0, "this process's processor time was not to be had");
    time.seconds as f64 + time.nanoseconds as f64 * 1e-9
}

/// Passes over a cube of floats, each voxel from its six neighbours.
fn grid(n: usize, rounds: usize) {
    let mut a: Vec<f32> = (0..n * n * n).map(|i| (i % 97) as f32 * 0.01).collect();
    let mut b = a.clone();
    for _ in 0..rounds {
        for z in 1..n - 1 {
            for y in 1..n - 1 {
                for x in 1..n - 1 {
                    let i = (z * n + y) * n + x;
                    let s = a[i - 1] + a[i + 1] + a[i - n] + a[i + n] + a[i - n * n] + a[i + n * n];
                    b[i] = (s / 6.0 - a[i]).abs().sqrt().min(1.0) + a[i] * 0.5;
                }
            }
        }
        std::mem::swap(&mut a, &mut b);
    }
    black_box(&a);
}

/// Memory touched for the first time.
fn faults() {
    for _ in 0..4 {
        black_box(vec![1u8; 8 << 20]);
    }
}

/// A table filled, and many small allocations.
fn maps() {
    let mut m = std::collections::HashMap::new();
    for i in 0..60_000u64 {
        *m.entry(i.wrapping_mul(0x9E3779B97F4A7C15) >> 44).or_insert(0u64) += i;
    }
    black_box(m.values().sum::<u64>());
    let v: Vec<Box<[u8; 64]>> = (0..40_000).map(|i| Box::new([i as u8; 64])).collect();
    black_box(v.iter().map(|b| b[3] as u64).sum::<u64>());
}

fn main() {
    // A cube that fits the near caches, and one that does not.
    let pieces: [fn(); 4] = [|| grid(32, 60), || grid(128, 2), faults, maps];
    let began = processor();
    for piece in pieces {
        piece();
    }
    println!("{}", (processor() - began) * 1e3);
}
