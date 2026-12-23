// SPDX-License-Identifier: AGPL-3.0-only

//! A copy of a body shares its dense bricks, and nothing but the time and
//! the memory it takes says so (issue 649).
//!
//! That no writer can reach another's voxels is mostly the compiler's to
//! keep: [`crate::brick::Voxels`] can be read and not written, and the one
//! way to write a dense brick is [`Brick::make_dense`]. What is here is what
//! that rests on, driven through the doors a stroke goes through.

use glam::{IVec3, Vec3};
use proptest::prelude::*;

use crate::StrokeEdit;
use crate::brick::{BRICK_DIM, Brick, BrickCoord};
use crate::testing::assert_same_bits;
use crate::volume::Volume;

/// A ball of `radius` voxels round the corner where eight bricks meet: eight
/// dense bricks, so that an edit across the middle has more than one to
/// share out among the workers.
fn ball(radius: f32) -> Volume {
    let mut volume = Volume::new(1.0);
    volume.seed_sphere(Vec3::ZERO, radius);
    volume
}

/// `volume` again, with voxels of its own whatever a copy shares.
fn deep_copy(volume: &Volume) -> Volume {
    let mut copy = Volume::new(volume.voxel_size());
    for coord in volume.brick_coords() {
        let brick = match volume.brick(coord).expect("a brick it names") {
            Brick::Uniform(value) => Brick::Uniform(*value),
            Brick::Dense(values) => {
                let mut brick = Brick::dense_filled(0.0);
                brick.make_dense().copy_from_slice(&values[..]);
                brick
            }
        };
        copy.insert_brick(coord, brick);
    }
    copy
}

/// Where each dense brick's voxels are, by brick.
fn places(volume: &Volume) -> Vec<(BrickCoord, *const f32)> {
    let mut places: Vec<_> = volume
        .brick_coords()
        .filter_map(|coord| match volume.brick(coord) {
            Some(Brick::Dense(values)) => Some((coord, values.as_ptr())),
            _ => None,
        })
        .collect();
    places.sort();
    places
}

/// The box `lo` to `hi`, in voxels, moved by `by`.
fn push(volume: &mut Volume, lo: IVec3, hi: IVec3, by: f32) {
    volume.edit_box(lo.as_vec3(), hi.as_vec3(), |_, value| value + by);
}

/// One thing done to one body.
#[derive(Debug, Clone)]
enum Act {
    /// An edit outside a stroke.
    Push(IVec3, IVec3, f32),
    /// A stroke of two edits, the first put back before the second if
    /// `again`, as a gesture that is set down again on every frame does.
    Stroke { lo: IVec3, hi: IVec3, by: f32, again: bool },
    /// The last stroke undone, or done again.
    Undo,
}

/// A body and the strokes made on it.
struct Sculpted {
    body: Volume,
    last: Option<StrokeEdit>,
}

impl Sculpted {
    fn of(body: Volume) -> Self {
        Self { body, last: None }
    }

    fn act(&mut self, act: &Act) {
        match act {
            Act::Push(lo, hi, by) => push(&mut self.body, *lo, *hi, *by),
            Act::Stroke { lo, hi, by, again } => {
                self.body.begin_stroke();
                push(&mut self.body, *lo, *hi, *by);
                if *again {
                    self.body.restore_before(*lo, *hi);
                }
                push(&mut self.body, *lo + IVec3::ONE, *hi, -0.5 * by);
                self.last = self.body.end_stroke();
            }
            Act::Undo => {
                self.last = self.last.take().map(|edit| self.body.apply_edit(edit));
            }
        }
    }
}

