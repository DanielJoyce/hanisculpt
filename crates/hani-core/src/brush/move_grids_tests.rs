// SPDX-License-Identifier: AGPL-3.0-only

//! A Move writes three grids, and plans each: it opens no brick it can say
//! it does not change, and writes the rest across the cores. Held here to the
//! same Move with every brick of its box visited, a voxel at a time on one
//! core: the field, the mask as it is stored, the paint of every layer, and
//! what undo and redo make of them, all to the bit (issue 667). What it marks is
//! held to what is drawn differently.
//!
//! The drag goes out and comes back. That is where a skip is easily wrong: a
//! brick the lock knows as one value, that a longer drag has since written,
//! is the very one that has to be written again.

use glam::{IVec3, Vec3};
use proptest::prelude::*;

use super::skip::Skipping;
use super::*;
use crate::brick::{BRICK_DIM, BrickCoord};
use crate::mask::PROTECTED;
use crate::paint::layers::Blend;
use crate::testing::tally::{Grid, Tally, counted};
use crate::testing::{Marks, same_grids};
use crate::volume::plan::Visit;
use crate::volume::without_settled;

const CENTRE: Vec3 = Vec3::splat(48.0);
const RADIUS: f32 = 30.0;

/// What is masked before the Move.
#[derive(Clone, Copy, Debug)]
enum Masking {
    None,
    /// A soft ball of protection, about a place on the surface.
    Soft(Vec3, f32),
    /// Whole bricks of one value each: free, half free and protected, so
    /// that a brick of one value pulls from beside it what it does not hold.
    Tiles,
    /// Everything protected but a ball by the surface, with a soft edge.
    AllBut(Vec3, f32),
}

/// Which of a few bricks this voxel is in, where no two that touch are alike.
fn tile(voxel: IVec3) -> usize {
    let brick = BrickCoord::containing(voxel).0;
    (brick.x + 2 * brick.y + 3 * brick.z).rem_euclid(4) as usize
}

/// A ball in three layers of paint under `masking`: the lowest layer coats
/// all of it in stripes, the next every other brick, with bare ones between,
/// and the top one a corner and nothing else.
fn body(masking: Masking, inverted: bool) -> Volume {
    let mut volume = Volume::new(1.0);
    volume.seed_sphere(CENTRE, RADIUS);
    let (lo, hi) = (IVec3::splat(8), IVec3::splat(88));
    volume.edit_paint(lo, hi, |voxel, _, _, _| {
        [(voxel.x * 9) as u8, (voxel.y * 5) as u8, 90, (voxel.z * 4) as u8]
    });
    volume.add_layer("bricks", Blend::default()).expect("room for a layer");
    volume.edit_paint(lo, hi, |voxel, _, held, _| {
        if tile(voxel).is_multiple_of(2) { [200, 40, 30, 255] } else { held }
    });
    volume.add_layer("a corner", Blend::default()).expect("room for a layer");
    volume.edit_paint(IVec3::splat(64), hi, |_, _, _, _| [10, 220, 30, 128]);
    if inverted {
        volume.flip_mask_polarity();
    }
    let soft = |distance: f32, radius: f32| {
        ((1.0 - distance / radius).clamp(0.0, 1.0) * 1.6 * 255.0).min(255.0).round() as u8
    };
    volume.edit_mask(lo - BRICK_DIM as i32, hi + BRICK_DIM as i32, |voxel, position, _| {
        match masking {
            Masking::None => 0,
            Masking::Soft(at, radius) => soft(position.distance(at), radius),
            Masking::AllBut(at, radius) => PROTECTED - soft(position.distance(at), radius),
            Masking::Tiles => [0, 160, PROTECTED, 90][tile(voxel)],
        }
    });
    // As a stroke leaves them: a brick of one value is one.
    volume.mask_mut_unrecorded().collapse();
    volume.edit_each_layer(|volume, _| volume.paint_mut().collapse());
    volume.take_dirty(&mut Vec::new());
    volume
}

/// `volume` after a Move by `drag` that rounds to no whole voxel, so that the
/// next one starts from paint that has drifted (`paint/drift.rs`).
fn drifted(mut volume: Volume, (brush, at): (&Brush, Vec3), drag: Vec3) -> Volume {
    volume.begin_stroke();
    let mut stroke = MoveStroke::new();
    let mut scratch = BrushScratch::new();
    stroke.begin(scratch.settle(&mut volume), brush, at, Symmetry::OFF, Vec3::ZERO);
    stroke.drag_to(scratch.settle(&mut volume), at + drag, 1.0);
    stroke.end(BrushScratch::new().settle(&mut volume));
    volume.end_stroke();
    volume.take_dirty(&mut Vec::new());
    volume
}

