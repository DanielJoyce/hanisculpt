---
title: the sculpt brush engine
paths:
  - crates/hani-core/src/brush.rs
  - crates/hani-core/src/brush/
  - crates/hani-core/src/mask.rs
  - crates/hani-core/src/mask/
  - crates/hani-app/src/app/strokes.rs
  - crates/hani-app/src/app/studio.rs
---
# The sculpt brush engine

**There are five writers of the field, and the work is toward one** (issue 439): `Brush::stamp` (the classic six), `Compound::apply` (a mix of actions, build-up on), `Compound::lay` in `brush/compound/layer.rs` (build-up off), `MoveStroke`, and `StampGesture` in `brush/stamp.rs` (a picture pressed in). The mask has `MaskStroke`, of one op. The application picks among the first three in `stamp_field` (`app/studio.rs`). Each has its own copy of the arithmetic and honours different features: the table is appendix A of issue 422.

- **Where it lives.** `brush.rs` and `brush/`: the brushes (the classic six in `brush/classic.rs`, Move in `brush/move_stroke.rs`), a stroke's path (`brush/stroke.rs`), the surface pattern (`brush/pattern.rs`), a body's symmetry (`brush/symmetry_frames.rs`). `mask.rs` and `mask/`: the mask, its stroke and Blur (`mask/stroke.rs`), masks from geometry (`mask/generate.rs`). A brush's own goes there.
- **A new brush is a mix of actions in `Compound`, not a sixth writer.** A new kind of action is a term of `Compound::run`.
- **A feature of a stamp is answered by every path in the same pull request**: honoured, or said in that table not to apply.
- **A held Smooth is finished before anything else writes the field** (`brush/door.rs`, issue 430). Who holds the scratch calls `finish_frame` first; Move and the press take the field only as a `Writable`, made by `BrushScratch::settle`, which ends the frame; the insert settles too. A frame meeting a field written since stops a debug build. A stamp that only smooths is held (`brush/reach/frame.rs`) and moves what is joined to its ball by a near way; one that does more leaves its copy to no other (issue 272).
- **Symmetry is one loop:** `Symmetry::twins()` (`brush/symmetry_frames.rs`), each place once, the stamp's own first, each with its `Flip`. A twin reads its pattern through it (`Stamp::twin`), its tip not yet (593). A press's, back to back, share no voxel (291).
- **Whether a brick can be skipped** is one verdict, `Stamped` in `brush/skip.rs`, for classic, compound and layer; a difference is a field of it. A layer whose stamps differ in size is told the widest (`Layer::up_to`). `Skipping::Off` takes every brick whole: the oracle of `brush/skip_both_ways_tests.rs`. Move (`LockedFills`), a held Smooth, the press and a layer's smoothing have their own rules; change the press's, run its ignored `every_drag_passes_over_the_bricks_it_cannot_change`.
- **Marks for the remesh follow the change, not the box.** A writer marks, for each brick, the box round the voxels it changed there (`volume/altered.rs`) and as far round it as a mesh reads (`mesh::MESH_REACH`); one that changes nothing marks and records nothing. A gesture that puts back before it lays again marks at both. The rule to test has two ends, held by `hani_core::testing::Marks` after each step: every brick drawn differently is marked, and none that reads nothing changed.
- **Strength times pressure is one rule,** `brush::gain`, held to 0..=1 (`brush/door.rs`): asked by the classic path, a brush of actions, a layer, Move, the mask, and Smooth all over at a pressure of 1. The slider's ceiling (`MAX_STRENGTH`, 0.80) is the application's, no clamp; Move's default, 1.0, is above it on purpose.
- **Move is one gesture, not stamps.** It locks the field at the press and warps that by the whole drag. One undo entry has all three grids (424). A frame lays its last drag. Paint is copied, not blended (`paint/drift.rs`). `carry_paint` ends a lock.
- **What the mask leaves free is `mask::free`:** `Freedom` (`volume.rs`) and Move's lock ask it (issue 431). Lines: at half, `masked`.
- **A stamp's side of the model** is `brush/facing.rs` and `brush/behind.rs`: paint, and the mask with *Through* off (`mask/one_side.rs`).
- **An action warps where it reads or blends toward a legal distance;** nothing amplifies a difference from a local average. A weight stays in 0..=1, a stamp moves at most `MAX_STAMP_VOXELS`, and a read past the radius is declared in `read_reach`, since a read outside the snapshot clamps silently.
- **`BrushKind::ALL` is appended to and never reordered:** the digit keys index it.
- **The paths are held equal by tests, to the bit:** `one_action_is_the_classic_brush_of_that_name` (`brush/compound.rs`) and the tests that hold the SIMD runs of `brush/runs.rs` to the per-voxel closure. A change that moves a result by one bit says so and says why.
- **Cost:** quote `what_a_stroke_costs` or `benches/budget.rs` before and after.
