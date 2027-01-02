// SPDX-License-Identifier: AGPL-3.0-only

//! The bits are the questions asked of a voxel at a time, and the two edits
//! that go by them leave what they left when they asked a voxel at a time:
//! the field, every layer's paint, the stroke's record of it, and the bricks
//! marked to be meshed again.

use glam::{IVec3, Vec3};
use proptest::prelude::*;
use proptest::test_runner::TestCaseResult;
use rustc_hash::FxHashMap;

use super::voxels;
use crate::brick::{BRICK_DIM, BRICK_VOXELS, Brick, BrickCoord, INSIDE, OUTSIDE};
use crate::brush::facing::Side;
use crate::paint::field::{BARE, PaintBrick, PaintField, Rgba, local_of, stored};
use crate::paint::layers::{Blend, LayerMeta, merge_fields};
use crate::surface::gradient;
use crate::testing::Noise;
use crate::volume::{Bits, Volume};

/// Whether the bit of voxel `index` is set.
fn is_set(bits: Option<&Bits>, index: usize) -> bool {
    bits.is_some_and(|bits| bits[index / BRICK_DIM] >> (index % BRICK_DIM) & 1 == 1)
}

/// Paint in patches of four voxels, some bare, some soft, no two seeds alike.
fn patches(seed: u64) -> impl Fn(IVec3) -> Rgba {
    let mut random = Noise::seeded(seed);
    let shades: Vec<Rgba> = (0..64)
        .map(|_| {
            let alpha = [0, 0, 1, 90, 255, 255][random.below(6)];
            stored([random.byte(), random.byte(), random.byte(), alpha])
        })
        .collect();
    move |voxel| {
        let patch = voxel.div_euclid(IVec3::splat(4));
        shades[(patch.x * 7 + patch.y * 13 + patch.z * 29).rem_euclid(64) as usize]
    }
}

/// What a body of these tests is made from.
#[derive(Debug, Clone)]
struct Made {
    seed: u64,
    centre: Vec3,
    radius: f32,
    /// Layers of paint above the first.
    layers: usize,
    /// Voxels written past the clamp, to nothing at all or to either side of
    /// the surface, wherever they fall.
    strays: usize,
    masked: bool,
}

fn made() -> impl Strategy<Value = Made> {
    let centre = (-6.0_f32..6.0, -6.0_f32..6.0, -6.0_f32..6.0);
    (any::<u64>(), centre, 3.0_f32..11.0, 0..3_usize, 0..40_usize, any::<bool>()).prop_map(
        |(seed, (x, y, z), radius, layers, strays, masked)| Made {
            seed,
            centre: Vec3::new(x, y, z),
            radius,
            layers,
            strays,
            masked,
        },
    )
}

const LOW: IVec3 = IVec3::splat(-24);
const HIGH: IVec3 = IVec3::splat(24);
/// The high corner of what a stroke edits: into the brick of one value that
/// [`body`] has beside the ball.
const STROKE_HIGH: IVec3 = IVec3::new(44, 24, 24);

/// Write voxels that no brush leaves into the dense bricks of `volume`.
fn stray(volume: &mut Volume, random: &mut Noise, strays: usize) {
    for _ in 0..strays {
        let coord =
            BrickCoord(IVec3::from_array(std::array::from_fn(|_| -(random.below(2) as i32))));
        if let Some(brick @ Brick::Dense(_)) = volume.bricks.get_mut(&coord) {
            brick.make_dense()[random.below(BRICK_VOXELS)] =
                [-3.0, 3.0, -4.0, 4.0, -0.0, 0.5, -1.5, f32::NAN][random.below(8)];
        }
    }
}

