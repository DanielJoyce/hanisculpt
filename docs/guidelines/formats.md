---
title: documents, import and export
paths:
  - crates/hani-core/src/io.rs
  - crates/hani-core/src/io/
  - crates/hani-core/src/brick/
  - crates/hani-core/tests/
  - crates/hani-app/src/files.rs
  - crates/hani-app/src/app/document_io.rs
  - crates/hani-app/src/app/autosave.rs
  - crates/hani-app/src/app/saving.rs
  - crates/hani-app/src/app/writer.rs
  - crates/hani-app/src/app/net.rs
---
# Documents, import and export

- **One format is read: the current one** (`io/project.rs`). The maintainer, 2026-12-15: "we have no users, no customers ... totally greenfield." One container version and one field version are read; nothing converts an older layout, and no `.hani` is committed as a fixture (issue 436). An older file is `ProjectError::OlderFile`. `ProjectError` has no `Display`: its words are the application's, an arm a variant in `app/refused_project.rs`. A new stream per body bumps the field version, any other change the container version.
- **The sections are one table** (`io/project/sections.rs`), read by one loop, written by one; a new section is a row. Refused, with the file: a tag that is no row, a section twice or out of order, a length past its cap (before a byte is read), one cut short, one that does not decode, one past the memory ceiling (`io/project/charge.rs`).
- **The layout,** container 5, field 3, little-endian:

  ```text
  0   magic b"HANISC\0\x01"   8 container u16 = 5   10 field u16 = 3
  12  BRICK_DIM u32 = 32        16 NARROW_BAND f32 = 3.0
  20  voxel_size f32            24 view: 9 x f32 (target xyz, distance,
                                   yaw, pitch, roll, brush radius, strength)
  60  node_count u32            64 active_index u32
  68  node_count x 40 bytes, preorder: id u32, flags u16 (1 shown,
      2 collapsed), kind u8 (0 body, 1 folder), depth u8, name [u8; 32]
  each body, in table order:
      brick_count u64, then each: coord 3 x i32, tag u8
        (0: one f32; 1: packed, brick/lines.rs; 2: 32,768 f32)
      mask_flags u8 (1 inverted), mask_count u64, then each:
        coord 3 x i32, tag u8
        (0: one u8; 1: packed, brick/runs.rs; 2: 32,768 u8)
  sections, each at most once, in this order, to the file's end:
      tag [u8; 8], length u64, bytes
      HANIPAIN paint/file.rs    HANILAYR paint/layer_file.rs
      HANIREFS reference.rs     HANIBOOL combine.rs
      HANISYMM brush/symmetry_frames.rs
  ```

  An empty one-body document is 125 bytes. Each section's bytes are set out at its module's head.
- **A brick at rest has one form** (`brick/stored.rs`, issue 674), in the file, the autosave and undo: `Stored`, one value, packed or whole, whichever is smallest. The distances pack by the line, a mask and a paint as runs. It is to the bit, for any bits. A new channel implements `Block` and `Packs`; it writes no coding of its own. A reader of a packed form checks every length before it sets anything aside, and refuses one that is not smaller than the brick.
- **What is saved is everything a stroke can change:** the field, the mask, the paint layers with their flags, and the state the application asks to be kept. A new per-voxel channel or per-body value is saved, loaded, carried through transforms, merge, split and undo, and exported or said not to be, in the same pull request.
- **An imported file is hostile.** `tests/hostile_meshes.rs` feeds broken and enormous input to every reader (`readers()` there): a new reader joins that list and the list of `a_test_a_format!` there, which makes its test; a check fails while the two differ. A reader returns a typed refusal, does not panic, and allocates nothing a header claims before checking it.
- **Exports are held by golden files:** `tests/export_files.rs` against `tests/fixtures/export-cube.*`. An export that changes by a byte says why in the pull request.
- **Print's filament slots are live** (`printed_slots` for 3MF, the application's `palette.rs` and `filaments.conf`), though a sculpt stores no slot: they are the nearest filament to its colour (issue 190).
- **A document is written whole and renamed into place** by `files::Replacement`, off the drawing thread, from a copy of it, read back first (`Writing`, `app/writer.rs`): a save (`app/saving.rs`) and the autosave.
- **The engine reads and writes bytes**; the file pickers, the browser's storage and the paths are the application's (`files.rs`, `web.rs`, `app/document_io.rs`). Every file dialog is in `files.rs`. A file picked to be read is picked with `files::pick` (or `pick_several`) and a `files::Readable` of its kind, which gives a name and bytes, never a path, under the kind's cap, refused before it is read, with one typed refusal, `files::Refused`, worded once (issues 433, 498). A picture is decoded by `files::decoded`, which reads its header and refuses one over 8192 pixels a side or 256 MB decoded (a decoder's working memory is not bounded by it). A file's name on a status line goes through `files::shown`, and a path through `files::shown_path` (the name whole, the start of its folders let go); the welcome screen's (`shorten`, `app/panel.rs`) and the File menu's recent rows do not yet (issue 498).
- **Where it lives:** `io/` in the engine: `io/project.rs`, `io/import/`, `io/export/`, and `io/voxelise.rs` (a mesh read into a field); how a brick packs, in `brick/`.
- **Speed:** `benches/import.rs` for a reader, and a before and an after for anything on the save or open path of a large document.
