// SPDX-License-Identifier: AGPL-3.0-only

//! What a mask and a layer of paint keep of themselves (`volume/kept.rs`) is
//! what reading every voxel finds, whatever was done to the body and in
//! whatever order (issue 667).

use glam::{IVec3, Quat, Vec3};
use proptest::prelude::*;
use rustc_hash::FxHashMap;

use super::kept::KeptBricks;
use super::shared_tests::{Act, Sculpted, an_act, ball};
use crate::body::Document;
use crate::brick::{BRICK_DIM, BRICK_VOXELS, Brick, BrickCoord, NARROW_BAND, OUTSIDE};
use crate::mask::{MaskBrick, MaskFilter, PROTECTED, UNMASKED};
use crate::orientation::{AxisRotation, Facing};
use crate::paint::field::{BARE, tone};
use crate::project::{ProjectState, read, write};
use crate::similarity::Similarity;
use crate::volume::Volume;

/// One thing done to a body: a write by one of its doors, or the whole body
/// or its whole mask made anew.
#[derive(Debug, Clone)]
enum Step {
    Write(Act),
    /// Whole bricks of the mask and of the paint brought to one value, which
    /// a fold makes tiles of or drops, in a stroke or out of one.
    Level {
        from: IVec3,
        bricks: i32,
        value: u8,
        stroke: bool,
    },
    /// The mask blurred, grown or shrunk by its filter.
    Filter(MaskFilter),
    /// The mask laid whole: nothing, or everything.
    Whole(bool),
    /// The mask as it was before the last of those two.
    PutBack,
    Invert,
    /// Moved by whole bricks, as a copy is; or by voxels.
    Copied(IVec3),
    Shifted(IVec3),
    Turned,
    Warped,
    Resampled,
    /// Written to a file and read back.
    Reopened,
}

fn a_step() -> impl Strategy<Value = Step> {
    let by = || (-3..4i32, -3..4i32, -3..4i32).prop_map(IVec3::from);
    let filter = prop_oneof![
        Just(MaskFilter::Blur),
        Just(MaskFilter::Sharpen),
        Just(MaskFilter::Grow),
        Just(MaskFilter::Shrink)
    ];
    prop_oneof![
        8 => an_act().prop_map(Step::Write),
        3 => (by(), 0..3i32, prop_oneof![Just(0u8), Just(PROTECTED), any::<u8>()], any::<bool>())
            .prop_map(|(from, bricks, value, stroke)| Step::Level {
                from: from.clamp(IVec3::NEG_ONE, IVec3::ZERO),
                bricks,
                value,
                stroke,
            }),
        1 => filter.prop_map(Step::Filter),
        1 => any::<bool>().prop_map(Step::Whole),
        1 => Just(Step::PutBack),
        2 => Just(Step::Invert),
        1 => by().prop_map(Step::Copied),
        1 => by().prop_map(Step::Shifted),
        1 => Just(Step::Turned),
        1 => Just(Step::Warped),
        1 => Just(Step::Resampled),
        1 => Just(Step::Reopened),
    ]
}

/// Do `step`, `last` the mask that [`Step::PutBack`] puts back. A body made
/// anew has no stroke to undo.
fn take(step: &Step, it: &mut Sculpted, last: &mut Option<crate::MaskField>, other: &Volume) {
    let body = &mut it.body;
    let anew = match step {
        Step::Write(act) => return it.act(act, other),
        Step::Level { from, bricks, value, stroke } => {
            let first = BrickCoord(*from);
            let (lo, hi) =
                (first.origin(), first.max_voxel() + IVec3::X * bricks * BRICK_DIM as i32);
            if *stroke {
                body.begin_stroke();
            }
            body.edit_mask(lo, hi, |_, _, _| *value);
            let paint = if *value == 0 { BARE } else { tone(*value) };
            body.edit_paint(lo, hi, |_, _, _, _| paint);
            if *stroke {
                it.last = body.end_stroke();
            }
            return;
        }
        Step::Filter(filter) => {
            let mask = body.mask().filtered(*filter, 1.0);
            *last = Some(body.replace_mask(mask));
            return;
        }
        Step::Whole(protected) => {
            let mask = body.mask().cleared(*protected);
            *last = Some(body.replace_mask(mask));
            return;
        }
        Step::PutBack => {
            if let Some(mask) = last.take() {
                *last = Some(body.replace_mask(mask));
            }
            return;
        }
        Step::Invert => {
            drop(body.flip_mask_polarity());
            return;
        }
        Step::Copied(by) => body.duplicated(*by),
        Step::Shifted(by) => body.shifted(*by),
        Step::Turned => body.rotated(AxisRotation::taking(Facing::Right, Facing::Up)),
        Step::Warped => body.warped(Similarity::about(
            Vec3::ZERO,
            Quat::from_rotation_y(0.4),
            Vec3::splat(0.8),
            Vec3::X,
        )),
        Step::Resampled => body.resampled(body.voxel_size() * 1.25),
        Step::Reopened => {
            let mut bytes = Vec::new();
            let doc = Document::from_volume(body.duplicated(IVec3::ZERO));
            write(&mut bytes, &doc, &ProjectState::default()).expect("written");
            let (doc, _) = read(&mut bytes.as_slice()).expect("read");
            doc.active_volume().duplicated(IVec3::ZERO)
        }
    };
    *it = Sculpted::of(anew);
    *last = None;
}