/// A ball across the corner where eight bricks meet, painted in layers, with
/// paint left where it has no surface and where it has no brick, and beside
/// it a brick that holds one value in the band.
fn body(made: &Made) -> Volume {
    let mut random = Noise::seeded(made.seed);
    let mut volume = Volume::new(1.0);
    volume.seed_sphere(made.centre, made.radius);
    let flat = BrickCoord::new(1, 0, 0);
    volume.bricks.insert(flat, Brick::Uniform([-1.0, 1.0, 0.0][random.below(3)]));
    stray(&mut volume, &mut random, made.strays);
    if made.masked {
        volume.edit_mask(LOW, HIGH, |voxel, _, _| (voxel.x * 9).rem_euclid(256) as u8);
    }
    for layer in 0..=made.layers {
        if layer > 0 {
            volume.add_layer("another", Blend::Normal).expect("room for a layer");
        }
        let paint = patches(random.next());
        volume.edit_paint(LOW, HIGH, |voxel, _, _, _| paint(voxel));
        // Paint that is on no surface, among the shape's bricks and past them.
        for _ in 0..20 {
            let voxel = IVec3::from_array(std::array::from_fn(|_| random.below(90) as i32 - 45));
            volume.paint_mut().write(voxel, paint(voxel));
        }
        for coord in [flat, BrickCoord::new(-2, 0, 0), BrickCoord::new(0, 1, 0)] {
            let brick = PaintBrick::Uniform(paint(coord.0 * 4));
            volume.paint_mut().insert(coord, brick);
        }
    }
    volume.dirty.drain().for_each(drop);
    volume
}

/// One layer's paint, how often it was written, and the stroke's record.
struct Layer {
    paint: Vec<(BrickCoord, PaintBrick)>,
    revision: u64,
    recorded: Option<Vec<(BrickCoord, Option<PaintBrick>)>>,
}

/// Everything an edit of the paint leaves but the field.
fn left_by(volume: &mut Volume) -> (Vec<Layer>, Vec<BrickCoord>) {
    let mut layers = Vec::new();
    volume.edit_each_layer(|volume, _| {
        let parts = volume.paint_parts();
        let mut paint: Vec<_> =
            parts.paint.bricks().iter().map(|(coord, brick)| (*coord, brick.clone())).collect();
        paint.sort_by_key(|(coord, _)| *coord);
        let recorded = parts.recorder.as_ref().map(|recorder| {
            let mut recorded: Vec<_> =
                recorder.iter().map(|(coord, brick)| (*coord, brick.clone())).collect();
            recorded.sort_by_key(|(coord, _)| *coord);
            recorded
        });
        layers.push(Layer { paint, revision: parts.paint.revision(), recorded });
    });
    let mut marked: Vec<_> = volume.dirty.coords().collect();
    marked.sort();
    (layers, marked)
}

/// Two bodies the same in all that an edit of the paint can change.
fn check_same(ours: &mut Volume, slow: &mut Volume) -> TestCaseResult {
    // The strays may be no number at all, which is equal to nothing: by bits.
    let bits = |volume: &Volume| {
        let mut bricks: Vec<(BrickCoord, Vec<u32>)> = volume
            .bricks
            .iter()
            .map(|(coord, brick)| match brick {
                Brick::Uniform(value) => (*coord, vec![value.to_bits()]),
                Brick::Dense(values) => (*coord, values.iter().map(|v| v.to_bits()).collect()),
            })
            .collect();
        bricks.sort();
        bricks
    };
    prop_assert!(bits(ours) == bits(slow), "the field differs");
    let ((ours, ours_marked), (slow, slow_marked)) = (left_by(ours), left_by(slow));
    prop_assert_eq!(ours.len(), slow.len());
    for (index, (ours, slow)) in ours.iter().zip(&slow).enumerate() {
        prop_assert!(ours.paint == slow.paint, "the paint of layer {} differs", index);
        prop_assert_eq!(ours.revision, slow.revision, "layer {}", index);
        prop_assert!(ours.recorded == slow.recorded, "the record of layer {} differs", index);
    }
    prop_assert_eq!(ours_marked, slow_marked, "the bricks marked");
    Ok(())
}

