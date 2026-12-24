// SPDX-License-Identifier: AGPL-3.0-only

//! A rebuilt field held to the loop it took the place of: every voxel of every
//! brick that is not all empty or all solid, read through the volume one at a
//! time ([`slowly`]).

use glam::{IVec3, Quat, Vec3};
use proptest::prelude::*;

use super::*;
use crate::similarity::Similarity;
use crate::testing::{Noise, float_in};

/// The rebuild written out the slow way. `box_of` is the old world box a new
/// one comes from, `read_at` where a new voxel is read, `becomes` what is made
/// of what is read there.
fn slowly(
    old: &Volume,
    voxel_size: f32,
    (low, high): (Vec3, Vec3),
    box_of: impl Fn(Vec3, Vec3) -> (Vec3, Vec3),
    read_at: impl Fn(Vec3) -> Vec3,
    becomes: impl Fn(f32) -> f32,
) -> Volume {
    let mut new = Volume::new(voxel_size);
    let mut read = old.sampler();
    // A brick more on every side than the band needs, so that a brick the
    // rebuild did not think to ask about is found here.
    let brick = BRICK_DIM as f32 * voxel_size;
    let first = BrickCoord::containing(((low - brick) / voxel_size).floor().as_ivec3()).0;
    let last = BrickCoord::containing(((high + brick) / voxel_size).ceil().as_ivec3()).0;
    for z in first.z..=last.z {
        for y in first.y..=last.y {
            for x in first.x..=last.x {
                let coord = BrickCoord::new(x, y, z);
                let world = |voxel: IVec3| voxel.as_vec3() * voxel_size;
                let (from, to) = box_of(world(coord.origin()), world(coord.max_voxel()));
                match old.coverage(from, to) {
                    Coverage::Empty => continue,
                    Coverage::Solid => {
                        new.insert_brick(coord, Brick::Uniform(INSIDE));
                        continue;
                    }
                    Coverage::Surface => {}
                }
                let mut brick = Brick::dense_filled(OUTSIDE);
                let data = brick.make_dense();
                for (index, value) in data.iter_mut().enumerate() {
                    let (x, y, z) =
                        (index % BRICK_DIM, index / BRICK_DIM % BRICK_DIM, index / PLANE);
                    let at = read_at(world(voxel_of(coord.origin(), x, y, z)));
                    *value = becomes(read.sample(at)).clamp(INSIDE, OUTSIDE);
                }
                if let Some(brick) = settled(brick) {
                    new.insert_brick(coord, brick);
                }
            }
        }
    }
    new
}

fn resampled_slowly(old: &Volume, voxel_size: f32) -> Volume {
    let Some(bounds) = old.world_bounds() else { return Volume::new(voxel_size) };
    let rescale = old.voxel_size() / voxel_size;
    slowly(old, voxel_size, bounds, |low, high| (low, high), |at| at, |read| read * rescale)
}

fn warped_slowly(old: &Volume, by: Similarity) -> Volume {
    let Some((low, high)) = old.world_bounds() else { return Volume::new(old.voxel_size()) };
    slowly(
        old,
        old.voxel_size(),
        crate::transform::forward_bounds(by, low, high),
        |low, high| by.inverse_bounds(low, high),
        |at| by.inverse_transform_point(at),
        |read| if read.abs() >= OUTSIDE { read } else { read * by.min_scale() },
    )
}

/// The same bricks, stored the same way, with the same bits in them; one thing
/// that is not a number is as good as another.
fn assert_same(found: &Volume, wanted: &Volume, what: &str) {
    let sorted = |volume: &Volume| {
        let mut coords: Vec<BrickCoord> = volume.brick_coords().collect();
        coords.sort();
        coords
    };
    assert_eq!(sorted(found), sorted(wanted), "{what}: which bricks there are");
    let same = |a: f32, b: f32| a.to_bits() == b.to_bits() || a.is_nan() && b.is_nan();
    for coord in sorted(wanted) {
        match (found.brick(coord).unwrap(), wanted.brick(coord).unwrap()) {
            (Brick::Uniform(a), Brick::Uniform(b)) => assert!(same(*a, *b), "{what}: {coord:?}"),
            (Brick::Dense(a), Brick::Dense(b)) => {
                if let Some(at) = (0..BRICK_VOXELS).find(|&at| !same(a[at], b[at])) {
                    panic!("{what}: {coord:?} voxel {at} is {} and not {}", a[at], b[at]);
                }
            }
            (a, b) => panic!(
                "{what}: {coord:?} is of one value {} and should be {}",
                matches!(a, Brick::Uniform(_)),
                matches!(b, Brick::Uniform(_))
            ),
        }
    }
}

