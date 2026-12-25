// SPDX-License-Identifier: AGPL-3.0-only

//! The mask and the paint made anew, held to the loop each had for itself:
//! every voxel of every brick reached, looked up one at a time ([`slowly`]).

use glam::{Quat, Vec3};
use proptest::prelude::*;

use super::*;
use crate::brick::{BRICK_VOXELS, Block};
use crate::mask::MaskBrick;
use crate::orientation::Facing;
use crate::paint::field::PaintBrick;
use crate::rebuild::tests::placement;
use crate::testing::{Noise, float_in};

/// A gather written out the slow way, `source_of` with it: a voxel at a time,
/// and what is stored worked out from all of a brick's voxels. The old brick
/// the last voxel came from is kept, and looked up again only for another:
/// the lookups were most of what these tests took.
fn slowly<B: SideBrick>(
    old: &Bricks<B>,
    wanted: impl IntoIterator<Item = BrickCoord>,
    source_of: impl Fn(IVec3) -> IVec3,
) -> Bricks<B> {
    let mut new = Bricks::default();
    let mut last: Option<(BrickCoord, Option<&B>)> = None;
    for coord in wanted {
        let read = |index: usize| {
            let (x, y, z) =
                (index % BRICK_DIM, index / BRICK_DIM % BRICK_DIM, index / (BRICK_DIM * BRICK_DIM));
            let cell = source_of(voxel_of(coord.origin(), x, y, z));
            let source = BrickCoord::containing(cell);
            let local = (cell - source.origin()).as_uvec3();
            let index = brick_index(local.x as usize, local.y as usize, local.z as usize);
            let brick = match last {
                Some((kept, brick)) if kept == source => brick,
                _ => last.insert((source, old.get(&source))).1,
            };
            brick.map_or(B::ABSENT, |brick| brick.at(index))
        };
        let values: Vec<B::Value> = (0..BRICK_VOXELS).map(read).collect();
        if values.iter().any(|value| *value != values[0]) {
            let mut brick = B::tile(B::ABSENT);
            brick.open().copy_from_slice(&values);
            new.insert(coord, brick);
        } else if values[0] != B::ABSENT {
            new.insert(coord, B::tile(values[0]));
        }
    }
    new
}

/// Every new brick an old one reaches, `goes` being where a box of old voxels
/// comes to lie.
fn reached_slowly<B>(
    old: &Bricks<B>,
    goes: impl Fn(IVec3, IVec3) -> (IVec3, IVec3),
) -> FxHashSet<BrickCoord> {
    let mut wanted = FxHashSet::default();
    for coord in old.keys() {
        let (low, high) = goes(coord.origin(), coord.max_voxel());
        let (low, high) = (BrickCoord::containing(low).0, BrickCoord::containing(high).0);
        for z in low.z..=high.z {
            for y in low.y..=high.y {
                for x in low.x..=high.x {
                    wanted.insert(BrickCoord::new(x, y, z));
                }
            }
        }
    }
    wanted
}

fn resampled_slowly<B: SideBrick>(old: &Bricks<B>, from: f32, to: f32) -> Bricks<B> {
    let (ratio, inverse) = (from / to, to / from);
    let pad = IVec3::splat(gather_pad(ratio));
    let wanted = reached_slowly(old, |low, high| {
        (
            (low.as_vec3() * ratio).floor().as_ivec3() - pad,
            (high.as_vec3() * ratio).ceil().as_ivec3() + pad,
        )
    });
    slowly(old, wanted, |voxel| (voxel.as_vec3() * inverse).round().as_ivec3())
}

fn shifted_slowly<B: SideBrick>(old: &Bricks<B>, by: IVec3) -> Bricks<B> {
    let wanted = reached_slowly(old, |low, high| (low + by, high + by));
    slowly(old, wanted, |voxel| voxel - by)
}

