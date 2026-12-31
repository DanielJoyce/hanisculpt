// SPDX-License-Identifier: AGPL-3.0-only

//! The counters, held to numbers worked out by hand on bodies of a brick or
//! two. A table made from a counter that is wrong is worse than no table.
//!
//! In all of these a voxel is a millimetre, a brick is 32 voxels a side and so
//! 32,768 of them, and a dense brick is 131,072 bytes of field, 32,768 of mask
//! or 131,072 of paint.

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use glam::{IVec3, Vec3};
use web_time::Instant;

use super::on::Clock;
use super::{Grid, Part, Spent, Tally, clock, counted, during, spent};
use crate::body::Document;
use crate::brick::{BRICK_VOXELS, BrickCoord, INSIDE, OUTSIDE};
use crate::clip::ClipPlane;
use crate::combine::{BoolOp, BoolState};
use crate::mask::PROTECTED;
use crate::paint::field::PaintRegion;
use crate::region::FieldRegion;
use crate::volume::plan::Visit;
use crate::volume::{BrickVerdict, Settled, Volume};

const FIELD: u64 = 131_072;
const MASK: u64 = 32_768;
const PAINT: u64 = 131_072;
const BRICK: u64 = BRICK_VOXELS as u64;

/// Ten voxels a side, in the middle of the first brick and out of the reach
/// of any other's mesh: 1,000 voxels.
const TEN: (IVec3, IVec3) = (IVec3::splat(10), IVec3::splat(19));

fn solid(volume: &mut Volume, (lo, hi): (IVec3, IVec3)) {
    volume.edit_voxels(lo, hi, |_, _, _| INSIDE);
}

/// A body whose first brick is dense, with [`TEN`] of it solid.
fn one_brick() -> Volume {
    let mut volume = Volume::new(1.0);
    solid(&mut volume, TEN);
    volume.take_dirty(&mut Vec::new());
    volume
}

fn visited_field(voxels: u64) -> Tally {
    Tally { visited: [voxels, 0, 0], ..Tally::default() }
}

#[test]
fn a_box_is_counted_whether_or_not_it_changes_a_voxel() {
    let mut volume = Volume::new(1.0);
    let ((), first) = counted(|| solid(&mut volume, TEN));
    assert_eq!(first, visited_field(1_000));
    let ((), again) = counted(|| solid(&mut volume, TEN));
    assert_eq!(again, visited_field(1_000), "the same box, already solid");
}

/// Two bricks along X, two along Y and one along Z, which is past where an
/// edit goes to every core: what a worker counts is counted.
#[test]
fn a_box_edited_across_the_cores_is_counted_once() {
    let mut volume = Volume::new(1.0);
    let whole = (IVec3::ZERO, IVec3::new(63, 63, 31));
    let ((), tally) = counted(|| solid(&mut volume, whole));
    assert_eq!(tally, visited_field(4 * BRICK));
}

/// A line left whole is ten of the thousand, and the low half of the next is
/// five.
#[test]
fn voxels_an_edit_leaves_are_not_visited() {
    let mut volume = one_brick();
    let ((), tally) = counted(|| {
        volume.edit_voxels_leaving(
            TEN.0,
            TEN.1,
            false,
            |_| BrickVerdict::Whole,
            |_, _, lines| {
                lines[10 + 10 * 32] = u32::MAX;
                lines[11 + 10 * 32] = (1 << 15) - 1;
            },
            |_, _, _, _| OUTSIDE,
        );
    });
    assert_eq!(tally, visited_field(1_000 - 10 - 5));
}

/// What a brush's ball passes over is not visited either: held to the number
/// of times the edit was asked.
#[test]
fn a_ball_is_counted_as_often_as_the_edit_is_asked() {
    let mut volume = one_brick();
    let asked = AtomicU64::new(0);
    let settled = Settled { within: Some((Vec3::splat(14.0), 4.0)), ..Settled::NONE };
    let ((), tally) = counted(|| {
        volume.edit_voxels_where(
            TEN.0,
            TEN.1,
            0,
            false,
            settled,
            |_| BrickVerdict::Whole,
            |_, _, value, _| {
                asked.fetch_add(1, Ordering::Relaxed);
                value
            },
        );
    });
    let asked = asked.into_inner();
    assert!((200..1_000).contains(&asked), "{asked} of the box's 1,000 are in the ball");
    assert_eq!(tally, visited_field(asked));
}

