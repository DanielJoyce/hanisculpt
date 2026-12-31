---
title: the engine (hani-core)
paths:
  - crates/hani-core/
---
# The engine: `hani-core`

See also: brush, paint, formats.

- **The engine knows nothing of the application.** CI fails on a UI, windowing or GPU dependency. It returns typed outcomes and refusals (463).
- **It prints nothing** (532): `lib.rs` denies print macros and `dbg!` save in `#[test]` and `#[cfg(test)]` code, which `testing.rs` is not (an `expect` there). `stderr()` by hand is refused too.
- **A body is a sparse grid of bricks** (`BRICK_DIM`, 32 a side, one voxel size a body, distances clamped to `NARROW_BAND`, 3 voxels). Work follows what was touched: an edit marks its bricks and only those are remeshed, from an apron (`apron.rs`), or its edges crack. A mark reaches `mesh::MESH_REACH` past what changed (`volume/altered.rs`), paint's one (`volume/dirty.rs`); a field that goes: `mark_where_it_was`. Mesh scratch is kept (`mesh/kept.rs`).
- **A copy of a body shares its dense bricks until one is written**: field, mask and paint, all `brick::Voxels`. Write one by `make_dense` or `open`, at its first change; record one by `before_a_write`, not a clone. Each is charged in full. `to_write_aside` shares the composite too. `Brick::is_the_very`: are two one (`handed_on.rs`). A new copy or voxel loop tells `tally.rs`.
- **Ask a brick, not a voxel, which voxels matter** (667): before a loop of `sample_voxel` or `has_material_at`, `volume/near.rs` has `material_in`, `new_in_band` and `Near`, over `volume/settled.rs`; of a box, `one_end_in`. On another lattice a field goes by `rebuild.rs` (coarser: `rebuild/ends.rs`), a mask or paint by `rebuild/sides.rs`. A body made of another starts at `Volume::made_into`.
- **No move or release reads a whole grid** (`volume/kept.rs`). `solid/loose.rs` drops loose parts. Many solids join in one `Join::add_all`.
- **Every change to a body goes through the door that records it.** Field, mask and paint are written through `Volume`'s edits (`edit_voxels`, `edit_voxels_where`, `edit_voxels_leaving`, `edit_voxels_since`, `edit_voxels_by_runs`, `edit_box`; `edit_mask` and `edit_paint`, with `_where`, `_leaving`, `_bricks`), between `begin_stroke` and `end_stroke`. They take undo's snapshot and mark for the remesh. A whole brick goes in by `put_brick_recording`. All plan alike (`volume/plan.rs`): `_where` asks which bricks the edit cannot change, `_bricks` is given those to visit. A copy to read is of what is visited: `plan_edit`, `snapshot_for`. A merge's mask goes in by `union_mask_from`, a whole new one by `replace_mask`, which marks but records nothing: its caller pushes `Change::WholeMask`. A write straight into a brick records and marks nothing (424). `mask_mut_unrecorded()` is built only for tests (`test-support`), so a bare mask write ships only in `volume.rs`, `mask.rs` and their modules, the door by hand.
- **A formula is written once.** Protection is a byte against `mask::PROTECTED`; the share a voxel leaves free is `mask::free(protection)`, where a masked region ends (half) is `mask::masked`, an inverted byte is resolved by `mask::resolved`. A voxel's place in a brick is `brick::brick_index`. A vertex reads its grids by `volume/corners.rs`. Drawn is `mesh_drawn` (`signals.rs`), exported `mesh_brick`.
- **Modules on one idea live in one named for it:** `brush/`, `mask/`, `paint/`, `io/`, `cut/`, `volume/`, `mesh/`. A new one goes in its group; three in the root on one idea are one. A moved one keeps its old path by a `pub use` (470). The rest is flat (462).
- **Look for earlier generations first.** One body made into several is `cut/apart.rs`; how it is divided, its neighbours.
- **An undo entry's masks, paints and drifts are packed after it is filed**, by the frame (`undo/packing.rs`).
- **An operation that changes the document returns its undo entry** in its outcome (`MergeOutcome::entry`). If it can put another body in hand, `Entry::with_hand_from`.
- **Contracts on what an entry needs and promises** (`debug_requires`, `debug_ensures`): a radius above 0, a finite centre, a strength in its range.
- **Tests:** `hani_core::testing` has a seeded generator, `assert_same_field`, `assert_same_bits`, `same_field`, readings of a body one lookup a brick (`testing/readings.rs`), `relief_round`, and `Marks` (an edit marks what reads what it changed, no less, no more); the application's by the feature `test-support`.
- **Speed is measured.** Quote before and after from `benches/budget.rs` or `what_a_stroke_costs` (`docs/PERFORMANCE.md`). A cost operations share is mended here (`what_the_operations_count`).
