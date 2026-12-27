// SPDX-License-Identifier: AGPL-3.0-only

//! A copy of a body shares its dense bricks, those of the field, of the mask
//! and of each layer of the paint, and nothing but the time and the memory it
//! takes says so (issues 649 and 661).
//!
//! That no writer can reach another's voxels is mostly the compiler's to
//! keep: [`crate::brick::Voxels`] can be read and not written, and the one
//! way to write them is [`crate::brick::Voxels::writable`]. What is here is
//! what that rests on, driven through the doors a stroke goes through.

use glam::{IVec3, Vec3};
use proptest::prelude::*;

use crate::StrokeEdit;
use crate::brick::{BRICK_DIM, BRICK_VOXELS, Brick, BrickCoord};
use crate::mask::MaskBrick;
use crate::paint::field::{PaintBrick, tone};
use crate::paint::layers::Blend;
use crate::testing::tally::counted;
use crate::testing::{assert_same_bits, same_grids};
use crate::volume::{BrickPreview, BrickVerdict, Held, Volume, VoxelEdit};

/// The box round the whole ball.
const ALL: (IVec3, IVec3) = (IVec3::splat(-20), IVec3::splat(20));

/// A voxel of the ball's surface, in the brick of the positive corner.
const ON_IT: IVec3 = IVec3::splat(BRICK_DIM as i32 / 4);

/// A ball of 14 voxels round the corner where eight bricks meet, masked and
/// with two layers of paint, no two neighbours alike: eight dense bricks of
/// each, so that an edit across the middle has more than one to share out
/// among the workers. The same to the bit each time it is made, and sharing
/// nothing with the last.
pub(super) fn ball() -> Volume {
    let mut volume = Volume::new(1.0);
    volume.seed_sphere(Vec3::ZERO, 14.0);
    let speckle = |voxel: IVec3| (voxel.element_sum() & 0x3f) as u8;
    volume.edit_mask(ALL.0, ALL.1, |voxel, _, _| speckle(voxel));
    volume.edit_paint(ALL.0, ALL.1, |voxel, _, _, _| tone(speckle(voxel)));
    volume.add_layer("over", Blend::Normal).expect("room for a layer");
    volume.edit_paint(ALL.0, ALL.1, |voxel, _, _, _| tone(speckle(voxel) + 9));
    volume
}

/// Which grid of a body a brick is in: the field, the mask, then the layers.
type Which = usize;
const FIELD: Which = 0;
const GRIDS: usize = 4;

/// Bytes of the voxels of the eight dense bricks of [`ball`] in the grids a
/// stroke writes: the field, the mask and the layer that takes the paint.
const EVERY_BRICK: usize = 8 * BRICK_VOXELS * (4 + 1 + 4);
/// The field's part of them.
const OF_THE_FIELD: usize = 8 * BRICK_VOXELS * 4;

/// Where each dense brick's voxels are, by grid and brick.
fn places(volume: &Volume) -> Vec<(Which, BrickCoord, usize)> {
    let field = volume.brick_coords().filter_map(|coord| match volume.brick(coord) {
        Some(Brick::Dense(values)) => Some((FIELD, coord, values.as_ptr().addr())),
        _ => None,
    });
    let mask = volume.mask().brick_coords().filter_map(|coord| match volume.mask().brick(coord) {
        Some(MaskBrick::Dense(bytes)) => Some((1, coord, bytes.as_ptr().addr())),
        _ => None,
    });
    let mut places: Vec<_> = field.chain(mask).collect();
    for (layer, paint) in volume.layer_fields().into_iter().enumerate() {
        places.extend(paint.bricks().iter().filter_map(|(coord, brick)| match brick {
            PaintBrick::Dense(colours) => Some((2 + layer, *coord, colours.as_ptr().addr())),
            PaintBrick::Uniform(_) => None,
        }));
    }
    places.sort();
    places
}

/// The box `lo` to `hi`, in voxels, moved by `by`.
fn push(volume: &mut Volume, lo: IVec3, hi: IVec3, by: f32) {
    volume.edit_box(lo.as_vec3(), hi.as_vec3(), |_, value| value + by);
}

