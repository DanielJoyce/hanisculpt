---
title: documents, import and export
paths:
  - crates/hani-core/src/io.rs
  - crates/hani-core/src/io/
  - crates/hani-core/src/brick/
  - crates/hani-core/tests/
  - crates/hani-app/src/files.rs
  - crates/hani-app/src/app/document_io.rs
  - crates/hani-app/src/app/exporting.rs
  - crates/hani-app/src/app/export_panels.rs
  - crates/hani-app/src/app/autosave.rs
  - crates/hani-app/src/app/saving.rs
  - crates/hani-app/src/app/writer.rs
  - crates/hani-app/src/app/net.rs
---
# Documents, import and export

- **One format is read: the current one** (`io/project.rs`). Nothing converts an older one (`ProjectError::OlderFile`), and no `.hani` is a fixture. The words of `ProjectError` and `ImportError`: `app/refused_project.rs`, `refused_mesh.rs`. A new stream per body bumps the field version, any other change the container's; not a value no build wrote before.
- **The sections are one table** (`io/project/sections.rs`), read by one loop, written by one; a new section is a row. Refused, with the file: a tag that is no row, a section twice or out of order, a length past its cap, or for paint and layers past what the ceiling has left (before a byte is read), cut short, one that does not decode, or past the memory ceiling.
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
        (flags 1 shown 2 locked 4 metal 8 chrome 16 decal; a varnish:
        code | second << 4, u16 gathered or fine coverage, coverage)
      HANIREFS reference.rs     HANIBOOL combine.rs
      HANISYMM brush/symmetry_frames.rs
  ```

  Each section's bytes: at its module's head.
- **A brick at rest has one form,** in the file and in undo: `Stored` (`brick/stored.rs`), one value, packed or whole, the smallest, to the bit. A new channel implements `Block` and `Packs`.
- **What is saved is everything a stroke can change:** the field, the mask, the paint layers with their flags, and the state the application asks to be kept. A new per-voxel channel or per-body value is saved, loaded, carried through transforms, merge, split and undo, and exported or said not to be, in one pull request.
- **An imported file is hostile.** `tests/hostile_meshes.rs` feeds broken input to each (`readers()`): a new one joins it and `a_test_a_format!`; a check fails where they differ. A reader returns a typed refusal, never panics, and checks what a header claims before allocating it.
- **An export is of the press,** from a copy (`app/exporting.rs`); none in place before all are written, a failure names its file. `io/export/obj.rs` writes every OBJ. Golden files hold it (`tests/export_files.rs`).
- **Print's filament slots are live** (`printed_slots` for 3MF, `palette.rs`): each is the nearest filament to its colour.
- **One limit, the bytes** (`io/project/charge.rs`), none on the count of bricks. Every project read whole, and mesh import, is held to `Hani::read_room` (`app/read_room.rs`): the ceiling, and what the machine spares, never under 1 GiB. A crash net so refused is offered again. A count the file has not the bytes for is damage (`Source::could_hold`), so a reader gives the length. Bricks are read off the stream (`io/project/piece.rs`).
- **A document is written whole and renamed into place** by `files::Replacement`, off the drawing thread, from a copy, read back first (`Writing`, `app/writer.rs`): a save (`app/saving.rs`) and the autosave. A writer that may come late has a `Turn` (`in_turn`) and ends with `finish_in_turn`: it gives way (`Finished::Overtaken`) to one asked for later.
- **The engine reads and writes bytes**; pickers, paths and the browser's storage are the application's (`web.rs`, `app/document_io.rs`), every file dialog in `files.rs`. A file is picked with `files::pick` (or `pick_several`) and a `files::Readable` of its kind, which gives a name and bytes, no path, under its cap, or a `files::Refused`. Pictures: `files::decoded`. On a status line: `files::shown` or `shown_within`, for a path `shown_path` or `shown_path_within`.
- **Speed:** `benches/import.rs` for a reader, before and after for a large save or open.
