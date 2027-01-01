// SPDX-License-Identifier: AGPL-3.0-only

//! The crumbs that the rows of a combining folder leave, and its bake takes off
//! (issue 400): which are taken, by the pieces counted a voxel at a time.

use glam::Vec3;
use proptest::prelude::*;

use super::fold_tests::{Rows, folder_of};
use super::*;
use crate::brick::{INSIDE, OUTSIDE};
use crate::project::{self, ProjectState};
use crate::testing::{Block, assert_same_bytes, body_of, mask_where, pieces_of};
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

/// A box somewhere across the bricks round the origin.
fn a_block() -> impl Strategy<Value = Block> {
    let first = prop::array::uniform3(-14_i32..14);
    (first, prop::array::uniform3(1_i32..16))
        .prop_map(|(first, size)| (first, std::array::from_fn(|at| first[at] + size[at])))
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]
    /// Whatever the rows: every piece that is larger than a crumb is baked as it
    /// is shown, what goes goes whole, and nothing goes where no row cuts.
    #[test]
    fn a_bake_is_what_is_shown_but_for_whole_small_pieces(
        base in prop::collection::vec(a_block(), 1..4),
        rows in prop::collection::vec((0_usize..3, prop::collection::vec(a_block(), 1..3)), 1..5),
    ) {
        let rows: Vec<_> = rows.iter().map(|(op, blocks)| row(BoolOp::ALL[*op], blocks)).collect();
        let cuts = rows.iter().any(|(_, op, _)| *op != BoolOp::Add);
        let (mut doc, folder, ids) = folder_of(body_of(&base), rows);
        let shown = pieces_of(doc.boolean_result(folder).expect("a result"));
        doc.bake_boolean(folder).expect("baked");
        let baked = pieces_of(doc.volume(ids[0]).expect("the body"));
        prop_assert!(baked.iter().all(|piece| shown.contains(piece)), "a piece not shown");
        for piece in shown {
            let stays = baked.contains(&piece);
            prop_assert!(stays || (cuts && piece.len() <= 64), "{} voxels went", piece.len());
        }
    }
}