fn warped_slowly<B: SideBrick>(old: &Bricks<B>, by: Similarity, voxel_size: f32) -> Bricks<B> {
    let pad = IVec3::splat(gather_pad(by.scale.max_element()));
    let wanted = reached_slowly(old, |low, high| {
        let (low, high) =
            forward_bounds(by, low.as_vec3() * voxel_size, high.as_vec3() * voxel_size);
        ((low / voxel_size).floor().as_ivec3() - pad, (high / voxel_size).ceil().as_ivec3() + pad)
    });
    slowly(old, wanted, |voxel| {
        (by.inverse_transform_point(voxel.as_vec3() * voxel_size) / voxel_size).round().as_ivec3()
    })
}

/// The same bricks, stored the same way, with the same values in them.
fn assert_same<B: SideBrick>(found: &Bricks<B>, wanted: &Bricks<B>, what: &str) {
    let sorted = |bricks: &Bricks<B>| {
        let mut coords: Vec<BrickCoord> = bricks.keys().copied().collect();
        coords.sort();
        coords
    };
    assert_eq!(sorted(found), sorted(wanted), "{what}: which bricks there are");
    for (coord, wanted) in wanted {
        match (found[coord].held(), wanted.held()) {
            (Held::Uniform(a), Held::Uniform(b)) => assert!(a == b, "{what}: tile {coord:?}"),
            (Held::Dense(a), Held::Dense(b)) => {
                let wrong = (0..BRICK_VOXELS).find(|&at| a[at] != b[at]);
                assert_eq!(wrong, None, "{what}: the first voxel of {coord:?} that is wrong");
            }
            (found, _) => panic!(
                "{what}: {coord:?} is stored as one value ({}) and should not be, or the reverse",
                matches!(found, Held::Uniform(_))
            ),
        }
    }
}

/// A grid no brush would leave, its values made by `of`: bricks that are not
/// there, that are tiles (of nothing among them), arrays of one value, arrays
/// with something in one box of them, and arrays with a value of its own at
/// every voxel.
fn torn<B: SideBrick>(seed: u64, of: impl Fn(u8) -> B::Value) -> Bricks<B> {
    let mut random = Noise::seeded(seed);
    let mut bricks = Bricks::default();
    for index in 0..12 {
        let coord = BrickCoord::new(index % 3 - 1, index / 3 % 2 - 1, index / 6 - 1);
        let one = [B::ABSENT, of(1), of(200)][random.below(3)];
        let brick = match random.below(8) {
            0 | 1 => continue,
            2 | 3 => B::tile(one),
            kind => {
                let mut brick = B::tile(one);
                let voxels = brick.open();
                let low: [usize; 3] = std::array::from_fn(|_| random.below(BRICK_DIM));
                let side = 1 + random.below(BRICK_DIM);
                for (at, value) in voxels.iter_mut().enumerate() {
                    let here =
                        [at % BRICK_DIM, at / BRICK_DIM % BRICK_DIM, at / (BRICK_DIM * BRICK_DIM)];
                    let inside =
                        (0..3).all(|axis| (low[axis]..low[axis] + side).contains(&here[axis]));
                    match kind {
                        4 | 5 if inside => *value = of(7),
                        6 => *value = of(random.byte()),
                        _ => {}
                    }
                }
                brick
            }
        };
        bricks.insert(coord, brick);
    }
    bricks
}

fn masked(seed: u64) -> Bricks<MaskBrick> {
    torn(seed, |byte| byte)
}

fn paint_of(byte: u8) -> [u8; 4] {
    [byte, byte / 3, 255 - byte, byte.wrapping_mul(5)]
}

fn painted(seed: u64) -> Bricks<PaintBrick> {
    torn(seed, paint_of)
}

/// Two bricks side by side: an array with a value of its own at every voxel,
/// and beside it one with something in one box of it, up to the side between
/// them. They stand where, 9.6 times as fine, what comes of their faces goes
/// into new bricks at both ends: a gather that reaches a voxel past a face,
/// or none, leaves some of it out.
fn two_bricks<B: SideBrick>(of: impl Fn(u8) -> B::Value) -> Bricks<B> {
    let mut random = Noise::seeded(1);
    let (mut noise, mut boxed) = (B::tile(B::ABSENT), B::tile(B::ABSENT));
    noise.open().fill_with(|| of(random.byte()));
    let voxels = boxed.open();
    for z in 9..27 {
        for y in 5..20 {
            voxels[brick_index(0, y, z)..brick_index(13, y, z)].fill(of(7));
        }
    }
    Bricks::from_iter([(BrickCoord::new(0, 1, 0), noise), (BrickCoord::new(1, 1, 0), boxed)])
}

