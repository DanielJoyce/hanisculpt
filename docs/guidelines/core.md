---
title: the engine (hani-core)
paths:
  - crates/hani-core/
---
# The engine: `hani-core`

Brushes and paint have their own guides.

- **The engine knows nothing of the application.** CI fails on a UI, windowing or GPU dependency. It returns typed outcomes and refusals; status lines are the application's. (114 `format!` calls break this: issue 463.)
- **It prints nothing** (issue 532): `lib.rs` denies print macros and `dbg!` save in `#[test]` and `#[cfg(test)]` code, which `testing.rs` is not (a print there takes a reasoned `expect`). A hand write to `stderr()` is unseen by the lint; refused too.
- **A body is a sparse grid of bricks** (`BRICK_DIM`, 32 voxels a side, one voxel size a body, the distance clamped to `NARROW_BAND`, 3 voxels). Work is in proportion to what was touched: an edit marks its bricks and only those are remeshed, each from its apron (`apron.rs`), never from its own voxels alone, or its edges crack. Every mark reaches `mesh::MESH_REACH` past a change, through `mesh::bricks_reached`. A thread keeps its mesh scratch (`mesh/kept.rs`).
- **A copy of a body shares its dense bricks until one is written** (issue 649). Write one by `Brick::make_dense`, once a brick, never a voxel; record one by `Brick::before_a_write`, not a clone. Each holder is charged in full. Paint and mask are copied whole. A new copy or voxel loop tells `tally.rs`, which counts it in tests.
- **Ask a brick, not a voxel, which voxels matter** (issue 667): before a loop of `sample_voxel` or `has_material_at`, `volume/near.rs` has `material_in`, `new_in_band` and `Near`, over `volume/settled.rs`; of a box, `one_end_in`. Made anew on another lattice, a field goes by `rebuild.rs`, mask and paint by `rebuild/sides.rs`.
- **Every change to a body goes through the door that records it.** Field, mask and paint are written through `Volume`'s edits (`edit_voxels`, `edit_voxels_where`, `edit_voxels_leaving`, `edit_voxels_since` (reads the body as before the stroke), `edit_voxels_by_runs`, `edit_box`; `edit_mask` and `edit_paint`, each with a `_where` and a `_bricks`), between `begin_stroke` and `end_stroke`. They take undo's snapshot and mark for the remesh. All plan alike (`volume/plan.rs`): `_where` asks which bricks the edit cannot change, `_bricks` is given those to visit. A merge's mask goes in by `union_mask_from`, a whole new one by `replace_mask`, which marks but records nothing: its caller pushes `Change::WholeMask`. A write straight into a brick records and marks nothing (issue 424). `mask_mut()` is built only for tests (`test-support`), so a bare mask write in shipped code compiles only in `volume.rs`, `mask.rs` and their modules: there the door is by hand.
- **A formula is written once.** Protection is a byte against `mask::PROTECTED`; the share a voxel leaves free is `mask::free(protection)`, where a masked region ends (half) is `mask::masked`, and an inverted mask's byte becomes protection by `mask::resolved` (issue 431). A voxel's place in a brick is `brick::brick_index`.
- **Modules that share an idea live in one module named for it:** `brush/`, `mask/`, `paint/`, `io/`, `cut/`, `volume/`, `mesh/`. A new module goes in its group; three in the root on one idea are a group not yet made. A moved module keeps its old path by a `pub use` in `lib.rs` until issue 470: write the new one. The rest is a flat list (issue 462).
- **Look for the idea's earlier generations before adding to it.** "Replace one body with two" is written in `cut/part.rs`, `cut/sever.rs` and `cut/split.rs` (issue 191). Extend the nearest.
- **An operation that changes the document returns its undo entry** in its outcome, as `MergeOutcome` does (`entry`). The application builds no `Change` list for it.
- **Contracts on what an entry needs and promises** (`debug_requires`, `debug_ensures`): a radius above nothing, a finite centre, a strength in its range.
- **Nothing older than the current format is read.** A format changes with no reader of the old one (issue 436).
- **Tests:** `hani_core::testing` has a seeded generator, `assert_same_field`, `assert_same_bits`, `same_field`, readings of a whole body one lookup a brick (`testing/readings.rs`), and `meshes` and `assert_marked_where_drawn_differently` (an edit marks all it left drawn differently); the application's tests reach it through the `test-support` feature.
- **Speed is measured.** A change that could alter it quotes before and after from `benches/budget.rs` or `what_a_stroke_costs` (`docs/PERFORMANCE.md`). A cost operations share is mended here (`what_the_operations_count`).