/// A ball of `radius` voxels.
fn ball(voxel_size: f32, radius: f32) -> Volume {
    ball_at(voxel_size, Vec3::new(3.0, -2.0, 1.0), radius)
}

/// A ball about a place, its middle and its radius in voxels.
fn ball_at(voxel_size: f32, middle: Vec3, radius: f32) -> Volume {
    let mut volume = Volume::new(voxel_size);
    volume.seed_sphere(middle * voxel_size, radius * voxel_size);
    volume
}

/// A body no brush would leave: bricks round the origin that are not there,
/// are of one value (either end, past an end, or neither), or hold a surface
/// with stray voxels in it that no distance is, some of them not numbers.
fn torn(seed: u64) -> Volume {
    const ODD: [f32; 9] =
        [INSIDE, OUTSIDE, 0.25, -1.5, -4.0, 5.0, f32::NAN, f32::INFINITY, f32::NEG_INFINITY];
    let mut random = Noise::seeded(seed);
    let mut volume = Volume::new(0.5);
    for index in 0..27 {
        let coord = BrickCoord::new(index % 3 - 1, index / 3 % 3 - 1, index / 9 - 1);
        let brick = match random.below(7) {
            0 | 1 => continue,
            2 | 3 => Brick::Uniform(INSIDE),
            4 => Brick::Uniform([-400.0, 1.25, -0.5][random.below(3)]),
            _ => {
                let mut brick = Brick::dense_filled(OUTSIDE);
                let offset = random.below(60) as f32 - 30.0;
                let lean = Vec3::from_array(std::array::from_fn(|_| {
                    random.below(200) as f32 / 100.0 - 1.0
                }));
                for (at, value) in brick.make_dense().iter_mut().enumerate() {
                    let (x, y, z) = (at % BRICK_DIM, at / BRICK_DIM % BRICK_DIM, at / PLANE);
                    let distance = lean.dot(voxel_of(IVec3::ZERO, x, y, z).as_vec3()) + offset;
                    *value = distance.clamp(INSIDE, OUTSIDE);
                }
                for _ in 0..random.below(12) {
                    let at = random.below(BRICK_VOXELS);
                    brick.make_dense()[at] = ODD[random.below(ODD.len())];
                }
                brick
            }
        };
        volume.insert_brick(coord, brick);
    }
    volume
}

/// The new voxel over the old, from far finer to far coarser. The least and
/// the most are what the brief for this named, and past 5 a new brick's box is
/// too big to copy, which is the road that reads through the volume.
const RATIOS: [f32; 8] = [0.104, 0.5, 0.9, 1.0, 1.1, 2.0, 4.0, 9.6];

#[test]
fn a_resample_is_every_voxel_read_one_at_a_time() {
    // Across the side between two bricks and in no other: so fine that each
    // is nine hundred new ones.
    let small = ball_at(0.5, Vec3::new(31.0, 15.0, 17.0), 9.0);
    assert_eq!(small.brick_coords().count(), 2, "the fixture");
    let body = ball(0.5, 40.0);
    for ratio in RATIOS {
        let old = if ratio < 0.5 { &small } else { &body };
        let to = old.voxel_size() * ratio;
        assert_same(&old.resampled(to), &resampled_slowly(old, to), &format!("ratio {ratio}"));
    }
    // And what is no distance, with tiles in it so far past the band that no
    // coarsening here brings them back into it.
    for ratio in RATIOS.into_iter().filter(|ratio| *ratio >= 0.9) {
        for seed in 0..4 {
            let old = torn(seed);
            let to = old.voxel_size() * ratio;
            let what = format!("torn body {seed}, ratio {ratio}");
            assert_same(&old.resampled(to), &resampled_slowly(&old, to), &what);
        }
    }
}

