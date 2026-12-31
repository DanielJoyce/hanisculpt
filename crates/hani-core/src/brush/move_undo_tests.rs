// SPDX-License-Identifier: AGPL-3.0-only
//! A Move under a mask, undone and redone (issue 424).
//!
//! The Move carries the mask along with the material, so its mask pass is a
//! change to the document like the field and paint passes beside it, and
//! one gesture is one undo entry holding all three. Undo restores stored
//! bytes, so every comparison here is exact: a mask that comes back nearly
//! right is the fault, not a tolerance.

use glam::{IVec3, Vec3};
use proptest::prelude::*;

use super::move_tests::sphere_with_a_bump;
use super::*;
use crate::StrokeEdit;
use crate::brick::BrickCoord;
use crate::mask::PROTECTED;
use crate::mask::stroke::MaskStroke;

/// The Move every test here drags with, as `move_tests` does.
fn mover() -> Brush {
    Brush { kind: BrushKind::Move, radius: 9.0, strength: 0.8, ..Brush::default() }
}

/// Where the bump of [`sphere_with_a_bump`] is, and so where a drag starts.
const AT: Vec3 = Vec3::new(24.0, 0.0, 0.0);

/// A box over everything a Move at `AT` or its mirror across x = 0 can read
/// or write, with a brick of margin.
const LO: IVec3 = IVec3::new(-48, -24, -24);
const HI: IVec3 = IVec3::new(48, 24, 24);

/// Every stored byte of the mask over [`LO`]..=[`HI`], and its polarity.
///
/// Stored and not resolved, because undo puts stored bytes back and a
/// polarity that came back wrong would read the same through `at` on half
/// of the cells.
fn mask_bytes(volume: &Volume) -> (bool, Vec<u8>) {
    let mask = volume.mask();
    let mut bytes = Vec::new();
    for z in LO.z..=HI.z {
        for y in LO.y..=HI.y {
            for x in LO.x..=HI.x {
                bytes.push(mask.byte_at(IVec3::new(x, y, z)));
            }
        }
    }
    (mask.inverted(), bytes)
}

/// How many stored bytes differ between two readings of [`mask_bytes`].
fn differing(a: &(bool, Vec<u8>), b: &(bool, Vec<u8>)) -> usize {
    assert_eq!(a.0, b.0, "the polarity differs");
    a.1.iter().zip(&b.1).filter(|(x, y)| x != y).count()
}

/// The bricks holding a byte that differs between two readings of
/// [`mask_bytes`].
fn changed_bricks(a: &(bool, Vec<u8>), b: &(bool, Vec<u8>)) -> Vec<BrickCoord> {
    let size = HI - LO + IVec3::ONE;
    let mut bricks: Vec<BrickCoord> = a
        .1
        .iter()
        .zip(&b.1)
        .enumerate()
        .filter(|(_, (x, y))| x != y)
        .map(|(index, _)| {
            let index = index as i32;
            let cell =
                LO + IVec3::new(index % size.x, index / size.x % size.y, index / (size.x * size.y));
            BrickCoord::containing(cell)
        })
        .collect();
    bricks.sort_by_key(|coord| (coord.0.z, coord.0.y, coord.0.x));
    bricks.dedup();
    bricks
}

/// A protection ramp across the brush at `centre`, feathered from free to
/// full along X, so that a drag along Y carries protection somewhere it was
/// not. Laid through the recording door outside a stroke, which records
/// nothing.
fn ramp_at(volume: &mut Volume, centre: Vec3) {
    let (lo, hi) = (centre.as_ivec3() - IVec3::splat(14), centre.as_ivec3() + IVec3::splat(14));
    volume.edit_mask(lo, hi, |voxel, _, _| {
        let across = ((voxel.x as f32 - centre.x).abs() / 28.0 + 0.25).clamp(0.0, 1.0);
        let along = ((voxel.y as f32 - centre.y) / 14.0).clamp(-1.0, 1.0) * 0.25 + 0.5;
        ((across * along) * f32::from(PROTECTED) * 1.6).clamp(0.0, 255.0).round() as u8
    });
}

/// The ball with its bump, partly masked under the brush.
fn masked_ball() -> Volume {
    let mut volume = sphere_with_a_bump();
    ramp_at(&mut volume, AT);
    volume
}

/// One Move gesture inside a stroke, as the application runs it, and the
/// undo entry it leaves.
fn recorded_move(volume: &mut Volume, symmetry: Symmetry, through: &[Vec3]) -> StrokeEdit {
    any_move(volume, symmetry, through).expect("a drag recorded nothing")
}

