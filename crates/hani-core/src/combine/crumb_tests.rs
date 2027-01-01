// SPDX-License-Identifier: AGPL-3.0-only

//! The crumbs that the rows of a combining folder leave, and its bake takes off
//! (issue 400): which are taken, by the pieces counted a voxel at a time.

use glam::{IVec3, Vec3};
use proptest::prelude::*;
use rustc_hash::FxHashSet;

use super::fold_tests::{Rows, folder_of};
use super::*;
use crate::brick::{INSIDE, OUTSIDE};
use crate::project::{self, ProjectState};
use crate::testing::{Block, assert_same_bytes, body_of, in_pieces, mask_where, pieces_of};
use crate::undo::{Entry, History};

/// A block with an arm of 3 by 3 out of its side.
const BLOCK: Block = ([0, 0, 0], [20, 20, 20]);
const ARM: Block = ([20, 4, 4], [28, 7, 7]);
/// What takes the middle of the arm, and leaves its end: 27 voxels.
const GAP: Block = ([22, 0, 0], [25, 10, 10]);
/// The block and what is left of the arm on it.
const WHOLE: usize = 8000 + 2 * 9;
/// The same shape anywhere, far from the others.
const FAR: Block = ([90, 90, 90], [93, 93, 93]);

fn sizes_of(volume: &Volume) -> Vec<usize> {
    pieces_of(volume).iter().map(|piece| piece.len()).collect()
}

fn row(op: BoolOp, blocks: &[Block]) -> (Volume, BoolOp, u8) {
    (body_of(blocks), op, 0)
}

/// The sizes of the pieces of a folder of `rows` on `base`, as it is shown and
/// as it is baked.
fn shown_and_baked(base: Volume, rows: Rows) -> (Vec<usize>, Vec<usize>) {
    let (mut doc, folder, ids) = folder_of(base, rows);
    let shown = sizes_of(doc.boolean_result(folder).expect("a result"));
    doc.bake_boolean(folder).expect("baked");
    (shown, sizes_of(doc.volume(ids[0]).expect("the body")))
}

fn in_a_file(doc: &Document) -> Vec<u8> {
    let mut bytes = Vec::new();
    project::write(&mut bytes, doc, &ProjectState::default()).expect("written in memory");
    bytes
}

/// **A slab that grazes a ball leaves one piece**, where the folder shows a cap
/// of 21 voxels beside it; and one undo gives the folder back to the byte, and
/// one redo the body.
#[test]
fn a_slab_grazing_a_ball_leaves_one_piece_and_is_undone_whole() {
    let mut ball = Volume::new(1.0);
    ball.edit_box(Vec3::splat(-16.0), Vec3::splat(16.0), |at, _| {
        (at.length() - 12.3).clamp(INSIDE, OUTSIDE)
    });
    let slab = row(BoolOp::Cut, &[([-20, -20, 11], [20, 20, 12])]);
    let (mut doc, folder, ids) = folder_of(ball, vec![slab]);
    let shown = sizes_of(doc.boolean_result(folder).expect("a result"));
    assert_eq!(shown[1..], [21], "the folder does not show the crumb");

    let before = in_a_file(&doc);
    let changes = doc.bake_boolean(folder).expect("baked");
    let baked = in_a_file(&doc);
    assert_eq!(sizes_of(doc.volume(ids[0]).expect("the body")), shown[..1]);

    let mut history = History::default();
    history.push(Entry::new(changes));
    let _ = history.undo(&mut doc);
    assert_same_bytes(&in_a_file(&doc), &before, "undone");
    let _ = history.redo(&mut doc);
    assert_same_bytes(&in_a_file(&doc), &baked, "redone");
}

/// **What a cut and a keep leave goes**, of the base and of a row added before
/// them, whatever is added elsewhere after; and what lay loose stays, whether
/// the cut goes through it or not.
#[test]
fn what_a_cut_or_a_keep_leaves_goes_and_a_loose_bead_stays() {
    let arm = [BLOCK, ARM];
    let elsewhere = row(BoolOp::Add, &[FAR]);
    let kept: [Block; 2] = [([0, 0, 0], [22, 20, 20]), ([25, 0, 0], [40, 20, 20])];
    let cut = shown_and_baked(body_of(&arm), vec![row(BoolOp::Cut, &[GAP])]);
    assert_eq!(cut, (vec![WHOLE, 27], vec![WHOLE]), "cut");
    let keep = shown_and_baked(body_of(&arm), vec![row(BoolOp::Keep, &kept)]);
    assert_eq!(keep, (vec![WHOLE, 27], vec![WHOLE]), "kept");
    let rows = vec![row(BoolOp::Add, &arm), row(BoolOp::Cut, &[GAP]), elsewhere];
    let added = shown_and_baked(body_of(&[([-90, 0, 0], [-60, 9, 9])]), rows);
    assert_eq!(added, (vec![WHOLE, 2430, 27, 27], vec![WHOLE, 2430, 27]), "added, cut, added");

    // A bead beside the end of the arm, and one the cut goes through.
    let beads: [Block; 2] = [([24, 12, 4], [27, 15, 7]), ([22, 13, 13], [24, 17, 17])];
    let through = ([22, 0, 0], [23, 20, 20]);
    let base = body_of(&[&arm[..], &beads].concat());
    let (shown, baked) = shown_and_baked(base, vec![row(BoolOp::Cut, &[GAP, through])]);
    assert_eq!(shown, [WHOLE, 27, 27, 16]);
    assert_eq!(baked, [WHOLE, 27, 16]);
}