/// The last of [`RATIOS`] is a box too big to copy and the one before it is
/// not, so both roads are gone down. The two make the same field, so which was
/// taken is seen only in what was copied.
#[test]
fn a_box_too_big_to_copy_is_read_where_it_is() {
    let body = ball(0.5, 40.0);
    for (ratio, copies) in [(4.0_f32, true), (9.6, false)] {
        let side = (31.0 * ratio).ceil() as i32;
        let samples = FieldRegion::samples(IVec3::ZERO, IVec3::splat(side)).unwrap();
        assert_eq!(samples <= MAX_GATHERED_SAMPLES, copies, "the fixture, at {ratio}");
        let (_, counted) = tally::counted(|| body.resampled(0.5 * ratio));
        assert_eq!(counted.copied_bytes > 0, copies, "at {ratio}: {counted:?}");
    }
}

#[test]
fn a_body_put_somewhere_is_every_voxel_read_one_at_a_time() {
    let body = ball(0.5, 40.0);
    let turn = |x, y, z, degrees: f32| {
        Quat::from_axis_angle(Vec3::new(x, y, z).normalize(), degrees.to_radians())
    };
    let places = [
        (turn(0.0, 1.0, 0.0, 30.0), Vec3::ONE, Vec3::ZERO),
        (turn(1.0, 2.0, 3.0, 77.0), Vec3::ONE, Vec3::new(400.25, -3.1, 90.0)),
        // Read all but exactly on the old voxels, where rounding decides.
        (turn(0.0, 0.0, 1.0, 90.0), Vec3::ONE, Vec3::new(1.5, 0.0, 400.0)),
        (Quat::IDENTITY, Vec3::splat(1.5), Vec3::ZERO),
        (Quat::IDENTITY, Vec3::new(1.0, 0.6, 1.0), Vec3::new(3.0, 0.0, 1.0)),
        (turn(1.0, 0.0, 1.0, 20.0), Vec3::new(0.5, 1.7, 0.9), Vec3::new(3.0, 0.0, 1.0)),
        // A new brick's box too big to copy.
        (turn(1.0, 0.0, 0.0, 10.0), Vec3::splat(0.12), Vec3::ZERO),
    ];
    for (turn, scale, to) in places {
        let by = Similarity::about(Vec3::ZERO, turn, scale, to);
        let what = format!("turned {turn:?}, scaled {scale}, moved {to}");
        assert_same(&body.warped(by), &warped_slowly(&body, by), &what);
    }
}

/// What the rebuild is for. Of the bricks it could not answer from the old
/// field's bricks, one that comes from a single end of the band is not worked
/// out at all; and of one that is, only what is near the surface is read where
/// the map may turn.
#[test]
fn a_brick_with_no_surface_in_it_is_not_worked_out() {
    let body = ball(0.5, 60.0);
    let bricks = |visited: u64| visited as f64 / BRICK_VOXELS as f64;
    let (finer, counted) = tally::counted(|| body.resampled(0.25));
    let kept = finer.stats().dense_bricks as f64;
    let worked_out = bricks(counted.visited[Grid::Field as usize]);
    assert!(
        worked_out >= kept && worked_out < 1.25 * kept,
        "{worked_out} bricks were worked out for {kept} with surface in them"
    );

    let turn = Quat::from_axis_angle(Vec3::new(1.0, 2.0, 3.0).normalize(), 0.5);
    let by = Similarity::about(Vec3::ZERO, turn, Vec3::ONE, Vec3::ZERO);
    let (turned, counted) = tally::counted(|| body.warped(by));
    let kept = turned.stats().dense_bricks as f64;
    let read = bricks(counted.visited[Grid::Field as usize]);
    assert!(read > 0.0 && read < 0.5 * kept, "{read} bricks' worth was read for {kept} bricks");

    let (shifted, counted) = tally::counted(|| body.shifted(IVec3::new(8, 3, 21)));
    let copied = bricks(counted.visited[Grid::Field as usize]);
    assert_eq!(copied, shifted.stats().dense_bricks as f64, "bricks copied to and then dropped");
}

/// A map that bends may have no answer for a voxel. That one is stored as
/// nothing that is a number, whatever is round the rest of its box.
#[test]
fn a_voxel_that_came_from_nowhere_is_not_filled_with_its_box() {
    let solid = ball(0.5, 60.0);
    let mut data = [OUTSIDE; BRICK_VOXELS];
    let nowhere = IVec3::new(3, 4, 5);
    by_places(
        &solid,
        IVec3::ZERO,
        |voxel| if voxel == nowhere { Vec3::NAN } else { voxel.as_vec3() * 0.5 },
        &mut data,
    );
    for (at, value) in data.iter().enumerate() {
        let is_nowhere = at == brick_index(3, 4, 5);
        assert_eq!(value.is_nan(), is_nowhere, "voxel {at} is {value}");
        assert!(is_nowhere || *value == INSIDE, "voxel {at} is {value}");
    }
}

