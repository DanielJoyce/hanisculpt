// SPDX-License-Identifier: AGPL-3.0-only

//! The mask's door (`volume/mask_edit.rs`), and the two tools that say what
//! they cannot change through it, held to the same edit with every brick
//! visited on one core; and what it marks (issues 667, 503 and 508).

use glam::{IVec3, Vec3};
use proptest::prelude::*;

use super::{Volume, without_settled};
use crate::brick::{BRICK_DIM, BrickCoord};
use crate::mask::PROTECTED;
use crate::mask::stroke::{MaskOp, MaskStroke};
use crate::paint::catch::Sponge;
use crate::paint::stroke::{Catch, Lay, Lays, Mode, PaintStroke, Pigment};
use crate::testing::tally::{Grid, counted};
use crate::testing::{assert_marked_where_drawn_differently, float_in, meshes, same_grids};
use crate::{Brush, BrushDirection, BrushScratch, MirrorAxis, Stamp, Symmetry};

const SIDE: i32 = BRICK_DIM as i32;

/// A ball with some of it masked: a slab protected whole, bricks of one value
/// among it, and a soft ramp beside it.
fn body(inverted: bool) -> Volume {
    let mut volume = Volume::new(1.0);
    volume.seed_sphere(Vec3::ZERO, 26.0);
    if inverted {
        volume.flip_mask_polarity();
    }
    let (lo, hi) = (IVec3::splat(-2 * SIDE), IVec3::splat(2 * SIDE - 1));
    volume.edit_mask(lo, hi, |voxel, _, _| match voxel.x {
        ..0 => PROTECTED,
        x if voxel.y < 0 => (255 - x * 8).max(0) as u8,
        _ => 0,
    });
    volume.mask_mut().collapse();
    volume.take_dirty(&mut Vec::new());
    volume
}

/// `edit` done as the application does it and with every shortcut off, in a
/// stroke or out of one: the same after it, undone and redone. How many
/// bricks of the mask its record holds.
fn both_ways(
    start: &Volume,
    stroke: bool,
    edit: impl Fn(&mut Volume),
) -> Result<Option<usize>, String> {
    let run = |volume: &mut Volume| {
        if stroke {
            volume.begin_stroke();
        }
        edit(volume);
        if stroke { volume.end_stroke() } else { None }
    };
    let (mut one, mut other) = (start.duplicated(IVec3::ZERO), start.duplicated(IVec3::ZERO));
    let record = run(&mut one);
    let whole = without_settled(|| run(&mut other));
    same_grids(&one, &other)?;
    let (Some(record), Some(whole)) = (record, whole) else {
        return Ok(None);
    };
    if record.mask_len() != whole.mask_len() {
        return Err(format!("{} bricks recorded, not {}", record.mask_len(), whole.mask_len()));
    }
    let bricks = record.mask_len();
    let redo = one.apply_edit(record);
    let redo_whole = other.apply_edit(whole);
    same_grids(&one, start).map_err(|why| format!("undone, {why}"))?;
    same_grids(&other, start).map_err(|why| format!("undone, of all: {why}"))?;
    one.apply_edit(redo);
    other.apply_edit(redo_whole);
    same_grids(&one, &other).map_err(|why| format!("redone, {why}"))?;
    Ok(Some(bricks))
}

