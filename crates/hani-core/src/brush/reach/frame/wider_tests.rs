// SPDX-License-Identifier: AGPL-3.0-only

//! The wider move worked out fast is the move: four voxels at a time and a
//! brick to a core, against every voxel by [`Wider::one`] and then every
//! push, one after another. And a frame's end, through the undo door and
//! over the bricks it picks, is those steps over every voxel of its box.

use std::collections::BTreeMap;

use proptest::prelude::*;

use super::super::{ReachScratch, Touch};
use super::*;
use crate::brush::compound::{Profile, Shape};
use crate::brush::{BrushDirection, Stamp};
use crate::pattern::{Pattern, PatternKind};
use crate::testing::{Noise, float_in, same_field};

/// A ball of 10 voxels round `centre` with its field made uneven by up to
/// `rough` voxels: a surface with bumps, voxels near nought with nothing
/// across from them, and ends of the band about it.
fn uneven_ball(centre: Vec3, seed: u64, rough: f32) -> Volume {
    let mut volume = Volume::new(0.5);
    volume.seed_sphere(centre, 5.0);
    let (lo, hi) = volume.voxel_bounds(centre - Vec3::splat(7.0), centre + Vec3::splat(7.0));
    volume.edit_voxels(lo, hi, |voxel, _, value| {
        if value == INSIDE || value == OUTSIDE {
            return value;
        }
        let place = (voxel.x + voxel.y * 64 + voxel.z * 4096) as u64;
        let share = Noise::seeded(seed.wrapping_mul(0x1_0000).wrapping_add(place * 2)).byte();
        (value + rough * (f32::from(share) / 127.5 - 1.0)).clamp(INSIDE, OUTSIDE)
    });
    volume
}

/// A stamp on the ball's top: where from its middle in world units, its
/// radius in voxels, its gain, the most it may move, and its profile.
fn stamp() -> impl Strategy<Value = (Vec3, f32, f32, f32, Profile)> {
    (
        (float_in(-0.5..0.5), float_in(-0.5..0.5)),
        float_in(8.0..13.0),
        float_in(0.05..1.0),
        float_in(0.2..2.0),
        prop::sample::select(Shape::ALL.to_vec()),
        prop_oneof![Just(0.0), float_in(0.0..0.9)],
    )
        .prop_map(|(aside, radius, gain, most, shape, plateau)| {
            let aside = Vec3::new(aside.0, 1.0, aside.1) * 5.0;
            (aside, radius, gain, most, Profile { shape, plateau })
        })
}