/// Every other voxel of the box written in the mask and in the layer that
/// takes the paint, and the rest left as they are.
fn colour(volume: &mut Volume, lo: IVec3, hi: IVec3, by: u8) {
    let passed_over = |voxel: IVec3| voxel.element_sum() % 2 != 0;
    volume.edit_mask(
        lo,
        hi,
        |voxel, _, held| {
            if passed_over(voxel) { held } else { held.wrapping_add(by) }
        },
    );
    volume.edit_paint(lo, hi, |voxel, _, held, _| {
        if passed_over(voxel) { held } else { [held[0].wrapping_add(by), by, held[2], 255] }
    });
}

/// One thing done to one body.
#[derive(Debug, Clone)]
pub(super) enum Act {
    /// An edit outside a stroke.
    Push(IVec3, IVec3, f32),
    /// The mask and the paint, outside a stroke.
    Colour(IVec3, IVec3, u8),
    /// One voxel of the mask and of the paint, written straight.
    Voxel(IVec3, u8),
    /// A stroke of two edits, the first put back before the second if
    /// `again`, as a gesture that is set down again on every frame does.
    Stroke { lo: IVec3, hi: IVec3, by: f32, again: bool },
    /// A stroke over all the grids.
    ColourStroke(IVec3, IVec3, u8),
    /// The mask and the paint of the other body taken in, as a merge does,
    /// in a stroke.
    Merge,
    /// The last stroke undone, or done again.
    Undo,
    /// The layer that takes the paint from here on.
    Layer(usize),
}

/// A body and the strokes made on it.
pub(super) struct Sculpted {
    pub(super) body: Volume,
    pub(super) last: Option<StrokeEdit>,
}

impl Sculpted {
    pub(super) fn of(body: Volume) -> Self {
        Self { body, last: None }
    }

    pub(super) fn act(&mut self, act: &Act, other: &Volume) {
        let body = &mut self.body;
        match *act {
            Act::Push(lo, hi, by) => push(body, lo, hi, by),
            Act::Colour(lo, hi, by) => colour(body, lo, hi, by),
            Act::Voxel(at, by) => {
                body.mask_mut_unrecorded().write(at, by);
                body.paint_mut().write(at, tone(by));
            }
            Act::Stroke { lo, hi, by, again } => {
                body.begin_stroke();
                push(body, lo, hi, by);
                if again {
                    body.restore_before(lo, hi);
                }
                push(body, lo + IVec3::ONE, hi, -0.5 * by);
                self.last = body.end_stroke();
            }
            Act::ColourStroke(lo, hi, by) => {
                body.begin_stroke();
                colour(body, lo, hi, by);
                push(body, lo, hi, 0.25);
                colour(body, lo + IVec3::ONE, hi, by);
                self.last = body.end_stroke();
            }
            Act::Merge => {
                body.begin_stroke();
                body.union_mask_from(other.mask(), std::iter::empty(), None);
                body.union_paint_from(other, None);
                self.last = body.end_stroke();
            }
            Act::Undo => {
                self.last = self.last.take().map(|edit| self.body.apply_edit(edit));
            }
            Act::Layer(layer) => body.set_active_layer(layer),
        }
    }
}

