// SPDX-License-Identifier: AGPL-3.0-only

//! The history packing its masks and paints behind the window, with gestures,
//! undos, redos and new working sizes in between.

use std::time::Duration;

use glam::{IVec3, Vec3};
use proptest::prelude::*;

use super::super::*;
use super::Sides;
use crate::brush::{Brush, BrushKind, BrushScratch, MoveStroke, Symmetry};
use crate::testing::same_grids;

/// On the surface of the ball, where there is paint to change.
const TOP: IVec3 = IVec3::new(0, 0, 24);

/// A ball with an uneven mask and an uneven paint on it.
fn dressed() -> Document {
    let mut doc = Document::new(1.0);
    let body = doc.active_volume_mut();
    body.seed_sphere(Vec3::ZERO, 24.0);
    write(body, Part::Mask, IVec3::ZERO, 40, 3);
    write(body, Part::Paint, IVec3::ZERO, 40, 5);
    doc
}

#[derive(Debug, Clone, Copy)]
enum Part {
    Mask,
    Paint,
    /// All of them, by a Move of less than a voxel, which leaves the paint
    /// drifted.
    Moved,
}

/// Write bands over a box of one of the grids, or move the surface nearest,
/// in no stroke of its own.
fn write(body: &mut Volume, part: Part, at: IVec3, reach: i32, value: u8) {
    let (lo, hi) = (at - IVec3::splat(reach), at + IVec3::splat(reach));
    let band = |voxel: IVec3| value.wrapping_add((voxel.x.div_euclid(5) & 7) as u8 * 9);
    match part {
        Part::Mask => body.edit_mask(lo, hi, |voxel, _, _| band(voxel)),
        Part::Paint => {
            body.edit_paint(lo, hi, |voxel, _, _, _| [band(voxel), value, 7, 255]);
        }
        Part::Moved => {
            let voxel = body.voxel_size();
            let from = at.as_vec3().normalize_or(Vec3::Z) * 24.0 * voxel;
            let to = from + Vec3::new(0.3, 0.2, f32::from(value) / 300.0) * voxel;
            let radius = reach as f32 * voxel;
            let brush = Brush { kind: BrushKind::Move, radius, strength: 1.0, ..Brush::default() };
            let mut scratch = BrushScratch::new();
            let mut stroke = MoveStroke::new();
            stroke.begin(scratch.settle(body), &brush, from, Symmetry::OFF, Vec3::ZERO);
            stroke.drag_to(scratch.settle(body), to, 1.0);
            stroke.carry_paint(scratch.settle(body));
            stroke.end(body);
        }
    }
}

/// One gesture that writes `part`, in history if it changed anything.
fn gesture(history: &mut History, doc: &mut Document, part: Part, at: IVec3, value: u8) -> bool {
    let id = doc.active();
    let body = doc.active_volume_mut();
    body.begin_stroke();
    write(body, part, at, 12, value);
    let edit = body.end_stroke();
    let changed = edit.is_some();
    history.push(edit.map(|edit| Entry::stroke(id, edit)).unwrap_or(Entry::new(Vec::new())));
    changed
}

/// Ask until nothing is left to pack.
fn packed_out(history: &mut History) {
    for _ in 0..60_000 {
        if !history.is_packing() {
            return;
        }
        history.go_on_packing();
        std::thread::sleep(Duration::from_millis(1));
    }
    panic!("the history was never packed");
}

/// What the entries weigh, counted from what they hold and not from what they
/// say.
fn weighed(history: &History) -> usize {
    let entries = history.undo.iter().chain(&history.redo);
    let changes = entries.flat_map(|entry| &entry.changes);
    changes
        .map(|change| match change {
            Change::Bricks { edit, .. } => {
                let Sides { masks, paints, drifts, .. } = edit.sides.clone();
                let sides = Sides::new(masks, paints, drifts);
                edit.bricks.iter().map(prior_bytes).sum::<usize>() + sides.bytes
            }
            _ => 0,
        })
        .sum()
}

fn loose_bricks(history: &History) -> usize {
    let of = |sides: &Sides| {
        let masks = sides.masks.iter().filter(|(_, b)| matches!(b, Some(Stored::Whole(_))));
        let paints = sides.paints.iter().filter(|(_, b)| matches!(b, Some(Stored::Whole(_))));
        let drifts = sides.drifts.iter().filter(|(_, b)| matches!(b, Some(Stored::Whole(_))));
        masks.count() + paints.count() + drifts.count()
    };
    history.undo.iter().chain(&history.redo).flat_map(Entry::sides).map(of).sum()
}