/// [`Volume::union_paint_from`] a voxel at a time, of the bodies of these
/// tests, whose layers are all plain paint: the look of `other` goes on the
/// layer in hand and every other is wiped there.
fn merge_a_voxel_at_a_time(into: &mut Volume, other: &Volume) {
    let stack = other.layer_stack();
    let metas: Vec<LayerMeta> = stack.iter().map(|(meta, _)| meta.clone()).collect();
    let fields: Vec<&PaintField> = stack.iter().map(|(_, field)| *field).collect();
    let flat = merge_fields(&metas, &fields, crate::paint::layers::CLAY);
    let in_hand = into.layers().active();
    let mut changed = Vec::new();
    into.edit_each_layer(|into, at| {
        let parts = into.paint_parts();
        for (coord, theirs) in flat.bricks() {
            let prior = parts.paint.brick(*coord).cloned();
            let mut brick = prior.clone().unwrap_or(PaintBrick::Uniform(BARE));
            let (mut lo, mut hi) = (IVec3::MAX, IVec3::MIN);
            for (index, held) in brick.open().iter_mut().enumerate() {
                let rgba = theirs.rgba_at(index);
                let laid = if at == in_hand { rgba } else { BARE };
                if rgba != BARE
                    && *held != laid
                    && other.has_material_at(coord.origin() + local_of(index))
                {
                    *held = laid;
                    lo = lo.min(coord.origin() + local_of(index));
                    hi = hi.max(coord.origin() + local_of(index));
                }
            }
            if lo.x > hi.x {
                continue;
            }
            if let Some(recorder) = parts.recorder.as_mut() {
                recorder.entry(*coord).or_insert(prior);
            }
            parts.paint.insert(*coord, brick);
            changed.push((lo, hi));
        }
    });
    for (lo, hi) in changed {
        into.mark_dirty_voxel_range(lo, hi);
    }
}

/// [`Volume::carry_paint_onto_new_surface`], a voxel at a time: each way along
/// the normal as far as the first voxel turned away.
fn carry_a_voxel_at_a_time(volume: &mut Volume, lo: IVec3, hi: IVec3) -> usize {
    let at = |volume: &Volume, voxel: IVec3| volume.sample_voxel(voxel);
    let mut new: Vec<(IVec3, Vec3)> = Vec::new();
    for z in lo.z..=hi.z {
        for y in lo.y..=hi.y {
            for x in lo.x..=hi.x {
                let voxel = IVec3::new(x, y, z);
                let dense = volume.brick(BrickCoord::containing(voxel));
                if !matches!(dense, Some(Brick::Dense(_)))
                    || !PaintField::paintable(at(volume, voxel))
                    || PaintField::paintable(volume.sample_voxel_before(voxel))
                {
                    continue;
                }
                let along = |axis: IVec3| at(volume, voxel + axis) - at(volume, voxel - axis);
                let out = Vec3::new(along(IVec3::X), along(IVec3::Y), along(IVec3::Z));
                let out = out.normalize_or_zero();
                if out != Vec3::ZERO {
                    new.push((voxel, out));
                }
            }
        }
    }
    let mut carried = 0;
    volume.edit_each_layer(|volume, _| {
        let paint = volume.paint();
        let mut found: FxHashMap<IVec3, Rgba> = FxHashMap::default();
        for &(voxel, out) in &new {
            if paint.at(voxel)[3] != 0 {
                continue;
            }
            let mut stopped = [false; 2];
            'search: for step in 1..=7 {
                for (way, side) in [-1.0_f32, 1.0].into_iter().enumerate() {
                    let at = (voxel.as_vec3() + out * (side * step as f32)).round().as_ivec3();
                    let slope = gradient(|voxel| volume.sample_voxel(voxel), at);
                    stopped[way] |= Side::at(out).takes(slope) <= 0.0;
                    if stopped[way] {
                        continue;
                    }
                    if paint.at(at)[3] != 0 {
                        found.insert(voxel, paint.at(at));
                        break 'search;
                    }
                }
            }
        }
        if found.is_empty() {
            return;
        }
        carried += found.len();
        volume.edit_paint(lo, hi, |voxel, _, held, _| {
            if held[3] != 0 {
                return held;
            }
            found.get(&voxel).copied().unwrap_or(held)
        });
    });
    carried
}