/// A box round a point of the surface of [`body`], up to three voxels each
/// way, that ends at a border between bricks, begins at it or crosses it.
fn by_a_border() -> impl Strategy<Value = (IVec3, IVec3)> {
    let each_way = || prop::array::uniform3(0_i32..4).prop_map(IVec3::from_array);
    let along = prop_oneof![Just((-3, -1)), Just((-1, -1)), Just((0, 2)), Just((-2, 1))];
    (0.0_f32..std::f32::consts::TAU, 0..3_usize, along, each_way(), each_way()).prop_map(
        |(angle, axis, along, below, above)| {
            let (one, other) = (26.0 * angle.cos(), 26.0 * angle.sin());
            let at = [
                Vec3::new(0.0, one, other),
                Vec3::new(one, 0.0, other),
                Vec3::new(one, other, 0.0),
            ][axis];
            let at = at.round().as_ivec3();
            let (mut lo, mut hi) = (at - below, at + above);
            (lo[axis], hi[axis]) = along;
            (lo, hi)
        },
    )
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]

    /// Any box, small enough for one core or big enough for all of them, by
    /// an edit that reads what is there and leaves some of it alone.
    #[test]
    fn an_edit_of_the_mask_is_the_same_across_the_cores(
        lo in prop::array::uniform3(-40_i32..10),
        span in prop::array::uniform3(0_i32..60),
        inverted in any::<bool>(),
        stroke in any::<bool>(),
        add in any::<u8>(),
    ) {
        let lo = IVec3::from_array(lo);
        let agreed = both_ways(&body(inverted), stroke, |volume| {
            volume.edit_mask(lo, lo + IVec3::from_array(span), |voxel, _, held| {
                if voxel.element_sum() % 3 == 0 { held } else { held.wrapping_add(add) }
            });
        });
        prop_assert!(agreed.is_ok(), "{}", agreed.unwrap_err());
    }

    /// Any three strokes of the mask brush, each raising, lowering or
    /// blurring to its end, mirrored or not, over protected, soft and free,
    /// stamps and strokes crossing each other.
    #[test]
    fn a_stroke_of_the_mask_is_the_stroke_of_every_voxel(
        ops in prop::array::uniform3(
            prop_oneof![Just(MaskOp::Raise), Just(MaskOp::Lower), Just(MaskOp::Blur)],
        ),
        at in prop::array::uniform3(-26.0_f32..26.0),
        step in prop::array::uniform3(-6.0_f32..6.0),
        radius in 2.0_f32..24.0,
        strength in float_in(0.05..=1.0),
        inverted in any::<bool>(),
        mirrored in any::<bool>(),
    ) {
        let brush = Brush { radius, strength, ..Brush::default() };
        let symmetry = Symmetry::OFF.with_axis(MirrorAxis::X, mirrored);
        let agreed = both_ways(&body(inverted), true, |volume| {
            let mut scratch = BrushScratch::new();
            for (op, along) in ops.into_iter().zip([0.0, 1.5, 0.5]) {
                let mut stroke = MaskStroke::new(op);
                for at_step in [0.0, 1.0, 2.0, 0.5] {
                    let centre = Vec3::from_array(at) + Vec3::from_array(step) * (along + at_step);
                    let stamp = Stamp::new(centre, Vec3::X, BrushDirection::Add);
                    stroke.stamp(&brush, volume, &stamp, symmetry, Vec3::ZERO, &mut scratch);
                }
            }
        });
        prop_assert!(agreed.is_ok(), "{}", agreed.unwrap_err());
    }

    /// Whatever box of the mask or of the paint is written at the surface, by
    /// a border, every brick drawn differently after it is marked. The mask
    /// shows as the overlay, which a mesh carries.
    #[test]
    fn an_edit_of_the_mask_or_the_paint_marks_what_is_drawn_differently(
        (lo, hi) in by_a_border(),
        value in any::<u8>(),
        paint in any::<bool>(),
    ) {
        let mut volume = body(false);
        let before = meshes(&volume);
        if paint {
            volume.edit_paint(lo, hi, |_, _, _, _| [value, 40, 200, 255]);
        } else {
            volume.edit_mask(lo, hi, |_, _, _| value);
        }
        let mut marked = Vec::new();
        volume.take_dirty(&mut marked);
        let what = if paint { "a box of paint" } else { "a box of mask" };
        assert_marked_where_drawn_differently(&before, &meshes(&volume), &marked, what);
    }
}

/// A brick the edit leaves as it was stays as it was: of one value or not
/// there at all, out of the record and unmarked; and what changed marks
/// itself and its neighbours, not the box round all of it.
#[test]
fn a_brick_the_edit_leaves_alone_is_left_alone() {
    let start = body(false);
    let (lo, hi) = (IVec3::splat(-2 * SIDE), IVec3::splat(2 * SIDE - 1));
    let ends = [lo + 4, hi - 4];
    let edit = |voxel: IVec3, _: Vec3, held: u8| if ends.contains(&voxel) { !held } else { held };
    let record =
        both_ways(&start, true, |volume| volume.edit_mask(lo, hi, edit)).expect("the same");
    assert_eq!(record, Some(2), "bricks recorded");

    let mut volume = start.duplicated(IVec3::ZERO);
    volume.take_dirty(&mut Vec::new());
    volume.edit_mask(lo, hi, edit);
    for coord in start.mask().brick_coords() {
        if !ends.map(BrickCoord::containing).contains(&coord) {
            let (was, is) = (start.mask().slab(coord).fill(), volume.mask().slab(coord).fill());
            assert_eq!(was, is, "{coord:?} was opened");
        }
    }
    let mut marked = Vec::new();
    volume.take_dirty(&mut marked);
    assert!(!marked.is_empty(), "nothing was marked");
    for coord in marked {
        let beside = ends
            .iter()
            .any(|&end| (coord.0 - BrickCoord::containing(end).0).abs().max_element() <= 1);
        assert!(beside, "{coord:?} marked, and neither changed nor beside one that did");
    }
}