/// The new voxel over the old. The least and the most are far past what is
/// ever asked, and 1.11 and 0.9 bring new voxels all but halfway between two
/// old ones.
const RATIOS: [f32; 9] = [0.104, 0.5, 0.9, 1.0, 1.11, 1.25, 2.0, 4.0, 9.6];

fn check_resample<B: SideBrick>(old: &Bricks<B>, ratio: f32, what: &str) {
    let what = format!("{what}, ratio {ratio}");
    let (from, to) = (0.3, 0.3 * ratio);
    assert_same(&resampled(old, from, to, None), &resampled_slowly(old, from, to), &what);
}

fn check_warp<B: SideBrick>(old: &Bricks<B>, by: Similarity, what: &str) {
    assert_same(&warped(old, by, 0.5), &warped_slowly(old, by, 0.5), what);
}

#[test]
fn a_resample_takes_the_nearest_voxel() {
    for ratio in RATIOS {
        // So fine that each old brick is nine hundred new ones.
        if ratio < 0.5 {
            check_resample(&two_bricks::<MaskBrick>(|byte| byte), ratio, "mask");
            check_resample(&two_bricks::<PaintBrick>(paint_of), ratio, "paint");
            continue;
        }
        for seed in 0..4 {
            check_resample(&masked(seed), ratio, &format!("mask {seed}"));
            check_resample(&painted(seed), ratio, &format!("paint {seed}"));
        }
    }
}

/// What the pinned seeds of the two tests below that found something draw
/// (`proptest-regressions/`), for the mask and for the paint: a seed replays
/// one of them, by its draw.
#[test]
fn what_the_pinned_seeds_draw_is_right_for_the_mask_and_for_the_paint() {
    check_resample(&masked(18173542549396583300), 0.5, "mask");
    check_resample(&painted(18173542549396583300), 0.5, "paint");
    for (seed, turn, scale, translation) in [
        (
            12165264861892308116,
            Quat::from_xyzw(1.0, 0.0, 0.0, -4.371139e-8),
            Vec3::new(2.0, 1.3978761, 0.5),
            Vec3::new(-269.5, 287.5, -369.0),
        ),
        (
            2975015515456734205,
            Quat::from_xyzw(0.70710677, 0.70710677, 0.0, -4.371139e-8),
            Vec3::new(2.0910616, 2.0, 1.0),
            Vec3::new(24.5, -194.36713, -379.82956),
        ),
    ] {
        let by = Similarity { rotation: turn, scale, translation };
        check_warp(&masked(seed), by, "mask");
        check_warp(&painted(seed), by, "paint");
    }
}

