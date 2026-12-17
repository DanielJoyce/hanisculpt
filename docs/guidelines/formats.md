---
title: documents, import and export
paths:
  - crates/hani-core/src/io.rs
  - crates/hani-core/src/io/
  - crates/hani-core/tests/
  - crates/hani-app/src/files.rs
  - crates/hani-app/src/app/document_io.rs
  - crates/hani-app/src/app/autosave.rs
---
# Documents, import and export

- **One format is read: the current one** (`io/project.rs`). The maintainer, 2026-12-15: "we have no users, no customers ... totally greenfield." One container version and one field version are read; nothing converts an older layout, and no `.hani` is committed as a fixture (issue 436). An older file is `ProjectError::OlderFile`, and the status line says "made by an older build; this build cannot open it". A new stream per body bumps the field version, any other change the container version.
- **The sections are one table** (`io/project/sections.rs`), read by one loop and written by one; a new section is a row. Refused, with the file: a tag that is no row, a section twice or out of order, a length past its cap (before a byte is read), one cut short, one that does not decode.
- **The words for a refusal are the application's:** `ProjectError` has no `Display`; `app/refused_project.rs` has an arm a variant.
- **The layout,** container 5, field 2, little-endian:

  ```text
  0   magic b"HANISC\0\x01"   8 container u16 = 5   10 field u16 = 2
  12  BRICK_DIM u32 = 32        16 NARROW_BAND f32 = 3.0
  20  voxel_size f32            24 view: 9 x f32 (target xyz, distance,
                                   yaw, pitch, roll, brush radius, strength)
  60  node_count u32            64 active_index u32
  68  node_count x 40 bytes, preorder: id u32, flags u16 (1 shown,
      2 collapsed), kind u8 (0 body, 1 folder), depth u8, name [u8; 32]
  each body, in table order:
      brick_count u64, then each: coord 3 x i32, tag u8
        (0: one f32; 1: 32,768 f32)
      mask_flags u8 (1 inverted), mask_count u64, then each:
        coord 3 x i32, tag u8 (0: one u8; 1: 32,768 u8)
  sections, each at most once, in this order, to the end of the file:
      tag [u8; 8], length u64, bytes
      HANIPAIN paint/file.rs    HANILAYR paint/layer_file.rs
      HANIREFS reference.rs     HANIBOOL combine.rs
      HANISYMM brush/symmetry_frames.rs
  ```

  An empty one-body document is 125 bytes. Each section's bytes are written out at the head of its module.
- **What is saved is everything a stroke can change:** the field, the mask, the paint layers with their flags, and the state the application asks to be kept. A new per-voxel channel or per-body value is saved, loaded, carried through transforms, merge, split and undo, and exported or said not to be, in the same pull request.
- **An imported file is hostile.** `tests/hostile_meshes.rs` feeds broken and enormous input to every reader (`readers()` there): a new reader joins that list and the list of `a_test_a_format!` there, which makes its test; a check fails while the two differ. A reader returns a typed refusal; it does not panic and does not allocate what a header claims before checking it.
- **Exports are held by golden files:** `tests/export_files.rs` against `tests/fixtures/export-cube.*`. An export that changes by a byte says why in the pull request.
- **Print's filament slots are live** (`printed_slots` for 3MF, the application's `palette.rs` and `filaments.conf`), though a sculpt stores no slot: they are the nearest filament to its colour (issue 190).
- **A document is written whole and renamed into place.** Autosave too (`app/autosave.rs`).
- **The engine reads and writes bytes** (`impl Read`, `impl Write`); the file pickers, the browser's storage and the paths are the application's (`files.rs`, `web.rs`, `app/document_io.rs`). Every file dialog is in `files.rs`. A file picked to be read is picked with `files::pick` (or `pick_several`) and a `files::Readable` of its kind, which gives a name and bytes, never a path, under the kind's cap, refused before it is read, with one typed refusal, `files::Refused`, worded once; a new picker uses it (issues 433, 498). A picture is decoded by `files::decoded`, which reads its header first and refuses one that declares over 8192 pixels a side or 256 MB decoded (a decoder's working memory is not bounded by it). A file's name on a status line goes through `files::shown`, and a path through `files::shown_path`, which keeps the file's name whole and lets the start of its folders go; the welcome screen's recent column still shortens with a rule of its own (`shorten` in `app/panel.rs`), and the File menu's recent rows show the name raw (issue 498).
- **Where it lives:** `io/` in the engine: `io/project.rs`, `io/import/`, `io/export/`, and `io/voxelise.rs`, which turns a mesh that was read into a field.
- **Speed:** `benches/import.rs` for a reader, and a before and an after for anything on the save or open path of a large document.
