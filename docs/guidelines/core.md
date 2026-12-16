---
title: the engine (hani-core)
paths:
  - crates/hani-core/
---
# The engine: `hani-core`

What holds for every file of the engine. The brushes and the paint have guides of their own beside this one.

- **The engine knows nothing of the application.** No UI, windowing or GPU dependency: CI's step "Engine has no UI dependencies" fails on one. It returns typed outcomes and typed refusals; the words a status line says are made in the application. (There are 114 `format!` calls outside tests that break this today, issue 463: new code returns an enum.)
- **Every change to a body goes through the door that records it.** The field, the mask and the paint are written through `Volume`'s edit functions (`edit_voxels`, `edit_voxels_where`, `edit_voxels_leaving`, `edit_voxels_by_runs`, `edit_box`, `edit_mask`, `edit_paint`, `edit_paint_over`), between `begin_stroke` and `end_stroke`. They take the snapshot undo restores from and mark the bricks for the remesh. A write through `mask_mut()` or into a brick does neither: issue 424 is a Move that carried the mask that way, so an undo left it moved.
- **A formula is written once.** Protection is a byte against `mask::PROTECTED`; the free share of a voxel is `1 - protection / PROTECTED`, which is written out in twelve places and is to be `mask::free` (issue 431): use it once it is there, and do not write a thirteenth. A voxel's place in a brick is `brick::brick_index`.
- **Look for the idea's earlier generations before adding a module.** `lib.rs` is one flat list in which several ideas sit two or three times: clip, sweep, sever, split, part and solid all cut; merge and combine both join; "replace one body with two" is written in `part.rs`, `sever.rs` and `split.rs` (issues 191, 462). Extend the one that is nearest and say in the pull request why it could not be shared.
- **An operation that changes the document returns its undo entry** in its outcome, as `MergeOutcome`, `PartOutcome`, `SeverOutcome` and `SplitOutcome` do (`entry`). The application does not build `Change` lists for an operation of the engine.
- **Contracts on what an entry needs and promises** (`debug_requires`, `debug_ensures` of the `contracts` crate): a radius above nothing, a finite centre, a strength in its range. They are live in the dev profile, which is the one the tests of this crate run in.
- **Nothing older than the current format is read.** The maintainer, 2026-12-15: "we have no users, no customers ... totally greenfield." A format changes by changing it, with no reader of the old one (issue 436).
- **Tests:** `hani_core::testing` has a seeded generator and `assert_same_field` and `assert_same_bits`, which compare a brick at a time. A fixture is as small as the rule allows and a costly one is built once and cloned.
- **Speed is measured.** A change made for speed, or one that could cost it, quotes a before and an after from `benches/budget.rs` or `what_a_stroke_costs`, with what machine (issue 62, `docs/PERFORMANCE.md`).