/// What each voxel is to hold after `wider`, by every voxel of the box one
/// at a time and then every push; and the bricks a voxel of which asks for
/// a further step. Only the voxels of the bricks `among` answers for move.
fn one_at_a_time(
    wider: &Wider,
    volume: &Volume,
    (lo, hi): (IVec3, IVec3),
    among: impl Fn(IVec3) -> bool,
) -> (BTreeMap<[i32; 3], u32>, Vec<IVec3>) {
    let mut region = FieldRegion::new();
    volume.snapshot(lo, hi, &mut region);
    let mut moved = BTreeMap::new();
    let mut asking = Vec::new();
    for z in lo.z..=hi.z {
        for y in lo.y..=hi.y {
            let Some((start, end)) = wider.span(IVec3::new(lo.x, y, z), hi.x) else { continue };
            for x in start..=end {
                let voxel = IVec3::new(x, y, z);
                if !among(BrickCoord::containing(voxel).0) {
                    continue;
                }
                let value = region.get(voxel);
                let (new, asks) = wider.one(&region, voxel, value);
                if new.to_bits() != value.to_bits() {
                    moved.insert(voxel.to_array(), new);
                }
                if asks {
                    asking.push(BrickCoord::containing(voxel).0);
                }
            }
        }
    }
    // Looked at all at once: what the move leaves near nought, and what is
    // beside a voxel it takes across.
    let at = |voxel: IVec3| {
        moved.get(&voxel.to_array()).copied().unwrap_or_else(|| volume.sample_voxel(voxel))
    };
    let mut looked = Vec::new();
    for (&place, &new) in &moved {
        let voxel = IVec3::from_array(place);
        looked.push(voxel);
        if inside(new) != inside(volume.sample_voxel(voxel)) {
            looked.extend(SIX.map(|side| voxel + side));
        }
    }
    let pushed: Vec<_> = looked
        .into_iter()
        .filter(|voxel| voxel.cmpge(lo).all() && voxel.cmple(hi).all())
        .filter_map(|voxel| Some((voxel.to_array(), tidy::pushed_out_at(at, voxel)?)))
        .collect();
    moved.extend(pushed);
    asking.sort_by_key(|brick| brick.to_array());
    asking.dedup();
    (moved.into_iter().map(|(voxel, new)| (voxel, new.to_bits())).collect(), asking)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(48))]

    /// Every voxel comes to the same bits by both, near nought or not, at a
    /// brick's face or within it, and the same bricks ask for more.
    #[test]
    fn the_move_worked_out_fast_is_the_move_a_voxel_at_a_time(
        seed in any::<u64>(),
        rough in float_in(0.0..1.5),
        stamps in prop::collection::vec(stamp(), 1..=5),
        step in 0..=FURTHER,
        patterned in prop::bool::weighted(0.2),
        parted in any::<bool>(),
    ) {
        let middle = Vec3::new(8.2, 7.9, 8.1);
        let volume = uneven_ball(middle, seed, rough);
        let size = volume.voxel_size();
        let kind = if patterned { PatternKind::Scales } else { PatternKind::None };
        let pattern = Pattern { kind, ..Pattern::default() };
        let mut scratch = ReachScratch::default();
        for &(aside, radius, gain, most, profile) in &stamps {
            let centre = middle + aside;
            let stamp = Stamp::new(centre, Vec3::Y, BrushDirection::Add);
            let pattern = pattern.prepare(size, &stamp);
            let radius = radius * size;
            let slope = profile.slope();
            scratch.defer(&volume, Touch { centre, radius, gain, most, slope, pattern, tip: None });
        }
        scratch.find_ways();
        let group = &scratch.frame.groups[0];
        prop_assert_eq!(group.stamps.len(), stamps.len());
        let shape = scratch.kept.as_ref().expect("a copy").shape;
        // Nothing there that is not joined, or a share a cell.
        let joined: Vec<[f32; 1]> = (0..if parted { shape.count() } else { 0 })
            .map(|cell| [f32::from(Noise::seeded(seed ^ cell as u64).byte()) / 255.0])
            .collect();
        let smoothed =
            Smoothed { joined: &joined, ..shape.over(&scratch.packed, &scratch.ways) };
        let tall = (group.extent * super::super::TALL).ceil();
        let reach = IVec3::splat(tall as i32);
        let (lo, hi) = (group.lo - reach, group.hi + reach);
        let wider =
            Wider { smoothed: &smoothed, voxel_size: size, stamps: &group.stamps, step, tall };

        let mut region = FieldRegion::new();
        let (mut changes, mut beside) = (Changes::default(), Vec::new());
        let mut asking = Vec::new();
        let (low, high) = (BrickCoord::containing(lo).0, BrickCoord::containing(hi).0);
        for x in low.x..=high.x {
            for y in low.y..=high.y {
                for z in low.z..=high.z {
                    let brick = IVec3::new(x, y, z);
                    let from = brick * BRICK_DIM as i32;
                    let to = (from + IVec3::splat(BRICK_DIM as i32 - 1)).min(hi);
                    let from = from.max(lo);
                    volume.snapshot(from, to, &mut region);
                    let worked = wider.brick(&mut region, (from, to), (lo, hi));
                    beside.extend(worked.beside);
                    if worked.more {
                        asking.push(brick);
                    }
                    changes.insert(brick, worked.changes);
                }
            }
        }
        push_out_beside(&volume, beside, &mut changes);
        let dim = BRICK_DIM as i32;
        let fast: BTreeMap<[i32; 3], u32> = changes
            .iter()
            .flat_map(|(brick, list)| {
                list.iter().map(move |&(at, new)| {
                    let at = i32::from(at);
                    let local = IVec3::new(at % dim, at / dim % dim, at / (dim * dim));
                    ((*brick * dim + local).to_array(), new.to_bits())
                })
            })
            .collect();

        let (plain, asked) = one_at_a_time(&wider, &volume, (lo, hi), |_| true);
        for (voxel, bits) in &plain {
            prop_assert_eq!(fast.get(voxel), Some(bits), "at {:?}", voxel);
        }
        prop_assert_eq!(fast.len(), plain.len());
        prop_assert_eq!(asking, asked);
    }
}

