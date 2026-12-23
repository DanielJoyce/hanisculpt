// SPDX-License-Identifier: AGPL-3.0-only

//! A lump on rough ground comes down with the rest (issue 274).
//!
//! The maintainer, 2026-12-04: "Smoothing over a very rough surface tends
//! to leave behind chunky bits that stick up for a bit before dissolving
//! completely." The fixtures are the ticket's: ground on a plane and on the
//! top of a ball of 60 voxels, with bumps of the profile `(1 - t²)²` on it,
//! 4, 8 and 12 voxels high, and a stroke of Smooth back and forth over
//! them, a stamp each quarter radius, in frames of two stamps, with brushes
//! of 12 and 30 voxels.

use super::frame_tests::health;
use super::*;
use crate::brush::{Brush, BrushDirection, BrushKind, BrushScratch, Stamp};

/// What the rough ground lies on.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Ground {
    /// Flat ground, the stroke along X.
    Plane,
    /// The top of a ball of [`BALL`] voxels, the stroke over its top.
    Ball,
}

/// The ball's radius, in voxels.
const BALL: f32 = 60.0;

/// Where the middle of the stroke meets the ground: off the lattice, and by
/// the origin, where the renderer's `a_hani_file_to_look_at` looks.
const MIDDLE: Vec3 = Vec3::new(0.3, 0.6, 0.1);

/// The middle of the ball.
const CENTRE: Vec3 = Vec3::new(MIDDLE.x, MIDDLE.y - BALL, MIDDLE.z);

impl Ground {
    /// The point `along` the stroke, `across` it and `above` the ground.
    fn point(self, along: f32, across: f32, above: f32) -> Vec3 {
        match self {
            Ground::Plane => MIDDLE + Vec3::new(along, above, across),
            Ground::Ball => {
                let (turn, lean) = (along / BALL, across / BALL);
                let towards =
                    Vec3::new(lean.cos() * turn.sin(), lean.cos() * turn.cos(), lean.sin());
                CENTRE + towards * (BALL + above)
            }
        }
    }

    /// Where a point is: along the stroke, across it and above the ground.
    fn place(self, point: Vec3) -> (f32, f32, f32) {
        match self {
            Ground::Plane => {
                let d = point - MIDDLE;
                (d.x, d.z, d.y)
            }
            Ground::Ball => {
                let d = point - CENTRE;
                let far = d.length().max(1.0e-6);
                ((d.x).atan2(d.y) * BALL, (d.z / far).clamp(-1.0, 1.0).asin() * BALL, far - BALL)
            }
        }
    }
}

/// Rough ground: how high it stands at each quarter voxel along and across.
struct Rough {
    ground: Ground,
    /// Half of how far the heights reach along and across, in voxels.
    half: (f32, f32),
    wide: usize,
    heights: Vec<f32>,
    /// The tallest a bump stands.
    high: f32,
}

