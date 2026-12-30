// SPDX-License-Identifier: AGPL-3.0-only

//! What a drag of Move of many steps leaves, laid as one warp (issue 860): a
//! solid ball in one piece, a smooth wake, and a surface nearer to where the
//! steps take it than the same steps laid one after another.

use glam::IVec3;

use super::compound::{Profile, Shape};
use super::*;

const RADIUS: f32 = 20.0;
const BALL: f32 = 75.0;

/// Where on the ball the Move takes hold.
const HELD: Vec3 = Vec3::new(0.0, 0.0, BALL);

/// What is looked at of the volume: all that a drag of [`FAR`] can reach.
const LO: IVec3 = IVec3::new(-52, -30, 40);
const HI: IVec3 = IVec3::new(68, 30, 150);

/// How far the drags go, over twice the radius.
const FAR: f32 = 45.0;

/// The share that [`mask_behind`] protects, at `x` along the drag.
fn behind(x: f32, feather: f32) -> f32 {
    let share = (-x / feather).clamp(0.0, 1.0);
    share * share * (3.0 - 2.0 * share)
}

/// A mask over what is behind the drag, from full at `feather` voxels behind
/// the middle to none in front of it.
fn mask_behind(volume: &mut Volume, feather: f32) {
    for x in -45..=0 {
        let share = behind(x as f32, feather);
        for (y, z) in (-30..=30).flat_map(|y| (45..=85).map(move |z| (y, z))) {
            volume.mask_mut_unrecorded().write(IVec3::new(x, y, z), (share * 255.0) as u8);
        }
    }
}

/// The ball with its bumps, and where asked a mask ([`mask_behind`]).
fn ball(feather: Option<f32>) -> Volume {
    let mut volume = Volume::new(1.0);
    volume.seed_sphere(Vec3::ZERO, BALL);
    let mut scratch = BrushScratch::new();
    let poke = Brush { kind: BrushKind::Draw, radius: 5.0, strength: 1.0, ..Brush::default() };
    for (i, j) in (-5..=6).flat_map(|i| (-3..=3).map(move |j| (i, j))) {
        let (x, y) = (i as f32 * 9.0, j as f32 * 9.0);
        let at = Vec3::new(x, y, (BALL * BALL - x * x - y * y).sqrt());
        for _ in 0..4 {
            let stamp = Stamp::new(at, at.normalize(), BrushDirection::Add);
            poke.apply(&mut volume, &stamp, &mut scratch);
        }
    }
    if let Some(feather) = feather {
        mask_behind(&mut volume, feather);
    }
    volume
}

/// Drag what is at [`HELD`] by `way`, as one gesture or as one for each step.
/// How many steps, and where the material was left.
fn dragged(volume: &mut Volume, plateau: f32, way: Vec3, step_by_step: bool) -> (usize, Vec3) {
    let brush = Brush { kind: BrushKind::Move, radius: RADIUS, strength: 1.0, ..Brush::default() };
    let profile = Profile { shape: Shape::Smooth, plateau };
    let mut scratch = BrushScratch::new();
    let (mut held, mut steps) = (HELD, 0);
    loop {
        let mut stroke = MoveStroke::new();
        let locked = scratch.settle(volume);
        stroke.begin_shaped(locked, &brush, profile, held, Symmetry::OFF, Vec3::ZERO);
        let rest = HELD + way - held;
        let most = if step_by_step { stroke.longest_step() } else { f32::INFINITY };
        steps += (rest.length() / stroke.longest_step()).ceil() as usize;
        stroke.drag_to(scratch.settle(volume), held + rest.clamp_length_max(most), 1.0);
        held = stroke.holds().expect("it is held");
        stroke.end(scratch.settle(volume));
        if rest.length() <= most {
            return (steps, held);
        }
    }
}