// A case is a mask or a paint, not both: it is one code that makes the two
// anew, and what differs between them is what they say of a brick (`SideBrick`).
proptest! {
    #![proptest_config(ProptestConfig::with_cases(24))]

    #[test]
    fn any_grid_is_resampled_as_it_was_a_voxel_at_a_time(
        seed in any::<u64>(),
        ratio in prop_oneof![Just(0.5f32), Just(2.0), float_in(0.4..=4.5)],
        paint in any::<bool>(),
    ) {
        if paint {
            check_resample(&painted(seed), ratio, "paint");
        } else {
            check_resample(&masked(seed), ratio, "mask");
        }
    }

    #[test]
    fn any_grid_is_put_anywhere_as_it_was_a_voxel_at_a_time(
        seed in any::<u64>(), by in placement(), paint in any::<bool>(),
    ) {
        if paint {
            check_warp(&painted(seed), by, "paint");
        } else {
            check_warp(&masked(seed), by, "mask");
        }
    }

    /// One of whole bricks moves them as they are stored, whatever is in them,
    /// so there it is what each voxel reads as that is held to.
    #[test]
    fn any_grid_is_shifted_voxel_by_voxel(
        seed in any::<u64>(), x in -40i32..=40, y in -40i32..=40, z in -40i32..=40,
        whole in any::<bool>(), paint in any::<bool>(),
    ) {
        let by = if whole { IVec3::new(x, y, z) / 20 * 32 } else { IVec3::new(x, y, z) };
        fn check<B: SideBrick>(old: &Bricks<B>, by: IVec3) {
            let mut found = shifted(old, by);
            if by % 32 == IVec3::ZERO {
                found = found
                    .into_iter()
                    .filter_map(|(coord, brick)| Some((coord, settled(brick)?)))
                    .collect();
            }
            assert_same(&found, &shifted_slowly(old, by), &format!("by {by}"));
        }
        if paint {
            check(&painted(seed), by);
        } else {
            check(&masked(seed), by);
        }
    }

    /// A map that bends, given the bricks it is wanted in.
    #[test]
    fn any_grid_goes_through_any_map(
        seed in any::<u64>(), pull in float_in(0.0..=0.2), paint in any::<bool>(),
    ) {
        fn check<B: SideBrick>(old: &Bricks<B>, pull: f32, what: &str) {
            let wanted: Vec<BrickCoord> =
                bricks_between(IVec3::new(-2, -1, -1), IVec3::new(1, 0, 0)).collect();
            let bent = |voxel: IVec3| {
                let at = voxel.as_vec3();
                (at + Vec3::new((at.y * pull).sin(), at.x * pull, at.z * pull) * 3.0)
                    .round()
                    .as_ivec3()
            };
            let slowly = slowly(old, wanted.iter().copied(), bent);
            assert_same(&through(old, &wanted, bent), &slowly, what);
        }
        if paint {
            check(&painted(seed), pull, "paint");
        } else {
            check(&masked(seed), pull, "mask");
        }
    }

    /// One value over a box is every voxel of it, and one that is not there
    /// counts as what it reads as. A small box is answered to the voxel: that
    /// it holds one value is never missed.
    #[test]
    fn one_value_over_a_box_is_every_voxel_of_it(
        seed in any::<u64>(),
        low in [-40i32..=70, -40i32..=40, -40i32..=40],
        side in prop_oneof![0i32..=4, 0i32..=40],
    ) {
        fn check<B: SideBrick>(old: &Bricks<B>, low: IVec3, high: IVec3) {
            let read = |voxel: IVec3| {
                let source = BrickCoord::containing(voxel);
                look(old, source).at(voxel - source.origin())
            };
            let first = read(low);
            let one = (low.z..=high.z).all(|z| {
                (low.y..=high.y)
                    .all(|y| (low.x..=high.x).all(|x| read(IVec3::new(x, y, z)) == first))
            });
            match one_over(old, low, high) {
                Some(found) => assert!(one && found == first, "{low} to {high} is not one value"),
                None => assert!(!one || high.x - low.x > 29, "{low} to {high} is one value"),
            }
        }
        let low = IVec3::from(low);
        check(&masked(seed), low, low + side);
        check(&painted(seed), low, low + side);
    }
}

/// A brick with one small box of something in it, away from its sides.
fn dabbed() -> Bricks<PaintBrick> {
    let mut brick = PaintBrick::tile(PaintBrick::ABSENT);
    let voxels = brick.open();
    for z in 12..18 {
        for y in 12..18 {
            voxels[brick_index(12, y, z)..brick_index(18, y, z)].fill([9, 8, 7, 255]);
        }
    }
    Bricks::from_iter([(BrickCoord::new(1, 0, -1), brick)])
}

/// Finer, a new brick is opened only if more than one value ends up in it:
/// what comes from a part of an old brick with nothing in it is nothing by
/// the asking alone.
#[test]
fn a_finer_brick_with_nothing_in_it_is_not_worked_out() {
    let old = dabbed();
    for ratio in [0.5, 0.25] {
        let (new, counted) = tally::counted(|| resampled(&old, 0.5, 0.5 * ratio, None));
        assert!(!new.is_empty(), "the dab is there");
        assert_eq!(
            counted.visited_in(tally::Grid::Paint),
            (new.len() * BRICK_VOXELS) as u64,
            "ratio {ratio}"
        );
    }
}

