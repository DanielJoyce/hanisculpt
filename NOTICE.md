<!-- SPDX-License-Identifier: AGPL-3.0-only -->

# Third-Party Notices

HaniSculpt is built on Rust crates. This file records their licensing, and
that of the typeface and the paint index it ships. The program links here from
**Help, About HaniSculpt**, beside its own licence.

**Nothing here imposes a copyleft obligation on HaniSculpt.** The project is
AGPL-3.0-only by its own choice, not because a dependency forced it. Every one
of the **245 crates** compiled into a Linux build is permissively licensed
(MIT, Apache-2.0, BSD-2/3-Clause, ISC, Zlib, 0BSD, Unlicense, CC0-1.0 or
Unicode-3.0) but one, the `contracts` macro, which is MPL-2.0 and runs only
while compiling (below). So is every one of the 208 in a Windows build,
which adds the Boost licence (`BSL-1.0`, for `clipboard-win` and
`error-code`), of the 198 in a macOS build and of the 159 in the browser's.
No crate is under the GPL, the LGPL or the EUPL alone. That is worth stating
plainly because it is unusual: it means nobody taking this code on inherits a
linking question, a written offer, or a relinking obligation from us.

The crates' own licence texts are not copied here. Most crates carry theirs in
their package, which cargo unpacks under `~/.cargo/registry/src/`, and most of
the projects named below are linked to their source.

## How this was compiled, and how to re-check it

From `cargo metadata`, filtered to `x86_64-unknown-linux-gnu`, walking the
`normal` and `build` dependency edges from the four workspace crates,
`hani-core`, `hani-gpu`, `hani-app` and `hani-evdev`, and **excluding
`dev-dependencies`**, which are used to test the software and are not
distributed in a build of it. Re-run it whenever `Cargo.lock` changes.

Counts by declared license expression, over those 245 crates (counted on
2026-12-17, when `sysinfo` joined the build, workspace crates left out),
by this line; for Windows, macOS and the browser (counted on 2026-12-30), put
`x86_64-pc-windows-msvc`, `aarch64-apple-darwin` or `wasm32-unknown-unknown` in
place of the target:

```sh
for p in hani-core hani-gpu hani-app hani-evdev; do cargo tree -q -p $p -e normal,build --target x86_64-unknown-linux-gnu --prefix none -f '{p}|{l}'; done | grep -v ' (/' | sed 's/ (\*)$//' | sort -u | cut -d'|' -f2 | sort | uniq -c | sort -rn
```

| Crates | Expression |
| ---: | --- |
| 109 | `MIT OR Apache-2.0` |
| 67 | `MIT` |
| 12 | `Apache-2.0 OR MIT` |
| 9 | `Apache-2.0` |
| 8 | `MIT/Apache-2.0` |
| 8 | `MIT OR Apache-2.0 OR Zlib` |
| 4 | `Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT` |
| 3 | `Zlib OR Apache-2.0 OR MIT` |
| 3 | `Zlib` |
| 3 | `BSD-2-Clause` |
| 2 | `Unlicense OR MIT` |
| 2 | `ISC` |
| 2 | `BSD-3-Clause OR Apache-2.0` |
| 2 | `BSD-3-Clause` |
| 2 | `BSD-2-Clause OR Apache-2.0 OR MIT` |
| 2 | `Apache-2.0/MIT` |
| 1 each | `MPL-2.0`, `MIT OR Zlib OR Apache-2.0`, `CC0-1.0`, `Apache-2.0 OR GPL-2.0-only`, `Apache-2.0 AND MIT`, `0BSD OR MIT OR Apache-2.0`, `(MIT OR Apache-2.0) AND Unicode-3.0` |

## The one line that mentions the GPL, and why it is not a problem

**`self_cell` 1.3.0**, `Apache-2.0 OR GPL-2.0-only`,
<https://github.com/Voultapher/self_cell>. This is a *disjunction*: a
downstream user picks one. **HaniSculpt takes it under Apache-2.0**, so no
GPL-2.0 term applies to this project or to anything built from it. It is
recorded here rather than left for someone to find in a license scan and worry
about. It arrives transitively through the text stack (`iced` → `iced_wgpu` →
`cryoglyph` → `cosmic-text` → `self_cell`), not by direct choice.