/// **A crumb the mask protects a part of stays.**
#[test]
fn a_masked_crumb_stays_in_a_bake() {
    let mut base = body_of(&[BLOCK, ARM]);
    mask_where(&mut base, |at| at.x > 26.5);
    let baked = shown_and_baked(base, vec![row(BoolOp::Cut, &[GAP])]).1;
    assert_eq!(baked, [WHOLE, 27]);
}

/// **What a row added after the cut has joined is no crumb**, though the two of
/// them are small, and whatever was added between; nor is what a row added where
/// the cut took the arm away.
#[test]
fn what_is_added_after_a_cut_is_no_crumb_of_it() {
    let add = |block: Block| row(BoolOp::Add, &[block]);
    let cap = ([28, 4, 4], [30, 7, 7]);
    let base = || body_of(&[BLOCK, ARM]);
    let rows = vec![row(BoolOp::Cut, &[GAP]), add(FAR), add(cap)];
    assert_eq!(shown_and_baked(base(), rows).1, [WHOLE, 45, 27], "joined");
    let joined_again = vec![row(BoolOp::Cut, &[GAP]), add(GAP)];
    assert_eq!(shown_and_baked(base(), joined_again).1.len(), 1, "joined to the block");

    let all = ([22, 0, 0], [40, 10, 10]);
    let rows = vec![row(BoolOp::Cut, &[all]), add(([24, 4, 4], [27, 7, 7]))];
    assert_eq!(shown_and_baked(base(), rows).1, [WHOLE, 27], "where the arm was");
    // And a cut after it that does not touch it is no cut of it.
    let rows = vec![
        row(BoolOp::Cut, &[all]),
        add(([24, 4, 4], [27, 7, 7])),
        row(BoolOp::Cut, &[([0, 0, 18], [40, 20, 20])]),
    ];
    assert_eq!(shown_and_baked(base(), rows).1[1..], [27], "with a cut after");
}

/// **A bead added in the hollow of a later cut stays**, though an earlier run of
/// cuts left the large piece it lies in the place of; and so does a row added
/// within a crumb, which is a part of it then.
#[test]
fn a_row_added_within_what_a_cut_left_stays() {
    let rows = vec![
        row(BoolOp::Cut, &[([0, 0, 0], [3, 3, 3])]),
        row(BoolOp::Add, &[([30, 10, 10], [33, 15, 15])]),
        row(BoolOp::Cut, &[([8, 8, 8], [24, 24, 24])]),
        row(BoolOp::Add, &[([14, 14, 14], [18, 18, 18])]),
    ];
    let (shown, baked) = shown_and_baked(body_of(&[([0, 0, 0], [30, 30, 30])]), rows);
    assert_eq!((&shown[1..], &baked), (&[64][..], &shown), "in a hollow");
    for again in [([25, 4, 4], [28, 7, 7]), ([26, 5, 5], [27, 6, 6])] {
        let rows = vec![row(BoolOp::Cut, &[GAP]), row(BoolOp::Add, &[again])];
        assert_eq!(shown_and_baked(body_of(&[BLOCK, ARM]), rows).1, [WHOLE, 27], "{again:?}");
    }
}

/// **What a second run of cuts is the first to leave goes too.**
#[test]
fn a_crumb_of_a_later_run_goes() {
    let rows = vec![
        row(BoolOp::Cut, &[([0, 0, 0], [3, 3, 3])]),
        row(BoolOp::Add, &[ARM]),
        row(BoolOp::Cut, &[GAP]),
    ];
    let (shown, baked) = shown_and_baked(body_of(&[BLOCK]), rows);
    assert_eq!((&shown[1..], &baked[..]), (&[27][..], &shown[..1]));
}