/// The record a stroke undoes by: the brick once however often it is edited,
/// and then packed. The brick is `OUTSIDE` with a hundred lines cut into by
/// ten voxels of `INSIDE`, the same ten, so it holds no distance and packs to
/// its heads: four bytes of heading; nine for the 330 lines before the cut;
/// eleven for its first line, which is of three stretches; three to the next
/// layer's cut; four for each of the nine layers after; and six groups more
/// to the block's end.
#[test]
fn a_stroke_copies_a_brick_once_and_packs_it_once() {
    const PACKED: u64 = 4 + 9 + 11 + 3 + 9 * 4 + 6;
    let mut volume = one_brick();
    let ((), tally) = counted(|| {
        volume.begin_stroke();
        volume.edit_voxels(TEN.0, TEN.1, |_, _, _| 1.0);
        volume.edit_voxels(TEN.0, TEN.1, |_, _, _| 2.0);
    });
    assert_eq!(tally, Tally { copied_bytes: FIELD, ..visited_field(2_000) });

    let (edit, tally) = counted(|| volume.end_stroke().expect("it changed the brick"));
    assert_eq!(tally, Tally { copied_bytes: PACKED, ..Tally::default() });

    // Unpacked on the way in, and what was there packed on the way out: ten
    // distances now, in a line that is of one stretch of them.
    let (_, tally) = counted(|| volume.apply_edit(edit));
    assert_eq!(tally, Tally { copied_bytes: FIELD + PACKED - 8 + 10 * 4, ..Tally::default() });
}

#[test]
fn a_brick_put_back_from_the_strokes_record_is_copied() {
    let mut volume = one_brick();
    volume.begin_stroke();
    volume.edit_voxels(TEN.0, TEN.1, |_, _, _| 1.0);
    let ((), tally) = counted(|| volume.restore_before(TEN.0, TEN.1));
    assert_eq!(tally, Tally { copied_bytes: FIELD, ..Tally::default() });
    let ((), tally) = counted(|| volume.restore_before(TEN.0, TEN.1));
    assert_eq!(tally, Tally::default(), "it is as it was already");
}

/// A copy of the body made in the middle of the stroke shares the brick, as an
/// autosave's does: it is put back by sharing the record's, and the one copy
/// is the next write's (issue 661).
#[test]
fn a_brick_put_back_while_a_copy_shares_it_is_copied_once() {
    let mut volume = one_brick();
    volume.begin_stroke();
    volume.edit_voxels(TEN.0, TEN.1, |_, _, _| 1.0);
    let held = volume.duplicated(IVec3::ZERO);
    let ((), tally) = counted(|| {
        volume.restore_before(TEN.0, TEN.1);
        volume.edit_voxels(TEN.0, TEN.1, |_, _, _| 2.0);
    });
    assert_eq!(tally, Tally { copied_bytes: FIELD, ..visited_field(1_000) });
    assert_eq!(held.sample_voxel(TEN.0), 1.0, "the copy's voxels were written");
    let edit = volume.end_stroke().expect("it changed the brick");
    drop(volume.apply_edit(edit));
    assert_eq!(volume.sample_voxel(TEN.0), one_brick().sample_voxel(TEN.0), "the record's were");
}

/// A field's box and a mask's are gathered with a voxel to spare on every
/// side, and a paint's without: twelve a side, and ten.
#[test]
fn a_box_gathered_to_be_read_is_copied() {
    let volume = one_brick();
    let gathered = |bytes| Tally { copied_bytes: bytes, ..Tally::default() };
    let ((), field) = counted(|| volume.snapshot(TEN.0, TEN.1, &mut FieldRegion::new()));
    assert_eq!(field, gathered(12 * 12 * 12 * 4));
    let ((), mask) = counted(|| volume.snapshot_mask(TEN.0, TEN.1, &mut FieldRegion::new()));
    assert_eq!(mask, gathered(12 * 12 * 12 * 4));
    let ((), paint) = counted(|| volume.snapshot_paint(TEN.0, TEN.1, &mut PaintRegion::default()));
    assert_eq!(paint, gathered(10 * 10 * 10 * 4));
}