/// One gesture through `drags`, and what undo and redo leave after it.
fn moved(
    start: &Volume,
    (brush, at): (&Brush, Vec3),
    (symmetry, centre): (Symmetry, Vec3),
    drags: &[Vec3],
    skipping: Skipping,
) -> ([Volume; 3], Tally) {
    let mut volume = start.duplicated(IVec3::ZERO);
    let (edit, tally) = counted(|| {
        volume.begin_stroke();
        let mut stroke = MoveStroke::new();
        stroke.begin(BrushScratch::new().settle(&mut volume), brush, at, symmetry, centre);
        for drag in drags {
            let to = at + *drag;
            stroke.drag_to_where(BrushScratch::new().settle(&mut volume), to, 1.0, skipping);
        }
        stroke.end(BrushScratch::new().settle(&mut volume));
        volume.end_stroke()
    });
    let copy = |volume: &Volume| volume.duplicated(IVec3::ZERO);
    let after = copy(&volume);
    let Some(edit) = edit else {
        return ([copy(&after), copy(&after), after], tally);
    };
    let redo = volume.apply_edit(edit);
    let undone = copy(&volume);
    volume.apply_edit(redo);
    ([after, undone, volume], tally)
}

/// The two ways agree on `drags`; what each visited.
fn both_ways(
    start: &Volume,
    grip: (&Brush, Vec3),
    symmetry: (Symmetry, Vec3),
    drags: &[Vec3],
) -> Result<[Tally; 2], String> {
    let (planned, some) = moved(start, grip, symmetry, drags, Skipping::On);
    let (whole, all) = without_settled(|| moved(start, grip, symmetry, drags, Skipping::Off));
    for (what, (one, other)) in ["moved", "undone", "redone"].iter().zip(planned.iter().zip(&whole))
    {
        same_grids(one, other).map_err(|why| format!("{what}: {why}"))?;
    }
    Ok([some, all])
}

fn on_the_ball((theta, phi): (f32, f32)) -> Vec3 {
    CENTRE + RADIUS * Vec3::new(phi.cos() * theta.cos(), phi.sin(), phi.cos() * theta.sin())
}

fn symmetry() -> impl Strategy<Value = (Symmetry, Vec3)> {
    let mirrored = Symmetry::OFF.with_axis(MirrorAxis::X, true);
    prop_oneof![
        Just((Symmetry::OFF, Vec3::ZERO)),
        Just((mirrored, CENTRE)),
        Just((mirrored.with_radial(3, MirrorAxis::Y), CENTRE + Vec3::new(1.5, -2.0, 0.5))),
    ]
}

/// Somewhere on the ball.
fn place() -> impl Strategy<Value = Vec3> {
    (0.0_f32..std::f32::consts::TAU, -1.5_f32..1.5).prop_map(on_the_ball)
}

/// Somewhere by the ball's surface and a border between bricks, where what a
/// brick pulls from the one beside it is decided.
fn grip() -> impl Strategy<Value = Vec3> {
    (place(), 0..3_usize, -5.0_f32..5.0).prop_map(|(mut at, axis, off)| {
        let side = BRICK_DIM as f32;
        at[axis] = (at[axis] / side).round() * side + off;
        at
    })
}

fn masking() -> impl Strategy<Value = Masking> {
    prop_oneof![
        1 => Just(Masking::None),
        1 => (place(), 8.0_f32..30.0).prop_map(|(at, radius)| Masking::Soft(at, radius)),
        3 => Just(Masking::Tiles),
        1 => (place(), 8.0_f32..30.0).prop_map(|(at, radius)| Masking::AllBut(at, radius)),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]

    /// For any mask, either way up, any grip, any symmetry, and a drag that
    /// goes out and comes some or all of the way back.
    #[test]
    fn a_planned_move_is_the_move_of_every_voxel(
        masking in masking(),
        inverted in any::<bool>(),
        at in grip(),
        symmetry in symmetry(),
        radius in 8.0_f32..30.0,
        out in prop::array::uniform3(-20.0_f32..20.0),
        back in prop_oneof![Just(0.0_f32), 0.0_f32..0.6],
        earlier in prop::array::uniform3(-3.0_f32..3.0),
    ) {
        let brush = Brush { kind: BrushKind::Move, radius, strength: 0.9, ..Brush::default() };
        let start = drifted(body(masking, inverted), (&brush, at), Vec3::from_array(earlier));
        let out = Vec3::from_array(out);
        let drags = [out * 0.5, out, out * back];
        let agreed = both_ways(&start, (&brush, at), symmetry, &drags);
        prop_assert!(agreed.is_ok(), "{}", agreed.unwrap_err());
    }

    /// After each event of such a drag, every brick drawn differently is
    /// marked, whichever of the three grids it is drawn differently for, what
    /// the last event moved and this one puts back with it; and none is that
    /// reads nothing either changed.
    #[test]
    fn each_drag_of_a_move_marks_what_is_drawn_differently(
        masking in masking(),
        at in grip(),
        symmetry in symmetry(),
        radius in 8.0_f32..30.0,
        out in prop::array::uniform3(-20.0_f32..20.0),
        back in prop_oneof![Just(0.0_f32), 0.0_f32..0.6],
    ) {
        let mut volume = body(masking, false);
        let brush = Brush { kind: BrushKind::Move, radius, strength: 0.9, ..Brush::default() };
        let out = Vec3::from_array(out);
        let mut marks = Marks::of(&mut volume);
        volume.begin_stroke();
        let mut stroke = MoveStroke::new();
        let mut scratch = BrushScratch::new();
        stroke.begin(scratch.settle(&mut volume), &brush, at, symmetry.0, symmetry.1);
        for drag in [out, out * back] {
            stroke.drag_to(scratch.settle(&mut volume), at + drag, 1.0);
            marks.hold_step(&mut volume, "a drag of a Move");
        }
    }
}