/// A gesture's mask and paint enter as they lie, are packed when the history
/// is asked, and the counters go down by what that saved.
#[test]
fn a_gesture_is_packed_after_it() {
    let mut doc = dressed();
    let mut history = History::new(usize::MAX);
    assert!(gesture(&mut history, &mut doc, Part::Mask, TOP, 90));
    assert!(gesture(&mut history, &mut doc, Part::Paint, TOP, 90));
    assert!(history.is_packing());
    let loose = history.stats().bytes;
    assert!(loose_bricks(&history) > 0, "the fixture left nothing to pack");
    packed_out(&mut history);
    assert_eq!(loose_bricks(&history), 0);
    let packed = history.stats().bytes;
    assert!(packed * 4 < loose, "{loose} bytes packed to {packed}");
    assert_eq!(packed, weighed(&history));
}

/// An entry undone while the thread has it is undone, and what the thread
/// made of it is filed nowhere.
#[test]
fn an_entry_undone_while_it_is_packed() {
    let mut doc = dressed();
    let before = doc.active_volume().duplicated(IVec3::ZERO);
    let mut history = History::new(usize::MAX);
    assert!(gesture(&mut history, &mut doc, Part::Mask, TOP, 90));
    let after = doc.active_volume().duplicated(IVec3::ZERO);
    history.go_on_packing();
    assert!(history.packing.is_some(), "nothing was sent to the thread");
    history.undo(&mut doc, &[true]);
    assert_eq!(same_grids(doc.active_volume(), &before), Ok(()));
    packed_out(&mut history);
    assert_eq!(history.stats().bytes, weighed(&history));
    history.redo(&mut doc, &[true]);
    assert_eq!(same_grids(doc.active_volume(), &after), Ok(()));
}

/// A Move's entry holds how far the paint had drifted, which is packed and put
/// back with the paint; and a new working size chosen while the thread has the
/// entry changes nothing of either, nor of what it weighs.
#[test]
fn a_drift_is_packed_and_a_new_working_size_goes_past_it() {
    let mut doc = dressed();
    let mut history = History::new(usize::MAX);
    assert!(gesture(&mut history, &mut doc, Part::Moved, TOP, 90));
    let before = doc.active_volume().duplicated(IVec3::ZERO);
    assert!(gesture(&mut history, &mut doc, Part::Moved, TOP, 90));
    let after = doc.active_volume().duplicated(IVec3::ZERO);
    assert!(!before.drift.same_as(&after.drift), "the fixture drifts nothing");
    let drifts = |history: &History| {
        let entries = history.undo.iter().chain(&history.redo).flat_map(Entry::sides);
        entries.flat_map(|sides| &sides.drifts).filter(|(_, drift)| drift.is_some()).count()
    };
    assert!(drifts(&history) > 0, "no entry holds a drift");

    history.go_on_packing();
    let weight = history.stats().bytes;
    doc.rescale(0.7, &mut history);
    assert_eq!(history.stats().bytes, weight);
    packed_out(&mut history);
    assert_eq!(loose_bricks(&history), 0);
    assert_eq!(history.stats().bytes, weighed(&history));
    doc.rescale(1.3, &mut history);
    assert_eq!(history.stats().bytes, weighed(&history));
    history.undo(&mut doc, &[true]);
    assert_eq!(same_grids(doc.active_volume(), &before), Ok(()));
    assert_eq!(doc.active_volume().voxel_size(), doc.voxel_size());
    history.redo(&mut doc, &[true]);
    assert_eq!(same_grids(doc.active_volume(), &after), Ok(()));
    assert_eq!(history.stats().bytes, weighed(&history));
}

/// A thread that ends with no answer leaves its entry as it was, not asked
/// after again, and the next is packed.
#[test]
fn a_packing_thread_that_comes_to_grief_costs_only_the_packing() {
    let mut doc = dressed();
    let before = doc.active_volume().duplicated(IVec3::ZERO);
    let mut history = History::new(usize::MAX);
    assert!(gesture(&mut history, &mut doc, Part::Paint, TOP, 90));
    let (send, back) = std::sync::mpsc::channel();
    drop(send);
    history.packing = Some(Away { entry: history.undo[0].serial, back });
    packed_out(&mut history);
    assert!(loose_bricks(&history) > 0, "it was packed after all");
    assert_eq!(history.stats().bytes, weighed(&history));
    history.undo(&mut doc, &[true]);
    assert_eq!(same_grids(doc.active_volume(), &before), Ok(()));
}

/// Packed a few bricks at a time, as where there are no threads, an entry
/// comes to what it comes to packed at once, and is whole all the way.
#[test]
fn packed_a_few_at_a_time_it_comes_to_the_same() {
    let mut doc = dressed();
    let mut history = History::new(usize::MAX);
    assert!(gesture(&mut history, &mut doc, Part::Mask, TOP, 90));
    let mut at_once = history.undo[0].sides().next().expect("a stroke has sides").clone();
    at_once.pack(usize::MAX);
    let serial = history.undo[0].serial;
    let mut askings = 0;
    while history.is_packing() {
        let before = loose_bricks(&history);
        history.pack_here(serial, 3);
        assert_eq!(loose_bricks(&history), before.saturating_sub(3));
        assert_eq!(history.stats().bytes, weighed(&history));
        askings += 1;
    }
    assert!(askings > 1, "the fixture was packed in one asking");
    let in_turns: usize = history.undo[0].sides().map(|sides| sides.bytes).sum();
    assert_eq!(in_turns, at_once.bytes);
}