/// Coarser, an end of the band is rescaled to less than an end, and a brick of
/// nothing but that is stored as the voxels it has always been.
#[test]
fn an_end_that_is_not_one_any_more_fills_the_brick() {
    let mut old = Volume::new(0.5);
    // Solid as far as the middle brick is read from, and one voxel past that,
    // in the far corner, that is not: without it nothing would be asked.
    let mut brick = Brick::dense_filled(INSIDE);
    brick.make_dense()[BRICK_VOXELS - 1] = 0.0;
    for index in 0..8 {
        let coord = BrickCoord::new(index & 1, index >> 1 & 1, index >> 2);
        let solid = Brick::Uniform(INSIDE);
        old.insert_brick(coord, if index == 7 { brick.clone() } else { solid });
    }
    let solid = old.resampled(1.0 / 1.9);
    let middle = Volume::brick(&solid, BrickCoord::new(0, 0, 0)).expect("the solid is there");
    let Brick::Dense(values) = middle else { panic!("stored as one value") };
    assert_eq!(values[0], INSIDE * (0.5 / (1.0 / 1.9)));
}

pub(super) fn placement() -> impl Strategy<Value = Similarity> {
    let degrees = prop_oneof![Just(0.0f32), Just(90.0), Just(180.0), float_in(-180.0..=180.0)];
    let axis = prop_oneof![
        Just(Vec3::X),
        Just(Vec3::Y),
        Just(Vec3::Z),
        // Half a turn about one of these swaps two axes, and each place on the
        // lattice is a sum that rounds its own way: some of a box's voxels come
        // from a last bit outside what its corners come from.
        Just(Vec3::new(1.0, 1.0, 0.0)),
        Just(Vec3::new(0.0, 1.0, 1.0)),
        [float_in(-1.0..=1.0), float_in(-1.0..=1.0), float_in(0.1..=1.0)].prop_map(Vec3::from),
    ];
    let one = || prop_oneof![Just(1.0f32), Just(0.5), Just(2.0), float_in(0.4..=2.5)];
    let to =
        || prop_oneof![(-800i32..=800).prop_map(|to| to as f32 * 0.5), float_in(-400.0..=400.0)];
    (degrees, axis, [one(), one(), one()], [to(), to(), to()]).prop_map(
        |(degrees, axis, scale, to)| {
            let turn = Quat::from_axis_angle(axis.normalize(), degrees.to_radians());
            Similarity::about(Vec3::ZERO, turn, Vec3::from(scale), Vec3::from(to))
        },
    )
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(24))]

    /// Whatever the field holds, distances or not, numbers or not.
    #[test]
    fn any_field_is_resampled_as_it_was_a_voxel_at_a_time(
        seed in any::<u64>(),
        ratio in prop_oneof![Just(0.5f32), Just(0.9), Just(1.0), Just(1.1), Just(2.0), float_in(0.4..=4.5)],
    ) {
        let old = torn(seed);
        let to = old.voxel_size() * ratio;
        assert_same(&old.resampled(to), &resampled_slowly(&old, to), "resampled");
    }

    #[test]
    fn any_field_is_put_anywhere_as_it_was_a_voxel_at_a_time(
        seed in any::<u64>(), by in placement(),
    ) {
        let old = torn(seed);
        assert_same(&old.warped(by), &warped_slowly(&old, by), "warped");
    }

    /// Voxels copied, whatever they hold: not even held to the band.
    #[test]
    fn any_field_is_shifted_voxel_by_voxel(
        seed in any::<u64>(), x in -40i32..=40, y in -40i32..=40, z in -40i32..=40,
    ) {
        let old = torn(seed);
        let by = IVec3::new(x, y, z);
        let new = old.shifted(by);
        for coord in new.brick_coords() {
            // A brick moved whole is stored as it was; one that is put
            // together is stored as one end where that is all it is.
            let whole = by.rem_euclid(IVec3::splat(BRICK_DIM as i32)) == IVec3::ZERO;
            let brick = new.brick(coord).unwrap();
            prop_assert!(brick.is_collapsible() != Some(OUTSIDE) || whole, "empty and stored");
            prop_assert!(whole || matches!(brick, Brick::Uniform(_)) || brick.is_collapsible().is_none());
        }
        for z in -3..=3 { for y in -3..=3 { for x in -3..=3 {
            let coord = BrickCoord::new(x, y, z);
            // Nothing stored here and nothing stored where it came from is
            // the same nothing at every voxel, as `sample_voxel` reads it.
            let from = BrickCoord::containing(coord.origin() - by).0;
            let to = BrickCoord::containing(coord.max_voxel() - by).0;
            let came_from = || crate::paint::field::bricks_between(from, to);
            if new.brick(coord).is_none() && came_from().all(|from| old.brick(from).is_none()) {
                continue;
            }
            for at in 0..BRICK_VOXELS {
                let (x, y, z) = (at % BRICK_DIM, at / BRICK_DIM % BRICK_DIM, at / PLANE);
                let voxel = voxel_of(coord.origin(), x, y, z);
                let (found, wanted) = (new.sample_voxel(voxel), old.sample_voxel(voxel - by));
                prop_assert!(
                    found.to_bits() == wanted.to_bits(),
                    "{voxel} is {found} and not {wanted}"
                );
            }
        }}}
    }

    /// The box asked about, of the volume and of a copy that it may reach out
    /// of, is the question asked voxel by voxel.
    #[test]
    fn one_end_of_a_box_is_every_voxel_of_it(
        seed in any::<u64>(),
        corners in prop::collection::vec(([-50i32..=80, -50i32..=80, -50i32..=80], [0i32..=20, 0i32..=20, 0i32..=20]), 40),
    ) {
        let volume = torn(seed);
        let mut region = FieldRegion::new();
        let (least, most) = (IVec3::splat(-10), IVec3::splat(30));
        volume.snapshot(least, most, &mut region);
        for (lo, size) in corners {
            let lo = IVec3::from(lo);
            let hi = lo + IVec3::from(size);
            let slow = |read: &dyn Fn(IVec3) -> f32| {
                let first = read(lo);
                let one = (lo.z..=hi.z).all(|z| (lo.y..=hi.y).all(|y| (lo.x..=hi.x).all(|x| {
                    read(IVec3::new(x, y, z)) == first
                })));
                (one && (first == INSIDE || first == OUTSIDE)).then_some(first)
            };
            prop_assert_eq!(volume.one_end_in(lo, hi), slow(&|at| volume.sample_voxel(at)));
            prop_assert_eq!(region.one_end(lo, hi), slow(&|at| region.get(at)));
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2000))]

    /// The box a map says a run of new voxels is read from holds both of the
    /// voxels each read lies between, on each axis, in the arithmetic the read
    /// is made in.
    #[test]
    fn a_box_holds_every_voxel_read_from_it(
        by in placement(),
        voxel_size in prop_oneof![Just(0.0625f32), Just(0.5), Just(0.3), float_in(0.03..=2.0)],
        ratio in prop_oneof![Just(1.0f32), float_in(0.1..=8.0)],
        corner in [-2000i32..=2000, -2000i32..=2000, -2000i32..=2000],
        side in prop_oneof![Just(4i32), Just(8), Just(16)],
    ) {
        let lo = IVec3::from(corner);
        let hi = lo + IVec3::splat(side - 1);
        let check = |placed: &dyn Fn(IVec3) -> Vec3, (from, to): (IVec3, IVec3)| {
            for index in 0..side * side * side {
                let voxel = lo + IVec3::new(index % side, index / side % side, index / (side * side));
                let read = (placed(voxel) / voxel_size).floor().as_ivec3();
                prop_assert!(
                    read.cmpge(from).all() && (read + IVec3::ONE).cmple(to).all(),
                    "{voxel} is read at {read}, out of {from} to {to}"
                );
            }
            Ok(())
        };
        let moved = crate::transform::Moved { by, voxel_size };
        check(&|voxel| moved.from(voxel), moved.reads(lo, hi))?;
        let resized = crate::resample::Resized { from: voxel_size, to: voxel_size * ratio };
        check(&|voxel| resized.from(voxel), resized.reads(lo, hi))?;
    }
}