pub(super) fn an_act() -> impl Strategy<Value = Act> {
    let corner = || (-24..20i32, -24..20i32, -24..20i32).prop_map(IVec3::from);
    let size = || (0..16i32, 0..16i32, 0..16i32).prop_map(IVec3::from);
    let by = || prop_oneof![Just(-1.5f32), Just(0.75f32), Just(8.0f32)];
    prop_oneof![
        (corner(), size(), by()).prop_map(|(lo, size, by)| Act::Push(lo, lo + size, by)),
        (corner(), size(), any::<u8>()).prop_map(|(lo, size, by)| Act::Colour(lo, lo + size, by)),
        (corner(), any::<u8>()).prop_map(|(at, by)| Act::Voxel(at, by)),
        (corner(), size(), by(), any::<bool>())
            .prop_map(|(lo, size, by, again)| { Act::Stroke { lo, hi: lo + size, by, again } }),
        (corner(), size(), any::<u8>()).prop_map(|(lo, size, by)| Act::ColourStroke(
            lo,
            lo + size,
            by
        )),
        Just(Act::Merge),
        Just(Act::Undo),
        (0..2usize).prop_map(Act::Layer),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(48))]

    /// Whatever is done to a body and to a copy of it, in whatever order,
    /// each comes to what it would have with voxels of its own, in every
    /// grid, and a third that nothing is done to stays as it was.
    #[test]
    fn a_copy_and_its_source_are_two_bodies(
        acts in prop::collection::vec((any::<bool>(), an_act()), 1..8),
    ) {
        let source = ball();
        let untouched = source.duplicated(IVec3::ZERO);
        let mut alone = [ball(), ball()].map(Sculpted::of);
        let mut shared = [source.duplicated(IVec3::ZERO), source].map(Sculpted::of);
        for (on_the_source, act) in &acts {
            for [copy, source] in [&mut alone, &mut shared] {
                let (done_to, other) =
                    if *on_the_source { (source, copy) } else { (copy, source) };
                done_to.act(act, &other.body);
            }
        }
        for (what, (shared, alone)) in ["copy", "source"].iter().zip(shared.iter().zip(&alone)) {
            assert_same_bits(&shared.body, &alone.body, what);
            prop_assert_eq!(same_grids(&shared.body, &alone.body), Ok(()), "{}", what);
        }
        let as_it_was = ball();
        assert_same_bits(&untouched, &as_it_was, "the one left alone");
        prop_assert_eq!(same_grids(&untouched, &as_it_was), Ok(()));
    }
}

/// A copy holds the very voxels of its source, wherever it is put, and takes
/// its own of a brick when that brick is written and of no other.
#[test]
fn a_copy_takes_its_own_voxels_of_the_bricks_it_writes() {
    let source = ball();
    let before = places(&source);
    assert_eq!(before.len(), 8 * GRIDS);
    let field: Vec<_> = before.iter().copied().filter(|(which, ..)| *which == FIELD).collect();
    assert_eq!(places(&source.shape_only()), field);

    let along = IVec3::new(5, 0, 0);
    let moved = source.duplicated(along);
    let there: Vec<_> = before
        .iter()
        .map(|(which, coord, at)| (*which, BrickCoord(coord.0 + along), *at))
        .collect();
    assert_eq!(places(&moved), there);

    let mut copy = source.duplicated(IVec3::ZERO);
    for layer in [0, 1] {
        copy.set_active_layer(layer);
        colour(&mut copy, ON_IT, ON_IT, 3);
    }
    push(&mut copy, ON_IT, ON_IT, -1.0);
    let written = BrickCoord::containing(ON_IT);
    for ((which, coord, was), (.., is)) in before.iter().zip(places(&copy)) {
        assert_eq!(is != *was, *coord == written, "grid {which}, {coord:?}");
    }
    assert_eq!(places(&source), before, "the source's bricks moved");
}

/// An edit that goes over bricks and leaves every voxel as it was copies
/// nothing, by any of the doors to the field, the mask and the paint, in a
/// stroke and out of one: the copy is still its source's voxels.
#[test]
fn what_an_edit_leaves_as_it_was_is_still_shared() {
    let source = ball();
    let before = places(&source);
    type Door = fn(&mut Volume, &Volume);
    let doors: [(&str, Door); 8] = [
        ("the field's edit", |copy, _| copy.edit_voxels(ALL.0, ALL.1, |_, _, held| held)),
        ("a voxel of the field", |copy, _| copy.edit_voxels(ON_IT, ON_IT, |_, _, held| held)),
        ("the field's edit from before the stroke", |copy, _| {
            from_before(copy, ALL.0, ALL.1, |_, _| 0.0);
        }),
        ("the mask's edit", |copy, _| copy.edit_mask(ALL.0, ALL.1, |_, _, held| held)),
        ("the paint's edit", |copy, _| copy.edit_paint(ALL.0, ALL.1, |_, _, held, _| held)),
        ("a voxel of the mask", |copy, _| {
            let held = copy.mask().at(ON_IT);
            copy.mask_mut_unrecorded().write(ON_IT, held);
        }),
        ("a voxel of the paint", |copy, _| {
            let held = copy.paint().at(ON_IT);
            copy.paint_mut().write(ON_IT, held);
        }),
        ("a merge's mask", |copy, source| {
            copy.union_mask_from(source.mask(), std::iter::empty(), None);
        }),
    ];
    for (door, edit) in doors {
        for stroke in [false, true] {
            let mut copy = source.duplicated(IVec3::ZERO);
            let (record, tally) = counted(|| {
                if stroke {
                    copy.begin_stroke();
                }
                edit(&mut copy, &source);
                if stroke { copy.end_stroke() } else { None }
            });
            assert_eq!(places(&copy), before, "{door}, in a stroke: {stroke}");
            assert_eq!(tally.copied_bytes, 0, "{door}, in a stroke: {stroke}");
            assert!(record.is_none(), "{door} left an undo entry");
        }
    }
}