/// The number of bricks is a frame's, not a body's (issue 758): of an entry
/// over three bodies one asking packs that many in all, and enough askings
/// pack every one.
#[test]
fn an_asking_packs_so_many_bricks_whatever_the_bodies() {
    const MOST: usize = 5;
    let mut doc = dressed();
    let mut bodies = vec![doc.active()];
    for name in ["second", "third"] {
        let copy = doc.active_volume().duplicated(IVec3::ZERO);
        bodies.push(doc.add_body(name, copy));
    }
    let mut changes = Vec::new();
    for id in bodies {
        let body = doc.volume_mut(id).expect("a body");
        body.begin_stroke();
        write(body, Part::Mask, TOP, 12, 90);
        let edit = body.end_stroke().expect("the stroke changed nothing");
        changes.push(Change::Bricks { body: id, edit });
    }
    let mut history = History::new(usize::MAX);
    history.push(Entry::new(changes));
    let serial = history.undo[0].serial;
    for sides in history.undo[0].sides() {
        assert!(sides.len() > MOST, "a body with {} bricks to pack", sides.len());
    }
    let mut left = loose_bricks(&history);
    while history.is_packing() {
        history.pack_here(serial, MOST);
        left = left.saturating_sub(MOST);
        assert_eq!(loose_bricks(&history), left);
        assert_eq!(history.stats().bytes, weighed(&history));
    }
    assert_eq!(left, 0);
}

#[derive(Debug, Clone, Copy)]
enum Step {
    Gesture(Part, IVec3, u8),
    Undo,
    Redo,
    /// Ask the history to go on, as a frame does, and give the thread this
    /// many milliseconds.
    Frame(u64),
    /// Pack this many bricks of the newest entry in place.
    Here(usize),
    /// A new working size, this many times the last.
    Resize(f32),
}

fn step() -> impl Strategy<Value = Step> {
    let part = prop_oneof![Just(Part::Mask), Just(Part::Paint), Just(Part::Moved)];
    let at = (-30..30, -30..30, -30..30).prop_map(IVec3::from);
    prop_oneof![
        3 => (part, at, any::<u8>()).prop_map(|(part, at, value)| Step::Gesture(part, at, value)),
        2 => Just(Step::Undo),
        1 => Just(Step::Redo),
        3 => (0..3u64).prop_map(Step::Frame),
        1 => (0..9usize).prop_map(Step::Here),
        1 => (0.6_f32..1.6).prop_map(Step::Resize),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(24))]

    /// Whatever is done while the history packs, undo and redo lead to the
    /// body that was there, to the bit, and the counters say what is held.
    #[test]
    fn packing_changes_nothing_that_undo_brings_back(
        steps in prop::collection::vec(step(), 1..24),
    ) {
        let mut doc = dressed();
        let mut history = History::new(usize::MAX);
        // Every state gone through, and which of them the body is in.
        let mut states = vec![doc.active_volume().duplicated(IVec3::ZERO)];
        let mut now = 0;
        for step in steps {
            match step {
                Step::Gesture(part, at, value) => {
                    if gesture(&mut history, &mut doc, part, at, value) {
                        states.truncate(now + 1);
                        states.push(doc.active_volume().duplicated(IVec3::ZERO));
                        now += 1;
                    }
                }
                Step::Undo => {
                    history.undo(&mut doc, &[true]);
                    now = now.saturating_sub(1);
                }
                Step::Redo => {
                    history.redo(&mut doc, &[true]);
                    now = (now + 1).min(states.len() - 1);
                }
                Step::Frame(wait) => {
                    history.go_on_packing();
                    std::thread::sleep(Duration::from_millis(wait));
                }
                Step::Here(most) => {
                    if let Some(serial) = history.undo.back().map(|entry| entry.serial) {
                        history.pack_here(serial, most);
                    }
                }
                Step::Resize(factor) => doc.rescale(factor, &mut history),
            }
            prop_assert_eq!(same_grids(doc.active_volume(), &states[now]), Ok(()));
            prop_assert_eq!(history.stats().bytes, weighed(&history));
        }
        packed_out(&mut history);
        prop_assert_eq!(history.stats().bytes, weighed(&history));
        while now > 0 {
            history.undo(&mut doc, &[true]);
            now -= 1;
            prop_assert_eq!(same_grids(doc.active_volume(), &states[now]), Ok(()));
        }
    }
}