/// [`Volume::mask_fill`], every voxel read.
fn fill_by_voxel(volume: &Volume) -> f32 {
    let mut bricks: Vec<BrickCoord> = volume.brick_coords().collect();
    bricks.extend(volume.mask().brick_coords());
    bricks.sort_unstable();
    bricks.dedup();
    let sum: u64 = (bricks.iter())
        .flat_map(|brick| (0..BRICK_VOXELS).map(|index| (volume.mask().slab(*brick), index)))
        .map(|(slab, index)| u64::from(volume.mask().resolve(slab.byte_at(index))))
        .sum();
    sum as f32 / (bricks.len() as f32 * BRICK_VOXELS as f32 * PROTECTED as f32)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(24))]

    /// See the module. After each step what is kept is what a fresh count
    /// finds, for the mask and for each layer, and the card's number is the
    /// one that reading every voxel gives, to the bit.
    #[test]
    fn what_is_kept_is_what_a_fresh_count_finds(
        steps in prop::collection::vec(a_step(), 1..10),
    ) {
        let (mut it, other) = (Sculpted::of(ball()), ball());
        let mut last = None;
        for (nth, step) in steps.iter().enumerate() {
            take(step, &mut it, &mut last, &other);
            let body = &it.body;
            prop_assert!(body.mask().is_kept_right(), "the mask's, after {nth}: {step:?}");
            for layer in body.layer_fields() {
                prop_assert!(layer.is_kept_right(), "a layer's, after {nth}: {step:?}");
            }
            let (kept, read) = (body.mask_fill(), fill_by_voxel(body));
            prop_assert_eq!(kept.to_bits(), read.to_bits(), "{} for {}, after {}", kept, read, nth);
        }
    }
}

/// A stroke that writes one voxel looks at the bricks it wrote when it ends,
/// and one that writes none looks at none.
#[test]
fn a_release_looks_at_what_the_stroke_wrote() {
    let mut volume = ball();
    volume.begin_stroke();
    volume.end_stroke();
    assert_eq!(volume.mask().waiting_to_fold(), 0);
    let at = IVec3::splat(8);
    volume.begin_stroke();
    volume.edit_mask(at, at, |_, _, held| held ^ 1);
    volume.edit_paint(at, at, |_, _, _, _| [1, 2, 3, 255]);
    assert_eq!(volume.mask().waiting_to_fold(), 1);
    assert_eq!(volume.paint().waiting_to_fold(), 1);
    volume.end_stroke();
    assert_eq!(volume.mask().waiting_to_fold(), 0);
    assert_eq!(volume.paint().waiting_to_fold(), 0);
}

/// A tile of what a brick that is not there reads as says nothing, and the
/// next fold drops it, however it came to be there.
#[test]
fn a_tile_that_says_nothing_is_dropped() {
    let mut volume = ball();
    let far = BrickCoord::new(9, 9, 9);
    volume.begin_stroke();
    volume.mask_mut_unrecorded().restore_brick(far, Some(MaskBrick::Uniform(UNMASKED)));
    assert!(volume.mask().brick(far).is_some());
    volume.end_stroke();
    assert!(volume.mask().brick(far).is_none());
}

/// A body made from another has bricks to fold that no door of its own wrote,
/// and its first release folds them.
#[test]
fn a_body_made_anew_folds_what_its_source_had_not() {
    let mut source = ball();
    let brick = BrickCoord(IVec3::ZERO);
    source.edit_mask(brick.origin(), brick.max_voxel(), |_, _, _| 77);
    let turned = source.rotated(AxisRotation::taking(Facing::Right, Facing::Up));
    for mut made in [source.duplicated(IVec3::X), turned] {
        let was = made.stats().mask_dense_bricks;
        made.begin_stroke();
        made.end_stroke();
        assert_eq!(made.stats().mask_dense_bricks, was - 1);
    }
}

/// What is kept of a brick goes with it when a copy of the body is moved, and
/// goes when the brick does.
#[test]
fn what_is_kept_of_a_brick_goes_where_it_goes() {
    let mut volume = ball();
    let brick = BrickCoord(IVec3::ZERO);
    volume.begin_stroke();
    volume.edit_mask(brick.origin(), brick.max_voxel(), |at, _, _| at.x as u8);
    volume.end_stroke();
    let moved = volume.duplicated(IVec3::X);
    assert!(moved.mask().is_kept_right());
    assert_eq!(moved.mask_fill(), volume.mask_fill());
    volume.mask_mut_unrecorded().restore_brick(brick, None);
    assert!(volume.mask().is_kept_right());
    assert_eq!(volume.mask_fill(), fill_by_voxel(&volume));
}