/// The same of a drag that may be too short to move anything, which leaves no
/// entry.
fn any_move(volume: &mut Volume, symmetry: Symmetry, through: &[Vec3]) -> Option<StrokeEdit> {
    volume.begin_stroke();
    let mut stroke = MoveStroke::new();
    stroke.begin(BrushScratch::new().settle(volume), &mover(), AT, symmetry, Vec3::ZERO);
    for point in through {
        stroke.drag_to(BrushScratch::new().settle(volume), *point, 1.0);
    }
    stroke.end(volume);
    volume.end_stroke()
}

/// Undo puts every byte of the mask back; redo carries it again, to the
/// byte. The ticket: the mask stayed where the Move had carried it.
#[test]
fn undoing_a_masked_move_puts_the_mask_back_and_redo_carries_it_again() {
    let mut volume = masked_ball();
    let before = mask_bytes(&volume);

    let edit = recorded_move(&mut volume, Symmetry::OFF, &[AT + Vec3::Y * 6.0]);
    let after = mask_bytes(&volume);
    assert!(differing(&before, &after) > 100, "the drag did not carry the mask");
    assert!(edit.mask_len() > 0, "the gesture recorded no mask brick");

    // What the remesh is told, which is what redraws the overlay: every
    // brick undo changed a byte of.
    let mut dirty = Vec::new();
    volume.take_dirty(&mut dirty);
    dirty.clear();
    let redo = volume.apply_edit(edit);
    let undone = mask_bytes(&volume);
    assert_eq!(differing(&before, &undone), 0, "undo left the mask where the Move carried it");
    volume.take_dirty(&mut dirty);
    for brick in changed_bricks(&after, &undone) {
        assert!(dirty.contains(&brick), "undo changed the mask in {brick:?} and left it unredrawn");
    }

    volume.apply_edit(redo);
    assert_eq!(differing(&after, &mask_bytes(&volume)), 0, "redo did not carry the mask again");
}

/// A mirrored Move carries the mask under both anchors, and undo puts both
/// back whole: a brick both mirrors reach is recorded once, before either
/// wrote it.
#[test]
fn undoing_a_mirrored_masked_move_puts_both_sides_back() {
    let mut volume = masked_ball();
    ramp_at(&mut volume, -AT);
    let before = mask_bytes(&volume);

    let edit = recorded_move(&mut volume, Symmetry::X, &[AT + Vec3::Y * 6.0]);
    let after = mask_bytes(&volume);
    let side = |bytes: &(bool, Vec<u8>), sign: i32| {
        let width = (HI.x - LO.x + 1) as usize;
        bytes
            .1
            .iter()
            .enumerate()
            .filter(|(index, _)| (LO.x + (index % width) as i32).signum() == sign)
            .map(|(_, byte)| *byte)
            .collect::<Vec<u8>>()
    };
    assert_ne!(side(&before, 1), side(&after, 1), "the drag did not carry the mask on +X");
    assert_ne!(side(&before, -1), side(&after, -1), "the mirror did not carry the mask on -X");

    let redo = volume.apply_edit(edit);
    assert_eq!(differing(&before, &mask_bytes(&volume)), 0, "undo left a mirror's mask carried");
    volume.apply_edit(redo);
    assert_eq!(differing(&after, &mask_bytes(&volume)), 0, "redo did not carry both mirrors");
}

/// Under Invert the stored bytes are the other way up from what protects,
/// and the Move carries protection. Undo still restores what was stored.
#[test]
fn undoing_a_move_under_an_inverted_mask_puts_the_stored_bytes_back() {
    let mut volume = masked_ball();
    volume.flip_mask_polarity();
    let before = mask_bytes(&volume);

    let edit = recorded_move(&mut volume, Symmetry::OFF, &[AT + Vec3::Y * 6.0]);
    let after = mask_bytes(&volume);
    assert!(differing(&before, &after) > 100, "the drag did not carry the inverted mask");

    let redo = volume.apply_edit(edit);
    assert_eq!(differing(&before, &mask_bytes(&volume)), 0, "undo left the inverted mask carried");
    volume.apply_edit(redo);
    assert_eq!(differing(&after, &mask_bytes(&volume)), 0, "redo lost the inverted carry");
}

