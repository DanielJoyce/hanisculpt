// SPDX-License-Identifier: AGPL-3.0-only

//! A Move whose locks go further than what cannot fold
//! ([`MoveStroke::lock_again`]), for a hand further ahead than there is time
//! to lay: it ends where the short ones do, a solid ball in one piece, and how
//! rough it leaves its wake. With a brush of 40 voxels, the most the slowest
//! rows of the application's table have, on a ball with small bumps all over
//! the way.

use glam::IVec3;

use super::compound::{Profile, Shape};
use super::*;
use crate::testing::assert_same_bits;

const RADIUS: f32 = 40.0;
const BALL: f32 = 150.0;

/// Where on the ball the Move takes hold.
const HELD: Vec3 = Vec3::new(0.0, 0.0, BALL);

/// What is looked at of the volume: all that a drag of [`FAR`] can reach.
const LO: IVec3 = IVec3::new(-75, -60, 80);
const HI: IVec3 = IVec3::new(135, 60, 300);

/// How far the drags go, over twice the radius.
const FAR: f32 = 90.0;

/// The ball, and where asked a mask over what is behind the drag, from full
/// at `feather` voxels behind the middle to none in front of it.
fn ball(feather: Option<f32>) -> Volume {
    let mut volume = Volume::new(1.0);
    volume.seed_sphere(Vec3::ZERO, BALL);
    let mut scratch = BrushScratch::new();
    let poke = Brush { kind: BrushKind::Draw, radius: 7.0, strength: 1.0, ..Brush::default() };
    for (i, j) in (-6..=9).flat_map(|i| (-3..=3).map(move |j| (i, j))) {
        let (x, y) = (i as f32 * 14.0, j as f32 * 14.0);
        let at = Vec3::new(x, y, (BALL * BALL - x * x - y * y).sqrt());
        for _ in 0..4 {
            let stamp = Stamp::new(at, at.normalize(), BrushDirection::Add);
            poke.apply(&mut volume, &stamp, &mut scratch);
        }
    }
    let Some(feather) = feather else {
        return volume;
    };
    for x in -90..=0 {
        let share = (-x as f32 / feather).clamp(0.0, 1.0);
        let share = share * share * (3.0 - 2.0 * share);
        for (y, z) in (-60..=60).flat_map(|y| (90..=170).map(move |z| (y, z))) {
            volume.mask_mut_unrecorded().write(IVec3::new(x, y, z), (share * 255.0) as u8);
        }
    }
    volume
}

/// Drag what is at [`HELD`] by `way`, every lock after the first asked to go
/// `reach`. How many locks it took, and where the material was left.
fn dragged(volume: &mut Volume, plateau: f32, way: Vec3, reach: f32) -> (usize, Vec3) {
    dragged_at(1.0, volume, plateau, way, reach)
}

/// [`dragged`] at a `strength`.
fn dragged_at(
    strength: f32,
    volume: &mut Volume,
    plateau: f32,
    way: Vec3,
    reach: f32,
) -> (usize, Vec3) {
    let brush = Brush { kind: BrushKind::Move, radius: RADIUS, strength, ..Brush::default() };
    let profile = Profile { shape: Shape::Smooth, plateau };
    let mut scratch = BrushScratch::new();
    let mut stroke = MoveStroke::new();
    let mut held = HELD;
    let mut locks = 1;
    stroke.begin_shaped(scratch.settle(volume), &brush, profile, held, Symmetry::OFF, Vec3::ZERO);
    loop {
        stroke.drag_to(scratch.settle(volume), HELD + way, 1.0);
        if !stroke.is_at_the_limit() {
            break;
        }
        held = stroke
            .lock_again(scratch.settle(volume), &brush, profile, reach)
            .expect("there is a lock to go on from");
        locks += 1;
        assert!(locks < 400, "the drag gets nowhere");
    }
    let left = held + stroke.applied();
    stroke.end(volume);
    (locks, left)
}