/// A grid made elsewhere may hold a tile that says nothing, or an array of
/// one value: its first fold makes of them what any fold would.
#[test]
fn a_grid_made_elsewhere_is_folded_whole() {
    let mut dense = MaskBrick::Uniform(77);
    dense.open();
    let bricks = [MaskBrick::Uniform(UNMASKED), dense, MaskBrick::Uniform(5)];
    let map: FxHashMap<BrickCoord, MaskBrick> =
        (0..).map(|x| BrickCoord::new(x, 0, 0)).zip(bricks).collect();
    let mut kept = KeptBricks::from(map);
    assert!(kept.is_as_counted_afresh());
    assert_eq!(kept.sum(), 82 * BRICK_VOXELS as u64);
    kept.fold();
    assert_eq!(kept.len(), 2);
    assert!(kept.values().all(|brick| matches!(brick, MaskBrick::Uniform(_))));
}

/// Where the bricks lie apart and in no order, and the lowest is not the
/// first: the lowest point is the least that any voxel's distance leaves.
#[test]
fn the_lowest_point_is_the_lowest_of_every_part() {
    let mut volume = Volume::new(0.5);
    let parts = [(Vec3::new(-30.0, 4.0, 9.0), 6.0), (Vec3::new(35.0, -9.3, -20.0), 3.1)];
    for (centre, radius) in parts {
        volume.edit_box(centre - 8.0, centre + 8.0, |at, held| {
            held.min((at.distance(centre) - radius) / 0.5)
        });
    }
    let lowest = volume.lowest_point().expect("two balls");
    assert!((lowest - (-9.3 - 3.1)).abs() < 0.02, "the lowest point is at {lowest}");
}

/// A mask from a filter or a recipe is added up as it is made: the moves of
/// the next stroke read what that stroke changed and not the whole of it.
#[test]
fn a_mask_made_whole_is_added_up_as_it_is_made() {
    let mut volume = ball();
    let brick = BrickCoord(IVec3::ZERO);
    volume.edit_mask(brick.origin(), brick.max_voxel(), |at, _, _| at.x as u8);
    let blurred = volume.mask().filtered(MaskFilter::Blur, 1.0);
    let bricks = blurred.brick_coords().filter_map(|at| Some((at, blurred.brick(at)?.clone())));
    for made in [volume.mask().generated(bricks.collect()), blurred] {
        assert!(made.brick_coords().next().is_some() && made.is_kept_right());
        assert_eq!(made.waiting_to_add_up(), 0);
    }
}

/// The outermost bricks on every side are dense and hold plain outside, as a
/// voxel written and rubbed out leaves one: the box and the lowest point are
/// what reading every voxel finds. The lowest point is over the last column of
/// a brick, along x and along z, so that a column missed is seen.
#[test]
fn bricks_of_nothing_round_a_body_are_passed_over() {
    let mut volume = Volume::new(1.0);
    let side = BRICK_DIM as i32;
    // Two balls on a slant, so that the low sides of the box are found by the
    // searches from below alone, and the high ones by those from above.
    let low = IVec3::new(side - 1, side / 2, side - 1).as_vec3();
    for centre in [low, low + 50.0] {
        let ball = |at: Vec3, held: f32| held.min(at.distance(centre) - 6.3);
        volume.edit_box(centre - 12.0, centre + 12.0, ball);
    }
    // Past the balls on each side, and on the low sides two deep.
    for axis in 0..3 {
        for step in [-2, -1, 4] {
            let mut brick = IVec3::ZERO;
            brick[axis] = step;
            let voxel = brick * side + 5;
            volume.edit_voxels(voxel, voxel, |_, _, _| 0.0);
            volume.edit_voxels(voxel, voxel, |_, _, _| OUTSIDE);
            let left = volume.brick(BrickCoord(brick));
            assert!(matches!(left, Some(Brick::Dense(_))), "nothing dense was left at {brick}");
        }
    }

    let reach = 4 * side;
    let every = (-reach..=reach).flat_map(|z| {
        (-reach..=reach).flat_map(move |y| (-reach..=reach).map(move |x| IVec3::new(x, y, z)))
    });
    let held: Vec<(IVec3, f32)> = every
        .map(|voxel| (voxel, volume.sample_voxel(voxel)))
        .filter(|(_, distance)| distance.abs() < NARROW_BAND)
        .collect();
    let low = held.iter().map(|(voxel, _)| *voxel).reduce(IVec3::min).expect("two balls");
    let high = held.iter().map(|(voxel, _)| *voxel).reduce(IVec3::max).expect("two balls");
    assert_eq!(volume.surface_bounds(), Some((low.as_vec3(), high.as_vec3())));
    let layer = held.iter().filter(|(voxel, _)| voxel.y == low.y);
    let least = layer.map(|(_, distance)| *distance).reduce(f32::min).expect("a layer");
    assert_eq!(volume.lowest_point(), Some(low.y as f32 + least));
}