/// Two Moves are two entries: the first undo goes back to between them and
/// the second to before both, and two redos come forward the same way.
#[test]
fn two_masked_moves_undo_one_at_a_time() {
    let mut volume = masked_ball();
    let start = mask_bytes(&volume);
    let first = recorded_move(&mut volume, Symmetry::OFF, &[AT + Vec3::Y * 5.0]);
    let between = mask_bytes(&volume);
    let second = recorded_move(&mut volume, Symmetry::OFF, &[AT - Vec3::Z * 5.0]);
    let end = mask_bytes(&volume);
    assert!(differing(&between, &end) > 100, "the second drag did not carry the mask");

    let redo_second = volume.apply_edit(second);
    assert_eq!(differing(&between, &mask_bytes(&volume)), 0, "the first undo overshot");
    let redo_first = volume.apply_edit(first);
    assert_eq!(differing(&start, &mask_bytes(&volume)), 0, "the second undo fell short");
    volume.apply_edit(redo_first);
    assert_eq!(differing(&between, &mask_bytes(&volume)), 0, "the first redo is wrong");
    volume.apply_edit(redo_second);
    assert_eq!(differing(&end, &mask_bytes(&volume)), 0, "the second redo is wrong");
}

/// A mask stroke and then a Move are two entries, and undoing the Move
/// leaves the mask stroke's work exactly as it was.
#[test]
fn undoing_a_move_after_a_mask_stroke_keeps_the_stroke() {
    let mut volume = sphere_with_a_bump();
    let start = mask_bytes(&volume);

    volume.begin_stroke();
    let mut painter = MaskStroke::new(MaskOp::Raise);
    let mut scratch = BrushScratch::new();
    let brush = Brush { radius: 8.0, strength: 0.7, ..Brush::default() };
    for step in -3..=3 {
        let stamp = Stamp::new(AT + Vec3::Y * step as f32 * 2.0, Vec3::X, BrushDirection::Add);
        painter.stamp(&brush, &mut volume, &stamp, Symmetry::OFF, Vec3::ZERO, &mut scratch);
    }
    let stroke = volume.end_stroke().expect("the mask stroke recorded nothing");
    let masked = mask_bytes(&volume);
    assert!(differing(&start, &masked) > 100, "the mask stroke laid nothing");

    let moved = recorded_move(&mut volume, Symmetry::OFF, &[AT + Vec3::Z * 6.0]);
    assert!(differing(&masked, &mask_bytes(&volume)) > 0, "the drag did not carry the mask");

    volume.apply_edit(moved);
    assert_eq!(differing(&masked, &mask_bytes(&volume)), 0, "undoing the Move lost the stroke");
    volume.apply_edit(stroke);
    assert_eq!(differing(&start, &mask_bytes(&volume)), 0, "undoing the stroke left mask");
}

/// A drag that ends far outside the body, where the field is empty air,
/// still undoes the mask it carried.
#[test]
fn undoing_a_move_that_ends_outside_the_body_puts_the_mask_back() {
    let mut volume = masked_ball();
    let before = mask_bytes(&volume);
    let edit = recorded_move(&mut volume, Symmetry::OFF, &[AT + Vec3::X * 20.0 + Vec3::Y * 9.0]);
    assert!(differing(&before, &mask_bytes(&volume)) > 0, "the drag did not carry the mask");
    volume.apply_edit(edit);
    assert_eq!(differing(&before, &mask_bytes(&volume)), 0, "undo left the mask carried");
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 12, ..ProptestConfig::default() })]

    /// For any drag and any ramp under it, undo restores every stored byte. A
    /// drag too short to be laid, and no other, records nothing and leaves
    /// every byte.
    #[test]
    fn undo_restores_the_mask_after_any_drag(
        drag in (-8.0_f32..8.0, -8.0_f32..8.0, -8.0_f32..8.0),
        offset in (-6.0_f32..6.0, -6.0_f32..6.0),
        inverted in any::<bool>(),
    ) {
        let mut volume = sphere_with_a_bump();
        ramp_at(&mut volume, AT + Vec3::new(0.0, offset.0, offset.1));
        if inverted {
            volume.flip_mask_polarity();
        }
        let before = mask_bytes(&volume);
        let drag = Vec3::new(drag.0, drag.1, drag.2);
        let edit = any_move(&mut volume, Symmetry::OFF, &[AT + drag]);
        let after = mask_bytes(&volume);
        // The place is a sum, so a drag at the very limit may go either way.
        let past = drag.length() * mover().strength
            - volume.voxel_size() * move_stroke::MOVE_SETTLE_VOXELS;
        prop_assert!(past.abs() < 1e-4 || edit.is_some() == (past > 0.0), "{past} past the limit");
        let Some(edit) = edit else {
            prop_assert_eq!(differing(&before, &after), 0);
            return Ok(());
        };
        let redo = volume.apply_edit(edit);
        prop_assert_eq!(differing(&before, &mask_bytes(&volume)), 0);
        volume.apply_edit(redo);
        prop_assert_eq!(differing(&after, &mask_bytes(&volume)), 0);
    }
}
