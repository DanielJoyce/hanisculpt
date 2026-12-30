// SPDX-License-Identifier: AGPL-3.0-only
//! A probe of issue 881, not to be kept.
use std::hint::black_box;
use std::time::Instant;
fn cpu() -> f64 {
    #[repr(C)]
    struct T { s: i64, n: i64 }
    extern "C" { fn clock_gettime(c: i32, t: *mut T) -> i32; }
    let mut t = T { s: 0, n: 0 };
    unsafe { clock_gettime(2, &mut t) };
    t.s as f64 + t.n as f64 * 1e-9
}
fn grid(n: usize, rounds: usize) {
    let mut a: Vec<f32> = (0..n * n * n).map(|i| (i % 97) as f32 * 0.01).collect();
    let mut b = a.clone();
    for _ in 0..rounds {
        for z in 1..n - 1 { for y in 1..n - 1 { for x in 1..n - 1 {
            let i = (z * n + y) * n + x;
            let s = a[i - 1] + a[i + 1] + a[i - n] + a[i + n] + a[i - n * n] + a[i + n * n];
            b[i] = (s / 6.0 - a[i]).abs().sqrt().min(1.0) + a[i] * 0.5;
        }}}
        std::mem::swap(&mut a, &mut b);
    }
    black_box(&a);
}
fn faults() { for _ in 0..4 { black_box(vec![1u8; 8 << 20]); } }
fn maps() {
    let mut m = std::collections::HashMap::new();
    for i in 0..60_000u64 { *m.entry(i.wrapping_mul(0x9E3779B97F4A7C15) >> 44).or_insert(0u64) += i; }
    black_box(m.values().sum::<u64>());
    let v: Vec<Box<[u8; 64]>> = (0..40_000).map(|i| Box::new([i as u8; 64])).collect();
    black_box(v.iter().map(|b| b[3] as u64).sum::<u64>());
}
fn main() {
    let _ = Instant::now();
    let kinds: [(&str, fn()); 4] = [("grid", || grid(32, 60)), ("big", || grid(128, 2)), ("faults", faults), ("maps", maps)];
    for (name, work) in kinds { let t = cpu(); work(); println!("{name} {}", cpu() - t); }
}
