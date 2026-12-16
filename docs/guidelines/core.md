---
title: the engine (hani-core)
paths:
  - crates/hani-core/
---
# The engine: `hani-core`

What holds for every file of the engine. The brushes and the paint have guides of their own beside this one.

- **The engine knows nothing of the application.** No UI, windowing or GPU dependency: CI's step "Engine has no UI dependencies" fails on one. It returns typed outcomes and typed refusals; the words a status line says are made in the application. (There are 114 `format!` calls outside tests that break this today, issue 463: new code returns an enum.)
- **Every change to a body goes through the door that records it.** The field, the mask and the paint are written through `Volume`'s edit functions (`edit_voxels`, `edit_voxels_where`, `edit_voxels_leaving`, `edit_voxels_by_runs`, `edit_box`, `edit_mask`, `edit_paint`, `edit_paint_over`), between `begin_stroke` and `end_stroke`. They take the snapshot undo restores from and mark the bricks for the remesh. A whole new mask goes in by `replace_mask`, a merge's by `union_mask_from`. A write straight into a brick records nothing and marks nothing: issue 424 was a Move and a merge that wrote the mask bare, so an undo left it moved. `mask_mut()` is built only for tests (`test-support`), so a bare mask write in shipped code does not compile.
- **A formula is written once.** Protection is a byte against `mask::PROTECTED`; the free share of a voxel is `1 - protection / PROTECTED`, which is written out in twelve places and is to be `mask::free` (issue 431): use it once it is there, and do not write a thirteenth. A voxel's place in a brick is `brick::brick_index`.
- **Modules that share an idea live in one module named for it:** `brush/`, `mask/`, `paint/`, `io/` (the project file, import, export), `cut/` (clip, sweep, sever, split, part), `volume/`, `mesh/`. A new module goes in its group, and three in the root that share an idea are a group not yet made. A module that moved keeps its old path for now through a `pub use` in `lib.rs` (issue 470 takes those out): write the new path. The rest of `lib.rs` is still a flat list (issue 462): merge and combine both join, and `solid` cuts too.
- **Look for the idea's earlier generations before adding to it.** "Replace one body with two" is written in `cut/part.rs`, `cut/sever.rs` and `cut/split.rs` (issue 191). Extend the one that is nearest and say in the pull request why it could not be shared.
- **An operation that changes the document returns its undo entry** in its outcome, as `MergeOutcome`, `PartOutcome`, `SeverOutcome` and `SplitOutcome` do (`entry`). The application does not build `Change` lists for an operation of the engine.
- **Contracts on what an entry needs and promises** (`debug_requires`, `debug_ensures` of the `contracts` crate): a radius above nothing, a finite centre, a strength in its range. They are live in the dev profile, which is the one the tests of this crate run in.
- **Nothing older than the current format is read.** The maintainer, 2026-12-15: "we have no users, no customers ... totally greenfield." A format changes by changing it, with no reader of the old one (issue 436).
- **Tests:** `hani_core::testing` has a seeded generator and `assert_same_field`, `assert_same_bits` and `same_field`, which compare a brick at a time; the application's tests reach it through the `test-support` feature. A fixture is as small as the rule allows and a costly one is built once and cloned.
- **Speed is measured.** A change made for speed, or one that could cost it, quotes a before and an after from `benches/budget.rs` or `what_a_stroke_costs`, with what machine (issue 62, `docs/PERFORMANCE.md`).