/// Merge `other` into a body both ways, in a stroke and out of one, and
/// twice, the second over what the first recorded. How many bricks of paint
/// the stroke recorded.
fn check_merge(
    into: &Made,
    other: &Made,
    again: &Made,
    in_a_stroke: bool,
) -> Result<usize, TestCaseError> {
    let (mut ours, mut slow) = (body(into), body(into));
    if in_a_stroke {
        ours.begin_stroke();
        slow.begin_stroke();
    }
    for other in [body(other), body(again)] {
        ours.union_paint_from(&other, None);
        merge_a_voxel_at_a_time(&mut slow, &other);
        check_same(&mut ours, &mut slow)?;
    }
    Ok(ours.paint_parts().recorder.as_ref().map_or(0, |recorder| recorder.len()))
}

/// Sculpt a painted body twice in one stroke, a ball put on it and strays
/// with it, and carry its paint after each both ways. The voxels given paint.
fn check_carry(
    made: &Made,
    pushes: [(Vec3, f32); 2],
    lo: IVec3,
    hi: IVec3,
) -> Result<usize, TestCaseError> {
    let strays = |volume: &mut Volume| {
        stray(volume, &mut Noise::seeded(made.seed ^ 5), made.strays);
    };
    check_carry_on([body(made), body(made)], strays, pushes, lo, hi)
}

/// [`check_carry`] on two bodies that are the same.
fn check_carry_on(
    [mut ours, mut slow]: [Volume; 2],
    strays: impl Fn(&mut Volume),
    pushes: [(Vec3, f32); 2],
    lo: IVec3,
    hi: IVec3,
) -> Result<usize, TestCaseError> {
    ours.begin_stroke();
    slow.begin_stroke();
    let mut carried = 0;
    for (at, radius) in pushes {
        for volume in [&mut ours, &mut slow] {
            volume.edit_voxels(LOW, STROKE_HIGH, |_, position, held| {
                held.min(position.distance(at) - radius)
            });
            strays(volume);
        }
        let by_bits = ours.carry_paint_onto_new_surface(lo, hi);
        prop_assert_eq!(by_bits, carry_a_voxel_at_a_time(&mut slow, lo, hi));
        check_same(&mut ours, &mut slow)?;
        carried += by_bits;
    }
    Ok(carried)
}

/// A wall of five voxels where eight bricks meet. Each face is painted in a
/// layer of its own, the far one's hidden and locked, and a third layer has
/// paint at one end of the wall only, where no stroke of these tests is.
fn wall() -> Volume {
    let mut volume = Volume::new(1.0);
    volume.edit_voxels(LOW, HIGH, |_, at, _| (at.z.abs() - 2.5).clamp(INSIDE, OUTSIDE));
    let layers: [fn(IVec3) -> bool; 3] = [|at| at.z < 0, |at| at.z > 0, |at| at.x < -20];
    for (layer, painted) in layers.into_iter().enumerate() {
        if layer > 0 {
            volume.add_layer("another", Blend::Normal).expect("room for a layer");
        }
        let paint = stored([90 * layer as u8, 40, 200, 255]);
        volume.edit_paint(LOW, HIGH, |at, _, _, _| if painted(at) { paint } else { BARE });
    }
    let far = volume.layers().metas()[0].clone();
    volume.set_layer_meta(0, LayerMeta { visible: false, locked: true, ..far });
    volume
}

/// A wall raised on both its faces has the paint of each in that face's own
/// layer, and the far face's in neither: the walk of one layer stops where
/// that of another does not.
#[test]
fn each_face_of_a_wall_is_given_its_own_layers_paint() {
    let pushes = [(Vec3::new(1.0, -2.0, 1.0), 6.0), (Vec3::new(-3.0, 2.0, -1.0), 6.0)];
    let carried = check_carry_on([wall(), wall()], |_| {}, pushes, LOW, HIGH);
    assert!(carried.expect("the same") > 300);
}

fn plain(seed: u64) -> Made {
    Made { seed, centre: Vec3::ZERO, radius: 9.0, layers: 2, strays: 12, masked: true }
}