/// **What one row left and a later one cut again is a crumb of the first**,
/// bricks away from what the first cut, though a row was added between them.
#[test]
fn a_crumb_cut_twice_goes() {
    let wire = ([20, 4, 4], [100, 5, 5]);
    let rows = vec![
        row(BoolOp::Cut, &[([22, 0, 0], [25, 10, 10])]),
        row(BoolOp::Add, &[([0, 60, 0], [9, 69, 9])]),
        row(BoolOp::Cut, &[([60, 0, 0], [98, 10, 10])]),
    ];
    let (shown, baked) = shown_and_baked(body_of(&[BLOCK, wire]), rows);
    assert_eq!((&shown[1..], &baked[1..]), (&[729, 35, 2][..], &[729][..]));
}

/// **A folder in the folder is baked first**, by the same rule.
#[test]
fn a_nested_folder_leaves_no_crumbs() {
    let (mut doc, outer, ids) = folder_of(
        body_of(&[([-90, 0, 0], [-60, 9, 9])]),
        vec![row(BoolOp::Add, &[BLOCK, ARM]), row(BoolOp::Cut, &[GAP])],
    );
    let (inner, _) = doc.group(ids[1], "Inner").expect("room");
    doc.move_to_folder(ids[2], Some(inner)).expect("moved");
    let state = BoolState { combines: true, op: BoolOp::Add, blend: 0 };
    doc.set_bool_state(inner, state);
    let mut dirty = Vec::new();
    doc.take_dirty(&mut dirty);
    let shown = sizes_of(doc.boolean_result(outer).expect("a result"));
    assert_eq!(shown, [WHOLE, 2430, 27]);
    doc.bake_boolean(outer).expect("baked");
    assert_eq!(sizes_of(doc.volume(ids[0]).expect("the body")), [WHOLE, 2430]);
}

/// The voxels of every piece of a body.
fn solid_of(volume: &Volume) -> FxHashSet<IVec3> {
    pieces_of(volume).into_iter().flatten().collect()
}

/// The pieces that the rows of a folder leave, and no crumb among them: worked
/// out from the voxels of each row, by nothing the bake has.
fn expected(base: &Volume, rows: &Rows) -> Vec<FxHashSet<IVec3>> {
    let mut now = solid_of(base);
    // The large pieces before each run of cuts, and the voxels added since.
    let mut runs: Vec<(Vec<FxHashSet<IVec3>>, FxHashSet<IVec3>)> = Vec::new();
    let mut cutting = false;
    for (row, op, _) in rows {
        let row = solid_of(row);
        if *op == BoolOp::Add {
            runs.iter_mut().for_each(|(_, added)| added.extend(&row));
            now.extend(&row);
            cutting = false;
            continue;
        }
        if !cutting {
            let large = in_pieces(now.clone()).into_iter().filter(|piece| piece.len() > 512);
            runs.push((large.collect(), FxHashSet::default()));
            cutting = true;
        }
        now.retain(|voxel| row.contains(voxel) == (*op == BoolOp::Keep));
    }
    let mut pieces = in_pieces(now);
    let largest = pieces.first().cloned();
    pieces.retain(|piece| {
        let is_crumb = runs.iter().any(|(large, added)| {
            piece.is_disjoint(added) && large.iter().any(|large| piece.is_subset(large))
        });
        piece.len() > 64 || !is_crumb || Some(piece) == largest.as_ref()
    });
    pieces
}

/// A box somewhere across the bricks round the origin, large or a bead.
fn a_block() -> impl Strategy<Value = Block> {
    let size = prop_oneof![1_i32..5, 8_i32..24];
    (prop::array::uniform3(-14_i32..14), prop::array::uniform3(size))
        .prop_map(|(first, size)| (first, std::array::from_fn(|at| first[at] + size[at])))
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(96))]
    /// **Whatever the rows, in whatever order**: the crumbs of the cuts go whole,
    /// and every other piece is baked as it is shown.
    #[test]
    fn a_bake_is_what_is_shown_but_for_the_crumbs_of_its_cuts(
        base in prop::collection::vec(a_block(), 1..4),
        rows in prop::collection::vec((0_usize..3, prop::collection::vec(a_block(), 1..4)), 1..7),
    ) {
        let base = body_of(&base);
        let rows: Rows = rows.iter().map(|(op, blocks)| row(BoolOp::ALL[*op], blocks)).collect();
        let expected = expected(&base, &rows);
        let (mut doc, folder, ids) = folder_of(base, rows);
        doc.bake_boolean(folder).expect("baked");
        let baked = pieces_of(doc.volume(ids[0]).expect("the body"));
        if expected.first().is_some_and(|piece| piece.len() <= 64) {
            // Which of two as large stays is not said.
            prop_assert!(!baked.is_empty());
        } else {
            let sizes = |pieces: &[FxHashSet<IVec3>]| pieces.iter().map(|p| p.len()).collect::<Vec<_>>();
            prop_assert_eq!(sizes(&baked), sizes(&expected));
            prop_assert!(baked.iter().all(|piece| expected.contains(piece)), "another piece");
        }
    }
}
