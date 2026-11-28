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
| 5. Shapes for insert brushes | Not started |
| 6. The sponge and the drybrush taking a height | Not started |

## Stage 1: the library

`crates/hani-app/src/app/library.rs`, with `library/hash.rs`,
`library/index.rs`, `library/moving.rs` and `library/tests.rs`.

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
every build. On the desktop from `ring` 0.17, already a direct dependency
for the update's payload: no new crate. In a browser, where `ring` is not
built, from `hmac-sha256` 1.1.15, one crate with no dependencies; `sha2`
was six (`docs/DEPENDENCIES.md`). The tests hold both to the published
SHA-256 of FIPS 180-2's examples and of the empty input, and to each other
on any bytes.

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

The build machine is an Intel i7-10850H, 12 threads, with the scratch
directory on tmpfs, and it was shared with other builds while these ran
(load average 27 to 32): the spread is that. So a start with nothing new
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

- Decals are not in the library yet (stage 2, after #216); nor is a body
  kept as a shape (stage 5).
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
- The hash is checked against `ring` and the published vectors on the
  desktop only: the browser build's tests are not run (none of the
  application's are, in a browser).