fn an_act() -> impl Strategy<Value = Act> {
    let corner = || (-24..20i32, -24..20i32, -24..20i32).prop_map(IVec3::from);
    let size = || (0..16i32, 0..16i32, 0..16i32).prop_map(IVec3::from);
    let by = || prop_oneof![Just(-1.5f32), Just(0.75f32), Just(8.0f32)];
    prop_oneof![
        (corner(), size(), by()).prop_map(|(lo, size, by)| Act::Push(lo, lo + size, by)),
        (corner(), size(), by(), any::<bool>())
            .prop_map(|(lo, size, by, again)| { Act::Stroke { lo, hi: lo + size, by, again } }),
        Just(Act::Undo),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(24))]

    /// Whatever is done to a body and to a copy of it, in whatever order,
    /// each comes to what it would have with voxels of its own.
    #[test]
    fn a_copy_and_its_source_are_two_bodies(
        acts in prop::collection::vec((any::<bool>(), an_act()), 1..8),
    ) {
        let source = ball(14.0);
        let mut alone = [deep_copy(&source), deep_copy(&source)].map(Sculpted::of);
        let mut shared = [source.duplicated(IVec3::ZERO), source].map(Sculpted::of);
        for (on_the_source, act) in &acts {
            let which = usize::from(*on_the_source);
            alone[which].act(act);
            shared[which].act(act);
        }
        for (what, (shared, alone)) in ["copy", "source"].iter().zip(shared.iter().zip(&alone)) {
            assert_same_bits(&shared.body, &alone.body, what);
        }
    }
}

/// A copy holds the very voxels of its source, wherever it is put, and takes
/// its own of a brick when that brick is written and of no other.
#[test]
fn a_copy_takes_its_own_voxels_of_the_bricks_it_writes() {
    let source = ball(14.0);
    let before = places(&source);
    assert_eq!(before.len(), 8);
    assert_eq!(places(&source.shape_only()), before);

    let along = IVec3::new(5, 0, 0);
    let moved = source.duplicated(along);
    let there: Vec<_> =
        before.iter().map(|(coord, at)| (BrickCoord(coord.0 + along), *at)).collect();
    assert_eq!(places(&moved), there);

    let mut copy = source.duplicated(IVec3::ZERO);
    let inside_one = IVec3::splat(BRICK_DIM as i32 / 4);
    push(&mut copy, inside_one, inside_one, -1.0);
    let written = BrickCoord::containing(inside_one);
    for ((coord, was), (_, is)) in before.iter().zip(places(&copy)) {
        assert_eq!(is != *was, *coord == written, "{coord:?}");
    }
    assert_eq!(places(&source), before, "the source's bricks moved");
}

/// A stroke copies a brick once, the first time it writes it: its record has
/// the voxels as they were, and nothing else is left holding the stroke's.
/// Every stamp after that writes where the first one did.
#[test]
fn a_stroke_on_a_copy_copies_each_brick_once() {
    let source = ball(14.0);
    let mut copy = source.duplicated(IVec3::ZERO);
    let (lo, hi) = (IVec3::splat(-10), IVec3::splat(10));
    copy.begin_stroke();
    push(&mut copy, lo, hi, -0.5);
    let first = places(&copy);
    assert!(first.iter().zip(places(&source)).all(|(is, was)| *is != was));
    for _ in 0..3 {
        push(&mut copy, lo, hi, -0.5);
        assert_eq!(places(&copy), first, "a later stamp copied a brick again");
    }
}

/// Memory is charged to each body that holds it, in full: too much while a
/// brick is shared, and right the moment it is not.
#[test]
fn a_shared_brick_is_charged_to_both_bodies() {
    let source = ball(14.0);
    let voxels = 8 * size_of::<[f32; crate::BRICK_VOXELS]>();
    let mut copy = source.duplicated(IVec3::ZERO);
    assert!(source.stats().resident_bytes >= voxels);
    assert!(copy.stats().resident_bytes >= voxels);

    copy.begin_stroke();
    push(&mut copy, IVec3::splat(-10), IVec3::splat(10), -0.5);
    assert!(copy.recorder_bytes() >= voxels, "the record's voxels are the source's");
}