#[test]
fn a_mask_and_a_paint_edit_count_their_box_in_their_own_grid() {
    let mut volume = one_brick();
    let ((), tally) = counted(|| volume.edit_mask(TEN.0, TEN.1, |_, _, _| PROTECTED));
    assert_eq!(tally, Tally { visited: [0, 1_000, 0], ..Tally::default() });
    let red = [200, 0, 0, 255];
    // Deep inside, where a voxel holds no paint: visited, and none changed.
    let ((), tally) = counted(|| volume.edit_paint(TEN.0, TEN.1, |_, _, _, _| red));
    assert_eq!(tally, Tally { visited: [0, 0, 1_000], ..Tally::default() });
}

/// The paint tools write their bricks on every core at once: two of a thousand
/// each, and nothing for a third the body has not got.
#[test]
fn paint_written_across_the_cores_counts_each_bricks_box() {
    let mut volume = one_brick();
    let next = IVec3::X * 32;
    volume.edit_voxels(TEN.0, TEN.1, |_, _, _| -1.0);
    volume.edit_voxels(TEN.0 + next, TEN.1 + next, |_, _, _| -1.0);
    let mut visits = [0, 1, 5].map(|x| {
        let (lo, hi) = (TEN.0 + next * x, TEN.1 + next * x);
        Visit { coord: BrickCoord::new(x, 0, 0), lo, hi, state: () }
    });
    let ((), tally) = counted(|| {
        volume.edit_paint_bricks(&mut visits, |(), _, _, _, _, _, _| [200, 0, 0, 255]);
    });
    assert_eq!(tally, Tally { visited: [0, 0, 2_000], ..Tally::default() });
}

/// Two bricks of field, one of mask and one of paint. They are shared, and
/// copied by the first write to either body that changes one, a brick at a time.
#[test]
fn a_body_copied_whole_copies_each_brick_when_it_is_written() {
    let mut volume = one_brick();
    // Near its surface, where a voxel can hold paint.
    volume.edit_voxels(TEN.0, TEN.1, |_, _, _| -1.0);
    let next = IVec3::X * 32;
    solid(&mut volume, (TEN.0 + next, TEN.1 + next));
    volume.insert_brick(BrickCoord::new(5, 0, 0), crate::Brick::Uniform(INSIDE));
    volume.edit_mask(TEN.0, TEN.1, |_, _, _| PROTECTED);
    volume.edit_paint(TEN.0, TEN.1, |_, _, _, _| [200, 0, 0, 255]);
    let (mut copy, tally) = counted(|| volume.duplicated(IVec3::ZERO));
    assert_eq!(tally, Tally::default());

    let ((), tally) = counted(|| copy.edit_mask(TEN.0, TEN.1, |_, _, _| 0));
    assert_eq!(tally, Tally { copied_bytes: MASK, visited: [0, 1_000, 0], ..Tally::default() });
    let ((), tally) = counted(|| copy.edit_paint(TEN.0, TEN.1, |_, _, _, _| [0, 200, 0, 255]));
    assert_eq!(tally, Tally { copied_bytes: PAINT, visited: [0, 0, 1_000], ..Tally::default() });
    let ((), tally) = counted(|| solid(&mut copy, TEN));
    assert_eq!(tally, Tally { copied_bytes: FIELD, ..visited_field(1_000) });
    // The body has that brick to itself now, and still shares the other: its
    // undo record holds the shared voxels too, and the write copies them once.
    let ((), tally) = counted(|| solid(&mut volume, TEN));
    assert_eq!(tally, visited_field(1_000));
    let ((), tally) = counted(|| {
        volume.begin_stroke();
        solid(&mut volume, (TEN.0 + next, TEN.1 + next));
    });
    assert_eq!(tally, visited_field(1_000));
    let ((), tally) = counted(|| volume.edit_voxels(TEN.0 + next, TEN.1 + next, |_, _, _| -1.0));
    assert_eq!(tally, Tally { copied_bytes: FIELD, ..visited_field(1_000) });
}