/// How many pieces the clay is in within the box looked at, or the air.
fn pieces(volume: &Volume, clay: bool) -> usize {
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
    let mut found = 0;
    for first in places {
        if !std::mem::take(&mut left[first]) {
            continue;
        }
        found += 1;
        let mut reached = vec![first];
        while let Some(at) = reached.pop() {
            for beside in steps.into_iter().flat_map(|step| [at + step, at - step]) {
                if std::mem::take(&mut left[beside]) {
                    reached.push(beside);
                }
            }
        }
    }
    found
}

/// The most the surface is off its own mean over 17 voxels along the drag, its
/// bend allowed for, in the wake: from where the material was taken to half of
/// the way. In voxels.
fn ripple(volume: &Volume) -> f32 {
    let height = |x: i32, y: i32| {
        let mut above = 1.0;
        for z in (LO.z..=HI.z).rev() {
            let here = volume.sample_voxel(IVec3::new(x, y, z));
            if here < 0.0 {
                return z as f32 + here / (here - above);
            }
            above = here;
        }
        panic!("nothing under {x}, {y}");
    };
    let mut most = 0.0_f32;
    for y in -25..=25 {
        let row: Vec<f32> = (-8..=FAR as i32 / 2 + 8).map(|x| height(x, y)).collect();
        for near in row.windows(17) {
            let mean = near.iter().sum::<f32>() / 17.0;
            let bend = (near[0] + near[16] - 2.0 * mean) / 3.0;
            most = most.max((near[8] - mean + bend * 0.5).abs());
        }
    }
    most
}

/// Asked to go as far as they may, the locks of a drag along a solid ball, out
/// of it and back across the mask end where the short ones do, and the ball is
/// one piece with no hole in it, over a mask feathered over eight voxels and
/// wider, and with none. Nothing is promised of a wall thinner than the brush
/// (`LONGEST_SHARE`).
#[test]
fn the_longest_locks_leave_a_solid_ball_in_one_piece() {
    let ways = [Vec3::X, Vec3::Z, Vec3::new(0.8, 0.0, 0.6), Vec3::new(-0.6, 0.0, 0.8)];
    for feather in [None, Some(8.0), Some(25.0)] {
        let before = ball(feather);
        for (plateau, way) in [0.0, 0.6, 0.95].into_iter().flat_map(|p| ways.map(|way| (p, way))) {
            let what = format!("flat to {plateau}, along {way}, mask {feather:?}");
            let mut volume = before.duplicated(IVec3::ZERO);
            let (locks, left) = dragged(&mut volume, plateau, way * FAR, f32::MAX);
            let off = left.distance(HELD + way * FAR);
            assert!(off < 0.01, "{what}: {off} voxels from where it was dragged");
            // Half of the radius each and no more, and a fifth over a mask:
            // five and twelve of them, and the first, which is a short one. A
            // lock of the plain curve goes further than a fifth with no fold.
            let some = match (feather.is_some(), plateau > 0.0) {
                (false, _) => 5..=6,
                (true, true) => 12..=13,
                (true, false) => 10..=11,
            };
            assert!(some.contains(&locks), "{what}: {locks} locks");
            assert_eq!(pieces(&volume, true), 1, "{what}: pieces of clay");
            assert_eq!(pieces(&volume, false), 1, "{what}: a hole in the clay");
        }
    }
}

/// How rough they leave the wake at the widest flat middle, which is where a
/// lock folds the most.
#[test]
fn the_longest_locks_leave_a_ripple_of_a_few_voxels() {
    for (feather, bound) in [(None, 5.0), (Some(25.0), 1.0)] {
        let mut short = ball(feather);
        let mut long = short.duplicated(IVec3::ZERO);
        let (exact, _) = dragged(&mut short, 0.95, Vec3::X * FAR, 0.0);
        let (few, _) = dragged(&mut long, 0.95, Vec3::X * FAR, f32::MAX);
        let (fine, rough) = (ripple(&short), ripple(&long));
        println!("mask {feather:?}: {exact} locks {fine:.2} voxels, {few} locks {rough:.2}");
        assert!(fine < 0.25, "mask {feather:?}: {exact} short locks leave {fine} voxels");
        assert!(rough < bound, "mask {feather:?}: {few} long locks leave {rough} voxels");
    }
}