/// A Move over a body of which all but a ball is protected opens few bricks
/// of any of the three grids, and leaves what opening them all leaves. The
/// masked Move of the ticket.
#[test]
fn a_masked_move_opens_only_what_it_can_change() {
    let at = CENTRE + Vec3::X * RADIUS;
    let start = body(Masking::AllBut(at, 12.0), false);
    let brush = Brush { kind: BrushKind::Move, radius: 40.0, strength: 0.9, ..Brush::default() };
    let drags = [Vec3::Y * 8.0, Vec3::Y * 2.0];
    let [some, all] =
        both_ways(&start, (&brush, at), (Symmetry::OFF, Vec3::ZERO), &drags).expect("the same");
    for grid in [Grid::Field, Grid::Mask, Grid::Paint] {
        let (some, all) = (some.visited_in(grid), all.visited_in(grid));
        assert!(some > 0, "{grid:?}: nothing was visited");
        assert!(some * 2 < all, "{grid:?}: visited {some} voxels of {all}");
    }
}

/// A drag of more than a brick, out and back to short and to nothing, with
/// the surface five voxels under a border between bricks. It fills bricks
/// that do not touch the one the surface was in; only the whole of the
/// drag's reach finds those, and only what they hold by then says that they
/// are to be written again when the drag is short. In the shorter drags of
/// the tests above, a brick that is changed touches one that is mixed.
///
/// With no mask, which would halve the cap: the mask is asked about by the
/// same verdict.
#[test]
fn a_move_dragged_further_than_a_brick_comes_all_the_way_back() {
    let middle = Vec3::new(99.0, 112.0, 112.0);
    let mut start = Volume::new(1.0);
    start.seed_sphere(middle, 24.0);
    let (lo, hi) = (IVec3::new(60, 80, 80), IVec3::new(127, 143, 143));
    start.edit_paint(lo, hi, |_, _, _, _| [200, 40, 30, 255]);
    let at = middle + Vec3::X * 24.0;
    // One step, of no more than half the radius. The surface is carried from
    // 123 to 166, by the falloff there; half of that reach, from 160, stops
    // short of 128.
    let brush = Brush { kind: BrushKind::Move, radius: 120.0, strength: 1.0, ..Brush::default() };
    let off = (Symmetry::OFF, Vec3::ZERO);
    let drags = [Vec3::X * 59.0, Vec3::X * 3.0, Vec3::ZERO];

    let ([out, ..], _) = moved(&start, (&brush, at), off, &drags[..1], Skipping::On);
    let past = IVec3::new(162, 112, 112);
    assert!(start.sample_voxel(past) > 0.0, "the ball is there already");
    assert!(out.sample_voxel(past) < 0.0, "the surface did not come so far");
    // The paint is kept by the surface alone.
    let coated =
        |volume: &Volume| (160..170).any(|x| volume.paint().at(IVec3::new(x, 112, 112)) != [0; 4]);
    assert!(!coated(&start) && coated(&out), "nor the paint");

    both_ways(&start, (&brush, at), off, &drags).expect("the same");
}

/// A brick of a mask or a layer that holds one value, with nothing else in
/// reach of the drag, is not opened: a Move far from the mask and the paint
/// visits neither.
#[test]
fn a_move_far_from_the_mask_and_the_paint_visits_neither() {
    let mut start = Volume::new(1.0);
    start.seed_sphere(CENTRE, RADIUS);
    // All in the bricks below x = 32; the Move is past x = 64.
    let (lo, hi) = (IVec3::splat(8), IVec3::new(28, 88, 88));
    start.edit_paint(lo, hi, |_, _, _, _| [200, 40, 30, 255]);
    start.edit_mask(lo, hi, |voxel, _, _| (voxel.y * 2) as u8);
    let at = CENTRE + Vec3::X * RADIUS;
    let brush = Brush { kind: BrushKind::Move, radius: 12.0, strength: 0.9, ..Brush::default() };
    let drags = [Vec3::Y * 8.0, Vec3::Y * 2.0];
    let [some, all] =
        both_ways(&start, (&brush, at), (Symmetry::OFF, Vec3::ZERO), &drags).expect("the same");
    for grid in [Grid::Mask, Grid::Paint] {
        assert!(all.visited_in(grid) > 0, "{grid:?}: the oracle visited nothing");
        assert_eq!(some.visited_in(grid), 0, "{grid:?}: visited for nothing");
    }
}