/// An edit of the field that works from what each voxel held before the
/// stroke, moving it by what `by` answers of the voxel and of that.
struct FromBefore<F>(F);

impl<F: Fn(IVec3, f32) -> f32 + Sync> VoxelEdit for FromBefore<F> {
    const SINCE: bool = true;

    fn voxel(&self, _: IVec3, _: Vec3, value: f32, _: f32) -> f32 {
        value
    }

    fn since(
        &self,
        first: IVec3,
        values: &mut [f32],
        before: Option<Held<'_>>,
        local: IVec3,
        _voxel_size: f32,
        _free: f32,
    ) -> bool {
        let mut changed = false;
        for (step, value) in (0..).map(|x| IVec3::X * x).zip(values) {
            let was = before.map_or(*value, |before| before.at(local + step));
            let new = was + (self.0)(first + step, was);
            changed |= new != *value;
            *value = new;
        }
        changed
    }
}

fn from_before(volume: &mut Volume, lo: IVec3, hi: IVec3, by: impl Fn(IVec3, f32) -> f32 + Sync) {
    let whole = |_: &BrickPreview| BrickVerdict::Whole;
    volume.edit_voxels_since(lo, hi, false, whole, |_, _, _| {}, FromBefore(by));
}

/// Of the bricks an edit of the field goes over, the ones it changes are made
/// dense and copied, and no other: not a dense one, nor a tile, nor one that
/// is not there. On one core and across them, in a stroke and out of one.
#[test]
fn an_edit_opens_the_bricks_it_changes_and_no_other() {
    let source = ball();
    let before = places(&source);
    let stored = source.stats();
    // The one voxel changed, the last of its brick, and round it a box in
    // eight bricks; or that, and all there is with a brick of nothing about it.
    let changed = IVec3::splat(-1);
    let round = [(IVec3::splat(-2), IVec3::splat(1)), (ALL.0 - IVec3::ONE, ALL.1 + IVec3::ONE)];
    for (lo, hi) in round {
        for stroke in [false, true] {
            let mut copy = source.duplicated(IVec3::ZERO);
            if stroke {
                copy.begin_stroke();
            }
            let ((), tally) = counted(|| {
                copy.edit_voxels(
                    lo,
                    hi,
                    |voxel, _, held| {
                        if voxel == changed { held + 0.25 } else { held }
                    },
                );
            });
            // What the stroke's end packs for undo is not the edit's.
            let record = if stroke { copy.end_stroke() } else { None };
            let what = format!("{lo} to {hi}, in a stroke: {stroke}");
            let now = places(&copy);
            let moved: Vec<_> =
                before.iter().zip(&now).filter(|(was, is)| was != is).map(|(was, _)| was).collect();
            assert_eq!(now.len(), before.len(), "{what}: a brick made dense");
            assert_eq!(moved.len(), 1, "{what}");
            assert_eq!(
                (moved[0].0, moved[0].1),
                (FIELD, BrickCoord::containing(changed)),
                "{what}"
            );
            assert_eq!(copy.stats(), stored, "{what}: bricks left behind");
            assert_eq!(tally.copied_bytes, (OF_THE_FIELD / 8) as u64, "{what}");
            assert_eq!(record.map(|record| record.len()), stroke.then_some(1), "{what}");
        }
    }
}