/// A brush over what is already masked solid visits none of it, and one over
/// a corner of its box that its ball misses does not either.
#[test]
fn a_mask_brush_opens_no_brick_it_has_nothing_to_give() {
    let brush = Brush { radius: 20.0, strength: 1.0, ..Brush::default() };
    let visited = |mut volume: Volume, op, at: Vec3| {
        let ((), tally) = counted(|| {
            let mut stroke = MaskStroke::new(op);
            let stamp = Stamp::new(at, Vec3::X, BrushDirection::Add);
            let mut scratch = BrushScratch::new();
            stroke.stamp(&brush, &mut volume, &stamp, Symmetry::OFF, Vec3::ZERO, &mut scratch);
        });
        tally.visited_in(Grid::Mask)
    };
    let solid = Vec3::new(-30.0, 0.0, 0.0);
    assert_eq!(visited(body(false), MaskOp::Raise, solid), 0, "raised what was raised");
    assert_eq!(visited(body(false), MaskOp::Blur, solid), 0, "blurred what is one value all round");
    assert!(visited(body(false), MaskOp::Lower, solid) > 0, "lowered nothing");
    // Where nothing is masked. The bricks past x = 0 and y = 0 both start 15
    // voxels off on two axes, which is 21.2 off.
    let mut bare = Volume::new(1.0);
    bare.seed_sphere(Vec3::ZERO, 26.0);
    let opened = visited(bare, MaskOp::Raise, Vec3::new(-15.0, -15.0, -16.0));
    let box_of_it = 41_u64.pow(3);
    assert!(opened > 0 && opened < box_of_it, "opened {opened} of {box_of_it}");
}

/// From how many voxels a stamp of the mask or of the paint is worth sending
/// to the cores: the real brushes, since what a voxel costs is the brush's,
/// one stamp after another and with the pool left to go to sleep between
/// them, as it is between two events. Run it with `ACROSS_FROM` of the two
/// grids (`volume/side_write.rs`) set to 1 and to `i64::MAX`.
#[test]
#[ignore = "a measurement, not a claim: run by hand, in release"]
fn what_a_stamp_across_the_cores_costs() {
    let middle = |pause: u64, stamp: &mut dyn FnMut(usize)| {
        let mut took: Vec<f64> = (0..61)
            .map(|round| {
                std::thread::sleep(std::time::Duration::from_millis(pause));
                let started = web_time::Instant::now();
                stamp(round);
                started.elapsed().as_secs_f64() * 1e6
            })
            .collect();
        took.sort_by(f64::total_cmp);
        took[took.len() / 2]
    };
    let stamp = Stamp::new(Vec3::new(0.0, 0.0, 120.0), Vec3::Z, BrushDirection::Add);
    let ball = || {
        let mut volume = Volume::new(1.0);
        volume.seed_sphere(Vec3::ZERO, 120.0);
        volume.begin_stroke();
        volume
    };
    for radius in [2.0_f32, 4.0, 6.0, 8.0, 12.0, 16.0, 20.0, 24.0, 32.0] {
        let brush = Brush { radius, ..Brush::default() };
        let mut line = format!("{radius:>4} voxels of radius:");
        for pause in [0, 3] {
            for op in [MaskOp::Raise, MaskOp::Blur] {
                let mut volume = ball();
                let mut scratch = BrushScratch::new();
                // Raised and lowered by turns, so that every stamp has
                // something to change.
                let took = middle(pause, &mut |round| {
                    let op = if op == MaskOp::Raise && round % 2 == 1 { MaskOp::Lower } else { op };
                    let mut stroke = MaskStroke::new(op);
                    let off = Symmetry::OFF;
                    stroke.stamp(&brush, &mut volume, &stamp, off, Vec3::ZERO, &mut scratch);
                });
                line += &format!(" {op:?} {took:7.1}");
            }
            for (name, catch) in
                [("paint", Catch::All), ("sponge", Catch::Specks(Sponge::default()))]
            {
                let mut volume = ball();
                let mut stroke = PaintStroke::new();
                let took = middle(pause, &mut |round| {
                    let lays = Lays::Colour([round as u8 * 4, 30, 20]);
                    let pigment = Pigment { lays, opacity: 0.8, mode: Mode::Paint };
                    let lay = Lay { catch, seed: 1, ..Lay::loaded(pigment) };
                    stroke.begin();
                    stroke.stamp(&mut volume, &brush, &stamp, &lay);
                });
                line += &format!(" {name} {took:7.1}");
            }
            line += if pause == 0 { " | asleep:" } else { " us" };
        }
        eprintln!("{line}");
    }
}