/// A plane at 14 with everything past it cut away, over a body of two bricks:
/// the first is crossed, and every voxel of it is gone over in a copy, which
/// is the body's if the cut moved one; the second is dropped, and no voxel of
/// it is.
#[test]
fn a_cut_goes_over_the_whole_of_a_brick_it_crosses_and_none_of_one_it_drops() {
    let mut volume = one_brick();
    let next = IVec3::X * 32;
    solid(&mut volume, (TEN.0 + next, TEN.1 + next));
    volume.take_dirty(&mut Vec::new());
    let plane = ClipPlane::new(Vec3::splat(14.0), Vec3::X).expect("a direction");
    let (counts, tally) = counted(|| volume.clip(plane));
    assert_eq!((counts.crossed, counts.removed), (1, 1));
    assert_eq!(tally, Tally { copied_bytes: FIELD, ..visited_field(BRICK) });

    // Both bricks and none round them: what was in them is ten voxels off
    // their faces.
    let ((), tally) = counted(|| volume.take_dirty(&mut Vec::new()));
    assert_eq!(tally, Tally { marked: 2, ..Tally::default() });
}

/// Two bodies that share one brick, and one of them has a second: the shared
/// one is gone over, and the other is taken in as it is, shared.
#[test]
fn a_merge_goes_over_a_brick_both_have_and_shares_one_only_the_other_has() {
    let mut volume = one_brick();
    let mut other = Volume::new(1.0);
    let next = IVec3::X * 32;
    solid(&mut other, (TEN.0 + 3, TEN.1 + 3));
    solid(&mut other, (TEN.0 + next, TEN.1 + next));
    volume.begin_stroke();
    let (_, tally) = counted(|| volume.union_from(&other));
    // The record for undo of the first: the second was not there.
    assert_eq!(tally, Tally { copied_bytes: FIELD, ..visited_field(BRICK) });
}

/// A change in the middle of a brick is meshed again in that brick alone, and
/// one at its corner in the eight that meet there.
#[test]
fn a_brick_is_marked_once_for_each_time_it_is_handed_over() {
    let mut volume = one_brick();
    solid(&mut volume, TEN);
    volume.edit_voxels(TEN.0, TEN.1, |_, _, _| 1.0);
    let ((), tally) = counted(|| volume.take_dirty(&mut Vec::new()));
    assert_eq!(tally, Tally { marked: 1, ..Tally::default() });
    solid(&mut volume, (IVec3::ZERO, IVec3::ZERO));
    let ((), tally) = counted(|| volume.take_dirty(&mut Vec::new()));
    assert_eq!(tally, Tally { marked: 8, ..Tally::default() });
}

/// Two bodies of one dense brick each in a folder that combines them. A box
/// of the first is edited: that body's brick is marked, and the same brick of
/// the result, which is folded again from both: the first's brick is shared
/// (issue 667), and copied for the second to be joined to it, voxel by voxel.
#[test]
fn a_boolean_groups_result_is_folded_and_marked_beside_its_body() {
    let mut doc = Document::from_volume(one_brick());
    let first = doc.active();
    let second = doc.insert_body(1, 0, "B", one_brick());
    let (folder, _) = doc.group(first, "Group").expect("room for a folder");
    doc.move_to_folder(second, Some(folder)).expect("moved");
    doc.set_bool_state(folder, BoolState { combines: true, op: BoolOp::Add, blend: 0 });
    doc.take_dirty(&mut Vec::new());

    let ((), tally) = counted(|| {
        let volume = doc.volume_mut(first).expect("the first body");
        volume.edit_voxels(TEN.0, TEN.1, |_, _, _| -1.0);
        doc.take_dirty(&mut Vec::new());
    });
    let want = Tally { copied_bytes: FIELD, marked: 2, ..visited_field(1_000 + BRICK) };
    assert_eq!(tally, want);
}

/// Tests run beside one another: one that does not count is not in the count
/// of one that does.
#[test]
fn what_another_thread_does_is_not_counted() {
    let ((), tally) = counted(|| {
        std::thread::scope(|scope| {
            scope.spawn(one_brick);
        });
    });
    assert_eq!(tally, Tally::default());
}