/// An edit is told what a voxel held before the stroke in the rows of a brick
/// it goes to before the first that changes, in those after it, and in a
/// brick an edit before it in the stroke has changed: so one made twice
/// leaves what it leaves made once.
#[test]
fn an_edit_from_before_the_stroke_is_told_so_wherever_a_brick_first_changes() {
    let source = ball();
    let halfway = |voxel: IVec3, _| if voxel.z >= 5 { -0.25 } else { 0.0 };
    for (lo, hi) in [ALL, (IVec3::ZERO, IVec3::splat(12))] {
        let told_right = |voxel: IVec3, was: f32| {
            assert_eq!(was, source.sample_voxel(voxel), "of {voxel}");
            halfway(voxel, was)
        };
        let mut body = source.duplicated(IVec3::ZERO);
        body.begin_stroke();
        from_before(&mut body, lo, hi, told_right);
        let once = body.duplicated(IVec3::ZERO);
        from_before(&mut body, lo, hi, told_right);
        assert_same_bits(&body, &once, "made twice");
        let record = body.end_stroke().expect("a stroke");
        assert_ne!(places(&body), places(&source), "nothing changed");
        body.apply_edit(record);
        assert_same_bits(&body, &source, "undone");
    }
}

/// The paint a merge brings in is laid only where it differs from what is
/// there. (One layer, so that what the other body looks like is what the
/// layer holds.)
#[test]
fn a_merges_paint_that_is_there_already_copies_no_brick() {
    let mut source = ball();
    source.delete_layer(1);
    let before = places(&source);
    let mut copy = source.duplicated(IVec3::ZERO);
    copy.begin_stroke();
    copy.union_paint_from(&source, None);
    assert!(copy.end_stroke().is_none());
    assert_eq!(places(&copy), before);
}

/// A half of a split takes its own voxels of the paint only where some of it
/// is off that half.
#[test]
fn a_half_of_a_split_shares_the_paint_that_is_all_its_own() {
    let mut source = ball();
    // Bared outside the surface first, where a split keeps no paint.
    source.adopt_rgba(&source.paint().clone(), None);
    let mut half = source.shape_only();
    push(&mut half, ON_IT, ON_IT, 8.0);
    half.adopt_rgba(source.paint(), None);
    let cut = BrickCoord::containing(ON_IT);
    for (coord, theirs) in source.paint().bricks() {
        let Some(PaintBrick::Dense(mine)) = half.paint().brick(*coord) else {
            panic!("{coord:?} is no longer dense");
        };
        let PaintBrick::Dense(theirs) = theirs else { panic!("{coord:?} was not dense") };
        assert_eq!(mine.shares(theirs), *coord != cut, "{coord:?}");
    }
}

/// A stroke copies a brick once, the first time it writes it: its record has
/// the voxels as they were, and nothing else is left holding the stroke's.
/// Every stamp after that writes where the first one did.
#[test]
fn a_stroke_on_a_copy_copies_each_brick_once() {
    let source = ball();
    let mut copy = source.duplicated(IVec3::ZERO);
    let (lo, hi) = (IVec3::splat(-10), IVec3::splat(10));
    let stamp = |copy: &mut Volume| {
        colour(copy, lo, hi, 3);
        push(copy, lo, hi, -0.5);
    };
    copy.begin_stroke();
    let ((), tally) = counted(|| stamp(&mut copy));
    assert_eq!(tally.copied_bytes, EVERY_BRICK as u64);
    let first = places(&copy);
    // All but the eight of the layer no paint goes to.
    let moved = first.iter().zip(places(&source)).filter(|(is, was)| **is != *was).count();
    assert_eq!(moved, 8 * (GRIDS - 1));
    for _ in 0..3 {
        let ((), tally) = counted(|| stamp(&mut copy));
        assert_eq!(tally.copied_bytes, 0, "a later stamp copied a brick again");
        assert_eq!(places(&copy), first, "a later stamp moved a brick");
    }
}