**`contracts`** 0.6 (MPL-2.0, <https://gitlab.com/karroffel/contracts>) is
the one crate under a weak copyleft. It is a procedural macro: it runs inside
the compiler, writes the `debug_requires` and `debug_ensures` checks into this
project's own functions, and is not itself linked into the program. MPL-2.0 is
a per-file licence, its obligations attach to its own source files, and those
are neither modified nor distributed here. Earlier counts in this file left it
out because they walked only the crates linked into the binary.

Two other expressions are conjunctions rather than choices, so *both* terms
apply and both are permissive: **`dpi`** (`Apache-2.0 AND MIT`) and
**`unicode-ident`** (`(MIT OR Apache-2.0) AND Unicode-3.0`).

## The dependencies that carry the project

Direct dependencies of the workspace, and the few transitive ones large enough
to be worth naming:

### Interface and rendering

- **iced** and **iced_wgpu** 0.14, MIT,
  <https://github.com/iced-rs/iced>. The application shell and the `shader`
  widget the viewport is drawn into.
- **wgpu** 27 and **naga**, MIT OR Apache-2.0,
  <https://github.com/gfx-rs/wgpu>. Vulkan is the backend in practice.
- **winit**, Apache-2.0, <https://github.com/rust-windowing/winit>. Reached
  through iced; the application does not use it directly.
- **cosmic-text**, MIT OR Apache-2.0,
  <https://github.com/pop-os/cosmic-text>. Text shaping, via iced.
- **tiny-skia** and **tiny-skia-path**, BSD-3-Clause,
  <https://github.com/RazrFalcon/tiny-skia>. On Linux only, where winit's
  Wayland window decorations (`sctk-adwaita`) are drawn with it. iced's own
  software renderer is no longer built.
- **miniz_oxide**, MIT OR Zlib OR Apache-2.0,
  <https://github.com/Frommi/miniz_oxide>. Inflating the ZIP blocks of an
  OpenEXR picture, the file a vector displacement map comes in. The OpenEXR
  reader itself is this project's own (`hani-app/src/openexr.rs`) since
  2026-11-27. **exr** and **lebe** (BSD-3-Clause,
  <https://github.com/johannesvollmer/exrs>) are now a `dev-dependency` only:
  the reader's tests read what exr writes.
- **arboard**, MIT OR Apache-2.0, <https://github.com/1Password/arboard>.
  The clipboard, for the snip's picture and the report's text; it brings the
  `image` crate's PNG path and `moxcms` and `pxfm` (BSD-3-Clause OR
  Apache-2.0).
- **bytemuck**, Zlib OR Apache-2.0 OR MIT,
  <https://github.com/Lokathor/bytemuck>. Taken under Apache-2.0. Getting Rust
  structs safely to the GPU as bytes.
- **glam**, MIT OR Apache-2.0, <https://github.com/bitshifter/glam-rs>.
  Vectors and matrices.

### Engine

- **fast-surface-nets**, MIT OR Apache-2.0,
  <https://github.com/bonsairobo/fast-surface-nets-rs>. **No longer in a
  build**, since 2026-11-24: it was the isosurface extraction each brick's
  mesh came out of, and is now a `dev-dependency`, what this project's own
  mesher (`hani-core/src/mesh/nets.rs`) is tested against bit for bit. Its
  method and its arithmetic are what that mesher follows, which is why it is
  still named here. It took `ndshape` and a second copy of `glam` out of the
  build with it, which took the count of that day from 312 to 309.
- **rayon**, MIT OR Apache-2.0, <https://github.com/rayon-rs/rayon>. The
  parallel path in `edit_voxels`.
- **rustc-hash**, Apache-2.0 OR MIT,
  <https://github.com/rust-lang/rustc-hash>. The sparse brick map's hasher.

### Files

- **roxmltree** 0.20, MIT OR Apache-2.0,
  <https://github.com/RazrFalcon/roxmltree>. 3MF is XML.
- **yazi** 0.2.1, Apache-2.0 OR MIT, <https://github.com/dfrg/yazi>. Raw
  DEFLATE; a 3MF is a ZIP and the ZIP container is read by hand.
- **serde_json**, MIT OR Apache-2.0, <https://github.com/serde-rs/json>.
- **rfd** 0.17.2, MIT, <https://github.com/PolyMeilex/rfd>. Native file
  dialogs. The version is pinned for dependency cost, not compatibility.

### Devices

- **hani-evdev**, this project's own (`crates/hani-evdev`), over **libc**
  (MIT OR Apache-2.0, <https://github.com/rust-lang/libc>). Stylus pressure
  and tilt, and the SpaceMouse, read below the display server. It replaced
  the `evdev` crate (Apache-2.0 OR MIT, <https://github.com/cmr/evdev>) on
  2026-11-27, and keeps its names for what it covers.
- **octotablet** (MIT, <https://github.com/Fuzzyzilla/octotablet>), at
  commit `1b0a14e`. The pen from the compositor under Wayland: position,
  pressure, tilt, which end and which button, over the tablet protocol. With
  it **enum_dispatch** (MIT OR Apache-2.0), **strum** and **strum_macros**
  (MIT), **heck** and **rustversion** (MIT OR Apache-2.0).

### Network

There is no TLS library in the application. The updater fetches over HTTPS
with the system's own `curl`, run as a program; the printer is spoken to over
plain HTTP on the local network with the standard library; a bug report is a
link opened in the browser. `ureq`, `rustls`, `rustls-webpki` and
`webpki-roots` left the build on 2026-11-27.

- **hmac-sha256**, ISC, <https://github.com/jedisct1/rust-hmac-sha256>.
  The one SHA-256 of the application (`src/sha256.rs`), in every build: the
  check of a downloaded update's payload, and the name of an item of the
  library. `ring`, which did the first on the desktop, and the `untrusted`
  it brought left the build on 2026-12-16.
- **minisign-verify**, MIT, <https://github.com/jedisct1/rust-minisign-verify>.
  The check of a downloaded update's signature, off `wasm32` only.

### Logging

- **log** and **env_logger**, MIT OR Apache-2.0, <https://github.com/rust-lang/log>
  and <https://github.com/rust-cli/env_logger>.
- **pollster**, Apache-2.0/MIT, <https://github.com/zesterer/pollster>.

## Assets

**Two things here are third-party: the typeface and the paint index**, both
below. Every image and mark in this repository was made for it, and there are
no third-party icons, textures or sample models to attribute.

- `docs/images/*.jpg`: screenshots of the application, taken from it.
- Haniko, HaniSculpt's mascot, in `assets/brand/haniko/`: the badge, the
  mascot and the lockup, given by the maintainer, and the PNGs
  `scripts/brand-assets.py` makes from them. See `docs/HANIKO.md`.
- `assets/icons/*.svg`: the user-interface icon set, **generated** from
  `crates/hani-app/src/icon.rs`, which is where the drawings live. Original
  work, drawn for this project. They follow the same house style as SindriCAD's
  icons (a 24 by 24 grid, 1.6 stroke, round caps, `currentColor` throughout),
  because that is the same author's set too; no third-party icon library is
  used, vendored or traced.

**The typeface is Inter.** Three faces of Inter 4.0 (Regular, SemiBold and
Italic), from <https://github.com/rsms/inter>, are compiled into the program.
Copyright 2016-2023 The Inter Project Authors, under the SIL Open Font License
1.1, whose text is beside them as `assets/fonts/OFL.txt`.

The clay matcap the model is shaded with is *generated in code*
(`hani-gpu/src/matcap.rs`) rather than shipped, which keeps the largest asset
the application needs out of the repository entirely. That was the reasoning
before any of the above existed, and it still holds for anything the renderer
consumes.

**The paint index is third-party data.** `assets/paints/index.tsv` is
generated from the tables of
[miniature-paints](https://github.com/Arcturus5404/miniature-paints),
copyright 2022 Rick Fleuren, under the MIT licence, whose text is beside
it as `assets/paints/LICENSE-miniature-paints`. The kinds in it are this
project's own (`scripts/paint_index.py`). The paint names and brands are
the makers' trademarks, used to name their products.
