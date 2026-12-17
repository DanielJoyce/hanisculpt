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

**There are five writers of the field today, and the work is toward one** (issue 439): `Brush::stamp` (the classic six), `Compound::apply` (a mix of actions, build-up on), `Compound::lay` in `brush/compound/layer.rs` (build-up off), `MoveStroke`, and `StampGesture` in `brush/stamp.rs` (a picture pressed in). The mask has `MaskStroke`. The application picks between the first three in `stamp_field` (the application's `app/studio.rs`). Each has its own copy of the arithmetic and honours a different subset of features; the table of which honours what is appendix A of issue 422.

- **Where it lives.** `brush.rs` and `brush/`: the brushes, the path of a stroke (`brush/stroke.rs`), the surface pattern (`brush/pattern.rs`), a body's symmetry (`brush/symmetry_frames.rs`). `mask.rs` and `mask/`: the mask, its stroke (`mask/stroke.rs`), masks made from the geometry (`mask/generate.rs`). What belongs to a brush goes in there, not in the crate's root.
- **A new brush is a mix of actions in `Compound`, not a sixth writer.** A new kind of action is a term of `Compound::run`.
- **A feature of a stamp is answered by every path in the same pull request**: honoured, or said to be not applicable in that table. A feature one path silently drops is the fault the maintainer saw as "inconsistencies in brush features".
- **A held Smooth is finished before anything else writes the field.** Smooth keeps up to three stamps back (`brush/reach/frame.rs`); the classic path and `Compound::apply` call `finish_frame` first, the other writers do not yet (issues 430, 272). A new writer does.
- **Symmetry is one loop.** The identity, `Symmetry::flips` and the radial copies are walked in eight places today and are to be one `Symmetry::twins()` (issue 438, which also mends the doubled twins of issue 287). Do not write a ninth. A twin carries its `Flip`, and whatever is sampled in world space for a twin (the pattern above all) goes through that flip (issue 432).
- **Whether a brick can be skipped** is `BrickVerdict` in `brush.rs`, copied three times (issue 438). Use it. `StampGesture`'s path that visits every brick (`Skipping::Off`) is kept as its tests' oracle (the field to the bit, how it is stored, the undo entry) and nothing that ships asks for it.
- **Marks for the remesh follow the box, not the change.** A writer marks, for each brick it changed, the part of its box in that brick and the voxel round it (`Volume::mark_dirty_voxel_range`), which covers every brick whose geometry, mask, paint or finish can have changed, and often more. It does not cover the crease shading, which reads two voxels past a brick's face (issue 508). So two writers that leave the same field need not mark the same bricks, and a test that says they do is stating more than the rule: the property test of issues 310 and 356 failed that way, on a stamp whose two paths had copied different boxes. The rule to test is that every brick whose mesh (`Volume::mesh_brick`) differs is marked: `hani_core::testing::assert_marked_where_drawn_differently`, which does not compare the creases.
- **Strength times pressure is clamped by one rule.** Four exist (none, none, at most 1, 0 to 1): issue 430. The slider's ceiling (`MAX_STRENGTH`, 0.80) is the application's and not a clamp; Move's default of 1.0 is above it on purpose.
- **Move is one gesture, not stamps.** It locks the field at the press and warps that copy by the whole drag at every event, so out and back returns the form. It is one undo entry that carries field, mask and paint, all three recorded (issue 424).
- **What the mask leaves free is `mask::free`:** `Freedom` (`volume.rs`) and Move's lock ask it (issue 431).
- **An action warps where it reads or blends toward a legal distance;** nothing amplifies a difference from a local average (the head of `brush.rs` says why). A weight stays in 0..=1, a stamp moves at most `MAX_STAMP_VOXELS`, and a read past the radius is declared in `read_reach`, since a read outside the snapshot clamps silently.
- **`BrushKind::ALL` is appended to and never reordered:** the digit keys index it.
- **What holds the paths equal is tests to the bit:** `one_action_is_the_classic_brush_of_that_name` (`brush/compound.rs`) and the tests that hold the SIMD runs of `brush/runs.rs` to the per-voxel closure. A change that moves a result by one bit says so and says why.
- **Cost:** quote `what_a_stroke_costs` or `benches/budget.rs` before and after.