impl Rough {
    /// The ticket's rough ground under a stroke `long` voxels long of a
    /// brush of `radius`: bumps of 4 to 16 voxels across, half to whole of
    /// `high` voxels, a third of them pits, about one to 79 square voxels.
    /// Where bumps meet they add.
    fn scattered(ground: Ground, high: f32, radius: f32, long: f32, seed: u64) -> Self {
        let half = (0.5 * long + radius, radius + 8.0);
        let count = (4.0 * half.0 * half.1 / 79.0) as usize;
        let mut state = seed | 1;
        let mut next = move || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state >> 40) as f32 / (1u64 << 24) as f32
        };
        let bumps: Vec<(f32, f32, f32, f32)> = (0..count)
            .map(|_| {
                let across = 4.0 + 12.0 * next();
                let tall =
                    high * (0.5 + 0.5 * next()) * if next() < 1.0 / 3.0 { -1.0 } else { 1.0 };
                // Wholly inside the ground the heights cover.
                let u = (2.0 * next() - 1.0) * (half.0 - 0.5 * across);
                let v = (2.0 * next() - 1.0) * (half.1 - 0.5 * across);
                (u, v, 0.5 * across, tall)
            })
            .collect();
        Self::of(ground, half, &bumps)
    }

    /// One bump `across` voxels wide and `high` tall, `aside` of the middle
    /// of a stroke a radius each way of a brush of `radius`.
    fn lone(ground: Ground, (across, high): (f32, f32), aside: f32, radius: f32) -> Self {
        Self::of(ground, (2.0 * radius, radius + 8.0), &[(0.4, aside, 0.5 * across, high)])
    }

    /// The ground with these bumps: (along, across, half its width, how
    /// tall; a pit is less than nought).
    fn of(ground: Ground, half: (f32, f32), bumps: &[(f32, f32, f32, f32)]) -> Self {
        let wide = (8.0 * half.0) as usize + 1;
        let deep = (8.0 * half.1) as usize + 1;
        let mut heights = vec![0.0; wide * deep];
        for (at, height) in heights.iter_mut().enumerate() {
            let u = (at % wide) as f32 * 0.25 - half.0;
            let v = (at / wide) as f32 * 0.25 - half.1;
            for &(bu, bv, reach, tall) in bumps {
                let t2 = ((u - bu) * (u - bu) + (v - bv) * (v - bv)) / (reach * reach);
                if t2 < 1.0 {
                    *height += tall * (1.0 - t2) * (1.0 - t2);
                }
            }
        }
        let high = heights.iter().fold(0.0, |most: f32, height| most.max(height.abs()));
        Self { ground, half, wide, heights, high }
    }

    /// How high the ground stands at a place, nought past where it reaches.
    fn height(&self, along: f32, across: f32) -> f32 {
        let (u, v) = ((along + self.half.0) * 4.0, (across + self.half.1) * 4.0);
        let deep = self.heights.len() / self.wide;
        if u < 0.0 || v < 0.0 || u >= (self.wide - 1) as f32 || v >= (deep - 1) as f32 {
            return 0.0;
        }
        let (i, k) = (u as usize, v as usize);
        let (fu, fv) = (u - i as f32, v - k as f32);
        let at = |i: usize, k: usize| self.heights[i + k * self.wide];
        let near = at(i, k) + (at(i + 1, k) - at(i, k)) * fu;
        let far = at(i, k + 1) + (at(i + 1, k + 1) - at(i, k + 1)) * fu;
        near + (far - near) * fv
    }

    /// Above any of it: where a search for the surface starts from.
    fn top(&self) -> f32 {
        self.high + 6.0
    }

    /// The ground as a body: its distance made one by [`Volume::redistance`].
    fn body(&self) -> Volume {
        let mut volume = Volume::new(1.0);
        let reach = self.high + 2.0 * NARROW_BAND;
        let field = |position: Vec3| {
            let (u, v, above) = self.ground.place(position);
            let here = self.height(u, v);
            let du = self.height(u + 0.5, v) - self.height(u - 0.5, v);
            let dv = self.height(u, v + 0.5) - self.height(u, v - 0.5);
            ((above - here) / (1.0 + du * du + dv * dv).sqrt()).clamp(INSIDE, OUTSIDE)
        };
        match self.ground {
            Ground::Plane => {
                // As deep as the brush's ball reaches under the ground.
                let deep = self.half.1 + 4.0;
                let wide = Vec3::new(self.half.0 + 12.0, 0.0, self.half.1 + 12.0);
                let (lo, hi) = volume
                    .voxel_bounds(MIDDLE - wide - Vec3::Y * deep, MIDDLE + wide + Vec3::Y * reach);
                volume.edit_voxels(lo, hi, |_, position, _| field(position));
            }
            Ground::Ball => {
                volume.seed_sphere(CENTRE, BALL);
                let far = Vec3::new(self.half.0 + 4.0, reach, self.half.1 + 4.0);
                let top = CENTRE + Vec3::Y * BALL;
                let (lo, hi) = volume.voxel_bounds(top - far - Vec3::Y * 0.5 * BALL, top + far);
                volume.edit_voxels(lo, hi, |_, position, value| {
                    let d = position - CENTRE;
                    if d.y < 0.0 || (d.length() - BALL).abs() > reach {
                        return value;
                    }
                    field(position)
                });
            }
        }
        volume.redistance();
        volume.take_dirty(&mut Vec::new());
        volume
    }
}

/// How high the surface stands over the ground at a place: its highest
/// crossing under `top`.
fn stands(volume: &Volume, ground: Ground, along: f32, across: f32, top: f32) -> f32 {
    let at = |above: f32| volume.sample_world(ground.point(along, across, above));
    let mut high = top;
    while high > -top - 8.0 && at(high - 0.5) > 0.0 {
        high -= 0.5;
    }
    let mut low = high - 0.5;
    for _ in 0..24 {
        let middle = 0.5 * (low + high);
        if at(middle) > 0.0 { high = middle } else { low = middle }
    }
    0.5 * (low + high)
}

/// How tall the surface stands at its tallest within a voxel of a place.
fn top_of(volume: &Volume, ground: Ground, along: f32, across: f32, top: f32) -> f32 {
    let mut tallest = f32::MIN;
    for i in -1..=1 {
        for k in -1..=1 {
            tallest = tallest.max(stands(volume, ground, along + i as f32, across + k as f32, top));
        }
    }
    tallest
}