/// Turned, only the small boxes round the edge of what is there are read a
/// voxel at a time: here it is inside of 12 voxels a side however it lies, and
/// so inside of five boxes of four a side.
#[test]
fn a_turned_brick_is_read_only_where_there_is_something() {
    let old = dabbed();
    let turn = Quat::from_axis_angle(Vec3::ONE.normalize(), 0.5);
    let by = Similarity::about(Vec3::ZERO, turn, Vec3::ONE, Vec3::new(0.3, 4.1, -2.2));
    let (new, counted) = tally::counted(|| warped(&old, by, 0.5));
    assert!(!new.is_empty(), "the dab is there");
    let visited = counted.visited_in(tally::Grid::Paint);
    assert!(visited > 0 && visited <= 20 * 20 * 20, "{visited} voxels read for a dab of 216");
}

/// The mask and the paint are carried before the field turns such a scale
/// away, so they must come through it, and as they did. The maps go to the
/// mask and to the paint by turns, three to a scale, so each has every scale.
#[test]
fn a_nonsense_scale_is_come_through() {
    let (mask, paint) = (masked(5), painted(5));
    let mut turn = 0;
    for scale in [0.0, -0.0, -1.0, 1.0e-30, f32::NAN] {
        for scale in [Vec3::splat(scale), Vec3::new(1.0, scale, 2.0)] {
            // Far off, what a box is grown by against rounding is voxels, and
            // under a scale below nought it is taken off. And beside the last
            // voxel of a brick, the next brick comes from past where an `i32`
            // ends, all of it.
            for translation in [0.0, 15.5, 50_000.0].map(Vec3::splat) {
                let by = Similarity { rotation: Quat::IDENTITY, scale, translation };
                let what = format!("scale {scale}, moved by {translation}");
                turn += 1;
                if turn % 2 == 0 {
                    check_warp(&mask, by, &format!("mask, {what}"));
                } else {
                    check_warp(&paint, by, &format!("paint, {what}"));
                }
            }
        }
    }
}

#[test]
fn a_quarter_turn_takes_each_voxel_where_the_lattice_goes() {
    fn check<B: SideBrick>(old: &Bricks<B>, rotation: AxisRotation) {
        let new = turned(old, rotation);
        assert_eq!(new.len(), old.len(), "a brick for a brick");
        for (coord, brick) in old {
            for index in (0..BRICK_VOXELS).step_by(7) {
                let local = IVec3::new(
                    (index % BRICK_DIM) as i32,
                    (index / BRICK_DIM % BRICK_DIM) as i32,
                    (index / (BRICK_DIM * BRICK_DIM)) as i32,
                );
                let to = rotation.apply_voxel(coord.origin() + local);
                let source = BrickCoord::containing(to);
                assert!(look(&new, source).at(to - source.origin()) == brick.at(index), "{to}");
            }
            let to = BrickCoord(rotation.apply_voxel(coord.0));
            let tile = |brick: &B| matches!(brick.held(), Held::Uniform(_));
            assert_eq!(tile(&new[&to]), tile(brick), "stored as it was");
        }
    }
    let turns = [
        AxisRotation::taking(Facing::Up, Facing::Front),
        AxisRotation::taking(Facing::Up, Facing::Left),
        AxisRotation::taking(Facing::Front, Facing::Right),
        AxisRotation::taking(Facing::Up, Facing::Down),
    ];
    for rotation in turns {
        for seed in 0..3 {
            check(&masked(seed), rotation);
            check(&painted(seed), rotation);
        }
    }
}

/// Put where it already is, each voxel takes itself and no neighbour.
#[test]
fn a_grid_put_where_it_is_stays_as_it_is() {
    let old = painted(3);
    let still = Similarity::about(Vec3::ZERO, Quat::IDENTITY, Vec3::ONE, Vec3::ZERO);
    let settled_old = shifted_slowly(&old, IVec3::ZERO);
    assert_same(&warped(&old, still, 0.3), &settled_old, "left where it was");
    assert_same(&resampled(&old, 0.3, 0.3, None), &settled_old, "on its own lattice");
}
