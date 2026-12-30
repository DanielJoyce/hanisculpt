<!-- SPDX-License-Identifier: AGPL-3.0-only -->

# The library

Asked for by the maintainer on 2026-11-28: *"We need a bitmap/vector
displacement/insert brush librar(ies) that is shared by all sorts of
brushes ( where it makes sense ). The current bitmaps become part of the
library. We could store hashes for easy de-duping."* Of the hash: *"See
what hash crate may already be pulled in by deps and use if applicable
otherwise whatever works."* Tracked in
[DanielJoyce/hanisculpt#215](https://github.com/DanielJoyce/hanisculpt/issues/215),
which holds the design and the order of the stages.

## Where it stands

| Stage | State |
|---|---|
| 1. The library, with the brush pictures and the maps moved into it | **Done**, 2026-11-28 |
| 2. Decals moved in (after #216) | Not started |
| 3. One picker, in place of the three | Not started |
| 4. Brush files naming an item by name and hash | Not started |
| 5. Shapes for insert brushes | **Done**, 2026-11-28, with issue 218 (below) |
| 6. The sponge and the drybrush taking a height | Not started |

## Stage 1: the library

`crates/hani-app/src/app/library.rs`, with `library/index.rs`, `library/moving.rs` and `library/tests.rs`.

**An item is its bytes.** Each is one file, called by the SHA-256 of its
bytes, with a line in an index giving it a name, its kind and its tags.
Bytes the library already has, taken in again under any name, are the item
they were: nothing more is kept but the name, and what was taken in says
which item it was. The name is a label and can change; every name an item
has had still finds it.

**Kinds**: *height* (a greyscale picture: a stamp, a tip), *vector* (a
vector displacement map), *colour* and *shape*. Only the first two are
filled by this stage; the other two are in the format from the start.
Names are one to a kind, as they were when each kind had a folder: a
picture and a map may both be called `Ear`.

**What comes with the application** (the six pictures, the three maps) is
in the library too, under its fixed names: `library::built_in(kind, name)`
finds it, and a name of one of them, in any capitals, is refused for taking
in, for renaming either way and for removing. `picture`, which a brush
file uses for "the picture in hand", is refused as a height's name, as it
was. They are worked out, not kept, so they have no file and no line.

### On disk

Under the data directory (`~/.local/share/hanisculpt` on Linux):

```text
library/
  index.conf       what each item is called, its kind and its tags
  taken-in.conf    which files of the folders used before were taken in
  items/
    9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08.png
    5ba93c9db0cff93f52b521d7420e43f6eda2784f6c9a2d0bd1e8f9b25b1bc2ae.exr
```

`index.conf` is the `key = value` lines every other file of the
application is (`crate::paths::entries`), a format number at the top, then
one block an item from its `item` line to the next:

```text
# HaniSculpt's library: the pictures and maps brushes take, each kept
# in `items` under the SHA-256 of its bytes. One block an item, from
# its `item` line to the next. It may be mended by hand.
format = 1

item = 9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08
kind = height
name = Brick
also = Brick copy
tags = stone, wall
extension = png

item = 5ba93c9db0cff93f52b521d7420e43f6eda2784f6c9a2d0bd1e8f9b25b1bc2ae
kind = vector
name = Ear
also = Ear twin
extension = exr
```

- `item` is the hash, 64 lowercase hexadecimal digits (capitals are read).
- `name` is the label the item is listed under; each `also` is another
  name that finds it.
- `tags`, separated by commas: room for them. Nothing sets them yet.
- `extension` is what its file ends in after the hash.
- A key this build does not know is kept where it was, at the top or in
  its block, and written back. A block whose kind this build does not
  know, or that it cannot read, is kept whole and written back as it was,
  and its file is left alone. A format higher than this build's means a
  later build wrote it: it is read and not written over.

`taken-in.conf` has a line for each file of the folders used before that
has been looked at: its folder, its size, when it was changed in
nanoseconds, the item it became (`-` for one passed over) and its name:

```text
format = 1
brush-pictures = 2048 1764331200123456789 9f86d081...0a08 Brick copy.png
brush-pictures = 2048 1764331200123456789 9f86d081...0a08 Brick.png
maps = 12987 1764331200987654321 - Horn.exr
```

### Taking in, renaming, removing

- **Taking in** bytes under a name: refused if the name is a built-in's.
  New bytes are a new item; bytes the library has are that item, and the
  name finds it too, listed still under the name it had. A name another
  item of the kind had is this one's now, as a file of that name was
  replaced when each kind had a folder; an item left with no name by that
  goes, and its file.
- **Renaming** makes the new name the label and keeps the old one finding
  the item, so a brush that named it still does. A name another item has
  is refused.
- **Removing** takes out the item, all its names and its file.

Rename and remove are there for the one picker (stage 3) and are not
reached from the interface yet.

Every change re-reads the index before it writes it, so two windows of
the application open at once lose nothing of each other's but what they
did in the same moment (`two_libraries_on_one_directory_keep_both`). A
file is written beside where it goes and renamed into place; an item's
file is written before the index names it and taken away after the index
has stopped naming it. So an interruption leaves at most a file nothing
names, never a name with no file, and opening the library sweeps such a
file away once it is an hour old (an hour, so that it is not one another
window is half way through keeping). Only files of the library's own
spelling in `items` are ever swept.

### The hash

SHA-256, so that the same bytes have the same name on every machine and in
every build: `crates/hani-app/src/sha256.rs`, the one SHA-256 of the
application, which the updater's check of a payload uses as well. It is
`hmac-sha256` 1.1.15 in every build, one crate with no dependencies
(`docs/DEPENDENCIES.md`). The tests hold it to the published SHA-256 of
the empty input, of FIPS 180-2's two examples and of a million `a`, and
hold hashing in pieces to hashing whole on any bytes.

### The move from the folders used before

On each start, and when brushes are read again, what is new in
`brush-pictures/` and `maps/` of the data directory is taken into the
library (`library/moving.rs`):

- **Nothing of the user's is deleted or moved.** The folders are only
  read, and left as they are.
- Each file is taken in under the name a brush file found it by: its
  file's name without the extension. Two files of the same bytes are one
  item, and both names find it, so every `stamp:<name>`, `tip:<name>` and
  `map:<name>` a brush already says goes on finding its item.
- Of two files with one name the one the store read is taken: of
  `Brick.png` and `Brick.jpg` the PNG; for a map, `<name>.exr` exactly. A
  file no brush could have found by its name (one beaten to it, one with
  the name of a picture that comes with the application, one too big) is
  passed over and noted with a `-`.
- A file the note has, its size and time unchanged, is not read again: a
  start after the first costs a look at each file and nothing more. A file
  new or changed is taken in then, so a picture somebody was handed with a
  brush and put in the old folder the old way is still picked up.
- A name taken in by hand since is not taken back by an old file of that
  name that has not changed.
- Safe to run twice (nothing to do the second time) and safe to be
  interrupted: the index is written once at the end, then the note; the
  files kept before an interruption are found and kept as they are the
  next time, which ends where one move would have
  (`a_move_interrupted_between_two_files_ends_as_one_would`).

Nothing is decoded during the move: a picture or a map is read when it is
first wanted, as it was, so a broken file is said then, as it was.

### In a browser, and in the tests

There is no directory: the library is held for the session, the bytes of
what is taken in held with it. A map can now be taken in in a browser for
the session too, which before it could not ("there is nowhere to keep a
map").

The tests use a library held for the session as well. Only
`library::open_at_start`, which `Hani::new` calls and nothing the tests
build through does, opens the one in the data directory; every test that
wants a directory opens a library in a scratch one of its own (issue 194).

### What a user sees

Nothing new but this: the same picture or map taken in twice, or in the
old folder twice under two names, is listed once. A file of `brush-pictures`
with the name of a picture that comes with the application (`Rivet.png`),
which the picker listed and a brush file could not name, is no longer
listed.

### What it costs

Measured with `what_the_library_costs_a_start` (`library/tests.rs`,
`cargo test --release -p hani-app -- --ignored --nocapture
what_the_library_costs_a_start`), on the build machine, with 300 pictures
of 256 pixels a side (a tenth of them the same as another) and 100 maps of
65 pixels a side:

| | Milliseconds |
|---|---|
| The first start: 400 files (20.9 MB) hashed and copied in as 330 items | 154.7 to 898.6 over six runs, 189.9 to 344.1 in four of them |
| A start after, nothing new (median of 9) | 1.99 to 3.88 over six runs; 2.06 in the last, of which opening the library 0.91 |
| Of that, reading the index from its text (41,177 bytes, 330 items) | 0.43 |
| Of that, reading the note (400 lines) | 0.24 |
| The two folders listed, as the stores did at the start before (median of 9) | 0.16 to 0.31 |
| Opening a library that is not there | 0.02 to 0.11 |
| A file hashed as it is read, 1 MiB of it (median of 9) | 4.4 |
| The same, 128 MiB | 558 |

The build machine is an Intel i7-10850H, 12 threads, with the scratch
directory on tmpfs, and it was shared with other builds while these ran
(load average 27 to 32): the spread is that. The two rows of hashing are from
a later run that had the machine to itself (load average 6). So a start with nothing new
costs about 2 ms more than before with 400 files: a look at each file's
size and time, the index and the note read, and the `items` directory
listed for the sweep. That is more than the hashing of what is new, which
is nothing then; it was not brought lower. The first start is a one-time
cost of hashing and copying every file once; nothing is decoded. Not
measured: a disk that is not tmpfs, where the first start's copy would
cost more, and Windows and macOS.

### Tested

- Property tests: the same bytes taken in any number of times under any
  names are one item, and every name finds it, held for the session and on
  disk; an index written and read back is the same index, unknown keys and
  blocks included; any interleaving of take in, rename and remove leaves
  the index and the files agreeing and matches a plain model of names and
  bytes; a name of a built-in, in any capitals, is refused and changes
  nothing; the browser's SHA-256 is the desktop's on any bytes.
- Worked fixtures: the known SHA-256 values; a mended index; the move from
  the two folders with duplicates, a brush file naming each, run twice, a
  file put in later, a file changed, interrupted between two files, and
  with the note lost; a name taken in since not taken back; the sweep; a
  later format left alone; two windows at once.
- Through the application's messages: a brush kept with a picture before
  the move takes that picture up after it, by either of two names of one
  picture; a picture taken in twice shows once.

### Not done

- Decals are not in the library yet (stage 2, after #216). A body kept as
  a shape is stage 5, below.
- No picker shows the library as one; rename and remove are not reached
  from the interface (stage 3).
- A brush file names an item by name only, as before (stage 4). An item
  taken in again under a new name lists under its first name, and a brush
  saved with it then says that name.
- Tags are kept and written back but nothing sets or shows them.
- The old folders are left in place, so on disk a moved picture is there
  twice until a later release removes them.
- An item's file is not checked against its hash when it is read: a file
  changed by hand in `items` is read as what it now is.
- The hash is checked against the published vectors on the desktop only:
  the browser build's tests are not run (none of the application's are, in
  a browser). It is the same source in both builds.

## Stage 5: shapes, for insert brushes

Built with issue 218, insert brushes: `crates/hani-app/src/app/models.rs`
(what a model is, its exemplar, and making it ready) and
`app/insert_brushes.rs` (the brushes that hold them). Decided by the
maintainer on 2026-11-28: *"We need some sort of exemplar format for the
brush that is not lossy on storage / retrieval so that it doesn't degrade.
I think they probably should be stored in their original format so long as
it makes sense ( not super large ). So obj or stl or hani. Convert on
initial use."* And of paint: *"Leave the paint for now. No paint."*

**A model is a *shape* item**, kept as its exemplar: the file it came as,
byte for byte (an OBJ stays that OBJ, an STL or a 3MF that file), or, for a
body of the sculpt, a `.hani` of that body's shape alone, at its own voxel,
standing where it stood, with no paint and no mask. The library never
rewrites it. Its `extension` in the index is `hani`, `obj`, `stl` or `3mf`;
nothing new is in the index's format.

**The five shapes that come with the application** (ball, box, cylinder,
cone, ring) are shapes that come with it, as the six pictures and three maps
are: `library::built_in(Shape, "Cone")` finds one, and their names, in any
capitals, are refused for a kept model. A model added under one of those
names, or under a name another model already has, is given a number after
it (`Ball 2`), so that no brush that names the other finds this one. Bytes
the library has already are the model they were.

**Made ready, always from the exemplar.** The first time a model is taken
up it is made the field that is set down: a `.hani` is read, a mesh is made
a field 96 of its own voxels across its longest side for its picture and
the drag. When a model made from a mesh is set down, it is made again from
the mesh at the size it was dragged to, one of its voxels to one of the
document's, and never from what was made before, so nothing wears with
use: set down twice at two sizes, it is what it is set down once at each
(`a_model_set_down_at_two_sizes_is_what_each_is_alone`). A `.hani` is a
field already and is lent at the size it is set down at, as a body of the
document is.

**Beside the window** (issue 230). A model taken up, or whose picture comes
into view, is made ready on a thread of its own (`app/making.rs`): one at a
time, the one in hand before any picture, and ended when it is of no more
use. Until then a press sets nothing down and the status bar says why. The
making at the size it is set down at is a long work (`app/set_down.rs`): the
shape stays drawn as the drag had it and comes into the document whole, as
one step of undo, after whatever was done meanwhile. To place the coarse
making at once and change it for the fine one later was not done: it needs a
second writer of the undo entry. What the window is held for is in
[`PERFORMANCE.md`](PERFORMANCE.md).

**What was made is a cache**, held in memory for the session, under the
exemplar's hash and the fineness it was made at: at most 768 MiB of field
(256 in a browser),
what was asked for longest ago let go first. One larger than that by itself
is not kept: the brush in hand holds it, and its pictures are drawn as it is
made. Nothing of it is on the disk; it is thrown away when the application
closes, when brushes are read again, and before Open refuses a sculpt for want
of memory, and what is wanted after that is made again from its exemplar.
The shapes of maps are kept the same way, at most 384 MiB of them (128 in a
browser), and the brush pictures, at most 64 (24): `app/cache.rs`, and the
bounds in `app/cache/bounds.rs`.
Nothing breaks when it is gone
(`a_mesh_is_made_ready_from_its_exemplar_alone`).

**An item's file is checked against its hash as it is read.** One changed on
the disk since it was taken in is refused as a missing one is, and taken in
again it is put right. A model's is always checked. A picture's or a map's is
read on the thread that draws, and one of more than 1 MiB, 4.4 ms of hashing,
is taken as it is.

**Not super large.** An exemplar over the limit is refused when it is
added, with its size and the limit on the status line: 256 MiB for a body's
`.hani`, 64 MiB for a mesh. Measured with `what_a_model_costs`
(`models/tests.rs`, `cargo test --release -p hani-app -- --ignored
--nocapture what_a_model_costs`), on the build machine (an Intel i7-10850H,
12 threads) while it was shared with other builds, load average 34 to 37,
so these are slower than an idle machine:

| A model | Its exemplar | Kept (written) | Read back | Hashed |
|---|---|---|---|---|
| A 75 mm figure of six parts at 0.25 mm (147 dense bricks, 18.4 MB of field) | `.hani`, 18.4 MB | 73 ms | 121 ms | 240 ms |
| The same at 0.1 mm (1,037 dense bricks, 129.7 MB) | `.hani`, 129.6 MB | 295 ms | 447 ms | 877 ms |

| A mesh of 303,420 triangles (a bumpy ball, 40 mm) | Parsed | Read through to be kept | Made for the drag | Made at 0.25 mm | Made at 0.1 mm |
|---|---|---|---|---|---|
| Binary STL, 14.5 MB | 160 ms | 1,829 ms | 1,192 ms | 1,338 ms (18.9 MB) | 7,765 ms (113.7 MB) |
| OBJ, 35.0 MB | 1,797 ms | 2,701 ms | 2,507 ms | 1,579 ms (18.9 MB) | 6,529 ms (113.7 MB) |

A `.hani` is the field as it is held, so its size is the memory it takes
and reading it is a copy: a figure at a fine voxel is well inside 256 MiB,
and twice that is still about a second. A mesh costs by its triangles and
not by its bytes, and far more to make ready: 64 MiB is an OBJ of about
550,000 triangles or an STL of about 1.3 million, which by these numbers is
several seconds at its first use in a session and on each set-down at a
fine voxel. (The read-through when it is added is kept as the drag's
field, so it is not done twice.) Not measured: a disk that is not tmpfs, a
3MF, and an idle machine.

**In a browser** there is no directory: the models are held for the
session with the library, as the brushes are.

### Not done

- A brush file names a model by its name only; a later stage (4) adds its
  hash after it, `model:Spur gear @9f86...`, which this stage already reads
  past.
- A group handed to somebody else does not take its models with it: the
  brush file names them, and the library holds them.
- Taking a model out of a brush leaves it in the library, and nothing
  removes a model from the library yet (the one picker, stage 3).
- In a browser, which has no threads, a model is made ready on the thread
  that draws, the first time it is taken up or shown, and again as it is
  set down.
- A body moved while a model is on its way to it is given the model where the
  drag had it. A body's symmetry frame moves with it but is not where it
  stands (it has no scale, and can be put back by itself), and the field
  made would be resampled as it lands.
- A making that is ended ends between two of its steps: the reading of its
  file is one step.
- *Add body* writes the body's `.hani` on the thread that draws.