/// One pass of Smooth along the middle, from `ends.0` to `ends.1`, a stamp
/// each quarter radius, on the surface and facing it, in frames of two
/// stamps as the application lays them. `after` is told of each frame.
fn pass(
    volume: &mut Volume,
    ground: Ground,
    brush: &Brush,
    ends: (f32, f32),
    top: f32,
    scratch: &mut BrushScratch,
    mut after: impl FnMut(&Volume),
) {
    scratch.smooth_by_frames(true);
    let steps = ((ends.1 - ends.0).abs() / (brush.radius / 4.0)).round() as i32;
    for step in 0..=steps {
        let along = ends.0 + (ends.1 - ends.0) * step as f32 / steps as f32;
        let point = ground.point(along, 0.0, stands(volume, ground, along, 0.0, top));
        let normal = volume.gradient_world(point);
        let normal = if normal.length() > 0.0 { normal } else { Vec3::Y };
        brush.apply(volume, &Stamp::new(point, normal, BrushDirection::Add), scratch);
        if step % 2 == 1 || step == steps {
            scratch.finish_frame(volume);
            after(volume);
        }
    }
}

fn smooth(radius: f32, strength: f32) -> Brush {
    Brush { kind: BrushKind::Smooth, radius, strength, ..Brush::default() }
}

/// How tall a lone lump eight voxels across stands at the end of each frame
/// of four passes of Smooth at 0.4, back and forth a radius each way: a
/// line a pass, each beginning with how tall it stood before the pass.
fn lone_lump_by_frames(ground: Ground, high: f32, aside: f32, radius: f32) -> Vec<Vec<f32>> {
    let rough = Rough::lone(ground, (8.0, high), aside, radius);
    let mut volume = rough.body();
    let top = rough.top();
    let brush = smooth(radius, 0.4);
    let mut scratch = BrushScratch::new();
    (0..4)
        .map(|pass_number| {
            let ends = if pass_number % 2 == 0 { (-radius, radius) } else { (radius, -radius) };
            let mut frames = vec![top_of(&volume, ground, 0.4, aside, top)];
            pass(&mut volume, ground, &brush, ends, top, &mut scratch, |volume| {
                frames.push(top_of(volume, ground, 0.4, aside, top))
            });
            frames
        })
        .collect()
}

/// The most of a lump's first height that one frame may take. Measured on
/// 2026-12-23 over the sixteen rows of the two tests: 0.28 at the most (the
/// lumps 4 high, which a frame of two stamps may bring down two voxels),
/// and 0.19 of the lump as tall as the brush of 12 is wide to its middle.
/// The law before issue 274 took 0.42 to 0.69, and the same carrying read
/// by a normal made a unit length 0.35 to 0.40 of the lumps 4 high.
const MOST_IN_A_FRAME: f32 = 0.32;

/// The least of a lump's first height that a pass takes while the lump
/// stands over a voxel. Little, since a lump beside the line has its top by
/// the rim of the brush's ball, where a stamp weighs little.
const LEAST_IN_A_PASS: f32 = 0.01;

/// The rule of issue 274, for one ground: a lump under the brush is lower
/// after every pass, by [`LEAST_IN_A_PASS`] of its height at the least
/// while it stands over a voxel, is never higher after a frame than before
/// it, and loses no more than [`MOST_IN_A_FRAME`] of its height in any one
/// frame. Lumps of 4, 8 and 12 voxels under the middle of brushes of 12 and
/// 30, and one of 8 beside the line, 0.45 of the radius off.
///
/// Each of the two tests takes six to ten seconds: sixteen bodies, the
/// ticket's ball of 60 voxels among them, are each made a distance field
/// whole before the stroke, as the ticket's fixture is.
fn lumps_come_down_on(ground: Ground) {
    let mut faults = Vec::new();
    for radius in [12.0_f32, 30.0] {
        for (high, aside) in [(4.0_f32, 0.3), (8.0, 0.3), (12.0, 0.3), (8.0, 0.45 * radius + 0.3)] {
            let passes = lone_lump_by_frames(ground, high, aside, radius);
            let first = passes[0][0];
            let what = format!("{ground:?}, {high} high, {aside:.1} aside, brush {radius}");
            let by_pass: Vec<String> =
                passes.iter().map(|frames| format!("{:.2}", frames[frames.len() - 1])).collect();
            let most = passes
                .iter()
                .flat_map(|frames| frames.windows(2).map(|pair| pair[0] - pair[1]))
                .fold(0.0_f32, f32::max);
            println!(
                "{what}: {first:.2}, then by pass {}; most in a frame {most:.2}, {:.2} of it",
                by_pass.join(" "),
                most / first
            );
            for (number, frames) in passes.iter().enumerate() {
                let (before, after) = (frames[0], frames[frames.len() - 1]);
                let pass = number + 1;
                if before >= 1.0 && after > before - LEAST_IN_A_PASS * first {
                    faults.push(format!("{what}: pass {pass} left it at {after} of {before}"));
                }
                for pair in frames.windows(2) {
                    if pair[1] > pair[0] + 0.05 {
                        faults
                            .push(format!("{what}: pass {pass} raised {} to {}", pair[0], pair[1]));
                    }
                    if pair[0] - pair[1] > MOST_IN_A_FRAME * first {
                        faults.push(format!(
                            "{what}: a frame of pass {pass} took it from {} to {}, of {first}",
                            pair[0], pair[1]
                        ));
                    }
                }
            }
        }
    }
    assert!(faults.is_empty(), "{} faults:\n{}", faults.len(), faults.join("\n"));
}