/// The fixtures of the two properties do merge paint, and do carry it.
#[test]
fn the_fixtures_merge_and_carry() {
    let further = Made { centre: Vec3::X * 5.0, ..plain(2) };
    assert!(check_merge(&plain(1), &further, &plain(3), true).expect("the same") >= 8);
    let pushes = [(Vec3::Z * 9.0, 6.0), (Vec3::new(4.0, 0.0, 12.0), 7.0)];
    assert!(check_carry(&plain(1), pushes, LOW, HIGH).expect("the same") > 1000);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(24))]

    /// Of every voxel of every brick the body has and of those round them:
    /// has it material, and has it come into the band in this stroke.
    #[test]
    fn the_bits_are_the_questions_asked_a_voxel_at_a_time(
        made in made(),
        // At the ball, or at the brick of one value beside it.
        x in prop_oneof![-12.0_f32..12.0, 28.0_f32..40.0],
        (y, z) in (-12.0_f32..12.0, -12.0_f32..12.0),
        radius in 2.0_f32..9.0,
        lo in prop::array::uniform3(-40_i32..10),
        size in prop::array::uniform3(0_i32..50),
        whole in any::<bool>(),
    ) {
        let mut volume = body(&made);
        volume.begin_stroke();
        let at = Vec3::new(x, y, z);
        volume.edit_voxels(LOW, STROKE_HIGH, |_, position, held| held.min(position.distance(at) - radius));
        stray(&mut volume, &mut Noise::seeded(made.seed ^ 9), made.strays);
        let lo = IVec3::from_array(lo);
        let (lo, hi) = if whole { (LOW, STROKE_HIGH) } else { (lo, lo + IVec3::from_array(size)) };
        for coord in crate::paint::field::bricks_between(IVec3::splat(-2), IVec3::splat(1)) {
            let material = volume.material_in(coord);
            let new = volume.new_in_band(coord, lo, hi);
            prop_assert!(material.is_none_or(|bits| voxels(&bits).next().is_some()));
            prop_assert!(new.is_none_or(|bits| voxels(&bits).next().is_some()));
            let dense = matches!(volume.brick(coord), Some(Brick::Dense(_)));
            for index in 0..BRICK_VOXELS {
                let voxel = coord.origin() + local_of(index);
                let has_material = volume.has_material_at(voxel);
                prop_assert_eq!(is_set(material.as_ref(), index), has_material, "{}", voxel);
                let is_new = dense
                    && voxel.cmpge(lo).all()
                    && voxel.cmple(hi).all()
                    && PaintField::paintable(volume.sample_voxel(voxel))
                    && !PaintField::paintable(volume.sample_voxel_before(voxel));
                prop_assert_eq!(is_set(new.as_ref(), index), is_new, "{}", voxel);
            }
        }
    }

    /// The voxels of some bits are the ones set, in order.
    #[test]
    fn the_voxels_of_the_bits_are_the_bits_set(seed in any::<u64>()) {
        let mut random = Noise::seeded(seed);
        let bits: Bits = std::array::from_fn(|_| [0, 1, 1 << 31, u32::MAX, random.next() as u32][random.below(5)]);
        let set: Vec<usize> = (0..BRICK_VOXELS).filter(|index| is_set(Some(&bits), *index)).collect();
        prop_assert_eq!(voxels(&bits).collect::<Vec<_>>(), set);
    }

    #[test]
    fn a_merge_brings_the_paint_a_voxel_at_a_time_would(
        into in made(), other in made(), again in made(), in_a_stroke in any::<bool>(),
    ) {
        check_merge(&into, &other, &again, in_a_stroke)?;
    }

    #[test]
    fn paint_is_carried_where_a_voxel_at_a_time_would(
        made in made(),
        (x, y, z) in (-12.0_f32..40.0, -12.0_f32..12.0, -12.0_f32..12.0),
        radius in 2.0_f32..9.0,
        step in -4.0_f32..4.0,
        lo in prop::array::uniform3(-30_i32..0),
        size in prop::array::uniform3(0_i32..50),
        whole in any::<bool>(),
    ) {
        let at = Vec3::new(x, y, z);
        let lo = IVec3::from_array(lo);
        let (lo, hi) = if whole { (LOW, STROKE_HIGH) } else { (lo, lo + IVec3::from_array(size)) };
        check_carry(&made, [(at, radius), (at + step, radius)], lo, hi)?;
    }
}