/// A long lock carries what is really behind it, from further out than the
/// brush reaches: every voxel of the flat middle holds what was half of the
/// radius back, to the bit.
#[test]
fn a_long_lock_reads_as_far_out_as_it_goes() {
    let before = ball(None);
    let mut after = before.duplicated(IVec3::ZERO);
    let brush = Brush { kind: BrushKind::Move, radius: RADIUS, strength: 1.0, ..Brush::default() };
    let profile = Profile { shape: Shape::Smooth, plateau: 0.95 };
    let (mut scratch, mut stroke) = (BrushScratch::new(), MoveStroke::new());
    stroke.begin_shaped(
        scratch.settle(&mut after),
        &brush,
        profile,
        HELD,
        Symmetry::OFF,
        Vec3::ZERO,
    );
    stroke.lock_again(scratch.settle(&mut after), &brush, profile, f32::MAX);
    stroke.drag_to(scratch.settle(&mut after), HELD + Vec3::X * FAR, 1.0);
    let far = stroke.applied();
    assert_eq!(far, Vec3::X * RADIUS / 2.0, "how far the longest lock goes");
    stroke.end(&mut after);
    let middle = (RADIUS * 0.95) as i32 - 1;
    let mut from_outside = 0;
    for x in -middle..=middle {
        for (y, z) in (-middle..=middle).flat_map(|y| (-middle..=middle).map(move |z| (y, z))) {
            let off = IVec3::new(x, y, z);
            if off.length_squared() > middle * middle {
                continue;
            }
            let at = HELD.as_ivec3() + off;
            let from = at - far.as_ivec3();
            let (now, was) = (after.sample_voxel(at), before.sample_voxel(from));
            assert_eq!(now.to_bits(), was.to_bits(), "{at} holds {now}, and {from} held {was}");
            let outside = from.as_vec3().distance(HELD) > RADIUS + 1.0;
            from_outside += usize::from(outside && was.abs() < 1.0);
        }
    }
    assert!(from_outside > 100, "{from_outside} voxels of the surface came from outside");
}

/// Below a strength of 1 the material falls short of the pointer, and in long
/// locks by what it does in short ones, within one of those: where in the last
/// of them the pointer falls is what the short ones differ by.
#[test]
fn long_locks_fall_short_of_the_pointer_by_what_short_ones_do() {
    let before = ball(None);
    for (strength, plateau) in [(0.4, 0.0), (0.4, 0.95), (0.8, 0.95)] {
        let ends = [0.0, f32::MAX].map(|reach| {
            let mut volume = before.duplicated(IVec3::ZERO);
            dragged_at(strength, &mut volume, plateau, Vec3::X * FAR, reach).1
        });
        let off = ends[0].distance(ends[1]);
        let what = format!("at {strength}, flat to {plateau}");
        assert!(off < 1.0, "{what}: {off} voxels apart, {ends:?}");
        assert!(ends[0].distance(HELD + Vec3::X * FAR) > 0.1, "{what}: it does not fall short");
    }
}

/// A lock asked to go no further than one that cannot fold is that lock.
#[test]
fn a_lock_asked_for_no_more_than_is_safe_is_the_same_lock() {
    for feather in [None, Some(25.0)] {
        let before = ball(feather);
        let way = Vec3::new(30.0, 4.0, 9.0);
        for plateau in [0.0, 0.95] {
            let profile = Profile { shape: Shape::Smooth, plateau };
            let safe = super::move_stroke::max_drag(profile, RADIUS, 1.0) * 0.5;
            let mut one = before.duplicated(IVec3::ZERO);
            let mut other = before.duplicated(IVec3::ZERO);
            let short = dragged(&mut one, plateau, way, 0.0);
            assert_eq!(dragged(&mut other, plateau, way, safe * 0.99), short);
            assert_same_bits(&one, &other, &format!("flat to {plateau}, mask {feather:?}"));
        }
    }
}