/// Paint that has drifted by more than a voxel is taken from further than the
/// warp reads, over a border between bricks: the bare brick by it is opened as
/// far in as that. And the bare block by it is written, where the warp alone
/// reads no further than the block's own side of the border.
#[test]
fn a_brick_beside_paint_that_has_drifted_is_opened() {
    let mut start = Volume::new(1.0);
    start.seed_sphere(CENTRE, RADIUS);
    let (lo, hi) = (IVec3::new(64, 8, 8), IVec3::splat(88));
    start.edit_paint(lo, hi, |_, _, _, _| [200, 40, 30, 255]);
    let mut visits: Vec<Visit<()>> = (start.brick_coords())
        .map(|coord| Visit { coord, lo: coord.origin(), hi: coord.max_voxel(), state: () })
        .collect();
    start.edit_drift(&mut visits, |_| Some(Vec3::X * -1.5));

    // Wide enough that the brick lies whole inside its box: one that does not
    // is opened from end to end.
    let at = CENTRE + Vec3::new(16.0, 25.4, 0.0);
    let brush = Brush { kind: BrushKind::Move, radius: 40.0, strength: 0.9, ..Brush::default() };
    let off = (Symmetry::OFF, Vec3::ZERO);
    for (drag, reached) in [(Vec3::Z * 3.0, 62), (Vec3::new(0.5, 0.0, 3.0), 63)] {
        let ([moved, ..], _) = moved(&start, (&brush, at), off, &[drag], Skipping::On);
        let near = |x: i32| (60..86).any(|y| moved.paint().at(IVec3::new(x, y, 48)) != [0; 4]);
        assert!(near(reached), "the paint did not come over the border by {drag}");
        both_ways(&start, (&brush, at), off, &[drag]).expect("the same");
    }
}

/// A block that a Move fills from the other side of the mask's edge is written,
/// however the mask is stored: turned over, what is protected is held as free
/// is, the other way up.
#[test]
fn a_block_filled_from_past_the_masks_edge_is_written() {
    for inverted in [false, true] {
        let mut start = Volume::new(1.0);
        start.seed_sphere(CENTRE, RADIUS);
        if inverted {
            start.flip_mask_polarity();
        }
        let held = |x: i32| if x < 64 { PROTECTED } else { 0 };
        start.edit_mask(IVec3::splat(0), IVec3::splat(127), |voxel, _, _| held(voxel.x));
        let brush = Brush { kind: BrushKind::Move, radius: 40.0, ..Brush::default() };
        let brush = Brush { strength: 1.0, ..brush };
        let at = Vec3::new(68.0, 70.0, 48.0);
        let off = (Symmetry::OFF, Vec3::ZERO);
        let ([moved, ..], _) = moved(&start, (&brush, at), off, &[Vec3::X * 20.0], Skipping::On);
        let block = |x: i32| moved.mask().at(IVec3::new(x, 70, 48));
        // What is protected stays, and what is free beside it is drawn out of
        // its edge, which comes to lie over these.
        assert!(block(64) > block(67) && block(67) > 0, "nothing was drawn out of the edge");
        both_ways(&start, (&brush, at), off, &[Vec3::X * 20.0]).expect("the same");
    }
}

/// Of the bricks the surface passes through, a Move works out the voxels by
/// the surface and not the rest: most of a brick is one end of the band, comes
/// from the same, and stays it.
#[test]
fn a_move_passes_over_the_blocks_it_cannot_change() {
    let mut start = Volume::new(1.0);
    start.seed_sphere(IVec3::splat(96).as_vec3(), 60.0);
    let brush = Brush { kind: BrushKind::Move, radius: 30.0, strength: 1.0, ..Brush::default() };
    let at = Vec3::new(96.0, 156.0, 96.0);
    let off = (Symmetry::OFF, Vec3::ZERO);
    let [some, all] =
        both_ways(&start, (&brush, at), off, &[Vec3::Y * 4.0, Vec3::Y * 7.0]).expect("the same");
    let (some, all) = (some.visited_in(Grid::Field), all.visited_in(Grid::Field));
    // The band is six voxels thick, and the blocks and the drag widen it.
    let by_the_surface = 2 * 61 * 61 * 24;
    assert!(some > 0 && some < by_the_surface, "{some} voxels of {all}");
}
