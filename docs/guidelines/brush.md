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

**There are five writers of the field today, and the work is toward one** (issue 439): `Brush::stamp` (the classic six), `Compound::apply` (a mix of actions, build-up on), `Compound::lay` in `brush/compound/layer.rs` (build-up off), `MoveStroke`, and `StampGesture` in `brush/stamp.rs` (a picture pressed in). The mask has `MaskStroke`. The application picks between the first three in `stamp_field` (`app/studio.rs`). Each has its own copy of the arithmetic and honours a different subset of features; the table of which honours what is appendix A of issue 422.

- **Where it lives.** `brush.rs` and `brush/`: the brushes (the classic six in `brush/classic.rs`, Move in `brush/move_stroke.rs`), the path of a stroke (`brush/stroke.rs`), the surface pattern (`brush/pattern.rs`), a body's symmetry (`brush/symmetry_frames.rs`). `mask.rs` and `mask/`: the mask, its stroke and Blur (`mask/stroke.rs`), masks made from the geometry (`mask/generate.rs`). What belongs to a brush goes in there, not in the crate's root.
- **A new brush is a mix of actions in `Compound`, not a sixth writer.** A new kind of action is a term of `Compound::run`.
- **A feature of a stamp is answered by every path in the same pull request**: honoured, or said to be not applicable in that table. A feature one path silently drops is the fault the maintainer saw as "inconsistencies in brush features".
- **A held Smooth is finished before anything else writes the field** (`brush/door.rs`, issue 430). Writers that hold the scratch call `finish_frame` first; Move and the press take the field only as a `Writable`, made by `BrushScratch::settle`, which ends the frame; the application's insert joins through one too. Which scratch is settled is the caller's to get right: the application passes the one it strokes with. A frame meeting a field written since stops a debug build. A stamp that smooths and does more leaves its copy to no other (issue 272).
- **Symmetry is one loop:** `Symmetry::twins()` (`brush/symmetry_frames.rs`), each place once, the stamp's own first, each with its `Flip`. Do not write another. What a twin samples in world space (the pattern) goes through that flip (issue 432).
- **Whether a brick can be skipped** is one verdict, `Stamped` in `brush/skip.rs`, for the classic, compound and layer roads; where they differ is a field of it. `Skipping::Off` takes every brick whole: the tests' oracle (`brush/skip_both_ways_tests.rs`), asked by nothing that ships. Move, a held Smooth, the press and a layer's smoothing have rules of their own.
- **Marks for the remesh follow the box, not the change.** A writer marks, for each brick it changed, the part of its box in that brick and as far round it as a mesh reads (`Volume::mark_dirty_voxel_range`), whose one home is `mesh::MESH_REACH`: the apron's halo and the crease stencil past it. That covers every brick drawn differently, and often more, so two writers that leave the same field need not mark the same bricks (a property test that said they do failed: issues 310, 356). The rule to test is that every brick drawn differently is marked: `hani_core::testing::assert_marked_where_drawn_differently`.
- **Strength times pressure is one rule,** `brush::gain`, held to 0..=1 (`brush/door.rs`): asked by the classic path, a brush of actions, a layer, Move, the mask, and Smooth all over at a pressure of 1. The slider's ceiling (`MAX_STRENGTH`, 0.80) is the application's and not a clamp; Move's default of 1.0 is above it on purpose.
- **Move is one gesture, not stamps.** It locks the field at the press and warps that copy by the whole drag at every event, so out and back returns the form. It is one undo entry, of field, mask and paint (issue 424).
- **What the mask leaves free is `mask::free`:** `Freedom` (`volume.rs`) and Move's lock ask it (issue 431).
- **An action warps where it reads or blends toward a legal distance;** nothing amplifies a difference from a local average (the head of `brush.rs` says why). A weight stays in 0..=1, a stamp moves at most `MAX_STAMP_VOXELS`, and a read past the radius is declared in `read_reach`, since a read outside the snapshot clamps silently.
- **`BrushKind::ALL` is appended to and never reordered:** the digit keys index it.
- **What holds the paths equal is tests to the bit:** `one_action_is_the_classic_brush_of_that_name` (`brush/compound.rs`) and the tests that hold the SIMD runs of `brush/runs.rs` to the per-voxel closure. A change that moves a result by one bit says so and says why.
- **Cost:** quote `what_a_stroke_costs` or `benches/budget.rs` before and after.