/// By a clock that is told the time: ten of visiting, four of them copying
/// inside it, then three of nothing's, two of meshing, one of scanning, two of
/// planning and one of marking.
#[test]
fn each_moment_is_charged_once_to_the_innermost_part() {
    let start = Instant::now();
    let at = |ms| start + Duration::from_millis(ms);
    let mut clock = Clock::started(start);
    clock.begin(Part::Visiting(Grid::Mask), at(0));
    clock.begin(Part::Copying, at(5));
    clock.end(at(9));
    clock.end(at(10));
    clock.begin(Part::Meshing, at(13));
    clock.end(at(15));
    clock.begin(Part::Scanning, at(15));
    clock.end(at(16));
    clock.begin(Part::Planning, at(16));
    clock.end(at(18));
    clock.begin(Part::Marking, at(18));
    clock.end(at(19));
    let ms = Duration::from_millis;
    let spent = clock.taken(at(20));
    let visiting = [ms(0), ms(6), ms(0)];
    let mut wanted = Spent {
        planning: ms(2),
        copying: ms(4),
        visiting,
        scanning: ms(1),
        marking: ms(1),
        meshing: ms(2),
    };
    assert_eq!(spent, wanted);
    assert_eq!(spent.all(), ms(16), "nothing's three and the last one are nobody's");
    wanted += spent;
    assert_eq!(wanted.all(), ms(32));
    assert_eq!(clock.taken(at(30)), Spent::default(), "handed over once");
}

/// Each door that writes the field, the mask or the paint charges its time to
/// that grid and to no other, and a merge to all three. A door that lost its span would
/// lose its time to the rest, or to the span round it, and still count its
/// voxels. That there was time is asked, and never how much.
#[test]
fn the_doors_charge_their_time_to_the_grid_they_write() {
    let red = [200, 0, 0, 255];
    let body = |lift: i32| {
        let mut volume = Volume::new(1.0);
        let (lo, hi) = (TEN.0 + lift, TEN.1 + lift);
        // Near its surface, where a voxel can hold paint.
        volume.edit_voxels(lo, hi, |_, _, _| -1.0);
        volume.edit_mask(lo, hi, |_, _, _| PROTECTED);
        volume.edit_paint(lo, hi, |_, _, _, _| red);
        volume
    };
    let grids_charged = |edit: &mut dyn FnMut()| {
        clock(true);
        edit();
        let visiting = spent().visiting;
        clock(false);
        visiting.map(|time| time > Duration::ZERO)
    };
    let mut volume = one_brick();
    let mask = grids_charged(&mut || volume.edit_mask(TEN.0, TEN.1, |_, _, _| PROTECTED));
    assert_eq!(mask, [false, true, false], "the mask's door");
    let paint = grids_charged(&mut || volume.edit_paint(TEN.0, TEN.1, |_, _, _, _| red));
    assert_eq!(paint, [false, false, true], "the paint's door");
    let mut visits = [Visit { coord: BrickCoord::new(0, 0, 0), lo: TEN.0, hi: TEN.1, state: () }];
    let bricks = grids_charged(&mut || {
        volume.edit_paint_bricks(&mut visits, |(), _, _, _, _, _, _| red);
    });
    assert_eq!(bricks, [false, false, true], "the paint's door for a stroke's own bricks");
    // The three share a plan, whose time is planning and no grid's.
    let field = grids_charged(&mut || volume.edit_voxels(TEN.0, TEN.1, |_, _, _| INSIDE));
    assert_eq!(field, [true, false, false], "the field's door");

    let (mut volume, other) = (body(0), body(3));
    volume.begin_stroke();
    let merge = grids_charged(&mut || {
        volume.union_from(&other);
    });
    assert_eq!(merge, [true, true, true], "a merge");
}

/// A clock that is off has no time for anything, nor for what began before it
/// was put on.
#[test]
fn a_clock_that_is_off_charges_nothing() {
    drop(during(Part::Copying));
    assert_eq!(spent(), Spent::default());
    let before = during(Part::Meshing);
    clock(true);
    drop(before);
    assert_eq!(spent(), Spent::default());
    clock(false);
}

#[test]
fn a_tally_reads_by_its_grid() {
    let tally = Tally { visited: [1, 20, 300], ..Tally::default() };
    let by_grid = [Grid::Field, Grid::Mask, Grid::Paint].map(|grid| tally.visited_in(grid));
    assert_eq!(by_grid, [1, 20, 300]);
    assert_eq!(tally.all_visited(), 321);
}
