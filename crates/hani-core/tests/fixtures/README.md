<!-- SPDX-License-Identifier: AGPL-3.0-only -->

This directory holds the export goldens: `export-cube.stl`, `export-cube.obj`
and `export-cube.3mf`. A test that compares this build against this build
proves nothing, so the bytes an export wrote are committed and compared.

No `.hani` file is committed. Only the current layout is read (issue 436), so
every project a test reads is written by this build's writer in the test.

# Export goldens

`export-cube.stl` (684 bytes), `export-cube.obj` (717 bytes) and
`export-cube.3mf` (2806 bytes) are the three files this build writes for one
fixed mesh, under the name `HaniSculpt`. Every test that reads them lives in
`src/export/`, next to the writer it pins; the mesh and the comparison helper
live in `src/export.rs` under `mod golden`.

**Why they exist.** Each writer's `write(mesh)` is now a one-line wrapper over
`write_all(&[(name, mesh)])`, so asserting that the two agree asserts nothing:
both sides are the same code and move together. That was measured, not argued —
mutating the OBJ header comment and the STL 80-byte banner left the whole
workspace suite green. Re-running that mutation with these goldens in place
fails all three golden tests and names the first differing byte.

**The mesh is a hand-written cube**, not anything `Volume::export_mesh`
produced. The goldens pin the *writers*; a meshed sphere would turn every
surface-nets change into a golden failure and train the reader to regenerate
instead of look. Every coordinate is exactly representable as an `f32` and stays
exact through the Z-up rotation, so no golden byte depends on rounding. The
extents are 4, 3 and 5 mm and the box is off centre, so a swapped or mirrored
axis changes the bytes rather than hiding in symmetry. Its filament slots are
mixed, so the 3MF `paint_color` route and the bare `<triangle>` are both pinned.

A golden for a zip is only safe because the zip writer is ours: entries are
stored rather than deflated and every timestamp is zero, so there is no
compressor version and no clock to make `export-cube.3mf` drift.

**If a golden test fails, do not regenerate first.** These bytes moving means
the file a slicer receives has moved, which is a decision about what users get.
Answer *what moved and is that intended* before touching the file. When it is
intended:

```sh
HANI_REGENERATE_EXPORT_GOLDENS=1 cargo test -p hani-core --lib -- --ignored regenerate_the_committed_export_goldens
```

`--ignored` is a sweep rather than a per-test opt-in, so the variable is what
keeps a sweep of the instruments from rewriting the goldens from the build in
front of it, the tautology the goldens exist to remove.