#[test]
fn a_lump_on_a_plane_comes_down_pass_by_pass_and_never_goes_whole() {
    lumps_come_down_on(Ground::Plane);
}

#[test]
fn a_lump_on_a_ball_comes_down_pass_by_pass_and_never_goes_whole() {
    lumps_come_down_on(Ground::Ball);
}

/// The ticket's rough ground, bumps up to 12 high on a plane, under four
/// passes of a brush of 12 at 0.8: no two neighbours come out more than 1.5
/// apart that were not.
#[test]
fn rough_ground_under_a_strong_smooth_keeps_its_band() {
    let (radius, long) = (12.0, 80.0);
    let rough = Rough::scattered(Ground::Plane, 12.0, radius, long, 0x274);
    let mut volume = rough.body();
    let top = rough.top();
    // All that stands on the ground, and under it as deep as the brush's
    // ball goes: not the underside of the slab the ground is the top of.
    let far = Vec3::new(0.5 * long + radius, 0.0, radius);
    let (lo, hi) = volume.voxel_bounds(
        MIDDLE - far - Vec3::Y * (radius + NARROW_BAND + 1.0),
        MIDDLE + far + Vec3::Y * (rough.high + NARROW_BAND + 1.0),
    );
    let torn = |volume: &Volume| health(volume, lo, hi).2;
    let before = torn(&volume);
    let mut scratch = BrushScratch::new();
    for pass_number in 0..4 {
        let half = if pass_number % 2 == 0 { 0.5 * long } else { -0.5 * long };
        let brush = smooth(radius, 0.8);
        pass(&mut volume, Ground::Plane, &brush, (-half, half), top, &mut scratch, |_| {});
        let after = torn(&volume);
        println!(
            "pass {}: {after} neighbours more than 1.5 apart, {before} before",
            pass_number + 1
        );
        assert!(
            after <= before,
            "after pass {}: {after} neighbours more than 1.5 apart, {before} before the stroke",
            pass_number + 1
        );
    }
}

/// Not a test: three of the fixtures written as `.hani` files where
/// `HANI_DUMP_BODIES` says, before the stroke and after its second and
/// fourth pass, for the renderer's `a_hani_file_to_look_at` to draw.
///
/// ```text
/// HANI_DUMP_BODIES=/some/folder cargo test -p hani-core --lib \
///     rough_ground_to_look_at -- --ignored
/// ```
#[test]
#[ignore = "bodies to look at, run by hand with HANI_DUMP_BODIES set"]
fn rough_ground_to_look_at() {
    let Some(folder) = std::env::var_os("HANI_DUMP_BODIES") else {
        return;
    };
    let folder = std::path::PathBuf::from(folder);
    let write = |name: &str, volume: &Volume| {
        let doc = crate::Document::from_volume(volume.shape_only());
        let mut bytes = Vec::new();
        crate::project::write(&mut bytes, &doc, &Default::default()).expect("written");
        std::fs::write(folder.join(format!("{name}.hani")), bytes).expect("a file");
    };
    let fixtures = [
        ("plane-lump-12", Rough::lone(Ground::Plane, (8.0, 12.0), 0.3, 12.0)),
        ("ball-lump-8-aside", Rough::lone(Ground::Ball, (8.0, 8.0), 5.7, 12.0)),
        ("plane-rough-8", Rough::scattered(Ground::Plane, 8.0, 12.0, 24.0, 0x274)),
    ];
    for (name, rough) in fixtures {
        let radius = 12.0;
        let mut volume = rough.body();
        let top = rough.top();
        write(&format!("{name}-0-before"), &volume);
        let mut scratch = BrushScratch::new();
        for pass_number in 1..=4 {
            let half = if pass_number % 2 == 1 { radius } else { -radius };
            let brush = smooth(radius, 0.4);
            pass(&mut volume, rough.ground, &brush, (-half, half), top, &mut scratch, |_| {});
            if pass_number % 2 == 0 {
                write(&format!("{name}-{pass_number}-passes"), &volume);
            }
        }
    }
}