/// How many voxels each piece has that the clay within the box looked at is
/// in, or the air, the smallest first.
fn sizes(volume: &Volume, clay: bool) -> Vec<usize> {
    // A border of nothing all round, so that a step out of it finds nothing.
    let size = (HI - LO + 3).as_usizevec3();
    let steps = [1, size.x, size.x * size.y];
    let mut left = vec![false; size.element_product()];
    let mut places = Vec::new();
    for z in LO.z..=HI.z {
        for y in LO.y..=HI.y {
            for x in LO.x..=HI.x {
                let from = (IVec3::new(x, y, z) - LO + 1).as_usizevec3();
                let at = from.x + from.y * steps[1] + from.z * steps[2];
                left[at] = (volume.sample_voxel(IVec3::new(x, y, z)) < 0.0) == clay;
                places.push(at);
            }
        }
    }
    let mut found = Vec::new();
    for first in places {
        if !std::mem::take(&mut left[first]) {
            continue;
        }
        let mut reached = vec![first];
        let mut size = 0;
        while let Some(at) = reached.pop() {
            size += 1;
            for beside in steps.into_iter().flat_map(|step| [at + step, at - step]) {
                if std::mem::take(&mut left[beside]) {
                    reached.push(beside);
                }
            }
        }
        found.push(size);
    }
    found.sort_unstable();
    found
}

/// How high the surface is over `x`, `y`.
fn height(volume: &Volume, x: i32, y: i32) -> Option<f32> {
    let mut above = 1.0;
    for z in (LO.z..=HI.z).rev() {
        let here = volume.sample_voxel(IVec3::new(x, y, z));
        if here < 0.0 {
            return Some(z as f32 + here / (here - above));
        }
        above = here;
    }
    None
}

/// The most the surface is off its own mean over 17 voxels along the drag, its
/// bend allowed for, in the wake: from where the material was taken to half of
/// the way. In voxels.
fn ripple(volume: &Volume) -> f32 {
    let mut most = 0.0_f32;
    for y in -12..=12 {
        let height = |x| height(volume, x, y).expect("the ball is under it");
        let row: Vec<f32> = (-8..=FAR as i32 / 2 + 8).map(height).collect();
        for near in row.windows(17) {
            let mean = near.iter().sum::<f32>() / 17.0;
            let bend = (near[0] + near[16] - 2.0 * mean) / 3.0;
            most = most.max((near[8] - mean + bend * 0.5).abs());
        }
    }
    most
}

/// The most voxels in a piece that is no tear. What is pulled out from beside
/// a mask thins to a blade, and one thinner than a voxel is in the lattice in
/// some places along it and not in others. The short warps left such specks
/// too, though fewer, for what blurs a blade each time takes some away.
const SPECK: usize = 8;

/// A drag along a solid ball, out of it and back across the mask leaves it one
/// piece with no hole in it, over a mask feathered over one
/// voxel and wider, and with none, and takes what it holds to where it goes.
#[test]
fn a_long_drag_leaves_a_solid_ball_in_one_piece() {
    let ways = [Vec3::X, Vec3::Z, Vec3::new(0.8, 0.0, 0.6), Vec3::new(-0.6, 0.0, 0.8)];
    for feather in [None, Some(1.0), Some(4.0)] {
        let before = ball(feather);
        for (plateau, way) in [0.0, 0.6, 0.95].into_iter().flat_map(|p| ways.map(|way| (p, way))) {
            let what = format!("flat to {plateau}, along {way}, mask {feather:?}");
            let mut volume = before.duplicated(IVec3::ZERO);
            let (_, left) = dragged(&mut volume, plateau, way * FAR, false);
            let off = left.distance(HELD + way * FAR);
            assert!(off < 0.01, "{what}: {off} voxels from where it was dragged");
            let clay = sizes(&volume, true);
            let specks = &clay[..clay.len() - 1];
            assert!(specks.iter().all(|&size| size <= SPECK), "{what}: pieces of {clay:?} voxels");
            assert_eq!(sizes(&volume, false).len(), 1, "{what}: a hole in the clay");
        }
    }
}