/// A post two voxels thick from inside the ball to `high` voxels over its
/// top.
fn with_a_post(volume: &mut Volume, middle: Vec3, high: f32) {
    let foot = middle + Vec3::Y * 4.0;
    let tall = 1.0 + high * 0.5;
    let (lo, hi) =
        volume.voxel_bounds(foot - Vec3::splat(3.0), foot + Vec3::new(3.0, tall + 3.0, 3.0));
    volume.edit_voxels(lo, hi, |_, at, value| {
        let up = (at.y - foot.y).clamp(0.0, tall);
        value.min((at.distance(foot + Vec3::Y * up) - 1.0) / 0.5).max(INSIDE)
    });
}

proptest! {
    // Each case is a frame and up to five steps of it a voxel at a time.
    #![proptest_config(ProptestConfig::with_cases(48))]

    /// The frame's end leaves the field that its steps leave, each worked
    /// out at every voxel of the stamps' box and as far past it as a lump
    /// may stand, and written before the next: no brick it leaves out would
    /// have moved, and nothing is left near nought on its own at a brick's
    /// face.
    #[test]
    fn a_frames_end_is_its_steps_a_voxel_at_a_time(
        seed in any::<u64>(),
        rough in float_in(0.0..1.5),
        high in float_in(0.0..14.0),
        stamps in prop::collection::vec(stamp(), 1..=3),
    ) {
        // Two faces of the bricks go through the post, and one crosses it some
        // way up.
        let middle = Vec3::new(16.2, 6.65, 16.1);
        let mut volume = uneven_ball(middle, seed, rough);
        with_a_post(&mut volume, middle, high);
        let mut plain = volume.duplicated(IVec3::ZERO);
        let size = volume.voxel_size();
        let mut scratch = ReachScratch::default();
        for &(aside, radius, gain, most, profile) in &stamps {
            scratch.defer(&volume, Touch {
                centre: middle + aside,
                radius: radius * size,
                gain,
                most,
                slope: profile.slope(),
                pattern: crate::pattern::Prepared::OFF,
                tip: None,
            });
        }
        let group = scratch.frame.groups[0].clone();
        prop_assert_eq!(group.stamps.len(), stamps.len());
        scratch.finish_frame(&mut volume, &mut FieldRegion::new());

        let smoothed = scratch.copy_with_what_is_joined(&group, size);
        let tall = (group.extent * super::super::TALL).ceil();
        let reach = IVec3::splat(tall as i32);
        let (lo, hi) = (group.lo - reach, group.hi + reach);
        let mut asked: Option<Vec<IVec3>> = None;
        for step in 0..=FURTHER {
            let wider =
                Wider { smoothed: &smoothed, voxel_size: size, stamps: &group.stamps, step, tall };
            let among = |brick| asked.as_ref().is_none_or(|asked| asked.contains(&brick));
            let (moved, asking) = one_at_a_time(&wider, &plain, (lo, hi), among);
            plain.edit_voxels(lo, hi, |voxel, _, value| {
                moved.get(&voxel.to_array()).map_or(value, |&bits| f32::from_bits(bits))
            });
            if asking.is_empty() {
                break;
            }
            asked = Some(asking);
        }
        prop_assert!(same_field(&volume, &plain));
    }
}