/// A brick that the body has no part of, painted, brings nothing, and is not
/// put there: the shape there reads as [`OUTSIDE`].
#[test]
fn paint_with_no_brick_under_it_is_not_merged() {
    let mut other = Volume::new(1.0);
    other.paint_mut().insert(BrickCoord::new(0, 0, 0), PaintBrick::Uniform([1, 2, 3, 255]));
    assert_eq!(other.sample_voxel(IVec3::ZERO), OUTSIDE);
    let (mut into, before) = (body(&plain(4)), body(&plain(4)));
    let revision = into.paint().revision();
    into.union_paint_from(&other, None);
    assert_eq!(into.paint().revision(), revision);
    assert_eq!(into.dirty.len(), 0);
    assert!(into.paint().bricks() == before.paint().bricks());
}

/// A brick just outside the surface throughout, with one brick beside it and
/// that one solid: the voxels at the face, edge or corner the two share are
/// all that has material, at each of the 26 places. Beside a brick that is
/// on the surface throughout, and not in it, none has.
#[test]
fn a_solid_brick_beside_gives_material_where_they_touch() {
    let coord = BrickCoord::new(0, 0, 0);
    for place in (0..27).filter(|place| *place != 13) {
        let step = IVec3::new(place % 3, place / 3 % 3, place / 9) - IVec3::ONE;
        let beside = |value: f32| {
            let mut volume = Volume::new(1.0);
            volume.bricks.insert(coord, Brick::Uniform(1.0));
            volume.bricks.insert(BrickCoord(step), Brick::Uniform(value));
            volume.material_in(coord)
        };
        assert!(beside(0.0).is_none(), "{step}");
        let found = beside(-1.0).expect("they touch");
        let touches = |voxel: IVec3| {
            let last = BRICK_DIM as i32 - 1;
            (0..3).all(|axis| match step[axis] {
                0 => true,
                1 => voxel[axis] == last,
                _ => voxel[axis] == 0,
            })
        };
        let expected: Vec<usize> =
            (0..BRICK_VOXELS).filter(|index| touches(local_of(*index))).collect();
        assert_eq!(
            expected.len(),
            [1, 32, 1024][step.to_array().iter().filter(|s| **s == 0).count()]
        );
        assert!(voxels(&found).eq(expected), "{step}");
    }
}

/// A brick that was in the band throughout before the stroke has nothing new
/// in it, though the stroke has given it detail.
#[test]
fn a_brick_that_was_in_the_band_throughout_has_nothing_new() {
    let coord = BrickCoord::new(1, 0, 0);
    let mut volume = Volume::new(1.0);
    volume.bricks.insert(coord, Brick::Uniform(1.0));
    volume.begin_stroke();
    volume.edit_voxels(IVec3::new(34, 2, 2), IVec3::new(36, 4, 4), |_, _, held| held - 0.5);
    assert!(volume.changed_by_stroke(coord));
    assert!(matches!(volume.brick(coord), Some(Brick::Dense(_))));
    assert!(volume.new_in_band(coord, coord.origin(), coord.max_voxel()).is_none());
}

/// A stroke on one side of a painted body asks nothing of the other: a brick
/// it has not changed is passed over before a bit of it is read.
#[test]
fn a_brick_the_stroke_left_alone_has_nothing_new() {
    let mut volume = body(&Made { strays: 0, ..plain(6) });
    let coord = BrickCoord::new(0, 0, 0);
    assert!(!volume.changed_by_stroke(coord), "no stroke is open");
    volume.begin_stroke();
    assert!(!volume.changed_by_stroke(coord));
    volume.edit_voxels(IVec3::splat(-20), IVec3::splat(-1), |_, _, held| held - 2.0);
    assert!(!volume.changed_by_stroke(coord));
    assert!(volume.new_in_band(coord, LOW, HIGH).is_none());
    let beside = BrickCoord::new(-1, -1, -1);
    assert!(volume.changed_by_stroke(beside));
    assert!(volume.new_in_band(beside, LOW, HIGH).is_some());
}