/// How rough it leaves the wake at the widest flat middle, over a mask and
/// with none.
#[test]
fn a_long_drag_leaves_a_smooth_wake() {
    for feather in [None, Some(12.0)] {
        let mut volume = ball(feather);
        let (steps, _) = dragged(&mut volume, 0.95, Vec3::X * FAR, false);
        let rough = ripple(&volume);
        assert!(rough < 0.25, "mask {feather:?}: {steps} steps leave {rough} voxels");
    }
}

/// Where the steps of a drag take what was at `at`, of which a mask leaves the
/// share `free`.
fn carried(mut at: Vec3, free: f32, profile: Profile, step: f32, way: Vec3) -> Vec3 {
    let (mut held, to) = (HELD, HELD + way);
    while held != to {
        let next = held + (to - held).clamp_length_max(step);
        // By the cross-section where it arrives, which is what a warp reads.
        // A step moves that by three quarters of what it is out by.
        let from = at;
        for _ in 0..40 {
            at = from + (next - held) * (free * profile.weight(at.distance(held) / RADIUS));
        }
        held = next;
    }
    at
}

/// How far from where its steps take it the surface is that a drag of `way`
/// left, at the mean.
fn off_the_way(volume: &Volume, feather: Option<f32>, profile: Profile, way: Vec3) -> f32 {
    let brush = Brush { kind: BrushKind::Move, radius: RADIUS, ..Brush::default() };
    let mut untouched = Volume::new(1.0);
    if feather.is_some() {
        mask_behind(&mut untouched, 1.0);
    }
    let mut stroke = MoveStroke::new();
    let mut scratch = BrushScratch::new();
    let locked = scratch.settle(&mut untouched);
    stroke.begin_shaped(locked, &brush, profile, HELD, Symmetry::OFF, Vec3::ZERO);
    let step = stroke.longest_step();
    let mut off = Vec::new();
    for (x, y) in (-40..=40).flat_map(|x| (-40..=40).map(move |y| (x, y))) {
        let (x, y) = (x as f32 * 0.5, y as f32 * 0.5);
        let from = Vec3::new(x, y, (BALL * BALL - x * x - y * y).sqrt());
        let free = feather.map_or(1.0, |feather| 1.0 - behind(x, feather));
        let at = carried(from, free, profile, step, way);
        if at == from {
            continue;
        }
        let value = |by: Vec3| volume.sample_world(at + by);
        let slope = Vec3::AXES.map(|axis| value(axis * 0.5) - value(axis * -0.5));
        off.push(value(Vec3::ZERO).abs() / Vec3::from(slope).length().max(0.1));
    }
    off.iter().sum::<f32>() / off.len() as f32
}

/// What stood on the surface is on it where the steps of the drag take it, and
/// nearer than the same steps leave it that are laid one after another, each
/// from the voxels that the last one wrote.
#[test]
fn a_long_drag_leaves_the_surface_where_its_steps_take_it() {
    for feather in [None, Some(4.0)] {
        let mut before = Volume::new(1.0);
        before.seed_sphere(Vec3::ZERO, BALL);
        if let Some(feather) = feather {
            mask_behind(&mut before, feather);
        }
        for plateau in [0.0, 0.6, 0.95] {
            let way = Vec3::new(24.0, 0.0, 18.0);
            let profile = Profile { shape: Shape::Smooth, plateau };
            let [once, each] = [false, true].map(|step_by_step| {
                let mut volume = before.duplicated(IVec3::ZERO);
                dragged(&mut volume, plateau, way, step_by_step);
                off_the_way(&volume, feather, profile, way)
            });
            let what = format!("mask {feather:?} flat to {plateau}: {once} voxels off");
            assert!(once < 0.1, "{what}");
            assert!(once < each, "{what}, and step by step {each}");
        }
    }
}