/// On a body that shares nothing the copy is the record's and the body stays
/// where it is; and undone, the record's own voxels come back, copied by
/// nobody. That is so of bricks that do not pack, so these are speckled to
/// their corners.
#[test]
fn a_stroke_leaves_the_voxels_of_a_body_with_no_copy_where_they_are() {
    let speckled = || {
        let mut body = ball();
        let brick = BRICK_DIM as i32;
        let (lo, hi) = (IVec3::splat(-brick), IVec3::splat(brick - 1));
        let speckle = |voxel: IVec3| (voxel.element_sum() & 0x3f) as u8;
        // Every voxel near enough the surface to hold paint.
        body.edit_voxels(lo, hi, |_, _, _| 0.5);
        body.edit_mask(lo, hi, |voxel, _, _| speckle(voxel));
        body.edit_paint(lo, hi, |voxel, _, _, _| tone(speckle(voxel)));
        body
    };
    let mut body = speckled();
    let before = places(&body);
    body.begin_stroke();
    let ((), tally) = counted(|| colour(&mut body, ALL.0, ALL.1, 3));
    assert_eq!(tally.copied_bytes, (EVERY_BRICK - OF_THE_FIELD) as u64);
    assert_eq!(places(&body), before, "the stroke moved the body's voxels");
    let record = body.end_stroke().expect("a stroke");
    let (_, tally) = counted(|| body.apply_edit(record));
    assert_eq!(tally.copied_bytes, 0, "an undo of the mask and the paint copied them");
    assert_eq!(same_grids(&body, &speckled()), Ok(()));
}

/// Memory is charged to each body that holds it, in full: too much while a
/// brick is shared, and right the moment it is not.
#[test]
fn a_shared_brick_is_charged_to_both_bodies() {
    let source = ball();
    let charged = source.stats().resident_bytes;
    assert!(charged >= EVERY_BRICK);
    let mut copy = source.duplicated(IVec3::ZERO);
    let of_the_copy = copy.stats().resident_bytes;
    assert!(of_the_copy >= EVERY_BRICK);

    copy.begin_stroke();
    colour(&mut copy, ALL.0, ALL.1, 3);
    push(&mut copy, IVec3::splat(-10), IVec3::splat(10), -0.5);
    assert_eq!(copy.stats().resident_bytes, of_the_copy, "the copy's own voxels");
    assert_eq!(source.stats().resident_bytes, charged);
    assert!(copy.recorder_bytes() >= OF_THE_FIELD, "the record's voxels are the source's");
}

/// A save reads its copy on another thread and lets go of it while a stroke
/// writes the body: whichever of the two is first at a brick, the save reads
/// what was there at the press, the body comes to what the stroke makes of
/// it, and undo puts back what was there.
#[test]
fn a_copy_may_be_read_and_let_go_of_on_another_thread_while_its_source_is_written() {
    let as_it_was = ball();
    let mut worked = ball();
    colour(&mut worked, ALL.0, ALL.1, 5);
    push(&mut worked, ALL.0, ALL.1, -0.5);

    let mut body = ball();
    for round in 0..40 {
        // Two copies: one is let go of at once, and one is read first.
        let (gone, read) = (body.duplicated(IVec3::ZERO), body.duplicated(IVec3::ZERO));
        body.begin_stroke();
        let begin = std::sync::Barrier::new(3);
        std::thread::scope(|threads| {
            threads.spawn(|| {
                begin.wait();
                drop(gone);
            });
            threads.spawn(|| {
                begin.wait();
                let same = same_grids(&read, &as_it_was);
                drop(read);
                assert_eq!(same, Ok(()), "round {round}, the copy");
            });
            begin.wait();
            colour(&mut body, ALL.0, ALL.1, 5);
            push(&mut body, ALL.0, ALL.1, -0.5);
        });
        let record = body.end_stroke().expect("a stroke");
        assert_eq!(same_grids(&body, &worked), Ok(()), "round {round}, the body");
        body.apply_edit(record);
        assert_eq!(same_grids(&body, &as_it_was), Ok(()), "round {round}, undone");
    }
}
