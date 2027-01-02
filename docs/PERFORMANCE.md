# Performance: how it is measured, and what was found

The survey that began this is in the tracking ticket,
[DanielJoyce/hanisculpt#62](https://github.com/DanielJoyce/hanisculpt/issues/62),
and the tickets it links. This document is where the instruments are
described and where each change's before and after is written down.

New instruments are modules of their own; the changes they justify are
made where the cost is.

## What every number here was measured on

Unless a row says otherwise: a shared virtual machine with 4 cores of a
2.1 GHz Xeon, no graphics card, drawing on llvmpipe (a CPU rasteriser). It is
several times slower than the machine upstream's README figures come from, and
it is noisy, so a figure here is for comparing with the figure beside it and
not with anything else. **Nothing in this document was measured on a graphics
card**, but for the lights' cost (2026-11-27), which says what it was measured
on. The replay below is how that is to be done.

## The instruments

### Phases in the Info readout

The readout behind the Info toggle has two lines of phase timings: the last
frame, and the worst of each phase over the last second. `app/phases.rs`.

| Phase | What is in it |
|---|---|
| pick | Ray marches: the surface under the pointer, for a stroke, for the ring, for a choice of body |
| edit | Writing the field: the stamps of the frame's pointer events, or a studio gesture |
| mesh | Meshing the bricks an edit dirtied and handing them to the renderer |
| after | What is worked out after a remesh: the document's totals and its radius |
| ring | The ring and the other lines drawn over the model |
| end | Ending a stroke: its undo entry |
| view | Building the interface |
| upload | The renderer's `prepare`: the frame's meshes into the pool, with how many bricks and bytes |
| draw | The renderer encoding its passes: culling and draw calls. The CPU's side only |

A phase's time is its own. An edit asks for a pick and ends in a remesh, and
each is charged to its own column, so a frame's columns add up to the time
spent.

How long the graphics card then takes over a frame is not among them. iced
makes the device with no optional features, so there is no timestamp query to
ask. The interval between frames is the evidence for that, and it is in the
replay's table.

### A line a frame

```bash
HANI_PHASE_LOG=phases.csv hanisculpt
```

One comma-separated line for every frame a stroke is down in, with a heading
line. For reading a hitch back afterwards.

### A stroke recorded and replayed

```bash
HANI_RECORD=stroke.txt hanisculpt
```

Sculpt, then quit. The file holds the viewport's pointer events, where the
frames fell between them, and at each press of the left button the camera with
its field of view and projection, and the brush in hand by name, size and
strength. It is lines of text and can be
trimmed by hand.

```bash
HANI_REPLAY=stroke.txt HANI_REPLAY_PROJECT=model.hani hanisculpt
```

Opens the project (or the ball, with no project named), waits ninety frames
for the model to be meshed and drawn, plays the recording a frame's worth of
events a frame, prints a table by phase with the adapter's name, and quits.

Not in a recording: the keyboard, the panel, the pen's pressure, and the
document. A brush with settings of its own that is not on the palette comes
back as the brush it goes by. `app/replay.rs`.

**This is the measurement to run on a machine with a graphics card**, before
and after any of the renderer's tickets.

### A stroke with no window

```bash
cargo test --release -p hani-app -- --ignored --nocapture what_a_stroke_costs
```

In a Claude session it is `HANI_CARGO_ALONE=1 scripts/cargo-serial.sh test ...`,
and so is every other measurement here that is a test: other runs build and
test beside one that does not ask to be alone. `bench` is alone by itself.

A ring drawn on the ball the application opens with, and on the same ball at a
quarter of the voxel size (4610 dense bricks), through the application's own
pointer path. No renderer is involved, so the upload and draw rows are empty.

### The operations, side by side

```bash
cargo test --release -p hani-app -- --ignored --nocapture what_the_operations_count
cargo test --release -p hani-app -- --ignored --nocapture what_the_operations_take
cargo test --release -p hani-app -- --ignored --nocapture what_strokes_take_beside_long_work
```

Twenty-eight common operations on one large model (issues 667 and 713), as two tables. The
first is counts: voxels visited and changed, bricks marked and drawn
differently, bytes copied and written. They come out the same on any machine,
so it need not be alone. The second is times by cause, on the thread that
draws, and does. **Run the first before making one operation quicker**, to see
whether others pay for the same thing, and both after a change to a door they
share. `app/engine_profile.rs`, over the counters of `hani_core::testing::tally`.
A pass over all the grids at once, which is Move's, is charged whole to *Visiting the
field*: the mask's and the paint's columns have none of it (issue 860).
On a machine with a graphics card the second also puts the meshes in a renderer's
buffers, and its last six columns say what that took.
The third is of strokes made while a resample, or a Smooth of the whole body,
runs beside the window: how long all their messages take, and the longest. Run
it, alone, after a change to `app/long_work.rs` or to what such a work does.
Since issue 679 the first stroke ends the work, so it says what beginning a
stroke beside one costs, and no longer what a whole one does. How long a
work goes on after it is told to stop is `what_a_stop_takes`, run as those are.

### One stamp, by the size of the brush

```bash
cargo test --release -p hani-app -- --ignored --nocapture what_a_stamp_costs
HANI_STAMPS=Smooth cargo test --release -p hani-app -- --ignored --nocapture what_a_stamp_costs
```

Each brush at 12, 48 and 100 voxels, the largest there is, in a stroke over a ball of 480
voxels, as two tables: what a stamp counts, and what it takes by cause. The first stamp of
a stroke, the middle one of the rest and the worst are told apart, since the first makes
what the others reuse. `HANI_STAMPS` plays those with that in their name. In the same file,
and over the same counters.

### A field made anew

```bash
cargo run --release -p hani-core --example rebuild_costs
RAYON_NUM_THREADS=1 cargo run --release -p hani-core --example rebuild_costs -- 2 half turn
```

The field alone of a resample, a turn, a scale, a shift and a twist, with a sum
of every bit of what each made: the same sum before and after a change is the
same field.

### The core's own

`cargo bench -p hani-core --bench budget` times stamps and the remesh on one
fixture against budgets set on upstream's machine, and exits non-zero over
budget, which on this machine it does. `cargo bench -p hani-gpu` times the
sculpt pass on a generated ball, and with `--bench uploads` what putting a frame's
meshes in the pool's buffers takes, beside other ways of doing it.

On 2026-12-15 (issue 190) the budget's Paint rows and its painted fixture
changed what they time: they laid a filament slot, which nothing in the
application writes any more, and they lay a coat of colour through
`PaintStroke` now, as the paint brush does. A Paint row from before that
date is not comparable with one after it. Both sides timed with
`cargo bench -p hani-core --bench budget` on this machine while other
worktrees were building, so the load ran high: from 6.40 to 8.49 over the
run before (at d4245ae) and from 8.49 to 5.26 over the run after. Medians,
before then after:

| Row | Before (a slot) | After (a coat of colour) |
|---|---|---|
| Paint | 0.129 ms | 0.256 ms |
| Paint r12 | 0.169 ms | 0.254 ms |
| Paint r40 | 1.290 ms | 1.192 ms |
| Paint r80 | 8.340 ms | 4.551 ms |
| fast drag, painted: brush edit | 1.826 ms | 0.945 ms |
| fast drag, painted: dirty remesh | 1.653 ms | 0.659 ms |

The painted fixture held 325 dense colour bricks (10.2 MB) before; after,
its coat dirties 1000 bricks of the body's paint.

The core has two more benches, each a backstop and not a target, and each run
with no HaniSculpt open: `benches/import.rs` (`cargo bench -p hani-core
--bench import`) times reading a mesh and voxelising it, and fails for a cost
an order of magnitude over; `benches/scale.rs` (`--bench scale`) times the
sculpt loop at ten million triangles, takes most of a gigabyte and gates
nothing. CI runs all three beside each other, for information.

### Costs that a test prints

Ignored tests, each of which prints what one operation costs. Those of the
core are run with

```bash
HANI_CARGO_ALONE=1 scripts/cargo-serial.sh nextest run --release -p hani-core --run-ignored only --no-capture NAME
```

and those of the application with `-p hani-app`. A test under nextest by that script has
one thread of rayon, also alone: for a time on all of them it is `test --release`, as
above. `scripts/instruments_test.py`
fails for an ignored test, or a bench, that no file under `docs/` names.

| Test | What it is for |
|---|---|
| `what_a_bulk_costs` | FORM on a ball of 30 mm: the pyramid, the warp, the redistance and a gain, each by itself, and how far a ball shrinks with all its detail off |
| `the_cost_of_a_pyramid_is_printed` | the form pyramid alone, which the FORM panel builds |
| `the_cost_of_decimating_is_printed` | what decimating an export takes, and the triangles it saves |
| `what_a_stamp_costs` | a stamp of a map, by its size, on a ball |
| `what_a_map_over_the_end_costs` | a map stamped over the end of a model, and what of it is taking off what does not reach the body |
| `what_a_wide_join_costs` | a soft join, by its width, of a knob and of a cable |
| `what_a_stamp_of_smooth_costs` | the Smooth touch of paint beside a loaded brush over the same paint |
| `what_a_paint_s_picture_costs` | the application's: the rack's picture of a paint, by its size and its kind |

### Tests that print what something measures

Not costs: each prints a number to be read when what it looks at is changed.
Run as above, without `--release` where time does not matter.

| Test | What it is for |
|---|---|
| `what_is_left_of_a_wall` | how a thin wall wears away under passes of Smooth |
| `standing_table` | how tall each form stands after two passes of Smooth, by the gain, at radii of 6, 12, 20 and 30; `HANI_RADII=8,16` for others, and `HANI_FRAMES` set to anything to smooth by frames |
| `what_the_faces_of_a_plate_measure` | how rough Extract's faces and side wall are, from a hard mask and from a feathered one |
| `sweep_near_the_fit` | how far the rolling ball's reading is from the truth where a ball just fits a slot, for the allowances of the property beside it (issue 556) |
| `how_many_orders_go_wrong` | of `HANI_ORDERS` random orders of paint and smoothing (1500), how many end with a film waiting for ever or in other paint; minutes long |
| `measure_what_strength_does_to_a_pass` | the application's: how tall one, five and fifteen passes stand, by the strength |
| `measure_a_pen_as_a_hand_holds_it` | the application's: the table at the head of `app/pen_strokes.rs`, a pen's pressure and lean on a shaking hand |

### Ignored tests that are none of these

- `every_crest_of_a_close_row_is_convex_and_no_gap` fails, and is kept for
  that: a drybrush's ball over tubes finer than its lattice. Its head says what
  was tried.
- `the_four_parts_of_the_reference_model_are_found_where_a_brick_walk_finds_two`
  reads a model that is not in the repository: `~/Models/basic150.stl`, or the
  file `HANI_BASIC150` names.
- `diagnose` (`tests/diagnose_import.rs`) says whether a fault in an import was
  in the file or was made here: `HANI_DIAGNOSE=/path/to/model.obj`, and
  `HANI_DIAGNOSE_VOXEL` for another voxel than 0.25 mm.
- `the_real_channel_comes_through_curl_and_verifies` and
  `a_github_release_asset_is_followed_through_its_redirect` ask GitHub, for a
  change to the updates or to the network code.
- `regenerate_the_committed_export_goldens` writes the export goldens, and
  only with `HANI_REGENERATE_EXPORT_GOLDENS=1` besides. It is a decision that
  the export is to change, not a check.
- `built_by_a_test_in_a_process_of_its_own` is started by another test and does
  nothing by hand.

### The brush matrix in full

`one_action_is_the_classic_brush_of_that_name` holds the compound brush of
each one action to the classic brush of that name over 145 of the 1,728
cases of six brushes, six patterns, four falloffs, three ways of masking,
two directions and two pressures: a set in which every combination of
values of any three of those axes comes at least once (issues 197 and
428). The whole matrix is an ignored test, to run by hand after a change
to a brush's arithmetic:

```bash
cargo test -p hani-core --lib -- --ignored --exact \
  brush::compound::tests::one_action_is_the_classic_brush_of_that_name_in_every_case
```

Measured with `time` round the test binary run by that one name, alone, on
the maintainer's laptop (12 threads of an i7-10850H, 2026-12-15) with
other builds running (load 6.5 to 7.5):
14.8 s for the whole matrix in the test profile, and 2.1 s for the 145
cases (load 5.4). Before issue 428 the test ran the whole matrix against
the brush engine, in 18.2 s (load 4.5 to 5.3).

The compound side of each case strokes with the shortcuts off
(`crate::volume::without_settled`), a voxel at a time, so that where a
brick offers runs the classic brush's SIMD kernel is held to the per-voxel
closure and not to itself. Retaken with that, by libtest's "finished in"
(not the same measure as `time` above): 0.99 s for the 145 cases (load
4.6) and 7.47 s for the whole matrix (load 4.1); the review of pull
request 472 had 0.99 s and 10.96 s without it, at loads of 8 to 12, so the
voxel-at-a-time side costs nothing these runs can tell apart.

### The generic brush beside the classic one

```bash
cargo test --release -p hani-core --lib -- --ignored --nocapture \
  what_a_generic_stamp_costs_beside_a_classic_one
```

A stamp of each classic brush against the compound brush of its one
action, on a ball of radius 40 voxels at radii of 8 and 24, the best of
five runs of 200 stamps. It is why the application stamps a classic brush
with the classic code (`app/studio.rs`). Measured in release on the
maintainer's laptop (12 threads of an i7-10850H, 2026-12-15, load 4.2 to
4.9, one run), compound against classic, at 8 voxels and at 24: Draw -16%
and +8%, Clay +1% and 0%, Smooth +6% and +19%, Inflate -11% and +2%, Pinch
+1% and +7%, Flatten +6% and 0%. Runs differ by several percent, so the
small ones are not told apart from nothing. Until issue 428 the same test
timed the compound against the brush engine's copy of the kernels (what it
found then is in `docs/STUDIO-PLAN.md` as it stood before issue 466).

### A paint stamp for a profiler

```bash
cargo run --release -p hani-core --example paint_profile
```

Paint stamps of 2, 5 and 10 mm round a ball at a sixteenth of a millimetre,
each remeshed: milliseconds a stamp for the stamp and for the remesh, and
how many bricks were remeshed.

### A stroke for a profiler

```bash
cargo build --profile bench -p hani-core --example stroke_profile
target/release/examples/stroke_profile draw 48 2
RAYON_NUM_THREADS=1 valgrind --tool=callgrind target/release/examples/stroke_profile draw 48 1
```

A ring of stamps round a ball of 4610 dense bricks with a remesh after each:
the brush, its radius in voxels, and how many times round. The brush is one
of upstream's six or one of the studio's by the name the palette has it
under (gather, wear, ridge, scrape, fill, polish, crease, bead, band). It
prints milliseconds a stamp for the edit and for the remesh. The benches say how long
a stamp takes and not where in it the time goes, and this is the smallest
program that spends its time the way a stroke does, so that a profiler has
something to look at. Everything in the core's section below was found with
it under callgrind, which counts instructions and not time: a count is exact
and repeatable where a time on this machine is not, and it says nothing of
cache misses.

### A shape dragged out, for a profiler

```bash
cargo build --profile bench -p hani-core --example insert_profile
target/release/examples/insert_profile ball 40 3 2
RAYON_NUM_THREADS=1 valgrind --tool=callgrind target/release/examples/insert_profile ball 40 3 1
```

What a brush that adds does on every move of the pointer: the body put back
as it was at the press and the shape joined to it at the size the drag now
gives it, 48 moves to a drag, with a remesh after each. The form (ball, box,
cylinder, cone, ring), how many voxels from its middle to its edge at the
end of the drag, how many voxels soft the join is, how many drags, and
`cut` to take the shape out. It prints milliseconds a move, and a sum of the
field about the shape as the last move left it: the same sum before and
after a change to the join is the same field, to the bit.

### Reading the field between its voxels

```bash
cargo run --release -p hani-core --example sample_costs
cargo test --release -p hani-app -- --ignored what_a_ring_costs_on_a_figure --nocapture
```

What reads the field between its voxels most, on the figure `shape_costs`
builds (at 0.1 mm) and on the ball the application opens with, in a pool
of four threads: the pick (a grid of 576 rays over the model), a body lent
as an insert shape and set down, a vector displacement stamp and the
heights it is draped on, a layer stroke's aim along the pointer's ray, an
import of the figure's own surface, and one read and one gradient on their
own. The second times the ring under the pointer at each point the pick's
rays land on. Least and median of fifteen, and a sum of every bit of what
each found: the same sum is the same answer.

## Where a stroke's time goes, before any change

`what_a_stroke_costs` at the commit that added it. 242 pointer events, two to a
frame except where said. Milliseconds a frame, median.

| | pick | edit | mesh | after | ring | whole frame | 95th |
|---|---|---|---|---|---|---|---|
| The ball it opens with (320 dense bricks), 3 mm brush | 0.02 | 0.35 | 0.64 | 0.003 | 0.17 | 1.2 | 1.7 |
| A quarter the voxel (4610 dense bricks), 3 mm brush | 0.03 | 6.0 | 2.6 | 0.17 | 0.32 | 9.2 | 11.1 |
| The same, eight events a frame | 0.11 | 19.7 | 7.6 | 0.46 | 1.15 | 29.1 | 34.1 |
| The same, 8 mm brush, on the frames that stamp (95th) | 0.04 | 47.7 | 11.2 | 0.24 | 0.79 | 59.5 | 59.5 |

What it says:

- **The edit and the remesh are the stroke.** Between them, 93 to 96 parts in
  a hundred of the time on the larger model.
- **The picks are not.** Half a part in a hundred. Two ray marches a move was
  one of the survey's findings and is true, and is not where the time is.
- **Eight events a frame cost eight frames' work.** Nothing is saved by their
  arriving together: each is stamped, remeshed and ringed on its own.
- 5932 bricks were meshed for 86 stamps, 69 a stamp, for a brush three bricks
  across.

## What each change did

Added to as the tickets are worked through. Runs of the same code on this
machine differ by up to about fifteen parts in a hundred (the edit row below
moved by that much between two runs with no change to the edit), so a
difference smaller than that is not a result.

### The autosave, off the thread that draws (issue 49)

The autosave was one call on the thread that draws. Upstream's own figure was
1.55 GB/s: 100 ms for a 159 MB model and about 430 ms for a 671 MB one, every
two minutes.

It was then encoded a piece of about 4 MB between two frames and written by
another thread, given up the moment the document was wanted, and begun again
at the next pause. That lasted until 2026-12-24: it is written from a copy now,
and work goes on beside it ("The autosave from a copy of the document", below).

`what_an_autosave_costs`, a 327 MB document:

| | on the thread that draws |
|---|---|
| The whole write in one call, as it was called | 193 ms in one frame |
| In 83 pieces | 0.87 ms a frame, 2.45 ms at the worst, 72 ms in all |

The one call above is of the new encoder, which copies a dense brick's bytes
whole where the old one wrote them a value at a time. The old one was not
timed here. *Save* and *Save as* stayed one call until issue 518 (see "A
save, off the thread that draws", below).

### Pointer moves handled once a frame (issue 48)

Moves are kept as they arrive and handled together before the next frame:
every move's stamps, in order, then one remesh, one pick for the ring and one
ring. Anything else that arrives first (a release, a key) handles them first,
so nothing is reordered.

`what_a_stroke_costs`, 4610 dense bricks, 3 mm brush, median milliseconds a
frame, before and after:

| | mesh | ring | whole frame | bricks meshed in the stroke |
|---|---|---|---|---|
| Two events a frame | 2.6 to 2.2 | 0.32 to 0.15 | 9.2 to 8.3 | 5932 and 5932 |
| Eight events a frame | 7.6 to 2.7 | 1.15 to 0.17 | 29.1 to 20.1 | 5932 to 2653 |

At two events a frame the ring is the only row that moved by more than the
noise: most moves of that recording lay no stamp, so there is seldom a second
remesh in a frame to save. At eight, the remesh is done once for what eight
moves dirtied, and the bricks meshed over the stroke fall by more than half.

The upload cap the ticket also asked for was not built. In the replay run in
the application, a stroke's frames uploaded 8 bricks and 0.4 MB each in 0.2 to
0.7 ms (on llvmpipe, where an upload is a copy). The frames that upload
hundreds of megabytes are the ones after an open or a resample, which have
just spent seconds meshing on the same thread. A cap would spread those and
would have to keep the renderer's forget and reset ordering right across
frames, for a hitch nobody has reported.

### No walk of the whole document per pointer event (issue 47)

After every remesh the document's totals and the active body's radius were
taken again, and each is a walk of every brick. They are now taken when a
stroke ends, and at once for anything that is not a stroke. The `after` row
of the table went from 0.17 ms a frame on 4610 bricks to nothing. It grows
with the document and not with the brush, so it was worth more than that
figure on a larger model, which was not measured. The readout behind the Info
toggle shows a stroke's brick counts when the stroke ends and not during it.

### The core: the mesher, the sample, and the voxels that cannot change

One stage, found by profiling `stroke_profile draw 48` on one core. Before any
of it the instructions of that stroke were, in parts of a hundred: the
`fast-surface-nets` crate 22, the trilinear sample 21, a software `floor`
called from it 7, the brush's own arithmetic 28. After, the stroke is 7.9
thousand million instructions where it was 14.4.

`stroke_profile`, milliseconds a stamp, before and after, radius in voxels.
Runs of the same code differ by a tenth or more here; where two runs were
made both are given.

| | edit | remesh | bricks remeshed a stamp |
|---|---|---|---|
| Draw 48, four cores | 6.1 and 6.3 to 4.1 and 4.5 | 2.3 and 3.0 to 2.0 and 2.0 | 68.7 to 65.2 |
| Pinch 48 | 7.3 to 4.0 | 3.0 to 1.7 | 68.7 to 65.7 |
| Smooth 48 | 2.6 to 2.3 | 2.0 to 1.8 | 68.7 to 65.7 |
| Inflate 48 | 2.2 to 2.1 | 3.0 to 1.8 | 68.7 to 66.7 |
| Clay 48 | 1.9 to 2.1 | 2.9 to 1.8 | 68.7 to 66.1 |
| Draw 128 | 59.7 to 39.8 | 13.3 to 7.9 | 735.8 to 392.6 |
| Draw 12 | 0.47 to 0.47 | 1.02 to 1.04 | 6.3 and 6.3 |
| Draw 48, one core | 19.8 to 13.1 | 6.9 to 4.2 | |
| Smooth 48, one core | 7.9 to 6.2 | 6.9 to 3.7 | |
| Draw 12, one core | 0.46 to 0.62 | 1.16 to 0.81 | |

Inflate and Clay did not get faster to edit, and were not expected to: they
read nothing but the voxel they write. The small brush did not either, in
either direction by more than the noise (its one-core edit read 0.44 on
another run): it is below the size the voxel skip is switched on at. What it
pays for is the remesh, and of that the surface nets are now a small part and
gathering each brick's apron is the larger.

**The mesher** (`hani-core/src/mesh/nets.rs`). The crate read the eight
corners of every one of a brick's 35,937 cells to find the thousand or two the
surface is in. This finds them first: one pass makes a row of sign bits for
each line of the apron (four samples at a time on x86-64), and the cells of a
line with a sign change in them are four rows and a few shifts. What it makes
is what the crate makes, bit for bit and in the same order, and tests hold it
to the crate on balls, planes at any angle, noise, noughts of both signs, and
aprons the surface only grazes. The crate is a dev-dependency now and three
crates fewer are in a build.

**The sample** (`hani-core/src/region.rs`). On x86-64 before SSE4.1, which
is what a release is built for, `floor` is a call into the compiler's
arithmetic library, and the trilinear read made three for every voxel. It is
now a cast and a correction, with `floor`'s answer to the bit, the sign of a
nought included, which twenty thousand random bit patterns and the edge cases
are held to.

**The voxels that cannot change** (`hani-core/src/volume/settled.rs`). A
stamp has always skipped a brick that holds one value throughout, where the
brush leaves that value alone. A brick the surface passes through holds the
band, six voxels of thirty-two, and the same two values either side of it. So
the claim is carried down to the voxel: one that holds an end of the band,
with nothing else within the brush's reach of it, is not visited. Found with a
bit a voxel and shifts, for a few thousand operations a brick. With the skip
on and off, every classic brush, every operator of the brush engine and the
compound brushes write the same field, the same undo entry and leave the same
bricks to remesh.

**Only what changed is remeshed** (issue 53). A stamp marked its whole box
dirty. It marks the bricks a voxel changed in, each with the neighbours whose
aprons read it. For a brush three bricks across that is 65 bricks where it was
69, because nearly every brick of so small a box changes; at 128 voxels it is
393 where it was 736.

And through the application, `what_a_stroke_costs` on 4610 dense bricks,
median milliseconds a frame: as it was before any of this work, after the
frame's path was put right (the three sections above), and after this.

| | at the start | after the frame's path | after the core |
|---|---|---|---|
| The ball it opens with, 3 mm brush | 1.2 | 1.1 | 0.9 |
| 3 mm brush, two events a frame | 9.2 | 8.3 | 5.0 |
| of which the edit | 6.0 | 5.6 | 3.3 |
| of which the remesh | 2.6 | 2.2 | 1.4 |
| 3 mm brush, eight events a frame | 29.1 | 20.1 | 12.5 |
| 8 mm brush, on the frames that stamp (95th) | 59.5 | 48.9 | 30.1 |
| Bricks meshed in the 8 mm stroke | 16681 | 16681 | 11105 |

Tried and dropped:

- **Not promoting a brick until a voxel changes** (issue 55). An edit begins
  on each brick it visits by copying it for undo and, where it holds one
  value, giving it 128 KB, and takes both back if nothing changed. Doing
  neither until the first change was built two ways. The first asked in one
  loop and wrote in another, and the brush's arithmetic, now called from three
  places, was no longer built into any of them: a Draw stamp went from 18.9 to
  28.8 ms on one core. The second was one loop and no better (29.4). And the
  saving it was for was not there: the 128 KB fills that a profile of a small
  brush showed at thirteen parts in a hundred were the fixture's ball being
  made, not the stamps. Reverted.
- **The newer instruction set** (issue 51). The ticket measured a tenth off
  every stamp and a sixth off the brushes that resample from building for
  x86-64-v3. Most of that was `floor` becoming an instruction. With the
  software `floor` gone, the same comparison on `stroke_profile` is 12.7
  against 13.1 ms for Draw on one core and 5.8 against 6.2 for Smooth, single
  runs, inside the noise on four cores. Two downloads or a dispatch at run time
  are not worth that, and neither was built.

Not done in the core:

- **The brush loop by rows** (issue 52). The brush's arithmetic is still
  called a voxel at a time, and with the mesher and the `floor` gone it is
  what is left: about half of a Draw stroke's instructions between it and the
  sample. Rewriting every brush's closure to work a row at a time is the next
  thing, and the bit-for-bit tests are what would hold it.
- **A sampler that remembers its brick** (issue 54), for the picks and the
  inserts. The picks were half a part in a hundred of a stroke.
- **The apron gather**, which is now the larger part of a small brush's
  remesh.

### Studio gestures set down once a frame (issue 60)

A shape, a body, a map, a hung cable and a single stamp are each set down
whole from where the press was and where the pointer is now: every move put
the last one back and joined again. With moves handled together (issue 48)
only the last of a frame is worth that, and the others are now passed over.
A cable laid along the model is made of every point the pointer passed and
still takes every move, as does the Move brush, which re-anchors as it goes.

The table a replay prints and the phase log now count how many times a
gesture was set down again.

`what_setting_a_shape_down_costs`: a ball dragged out over 48 moves, on the
opening ball at half the voxel size, single runs.

| | times set down | edit over the whole drag | a frame, median |
|---|---|---|---|
| A move to a frame | 48 | 2508 ms | 56 ms |
| Eight moves to a frame | 6 | 383 ms | 71 ms |

Before this the eight-to-a-frame drag set the ball down 48 times too, eight
in each frame: by the first row's figures about 400 ms a frame, which was not
measured as such.

**What that table also says is that one set-down is 50 to 110 ms here**, at
any rate of moves. That is the gesture itself: the body put back as it was,
the shape joined, and the soft join's fillet, which is on by default at three
voxels. It is the next thing to look at in the studio's own code, and it is
not done.

Not done: the gestures are timed whole, as part of `edit`, and not broken
down into the before-state put back, the join and the wide join, which is
what would say where those 50 to 110 ms go.

### A shape's set-down, the apron, and the brush's ball

The 50 to 110 ms of one set-down, profiled
(`what_setting_a_shape_down_costs` under callgrind, on one core). Of the
gesture's instructions: putting the body back as it was, a third; asking the
shape how far it is from every voxel near it, a quarter; the soft join's wide
part, a fifth; the remesh, an eighth.

- **The body is put back by the brick** (`Volume::restore_before`). It was a
  copy of the whole box as it was before the stroke and then every voxel of
  the box compared with the copy. The stroke's own record holds each brick it
  has changed, as it was, and only those: each is copied back.
- **The shape is asked of a block before it is asked of each voxel**
  (`Join::add_narrow`, `Volume::edit_voxels_leaving`). A brick near the shape
  is taken as 512 blocks of four voxels a side, and a block whose middle puts
  all of it out of the join's reach is passed over. Only for a solid that
  says its distance is steady, which the shapes, a cable's runs and a lent
  body are and a draped map is not.
- **The wide join reads the body by the line** where it asked for each voxel
  by its coordinate.

A ball dragged out over 48 moves, one to a frame, on the opening ball at half
the voxel size:

| | edit over the drag | a set-down, median |
|---|---|---|
| Before | 2508 ms | 50.6 ms |
| The body put back by the brick | 1809 ms | 36.2 ms |
| And the shape asked of blocks, the wide join by lines | 1327 ms | 26.6 ms |

Two more, in the stroke of every brush:

- **The apron is gathered by strides** (`Volume::gather_apron`). An apron is
  3468 lines from 27 bricks, most of them one sample long, and each line
  worked out what kind of brick it came from and where it went. Both are now
  settled once for each brick's part. It had as many instructions as the
  surface nets it feeds.
- **A line of voxels is narrowed to the brush's ball** before the brush is
  asked anything (`Ball` in `volume/settled.rs`). Every brush begins by
  asking whether the voxel is in its ball, and of the cube round a ball nearly
  half is not. The narrowing is a voxel and a half wider than the ball and in
  `f64`, so that which side of the ball's skin a voxel is on is still the
  brush's to say.

`stroke_profile` on one core, milliseconds a stamp, from the table above to
now: Draw at 48 voxels, edit 13.1 to 11.3 and remesh 4.2 to 3.0; Smooth at 48,
edit 6.2 to 5.5 and remesh 3.7 to 2.9; Draw at 12, remesh 0.81 to 0.60, edit
as it was. On four cores the differences are inside the noise of single runs.

Tests: 160 random joins (every form, a cable's run, a lent body, each in a
mirror, added and cut, hard and soft) leave the same field and the same undo
with blocks and with every voxel asked; a span never leaves out a voxel a
brush's own test would let in, for 400 random balls at six voxel sizes; and
the tests that run every brush with skipping on and off now hold the ball
too.

Not done: a set-down was not profiled again after these, so what its 27 ms
are now made of is not known; by the first profile's shares it should be the
wide join's spreading of the distance. And the brush loop by rows (issue 52).

### The Draw brush, a run of voxels at a time (issue 52, begun)

With the mesher and the library's `floor` out of the way, about half of a
Draw stroke's instructions were the brush's arithmetic, asked about one voxel
at a time, and the trilinear read it ends in.

An edit can now be offered a run of voxels along X (`VoxelEdit::run`,
`Volume::edit_voxels_by_runs`): the voxels of a line that are all to be
visited, under one freedom from the mask. The Draw brush takes them four at a
time (`brush/runs.rs`), with the operations every x86-64 has: how far each is
from the brush's middle, the falloff of that, where to read from, which cell
that is and how far across it, and the seven blends of the cell's eight
corners. Fetching the corners is still a voxel at a time, as four pairs of
neighbours.

**What a run writes is what the closure writes, to the bit.** Every operation
is the closure's, in the closure's order, done to four numbers where the
closure does it to one. Nothing is reordered and nothing is fused. With the
brush's shortcuts off no run is offered, so the tests that run every brush
both ways compare the two, and so did the tests that held the brush engine's
Draw to the classic one, since the engine was a voxel at a time (it was
deleted in issue 428).

What was tried on the way, by instructions of `stroke_profile draw 48` on one
core, in thousands of millions:

| | |
|---|---|
| Before | 7.08 |
| The loop reshaped to offer runs, and nothing taking them | 7.18 |
| The weight four at a time, the read as it was | 6.14 |
| And the read's blends four at a time, the corners fetched through `cell` | 6.10 |
| And the corners fetched as pairs | 5.22 |

The fourth row is the one to notice: making the blends wide and then filling
their eight inputs one number at a time through a function that returns an
array cost as much as it saved. Reading each pair of neighbours as one and
dealing the four voxels' pairs out is what made it pay.

Milliseconds a stamp, `stroke_profile`, runs of the same session, since the
machine was a tenth slower that day than when the table above was made: Draw
at 48 voxels on one core, edit about 12.5 to 8.0 and 8.5. On four cores Draw
at 48 is 2.8 where it has been 4.1 to 4.8, and Draw at 128 is 23.6 where it
was 36.8, and 59.7 at the start.

Not done then, and done since (the next section): any brush but Draw, and
the compound brushes that most of the palette is made of.

### Every brush, a run of voxels at a time (issue 52)

The run that was Draw's is now one kernel for every brush on the field
(`brush/runs.rs`): the studio's compound brush, with whatever amounts of its
actions a brush has, and upstream's six, each of which is one action of it.
`compound.rs` has held one action to the classic brush of that name bit for
bit since it was written, so the classic brushes are handed the same kernel
and no second one was written for them.

Four voxels at a time: the weight under any profile, with a plateau or
without; where a push, a pinch and a gather read from, and the read; the
offset an inflate adds; the mean of the six neighbours a smooth blends
toward, which away from the rim of the copy are six loads of four; the blend
toward a plane, the side of it kept, and the mask let in after. A voxel on
the brush's axis, which a pinch has nowhere to draw toward, is left out of
the read as the closure leaves it out.

Milliseconds a stamp of 48 voxels' radius, the edit alone, on one core:
`stroke_profile <brush> 48 2`, single runs, before and after in one session.
The studio's brushes are named as the palette names them.

| | Before | After |
|---|---|---|
| Draw | 9.2 | 9.2 |
| Inflate | 6.6 | 4.8 |
| Smooth | 7.0 | 5.0 |
| Pinch | 14.6 | 8.5 |
| Flatten | 4.8 | 2.7 |
| Clay | 6.2 | 3.3 |
| Gather | 16.3 | 10.2 |
| Wear down | 16.0 | 9.2 |
| Ridge | 16.4 | 10.5 |
| Scrape | 7.7 | 3.0 |
| Fill | 6.9 | 3.1 |
| Polish | 13.1 | 5.9 |
| Crease | 16.3 | 8.5 |
| Bead | 17.4 | 8.8 |
| Band | 16.3 | 9.1 |

Draw is where it was, which is what was hoped of it: the kernel that does
everything costs it nothing over the one that did only Draw. By instructions,
which do not move from run to run (`valgrind --tool=callgrind`, one round of
48 stamps and their remeshes, the ball's making included, in thousands of
millions): Inflate 5.57 to 4.21, Gather 7.36 to 5.56, Polish 9.37 to 4.71.

**What a run writes is what the closure writes, to the bit**, as before, and
now compared as bits and not as numbers: upstream's six under each falloff,
both ways, at two voxel sizes; twelve studio brushes, among them every one
of the palette's that is amounts of its own and two that are every action at
once, under each shape of profile with a plateau and without; and 48 brushes
of random amounts, profile, strength and voxel size. Each test also counts
the voxels done by runs, so that a comparison of the closure with itself
cannot pass for one.

One thing is not held to the bit, because the language does not hold it:
which of a nought and a minus nought `f32::min` and `f32::max` return.
Levelling to one side takes the lesser or the greater of a voxel's value and
its blend, and where those are noughts of opposite sign either may come
back, from the closure as from the run. No test has met the case.

Checked by breaking it: the six neighbours added in another order, the
gather's projection along the stroke left out, the wrong side of a plane
kept and a pinch read on the axis each fail a test. Multiplying an
inflate's three factors in another order does not, and should not: one of
them is one or minus one, and the product is the same bits either way.

On a screen: five strokes on the starting ball with Crease, Bead, Inflate,
Pinch and Polish, by the same pointer moves, once with the runs and once
with a switch that offers none (made for the look and not kept). The two
pictures of the window are the same in every pixel. That is the software
renderer of a machine with no graphics card, which is enough to compare two
fields by.

Not done:

- **A brush that lays one layer a stroke** (Layer, Clay strips, Stitches) is
  a loop of its own (`compound/layer.rs`), a voxel at a time.
- **Not with a pattern, not with a picture across the tip**, and not where
  the mask varies within a brick. Each is the closure as it was.
- **Only x86-64.** Elsewhere no run is offered and the brush is as it was.
  The same four-at-a-time arithmetic exists on Apple silicon and was not
  written: this machine cannot run it.
- **On every core** the gain was not measured brush by brush.

### The largest brush (2026-12-31, issues 589, 53, 52, 290 and 314)

What a stamp of a brush of 100 voxels costs, and one of a row of stamps at 62, by
`what_a_stamp_costs`. Milliseconds, the edit with its frame, old and new built first and run
by turns, three of each, on four cores at a load of 2.2 to 2.5, all of it this:

| Stamp | Before | After |
|---|---:|---:|
| Clay strips, a layer, first | 109, 119, 111 | 40, 41, 40 |
| Clay strips, a layer, the rest | 118, 126, 117 | 42, 46, 42 |
| Clay strips at 48, the rest | 15.9, 16.0, 15.8 | 6.8, 8.6, 6.8 |
| Clay strips at 12, the rest | 1.9, 2.0, 2.0 | 1.4, 1.5, 1.3 |
| A row of rivets, first | 77, 84, 78 | 46, 48, 39 |
| A row of rivets, the rest | 38, 43, 37 | 40, 40, 34 |
| Mask, first | 36.9, 37.0, 37.7 | 29.8, 34.4, 30.6 |
| Mask, the rest | 30.8, 30.6, 33.2 | 27.6, 32.4, 28.1 |
| Draw, painted and masked, first | 18.0, 19.3, 18.4 | 12.6, 11.5, 11.9 |
| Draw, the rest | 17.4, 17.6, 17.7 | 18.1, 19.4, 17.2 |
| Smooth, the rest | 32.1, 30.4, 33.8 | 30.4, 36.7, 32.7 |

The second run of the new was slower throughout, for every brush. Draw, Clay, Ridge, Move,
Smooth and Paint are as they were, within what they differ by from run to run: a Draw copies
less, and it does not show in its time.

How much a layer gains is by the mix. Its edit alone, at 48 and at 100, the middle of three
runs by turns:

| A layer of | At 48 | At 100 |
|---|---:|---:|
| Clay | 15.1 to 5.0 | 139 to 44 |
| Draw | 18.7 to 9.3 | 96 to 47 |
| Gather | 15.2 to 10.2 | 77 to 47 |
| Draw with smoothing | 44.8 to 36.8 | 269 to 174 |

And the mask's brush by itself, Raise, the edit alone, the middle of nine runs by turns, in
microseconds. Going over what is masked already is within a few in a hundred of the same:

| Radius, voxels | One thread | Four threads |
|---:|---:|---:|
| 1 | 1.5 to 1.5 | 1.5 to 1.5 |
| 2 | 3.7 to 4.1 | 3.8 to 4.1 |
| 4 | 15.2 to 15.4 | 15.3 to 15.6 |
| 6 | 39.8 to 40.8 | 38.5 to 41.2 |
| 8 | 82 to 79 | 82 to 79 |
| 24 | 1963 to 1418 | 1042 to 841 |
| 48 | 13842 to 8994 | 4893 to 3883 |
| 100 | 114431 to 70412 | 34573 to 23375 |

Under 8 voxels it is slower, by a microsecond or less but for the 2.7 at 6 on four threads,
and no way was found to have that back.
Working out which voxels of a brick are in the ball, and weighing by rows, both cost a small
stamp more than they save, so it does neither (`mask/stroke.rs`, `volume/mask_edit.rs`).

What was dear, by the counters, thousands of voxels visited and megabytes copied a stamp:

| Stamp | Visited before | After | Copied before | After |
|---|---:|---:|---:|---:|
| Clay strips, first | 17466 | 12416 | 103.7 | 9.2 |
| Clay strips, the rest | 23836 | 15742 | 107.5 | 0.9 |
| A row of rivets, first | 2064 | 2064 | 170.1 | 53.1 |
| A row of rivets, the rest | 1935 | 1935 | 147.9 | 47.4 |
| Draw, first | 1627 | 1627 | 43.4 | 31.8 |
| Draw, the rest | 1992 | 1992 | 36.0 | 29.0 |
| Draw, painted and masked, first | 716 | 716 | 36.0 | 15.2 |
| Mask, the rest | 6777 | 4474 | 0 | 0 |

- **A copy is of what will be read.** A brush that reads its neighbours copied its whole box
  before it asked which bricks it would visit. It asks first, and copies those and as far
  round them as it reads (`plan_edit`, `snapshot_for`, `write_planned` in `volume.rs`).
- **A layer copies nothing it need not.** What a voxel held before the stroke is in the
  stroke's own record, and is read there. A copy is made for the actions that read from
  somewhere else.
- **A layer and the mask are asked about the ball they reach**, and not whole bricks, and
  weigh a row of voxels at a time (`brush/footprint.rs`), in loops the compiler does several
  at a time.
- **A stamp set down once is not copied for a drag.** A press may move, and so copies all
  its stamp may come to. A row's stamp and a swatch copy what the one press reads
  (`press_once`), and write the box a press writes: a smaller one, tried first, moved less
  of a wall across from the stamp.
- **A buffer that grows is made anew**, and not grown and filled with noughts on one core.

What is left is each brush's own arithmetic. A layer's stamp at 100 is 40 to 46 ms, one that
smooths as well about 174, and the mask's 28 to 34, on this machine, over the 15 to 20 the house allows; a profile of the layer
(callgrind) has a quarter in the weights and the rest spread over the blend, no line of it
above 7 in a hundred. What would take it further is doing that blend several voxels at a
time by hand, which was not done. A Smooth was not worked on.

The same field, mask and paint, to the bit, in 2,580 strokes with the old engine and the new:
every brush and mix of actions at 12, 40, 62 and 100, with mirrors, a mask, a pattern, a tip,
a pen, and an undo in the middle. And the same field and mask in 2,961 strokes drawn at
random, stamps set down once among them. A layer holds the same bricks between stamps as before.

### A shape's set-down, profiled at last, and a crash it found

The set-down of a shape being dragged out was the slowest thing measured
here and had not been profiled since it was last changed. There is now a
program to profile it with (`examples/insert_profile.rs`, in the instruments
above), and what it showed first was that a soft join is everything: a ball
of 40 voxels joined hard cost 7.2 ms a move on one core, joined 3 voxels soft
29.7, and 8 voxels soft 59.8. Under callgrind 42% of the whole gesture's
instructions were one function, `widen`, which works the body's distance out
further than the field keeps it, on one core.

What was done, in the order the profile asked for it:

- **`widen` offers each point once.** A voxel is put on a front once for each
  point of the surface it is ever handed, and when two of those fall in the
  same half voxel it came round again holding what it held the first time and
  offered it to its 26 neighbours again, to no effect: half of all the
  offering there was. It is now marked as having offered what it holds.
- **And asks its neighbours three at a time.** The three along x at each of
  the nine places about a voxel, as four floats, with the operations every
  x86-64 has, in the order they were asked one by one. A voxel on a front
  carries where it is in y and z, which was three divisions to work out
  each time it was taken off.
- **The list of where to spread from** is a mark a voxel and not a set of
  coordinates, the search for it looks at sixteen voxels at a time before it
  looks at one, what each voxel is to hold is worked out a line at a time
  and not through a call a voxel, and the write visits only the voxels that
  change.
- **A shape's box is the shape's.** Every form said it was inside the ball
  round its box, 1.733 across where a ball is 1: five times the voxels,
  copied and looked through on every move. A ball now says it is a ball, and
  the others the box that holds their own box once it is turned.
- **A voxel that cannot change is not asked.** Adding moves a voxel toward
  solid and no other way, so a voxel that is solid already stays as it is
  whatever the shape says, and a brick that is all solid is passed over: the
  half of a shape that is inside the body it is set on was being made dense,
  gone through and put back. Taking out, the same of empty.
- **Nor is a block deep inside the shape.** Where the shape's own distance is
  past the end of the band, the join comes to that end whatever the body
  held. A big shape is mostly such blocks, and each of their voxels asked the
  shape how far off it was to be told so.
- **The voxel loop steps over a run of voxels it is not to visit** in one
  step, where it took them one at a time. This is every edit's loop; for a
  brush it came to a hundredth of a stroke's instructions or less (Inflate
  4.213 thousand million to 4.188, Gather 5.557 to 5.491, Polish no change).

Milliseconds a move, `insert_profile <form> <voxels> <soft> 1`, the join
alone, on every core, single runs of one session:

| | Before | After |
|---|---|---|
| Ball, 40 voxels, 3 soft | 18.7 | 8.8 |
| Ball, 40 voxels, 8 soft | 48.3 | 20.8 |
| Ball, 25 voxels, 2.5 soft | 11.0 | 5.2 |
| Box, 30 voxels, 3 soft | 19.1 | 8.2 |
| Cylinder, 30 voxels, 5 soft | 20.7 | 9.5 |
| Cone, 30 voxels, 4 soft | 12.4 | 5.6 |
| Ring, 30 voxels, 3 soft | 12.5 | 6.2 |
| Ball taken out, 40 voxels, 3 soft | 18.5 | 8.2 |
| Box taken out, 30 voxels, 6 soft | 27.7 | 12.5 |
| Ring taken out, 30 voxels, 8 soft | 29.7 | 12.7 |
| Ball, 70 voxels, 3 soft | 31.1 | 19.6 |

On one core, two drags: the ball of 40 joined 3 soft 29.7 to 13.0, hard 7.2
to 3.5, 8 soft 59.8 to 25.3; a box of 40 joined 3 soft 47.3 to 19.4. By
instructions, the ball of 40 joined 3 soft for one drag with its remeshes:
14.84 thousand million to 7.44.

In the application (`what_setting_a_shape_down_costs`, a ball dragged out in
48 moves, a move a frame), the edit phase a frame: median 31.7 ms to 16.6,
and 1532 ms to 974 for the whole drag. The slowest frames are another
matter, and the next paragraph is why: the worst was 63.4 ms before and 52.1
and 74.5 in two runs after.

**The last row of the table, and the slowest frames, are not like for
like.** A soft join is given up, and the shape left joined 2 voxels soft,
when the box it would be worked out in is over 12 million voxels. With every
form's box the ball round its box, that was a ball past 57 voxels joined 3
soft; with a ball's box a ball's it is past 98 (arithmetic, from the box and
the room about it). So a ball between those sizes
now gets the soft join it asked for where it was quietly joined hard, which
is right and costs what a soft join costs. What it costs at that size is
`widen` again, and not its arithmetic: the box the body's distance is
worked out in is the box round a ring on the body's surface, nearly all of
it nowhere near the ring, and it is filled, copied and gone through whole.

**What the join writes.** Each change but one leaves the field as it was to
the bit, held by tests: `widen` against itself as it was, kept in the tests,
on 96 random fields in boxes of every shape, twice in the same working
space; the join with its shortcuts and with every voxel asked, 160 random
joins of every form, a cable's run and a lent body, added and taken out,
with the same undo; and eleven drags of `insert_profile`, whose sum of the
field is the same number before and after for every form but the ball. The
one is the ball's box. The body's distance is worked out in a box of its
own, in coordinates that begin where the box does, and a box that begins
somewhere else rounds differently in the last place: a ball of 40 joined 3
soft differs at 43 voxels of 11 million, by two millionths of a voxel at
most (measured, by writing both fields out and comparing them).

**The crash.** Profiling a big ball stopped the profile: a ball more than
113 voxels from its middle to its edge had a box of more voxels than a copy
of the field may hold, and the core answers that by panicking. That is not
the profile's fault. At the voxel the application opens with that is a ball
of 28 mm, and at the finest it has, 3.4 mm (arithmetic: 113 voxels of 0.25
and of 0.03 mm). A test that drags a ball that far by pointer events, at
half the opening voxel, took the application down on the code as it was. The join now copies the body
a slab of the box at a time, each small enough, and what a voxel comes to
hold does not depend on which slab it is in: held to the bit by a test that
takes the same join in slabs a voxel deep, six deep and forty. With that and
the shortcuts above, a ball of 200 voxels is 64 ms a move where one of 113
could not be made.

On a screen, under Xvfb: a ball dragged out of the starting ball to about a
third of its width, and a box beside it. Both are set down with their soft
joins and nothing in the log. The big ball at a fine voxel was not driven on
the screen; the test that drags one by pointer events is what holds it.

Not done:

- **The soft join's box.** It should be the ring and not the box round the
  ring: worked out in pieces, each a part of the ring with room about it.
  That would also let it use every core, which `widen` does not, and move
  the size at which a soft join is given up, which is a limit on time that
  the time no longer justifies. The pieces would not round as the whole
  does, so it is a change to what is written, in the last place.
- **No limit on how big a shape can be dragged out.** It no longer panics,
  and its cost grows with its size: a ball of 400 voxels is some eight
  thousand bricks of solid, which is a gigabyte (arithmetic). A brush is held
  to 100 voxels by upstream for this reason. A limit on a shape is a limit
  on what can be made, and was left for the maintainer to set.
- **A brick wholly inside a shape** is still made dense and written a voxel
  at a time, to end as one value throughout. It could be made that value at
  once.
- **A shape's distance is asked a voxel at a time** through a call that
  cannot be seen through, for the voxels near its surface. A line of them at
  a time, as the brushes are now done, is the same idea and was not built.
- **Only x86-64** has the three at a time. Elsewhere `widen` asks one
  neighbour at a time, and still offers each point once.

### A shape previewed coarse, and the airbrush and the layers across every core

Asked for by the maintainer on 2026-11-25: inserting was slow, a large paint
brush and above all the airbrush were slow, and could a gesture be tried
against something coarser and applied to the real thing. Measured in release
on the machine above, by two measurements run by hand:
`what_a_move_of_an_insert_costs` (`app/adding.rs`) and `what_painting_costs`
(`app/airbrush.rs`, with `HANI_LAYERED=1` for a stack of five layers, a
spongechop over the paint). Both time the application's own handling of the
messages, so they include the remesh's CPU half and not the GPU's.

**A shape dragged out is previewed, and set down once.** Every move used to
put the body back and join the shape again. Now a move samples the shape's
own distance on a grid 40 cells across and meshes that into the overlay,
translucent, and the join is done when the button comes up
(`app/insert_preview.rs`). The preview does not show the soft join.

| One move of a drag | Before | After |
|---|---|---|
| Ball, 15 voxels from its middle | 6.7 ms | 6.8 ms |
| Ball, 42 voxels | 21.0 ms | 5.9 ms |
| Ball, 81 voxels | 53.8 ms | 5.8 ms |
| Box, 81 voxels | 48.6 ms | 4.8 ms |

**The airbrush a brick at a time, across every core.** Its first version
asked every voxel of the box round the spot, solid and empty space alike,
and took the normal by the trilinear gradient. Now bricks that cannot hold
paint are passed over whole, the normal is six lookups, and the bricks are
worked out on every core (`paint/spray.rs`).

| One frame of the airbrush | Before | After |
|---|---|---|
| 2 mm spot | 1.6 ms | 0.8 ms |
| 5 mm spot | 7.6 ms | 1.9 ms |
| 10 mm spot | 40.2 ms, then 36.8 and 35.1 on reruns | 6.4 ms |

**The layers put together across every core.** Each dirty brick of the
composite was put together one after another; now they are worked out in
parallel and stored after (`Volume::put_the_layers_together`).

| One move of a loaded brush, over five layers | Before | After |
|---|---|---|
| 2 mm | 3.8 ms | 2.4 ms |
| 5 mm | 6.6 ms | 4.6 ms |
| 10 mm | 15.6 ms | 10.3 ms |

Over one plain layer the brush is 1.8, 3.7 and 7.7 ms at those sizes, and
was not changed. What a graphics card adds to any of these, the upload and
the draw of the bricks remeshed, was not measured: there is none here.

**What a stroke deposits (2026-11-25), a cost and not a gain.** A stroke
now keeps two numbers a voxel, the most any stamp gave and what it has
deposited, so that its passes add up where they overlap
(`paint/stroke.rs`). One move of a loaded brush over one plain layer, two
runs of each build back to back, on a machine whose runs of one build
differed by up to 2 ms:

| One move of a loaded brush, one layer | Before | After |
|---|---|---|
| 2 mm | 2.2, 3.2 ms | 2.8, 3.8 ms |
| 5 mm | 5.3, 6.3 ms | 6.5, 5.5 ms |
| 10 mm | 10.8, 12.9 ms | 13.9, 15.4 ms |

About a fifth more at 10 mm, by the means of the two. The airbrush does
not take this path and was not changed.

**A decal drawn while it is dragged, and laid once (2026-11-25).** It
was dabbed again at every move, and each dab asked every voxel of the
cube round it. Now a move draws it on a grid cast onto the surface, and
the dab, which passes over bricks with no surface and works across every
core, is laid when the button comes up (`app/decal.rs`,
`paint/decal.rs`). `what_a_decal_costs`, release build:

| A decal across | One move, before | One move, after | Laid on release |
|---|---|---|---|
| 4.5 mm | 3.4 ms | 2.8 ms | 4.9 ms |
| 11 mm | 15.0 ms | 7.3 ms | 9.1 ms |
| 21 mm | 57.6 ms | 10.8 ms | 12.9 ms |
| 41 mm | 261 ms | 15.5 ms | 27.4 ms |

**And a crash.** A drag toward the horizon of the surface pressed on asked
for a shape with no end, and a test that dragged 3,000 pixels past the model
was killed by the kernel for memory. A shape is now held to 160 voxels from
its middle, twice the largest brush (`MAX_INSERT_VOXELS`). Since 2026-11-28
the bound comes from the memory there is: see `app/placed.rs`.

## A pass over the cores and the graphics card (2026-11-26)

Asked by the maintainer: are we using all our cores, is there a way to test
how many a given PC should use, and are we doing all we can on the graphics
card. Rayon reads `RAYON_NUM_THREADS`, so each instrument was run with 1, 2
and 4 threads. Milliseconds; the sculpting rows are medians a frame of
`what_a_stroke_costs` on the ball at a sixteenth of a millimetre.

| Before this pass | 1 thread | 2 | 4 | 4 against 1 |
|---|---|---|---|---|
| Sculpting stroke, the edit | 8.77 | 4.52 | 2.46 | 3.6 times |
| Sculpting stroke, the remesh | 4.71 | 2.25 | 1.35 | 3.5 times |
| Paint brush, 10 mm, a move | 12.8 | 13.4 | 9.8 | 1.3 times |
| Airbrush, 10 mm, a frame | 12.8 | 8.7 | 8.6 | 1.5 times |
| Decal dragged, 41 mm, a move | 17.0 | 17.2 | 17.3 | none |
| Decal laid, 41 mm | 68.7 | 40.4 | 30.5 | 2.3 times |

Sculpting used the cores well. Painting did not: the paint brush wrote its
bricks one after another on one thread, the airbrush and the decal worked
out what to lay across cores and then wrote it on one, and the decal's
preview cast its rays on one.

**Paint written across cores** (`Volume::edit_paint_across_cores` in
`paint/field.rs`, since issue 667 `edit_paint_bricks`). The sculpting
edit's way: the paint bricks a stamp reaches are lifted out of the field,
each written on whichever core with its own state (a stroke's coverage of
it, a spray's amounts), and put back with the undo record. Each brick is written by one hand from what it held,
so what it holds afterwards is what the serial edit leaves, to the bit: a
property test holds the two to it for any box, in a stroke and out of one,
undo included, and every stroke test that compares to the bit still holds.
The drybrush's and the sponge's cache of the surface's curvature, which was
in cells, is in atomics, so that a stamp that reads it can be shared out;
two cores that work out the same cell at once get the same number. The
stroke, the airbrush and the decal all take this path.

**The decal's preview cast across cores.** 2401 casts along the view.

**A paint edit marks only what it changed.** It marked the box round
everything it changed, and every brick in that box was remeshed. Measured
with `paint_profile` (below), 10 mm, four threads: 762 bricks remeshed a
stamp before, 458 after, and the remesh 20.7 ms before and 16.4 after.

**A stamp passes over a brick it cannot reach.** Nothing further than the
radius times the square root of two from the path is reached (a radius
across, a radius deep), so a brick whose middle is further than that and
half its diagonal is not opened. It did not change these numbers, the
corners of the box round a stamp on a ball holding little surface, and it
is kept: it costs a subtraction a brick and the tests hold it to the bit.

| After | 1 thread | 2 | 4 | 4 against 1 |
|---|---|---|---|---|
| Paint brush, 10 mm, a move | 11.3 | 8.3 | 5.1 | 2.2 times |
| Airbrush, 10 mm, a frame | 12.5 | 6.7 | 4.2 | 3.0 times |
| Decal dragged, 41 mm, a move | 18.4 | | 6.1 | 3.0 times |
| Decal laid, 41 mm | 75.7 | 43.5 | 22.5 | 3.4 times |

### How many threads a machine should use

Unless told otherwise the pool has a worker for every thread the machine
has. Nothing held one back for the window, and nothing needs to: the
window's thread waits while the pool works. What cannot be known in advance
is where more threads stop paying: a second thread on a core that has one
(hyper-threading) gives far less than a core, and a small efficiency core
less than a large one. So it is measured.

`hani_core::calibrate` times a stroke's kind of work (a ring of
sculpting stamps, each remeshed, and a ring of paint stamps, on a ball at
a sixteenth of a millimetre) in a pool of 1, 2, 4 and so on up to every
thread, after a warm-up, and recommends the fewest threads within three
parts in a hundred of the fastest.

```bash
cargo run --release -p hani-core --example cores
```

On the build machine, twice: 1 thread 822 and 827 ms, 2 threads 490 and
467, 4 threads 251 and 267; four recommended. In the application,
*Measure* in Preferences runs it off the window's thread and sets *Worker
threads* from it; on the same machine, a debug build drawing its own window
on the CPU, it found 1042, 645 and 604 ms, a flatter curve than the bare
core's, which is what measuring where the work is done is for. *Worker
threads* is `cores.threads` in `settings.conf`, and the pool is sized from it
once, as the application starts (`app/cores.rs`).

### The graphics card

It draws, and does nothing else: there are no compute shaders. Every edit,
the meshing, the layers put together and the occlusion are on the CPU, and
now spread across it. What could move, in the order it would be worth
doing:

1. **Paint looked up by the card, not carried by the mesh.** A paint stroke
   changes no shape, yet the surface is meshed again to carry its colours
   to the vertices. `paint_profile`, four threads, a 10 mm stamp at a
   sixteenth of a millimetre: 40.7 ms of stamp and 16.4 ms of remesh;
   2 mm, 2.9 and 2.1. A paint field the fragment shader reads, a brick at
   a time, would drop that remesh and sharpen the paint, which is now as
   fine as the mesh's vertices. Its cost is memory on the card: a dense
   brick of paint is 128 KB, and a fully painted figure at that voxel is
   thousands of them, so it wants the band packed and not whole bricks.
   A piece of work in its own right; not begun.
2. **The edits and the meshing as compute** (issue 59). Not attempted,
   for the reasons in the section below, which stand: the CPU paths are
   held to the bit by their tests, they now scale with the cores, and a
   compute path here would run on the CPU and say nothing about a card.
3. **Timing what the card does.** iced makes the device with no optional
   features, so there is no timestamp query, and the card's share of a
   frame is seen only as the interval between frames in the replay.

Nothing in this section was measured on a graphics card; the build
machine has none.

### Paint carried onto a sculpted surface (2026-11-27)

New work in a sculpting stroke over paint: after each pointer event's
stamps, each voxel that has come into the band since the stroke began and
holds no paint takes the paint along its normal (`paint/carry.rs`). Measured
with `what_carrying_paint_costs` (`app/paint_carry.rs`, run with `--ignored
--nocapture`) on the build machine, the dev profile, which is optimized
here: 60 pointer events of a Draw stroke over the default ball coated red,
the time in the carry against the event's whole handling, which includes
one carry.

| Brush radius | First version | Saturated bricks passed over | Whole event, after |
|---|---|---|---|
| 3 mm | 0.23 ms | 0.18 ms | 1.03 ms |
| 10 mm | 1.26 ms | 0.63 ms | 1.95 ms |

The first version read every voxel of a stamp's box through the volume's
brick map; the second passes over a brick that is saturated throughout,
which has no voxel in the band and is most of the box, before asking after
its paint, and reads a dense brick's voxels directly. A body with no paint
costs the carry one look at each layer's field and nothing more.

### The lights: a fragment shader that does more (2026-11-27)

Issue 203, stage one, replaced the matcap lookup (`hani_gpu::lights`) with
four lights' worth of a wrapped diffuse term and a GGX highlight at every
pixel of the model, a reflection of the surrounding for what reflects, and
a hash for a metallic's flakes. **Measured on a graphics card**, unlike the
rest of this document: an NVIDIA GeForce GTX 1650 Ti (Max-Q) laptop, Vulkan,
driver 620.70.06. The instrument is `what_the_lights_cost` in
`crates/hani-gpu/tests/offscreen.rs` (run with `--ignored --nocapture`): a
smooth ball filling most of a 1920 by 1080 target, the median of 120
frames from submit to done. "Before" is `origin/main`'s `sculpt.wgsl` put
in place of the new one for the run and taken out again; the clock of a
laptop's card wanders, so each row is three runs' medians.

| Surface | Before | After, first version | After |
|---|---|---|---|
| Bare clay, default rig | 0.61, 0.69, 0.74 ms | 2.28 ms | 1.41, 1.46, 1.51 ms |
| A metallic, with flakes | (drawn as clay is) | 2.54 ms | 1.94, 1.96, 1.97 ms |

So the model costs about 0.8 ms more a full-screen frame on this card, in
a budget of 16. What took the first version's 2.28 down: a light that is
off (the default rig has two) skips the rest of the loop; one that casts
no highlight (the default fill) skips the GGX term; a camera light skips
the turn by the view matrix; a power of 3 is a cube; and the surrounding
is not worked out at all for a surface that reflects nothing, which bare
clay and unvarnished paint are. The matcap path kept in the shader for the
test runs at 0.88 to 1.14 ms, slower than the same arithmetic was in the
old shader, which is the price of the larger shader around it and is paid
only in that test.

### Finishes that blend: the stack, the mesher, the vertex (2026-11-28)

The finish became four amounts a voxel put together up the stack beside
the colour, blended to each vertex by where it is in its cell, and four
more bytes a vertex (`paint/finish.rs`, and `PAINT-RACK.md` section 8,
"After use: finishes that blend"). The stack is put together at every
stamp for the bricks it touches, so it was measured with a new instrument,
`what_putting_the_layers_together_costs` (`paint/layer_tests.rs`, run with
`cargo test --release -p hani-core -- --ignored ... --nocapture`): a ball
12 mm across at 0.25 mm, a red coat under each stack below, every painted
brick put together again, then every brick meshed; fifteen runs of each,
on one thread (`RAYON_NUM_THREADS=1`), the least. The build machine was
shared with other builds (a load of 8 to 48 on 12 cores), so the before
and after test binaries were run in turn, four rounds each, twice, and the
least of all of them is quoted; between rounds a time moved by a fifth.

| Stack | Put together, before | After | Meshing, before | After |
|---|---|---|---|---|
| Half a coat of paint over it | 16.8 ms | 16.7 ms | 7.7 ms | 8.8 ms |
| And a gloss varnish over all | 25.9 ms | 24.6 ms | 8.2 ms | 12.7 ms |
| A metal, half a coat of glaze over it | 217.7 ms | 224.2 ms | 7.6 ms | 12.3 ms |
| And a gloss varnish over all | 224.2 ms | 231.0 ms | 8.2 ms | 13.0 ms |

Putting the stack together costs what it did, within the noise; the
glaze's rows are its occlusion, as before. Two things were found on the
way. A first version shared the per-voxel work between a colour-only loop
and a loop with the finish through closures, and the colour-only loop
then took 21 ms where it had taken 16: the closure, called from two loops,
was no longer inlined. The plain loop is now written out as it was. And
rounding a byte with `round()` is a call into the maths library on this
target; the finish adds a half and truncates.

Meshing a painted body costs more: the colour
blended by the vertex's place in its cell, 1.1 ms more over the ball, and
the finish read and blended at every vertex of a body with a varnish or a
metal, 4.5 ms more. Over a stroke only the bricks it touches are meshed,
about a hundredth of the ball's.

**The vertex**: 12 bytes of attributes where there were 8 (the finish's
four amounts, a third `Unorm8x4`; byte 3, the old code, is spare). A
buffer pair is 132 MB of attributes at 11 million vertices, from 88, and
660 MB a pair in all, from 616 (arithmetic). **On the graphics card**
(the GTX 1650 Ti of the section above, `what_the_lights_cost`, three runs'
medians each), the metallic ball filling a 1920 by 1080 target took 1.71,
1.71 and 1.73 ms a frame before and 1.79, 1.82 and 1.99 after; bare clay
1.26 to 1.36 before and 1.31 to 1.82 after, the 1.82 one run of three. So
about 0.1 ms more a full-screen frame for a metal, and nothing that can be
told from the card's own wander for bare clay.

### The rolling ball: what paint reads the shape by (2026-11-28)

The Glaze, Wash and Contrast layers pooled by six rays of occlusion
worked out at each voxel as the stack was put together; the drybrush and
the sponge read the field's one-cell curvature at each voxel of a stamp.
Both are replaced by a ball rolled over the surface (`paint/ball.rs`),
read from a lattice of distances built once and kept beside the body
(`paint/far_field.rs`). So the work moves: a voxel's reading is a few
lookups instead of rays, and the lattice is built when first read and
worked out again round what a stroke changed when it ends.

The instrument is `cargo run --release -p hani-core --example
shape_costs`: a figure 30 mm tall (legs, body, arms, head, five folds
round the body and fine grooves over the head) at 0.25 and at 0.1 mm a
voxel. **Before** is the same file, less the relief's lines, run as a
test on the tree before the change (`2cc187e`). The build machine (12
threads, no graphics card) had other work on it: a load of about 30
for the before and 6 to 14 for the after, so the before is the slower for it
by an amount this cannot say. Release builds; times are the best of two
or three runs.

The figure at 0.1 mm (145 dense bricks, 18.1 MB of field):

| What | Before | After |
|---|---|---|
| The relief for a ball of 1 mm (the usual *Pooling reach*), 1 / 2 / 4 / 8 / 12 threads | none kept | 1330 / 681 / 424 / 295 / 307 ms, 17.6 MB |
| The relief for a ball of 0.5 mm (a 1 mm drybrush) | none kept | 5637 / 3334 / 1727 / 1126 / 1300 ms, 59.2 MB |
| The relief for a ball of 2 mm (a 4 mm drybrush) | none kept | 378 / 199 / 192 / 147 / 109 ms, 8.4 MB |
| The first put together of a wash over all of it, 624 bricks | 229 ms | 447 ms, the 1 mm relief built in it |
| The whole stack put together again, 1 / 2 / 4 / 8 / 12 threads | 851 / 406 / 370 / 264 / 270 ms | 314 / 166 / 101 / 95 / 90 ms |
| So a brick of a wash put together, one thread | 1.36 ms | 0.50 ms |
| A sculpt stamp with a wash in the stack, with its put together | 33.4 ms | 16.7 ms |
| The end of that stroke (twelve stamps round the body) | 2 ms | 392 ms (358, 295, 525) |
| A drybrush stamp, 1.5 mm brush, 1 / 12 threads | 4.88 / 2.98 ms | 5.30 / 3.25 ms |
| A drybrush stamp, 5 mm brush, 1 / 12 threads | 44.7 / 13.8 ms | 41.1 / 10.9 ms |
| A sponge stamp, 1.5 mm brush, 1 / 12 threads | 4.89 / 3.03 ms | 6.31 / 3.82 ms |
| A sponge stamp, 5 mm brush, 1 / 12 threads | 42.5 / 23.9 ms | 47.6 / 14.6 ms |

At 0.25 mm (28 dense bricks) the same rows read: relief of 1 mm 579 /
297 / 293 / 192 / 198 ms and 8.7 MB; first put together 49 ms before
and 205 after; whole stack 113 / 57 / 63 / 47 / 28 before and 52 / 27 /
17 / 19 / 20 after; sculpt stamp 15.6 before and 6.7 after; stroke's
end 1 before and 239 after; gated stamps within a few hundredths of a
millisecond of before, either way.

So: putting a wash together is about three times faster, a sculpt stamp
under a wash twice as fast, and a gated stamp the same, once the relief
is there. What is paid for it:

- **The first read of a ball** builds its lattice whole: 0.3 s for the
  pooling's ball on this figure at 0.1 mm on 8 threads, more for a small
  ball (1.1 s for the 0.5 mm ball a 1 mm drybrush reads). That is the
  first stamp of a new brush size, or turning on a wash. Radii are taken
  to a sixteenth of an octave and the last two kept, so dragging a brush's
  size does not build one a step. **Not done:** building only the blocks
  near the stamp.
- **The end of a stroke that changed the shape** works the relief out
  again round the bricks it wrote, and puts together again the pooling
  layers near them. The ring here goes round the whole body, so the box
  round what it wrote is most of the figure: 392 ms. A stroke over one
  place costs less, by how much less of the figure the box holds; this
  did not measure one. Built whole, it took 1134 ms at 0.1 mm (measured
  before the patch, on the lattice as it then was); the brief said to
  patch if a whole build cost more than about 100 ms, and it does.
- **Memory**: 17.6 MB for the pooling's ball on a field of 18.1 MB at
  0.1 mm, 59 MB more while a 1 mm drybrush is in hand.

What took the build down, each measured on the 0.5 mm ball at 0.1 mm on
4 threads: flooding each side of the closing only over the blocks on its
own side of the surface, which halved it (4.8 s to 2.4 s of floods);
taking the lattice's blocks node by node, not every block within reach
of a block with a point in it (6060 blocks to 2131); and a reach of a
node and a half past the radius, not three. Tried and dropped: a
lattice a third of the radius in eighth-octave steps, five times faster
again for the small ball (7.5 s to 0.5 s with the above), which read a
trench and its mirror image 0.09 mm apart; see `paint/ball.rs`. The
lattice is a quarter to an eighth of the radius apart, which for the
radii timed here is the same lattice a third to a sixth gave.

**Threads.** The relief's build scales to 8 threads on this machine
(1330 ms on one, 295 on eight, 307 on twelve, for the 1 mm ball), as the
put together (314 to 95 to 90) and the gated stamps do. *Measure* in
Preferences (`hani_core::calibrate`, `cargo run --release -p hani-core
--example cores`) recommended 8 of 12 twice on the same machine the
same hour (1 thread 824 and 793 ms, 8 threads 194 and 197, 12 threads
266 and 297). The new work would choose the same count, so the trial is
left as it was and no setting is added.

#### The rolling ball, round two: built only where it is read

The coordinator's condition, of round one: the first read of a ball over
the whole body (0.3 s for the pooling's, 1.1 s for a 1 mm drybrush's) and
the end of a sculpt stroke (0.4 s) are hitches a painter feels. Round two
works the relief out only where it is read, a chunk of sixteen nodes (six
bricks at the least) at a time, each from the volume round it alone, and
keeps it. The instrument's second part:

```bash
HANI_SHAPE_ROUND_TWO=1 cargo run --release -p hani-core --example shape_costs
```

On the figure at 0.1 mm, on the final tree of round two (the seam mended
and the convexity read through its own small ball). **The build machine
was shared with other work throughout, at a load of 18 to 37 on its 12
threads**, so every number here is slower than the machine alone would
give, by an amount this cannot say, and two runs of the same build an
hour apart differed by more than the changes between them: chunks of
three bricks, at a load of 28 to 38, measured worse than both one and six.

| What | Round one | Round two, chunks of one brick (load 18) | Round two, chunks of six bricks (load 24), kept |
|---|---|---|---|
| A 1 mm drybrush's first stamp, never used | 1.1 s (the whole body's relief, 8 threads, load 6) | 1831 ms; later 20 on average | 4742 ms; later 1.4 on average |
| A 1.5 mm drybrush's first stamp | as above | 2933 ms; later 74 | 3257 ms; later 22 |
| A 5 mm drybrush's first stamp | 0.15 s and more | 1373 ms; later 33 | 696 ms; later 17 |
| A sponge's, 1 / 1.5 / 5 mm | as the drybrush | 1612 / 2902 / 1556 ms | 2612 / 3758 / 647 ms |
| The first wash, on the head (465 bricks dirty) | the whole body, 447 ms | 6996 ms | 1421 ms |
| Then on all of it (576 bricks) | | 112 ms | 116 ms |
| The end of a local sculpt stroke (four 5 mm stamps) over a wash | not measured (a ring round the body: 392 ms) | 3005, 2528, 2985 ms | 1115, 1007, 1213 ms |

Round one's own instrument, on the final tree with chunks of one brick,
at the same load: the whole relief for a 0.5 mm ball at 0.1 mm took 45 s
on one thread and 16 s at best (round one: 5.6 and 1.1 s); for the 1 mm
pooling ball 81 s and 10 s (round one: 1.3 and 0.3 s); the first put
together of the whole stack 19.8 s (447 ms); the whole stack put together
again 1115 ms on one thread (314 ms), the blended depth reading eight
nodes where round one read the nearest; a sculpt stamp under a wash
67.5 ms (16.7 ms).

So it is not done, and is worse than round one: a first stamp costs more
than round one's whole build of the same ball, a stroke's end over a wash
several times more, and a read of the depth about three times more. "Later stamps ... at most" is a stamp that walked
into chunks not yet worked out.

What costs is the chunks' margins. Each chunk is worked out from the
volume round it alone, so that it is the same whichever was asked for
first; the lattice floods the ball's reach round each chunk and the
closing the reach and the convexity's stencil, and throws that away: a
chunk of sixteen nodes with a margin of seven floods about six times its
own nodes (arithmetic). Before the seam was mended (a closing chunk was
worked out over a lattice not yet covered at its far side) the first
stamps measured 342 to 1034 ms at a load of about 30; covering the lattice
past every chunk, and the convexity's own small ball (a second flood a
chunk), cost the rest. Tried: chunks of two bricks (1.6 s for the 1 mm
drybrush's first stamp, 2.2 s for the 5 mm one, before the seam was
mended) and of one brick (0.85 and 4.8 s); sixteen nodes follow the ball.
Building the lattice's block index once a cover, not once a chunk,
changed nothing measurable.

Not tried, and what would: one flood over all the chunks a cover is
missing, margins shared. It is order-independent only if the flood is
exact, and jump flooding is not quite (a node near a tie can take a
different point with different neighbours), which is why each chunk is
its own. An exact flood within the band (a brute nearest within reach,
per node) would allow it. And working a stamp's chunks out off the
window's thread, the stamp painting with the relief it has meanwhile.

The flood of the ball rolled inside is gone (its job, what stands up, is
the convexity now), and with it one flood a ball; the convexity's number
took its place a node, so a closing holds as much as it did (arithmetic).

#### The rolling ball, round three: one flood a read, and never on the window's thread

The coordinator's brief for round three: the look of round two kept to
the pixel, and the cost mended. Targets: no frame or stamp on the
window's thread spends more than 5 ms on the relief; the whole figure at
0.1 mm ready within 3 s of asking for a 1 mm ball; the chunks under a
local sculpt stroke ready within 300 ms of its end.

What changed:

- **One flood for everything missing.** What a read is missing is
  gathered and flooded once over the union of its chunks and their
  margin, and filed into the chunks; the margins are shared. What a chunk
  holds does not depend on which others it was worked out with: a closing
  worked out a stamp's width at a time reads the same as one worked out
  at once to the bit (`chunks_meet_without_a_seam`, measured 0 mm and 0
  apart), and so does one worked out in the background
  (`background_tests`). Jump flooding needed one pass more at a step of
  one to be so; round two's two more (at two and one) were tried and read
  the same, and cost a third of the flood. The ball's centres are flooded
  only into blocks within a cell of the surface's inside (the blocks
  deeper in were a fifth of the flood).
- **On a pool of its own.** A job is the field copied (a millisecond's
  worth of bricks a frame, then sent), worked out on a rayon pool of the
  relief's own, and filed when a frame finds it done. On the pool every
  other work runs on, a frame that put a wash together queued behind it.
  The pool's size is the thread tuning's (`cores.threads`); no new setting.
- **Stamps wait, films lie flat.** A drybrush or sponge stamp whose
  relief is not ready is kept and laid when it is; a film put together
  before its relief lies flat and is put together again, a brick a frame,
  as it arrives (the bricks round it only meshed again). Entering Paint
  asks for the whole body; the end of a sculpt stroke sends the chunks it
  touched off and goes on reading the old ones meanwhile.

The instrument's third part, with the frame at 60 a second:

```bash
HANI_SHAPE_ROUND_THREE=1 cargo run --release -p hani-core --example shape_costs
```

On the figure at 0.1 mm, on the build machine's 12 threads, **shared with
other work at a load of 4 to 8** the whole time; five runs of the
instrument (each the best of five inside it, and the worst frame of
them), the range of the five given:

| What | Round one | Round two (load 24) | Round three (load 4 to 8) |
|---|---|---|---|
| The whole body for a 1 mm ball, at once | 0.3 s | ten to thirty times round one | 284 to 308 ms |
| The whole body for a 0.5 mm ball, at once | 1.1 s | as above | 1138 to 1222 ms |
| The whole body for a 2 mm ball, at once | not measured | not measured | 109 to 120 ms |
| The whole body for a 1 mm ball, asked in the background | the window waits | the window waits | ready in 425 to 460 ms; the window's thread at most 1.65 to 1.84 ms a frame on it |
| A 1 mm drybrush's first stamp | 1.1 s on the window's thread | 4742 ms on it | laid 86 to 121 ms after; the window's thread at most 2.32 to 3.25 ms a frame |
| A 5 mm drybrush's first stamp | 0.15 s and more | 696 ms | laid 121 to 154 ms after; at most 1.17 to 1.38 ms a frame |
| The end of a local sculpt stroke over a wash, on the window's thread | a ring round the body: 392 ms | 1007 to 1213 ms | 1.0 to 1.1 ms |
| The chunks under it ready | with the end | with the end | 256, 256, 257, 274 and 415 ms after |
| The wash put together again where they arrived | with the end | with the end | done by 983 to 1165 ms, a brick a frame; at most 17.5 to 20.6 ms a frame |

Before this round's last changes, at a frame of 4 ms and a load of 6 to
8, the same instrument read the stroke's chunks ready 542 to 573 ms after
(that measure then waited for the wash too) and a frame putting the wash
together again at 20.5 to 26 ms, four bricks and their neighbours a
frame; at 94 ms when every waiting brick was put together at once. With
two milliseconds of copying a frame, the frame that asked for a
drybrush's first stamp took up to 6.65 ms; with one, up to 3.25.

**Met:** the whole body in about 0.45 s against 3 s; the relief at most
3.3 ms of any frame and nothing of a stamp; the stroke's end 1 ms.

**Not met, and by how much:**

- **A frame that puts a waiting wash together again takes 17.5 to 20.6 ms
  at worst.** It is one brick a frame, the least there is (until issue 936). A dense brick
  of the wash on this figure (7,000 to 13,600 voxels that pool) took a
  median 7 ms and 15 to 17 ms at the slowest of some three hundred,
  measured, with its creases read across every core first (25 ms read in
  turn). Of that the reading of the relief is 1 to 2.5 ms, measured, and
  putting the stack together the rest, 2 to 6 ms a brick: the same work
  every paint stroke over a wash does on the window's thread, not this
  round's. What would mend it: putting a brick together across the cores,
  or off the window's thread as the relief now is.
- **The chunks under a local stroke were ready in 256 to 274 ms in four
  runs and 415 in the fifth**, against 300. The flood over the stroke's
  chunks and their shared margin, which covers some two thirds of the
  torso's blocks for a 1 mm ball, is the cost: on one thread the far
  flood took 1.3 s and the closing's 1.5 s of a 2.6 s job, measured.
- **In a browser** the relief is worked out on the window's thread a
  chunk a frame. Eighty chunks worked out together took 2.6 s on one
  thread natively, measured, so a chunk is some 33 ms of a frame or more
  (arithmetic), not a few. Not measured in a browser; a web worker would
  mend it.

The charts drawn on the final tree match round two's to the pixel
(`balls`, `flats`, `folds` and `thin`: 0 pixels differ, by ImageMagick's
`compare -metric AE`).

### Smooth that reaches, and Smooth all over (2026-11-29)

Asked for by the maintainer on 2026-11-29: *"Also smooth doesn't seem
strong enough."* The Smooth brush blended a voxel toward its six
neighbours, which is diffusion: a form `L` voxels across took on the
order of `L²` stamps to go, whatever the brush's size. A stamp of Smooth
now also moves the surface toward a copy of itself smoothed over a reach
of half the strength times the radius, worked out on a coarse grid
(`brush/reach.rs`; the method is in its module comment). As first
opened it cost: a big or strong Smooth stamp held the window two to eight
times as long as it did. Round two, below the first tables, brought that
down; one of the four marks set for it is not met by the least of the
measurements.

The instrument for what it does is `cargo run --release -p hani-core
--example smooth_reach`: a ball of radius at least 40 voxels with a half
ball on it, a stroke across the bump with a brush three times the bump's
width, counted in strokes until the bump is half its height; then how far
the ball's surface away from the bump came in (the shrink), and how many
voxels of the band are off a distance field (a gradient length more than
a tenth from one). Before is main at `7819d8d` with the same example
copied in. The numbers are in voxels and come out alike at 0.25 and at
0.1 mm a voxel, because the fixture is made in voxels; the 0.1 mm rows
are left out here.

| bump voxels | brush radius voxels | strength | passes to half, main | now | shrink at half, main | now | band off one at half, main | now |
|---|---|---|---|---|---|---|---|---|
| 2 | 3 | 0.4 | 1 | 1 | 0.01 | 0.01 | 29 of 800 | 29 of 800 |
| 2 | 3 | 0.8 | 1 | 1 | 0.02 | 0.02 | 31 of 799 | 31 of 799 |
| 5 | 7.5 | 0.4 | 6 | 6 | 0.07 | 0.07 | 640 of 4503 | 640 of 4503 |
| 5 | 7.5 | 0.8 | 3 | 2 | 0.07 | 0.06 | 642 of 4503 | 247 of 4405 |
| 10 | 15 | 0.4 | 23 | 9 | 0.20 | 0.15 | 8069 of 19914 | 1260 of 17494 |
| 10 | 15 | 0.8 | 12 | 1 | 0.21 | 0.01 | 8208 of 19996 | 158 of 17126 |
| 20 | 30 | 0.4 | 94 | 4 | 0.42 | 0.02 | 61627 of 101887 | 0 of 66215 |
| 20 | 30 | 0.8 | 47 | 2 | 0.42 | 0.11 | 61653 of 101911 | 76 of 65920 |

Both shrinks are at the same detail taken, half the bump. A plane under
60 stamps of the new Smooth (`smooth_reach plane`) moved at most 0.021
voxels, at a radius of 30 and strength 0.8.

**What a stamp costs.** `smooth_reach cost`: a stamp of Smooth on the top
of a ball four radii across, the least and the median of 30, and the
processor time a stamp from `/proc/self/stat`, with `RAYON_NUM_THREADS=4`.
Before and after run one after the other, twice; the build machine (12
threads, an i7-10850H) had a load of 10.6 to 11.2 for these. The second
run of each:

| brush radius voxels | strength | least ms, before | after | median, before | after | processor ms, before | after |
|---|---|---|---|---|---|---|---|
| 12 | 0.4 | 0.152 | 0.249 | 0.164 | 0.318 | 0.00 | 0.33 |
| 12 | 0.8 | 0.150 | 2.522 | 0.159 | 4.005 | 0.17 | 12.33 |
| 30 | 0.4 | 0.681 | 3.979 | 0.913 | 5.960 | 3.83 | 22.83 |
| 30 | 0.8 | 0.665 | 4.072 | 1.148 | 5.446 | 4.50 | 11.17 |
| 48 | 0.4 | 1.839 | 5.846 | 2.777 | 6.676 | 11.00 | 29.17 |
| 48 | 0.8 | 3.339 | 4.086 | 6.119 | 4.586 | 12.67 | 20.33 |

The first brush, 12 voxels at 0.4, reaches 2.4 voxels, under
`LEAST_REACH`, and is the old stamp; its 0.15 against 0.25 ms is the
first run's 0.146 against 0.147 the other way round, which is noise.

`what_a_stroke_costs` (`app/replay.rs`), which now strokes with Smooth
as well as Draw, at its strength of 0.5, the before on main's tree with
the same Smooth rows added. Load 14 to 18 for the before, 10.6 to 17
for the after. Milliseconds a frame:

| Stroke | edit median, before | after | edit 95th, before | after | timed median, before | after |
|---|---|---|---|---|---|---|
| The ball, 0.25 mm, 3 mm brush | 0.20 | 1.62 | 0.35 | 2.13 | 1.08 | 2.43 |
| 0.0625 mm, 3 mm brush | 2.99 | 6.37 | 3.88 | 7.60 | 5.91 | 8.94 |
| 0.0625 mm, 3 mm, 8 events a frame | 7.43 | 21.88 | 9.00 | 23.88 | 10.29 | 25.15 |
| 0.0625 mm, 8 mm brush | 0.007 | 0.007 | 23.4 | 66.3 | 1.22 | 1.18 |

The 8 mm brush's worst frame went from 38 to 85 ms of edit. So a Smooth
stroke with a large brush on a fine model, the case the maintainer's
words were about, now drops frames where it did not, and with eight
pointer events a frame it is past a 60 Hz frame on this machine, where
it was within one. Draw is unchanged (its rows: 0.30 and 0.31 ms on the
ball, 3.11 and 3.08 ms at 0.0625 mm).

Where the time goes, from a probe on a quieter moment (one thread pool
of 12, a ball, best of 20): at a radius of 48 and strength 0.8, the
coarse copy took 2.3 ms of a 6.0 ms stamp, and at 30 and 0.4, 1.0 of
3.4. The rest is the write, which reads the copy between cells for every
voxel it moves and does not go four voxels at a time as the other
brushes' runs do.

Tried, and kept or dropped, measured with `smooth_reach`:

- **Cells of two voxels at the least.** A brush of 12 voxels at 0.4,
  which took the reach while the least reach was 1.5, had cells of one
  voxel, a grid as fine as the field: its stamp went from 27 to 6 ms
  least (load 30, so the ratio and not the numbers).
- **The kernel cut at one and a half widths, not two.** No row of the
  bump table changed its passes; the shrink at radius 30 and 0.8 went
  from 0.04 to 0.11 voxels, still under the old brush's 0.42.
- **Cells of one and a half widths, not two**, dropped: a third
  cheaper, and that ball shrank 0.43 voxels.
- **Four lanes for the reads between cells** (a `Vec4` cell): kept; the
  probe's stamp at radius 30 and 0.4 went from 9.5 to 3.4 ms, though the
  load moved as well, so not all of that is it.
- **Handing a grid to the cores only past 32,768 cells**, not 4,096:
  kept with the above, not measured on its own.
- **The wider smoothing from a reach of 2.5 voxels, not 1.5.** At 1.5
  the brush the application opens with, 12 voxels at 0.4, took the
  reach and cost ten times what it did; at 2.5 it is the old stamp, and
  a bump a third of a brush 7.5 across at 0.8 takes two passes and not
  one.

**Round two (2026-11-30): the cost brought down.** The tables above are
the pull request as first opened, and it was held back for them. What
was done, in `brush/reach.rs` and `brush/runs.rs`:

- **Runs of four.** A reaching stamp went voxel by voxel. Now the write
  goes four voxels at a time (`Further::write_four`), to the bit, and a
  four whose voxels all sit at an end of the band with their six
  neighbours there too, most fours of a run, is the blend and no more.
- **A copy kept for three stamps**, made ahead along the stroke by twice
  the last stamp's travel, used while the stamp's box is inside it and
  the field's count of writes says nothing else has written it.
- **The blur makes only the cells read**, and a row along X of one value
  once.
- **The copy on one core**, but for its reading of a large box, which
  goes across the cores in one pass. The copy across the cores in seven
  passes, as it was first, was probably part of what made the first
  measurements above as bad as they were on a loaded machine: each pass
  waits for its slowest core.

`what_a_stroke_costs`, main and this branch run one after the other in
rounds (each run a build of its own tree, so a round is several minutes
apart), the least of the four and their median, ms a frame. **The build
machine was loaded throughout, at a load of 19 to 38**: other work on it varied
by several times within a round, as the Draw rows (whose code did not
change) show. The least of four is the nearest to an unloaded figure
this machine could give.

Four rounds of the round-two code without its last change (load 19 to
38 at the rounds' starts), ms a frame:

| Stroke | kind | edit median, main: least, median | branch: least, median | edit 95th, main: least, median | branch: least, median |
|---|---|---|---|---|---|
| The ball, 0.25 mm, 3 mm brush | Smooth | 0.208, 0.273 | 0.362, 0.565 | 0.37, 0.72 | 2.79, 3.43 |
| | Draw | 0.349, 0.426 | 0.315, 0.417 | 0.53, 1.09 | 0.49, 0.56 |
| 0.0625 mm, 3 mm brush | Smooth | 2.94, 5.42 | 3.19, 3.60 | 6.67, 15.27 | 6.18, 7.02 |
| | Draw | 5.00, 6.83 | 3.11, 4.67 | 15.19, 29.08 | 4.46, 12.61 |
| 0.0625 mm, 3 mm, 8 events a frame | Smooth | 7.42, 17.36 | 8.42, 13.73 | 8.31, 44.01 | 17.62, 24.82 |
| | Draw | 11.05, 20.61 | 7.74, 11.61 | 23.88, 44.78 | 12.92, 25.57 |
| 0.0625 mm, 8 mm brush | Smooth | 0.006, 0.007 | 0.005, 0.006 | 13.57, 26.82 | 20.94, 31.24 |
| | Draw | 0.006, 0.007 | 0.007, 0.007 | 20.12, 37.72 | 29.76, 33.35 |

Three rounds of the code as it stands, with its last change (four
voxels that read between the same cells read them once, to the bit), at
load 26 to 31 at the rounds' starts; the branch's halves met the heavier
load in every round (Draw's 8 events a frame: 39.6 to 77.1 ms on the
branch against 7.5 to 82.1 on main), so these say less than the four
above:

| Stroke | kind | edit median, main: least, median | branch: least, median | edit 95th, main: least, median | branch: least, median |
|---|---|---|---|---|---|
| The ball, 0.25 mm, 3 mm brush | Smooth | 0.133, 0.168 | 0.529, 0.644 | 0.23, 0.48 | 4.78, 4.92 |
| | Draw | 0.232, 0.376 | 0.245, 0.331 | 0.56, 1.07 | 0.39, 1.02 |
| 0.0625 mm, 3 mm brush | Smooth | 1.56, 3.38 | 5.14, 11.88 | 4.25, 28.17 | 27.89, 44.39 |
| | Draw | 2.51, 5.57 | 7.02, 8.06 | 5.52, 20.09 | 28.31, 32.06 |
| 0.0625 mm, 3 mm, 8 events a frame | Smooth | 5.64, 8.97 | 52.26, 62.35 | 8.10, 16.16 | 67.24, 152.03 |
| | Draw | 7.46, 11.97 | 39.57, 47.22 | 14.28, 22.71 | 59.19, 62.88 |
| 0.0625 mm, 8 mm brush | Smooth | 0.007, 0.008 | 0.007, 0.007 | 16.57, 24.22 | 48.75, 52.34 |
| | Draw | 0.008, 0.008 | 0.007, 0.011 | 39.24, 71.62 | 49.34, 69.58 |

Against the budget set for round two, by the four rounds (the least of
them, and their median beside it):

| Budget | main | branch | met |
|---|---|---|---|
| 0.0625 mm, 3 mm: edit median no more than 1.5 times main's | 2.94 (5.42) | 3.19 (3.60) | yes: 1.09 times (0.66) |
| 0.0625 mm, 8 events a frame: no more than 11 ms | 7.42 (17.36) | 8.42 (13.73) | yes by the least; the median, 13.73, at a load where main's was 17.36 |
| 0.0625 mm, 8 mm: edit 95th no more than 1.25 times main's | 13.57 (26.82) | 20.94 (31.24) | **no by the least: 1.54 times**; 1.16 times by the median |
| The ball, 0.25 mm, 3 mm: no more than 0.6 ms | 0.208 (0.273) | 0.362 (0.565) | yes |

**The grid, looked for.** `smooth_reach terrace`: three passes of the
largest brush, 100 voxels at 0.8 (a reach of 40 on cells of 20), over a
ball of 1200 voxels and one of 300, and the surface along the stroke's
middle every half voxel. If the grid were left in the surface it would
stand out at the cell's period. With the move cut off at a voxel, as
round one had it, and then scaled (below):

| ball radius voxels | the move | came in, mean | most from the mean | at 20 voxels (the cell) | at 13 | at 17 | at 23 | at 29 |
|---|---|---|---|---|---|---|---|---|
| 1200 | cut off | 0.645 | 0.412 | 0.0039 | 0.0024 | 0.0093 | 0.0069 | 0.0029 |
| 300 | cut off | 0.160 | 0.195 | 0.0014 | 0.0024 | 0.0094 | 0.0303 | 0.0111 |
| 1200 | scaled | 0.307 | 0.326 | 0.0011 | 0.0011 | 0.0044 | 0.0027 | 0.0017 |
| 300 | scaled | 0.080 | 0.133 | 0.0009 | 0.0009 | 0.0065 | 0.0224 | 0.0081 |

Nothing at the cell's period above the periods round it. The ball does
come in a little: the move is held between nothing and the once-blurred
move, and on a surface curved one way the hold lets the move in and not
out. Without the hold the larger ball came in 0.36 and the smaller grew
0.49 (both measured with the move cut off, the hold taken out for the
run).

**Looked at, and a fault found.** A bare ball says little: the wider
smoothing leaves a ball much rounder than its reach nearly as it is, and
a stroke of it over the offscreen tests' ball wrote nothing at all.
`a_long_smooth_stroke_to_look_at` (`crates/hani-gpu/tests/offscreen.rs`,
run by hand) draws three passes of a Smooth of 40 voxels at 0.8 over the
bumpy ball of the lighting tests, and three clicks of Smooth all over at
full strength. With the move cut off at a voxel, both sank each knob
whole into the ball, a flat disc with a ring round it where the knob had
met the ball: for a form much smaller than the reach the cut-off move is
the same everywhere on it. Round one's code drew the same. Main's Smooth
drew the knobs a little softened and nothing else. Now every move of a
stamp is scaled alike so that the largest is a voxel (`scale_for`, from
the copy's cells that hold surface), and a click has one scale for the
whole body; drawn again, the knobs come down rounded with no ring. The
bump table's passes and the ball's shrink were the same in every row; the
band of the strong 30-voxel row is off by a tenth at 974 voxels of
66,318, against 79 cut off and 317 for main's brush.

Tried and dropped in round two, measured:

- **Two voxels a cell along each axis**, read, for a cell of four or
  more: the reading a quarter of what it is for the largest brush, and
  the band, six voxels deep, crossed between reads: the surface along
  the stroke above was 1.26 voxels from its mean, against 0.41.
- **Rows half a cell apart**, every voxel along them: the larger ball
  came in 2.38 voxels in three passes, against 0.73 with every second
  or fourth row, probably because the cell then rounded less across its
  rows than along them, which the weights do not allow for.
- **The copy across the cores below 32,768 cells**: on the loaded
  machine the ball's stroke took 16 ms a frame of edit against 0.2.

Not timed with `what_a_stroke_costs`: the last change, the scale. It
adds a pass over the copy's cells, a few thousand for the largest brush,
against millions of voxels read to make the copy (arithmetic). The ms a
stamp of the bump table, at load 15 to 29, were no more after it than
before it at load 22 to 36.


**Smooth all over.** A click of *Smooth* in Transform smooths the whole
body in hand (`Volume::smooth_all_over`, `app/smooth_body.rs`). On
`smooth_reach all_over`'s figure, `examples/shape_costs.rs`'s 30 mm one
copied, the best of three, load about 10.5:

| voxel mm | dense bricks | strength | 4 threads | 12 threads |
|---|---|---|---|---|
| 0.25 | 28 | 0.5 | 235 ms | 183 ms |
| 0.25 | 28 | 1 | 52 ms | 64 ms |
| 0.1 | 145 | 0.5 | 538 ms | 422 ms |
| 0.1 | 145 | 1 | 209 ms | 170 ms |

Longer than a frame, so it is worked out on a thread of its own and the
window goes on drawing; a click while one runs is refused. A strength of
0.5 costs more than 1 because its cells are half the size. In the web
build, which has no threads to start, the window waits for it; not
measured there.

Round two makes every piece's copy twice, once to find the one scale for
the whole body (see the round-two notes above). Measured after it, one
run each, at a load of 45 on the build machine, which is four times the
load of the table above and says little beside it: 0.25 mm, 0.5, 1709
and 1588 ms on 4 and 12 threads; 1, 439 and 621; 0.1 mm, 0.5, 3405 and
5435; 1, 2260 and 3774. Before the scale, at a load of 23: 0.25 mm, 0.5,
621 and 858; 1, 461 and 298; 0.1 mm, 0.5, 1533 and 2059. Not measured
unloaded.

**Round three (2026-11-30): a smooth that looks like one, at the
defaults, and the copy spread over the stamps.** Three changes to what
the brush does, and one to what it costs:

- **The six-neighbour blend is kept under the wider move**, which is added
  to it. In its place, the wider move took a knob's bulk down and left its
  fine shape: the offscreen picture showed pucks, a rim where the top met
  the side and a crease at the foot.
- **The law of the reach**: 0.6 of strength times radius, begun at 1.9
  voxels and whole at 2.8 (it was half, 2.5 and 5), so that the Smooth the
  application opens with, 3 mm at 0.4 on 0.25 mm, has the whole of it.
- **Shift smooths at the Smooth brush's strength** (the application).
- **The next copy made a part a stamp** over the five stamps a copy now
  serves (three before), begun where the stroke will be when it is
  wanted, and blurred at the last of them (`make_next`).

**A knob's profile, pass by pass** (`smooth_reach profile`): a knob 10
voxels across on a ball, at 0.25 mm, the surface along the stroke
through its middle every voxel, its sharpest bend (the largest second
difference of the height, in voxels), and beside it what the measure
makes of a plain ball under the same passes:

| brush radius voxels | strength | passes | knob height | sharpest bend | at voxels from the middle | tops | plain ball's sharpest bend | its tops |
|---|---|---|---|---|---|---|---|---|
| 12 | 0.4 | 0 | 4.95 | 1.637 | 5 | 1 | 0.001 | 0 |
| 12 | 0.4 | 1 | 4.19 | 0.550 | -5 | 1 | 0.005 | 0 |
| 12 | 0.4 | 2 | 3.50 | 0.308 | -5 | 1 | 0.005 | 0 |
| 12 | 0.4 | 3 | 2.89 | 0.201 | 0 | 1 | 0.006 | 0 |
| 12 | 0.4 | 4 | 2.40 | 0.146 | 0 | 1 | 0.007 | 0 |
| 12 | 0.4 | 5 | 2.04 | 0.114 | 0 | 1 | 0.007 | 0 |
| 12 | 0.4 | 6 | 1.77 | 0.094 | 0 | 1 | 0.008 | 0 |
| 12 | 0.8 | 0 | 4.95 | 1.637 | 5 | 1 | 0.001 | 0 |
| 12 | 0.8 | 1 | 2.08 | 0.352 | -6 | 1 | 0.009 | 0 |
| 12 | 0.8 | 2 | 0.74 | 0.087 | -7 | 1 | 0.015 | 0 |
| 12 | 0.8 | 3 | 0.26 | 0.027 | 1 | 1 | 0.015 | 0 |
| 12 | 0.8 | 4 | 0.01 | 0.019 | -2 | 1 | 0.014 | 0 |
| 12 | 0.8 | 5 | -0.11 | 0.016 | 4 | 0 | 0.014 | 0 |
| 12 | 0.8 | 6 | -0.22 | 0.014 | 4 | 0 | 0.014 | 0 |
| 40 | 0.4 | 0 | 4.95 | 1.869 | 5 | 1 | 0.000 | 0 |
| 40 | 0.4 | 1 | 3.18 | 0.397 | 5 | 1 | 0.003 | 0 |
| 40 | 0.4 | 2 | 1.29 | 0.112 | -6 | 1 | 0.004 | 0 |
| 40 | 0.4 | 3 | 0.34 | 0.026 | -7 | 1 | 0.004 | 0 |
| 40 | 0.4 | 4 | 0.02 | 0.006 | -4 | 0 | 0.004 | 0 |
| 40 | 0.4 | 5 | -0.13 | 0.004 | -4 | 0 | 0.004 | 0 |
| 40 | 0.4 | 6 | -0.22 | 0.004 | -10 | 0 | 0.004 | 0 |
| 40 | 0.8 | 0 | 4.95 | 1.869 | 5 | 1 | 0.000 | 0 |
| 40 | 0.8 | 1 | 0.41 | 0.112 | 0 | 1 | 0.014 | 2 |
| 40 | 0.8 | 2 | -0.13 | 0.014 | 15 | 1 | 0.014 | 2 |
| 40 | 0.8 | 3 | -0.22 | 0.014 | 15 | 0 | 0.014 | 1 |
| 40 | 0.8 | 4 | -0.34 | 0.014 | 15 | 1 | 0.014 | 0 |
| 40 | 0.8 | 5 | -0.49 | 0.014 | -3 | 2 | 0.013 | 2 |
| 40 | 0.8 | 6 | -0.63 | 0.014 | -3 | 3 | 0.014 | 0 |

The sharpest bend falls every pass until it is what the plain ball's is,
and stays there; no top is made that the plain ball does not show as
much of. Before the blend was kept, the 40-voxel brush at 0.8 left the
knob's place 0.1 to 0.15 voxels under the surface round it after six
passes, a dimple with tops either side: the wider move alone carried the
knob down past the surface, and with the blend kept it does not. That
was the dimple in the round-two picture.

**The work of a stroke** (`cargo run --release -p hani-core --example
stroke_work`): the strokes `what_a_stroke_costs` lays with Smooth, on one
thread, each stamp's time on a core from `/proc/thread-self/schedstat`,
which the load of the machine moves far less than the clock. Main and
this tree in turn, three rounds, load 15 to 17. The kernel counts that
time a tick at a time, about a millisecond, so the ball's stamps, under
that, are told by the mean:

| Stroke | main: median ms of a core | this tree | main: 95th | this tree | this tree over main, 95th |
|---|---|---|---|---|---|
| 3 mm at 0.0625 mm | 5.95 to 12.58 | 15.85 to 22.81 | 6.94 to 22.70 | 22.77 to 34.67 | 1.33 to 3.28 |
| 8 mm at 0.0625 mm | 70.33 to 97.20 | 79.17 to 140.77 | 82.10 to 110.13 | 105.94 to 165.29 | 1.29 to 1.50 |

Five rounds (three at load 15 to 17, two at 27). The ball's stamps, by
the mean of 36 (the last two rounds): main 0.30 and 0.39 ms of a core,
this tree 2.43 and 2.53. Counted while it was being made, most of the
ball's is the copy: about 1.4 ms of the 2 a stamp.

The 8 mm brush's 95th percentile is 1.29 to 1.50 times main's on one
core, and its median 1.10 to 1.45 times: so most of what is left is the
write of the wider move at every band voxel, which every stamp does, and
not the copy, which the spreading has taken off the one stamp it fell
on. The 3 mm brush at 0.0625 mm is about twice main's; its reach went
from 12 voxels to 14.4 under the new law.

`what_a_stroke_costs`, main (`16ac68d` with the replay's Smooth rows) and
this tree in turn, three rounds, at load 16, 45 and 43 at the rounds'
starts: the second and third were taken while the machine was loaded
three times over, and the Draw rows, whose code is main's, moved by up
to three times between the halves of a round. The least of the three,
ms a frame, edit:

| Stroke | Smooth median, main | this tree | Smooth 95th, main | this tree | Draw median, main | this tree |
|---|---|---|---|---|---|---|
| The ball, 0.25 mm, 3 mm | 0.288 | 0.935 | 0.85 | 7.46 | 0.428 | 0.433 |
| 0.0625 mm, 3 mm | 3.92 | 21.73 | 10.90 | 59.18 | 6.44 | 11.19 |
| 0.0625 mm, 3 mm, 8 events a frame | 11.48 | 76.34 | 75.88 | 137.13 | 20.10 | 32.60 |
| 0.0625 mm, 8 mm | 0.009 | 0.008 | 70.56 | 82.73 | 0.009 | 0.007 |

Tried in round three, measured with `stroke_work`, and not kept: a
stamp's travel added round every copy, for a stroke that bends (whole
copies made at a stamp fell from four or five a stroke to two, but every
copy was bigger: the 8 mm 95th percentile 181 ms of a core against 140
to 151); a copy serving three stamps with the new spreading (95th
percentile 179 to 189).

A click of Smooth all over after round three, one run each at load 35 to
38 (`smooth_reach all_over`), ms a click on 4 and 12 threads: 0.25 mm at
0.5, 1334 and 2391; at 1, 630 and 479; 0.1 mm at 0.5, 3248 and 4857; at
1, 1305 and 1903. Its reach at full strength is 9.6 voxels now, 8 before.

**Round four (2026-11-30): the wider move once a frame.** The coordinator
set four marks for the cost, measured with `what_a_stroke_costs` against
main under the same load: eight events a frame at 0.0625 mm within 16 ms a
frame; the 3 mm brush there within twice main's edit median; the opening
ball within 0.6 ms; the 8 mm brush's 95th percentile within a quarter over
main's. And four ways in, each to be measured.

- **One: the wider move once a frame.** Kept, in this form
  (`brush/reach/frame.rs`): where the caller ends its frames (the
  application does, at the last pointer move of a frame and at a stroke's
  end), the first stamp of Smooth in a frame is the stamp of round three,
  whole; every later one is the old six-neighbour stamp, to the bit and at
  its cost, and is kept as a record (middle, radius, strength times
  pressure, falloff, pattern, degree). At the frame's end the wider move of
  the records is made once: stamps whose boxes meet are a group with one
  copy, made at the group's first kept stamp from the field before its
  blend; each stamp's scale is read from the copy over its own box; a
  voxel's weights are worked out again from the records, four at a time;
  the move is `1 - (1 - Σ fᵢ sᵢ / n)ⁿ` of the copy's distance, the product
  `1 - Π(1 - fᵢ sᵢ)` the stamps would have made with weights alike, held to
  `Σ fᵢ mᵢ`; worked out a brick at a time across the cores and written with
  the mask let in after. A frame of one stamp is the stamp of round three
  to the bit.
- **Two: the wider move not written under a two-hundredth of a voxel, and a
  brick where nothing passes not touched.** Dropped, for the look. Built
  as a loudness per cell of the copy (the largest move of the cells a
  voxel's point of the surface reads) and a test per voxel and per brick.
  Stamp by stamp the 40-voxel brush at 0.4 left a plain ball's sharpest
  bend 0.043 after six passes where it is 0.004 without it, and by frames
  of 8 the 40-voxel brush at 0.8 left the knob 3.46 voxels high after a
  pass where it is 0.79 without it (`smooth_reach profile`). It had taken
  the 8 mm stamp's mean from 125 to 93 ms of a core (`stroke_work`, one
  run each) and left its 95th percentile where it was.
- **Three: the copy across the cores for a small brush, and coarser cells
  where the reach is short.** Not tried: the time went to one and two, and
  the machine was loaded three to five times over for most of the round.
- **Four: one copy a frame.** By construction for a stroke going one way:
  the first stamp's copy, and one for the kept stamps of each group, which
  is the first's where it covers them (it is made over the stamp's box and
  as far on as the last frame went). A mirrored stroke makes one a twin.

Tried on the way and dropped, each measured:

- **The weights added up voxel by voxel as the stamps went**, in a pool of
  a brick's worth of atomics a brick, in place of records: the fine stamp
  cost 1.4 to 1.5 times main's on one core (`stroke_work`, frames of 8, the
  frame's end left out), a second stream of memory as large as the field's.
- **The copy made at the frame's end**, of the field the frame's blends had
  left: the offscreen picture showed a crease across the big knob after two
  passes at 0.8, and a pen pressing harder and softer came out 0.79 voxels
  from stamp by stamp, against 0.32 with the copy made first.
- **One scale for the frame**, over the union of its boxes: the numbers did
  not move. Each stamp's own is kept, for the arithmetic's sake.
- **Every stamp of a frame kept, the first too.** The opening ball's edit
  median was 3.39 and 1.53 ms a frame in two rounds (main 0.286 and
  0.323), and the 8 mm brush's 95th percentile 204 and 171 (main 93 and
  19): a frame of one stamp paid for a group, a copy and a pass over its
  bricks. With the first stamp whole, a frame of one stamp is the stamp.

**The same to the eye and to the table?** `smooth_reach` with `HANI_FRAME`
(frames of 2 and 8 stamps, the stroke's last frame as short as it comes),
against stamp by stamp:

| Measure | Stamp by stamp | Frames of 2 | Frames of 8 |
|---|---|---|---|
| Passes to halve, table and defaults (32 rows) | | the same in 30, one fewer in 2 | the same in 30, one fewer in 2 |
| Sharpest bend after six passes, 12 voxels at 0.4 / 0.8 | 0.094 / 0.014 | 0.076 / 0.017 | 0.065 / 0.037 |
| The same, 40 voxels at 0.4 / 0.8 | 0.004 / 0.014 | 0.005 / 0.017 | 0.006 / 0.016 |
| A plain ball's, 12 voxels at 0.8 | 0.014 | 0.017 | 0.041 |
| Ball shrink at half, 10 and 20 voxels at 0.4 | 0.04, 0.07 | 0.10, 0.16 | 0.11, 0.20 |
| Ball shrink at half, 10 and 20 voxels at 0.8 | 0.03, 0.09 | 0.04, 0.12 | 0.03, 0.09 |

The passes are within one; the bend is within a hundredth by frames of 2
and not by frames of 8 with the small brush (0.037 against 0.014, and the
plain ball's the same, so it is a grain on any surface and not the knob);
the ball's shrink is not within a hundredth: up to 0.13 voxels more. The
tests (`brush/reach.rs`): a frame of one stamp is the stamp to the bit, as
is a single dab; by frames of 3 and 8 the surfaces 0.174 and 0.220 voxels from stamp by stamp, of the 4.57 the stroke moved the bump, and a plain ball 0.043 and 0.059; a mirrored stroke 0.045 from
stamp by stamp, its twins 0.033 apart (0.013 stamp by stamp); a pen whose
pressure changes along the frame 0.30 voxels of the 4.01 the stroke moved.
The offscreen pictures after 1, 2, 3 and 6 passes at 0.4 and 0.8 are not
told from round three's by eye.

**What it costs.** On one core (`stroke_work`, `HANI_FRAME`, main and this
tree in turn, two rounds, load 9), ms of a core a frame:

| Stroke | Frames of 2: main | this tree | Frames of 8: main | this tree |
|---|---|---|---|---|
| The ball, 3 mm at 0.25 mm, mean | 0.33 to 0.38 | 3.03 to 4.67 | 1.81 | 13.05 to 13.06 |
| 3 mm at 0.0625 mm, median | 11.9 to 17.9 | 31.8 to 48.5 | 42.1 to 72.3 | 148.5 to 154.6 |
| 8 mm at 0.0625 mm, 95th | 130.0 to 149.7 | 295.6 to 322.3 | 505.6 to 625.0 | 1045.7 to 1072.2 |

Stamp by stamp, the same day (load 27 to 30): the 3 mm brush 15.9 to 17.8
against main's 9.2 to 9.6, the 8 mm brush 99 to 105 against 69 to 72. So
on one core a frame's end costs more than the stamps' own wider writes it
takes the place of: it reads every voxel of every brick its stamps reach
(a snapshot of each and a scan for the band), where a stamp's write visits
only the band, through the volume's settled lines. What it gains is that
the frame's end goes across the cores, a brick to a core, where a stamp's
copy did not.

In the application, `what_a_stroke_costs`, main (`16ac68d` with the
replay's Smooth rows) and this tree in turn, three rounds; the load at the
rounds' starts 9, 33 and 19, and it moved within each: Draw, whose code is
main's on both sides, moved by up to five times between a round's halves.
Ms a frame, edit; the least of the three, and the median:

| Stroke | Smooth median, main | this tree | Smooth 95th, main | this tree | Draw median, main | this tree |
|---|---|---|---|---|---|---|
| The ball, 0.25 mm, 3 mm | 0.133; 0.199 | 0.698; 0.868 | 0.22; 0.39 | 4.04; 4.25 | 0.232; 0.390 | 0.288; 0.478 |
| 0.0625 mm, 3 mm | 2.46; 2.69 | 4.47; 6.57 | 5.69; 16.2 | 9.35; 11.6 | 3.23; 3.60 | 2.65; 5.50 |
| 0.0625 mm, 3 mm, 8 events a frame | 7.51; 8.51 | 17.8; 31.5 | 11.6; 15.1 | 21.0; 39.9 | 9.96; 11.2 | 7.67; 14.2 |
| 0.0625 mm, 8 mm | 0.005; 0.008 | 0.007; 0.007 | 9.76; 23.3 | 18.5; 32.9 | 0.006; 0.007 | 0.006; 0.007 |

Each round's Smooth over its own half's Draw, this tree's over main's: the
ball 3.6, 3.7 and 3.3; the 3 mm brush 1.1, 5.8 and 1.6; eight events 1.9,
4.3 and 3.3; the 8 mm 95th percentile 0.8, 1.6 and 2.8.

Against the marks: **the 3 mm brush is within twice main's by the least of
three (1.82) and not by the median (2.44)**; eight events a frame 17.8 ms
by the least, 31.5 by the median, against 16; the ball 0.70 against 0.6;
the 8 mm brush's 95th percentile 1.89 times main's by the least and 1.41
by the median, against 1.25. Round three's, by the least of its three at
load 16 to 45: 5.5, 76.3 ms, 0.94 ms and 1.17. What would have to give for
the rest: the ball's frames are mostly of one stamp, which is round three's
stamp, and most of that is its copy (1.4 of 2 ms of a core): the copy
across the cores (way three, not tried) or a shorter reach for the opening
brush. The 8 mm brush is two events a frame of a stamp or none, so it is
round three's stamp, but its 95th percentile has frames that do a frame's
end as well; a frame's end that visits only the band (the volume's settled
lines, or the brick's own data read in place of a snapshot) is the next
thing to try for it and for eight events a frame.

**The faint diagonal streaks on the largest knob after six passes at
0.8** are in the field, and not the shading of the mesh: the same field
made a distance again over the whole body (`Volume::redistance`, 83
bricks, 244,504 voxels corrected, the band's worst |grad| off one from 1.0
to 0.29) and meshed shows them the same (`a_long_smooth_stroke_to_look_at`
draws both now). They are the copy's reading: a cell of 8 voxels or more
(the 40-voxel brush at 0.8 has cells of 8) is the mean of every fourth row
of its voxels along Y and Z, and what the band holds between those rows
is not in it. Drawn again with every row read, the knob is clean. Not
changed: every row is sixteen times the reading for such a cell
(arithmetic), and the reading is most of a large copy's cost.

**Round five (2026-11-30): what the review found.** The cost as round four
left it was accepted; these are the review's findings mended, with what
each did to the numbers.

*A stale copy.* No cost of its own: a copy that was taken for current
after another brush's write is now made again, as a fresh scratch would.
Held to the bit (`frame_tests.rs`, `stroke_tests.rs`).

*A frame's kept stamps, three at most.* How far a stroke by frames comes
from the same stroke stamp by stamp, in voxels, of how far it moved the
bump's top (and that as a share), over two strokes, with a group holding
at most 1, 2, 3, 4, 6 kept stamps or any number (`frame_tests.rs`,
`frames_table`, release, load 5 to 20; none of the runs left a neighbour
more than 1.5 from the next or a voxel near nought without a crossing on
the ball):

| Bound | Frames of | 15 voxels at 0.4 (moved 2.04) | 15 at 0.8 (4.57) | 40 at 0.8 (3.71) |
|---|---|---|---|---|
| 1 | any | 0.025 (0.012) | 0.203 (0.045) | 0.078 (0.021) |
| 2 | 2, 4, 8, 30 | 0.025, 0.395, 0.172, 0.065 | 0.203, 0.173, 0.280, 0.172 | 0.078, 0.032, 0.076, 0.094 |
| **3** | 2, 4, 8, 30 | 0.025, 0.117, 0.117, 0.116 | 0.203, 0.131, 0.131, 0.143 | 0.078, 0.115, 0.115, 0.116 |
| 4 | 2, 4, 8, 30 | 0.025, 0.117, 0.159, 0.144 | 0.203, 0.131, 0.166, 0.258 | 0.078, 0.115, 0.069, 0.231 |
| 6 | 2, 4, 8, 30 | 0.025, 0.117, 0.213, 0.140 | 0.203, 0.131, 0.263, 0.112 | 0.078, 0.115, 0.072, 0.068 |
| none | 2, 4, 8, 30 | 0.025, 0.117, 0.323, 0.150 | 0.203, 0.131, 0.220, 0.362 | 0.078, 0.115, 0.046, 0.323 |

Three is kept: the steadiest, and under 0.057 of the move everywhere; two
came to 0.19 of it by frames of four, and none to 0.16. A frame of eight
events is now two groups' ends and two whole stamps where it was one of
each.

*What a stroke costs now*, with nothing else building on the machine
(`what_a_stroke_costs`, main `16ac68d` with the replay's Smooth rows and
this tree in turn, two rounds, load 3.7 and 11 at their starts; Draw,
main's code on both sides, within a tenth between the halves). Edit ms a
frame, the least of two; the median:

| Stroke | Smooth median, main | this tree | Smooth 95th, main | this tree | Draw median, main | this tree |
|---|---|---|---|---|---|---|
| The ball, 0.25 mm, 3 mm | 0.134; 0.135 | 0.403; 0.405 | 0.22; 0.22 | 1.73; 1.74 | 0.231; 0.233 | 0.236; 0.236 |
| 0.0625 mm, 3 mm | 1.37; 1.39 | 3.85; 3.88 | 3.65; 4.07 | 10.0; 10.6 | 2.82; 3.12 | 2.69; 2.74 |
| 0.0625 mm, 3 mm, 8 events a frame | 5.64; 5.70 | 17.9; 23.2 | 11.1; 12.7 | 28.5; 31.7 | 8.94; 9.59 | 8.23; 9.11 |
| 0.0625 mm, 8 mm | 0.005; 0.005 | 0.005; 0.005 | 8.87; 9.38 | 16.8; 17.9 | 0.006; 0.007 | 0.006; 0.006 |

A frame is two stamps but where it says eight events, so a stamp is at
most about 3.6 ms at the median and 17.5 at the 95th percentile: under the
20 ms the maintainer accepted ("I'm willing to accept 15ms or even 20ms to
land a feature"). Of round four's marks the opening ball's is met (0.40 ms
against 0.6); the 3 mm brush is 2.8 times main's (2 asked), eight events
17.9 ms by the least and 23.2 by the median (16 asked), the 8 mm brush's
95th percentile 1.9 times main's (1.25 asked): issue 262.

*A light touch of a big brush.* The copy's cell was the reach over two,
and the reach is short where the pressure is light. Now never finer than a
twelfth of the brush's radius. One copy for a brush of 100 voxels over a
waved plane, release, the least of three (`frame_tests.rs`,
`light_pressure_table`, load 13); before, the review's:

| Strength times pressure | Cell voxels | Cells | ms a copy | MB | Before: cells | ms | MB |
|---|---|---|---|---|---|---|---|
| 0.8 | 24 | 17,576 | 1.1 | 0.4 | 17,576 | 2.2 | 0.4 |
| 0.4 | 12 | 39,304 | 2.1 | 0.9 | | | |
| 0.2 | 8 | 74,088 | 4.6 | 2.0 | | | |
| 0.1 | 8 | 54,872 | 3.4 | 1.6 | | | |
| 0.08 | 8 | 54,872 | 2.6 | 1.6 | 1,937,500 | 59.6 | 64 |
| 0.035 | 8 | 46,656 | 3.5 | 1.5 | | | |

The passes of `smooth_reach defaults` are as they were but one row (0.1 mm,
the 10-voxel bump, 30 voxels at 0.2: 4 passes, 5 before).

*A press of Smooth all over.* It was one stamp of a brush of 16 voxels;
now it is what a pass of the 3 mm brush does under its middle: four writes
at the strength that four times over is the pass's seven stamps', against
one copy, each moving the surface a voxel at most, as a stamp does. Presses
to halve a bump on a ball of 48 voxels at 0.25 mm, beside passes of the
3 mm brush (`smooth_reach presses`):

| Bump voxels | Strength | Passes of the brush | Presses before | Presses now |
|---|---|---|---|---|
| 5 | 0.25 | 8 | 7 | 8 |
| 5 | 0.5 | 1 | 3 | 1 |
| 5 | 1.0 | 1 | 1 | 1 |
| 10 | 0.25 | 39 | more than 40 | 34 |
| 10 | 0.5 | 3 | 6 | 3 |
| 10 | 1.0 | 1 | 3 | 1 |

One write and two and three were measured too: one took 2, more than 40
and 3 presses where the brush took 1, 39 and 1; two took 2 at 1.0 on the
10-voxel bump; three matched as four does. Four is kept for its
arithmetic: a pass moves a voxel at most a stamp, and its seven stamps'
weights add up to four.

The opening ball's top horn (1 mm across, standing 4.5 mm out), after
each of four presses, before this round (one stamp; the tree at `21abba0`
built beside this one) and now, beside passes of the 3 mm brush across
the horn as seen from above (`smooth_reach horns`, `HANI_STRENGTH`):

| | 0.5: presses before | now | passes | 1.0: presses before | now | passes |
|---|---|---|---|---|---|---|
| 1 | 4.48 | 4.39 | 4.48 | 4.20 | 2.31 | 4.13 |
| 2 | 4.45 | 4.25 | 4.46 | 3.68 | 0.36 | 3.42 |
| 3 | 4.43 | 4.03 | 4.43 | 2.34 | 0.05 | 0.25 |
| 4 | 4.39 | 3.59 | 4.40 | 1.04 | -0.01 | 0.13 |

At 0.5 four presses now take 0.91 mm off the horn where they took 0.11;
at 1.0 two presses take it away. A horn four voxels across is a thin
thing to the wider smoothing, which a stamp scales down by its largest
move: at 0.5 neither the press nor these passes make a knob of it in
four. The pass here is laid from above; a stroke across the horn's side,
as the coordinator's on a screen, lays many more stamps on it.

What a press costs on the opening ball (30 mm across at 0.25 mm, 336 dense
bricks, four horns 1 mm across), the least of three, wall clock
(`smooth_reach press_cost`); the machine was loaded 12 to 22 but for the last row, and
the numbers moved by two or three times from run to run:

| | 0.5 | 1.0 |
|---|---|---|
| One stamp (before) | 404 to 1,676 ms | 346 to 680 ms |
| One stamp (before), load 3 | 401 ms | 241 ms |
| A pass (now), load 14 to 16 | 785 to 1,223 ms | 570 to 876 ms |
| A pass (now), load 3, nothing else building | 690 to 752 ms | 467 to 518 ms |

The copy of each piece made for the body's one scale is now made across
the cores: 1,423 ms of the press at 0.5 before, 368 after, in one run at
load 15. Tried and dropped: each write worked out a brick at a time across
the cores and then written, as a frame's end is; it read every voxel of
the bricks, where a write through the settled lines reads only the band,
and a press took 1.3 to 3.8 s. A press
runs on its own thread, the window asking for frames and its status line
saying how far through it is; a faster press is for issue 262.

*Ghosts.* Four presses at full strength on thin things, and three passes
of a brush of 20 voxels at 0.8, voxels under half a voxel with no
neighbour across nought (the review's count; `frame_tests.rs`,
`presses_leave_no_more_ghosts_than_the_brush`): four presses now leave
no more than the brush does on each (asserted), where before they left
1,175 on a plate two voxels thick, 267 on a rod three across, 11 on a ball
four across and 17 on a cone; the brush leaves 226, 14, 0 and 304 (the
review's counts). A plate under 99 stamps in one frame: 237 with three
kept stamps a group and nothing pushed out, against 226 stamp by stamp;
with the frame's end pushing them out, no more than stamp by stamp
(asserted, `a_plate_under_many_stamps_in_one_frame_keeps_its_band`).

#### Round six (2026-11-30): what the mended law costs

Round six made more strength never smooth less (`docs/STUDIO-PLAN.md`
before issue 466, 19.8, says how). The scale's pass over the
cells is gone, and a press no longer makes every piece's copy twice. What
is new costs: a stamp's snapshot is ten voxels larger each way (the wider
move reads six voxels behind the surface, for a wall's other side); each
voxel that moves inward reads the field at the voxel nearest its point
of the surface, three voxels to each side of that, and the lattice cell
behind it; a frame's end reads the same of the brick map where a brick's
own snapshot does not hold it; and a copy reads the field at each cell
near the surface, for the body's rounding.

`cargo test --release -p hani-app what_a_stroke_costs -- --ignored
--nocapture`, the test binary of main at 16ac68d with the replay's Smooth
rows (the author's build of round five) and this tree's as it is
committed, in turn, four rounds (main first in three, this tree first in
the fourth), load 4 to 24 at their starts with nothing else building (the
runs themselves are the load). Draw, which this round does not touch,
read alike on both within a half, but for the opening ball in two rounds
(0.59 and 0.65 ms on this tree, 0.24 in its other two; main's 0.23 to
0.25) and eight events a frame in one (11.0 against 7.1): that is how far
one of these rounds can be out. Edit ms a frame, the least and the most
of the four medians, and of the four 95th percentiles:

| Smooth stroke | median, main | this tree | round five | 95th, main | this tree | round five |
|---|---|---|---|---|---|---|
| The ball, 0.25 mm, 3 mm | 0.133 to 0.253 | 0.658 to 0.666 | 0.40 | 0.19 to 0.52 | 4.59 to 4.62 | 1.73 |
| 0.0625 mm, 3 mm | 1.41 to 1.70 | 3.97 to 5.97 | 3.85 | 3.83 to 4.80 | 14.9 to 25.2 | 10.0 |
| 0.0625 mm, 3 mm, 8 events a frame | 5.02 to 7.36 | 30.9 to 44.4 | 17.9 to 23.2 | 12.1 to 13.6 | 49.1 to 69.6 | 28.5 to 31.7 |
| 0.0625 mm, 8 mm | 0.005 | 0.007 | 0.005 | 8.85 to 11.5 | 24.9 to 30.7 | 16.8 |

A frame of the replay is two stamps but where it says eight events. So a
stamp is about 2.0 to 3.0 ms at the median (the frame's halved) and, for
the 8 mm brush, whose frames of one or two stamps are the 95th
percentile, 25 to 31 ms: over the 20 ms the maintainer accepted, at that
percentile, for that brush. A frame of eight events is 31 to 44 ms. Round five's column is its own
measurement, on a quieter machine (load 3.7 and 11).

Tried and dropped: one snapshot of a frame's whole box, in place of one a
brick with the rest read of the brick map: no number moved (two rounds
of an earlier four with it in, load 12 to 25; the table above is of the
tree without it). Kept without a number of its own: the copy's reads of the
field ask the brick map once a brick. Not looked for: which of the four
new readings is most of it. For issue 262.

`smooth_reach`'s own ms a stamp, one run each, load about 5: 0.83, 3.04,
1.61, 3.15 and 3.05 for the rows of 7.5 voxels at 0.8, 15 at 0.4 and 0.8,
and 30 at 0.4 and 0.8, where round five's binary beside it gave 0.44,
1.40, 1.00, 1.44 and 1.27.

#### Round seven (2026-12-01): one blur, and a reach that does not go with the strength

Asked for by the maintainer after trying round six: "Smooth is smooth.
Sharp edges and fine details go away. Strength should not affect area.
Take what's there, remove special cases the sub agents were trying to do
and commit that." What went is in
`docs/STUDIO-PLAN.md` before issue 466, 19.9. For the cost:
one blur where there were two; no reading of the large form's rounding
out of the copy; no reads behind the surface and across it for a wall, a
voxel at a time, and no larger snapshot for them; and a copy's reach is
the brush's whatever the pen's pressure, so one copy serves the stamps
after it where a pen pressing harder and softer had wanted another.

`what_a_stroke_costs`, round six (`8093a1b`, in its own tree) and this
tree run in turn, twice each, release, the edit phase, ms a frame. Load 4
to 11 at the runs' starts. Draw, whose code did not change, is there to
show how far the machine's load moved the runs.

| Stroke | kind | median, round six | now | 95th, round six | now |
|---|---|---|---|---|---|
| The ball, 0.25 mm, 3 mm brush | Smooth | 0.661, 0.675 | 0.378, 0.382 | 4.54, 4.60 | 1.21, 1.22 |
| | Draw | 0.237, 0.255 | 0.248, 0.235 | 0.40, 0.39 | 0.61, 0.34 |
| 0.0625 mm, 3 mm brush | Smooth | 6.13, 5.69 | 2.95, 3.07 | 24.14, 18.57 | 5.85, 8.82 |
| | Draw | 2.08, 2.63 | 1.95, 2.44 | 6.65, 5.32 | 6.38, 6.54 |
| 0.0625 mm, 3 mm, 8 events a frame | Smooth | 40.08, 40.30 | 20.55, 20.89 | 64.03, 51.96 | 38.26, 38.44 |
| | Draw | 6.49, 6.83 | 6.68, 7.78 | 14.32, 17.47 | 17.58, 16.52 |
| 0.0625 mm, 8 mm brush | Smooth | 0.006, 0.007 | 0.006, 0.007 | 30.71, 32.07 | 15.20, 17.02 |
| | Draw | 0.007, 0.006 | 0.007, 0.007 | 19.50, 18.53 | 19.74, 20.48 |

The whole of the Smooth stroke's edits, ms: the ball 160.7 and 168.5
against 52.2 and 56.9; 0.0625 mm with the 3 mm brush 963 and 823 against
303 and 378; 8 events a frame 1278 and 1100 against 729 and 698; the 8 mm
brush 948 and 929 against 529 and 541.

Not measured: the whole-body press, and a studio brush with smoothing in
it, which now makes a copy where its reach was mostly under the least.
Eight events a frame is still over the 20 ms the maintainer accepts at
its 95th percentile (38 ms): issue 262.

### The catch preview drawn from the mesher (2026-11-30, issue 240)

The drybrush's and sponge's preview drew a square a voxel across for each
voxel of a layer under the ring, found by snapshotting the box round the
ring and walking every voxel of it. It is now the mesher's own triangles
under the ring (`docs/PAINT-RACK.md`, "Ghosts, holes and the ring"), from
the mesher run on only the part of each brick the ring covers
(`Volume::brick_surface_within`, `surface_nets_within` in `mesh/nets.rs`,
`Volume::gather_apron_within`): the samples gathered are those of the box
and a voxel or two round it, and the mesher finds the cells the surface is
in a line of 34 at a time with its bits, as it does for a whole brick. What
each vertex shows is asked at the eight corners of its cell, each voxel
once, on every core, 256 at least to a core.

Measured on the machine the agents build on, twelve threads shared with
other agents' builds (load 36 to 38), release, the least of fifteen, on the
edge of a box (`what_the_surface_test_costs_the_preview`). Main's walk and
the preview timed in turn in one process; the squares of the pull
request's second round timed against main's walk the same way in their own
build, in turn with this one; three rounds each, milliseconds:

| Voxel, brush | Main's walk | The squares (round two) | The mesh (now) |
|---|---|---|---|
| 0.25 mm, 2 mm | 0.17 to 0.24 | 0.29 to 0.31 | 0.35 to 0.40 |
| 0.25 mm, 5 mm | 1.62 to 1.73 | 1.96 to 2.06 | 1.93 (once 3.50) |
| 0.25 mm, 10 mm | 7.69 to 13.42 | 7.84 to 9.43 | 7.24 to 12.48 |
| 0.1 mm, 2 mm | 1.52 to 1.71 | 1.90 to 1.98 | 1.61 to 2.19 |
| 0.1 mm, 5 mm | 13.34 to 27.36 | 15.83 to 16.81 | 8.82 to 19.06 |
| 0.1 mm, 10 mm | 72.70 to 137.51 | 90.62 to 107.85 | 37.82 to 44.13 |

Tried and dropped, each measured the same way: meshing every brick the
ring touched whole, three to six times main's at 2 mm and 0.25 mm (0.48 to
0.96 ms); the corners asked on one core, 0.37 ms at 2 mm and 1.86 at 5 mm
at 0.25 mm, of which the asking was half (0.19 and 0.98 without it).

### Boolean folders: the fold on every core, and the bake as main's (2026-11-30, issue 240)

Timed with `cargo run --release -p hani-core --example soft_join_costs`
(written by the review of pull request 246), the same file on
`origin/main` and on this tree, taken in turn; the maintainer's
i7-10850H (12 threads) shared with other agents' builds. A 30 mm figure
at 0.1 mm with a 4 mm or a 10 mm ball half sunk in it, and a 16 by 16 mm
plate set flat on a block, each in a folder joined hard, by one voxel
and by three: "a move" is the folder brought up to date after the shape
is moved (the gizmo's release), "a dab" a 1 mm lump on the body at the
crease. The bake is timed nine times, on the clock and on the cores (the
time every thread of the process spent on one,
`/proc/self/task/*/schedstat`, which other work on the machine moves
less), after 50 ms for the worker threads of the fold to go to sleep.

**A move** is faster: the bricks a change touches are worked out on every
core, where they were one at a time (`refresh_booleans`). Medians of
five, three rounds, load 17 to 25, soft one voxel: the 4 mm ball 7.4 to
29.5 ms against 31.0 to 50.0 on main, the 10 mm ball 36.5 to 84.8
against 59.2 to 202.5, the plate 20.8 to 45.2 against 32.4 to 221.5.

**A bake** runs main's code: the bake works out the same smooth minimum
at each voxel and nothing after it, so it is what the folder shows to
the bit. Medians of nine on the cores, a round each, and the least of
27, the same three rounds:

| On the cores | Main | This tree | Least, main / this |
|---|---|---|---|
| 4 mm ball, 1 voxel | 20.4, 21.8, 24.3 ms | 9.9, 16.4, 26.7 ms | 9.2 / 9.5 ms |
| 4 mm ball, 3 voxels | 9.2, 16.8, 27.7 | 15.3, 24.0, 19.7 | 8.9 / 9.4 |
| 10 mm ball, 1 voxel | 49.4, 138.8, 139.2 | 53.8, 150.6, 140.9 | 48.7 / 49.8 |
| 10 mm ball, 3 voxels | 49.6, 60.0, 142.4 | 69.1, 128.0, 151.7 | 47.8 / 50.1 |
| Flush plate, 1 voxel | 26.3, 25.6, 43.3 | 34.9, 42.9, 45.4 | 14.8 / 23.4 |
| Flush plate, 3 voxels | 15.3, 25.7, 40.8 | 27.2, 41.2, 40.6 | 14.8 / 24.2 |

The balls bake in main's time. The plate bakes dearer after the parallel
fold: with the fold made one brick at a time again (a build for the
measurement, not kept) its bake on the cores was main's, medians 33.0
and 34.4 ms against 32.8 and 34.1 at one voxel and 32.9 and 34.2 against
33.1 and 32.8 at three (two rounds, load 16 to 22). So it is what the
fold on every core leaves behind it, not the bake's own work; why was
not found (where the worker threads put the memory they used is a
guess). It is paid once a set-down, against a move two to four times
cheaper.

**What was tried at the bake and taken out.** A soft join's voxels
solved for their distance to the surface at the bake, so that the body
held distances after it. It cost three to eight times main's bake on
the cores (with the voxels beside the surface held: 99 to 102 ms
against 25 to 27 for the 4 mm ball, 445 to 460 against 146 to 151 for
the 10 mm, 345 to 354 against 44 to 45 for the plate; the third review's
runs) and either turned the mesher's normals or left the values as they
were (`docs/BOOLEANS.md`). And before it, a soft join that rounds only
where two surfaces cross: a dab near the crease of the 4 mm ball 27.5 ms
against 2.1 on main, its bake 28.2 against 9.6 (the history of pull
request 246 has every form of it).

### Redraw on change (2026-11-30, issue 50)

Taken on at the maintainer's word of 2026-11-30, after the reviewers'
measurements on a GTX 1650 Ti with 4 GB that other programs share:
"Maybe we need to take on some of the perf tickets then."

**What was wrong.** `subscription()` subscribed to `window::frames()`
whatever the application was doing. iced broadcasts every redraw to the
subscriptions, `frames()` makes it a `Message::Frame`, and iced answers
every message by building the interface again and asking for another
redraw (`iced_winit` 0.14, the `AboutToWait` arm). So a window with a
model open and nobody touching it ran the frame handler, built every
widget, wrote the viewport's uniforms, uploaded the overlays and drew the
whole model at every refresh of the display.

**What it does now.** Frames are asked for only while
`Hani::wants_frames` (`app/redraw.rs`), which is one list with a reason a
term: a message just handled (one frame after any message, for what the
frame does after any change), the first frame, a stroke or any drag, a
finger down, a camera flight, Explode's parts travelling, the airbrush
held, the SpaceMouse pushed or a press of it not yet taken, the pen read
from the kernel in range with Preferences up (its readout there), a
body's picture to ask for or not yet drawn, the shape being read for
paint on other threads, a replay or a recording. (The crash net being
written was one until 2026-12-24, issue 661: its own thread writes it now
and says when it is down.) **A recording (`HANI_RECORD`) never idles**: it
keeps a line for every frame, as it did when every refresh was one.

What is kept for later is on a timer of the application's own, since
iced's `time::every` is not there under the `thread-pool` feature: one
thread for the window's life, fed each deadline as it changes
(`app/clock.rs`), for the crash net begun, the lights kept once still,
each lit row of Preferences going out when its own time comes, and a
body's picture once its geometry has settled. Its subscription stays in
place whether frames are asked for or not, so the pointer moving makes no
threads. A ring counts as rung only once a listener has it: one that rang
into a listener let go of is owed to the next if, when the next is made,
the application still asks for that deadline, and not if it asks for
another by then. The tests hold which deadline is due at each instant,
that it reaches the clock, that the clock does not ring early, and that a
deadline past rings; how late a ring may come is not held, for that
would be a test by the wall clock, which load breaks (issue 288). In a
browser the timer is a timeout of the page's, which sleeps first and is
cleared when its deadline is dropped. The SpaceMouse's reader thread wakes
the window through a subscription (`SpaceMouse::wakes`), as does the
kernel's pen reader while Preferences shows its readout (`Tablet::wakes`);
each listens before the window asks whether it wants frames, so that an
event in between is not lost. **Preferences up with the kernel's pen in
range costs full frames** for as long as both are so: that readout is live
by frames. (Since issue 270, piece 5, only with Preferences' PEN panel open:
shut, the readout is not drawn, the reader is not listened to and no frames
are asked for it; nor for a lit row of a shut TABLET BUTTONS or SPACEMOUSE.)

The pen on Wayland is read by a redraw and nothing else (a window that
asks the compositor for the pen is sent no mouse for it), so its widget
asks for the redraws it needs (`pen::watch_at`): every frame for half a
second after the pen does something, every 100 ms while it is still or
away, every 100 ms for five seconds after the compositor is asked while
its tablets may not be listed yet, and every five seconds after that
where none is. Each read is a whole redraw, as iced updates a widget only
in one, so by arithmetic: with a tablet listed and the pen doing nothing,
10 redraws a second (600 a minute); with no tablet listed, which is every
Wayland desktop that offers the tablet protocol and has no tablet, 12 a
minute, and a tablet plugged in while nothing moves is seen within five
seconds or at the next input. A move by less than half a pixel with
nothing else changed, while the pen hovers, is the tablet's tremor and is
handed on as nothing; with the tip or a button down every sample is
handed on. The frame stats readout
says *idle* when no frames are asked for, the worst of the last second
is emptied, and the first frame after an idle spell is not measured from
the last one before it.

**A pen in range, in the same kind of model** (`pen::costs`, a second
at 60 Hz, the pen come into range a second before; "before" is the rules
of `b4b2f9e`, the first form of this change):

| A pen in range for a second | Views built | Redraws drawn |
|---|---|---|
| Still, before | 0 | 60 |
| Still, now | 0 | 10 |
| Trembling by a tenth of a pixel, before | 60 | 60 |
| Trembling by a tenth of a pixel, now | 0 | 10 |

**Counted, in a model of the event loop.** One second of a 60 Hz display
with the window idle, stepped as `iced_winit` steps it: a redraw drawn
when one was asked for and broadcast to the subscription, a frame from
it handled as a message, the interface built again, another redraw
asked for (`an_idle_second_builds_nothing_and_draws_nothing`, run with
`--nocapture`; the same stepping copied onto the base commit `16ac68d`
for the before). Every redraw is one `prepare` of the viewport.

| An idle second at 60 Hz | Interfaces built (`view()`) | Redraws drawn (`prepare`) |
|---|---|---|
| Before | 60 | 60 |
| After | 0 | 1, the one asked for by the last message |

This is the application's side counted, not a window. **On a screen**,
the lead measured it on the maintainer's machine (a GTX 1650 Ti with
4 GB; the figures are on pull request 259): a window idle with a model
open went from 33 to 34% of the card and 7.1 W to 1.1% and 3.8 W, and
from 19 to 26% of a core to 0.3%; strokes after an idle spell and a
flight to a face of the cube worked through the pointer.

**A stroke costs what it did.** `what_a_stroke_costs`, the two release
test binaries built once each and run in turn, three rounds, the machine
shared with other agents' builds. Median milliseconds a frame. First
before `main` took pull request 254, whose tests did not build in release
until pull request 260: before `16ac68d`, after `9e93191` (this branch's
first form on that base), load 9 to 27:

| | Before | After |
|---|---|---|
| The opening ball, 3 mm | 0.99, 1.69, 1.25 | 1.14, 1.70, 1.07 |
| 4610 bricks, 3 mm | 5.38, 6.86, 6.92 | 6.43, 10.19, 5.53 |
| 4610 bricks, 8 events a frame | 13.6, 34.9, 13.7 | 30.8, 30.1, 12.8 |
| 4610 bricks, 8 mm | 1.22, 1.38, 1.49 | 1.63, 1.60, 1.59 |

And on the merged head, after the review's changes: before `8d1e931`
(`main` with pull request 260), after `7b53d75` (this branch with `main`
merged in), load 26 to 30:

| | Before | After |
|---|---|---|
| The opening ball, 3 mm | 2.51, 1.02, 1.27 | 2.21, 1.51, 0.94 |
| 4610 bricks, 3 mm | 7.47, 4.74, 5.82 | 5.20, 7.82, 16.15 |
| 4610 bricks, 8 events a frame | 18.4, 21.4, 15.8 | 13.7, 21.6, 28.3 |
| 4610 bricks, 8 mm | 1.26, 1.52, 1.64 | 1.52, 1.83, 1.34 |

The rounds differ among themselves by more than the two sides do. What
a frame of a stroke runs that it did not is the list asked once (a few
comparisons and a lock a body), which the replay's phases do not see.

**For the maintainer to measure on a screen.**

1. Idle: the application open on a model of some size, nothing touched,
   for a minute, with `nvidia-smi --query-gpu=utilization.gpu,power.draw
   --format=csv -l 1` beside it; on this branch and on `main` before it.
   Before, the card is busy at the display's rate; after, it should be at
   its idle figure. *Frame stats* (View) should say *idle*. Under Wayland
   with a tablet plugged in there are ten redraws a second while the pen
   is away or resting in range, and one every five seconds with no tablet
   listed.
   Lay the pen on the tablet, in range, and watch the card too: it should
   be near idle, not busy at the display's rate.
2. Nothing that moves should freeze. By hand: a stroke held still with
   the airbrush (it builds); a finger held still on a touch screen (it
   becomes a stroke); a click on the cube (the view flies and lands);
   Explode and back; the SpaceMouse pushed from rest, and a button of it
   pressed from rest (with Preferences up, its row lights and goes out);
   the pen brought to the window from rest, hovered (the ring follows)
   and pressed, and the pen reached for first thing after the
   application starts, before any mouse or key; with Preferences up and
   the pen read from the kernel (X11), its pressure readout live; a paint stroke with a wash or a drybrush on a large model
   (its stamps are laid as the shape is read, with the hand still); a
   body's picture in the list after a stroke (it comes a moment after);
   a lighting slider moved and let go (kept in `lighting.conf` half a
   second later); the crash net (`autosave.hani` in the state directory
   written two minutes after a change with the window idle, minimised or
   not).

### A sampler that keeps its brick (2026-11-30, issue 54)

Taken on at the maintainer's word of 2026-11-30: "Maybe we need to take
on some of the perf tickets then."

**What was wrong.** `Volume::sample_world` reads the eight voxels round a
point and found the brick of each in the volume's map: a division on three
axes and a hash, eight times a read, and `gradient_world` is six reads,
forty-eight. The eight voxels round a point are all in one brick 31 places
in 32 along each axis, 91 reads in a hundred (arithmetic: `(31/32)^3`), and
the work that reads most (the pick's march, the ring's walk, a lent body
or a stamp read voxel by voxel) reads one place and then the next one
over. Its floor was also the software one that issue 52's brushes had
already been taken off (`region.rs`, `floor_parts`).

**What it does now.** `Volume::sampler` and `Volume::sampler_before` lend a
`Sampler` (`hani-core/src/volume/sampler.rs`) that keeps the brick it last
found. A read whose eight voxels are in that brick looks nothing up; one in
another single brick looks that up and keeps it; one across a face, an edge
or a corner of a brick reads the voxels in the brick it keeps and looks up
each other brick once. An absent brick is kept as the one value it reads
as, and a uniform one as its value, as the volume's own read has them. The
answer is the volume's to the bit: the same eight values blended in the
same order, and `floor_parts`, which is `floor` to the bit (its own test).
A property test holds a sampler kept over many points, and one made for
each, to `sample_world`, `gradient_world`, `sample_world_before` and
`gradient_world_before` to the bit, on volumes of bricks absent, uniform
and dense, with a stroke open over some of them, at points inside a brick,
on its faces, edges and corners and outside every brick; its first run
found a cell across eight bricks, none of them the one kept, which ran off
the end of the list of bricks found (the seed is committed). A second test
counts the lookups on a worked fixture.

Who reads through one now, by the ticket's names:

| The ticket's caller | Where it is now | Its sampler |
|---|---|---|
| The pick | `raycast.rs`: `raycast`, `RayBody`, and `raycast_with` for a caller that keeps one | One a ray, which also answers the step's question whether the brick is empty |
| The ring under the pointer | `hani-app/src/cursor.rs` | One a ring: the walks, the rays (`raycast_with`) and the gradients of its 64 points; a mirrored ring has one of its own |
| Insert brushes, `Lent::distance` | `solid.rs` | One a read |
| Displacement stamps, `Draped` | `solid/relief.rs`, `Draped::held` | One a read |
| `Heights::under` | `solid/relief.rs` | One for its 625 rays |
| Layer strokes and cables, `before_under` | `hani-app/src/app/studio.rs` | One an aim |
| Import, `count_lost_surface` | `voxelise.rs` | One a piece of the work a thread takes (`map_init`), which is a few a thread |

Every caller the ticket names is still where it was, under the crates' new
names. `Lent` and `Draped` are asked by a join from a closure every thread
shares (`Solid::distance` takes `&self`), where a thread has nowhere to keep
one, so each read makes its own: one lookup where there were eight, and
nothing kept from the read before. What keeping it would add is the
difference between the last two rows of reads below, about 8 ns of 45.

**Measured.** `sample_costs` and `what_a_ring_costs_on_a_figure` (the
instruments above), each built from `origin/main` (`03ba4ec`) without the
rows that read through a sampler and from this tree, the two run in turn three times on
the maintainer's i7-10850H (12 threads) **shared with other agents' builds
at a load of 15 to 27** the whole time. Release, four threads for the
core's. Every sum the same before and after. The least of fifteen in each
of the three rounds:

| | Before | After |
|---|---|---|
| A pick, the figure at 0.1 mm, a ray | 25.1, 14.4, 25.2 us | 9.5, 6.9, 11.2 us |
| A pick, the opening ball, a ray | 31.7, 18.6, 32.0 us | 12.1, 8.4, 13.8 us |
| The ring, the figure, 2 mm brush | 707, 1139, 1005 us | 351, 328, 353 us |
| The ring, the figure, 5 mm brush | 1902, 1154, 1959 us | 682, 670, 681 us |
| The ring, the opening ball, 2 mm brush | 306, 301, 305 us | 85, 86, 86 us |
| The ring, the opening ball, 5 mm brush | 475, 478, 476 us | 131, 132, 131 us |
| The figure lent onto the ball, 5 mm, joined hard | 11.6, 6.8, 10.7 ms | 3.9, 3.0, 5.2 ms |
| The same, 12 mm | 52.0, 48.6, 86.2 ms | 34.3, 20.2, 45.7 ms |
| The same, 5 mm, three voxels soft | 54.6, 39.2, 66.0 ms | 36.7, 19.8, 45.2 ms |
| The same, 12 mm, three voxels soft | 249, 189, 276 ms | 144, 121, 151 ms |
| The ball lent onto the figure, 2 mm, joined hard | 10.1, 7.7, 17.9 ms | 4.8, 3.7, 5.0 ms |
| The same, 4 mm | 42.8, 52.5, 57.2 ms | 28.1, 20.6, 26.9 ms |
| The same, 2 mm, three voxels soft | 49.5, 54.8, 76.9 ms | 47.6, 30.8, 37.8 ms |
| The same, 4 mm, three voxels soft | 142, 194, 234 ms | 98, 102, 162 ms |
| `Heights::under`, the figure, 1 mm stamp | 0.75, 0.48, 0.81 ms | 0.15, 0.14, 0.16 ms |
| The same, 3 mm | 1.73, 1.14, 2.05 ms | 0.38, 0.35, 0.56 ms |
| A displacement stamp (Stud), the figure, 1 mm | 2.17, 1.71, 2.50 ms | 1.25, 1.02, 1.19 ms |
| The same, 3 mm | 28.8, 13.0, 28.0 ms | 7.1, 7.4, 8.3 ms |
| `Heights::under`, the ball, 3 mm | 0.61, 0.38, 0.65 ms | 0.08, 0.08, 0.11 ms |
| The same, 8 mm | 0.86, 0.57, 1.02 ms | 0.11, 0.10, 0.13 ms |
| A displacement stamp, the ball, 3 mm | 3.31, 2.49, 5.91 ms | 1.50, 1.43, 2.15 ms |
| The same, 8 mm | 34.8, 15.0, 31.3 ms | 7.5, 7.1, 8.3 ms |
| An import of the figure (296,352 triangles) | 1408, 1212, 1675 ms | 804, 1002, 1641 ms |

And in turn in one process, the same three rounds:

| | By the volume | By a sampler a read | By one sampler kept |
|---|---|---|---|
| A read near the surface, the figure | 179, 204, 604 ns | 46, 51, 83 ns | 38, 42, 74 ns |
| A read, the ball | 187, 206, 546 ns | 46, 52, 82 ns | 39, 43, 70 ns |
| A gradient, the figure | 1162, 1304, 2210 ns | | 259, 290, 499 ns |
| A gradient, the ball | 1187, 1349, 2225 ns | | 263, 297, 483 ns |
| A layer stroke's aim, the figure | 0.24, 0.23, 0.41 us | | 0.06, 0.06, 0.11 us |
| A layer stroke's aim, the ball | 0.41, 0.37, 0.42 us | | 0.13, 0.08, 0.09 us |

**Run again on a quiet machine.** The same two pairs of binaries, once each
in turn, with nothing else building (a load of 2), by the lead before the
merge. Least of fifteen, every sum the same before and after:

| | Before | After |
|---|---|---|
| A pick, the figure, a ray | 11.4 us | 5.2 us |
| A pick, the ball, a ray | 14.6 us | 6.4 us |
| The ring, the figure, 5 mm brush | 783 us | 307 us |
| The ring, the ball, 2 mm and 5 mm | 135 and 209 us | 36 and 57 us |
| The figure lent onto the ball, 5 mm, hard and soft | 3.8 and 24.9 ms | 2.1 and 17.7 ms |
| The same, 12 mm | 30.1 and 126.9 ms | 17.7 and 83.2 ms |
| The ball lent onto the figure, 2 mm, hard and soft | 4.6 and 32.5 ms | 2.6 and 23.3 ms |
| The same, 4 mm | 26.6 and 103.7 ms | 15.3 and 69.7 ms |
| `Heights::under`, the figure, 1 and 3 mm | 0.35 and 0.84 ms | 0.12 and 0.29 ms |
| A displacement stamp, the figure, 1 and 3 mm | 1.21 and 7.16 ms | 0.84 and 4.73 ms |
| `Heights::under`, the ball, 3 and 8 mm | 0.28 and 0.42 ms | 0.06 and 0.09 ms |
| A displacement stamp, the ball, 3 and 8 mm | 1.81 and 7.84 ms | 1.16 and 5.39 ms |
| An import of the figure | 700 ms | 682 ms |
| A read, the figure: the volume, a sampler a read, one kept | | 146, 38 and 31 ns |
| A gradient, the figure: the volume, one sampler kept | | 887 and 203 ns |

Quiet, everything is about twice as fast as under the load, before and
after alike, and the gains are narrower and steadier than the loaded
rounds made them look: a set-down joined hard 1.7 to 1.8 times faster and
joined soft 1.4 to 1.5, a displacement stamp 1.4 to 1.6, the ring 2.5 to
3.7, the pick 2.2 to 2.3, `Heights::under` 2.9 to 4.8. The figures in
"What it says" below are from the loaded rounds; where the two differ,
these are the ones to go by.

What it says:

- **A read is four times faster and a gradient four and a half.** Most of
  it is a sampler made for the read (one lookup, and the floor); keeping
  it from one read to the next takes a sixth more off.
- **The ring was the dearest of them**, and is now a third of what it was:
  on the figure at 0.1 mm a ring was 0.7 to 2 ms a pointer move, two of them
  when the inner ring is drawn, and is 0.33 to 0.68 ms. The pick is
  between a half and a third of what it was, and was not where a stroke's
  time goes before either (half a part in a hundred, above).
- **A set-down of a lent body joined hard is one and a half to three times
  faster, and a displacement stamp one and a half to four and a half.**
  Joined soft, a set-down gains less, from nothing to a half off: the wide
  join (`solid/wide.rs`) works the distance out itself over much of its
  box, and that is not reads of the lent body.
- **The import did not move by more than the machine did.** Its reads are
  two a triangle, about 600,000 for the figure, some 100 ms of one core
  before and 25 after at the in-turn rates (arithmetic), a quarter of that
  on four threads: within the spread of the runs.
- A layer stroke's aim is a few hundred nanoseconds a pointer move either
  way; it is four times faster and was never felt.

**Not done.** A sampler kept a thread for `Lent` and `Draped`, which would
need `Solid` asked through something a thread can keep (about 8 ns of each
read, above). The ticket's further step, the lent body or the map's shape
copied into a dense block for the drag so that a read needs no map at all.
Every other caller of `sample_world` (the brushes' own reads, paint, the
cut and the tools) reads as it did: `sample_world` itself is unchanged and
is what the sampler is held to. (Since issue 650 it makes a sampler for its
one read, and the tests hold both to eight reads of a voxel.) Not seen on a screen: the rings, the pick
and the stamps are the same to the bit by their sums, so there is nothing
new to look at, only less time between a pointer move and its ring.

### A map held at its largest, and lifted off the body (2026-12-04, issues 277 and 278)

Not a change made for speed. Two faults were mended, and each changes what
a move or a release of a displacement map costs, so both are written down:
a map dragged out past what its stamp can copy is held at the largest that
can be set down, where it took the application down, and a map released as
a body of its own is what the stamp added to the body, where it was the
map's shape built again on a square plate (issues 278 and 277).

**The instrument.** `what_a_move_of_a_map_costs` (`hani-app`,
`app/adding.rs`, beside `what_a_move_of_an_insert_costs`), run by hand:

```bash
cargo test --release -p hani-app -- --ignored what_a_move_of_a_map_costs --nocapture
```

Each of the three maps that come with the application, pressed in the
middle of the opening ball (30 mm, 0.25 mm voxels) with no mirror, dragged
to 64 voxels across and dragged far off the model, in Sculpt and in
Transform: the mean of six moves by the application's own messages
(the stamp, the surface under it, the remesh), how much of a move is
measuring the surface under the map and finding the largest that fits, and
the release.

**Measured** in release on the maintainer's i7-10850H (12 threads), the
build of this branch twice and `origin/main` (`103476f`) with the same
test twice, in turn, **with a load average of 3 to 4.5 as each run began**
(`uptime`; some of it the build that had just made the test), so each
figure is the range of the runs and is for comparing with the one beside
it:

| | Before | After |
|---|---|---|
| A move, 64 voxels across, the three maps, Sculpt and Transform | 6.4 to 19.1 ms | 6.8 to 16.1 ms |
| Of it, the surface under the map and whether it fits | not timed apart | 0.2 to 0.5 ms |
| The release in Sculpt, 64 voxels across | 0.2 to 0.8 ms | 0.3 to 0.8 ms |
| The release in Transform, 64 voxels across | 16.8 to 39.1 ms | 4.0 to 9.4 ms |
| A move dragged far off the model | the application went down | 275 to 362 ms, held at 280 (Stud), 281 (Horn) and 301 (Shingle) voxels across |
| Of it, finding the largest that fits | | 25 to 45 ms |
| The release in Sculpt, held at its largest | | 0.4 to 2.7 ms |
| The release in Transform, held at its largest | | 28 to 64 ms |

What it says:

- **A move at an ordinary size costs what it did.** The stamp's box is a
  little smaller than it was (it went down to the floor of the plate a
  body of its own used to be built on, a third of a half-width further
  than a stamp can change anything), and the question whether it fits is
  a count; neither shows through the spread of the runs.
- **A move held at its largest is a third of a second**, seventeen times
  the 20 ms a move is meant to cost, for one stamp. With symmetry on it
  was that for every mirror, which is seconds, and is not now: the table
  after this one.
  Nine parts in ten of it are the stamp itself: a copy of up to 64 million
  samples of the body as it was (256 MB), the map read at every voxel of
  its box, and the remesh. The search for the largest size is twelve
  measurements of the surface under the map in each mirror, a tenth of
  the move. **For one stamp the largest was not lowered for this**, by
  the lead's ruling in the brief: it is what a copy holds, and what is wanted is a
  coarse preview while a map this size is dragged, as a shape has
  (`app/insert_preview.rs`), or a stamp that reads the body a slab at a
  time as `Join::add` does and has no box to outgrow. Since issue 281 a
  stamp copies nothing: "A map dragged large", below, has what a move
  costs now.
- **The release in Transform is a quarter of what it was** at 64 voxels
  across. It reads the bricks the stroke wrote, once, where it built the
  map's shape and its plate again as a solid, voxel by voxel over the
  whole of its box.

**With symmetry on (2026-12-05, the review of pull request 280).** Each
mirror's stamp was held to a copy of its own, since that is what can be
set down, so a move held at its largest was a third of a second for every
stamp. The reviewer measured it in release, and it is seconds. Now the
stamps of all the mirrors **together** are held to what one copy holds
(`Fit::on`, `app/adding/fit.rs`: each stamp's copy counted in samples,
`Draped::samples`, and summed against `region::MAX_SAMPLES`). With no
symmetry that is one stamp against one copy, and nothing changes.

The instrument is `what_a_held_map_costs_with_symmetry`, beside the other:

```bash
cargo test --release -p hani-app -- --ignored what_a_held_map_costs_with_symmetry --nocapture --test-threads=1
```

A map pressed to the right of the middle of the opening ball and dragged
far off it, the mean of three moves by the application's messages.
"Before" is the reviewer's run of the same drag on `c4de06a`; "after" is
three runs on this machine, the range of them, **with a load average of
5.5, 6.4 and 7.1 as each began** (`uptime`: the release build that had
just made the test), so the figures are high if anything. Milliseconds a
move, Stud / Horn / Shingle:

| | Stamps | Before | After | Held at, voxels across |
|---|---|---|---|---|
| No mirror | 1 | 366 / 351 / 288 | 357 to 361 / 342 to 349 / 279 to 280 | 283 / 283 / 303, as before |
| Mirror X | 2 | 712 / 691 / 545 | 403 to 422 / 400 to 408 / 334 to 345 | 223 / 224 / 239 |
| Mirrors X, Y and Z | 8 | 2,807 / 2,689 / 2,156 | 527 to 536 / 514 to 529 / 424 | 144 / 144 / 153 |
| Eight copies round an axis | 8 | 2,787 / 2,723 / 2,148 | 563 to 571 / 541 to 560 / 437 to 445 | 148 / 148 / 155 |
| Sixteen copies round an axis | 16 | 5,527 / 5,297 / 4,230 | 641 to 653 / 638 to 653 / 550 to 558 | 122 / 123 / 130 |
| Sixteen copies and three mirrors | 128 | not run: 35 to 45 s by the reviewer's arithmetic | 1,385 / 1,052 / 1,117, one run | 62 / 62 / 68 |

Of each move, finding the size is 25 to 39 ms with no mirror, 31 to 45
with one, 55 to 71 with eight stamps, 63 to 81 with sixteen and 172 to 193
with 128: thirteen measurements of the surface under the map in each
mirror, less the mirrors after the one at which a size goes past.

What it says: **a move held at its largest is no longer a third of a
second a stamp.** It is a third of a second and as much again with sixteen
stamps, and not five and a half seconds. It is not flat, though the
samples copied are the same 67 million in every row: eight maps half the
size have twice the surface of one (arithmetic: eight times a quarter), and
what a stamp writes and the mesher then draws goes by surface. At 128
stamps a move is over a second, and that is no longer the copy: 128 maps
62 voxels across are 128 stamps of the size the first table has at 7 to
16 ms each (arithmetic: 0.9 to 2 seconds), held or not, and were on
`origin/main`.

The first table, retaken once on this branch with a load average of 6.4:
a move 64 voxels across 6.9 to 16.3 ms, held at its largest 277 to 346
ms, the release in Transform 4.0 to 8.4 ms and 29 to 66 ms held. As it
was, to within the runs.

**Not done.** The picture stamp (a Rivet) is not in the table: it is held
at a radius worked out by arithmetic, which costs nothing to find, and a
press of it at its largest (a box of up to 320 voxels a side) was not
timed, nor a row of them (issue 279). A picture stamp with symmetry on is
not held together as a map now is, its largest being one number for any
symmetry: what it costs there was not measured. What many stamps cost
beyond their copies, the surface they write and the remesh, is as it was.

### A row of stamps that keeps up (2026-12-05, issue 279)

The maintainer, of the brush *Rivet row*: "The stitch repeat brush is
pretty quick but the bolt/boss repeat brush is slow and nothing is shown
for several seconds." The ticket's causes were read from the code and not
timed, so the timing came first.

**The instrument.** `what_a_row_of_stamps_costs` (`hani-app`,
`app/replay.rs`, beside `what_a_stroke_costs`), run by hand:

```bash
cargo test --release -p hani-app -- --ignored --nocapture --test-threads=1 what_a_row_of_stamps_costs
```

*Rivet row* round the ball the application opens with (the ring of
`what_a_stroke_costs`, 240 moves), by the application's own messages a
frame at a time: at 0.25 mm and at 0.0625 mm (4610 dense bricks), at the
brush's own size (1 mm) and at four times it, two moves to a frame and
twenty-four; and *Stitches* beside it. For the frames that laid a stamp it
printed the time in the picks, the copy of the field, the plan, the undo
record, the writing, the remesh and the frame whole, how many stamps the
busiest frame laid, the longest frame, how many frames laid a stamp and
meshed none, and what the edits visited, by two clocks of its own, of an
edit's parts and of the copies. Since 2026-12-25 it reads the clock of
`what_the_operations_take` (`tally.rs`) in their place, and prints copying,
visiting, scanning and the rest of the edit where it had the copy, the plan,
the undo record, the writing and what the edits visited.

**Measured** in release on the maintainer's i7-10850H (12 threads).
"Before" is `fb60a0f` with the instrument added and nothing else, one run,
**a load average of 4.1 as it began** (`uptime`; the build that had just
made the test). "After" is two runs, **load averages of 4.6 and 8.1 as
they began**, the second straight after the first; where they differ both
are given. Milliseconds a frame that laid a stamp, the median and the
worst:

| *Rivet row* | Before | After |
|---|---|---|
| 0.25 mm, brush 1 mm (4 voxels), 2 moves a frame | 1.8 / 3.0 | 1.2 to 1.5 / 2.2 to 5.6 |
| 0.25 mm, brush 4 mm (16 voxels), 2 moves | 15.4 / 20.9 | 4.0 / 8.6 |
| 0.25 mm, 1 mm, 24 moves (up to 3 stamps a frame) | 3.2 / 5.0, **no stamp meshed** | 1.8 to 2.2 / 2.4 to 3.3, all meshed |
| 0.25 mm, 4 mm, 24 moves | 15.4 / 18.2 | 4.0 / 7.4 to 8.9 |
| 0.0625 mm, 1 mm (16 voxels), 2 moves | 10.0 / 21.5 | 7.7 to 11.1 / 13.8 to 14.7 |
| 0.0625 mm, 4 mm (held at the largest, 62 voxels), 2 moves | 212.8 / 296.4 | 38.0 to 41.3 / 113 to 117 |
| 0.0625 mm, 1 mm, 24 moves (up to 3 stamps a frame) | 23.1 / 30.0, **no stamp meshed** | 8.0 to 12.7 / 18.4 to 21.3, all meshed |
| 0.0625 mm, 4 mm, 24 moves | 208.4 / 296.3 | 42.0 to 44.9 / 101 to 115 |

And of a frame, the median of each part, for the two rows at 0.0625 mm
and two moves a frame:

| | 16 voxels, before | after | 62 voxels, before | after |
|---|---|---|---|---|
| The picks (thirteen a stamp, and the ring's) | 0.10 | 0.13 to 0.19 | 0.08 | 0.09 to 0.10 |
| The copy of the field | 0.77 | 0.58 to 0.69 | 15.2 (96 the first) | 11.5 to 13.2 (72 the first) |
| The undo record | 0.46 | 0.16 to 0.23 | 2.9 | 0.7 |
| The writing | 8.1 | 4.5 to 6.4 | 188.8 | 22.1 to 23.4 |
| The remesh | 1.1 | 2.0 to 2.8 | 0.0 | 3.2 to 3.4 |
| Bricks in a stamp's box, visited, unchanged | 90, 90, 85 | 90, 23, 18 | 1331, 1331, 1297 | 1331, 135, 101 |
| Samples copied a stamp | 2.4 million | 1.3 million | 55 million | 39 million |

*Stitches*, which the maintainer set it against and which this does not
touch: 1.0 / 1.8 ms at 0.25 mm and 4.0 / 5.7 at 0.0625 mm at its own
size; 91.5 / 158.5 at 0.0625 mm at four times it (96 voxels), which is
not quick either and is not this ticket's.

What it says:

- **"Nothing is shown" was a remesh not asked for.** A row asked for the
  remesh at a move that laid a stamp, and of the moves handled together
  between two frames only the last may mesh (issue 48, above). The
  remesh's median "before" is nothing at all at twenty-four moves a
  frame, and half what it should be at two: the stamps were laid and not
  drawn until a later one happened to be laid by the last move of a
  frame. `every_stamp_of_a_row_is_meshed_in_the_frame_it_is_laid_in`
  fails on `fb60a0f` with "3 moves a frame: 18 frames of 32 left a stamp
  laid and not meshed". So the remesh's median went up: it is now paid in
  the frame the stamp is laid in.
- **The time was every brick of the box visited**: 94 in a hundred came
  out as they went in at 16 voxels and 97 at 62. A press now passes over
  a brick under no stamp, deeper than the stamp reaches, or holding one
  value with nothing else in reach of a read
  (`hani_core::brush::stamp`, its heading), and within a brick it visits,
  over the voxels under no stamp. The largest stamp's writing is an
  eighth of what it was.
- **The picks were never it**: a tenth of a millisecond a frame.
- **A stamp 16 voxels in radius is still 5 to 7 ms**, most of it the
  voxels under the stamp in the bricks it visits: the image read, the
  shift worked out and the copy read between eight samples, for every
  voxel of the column over the stamp in a brick that has the surface in
  it or beside it, changed or not.

**A frame's worth to a frame** (`app/rows.rs`): a move of the pointer
that owes more stamps than a frame has time for (8 ms of them; a frame
lays at least one) has the rest laid in the frames after, each drawn,
and the release waits for the last. The ring above never owed any: its
busiest frame laid three. What holds it is a test, with a frame's time
set to nothing so that every frame lays one stamp
(`a_long_fast_move_is_laid_over_the_frames_after_it_and_none_of_it_is_dropped`).

**The row is the row it was.** Twelve rows and two single stamps, hashed
whole (`what_the_rows_come_to`, printed and compared between commits):
the same fourteen numbers at `fb60a0f` and after. And tests on any
machine: the core's press against one that visits every voxel of every
brick, and the application's row against the loop of `fb60a0f` kept in
the test. Two things it is not, both found by the review of pull request
289: a press whose top points along its normal (not one the application
makes) is a stamp turned any way across the surface, where on `fb60a0f`
its axes were skewed; and a row laid over several frames is not to the
bit the row laid in one where a stamp puts the body into a brick it was
not in (up to 0.00018 of a voxel, the pick being clipped to a box kept
only at the remesh).

**Not done.**

- A stamp at the largest it may be (62 voxels in radius, 124 across) is
  38 to 45 ms a frame and 100 to 117 ms for the first, over the 15 to 20
  a feature is landed at. The first is the copy's memory being touched
  for the first time; the rest is the copy and the two million voxels
  under the stamp. The copy is still of the whole column over the stamp
  to the top of its box, most of it empty air: a copy of only the bricks
  a press visits would be about a quarter of it (arithmetic, from the
  bricks counted above, not built).
- With a mirror the copies are of the whole boxes as before, one for each
  twin. Not timed.
- A brick that holds one value beside one that does not is visited whole
  under the stamp, where only the part within reach of the other can
  change.
- A press or a key while stamps are owed lays them all at once (about
  half a second on the ball in the dev profile, the reviewer's figure),
  and a finger or a Windows pen in Ink mode does so at every move. (Since
  issue 414 a held modifier and a finger's move wait, a press does not: "A stroke
  laid over the frames after it", below.)
- Nothing here was seen on a screen, and the frame of a real window (the
  upload, the draw) is not in these figures.

### A map's own body, read at its surface too (2026-12-09, issue 306)

A voxel of the body a map leaves in Transform now stands proud also where
the surface crosses an edge out of it more than a voxel off the surface
before. That reads the voxel's six neighbours, for each voxel inside the
lifted body that the old reading did not already mark. It runs only at the
release, so the release is what was timed: `what_a_move_of_a_map_costs`
(above), twice on this branch and twice with `origin/main`'s
`solid/lifted.rs` put in its place, in turn, **with a load average of 3.8
to 8.3** (`uptime`, the release builds between the runs). Milliseconds the
release, Stud / Horn / Shingle, the two runs:

| | Before | After |
|---|---|---|
| 64 voxels across | 4.4, 10.1 / 3.8, 4.2 / 4.8, 4.9 | 4.8, 10.1 / 3.1, 8.2 / 4.0, 4.0 |
| Held at its largest | 63.7, 47.6 / 40.4, 29.6 / 69.7, 61.1 | 60.1, 47.4 / 29.5, 42.7 / 89.1, 61.2 |

What it says: the two overlap in every row, and no difference could be
told apart at that load. Eight runs of each, below, found one, for the
Horn at its largest. The moves themselves do not run the lift and
are not in the table.

**Over how steep the field before is** (the review of pull request 311).
The reading at the surface is now divided by the gradient of the field
before, six more reads of the undo record at each voxel where the surface
crosses an edge. Timed the same way, from three test binaries of
`hani-app` built once each from copies of the workspace that differ only
in `crates/hani-core/src/solid/lifted.rs`: `origin/main`'s, the first
round's (`d3cd765`) and this one. Each build's log was checked for
`Compiling hani-core` from its own copy. They were run in turn, eight
rounds on all threads **at a load average of 4.4 to 12.9**, then six on
one thread (`RAYON_NUM_THREADS=1`) **at 1.1 to 3.7** (11.0 before the
first of the six, the runs before it falling away), `uptime` before each
run. Milliseconds the release, least and median:

| All threads, of eight | `origin/main` | First round | Divided |
|---|---|---|---|
| Stud, 64 across | 3.8, 5.3 | 3.8, 4.4 | 3.6, 7.1 |
| Horn, 64 across | 3.4, 5.4 | 3.3, 6.2 | 3.1, 3.9 |
| Shingle, 64 across | 3.9, 5.2 | 3.5, 5.2 | 3.9, 4.8 |
| Stud, at its largest | 61.9, 64.5 | 61.2, 65.1 | 60.9, 63.0 |
| Horn, at its largest | 27.4, 29.2 | 40.0, 44.2 | 42.5, 44.3 |
| Shingle, at its largest | 59.6, 60.2 | 50.3, 62.2 | 60.6, 62.0 |

| One thread, of six | `origin/main` | First round | Divided |
|---|---|---|---|
| Stud, 64 across | 9.1, 9.2 | 8.7, 9.2 | 9.3, 9.5 |
| Horn, 64 across | 8.1, 8.1 | 7.7, 8.1 | 7.7, 8.2 |
| Shingle, 64 across | 9.4, 9.5 | 9.5, 9.6 | 9.5, 9.6 |
| Stud, at its largest | 64.0, 64.5 | 65.9, 66.3 | 66.8, 67.0 |
| Horn, at its largest | 37.5, 39.0 | 39.1, 40.2 | 40.3, 40.5 |
| Shingle, at its largest | 73.1, 73.7 | 74.6, 75.4 | 75.9, 76.5 |

What it says:

- The division costs little beside the first round: on one thread 0.3
  to 1.1 ms by the medians at the largest size, and under 0.4 at 64
  across. On all threads the two agree in the least times and the
  medians but one, Stud at 64 across, where the runs of every tree fall
  near 4 ms or near 10 and a median of eight moves with how many fell
  high.
- The reading at the surface as a whole, both rounds against
  `origin/main`, costs on one thread at the largest size 2.8 ms by the
  least for all three, and 1.5 to 2.8 by the median (the Horn's 39.0 to
  40.5, the least of the three). As a share that is 3.8 to 3.9 percent
  by the median, and by the least 3.8 for Shingle, 4.4 for Stud and 7.5
  for the Horn (2.8 of 37.5) (arithmetic, from the table).
- On all threads the Horn held at its largest releases in 27 to 30 ms on
  `origin/main` (seven runs of eight) and in 40 to 45 ms on both rounds
  (six of eight each); the rest were 58 to 68 on every tree. That is 15 ms,
  where on one thread it is 1.5. Why the work of the reading costs ten
  times as much spread over the cores as on one was not found: it takes
  no lock, and reads only. At 64 across and for Stud and Shingle there is
  no such difference. A release of 44 ms is once a move, not once a
  frame. This was issue 314, and is no more: measured again on 2026-12-31,
  the Horn 281 voxels across is released in 0.4 to 0.7 ms on four threads
  and 1.3 to 2.2 on one, and a move of it takes 27 to 34 against 93 to 103.
- The table for these runs first committed on this branch was wrong:
  cargo did not rebuild copies whose files were older than its last
  build, and all three binaries held `origin/main`'s `lifted.rs`. The
  copies' sources are now touched before each build, and the log checked.
- The third round made the steepness never less than one. That was not
  timed: where it was a comparison and a choice it is now a `max` of the
  same two numbers, once for each voxel that reads a crossing, and the
  steepness is read where it was read before, no more often. A check at
  the steeper end of the edge, which would have read the steepness a
  second time, was tried and taken out without being timed, since it
  changed no count the review's films gave.

### A metallic's flakes reflect about their own lean (2026-12-12, issue 367)

What a surface reflects of the sky, the ground and the room is taken about
`glint`, a metallic flake's leant normal, where it was taken about the
smooth normal (`shade` in `sculpt.wgsl`): the same arithmetic on another
vector, and the faded flake's `normalize` now skipped. **On the graphics
card** (the GTX 1650 Ti above, `what_the_lights_cost`, three runs'
medians each, load 1.4 before and 1.1 after by `uptime`):

| Surface | Before | After |
|---|---|---|
| Bare clay, default rig | 1.79, 1.62, 1.63 ms | 1.52, 1.62, 1.62 ms |
| A metallic, default rig | 3.95, 3.93, 3.94 ms | 3.88, 3.87, 3.88 ms |
| A metallic, Sky | 2.86, 2.85, 2.87 ms | 2.81, 2.84, 2.84 ms |
| Chrome, Sky | 2.67, 2.68, 2.68 ms | 2.60, 2.68, 2.68 ms |

Nothing that can be told from the card's own wander. The two Sky rows are
new to the instrument.

### A layer's smoothing, which costs more than it did (2026-12-13, issue 381)

Not a change made for speed: one that is slower, and says by how much. A
brush that lays one layer smoothed by one blend toward a voxel's six
neighbours, which did nothing to see (section 16 of `docs/STUDIO-PLAN.md` before issue 466). It now
smooths last, by a blur of the layer as laid, made again by each stamp
that changes what was laid: the layer, a blurred copy on a coarse grid of
what was laid, and a pass that takes each voxel toward where the blur puts
the surface.

`what_a_layer_costs` (`brush/compound/layer.rs`, ignored, run by hand in
release): forty stamps a quarter of a radius apart along a ball of sixty
voxels at a strength of 0.3, the best of five, on the i7-10850H and its 12
threads. A stamp of a layer, in milliseconds. Before is `main` at
0d1ec96, one run; after is two runs, and a range where they differ.

| Brush | 8 voxels, before | after | 12, after | 24, before | after | 48, after |
|---|---|---|---|---|---|---|
| Smooth | 0.24 | 1.9 to 2.0 | 3.8 to 6.0 | 1.45 | 10.8 to 12.3 | 31 to 32 |
| Draw with half a smooth | 0.34 | 2.0 to 2.1 | 4.1 to 4.2 | 2.01 | 9.7 to 10.8 | 39 to 40 |
| Clay with half a smooth | | 2.0 | 3.9 | | 8.6 to 10.2 | 39 |
| Draw | 0.31 | 0.32 | 0.91 | 1.74 | 1.8 | 12.7 |
| Clay | 0.24 | 0.24 | 0.73 | 1.31 | 1.3 | 9.6 |

A brush that does not smooth costs what it did. The before of 12 and 48
voxels, and of Clay with a smooth, was not taken.

It was built first with what was laid written back into the field for the
blur to read, and that is what was probed for where the time goes: Smooth
at 48 voxels, the mean of 200 stamps, laying the layer 9.9 ms, writing
what was laid back 4.8, the blurred copy 2.6, the pass that smooths 17.9.
A review found that write did not reach as far as the blur reads, so the
copy is now made of what was laid where anything was and of the field
elsewhere (`smoothed_over`, a row of a brick at a time as the copy is
read), and nothing is written back. That version, three runs: Smooth 3.2
ms at 12 voxels, 8.9 to 14.2 at 24, 35 to 36 at 48; Draw with half a
smooth 3.5, 12.6 to 17.0, 43. So the mend costs about half a millisecond
at 12 voxels and saves three or four at 48.

One thing was done for speed. A read of the blur is 27 cells and a table.
Where the cell nearest a point and the 26 round it are all past the same
end of the band the read is that end, and a mark a cell says so
(`ends_of`, `brush/reach/laid.rs`), worked out along each axis in turn
when the copy is made.

| A stamp of a layer of Smooth, as first built | Every read made | A read known is not made |
|---|---|---|
| 24 voxels | 11.0 ms | 8.9 ms |
| 48 voxels | 43 ms | 35 ms |

One run each. A test holds a read that is not made to the read that
would have been, to the bit.

Not done, and issue 382: the box of what a stamp changed is kept by
brick, so the pass that smooths goes over most of the stamp's box where
the stamp won its forward half; the pass reads a voxel at a time; a stamp
over empty space has a copy made for nothing; and the largest brush (80
voxels) was not measured.

### The sweep cutter (2026-12-14, issue 386)

Not a change made for speed: a new cutter, stage K1 of
[`SKETCH.md`](SKETCH.md), and what it costs beside the planes it stands
next to. Nothing in the application uses it yet. On the i7-10850H and its
12 threads, shared with other agents' builds; one run each.

**The bench's cut rows** (`benches/budget.rs`, `cut baseline`, report
only). The fixture's spur cut through by a prism; "sweep 16" is the same
prism as "16-plane" given as the sweep of its outline, and 64 and 1000 are
outlines of that size with a ripple of 15 in a hundred, so they reach
further and cross more bricks. Load 1.95 before and 4.28 after the first
run, 1.68 and 4.45 the second.

| Row | Crossed bricks, first | clip, first | Crossed bricks, second | clip, second |
|---|---|---|---|---|
| 16-plane, through | 37 | 2.9 ms | 37 | 2.9 ms |
| sweep 16, through | 105 | 22.4 ms | 37 | 10.3 ms |
| sweep 64, through | 105 | 29.4 ms | 79 | 22.2 ms |
| sweep 1000, through | 105 | 136.1 ms | 79 | 105.7 ms |
| eye 64, through | 33 | 16.7 ms | 33 | 16.6 ms |

The first run classed a swept brick by the half diagonal of its box, so a
brick along the prism's axis that the planes leave whole was crossed. The
second classes it by how far the box reaches across the frame and, for the
cap, along it: the same 37 bricks as the planes. What is left is a crossed
brick's fill: dividing the clip by the bricks crossed (arithmetic, so the
classification's own time is in it), about 0.28 ms a brick for 16 or 64
points against 0.08 for 16 planes, and 1.34 ms for 1000.

**A brick filled** (`what_a_sweep_costs`, `sweep/tests.rs`, ignored, run
by hand in release): sixteen bricks across a rippled outline 9 mm round at
a voxel of 0.25 mm, swept, or 0.3 round 30 mm from the eye, the best of
three, in milliseconds a brick. "Filled" is the fill the cut uses; "voxel
by voxel" is every voxel measured against every segment, which is what a
fill without the near lists would cost. Load 2.46 to 2.40 for the first
run, 3.77 to 2.70 for the second (after the classification above).

| Outline | Swept, filled | voxel by voxel | from the eye, filled | voxel by voxel |
|---|---|---|---|---|
| 16 points | 0.41 | 2.30 | 0.51 | 6.59 |
| 64 | 0.61 | 6.42 | 1.14 | 26.33 |
| 256 | 1.28 | 23.46 | 3.07 | 110.94 |
| 1000 | 3.61 | 89.20 | 9.79 | 417.09 |

The first run, before the swept near lists were cut to the reach across
the frame: swept 0.46, 0.80, 1.50 and 4.41 filled, 2.43, 6.83, 23.61 and
90.93 voxel by voxel; from the eye within a hundredth of these.

A voxel measures the segments near its block of eight, so the cost does
not follow the number of segments in the outline but how densely they run
past the block: 1000 points on the same outline are about fifteen times as
dense as 64, and cost about six times as much filled and fourteen times
voxel by voxel. The ticket's sentence, "the cost per voxel does not grow
with the number of segments", holds for segments added elsewhere in the
outline, and not for an outline drawn more finely.

Tried and dropped: a table of the distance on a grid of half a voxel, as
the revolve has. It reads bilinearly, so it is not the value to the bit,
and from the eye the outline's picture shrinks with depth, so no one grid
step suits every depth.

Not done, for a ticket: a sketch's outline thinned before it is cut
(stage K2 thins a freehand path by Douglas-Peucker at 3 px, which bounds
the density); "sweep 64" at 22 ms is past the 15 to 20 ms a feature may
land at; a brick that reaches the eye's plane tests every segment. (The
cost of a dense outline was mended on 2026-12-23: "An outline by its near
edges", below.)

### The cut drawn with the sketch (2026-12-14, issue 387)

Not a change made for speed: stage K2 of [`SKETCH.md`](SKETCH.md), which
cuts what is drawn with the sweep above where main cut a hull to a depth.
What a cut costs at its release (`what_a_sketched_cut_costs`,
`app/sketch_cut_tests.rs`, ignored, run by hand in release), in a new
document as it opens, the best of three; the same drags on main at
b8bd8df, where the test was added by hand and not kept. On the i7-10850H,
shared with other agents' builds; load 4.44 before main's run and 6.08
after it, 3.25 and 4.72 for the branch's.

| Drawn | main | the branch |
|---|---|---|
| A straight drag across the ball | 37.8 ms, 252 bricks | 35.0 ms, 252 bricks |
| The bowed drag of the reproduction | 38.3 ms, 244 bricks to 61 mm | 85.3 ms, 257 bricks, through |
| A loop 100 px round, to its depth | 46.4 ms, 148 bricks | 107.4 ms, 112 bricks |
| The same loop, through | 59.1 ms, 148 bricks | 92.3 ms, 112 bricks |

The straight line is a plane on both and costs the same. The bowed drag
was a hull wedge cut to a depth on main, which is what left the leftovers;
it is a sweep from the eye through the whole ball now. The loop is anchored
at the surface under it where main took the view's target, so its hole is
smaller (112 bricks against 148); its cut is a swept outline, and the cap
of one to its depth reads up to 128 first hits (an 8 by 8 grid and 64
points of the outline, arithmetic from the constants) besides the 64 of the
anchor. How the 107 ms divides between the anchor, the cap and the fill was
not measured.

Each is one hitch at the release of a cut, not a cost a stamp or a frame.
Not done, for a ticket: a cut drawn round or through at over 80 ms,
against the 15 to 20 ms a feature may land at. (Issue 397: how the time
divides, and what was mended of it on 2026-12-23, is in "An outline by its
near edges", below; what its release still holds is in "A sketched cut's
release, measured as the window sends it".)

What a move of the pointer costs while a Freehand line of 4001 points is
dragged, with the mirror's twin and without it (`what_a_move_costs`, the
same file, ignored, run by hand in release): one move and the drawing of
the layer's picture, the best of the last ten moves. The twin casts up to
64 rays to the first surface, and for a closed line up to 64 more for the
anchor (arithmetic from the constants). On the i7-10850H, load 2.26 to
4.34 over the runs.

| Drawn | no mirror | Mirror X | Points in the line |
|---|---|---|---|
| A wiggly loop, closed | 0.54 ms | 2.39 ms | 818 |
| The same, left open at 3600 points | 0.51 ms | 1.39 ms | 731 |

Since issue 401 (2026-12-29) the twin follows the carried-on parts of an open
line too, 24 points each, halves a step that goes off along the view, and
asks at most 128 rays whether the model hides a point, all spread over the
cores. The same measurement before and after, release build, a virtual
machine of 4 cores, load about 3:

| Drawn | no mirror, before / after | Mirror X, before / after | Points in the line |
|---|---|---|---|
| A wiggly loop, closed | 9.53 / 9.49 ms | 10.12 / 10.15 ms | 1583 |
| The same, left open | 0.64 / 0.32 ms | 0.54 / 0.88 ms | 1432 |

So the twin is about 0.6 ms of a move. The loop's 9.5 ms are there with no
mirror and were not looked into.

### The mask drawn with the sketch (2026-12-14, issue 388)

Not a change made for speed: stage K3 of [`SKETCH.md`](SKETCH.md), the
mask laid along a sketch through `cutters_mask` and
`Volume::lay_mask_region`. What it costs at its release
(`what_a_sketched_mask_costs`, `app/sketch_mask_tests.rs`, ignored, run by
hand in release), in a new document as it opens, the best of three, the
same drags as the cut's beside it in the same run. On the i7-10850H,
shared with other agents' builds; load 4.79 before the run and 5.31 after
it (`uptime`).

| Drawn | the cut | the mask |
|---|---|---|
| A straight drag across the ball | 40.5 ms, 252 bricks | 40.1 ms |
| The bowed drag | 60.8 ms, 279 bricks, through | 47.2 ms, through |
| A loop 100 px round, to its depth | 96.3 ms, 112 bricks, 61 mm | 42.6 ms, 61 mm |
| The same loop, through | 90.7 ms, 112 bricks | 46.5 ms |
| The loop to its depth with Shift, over a line already masked | | 143.3 ms |

The mask builds the same cutters as the cut and then lays a region where
the cut removes material, remeshes and counts loose pieces; how the cut's
extra time divides among those was not measured. Shift's softening read
then one pass of the mask card's Blur over the whole of the mask's band before
it laid anything (`MaskField::filtered`), which is what the 143 ms adds;
that it is the blur was not measured either, only that the same loop
added, which does not read it, costs 42.6 ms. Erase was not timed.

Each is one hitch at the release, not a cost a stamp or a frame.

Since issue 405 (2026-12-29) the blur is made in the region's own bricks and
no others (`MaskField::filtered_at`), so a soften costs what is drawn over
and not what is masked. The last row before and after, release build, a
virtual machine of 4 cores, load about 3: 121.8 ms and 83.6 ms, where the
same loop added costs 51.6 and 49.1 ms.

### The revolve's ring (2026-12-14, issue 389)

Not a change made for speed: stage K4 of [`SKETCH.md`](SKETCH.md), which
spins a closed profile as a ring and leaves the open one as it was. What
`revolve` costs in the core (`what_a_revolve_costs`, `revolve.rs`,
ignored, run by hand in release), at the application's 0.25 mm voxel, the
best of three. The open cases also on main at 5e1eb63, run twice there
with the test added by hand and not kept, with main's `revolve.rs` and
`outline.rs` put in the branch's tree. On the i7-10850H, shared with other
agents' builds; load (`uptime`) 3.85 before the branch's first run and
4.04 after it, 3.49 and 3.70 for main's first and 3.41 for its second, and
3.04 and 3.71 for the branch's second.

| Profile | main | the branch |
|---|---|---|
| Open, an upright line 10 mm out and 25 tall, 48 bricks | 8.3, 8.1 ms | 8.1, 8.4 ms |
| Open, a vase of 64 points, 56 bricks | 8.7, 8.6 ms | 8.6, 8.9 ms |
| Open, an upright line 23 mm out and 16 tall, 144 bricks | 49.2, 49.2 ms | 36.9, 37.5 ms |
| Closed, a loop of 48 points 3.3 mm round, 10 mm out, 32 bricks | | 4.3, 4.3 ms |
| Closed, a loop of 64 points 8 mm round, 15 mm out, 120 bricks | | 46.7, 40.2 ms |

The open profile makes the same field to the bit (the core's
fingerprint test is unchanged). The third row is not as clean as these
two runs make it. The review of pull request 408 ran it again, main and
the branch interleaved, five rounds, in release, at a load of about 2.6
to 3.3 (`probe_the_23mm_line_timed`): main took 48.1 to 63.2 ms and the
branch 34.5 to 54.5 ms, the branch the quicker in four rounds of five,
and the field the same to the bit in every round. So the branch is no
slower, and quicker within this machine's noise at that load; no more
than that is claimed. A ring reads the same table as an open profile, so it costs
what an open one of as many bricks does; filling its table walks every
edge for each cell, as the open one does (until 2026-12-23: "An outline by
its near edges", below).

Each is one hitch when Revolve is pressed, not a cost a stamp or a frame.

### The brush laid along a sketch (2026-12-14, issue 390)

Not a change made for speed: stage K5 of [`SKETCH.md`](SKETCH.md), which
lays the brush along a sketched line at Apply, in one message. What that
costs (`what_a_sketched_stroke_costs`, `app/sketch_stroke_tests.rs`,
ignored, run by hand in release): a Line across the ball of a new
document, 173 pixels after the walk in steps of 2 px, the best of three,
beside the same pixels sent as a drawn stroke at once. Run three times on
the i7-10850H, shared with other agents' builds; load (`uptime`) 11.21
before the first run and 6.03 after it, 5.79 and 6.13 round the second,
6.13 and 5.44 round the third.

| Brush | Laid along the sketch | The same pixels drawn |
|---|---|---|
| The default | 16.0, 16.6, 16.7 ms | 14.0, 15.1, 17.3 ms |
| Radius 12 mm | 32.3, 45.6, 32.2 ms | 33.1, 25.4, 28.5 ms |

The two are the same work, by the same road (the bit-for-bit test holds
them to it), and differ by this machine's noise at that load. The cost is
one hitch at Apply for the whole line, where a drawn stroke spreads the
same work over the frames it is drawn in: within 15 to 20 ms at the
default brush, about twice that at 12 mm. A long line is laid over several
frames since issue 414: "A stroke laid over the frames after it", below.

### A move of a knot with a cable in hand (2026-12-20, issue 571)

Not a change made for speed: stage K6 of [`SKETCH.md`](SKETCH.md), which
draws the tube a cable will make along a sketched line, and makes it
again at each move of a knot. What a move costs
(`what_a_move_of_a_knot_costs`, `app/sketch_tube_tests.rs`, ignored;
`cargo test --release -p hani-app -- --ignored what_a_move_of_a_knot_costs
--nocapture`): a Curve of twelve knots over the ball of a new document,
481 pixels of line, the X and Y mirrors on, each move one pointer event
and the frame after it, each seen to change the tube drawn; the best and
the worst of 20. One run on the i7-10850H, shared with other agents'
builds; load (`uptime`) 6.35 before and 4.45 after.

| Cable | Radius 3 mm | Radius 12 mm |
|---|---|---|
| Laid | 2.02 to 2.29 ms, 6,656 triangles | 2.27 to 2.45 ms, 3,968 triangles |
| Hung | 1.01 to 1.12 ms, 6,272 triangles | 1.29 to 1.41 ms, 4,224 triangles |

A laid cable costs about twice a hung one: each sample of its line is
cast onto the model. Uploading the mesh to the graphics card is not in
these numbers (the build machine draws offscreen in the tests, not here).

### The cable's preview is its surface (2026-12-30, issue 592)

Not a change made for speed: the tube of a cable is no longer swept along
its path but is the surface of what Apply adds, soft join and mirrors with
it (`app/insert_preview.rs`). What a move costs, one pointer event and the
frame after it: `what_a_move_of_a_knot_costs` as above, and
`what_a_long_freehand_cable_costs`, a Freehand scribble of 5,083 pixels over
the ball in 300 moves, no mirror (both in `app/sketch_tube_tests.rs`,
ignored). One run each in release on a container of 4 processors, not the
machine of the tables above; load (`uptime`) 2 to 3, the tests' own. The
mesher is parallel, and had the three threads `scripts/cargo-serial.sh`
gives a `cargo test` there; the sweep had one.

| A move, at the worst | swept | the surface |
|---|---|---|
| A knot, laid, 3 mm | 1.5 ms | 7.5 ms |
| A knot, laid, 12 mm | 1.8 ms | 4.1 ms |
| A knot, hung, 3 mm | 0.5 ms | 5.5 ms |
| A knot, hung, 12 mm | 0.8 ms | 2.4 ms |
| The scribble, laid, 0.25 mm | 16.2 ms (mean 5.5) | 21.1 ms (mean 12.4) |
| The scribble, laid, 1 mm | 5.6 ms (mean 3.2) | 17.6 ms (mean 8.2) |
| The scribble, hung, 0.25 mm | 5.2 ms (mean 2.0) | 8.7 ms (mean 5.3) |
| The scribble, hung, 1 mm | 1.7 ms (mean 0.7) | 5.6 ms (mean 3.1) |

Of a laid scribble's move 5 to 7 ms at the end is the line dropped onto the
model, as before; that, and Apply's 0.2 to 0.5 s, are issue 586's. A shape
dragged out (`what_a_move_of_an_insert_costs`) is drawn by the same mesher,
and a move of a ball or a box went from 4.6 to 7.8 ms to 1.9 to 2.8, because
the grid is made only near the surface.

What it took, on the thin scribble laid at half the length: 118 ms with every
run near a block asked of each corner it reads; 58 with nearly straight runs
drawn as one and what is hidden in the body left alone; 23 with a row of
corners asked at once (`Solid::lower`) and the cells with no surface passed
over; 8 with cells no finer than such a line can show.

**On one thread**, as in a browser (a native build with
`RAYON_NUM_THREADS=1`, not a browser): the scribble laid at 0.25 mm 56.1 ms at
the worst, mean 28.4; at 1 mm 28.6 and 16.2; hung 22.4 and 14.1, 14.6 and 8.0.

**With radial copies.** Each copy meshed where it is was found in review to
cost more than the sweep. Past 30,000 cells in all one is meshed and the
others are that mesh carried, without the join. One picture of a laid line of
477 mm, 0.25 mm voxels, join at its softest but where said; the first two
columns are the reviewer's, on the same container:

| Radius, copies besides the first | swept | each meshed, 4 threads / 1 | now, 4 threads / 1 |
|---|---|---|---|
| 0.25 mm, 1 | 5 ms | 42 / 122 ms | 11 / 23 ms |
| 0.25 mm, 15 | 61 ms | 354 / 1,306 ms | 31 / 54 ms |
| 0.25 mm, 31 | 116 ms | 586 / 2,268 ms | 55 / 105 ms |
| 0.25 mm, 119 | 379 ms | 1,941 / 7,776 ms | 56 / 96 ms, 33 of the 120 drawn |
| 1 mm, 15, join 1 | 12 ms | 33 / 119 ms | 16 / 29 ms |
| 1 mm, 119, join 1 | 111 ms | 187 / 771 ms | 41 / 63 ms |

The cells are sized for all the copies together, and no more than two million
triangles are drawn. Without that the 120 places of a 1 mm cable 113 mm long
were 3.4 million, which the overlay's one buffer cannot hold (256 MiB by wgpu's
default, 28 bytes a vertex, and it grew to a power of two), and wgpu panicked,
as the sweep's did from 477 mm. The buffer is held to the device's limit now
as well, and says once in the log when it leaves something out.

### A long cable, laid in one pass (2026-12-30, issue 586)

A cable along a line is thousands of short runs, and each was joined on its own: for one
scribble the bricks round a run planned, opened, copied and put back 2,589 times over 48
bricks. That is copying and visiting and not the join's own arithmetic, so it is mended in
`solid::Join`, which a cable, an insert and a body made of solids share:
every brick is opened once, with the solids that reach it in their order
(`solid/pass.rs`). What it leaves is the same to the bit, a mask's shares too.

`what_an_apply_of_a_long_cable_costs` (`app/sketch_tube_tests.rs`, ignored), a Freehand
scribble of 0.5 m over the ball, release, a container of 4 processors that nothing else
used, 4 threads. Milliseconds of the thread that draws, at Apply:

| | Before | After |
|---|---:|---:|
| Sculpt, laid, 0.25 mm | 496 | 62 |
| Sculpt, laid, 1 mm | 294 | 64 |
| Sculpt, laid, 0.25 mm, softest join (8 voxels) | 18,667 | 65, and in place after 4.8 s |
| Sculpt, laid, 1 mm, softest join | 6,664 | 15, and in place after 2.0 s |
| Sculpt, hung, 0.25 mm | 382 | 53 |
| Sculpt, hung, 1 mm | 225 | 57 |
| Place, laid, 0.25 mm | 429 | 54 |
| Place, laid, 1 mm | 264 | 60 |
| Place, hung, 0.25 mm | 352 | 51 |
| Place, hung, 1 mm | 226 | 49 |
| Sculpt, laid 0.25 mm, ending four windows outside | 538 | 75 |
| Sculpt, laid 3 mm, ending four windows outside | 471 | 5, and in place after 0.15 s |

**Past 100 ms it goes beside the window** (`app/long_work.rs`). Which it is is told by the
voxels of the pieces' boxes (`Join::work_of`): 4 to 10 ns each on that machine, narrow join
or wide, and from 10 million on, about 80 ms, it is a long work. In a browser, which has no
thread to give it, it is done at once.

**On one thread** (`RAYON_NUM_THREADS=1`, which `scripts/cargo-serial.sh nextest` sets by
itself; the table is of 4) a cable done in the press takes 153 to 272 ms, and the thin one
with the softest join 14.4 to 14.8 s, as the review of pull request 889 measured. A browser
is nearest to that, and was not measured itself.

**A wide join is still seconds.** Each run's part of it works the body's distance out over a
box of its own, 580 million voxels in all for the thinnest scribble, and only the cores
share that. One box for several runs would be less work and not the same bits.

**The line dropped onto the model** was 5 to 7 ms of a move at the end of the scribble, for
each pixel of the line was dropped at every move. A pixel that is in the line as it was in
the move before is not dropped again: over the 300 moves 69,590 of 392,732 were, 18 in 100.
It is not the end alone, because a Freehand line is fitted again at each move and now and
then lies a little otherwise further back. A move costs, `what_a_long_freehand_cable_costs`,
one run each, worst (and mean): laid, 0.25 mm, 21.1 ms (12.4) before and 19.8 (11.0) after;
laid, 1 mm, 17.6 (8.2) and 9.6 (6.1). What is left of the thin one's is its surface, 11 ms.
A hung line through space is not dropped, and its picture was not touched.

**One shape alone costs a little more.** The pass lists what is to be done to each block
before it writes, which for one solid is work for nothing. `insert_profile`, both versions
built first and run in turn, three times each, milliseconds to set down a move:

| Shape, voxels to its edge, join | Before | After |
|---|---:|---:|
| Ball, 12, 1 voxel | 0.54 to 0.62 | 0.73 to 0.79 |
| Ball, 40, 1 voxel | 2.26 to 2.37 | 2.50 to 2.66 |
| Box, 40, 1 voxel | 3.47 to 3.67 | 3.57 to 3.92 |
| Ball, 40, 8 voxels | 28.3 to 31.4 | 27.8 to 30.7 |

The field left is the same, by the sum it prints.

**Not done:** a wide join of a long cable quicker than its runs one by one, above. What a
hung cable costs when it is joined, at the next press, was not measured.

### A closed sketch shades what goes (2026-12-21, issue 399)

Not a change made for speed: the layer of a closed sketch in perspective
shades each surface point seen that the cut or the mask will take
(`app/sketch_shade.rs`), where it shaded the outline on the glass. It
looks at the view once a sketch, a ray to the first surface every 4 px,
and at each move builds the cutter and asks it of each point seen. What a
move costs (`what_a_closed_shading_costs`, `app/sketch_shade_tests.rs`,
and `what_a_move_costs`, `app/sketch_cut_tests.rs`, both ignored;
`cargo test --release -p hani-app -- --ignored --exact <name>
--nocapture --test-threads=1`), in the tests' viewport of 800 by 600 over
the ball of a new document, in perspective. Before is the same branch
with the outline put back by hand. One run each on the i7-10850H, shared
with other agents' builds; load (`uptime`) 4.88 before the run of before
and 5.42 after it, 5.01 and 5.50 for after.

| Drawn | before | after |
|---|---|---|
| A loop of 40 px, Through on: the first move that shades | 0.01 ms | 84.3 ms |
| The same, each move after, best to worst of 227 | 0.00 to 0.02 ms | 0.99 to 2.90 ms |
| The same, Through off, each move after | 0.00 to 0.20 ms | 2.27 to 3.55 ms |
| A loop of 300 px round the model, Through on: the first move | 0.01 ms | 88.9 ms |
| The same, each move after, of 29 | 0.00 to 0.07 ms | 1.96 to 2.44 ms |
| The same, Through off, each move after | 0.00 to 0.07 ms | 3.35 to 5.26 ms |
| A wiggly loop of 1583 points, closed, a move (best of the last ten) | 0.54 ms | 13.70 ms |
| The same, Mirror X | 2.59 ms | 14.99 ms |

Each move after the first follows the pointer inside the 15 to 20 ms a
feature may land at. The wiggly loop costs most: its cutter is built
from 1583 points at each move. How its 13.7 ms divides between building
the cutter and asking it was not measured. Through off costs about a
millisecond more than on; the cutter with Through off reads up to 128
first hits for its cap that Through on does not (arithmetic from the
constants of `depth_cap`), which was not timed alone. An open line is shaded as
before (0.52 ms against 0.51).

The first move that shades looked at the view, a hitch of 84 to 91 ms
once a sketch at 800 by 600 and, at 1920 by 1080, of 0.3 s, then again
at every frame of a turn of the view. Round two of the review made it
cheap and took it off the frame; the next part says how and what it
measured.

#### Round two: the look, cheaper, a frame's worth to a frame, and not while the view moves

The review of pull request 606 measured the look at 1920 by 1080 with a
probe of its own (`probe606_cost`, not in the tree) and held the pull
request for it. Round two, by the lead's decisions on it:

- each ray stops at its first surface (now `RayBody::first_crossing`, the
  march `raycast_with` uses) where it read every solid span along it;
- only the points of the grid where the loop's prism can meet the boxes
  of the drawn bodies are looked at (`shading_window`), and, with Flip
  on, all the points over those boxes, for the outside of the loop is
  then taken; the prism widens with depth in perspective, and on the
  ball of a new document at 1080p it and the box cover about the whole
  view, so both windows are about the whole grid there (509 pieces of
  256 points against 481 by 271 = 130,351: arithmetic), and the gain
  below is the first crossing's;
- the look is done 256 rays at a time for 8 ms of a frame
  (`rows::A_FRAMES_WORTH`), the line drawn alone until it is finished,
  and the frame that finishes it past half that leaves the shading to
  the next;
- nothing is looked at while the view turns, pans or zooms
  (`Hani::view_moving`): the line is drawn alone, and one look when the
  view rests.

A job on another thread, the road the smoothing takes, was not taken: it
needs a copy of each body, which the same probe timed at 9 to 11 ms on
the frame's thread for the ball of a new document (worst 28) and 88 to
91 ms for the review's ball of 0.1 mm voxels, a stall of its own at each
rest.

Measured with the review's probes in release, `probe606_cost` (a whole
look at once, as round one did it) and `probe606_cost_more` (each frame
with the 8 ms budget), on the i7-10850H shared with other agents' builds.
The ball is that of a new document at 0.25 mm voxels (408 bricks) and the
review's at 0.1 mm (4,437 bricks); the loop is a circle of 0.45 of the
view's height round its middle, 0.2 with Flip on. Load (`uptime`) 1.96
before the run of round one and 12.35 after it; 3.85 and 10.08 for the
whole look of round two; 4.70 and 4.69 for its frames.

| 1920 by 1080, Through on | round one | round two |
|---|---|---|
| The whole look, the ball of 0.25 mm (median) | 307 ms | 245 ms (best 221) |
| The same, the ball of 0.1 mm | 691 ms | 433 ms |
| The same at 3840 by 2160, 0.25 and 0.1 mm | 1,206 and 2,458 ms | 903 and 1,776 ms |
| The same at 800 by 600, 0.25 mm | 74 ms | 59 ms |
| A move while the line is drawn, 0.25 and 0.1 mm (median, worst) | | 0.04 and 0.06 ms; 11.1 and 12.5 ms |
| A move of a closed line in Edit, looked at, 0.25 mm (median, worst) | 5.9 ms, 13.8 ms | 6.1 ms, 7.3 ms |
| The same, 0.1 mm | | 8.7 ms, 19.7 ms |
| The first frame that shades the closed line, 0.25 mm | 349 ms | a frame of the look, below |
| A frame while the view turns, a line up | 312 ms | 0.01 to 0.04 ms |
| A frame of the look, 0.25 mm (median, worst; frames to land) | | 10.7 ms, 17.4 ms; 25 to 32 |
| The same, Flip on | | 9.4 ms, 12.4 ms; 27 to 31 |
| The same, 0.1 mm | | 11.9 ms, 19.4 ms; 48 to 55 |
| The same, 0.1 mm, Flip on | | 10.0 ms, 14.8 ms; 52 to 60 |
| The frame after, that shades, 0.25 mm and 0.1 mm (median, worst of 5) | | 9.6 ms, 22.0 ms; 11.3 ms, 14.7 ms |
| The same, Flip on | | 5.5 ms, 6.7 ms; 6.9 ms, 11.8 ms |

A frame of the look is the 8 ms of rays, up to a piece more, and the
drawing of the line round them. Of 808 such frames none took more than
20 ms and 24 more than 16, 22 of them on the fine ball. In a run before
the frame that finished the look also drew the shading, one of 267 on the
fine ball took 30 ms; that run's other frames were as these. The frame
that shades took 22 ms once in 20, on the ball of a new document. At 60
frames a second the shading lands about half a second after the view
rests on the ball of a new document and about a second on the fine one
(arithmetic from the frames to land). In the browser the rays are cast
on one thread, so each piece of 256 costs up to twelve times what it
does here (arithmetic from the twelve threads rayon has on this
machine), and the shading lands as many times later; it was not
measured there. The wheel zooms by steps,
and each step is looked at once.

Not done, for a ticket: a ray costs about 40 microseconds of a core on
the fine ball (arithmetic: 433 ms over about 130,000 rays on twelve
threads), and where it goes was not measured; a cheaper ray would land
the shading sooner everywhere.

### Test time in the core (2026-12-15, issue 197)

Not a change to the engine: the slowest tests of `hani-core` cut to what
they assert, and costly fixtures built once. Each cut test was seen to
fail with its rule taken out by hand before it was kept; the pull request
says which.

- **`pyramid::tests::a_flat_face_reads_zero_at_every_level_whatever_its_phase_and_tilt`**:
  six slabs of the twenty, chosen from what the full sweep read (the
  face square to an axis at the phases where it reads most when the exact
  values are not restored, whole or at the first level alone, and the
  slabs where it reads its worst), against a bound of 0.025 where it was
  0.03. The
  full sweep is kept, ignored, as
  `a_flat_face_reads_zero_at_every_tilt_at_every_phase`; run it by hand
  after a change to `pyramid.rs`'s coarsening, with
  `scripts/cargo-serial.sh test --release -p hani-core -- --ignored every_tilt_at_every_phase`.
- **`form.rs`'s tests**: `rippled_ball()` and the `FormPyramid` built from
  it are each built once (`LazyLock`) and cloned or borrowed; no test
  writes to the shared ones. `a_ripple_survives_a_bulk_and_not_an_inflation`
  bulks three times where it bulked five, and its control is taken to 6
  voxels and not on to 9.
- **`solid::tests::asking_a_block_first_leaves_what_asking_every_voxel_leaves`**:
  twenty rounds where there were forty. Twenty reach 20 of the (form,
  blend, cut) cases and forty reached 33; halving either margin of
  `Blocks::of` fails both alike, and 0.6 to 0.9 of a margin passes both
  alike.
- **`voxelise::tests::a_wall_thinner_than_a_voxel_makes_the_import_refine_itself`**:
  a wedge a tenth of the size it was across, for the same two halvings.
- **`tests/hostile_meshes.rs`**: a test a format, so that the four run side
  by side.

Measured with `/usr/bin/time` round `scripts/cargo-serial.sh test -p hani-core`
(the dev profile), on the i7-10850H shared with other agents, each tree
built in a target directory of its own: the one that worktrees then shared
could hand one worktree's `cargo test` another worktree's test binary, which
happened here once. Before is `d4245ae`, after `768785d`. Load (`uptime`, one
minute) 6.00 before the whole run and 9.77 after it for the before, 5.53
and 8.50 for the after.

| | Before | After |
|---|---:|---:|
| Whole `test -p hani-core`, wall | 199.9 s | 174.2 s |
| Whole, user time | 1920 s | 1667 s |
| The library's tests, as libtest reports | 186.8 s | 164.4 s |

Each run alone by name, as libtest reports it:

| Test | Before | After |
|---|---:|---:|
| The pyramid's flat face | 14.23 s | 3.58 s |
| The ripple and the inflation | 7.75 s | 4.98 s |
| The solid's blocks | 3.57 s | 1.66 s |
| The thin wall's refinement | 8.49 s | 1.27 s |
| Sum of the four | 34.04 s | 11.49 s |
| The filter `form::tests`: `form.rs`'s 9 tests, and `transform.rs`'s 23 and `deform.rs`'s 7, unchanged, which it also matches | 14.48 s | 9.31 s |
| `tests/hostile_meshes.rs` (3 tests, then 7) | 11.75 s | 8.39 s |

The whole run falls by less than the sum, since a run on every core ends
with its longest tests and the cut ones were not alone among them; the
brush matrices are issue 428. In `hostile_meshes` the binary STL's test
now sets the file's time.

The table's two rows that run more than one test name what was run: the
filter `form::tests` is a substring and also takes `transform.rs`'s and
`deform.rs`'s tests, whose code did not change, so the fall in that row
is `form.rs`'s. After the review the pyramid's test reads a sixth slab,
(0, 1), against a bound of 0.025: 3.98 s alone as libtest reports it
(load 6.88), where the five read in 3.58 s at the lower load above.

The two contracts of `paint/field.rs` on hot paths, `write`'s
`debug_ensures(self.at(cell) == rgba)` and `collapse`'s check over every
brick, were measured by commenting both out on the after tree: the whole
run 178.6 s wall and 1710 s user without them (load 5.04 and 9.67), 174.2
s and 1667 s with them; `paint::` alone 67.69 s without, 68.61 s with.
Their cost is under what this machine resolves at this load, nowhere near
seconds, and they are kept as they are.

### What syncing a replacement costs (2026-12-17, issue 477)

Every file the application replaces is now written by one writer
(`files::Replacement`), which syncs the file before it renames it over
the old one and syncs its folder after. The project save and the library's
items did neither before; the shared writer of the racks and the brushes
synced the file. Measured before the rule was fixed, by
`what_syncing_costs` (`app/saving_tests.rs`, release, 21 of each, the
median), on a 12-thread i7-10850H laptop with an NVMe disk under btrfs,
load 13.50, 9.61, 7.75 at the start (6.10 at the end):

| File | Bytes | Write | Sync of the file | Sync of the folder | Worst sync of the file |
|---|---|---|---|---|---|
| A settings file | 2,048 | 0.03 ms | 0.76 ms | 0.74 ms | 7.89 ms |
| The starting ball, painted all over | 42,547,878 | 4.88 ms | 17.29 ms | 0.73 ms | 22.73 ms |
| That ball at a third of the voxel | 350,766,020 | 42.94 ms | 125.68 ms | 0.75 ms | 334.90 ms |

The reviewer of pull request 525 ran the same instrument on the same
machine and disk the same day, release, load 5.6 at the start and 4.5 at
the end, and noted the sync of the file (the write was not noted):

| File | Bytes | Sync of the file | Sync of the folder | Worst sync of the file |
|---|---|---|---|---|
| A settings file | 2,048 | 3.20 ms | 2.4 to 4.1 ms | not noted |
| The starting ball, painted all over | 42,547,878 | 31.77 ms | 2.4 to 4.1 ms | not noted |
| That ball at a third of the voxel | 350,766,020 | 325.28 ms | 2.4 to 4.1 ms | 348.09 ms |

So the median moves with the state of the disk, by two and a half times
for the large file between the two runs, and a person can meet either.
The folder's sync is a few milliseconds at most whatever the file. The
file's is about the time the disk takes to take the bytes: a save of the
painted ball pays 17 to 32 ms on the thread that draws for it, about
what a change may cost; a save of the large one pays from 126 to 325 ms,
up to a third of a second, which it did not before. The rule keeps both
syncs: a file that is renamed into place
before its bytes are on the disk can be found empty after a power cut,
with the old one gone. The save's syncs have since left the thread that
draws, as the autosave's had (issue 518, "A save, off the thread that
draws", below), and an export's with everything else of it ("An export,
beside the window").

### A save, off the thread that draws (2026-12-23, issue 518)

A save was one call on the thread that draws: encoding, writing, reading
back, the two syncs and the rename. That thread now copies the document
(`Document::snapshot`) and the rest is another thread's
(`app/saving.rs`, `app/writer.rs`). Measured by `what_a_save_holds`
(`app/saving_tests.rs`, ignored; `HANI_MEASURE_IN=<a folder on the disk>
cargo test --release -p hani-app -- --ignored --nocapture
what_a_save_holds`), 11 of each, the median and the worst, on the same
laptop and disk, the same night: load 5.43, 7.38, 9.47 after the run
before the change, and 5.31, 6.56, 7.70 before and 6.06, 6.45, 7.20 after
the run with it.

| How long the drawing thread is held | Before | At the press | At the answer |
|---|---|---|---|
| The starting ball, painted all over, 42,547,884 bytes | 31.09 ms (44.67) | 21.39 ms (21.63) | 1.75 ms (2.00) |
| That ball at a third of the voxel, 350,766,026 bytes | 221.94 ms (254.67) | 193.49 ms (201.08) | 2.10 ms (9.74) |

The copy alone, timed beside it, is 22.28 ms and 199.48 ms: **the copy is
the whole of what is left**, so on this disk a large save held the
window for nearly as long as it did. What has gone is the disk's part,
which is the part that varies: `what_syncing_costs` in the same run gave
14.39 ms and 256.25 ms for the sync of the two files, 29.56 and 350.21 at
the worst (and 0.76 ms for a settings file, which is still synced where
it is written). A copy has shared the field's bricks since issue 649, and
the press is 66 ms for the large one and 2 for the small: "A copy of a body
shares its bricks", below, which has this table's columns measured again. With
the mask and the paint shared too it is 1.9 ms and 0.2: "The mask and the paint shared between copies".

The file is down 56.89 ms after the press for the small one (61.91 at the
worst) and 463.52 ms for the large (609.82). A copy could take the
document's own memory again while it is written, so a document over half the
memory ceiling is saved as before, in one call on the drawing thread. (With
all the bricks shared it takes only what is changed meanwhile. Such a save goes
by the same road since 2026-12-24: issue 661. The window waited for it until
2026-12-29: "A save that lets its copy go", below.)

### A write of the settings (2026-12-17, issue 450)

The worker threads, the interface's size, the dock's width and the lens
are kept by one store (`settings.rs`) in one file, `settings.conf`,
which the store writes through that same writer: read again, made beside
itself, synced, renamed into place. Each had a file of its own before,
written by a plain write with no sync. Measured by
`what_a_write_of_the_settings_costs` (`settings/tests.rs`, ignored;
`HANI_MEASURE_IN=<a folder on the disk> cargo test --release -p hani-app
-- --ignored --nocapture what_a_write_of_the_settings_costs`), 200 of
each, on the same laptop and disk, load 5.43, 8.47, 9.35 at the start
and 5.30, 6.13, 7.91 at the end:

| | Least | Median | Most |
|---|---|---|---|
| A write through the store (`Settings::keep`) | 1.519 ms | 1.643 ms | 9.836 ms |
| A plain write, as the four files had | 0.019 ms | 0.019 ms | 0.040 ms |
| A read of the settings (`Settings::load`), the mean of 200 | | 0.006 ms | |

So a write is about 1.6 ms where it was about 0.02 ms, and nearly all of
it is the two syncs: the median agrees with the 0.76 ms and 0.74 ms of
the table above. The read a write makes first is not a cost anyone
meets. Three of the four settings write once for a thing a person did (a
choice, Apply, the dock's edge let go), and 1.6 ms there, or 10 ms at
the worst seen, is under what a change may cost.

Measured again on 2026-12-18, after the write came to change only the
lines of the keys set and to keep the rest of the file as text (the
store's one rule for a write). The same instrument, the same folder
and one binary, run twice, the second 26 minutes after the first; each
load is from `uptime` as the command began, before it waited for its
turn to build, and as it ended:

| A write through the store | Least | Median | Most | Load before | Load after |
|---|---|---|---|---|---|
| First run | 4.617 ms | 4.897 ms | 12.489 ms | 6.11, 7.58, 8.12 | 7.68, 6.34, 6.95 |
| Second run | 1.526 ms | 1.631 ms | 8.754 ms | 5.55, 5.95, 6.80 | 6.93, 9.55, 8.49 |

A plain write was 0.019 ms at the median both times, and a read 0.006
and 0.007 ms. A write does what it did, one read and the two syncs, and
the second run agrees with the table above. The first is three times
that with nothing changed but the minute: what a sync costs is the
disk's to say, and what else was writing to it then was not found. At
its worst seen, 12.5 ms, it is still under what a change may cost.

The lens's angle wrote at every degree of a drag of its number. By
arithmetic, a drag across its 81 degrees was 81 writes of 0.019 ms,
1.5 ms in all, and through the store would be 81 of 1.643 ms, 133 ms in
all, on the thread that draws, each step within what a frame may cost
but 81 syncs for one decision. So its moment changed with the port: the
angle is set and owed at each degree, and written once when the number
is let go or entered (`LensMessage::Kept`, `app/view_lens.rs`), at the
next thing a person does, or at the close (`Hani::flush_settings`). Since
2026-12-31 it is written too once it has been still for half a second
(`app/still.rs`, issue 451): one write a pause, not one a degree.

### Marks that reach the crease stencil (2026-12-17, issue 508)

Not a change made for speed: one that remeshes more, and says by how
much. Every mark for the remesh now reaches two voxels past a change
(`mesh::MESH_REACH`), where it reached one, so that the crease shading of
a brick two voxels away is meshed again. By arithmetic, a box the size of
a brick touches about (1 + 2/32)^3 = 1.20 bricks' worth of neighbours at
one voxel and (1 + 4/32)^3 = 1.42 at two, so up to a fifth more for a
small box; a long stroke shares its neighbours between stamps and gains
less.

Before is this branch with the reach put back to one voxel in
`mesh::bricks_reached` (the marks `main` made); after is the branch. One
run each, on the i7-10850H shared with other agents' builds: load
(`uptime`) 6.05 to 10.09 for after, 7.57 to 9.65 for before.

`what_a_stroke_costs` (`app/replay.rs`, release), which now plays Draw
and Smooth with Creases off and on. A row of its own is headed ", creases
on" only when Creases is on, so every row measured before keeps its name
and its meaning, Draw over a partial mask (Creases off alone) among them.
Before / after.

| Stroke | Bricks meshed | Remesh, total ms | Remesh, 95th ms | Timed, total ms |
|---|---|---|---|---|
| Draw, the ball it opens with, 3 mm, creases off | 539 / 604 | 38 / 32 | 0.58 / 0.48 | 70 / 62 |
| Draw, the ball it opens with, 3 mm, creases on | 539 / 604 | 69 / 71 | 1.04 / 1.03 | 102 / 105 |
| Smooth, the ball it opens with, 3 mm, creases off | 535 / 602 | 35 / 34 | 0.50 / 0.50 | 94 / 94 |
| Smooth, the ball it opens with, 3 mm, creases on | 535 / 602 | 70 / 72 | 0.99 / 1.09 | 134 / 138 |
| Draw, four times the voxels, 3 mm, creases off | 5813 / 6051 | 147 / 182 | 3.76 / 3.26 | 418 / 523 |
| Draw, four times the voxels, 3 mm, creases on | 5813 / 6051 | 261 / 262 | 4.27 / 4.55 | 546 / 546 |
| Smooth, four times the voxels, 3 mm, creases off | 5750 / 6038 | 163 / 170 | 2.94 / 3.69 | 562 / 567 |
| Smooth, four times the voxels, 3 mm, creases on | 5750 / 6038 | 297 / 252 | 5.87 / 3.64 | 692 / 586 |
| Draw, four times, 3 mm, 8 events a frame, creases off | 2571 / 2741 | 57 / 54 | 2.67 / 2.32 | 333 / 300 |
| Draw, four times, 3 mm, 8 events a frame, creases on | 2571 / 2741 | 101 / 120 | 5.72 / 6.52 | 345 / 401 |
| Smooth, four times, 3 mm, 8 events a frame, creases off | 2579 / 2720 | 54 / 68 | 2.15 / 2.82 | 616 / 776 |
| Smooth, four times, 3 mm, 8 events a frame, creases on | 2579 / 2720 | 155 / 110 | 7.06 / 4.14 | 1052 / 708 |
| Draw, four times the voxels, 8 mm, creases off | 11105 / 11206 | 212 / 186 | 8.27 / 6.24 | 899 / 881 |
| Draw, four times the voxels, 8 mm, creases on | 11105 / 11206 | 348 / 349 | 12.13 / 11.92 | 1056 / 1056 |
| Smooth, four times the voxels, 8 mm, creases off | 10883 / 11055 | 203 / 222 | 6.10 / 8.54 | 851 / 839 |
| Smooth, four times the voxels, 8 mm, creases on | 10883 / 11055 | 344 / 343 | 11.62 / 11.87 | 986 / 993 |

`benches/budget.rs`, the drags round the ball, medians and the 95th in a
hundred, in milliseconds an event. Before / after.

| Drag | Bricks remeshed an event | Brush edit | Dirty remesh |
|---|---|---|---|
| slow | 6.5 / 7.2 | 0.62, 1.06 / 0.64, 1.15 | 0.32, 0.47 / 0.38, 0.59 |
| fast | 8.2 / 8.9 | 1.28, 2.74 / 1.24, 2.78 | 0.60, 1.31 / 0.56, 1.26 |
| fast, masked | 8.2 / 8.9 | 2.15, 2.79 / 2.25, 5.26 | 0.60, 0.77 / 0.67, 1.39 |
| fast, painted | 8.2 / 8.9 | 1.07, 1.67 / 1.16, 1.72 | 0.79, 0.95 / 0.80, 0.95 |

So a stroke meshes about 1 to 13 per cent more bricks (arithmetic, from
the counts above: 11105 to 11206 is 0.9 per cent, 535 to 602 is 12.5),
and what that costs is below what this machine, shared, can tell from one
run: the remesh of a whole stroke moves by as much either way between rows
that differ only in the noise. The masked drag's 95th for the edit doubled in the after run;
the edit's own work is the same but for the size of the set it marks, and
its median moved by a tenth of a millisecond. Nothing near the brief's 1 to
2 ms a stamp that would have argued for widening only with Creases on, so
the marks are widened always. The bench's rows over budget (the 40 and 80
voxel brushes) were over in both runs.

The reviewer of the pull request (#520) ran three interleaved pairs of
`what_a_stroke_costs`, release, the same binary with the reach switched
between one voxel and two by a probe: load 5.3 at the start, then 9.4 to
10.9 throughout. Medians of the three runs of each arm, in milliseconds
an event, Draw at 3 mm:

| Stroke | Remesh, one voxel | Remesh, two | Frame, one voxel | Frame, two | Bricks meshed |
|---|---|---|---|---|---|
| the ball, Creases off | 0.389, 0.326, 0.301 | 0.355, 0.341, 0.326 | 0.701, 0.610, 0.608 | 0.654, 0.653, 0.627 | 539 / 604 |
| the ball, Creases on | 0.706, 0.693, 0.753 | 0.675, 0.663, 0.624 | 1.015, 0.996, 1.064 | 1.047, 0.990, 0.919 | 539 / 604 |
| four times across, Creases off | 1.445, 1.092, 1.147 | 1.269, 1.263, 1.941 | 4.164, 3.421, 3.535 | 3.738, 3.845, 5.752 | 5813 / 6051 |
| four times across, Creases on | 2.308, 2.291, 2.272 | 2.283, 2.340, 2.555 | 4.933, 4.897, 4.777 | 4.811, 4.888, 5.321 | 5813 / 6051 |

The remesh medians differ between the two reaches by less than the spread
between runs of the same reach, and nothing moves by a millisecond a
frame.

The bricks a single stamp marks, of Draw and Smooth at 3 and 8 voxels on
a ball of 20, at five places across the face between two bricks: 2.0
before and 2.0 after (a probe, not kept): those stamps sit far from every
other face, so neither reach took in a third brick.

### The bar, the card and the dock asking what is read (2026-12-18, issue 443)

The context bar, the Space card and the dock's Tool tab now ask
`Hani::takes` (`app/takes.rs`) for every control, on each redraw.
Measured by a probe, not kept, that builds each view's elements 4,000
times on the test fixture with every section open (`context_bar_items`,
`tool_menu`, `dock_blocks` on the Tool tab) and takes the median, the dev
profile, on the 12-thread i7-10850H laptop; load 7.10 at the start of the
run on `main` and 5.68 at its end and at the start of the run on the
branch, 5.98 at the end:

| Tool in hand | Bar before, after | Card before, after | Dock before, after |
|---|---|---|---|
| Draw | 9.99, 9.48 µs | 9.19, 13.65 µs | 52.86, 63.90 µs |
| Move | 8.63, 8.76 µs | 8.15, 13.22 µs | 36.92, 47.06 µs |

About 15 µs more for a redraw of all three (arithmetic on the medians
above), under a tenth of a millisecond.

### Each place once, and one verdict on a brick (2026-12-18, issues 438 and 287)

Not a change made for speed, but one that halves the work under one
symmetry and moves code every stamp runs. `Symmetry::twins()`
(`brush/symmetry_frames.rs`) walks each place once, where the old loop
walked every turn of an even radial count with both planes through the
radial axis on, and so each place twice. The skip verdicts of the
classic, compound and layer roads became one, `Stamped` in
`brush/skip.rs`.

What a stroke costs under sixteen copies round Y with X, Y and Z, walked
as the old loop walked it (128 twins) and as it is walked now (64 places):
`what_the_doubled_twins_cost` (`brush/twins_tests.rs`, ignored; `cargo
test --release -p hani-core --lib what_the_doubled_twins_cost -- --ignored
--nocapture`), the best of five strokes of a ball, in milliseconds a stamp.

One run, load 9.6 at its start and 4.6 at its end.

| Brush | The old loop | Now | |
|---|---|---|---|
| Draw, 3 voxels | 1.680 | 0.885 | 47% less |
| Draw, 6 voxels | 5.291 | 2.701 | 49% less |
| Smooth, 3 voxels | 1.213 | 0.662 | 45% less |
| Smooth, 6 voxels | 3.627 | 1.861 | 49% less |

Half, as the halved count says it should be (arithmetic: 64 of 128). No
other symmetry walks fewer twins than before.

`benches/budget.rs`, before (57deaee) and after (this branch), three runs
a side, interleaved, on the i7-10850H shared with other agents' builds:
load (`uptime`) before 5.8, 8.9, 10.5 and after 7.2, 10.2, 10.3. Each
run's median, in milliseconds an event or a stamp, the three runs in the
order they were taken.

| Row | Before | After |
|---|---|---|
| slow drag, brush edit | 1.029, 1.361, 0.735 | 0.682, 0.657, 0.668 |
| fast drag, brush edit | 2.111, 2.696, 1.331 | 1.218, 1.361, 1.335 |
| fast drag, masked, brush edit | 3.526, 4.520, 2.347 | 2.245, 2.344, 2.528 |
| fast drag, painted, brush edit | 1.701, 2.712, 1.406 | 1.117, 1.399, 1.309 |
| a stamp of Draw, 12 voxels | 0.379, 0.366, 0.360 | 0.335, 0.387, 0.385 |
| a stamp of Smooth, 12 voxels | 0.992, 1.986, 0.967 | 0.912, 0.912, 0.942 |
| a stamp of Clay, 40 voxels, fresh sphere | 1.690, 1.826, 0.685 | 0.597, 0.559, 0.584 |
| a stamp of Draw, 80 voxels, fresh sphere | 7.736, 21.791, 6.421 | 18.404, 8.114, 6.690 |
| fast drag, 80 voxels, brush edit | 9.483, 23.718, 10.063 | 20.064, 10.517, 9.472 |

The verdict costs what the three closures cost: the least of three runs
of each row is within 0.3 ms before and after, one way or the other
(after is the lower in eight rows of the nine, the higher in Draw at 80
voxels by 0.27 ms), and the wide spreads (the
second run before, the first after at 80 voxels) are the runs that shared
the machine with a heavier build. The rows over budget (Move at 40, and
most brushes at 80) were over on both sides. For issue 62, the mask's own
cost from the same runs: the fast drag's edit is 2.25 to 2.53 ms masked
against 1.22 to 1.36 unmasked after, about 1 ms an event more for a
mask of 325 dense bricks.

The review's second round took the plane rule away from a layer, which
it had let skip bricks that a weaker stamp after them, its plane tilted,
then wrote (`brush/compound/layer.rs` says why). What that costs a layer:
`what_a_layer_costs` (`brush/compound/layer.rs`, ignored; `cargo test
--release -p hani-core --lib what_a_layer_costs -- --ignored
--nocapture`), the layer's column, in milliseconds a stamp, before (the
first round, with the rule) and after (without it), three runs a side,
interleaved, load 3.6 to 8.2.

| Brush, radius in voxels | Before | After |
|---|---|---|
| Flatten, 24 | 1.262, 1.242, 1.261 | 1.323, 1.360, 1.355 |
| Flatten, 48 | 7.649, 7.257, 7.881 | 11.860, 11.925, 11.854 |
| Clay, 24 | 1.286, 1.287, 1.288 | 1.354, 1.367, 1.358 |
| Clay, 48 | 9.365, 9.489, 9.398 | 11.948, 11.781, 12.109 |

About 4.3 ms a stamp more for a layer of Flatten at 48 voxels, and 2.5
for Clay; at 8 and 12 voxels, and for every brush that does more than
level (Draw, Smooth, and the two that smooth), the two sides are within
each other's runs. For issue 62: a layer that levels could have its
skip back by a plane rule that knows what `most` holds.

The per-brush rows of `benches/budget.rs`, retaken in the second round:
ba33034 (before) against this branch before its last merge of `main`
(after), six runs a side, interleaved, load 4.8 to 12.5. Each run's
median, in milliseconds a stamp, the runs in the order they were taken.

| Row | Before | After |
|---|---|---|
| a stamp of Draw | 0.324, 0.338, 0.335, 0.261, 0.517, 0.419 | 0.380, 0.402, 0.461, 0.332, 0.362, 0.292 |
| a stamp of Clay | 0.122, 0.122, 0.126, 0.126, 0.205, 0.415 | 0.119, 0.375, 0.196, 0.124, 0.190, 0.123 |
| a stamp of Smooth | 0.911, 0.916, 0.915, 0.973, 1.347, 1.876 | 0.937, 2.100, 1.722, 0.905, 0.961, 0.993 |
| a stamp of Inflate | 0.107, 0.108, 0.109, 0.114, 0.193, 0.385 | 0.109, 0.242, 0.253, 0.107, 0.112, 0.115 |
| a stamp of Pinch | 0.232, 0.232, 0.235, 0.245, 0.380, 0.455 | 0.232, 0.443, 0.398, 0.232, 0.242, 0.249 |
| a stamp of Flatten | 0.114, 0.111, 0.119, 0.117, 0.123, 0.190 | 0.113, 0.333, 0.201, 0.115, 0.121, 0.119 |
| a stamp of Move | 0.456, 0.458, 0.456, 0.473, 0.480, 0.913 | 0.453, 0.808, 0.896, 0.457, 0.478, 0.472 |
| a stamp of Paint | 0.262, 0.271, 0.270, 0.326, 0.333, 0.669 | 0.300, 0.496, 0.641, 0.303, 0.343, 0.347 |
| a stamp of Paint, fresh sphere | 0.237, 0.261, 0.268, 0.769, 0.321, 0.448 | 0.277, 0.823, 0.767, 0.293, 0.305, 0.311 |

Every stamp is of 12 voxels. The least of six is within 0.01 ms before
and after for Clay, Smooth, Inflate, Pinch, Flatten and Move. Draw's runs
cross: after is the higher in rounds 1 to 4 (by 0.06 to 0.13 ms) and
the lower in rounds 5 and 6, and its least is 0.03 ms higher after,
from one run before (0.261) below that side's other five. A sighting for
issue 62 beside Paint's, smaller and not steady. Paint is 0.03 to 0.04 ms a stamp
slower after in the least of six and at like load (0.262 to 0.271 at
load 4.8 to 7.4 before, 0.300 and 0.303 at 5.6 and 7.9 after). It is not
the walk of `Symmetry::twins()`: the branch with an early return for
`Symmetry::OFF` in `PaintStroke::stamp_symmetric`, set against the
branch as it is, three runs a side, was no faster (the one pair at like
load, 5.3 and 5.9: 0.299 against 0.282 a stamp, 0.308 against 0.277 a
fresh stamp). Where it goes was not found (no `perf` on the machine),
nor whether it is this branch's: the after side also carries what
`main` gained from ba33034 to 387b989. A sighting for issue 62, under
0.04 ms a stamp.

### One door before a write, and a copy not kept (2026-12-21, issues 430 and 272)

Not a change made for speed. Every writer of the field ends Smooth's frame
before it writes (`brush/door.rs`), and a brush that smooths and does
something else besides, with build-up on, no longer keeps its copy of the
field from one stamp to the next (`Compound::run`): the copy was stale,
since the brush's own write had changed the field under it, and now each
stamp makes its own. The second is where the cost is.

`what_a_layer_costs` (`brush/compound/layer.rs`, ignored; `cargo test
--release -p hani-core --lib what_a_layer_costs -- --ignored
--nocapture`), before (00fdf84) and after (this branch), two runs a side,
interleaved, on the i7-10850H shared with other agents' builds, load
(`uptime`) 3.5 to 7.3. Milliseconds a stamp, the runs in the order they
were taken, for the two brushes that smooth and do more:

| Brush, radius in voxels | Build-up on, before | after | Build-up off, before | after |
|---|---|---|---|---|
| Draw that smooths, 8 | 0.246, 0.246 | 0.363, 0.369 | 1.747, 1.770 | 1.941, 1.921 |
| Draw that smooths, 12 | 0.512, 0.521 | 0.680, 0.678 | 3.473, 3.461 | 3.501, 3.471 |
| Draw that smooths, 24 | 0.871, 0.839 | 1.268, 1.542 | 12.353, 10.393 | 9.172, 10.855 |
| Draw that smooths, 48 | 4.995, 3.220 | 4.372, 7.063 | 38.276, 39.704 | 40.054, 38.388 |
| Clay that smooths, 8 | 0.212, 0.224 | 0.355, 0.365 | 1.898, 1.883 | 1.671, 1.898 |
| Clay that smooths, 12 | 0.435, 0.438 | 0.605, 0.607 | 3.291, 3.311 | 3.315, 3.309 |
| Clay that smooths, 24 | 0.744, 0.739 | 1.451, 1.226 | 8.030, 10.208 | 10.264, 7.306 |
| Clay that smooths, 48 | 3.093, 3.053 | 4.118, 4.138 | 38.932, 38.361 | 38.951, 39.540 |

With build-up on, a stamp of a brush that smooths and does more costs
0.12 to 0.17 ms more at 8 and 12 voxels, 0.4 to 0.7 ms at 24, and about
1 ms at 48 (Clay's runs agree; Draw's at 48 spread from 3.2 to 7.1 on
both sides): the copy each stamp now makes. The other rows (a layer,
build-up off; every brush that does one thing) move both ways under this
load: higher after in both runs in some (Draw at 48 with build-up on, by
0.25 to 0.56 ms; a layer of Draw that smooths at 8, by 0.15 to 0.19),
lower in others (Clay at 48 with build-up on; a layer of Flatten at 24).
Neither a layer nor a brush that does one thing uses the copy, and their
one new call ends a frame that holds nothing, so I read these as the
load's; the whole table is in the pull request. For issue 62: the copy
could be brought up to date over the bricks the brush's own write
touched, in place of made again.

`what_a_stroke_costs` (`app/replay.rs`, ignored; `cargo test --release
-p hani-app -- --ignored --nocapture what_a_stroke_costs`), two runs a
side, the first pair before then after and the second after then before,
load 7.3 to 12.3. On the ball the app opens with, every row's edit
median is the same to 0.01 ms before and after, and the timed medians
move by up to 0.14 ms, down as often as up. On four times the voxels, two rows were higher after
in both pairs: Smooth at 8 events a frame (edit median 16.3 and 16.6 ms
before, 30.1 and 23.9 after) and Draw over a partial mask at 8 events a
frame (9.7 and 10.2 before, 18.3 and 15.5 after). Neither brush is
touched by this beyond a clamp of its gain at 1, and Smooth with creases
on, whose edit is the same work, went the other way (21.5 and 16.0
before, 15.9 and 17.0 after). Those rows alone, three times a run, two
runs a side interleaved (load 4.5 to 12.5), gave edit medians of 17.1 to
31.4 ms for Smooth before and 14.4 to 27.0 after, 13.4 to 32.5 for Smooth
with creases on before and 15.1 to 24.5 after, and 10.7 to 20.2 for Draw
over a mask before and 10.7 to 18.6 after: the spread of one row on
one side is wider than the difference. I read no change in a stroke.

### A mirrored stroke's pattern (2026-12-21, issue 432)

Not a change made for speed. A copy that symmetry makes of a stamp now
reads the pattern through the copy's flip (`Pattern::prepare`,
`Prepared::weight` in `brush/pattern.rs`): one more matrix and offset a
voxel, on copies only. The stroke's own stamp takes the path it took.
`benches/budget.rs` gains a row for each pattern with the X mirror on
("cost of one stamp and its mirror by pattern").

`cargo bench -p hani-core --bench budget`, before (c58194b, with this
branch's bench file) and after (this branch), three runs a side, in the order before, after, before,
after, after, before, on the i7-10850H shared with other agents' builds,
load (`uptime`) 3.4 to 7.1. Medians in milliseconds, in the runs' order;
the second run before was slower in every row, unpatterned ones too:

| Row | before | after |
|---|---|---|
| None, mirrored | 0.413, 0.495, 0.410 | 0.419, 0.408, 0.370 |
| Noise, mirrored | 1.234, 1.624, 1.406 | 1.381, 1.233, 1.234 |
| Scales, mirrored | 0.838, 1.078, 0.930 | 0.994, 0.900, 0.899 |
| Hair, mirrored | 1.086, 1.386, 1.094 | 1.266, 1.154, 1.153 |
| Weave, mirrored | 0.862, 1.067, 0.843 | 1.026, 0.936, 0.937 |
| Cracks, mirrored | 1.033, 1.271, 1.010 | 1.065, 1.018, 1.013 |
| Hair, one stamp | 0.613, 0.758, 0.615 | 0.644, 0.613, 0.604 |
| fast drag, hair pattern, edit | 3.266, 4.263, 3.221 | 3.262, 3.271, 3.270 |

A stamp and its mirror with Scales, Hair or Weave cost about 0.06 to
0.08 ms more, set against the faster two runs before; Noise and Cracks
spread as widely on each side as any difference. A stamp with no
symmetry is unchanged, with or without a pattern. The unpatterned fast
drag's edit had a p95 of 4.6 ms in the first two runs after (1.6 to 2.1
before) and 1.7 in the third; its median was 1.1 to 1.8 after and 1.1
to 1.4 before, and nothing it runs is changed beyond a `Stamp` larger by
one `Flip`, so I read that as the load's.

### The memory ceiling asked (2026-12-21, issue 557)

What a stroke's press, a coat, a new layer and a Fill cost to ask of the
memory ceiling before they write. Not a change made for speed: each road
that grows paint now asks first. Measured with `what_the_ceiling_asks_cost`
(`paint/growth_tests.rs`, ignored; `cargo test --release -p hani-core
--lib what_the_ceiling_asks_cost -- --ignored --nocapture`), on the
i7-10850H shared with other agents' builds, a loop of 500 ms a cell. A 30 mm ball, the one a new
document opens with, coated and with an empty second layer over the
coat:

| Voxel, mm | Bricks (paintable) | Charged | Press | Coat | Empty layer | Whole-surface Fill | Coat under Mask All |
|---|---|---|---|---|---|---|---|
| 0.25 | 408 (320) | 126 MB | 0.004 | 0.023, 0.023 | 0.006, 0.006 | 0.297, 0.303 | 0.009 |
| 0.125 | 2,410 (1,154) | 454 MB | 0.018, 0.017 | 0.114, 0.103 | 0.023, 0.020 | 1.000, 1.000 | 0.046 |
| 0.0625 | 16,554 (4,610) | 1,813 MB | 0.118, 0.117 | 0.506, 0.672 | 0.081, 0.106 | 4.717, 5.605 | 0.257 |

Milliseconds; two runs where there are two, the first before bricks
wholly under the mask were left out of the count and the second after,
on top of `origin/main` (load, `uptime`, 4.72 to 9.21 for the first and
3.70 to 7.30 for the second). On a body with no mask the second run asks
one more boolean a brick; the 0.0625 rows moved both ways between runs
of the other rows too, and I read their rise as the load's. The Fill
names each brick once for every voxel it reaches (128 a brick here, the
worst a band of two voxels gives), and the ask counts each once.

The press asks the census, `charged`, and nothing else, so its column
is the census's cost. The same ball bare is charged 42 MB (41,954,464
bytes) and 126 MB with one coat (125,858,464), at 0.25 mm, by an earlier
form of the same instrument. No ask is made at a stamp: a stroke
admitted at its press runs as it did.

**The spongechop is asked early** (round two of pull request 600). A coat
is asked as `PaintChange::Added` with every paintable brick laid on each
new layer (`Hani::coat_change`), which is exact for the base coat, the
zenithal and the varnish, and early for the spongechop, whose middle and
light layers lay only where a dab reached. The same instrument, a base
coat on the same ball and then a spongechop of three new layers, what was
asked against what the charge rose by, on the same machine (load 6.04,
5.89, 6.30 before the run and 2.71, 4.13, 5.37 after):

| Voxel, mm | Asked, bytes | Laid, bytes | Early by | Spongechop | Base coat |
|---|---|---|---|---|---|
| 0.25 | 125,856,000 | 103,044,600 | 22.1% | 624 ms | 166 ms |
| 0.125 | 453,868,200 | 369,702,000 | 22.8% | 2,245 ms | 577 ms |
| 0.0625 | 1,813,113,000 | 1,446,295,200 | 25.4% | 9,303 ms | 2,516 ms |

Saying which bricks the sponge lays before it lays them means running its
dabs, which is most of the coat's own time (hundreds of milliseconds to
seconds, against an ask of a tenth of a millisecond), so the estimate is
kept and said: a spongechop is refused early by about a quarter of what
it adds. The coat's own time is the coat's, not the ask's, and is not
changed here.

### A build folder for each worktree (2026-12-22, issue 610)

A worktree builds in a `target/` of its own, which starts with the main
checkout's dependencies as copy-on-write clones (`scripts/seed-target.sh`).
Before, all worktrees shared one folder, and a change of checkout built the
workspace's own crates again.

`scripts/cargo-serial.sh test -p hani-app --no-run`, the time the build lock
was held (`hani-cargo.log`), on the i7-10850H laptop under btrfs, two
worktrees of one commit taking turns, another agent's builds in between.
"Before" is the lead's measurement on the ticket, the same day and command.

| | Before | After |
|---|---:|---:|
| First build of a new worktree | 149 s | 148 s |
| The second worktree's first | 152 s | 153 s |
| The first again, nothing changed, after the other built | 151 s | 9 s |
| The second again, nothing changed | not noted | 9 s |
| The first, after an edit in the application | not noted | 8 s |

Load (`uptime`, one minute) 13.41 at the start, 6.45 and 5.68 after the two
first builds, 6 to 8 at the rest. The 9 s with nothing changed is not the
folder's: in a worktree `.git` is a file, `crates/hani-app/build.rs` asks cargo to
watch `.git/HEAD`, cargo finds no such file and builds the application's
crate each time (mended since, issue 622: with nothing changed a check of
the application is 0.2 s and compiles nothing, load 0.8). The edit is an added comment, the cheapest there is: a
line added inside `Volume::voxel_size`, which the whole engine calls, cost
110 s for the same command after the engine's own tests were built (load
6.50).

- **Again on the script as it landed**, which asks where each unit's sources
  were: a new worktree's first build held the lock for 145 s and compiled the
  four crates of ours alone, the second 7 s (load 5.68 and 3.18 after them).
- **The clones** took 1.1 s for three profiles (`time`, three runs, 1.08 to
  1.13 s, load 3.64). Choosing them is 0.24 s of it, where reading `Cargo.lock`
  in place of what each unit was compiled from was 0.15 s (five runs each). The
  disk's used bytes rose by 65 MB, which is their metadata (`df`; another
  agent was at work, so it is no better than that).
- **With no clones** the first build is 416 s and 266 crates, against 4. That
  is what a new worktree pays when the main checkout has nothing that fits,
  after a change of toolchain. A change of `Cargo.lock` costs the packages
  that changed.
- **A new worktree's first check** (`check -p hani-app`) held its lock for
  12 s and compiled 8 crates, the second 1 s (load 6.56).
- **The disk** (`btrfs filesystem du -s`): after its first build a worktree's
  folder reads 10.5 GiB, 7.7 of it shared with the main checkout and 2.85 its
  own. After a whole gate and the edits before it, its own part was
  15.41 GiB, 9.34 of it `incremental`. The two shared folders held 50.8 GiB of
  their own that day (36.9 and 13.9), whatever the number of worktrees; so from
  the fourth busy worktree on (arithmetic) this takes more disk than they did.

### A few builds at once (2026-12-22, issue 627)

`scripts/cargo-serial.sh` gives a run 4 of the machine's processors and lets as
many run as there is room for, where one ran at a time with 8 jobs and 8 test
threads. The i7-10850H laptop, 12 threads on 6 cores, 31 GiB, its desktop in
use. Time, processors busy and memory are of cargo and all it started, from a
control group of its own, from when the run had its lane; memory is the most
the tree held at once, sampled four times a second, without the page cache.
One run each, no other build or test beside them; until 19:01 that day another
agent's check may have been. Load is `uptime`'s one minute, before and after.

Building the tests of the application and the engine, our four crates anew
over cloned dependencies, at 158922c8:

| Jobs | Time | Busy | Memory | Load |
|---:|---:|---:|---:|---|
| 8 | 198 s | 7.1 | 4.4 GiB | 13.9, 7.4 |
| 4 | 249 s | 3.9 | 4.1 GiB | 11.7, 5.0 |

Testing, already built, at 7c398494. The first number is `RUST_TEST_THREADS`,
the second `RAYON_NUM_THREADS`; under `cargo test` a binary has one rayon pool,
so the two add.

| Threads | Application | Busy | Memory | Load | Engine | Busy | Memory | Load |
|---|---:|---:|---:|---|---:|---:|---:|---|
| 8 and 12, as before | 245 s | 10.9 | 5.9 GiB | 12.2, 14.8 | 126 s | 10.0 | 3.2 GiB | 10.9, 12.8 |
| 4 and 4 | 316 s | 4.8 | 3.9 GiB | 11.4, 4.9 | 141 s | 4.7 | 1.9 GiB | 6.4, 4.9 |
| **4 and 3** | 357 s | 3.8 | 3.3 GiB | 4.9, 4.3 | 158 s | 4.0 | 2.0 GiB | 4.0, 4.2 |

4 and 3 is the quickest of those tried that stays within 4 processors. The
largest run held to its share took 4.1 GiB, so 5 is written in the script:
6 places by memory and 3 by processors, so 3 (arithmetic).

**Three at once are not quicker than three in turn.** The application's tests,
the engine's tests and a build of the application's tests from cloned
dependencies, at 7c398494, first in turn, each with the whole machine as
before, then together at their shares:

| | In turn | Done after | Together, done after |
|---|---:|---:|---:|
| Application's tests | 248 s | 248 s | 509 s |
| Engine's tests | 127 s | 375 s | 320 s |
| Build | 132 s | 506 s | 274 s |
| All three | | 506 s | 509 s |
| Most memory more in use, whole machine | | 5.3 GiB | 5.1 GiB |
| Highest load | | 15.1 | 12.8 |

18.9 GiB was available at the least, both times, and nothing was swapped. No
test failed in either. The machine was busy before and is busy now: what
changes is who waits. A short run no longer stands behind a long one, and a
long one with others beside it takes twice as long.

What that is worth, by arithmetic and not measured: the 185 build runs in the
lock's log played again, each asking when it asked and needing the work it held
the lock for, at 0.75 of that speed alone, 0.60 with one beside it and 0.44
with two (the first and the last from the tables above, the middle one a guess).

| | Waited in all | Asked to done, mean | Runs under 2 min | Runs over 4 min |
|---|---:|---:|---:|---:|
| One at a time | 10.5 h | 5.2 min | 3.9 min | 12.5 min |
| Three places | 1.9 h | 3.6 min | 1.4 min | 14.9 min |

### A run with nothing beside it (2026-12-22, issue 634)

A run's threads are fixed when it starts, and it cannot know who will join it.
The application's tests alone, and joined after 60 s by the engine's tests and
a second run of the application's, each of those at 4 and 3. The same laptop
and the same instrument, at 05803276, all built before, one run each. The
machine was held for each round, so no other build or test was beside it.

| First run's threads | Alone | Joined: first run | Engine | Second application | All done after | Highest memory of the first | Load when the first ended |
|---|---:|---:|---:|---:|---:|---:|---:|
| 4 and 3 | 357 s (above) | 576 s | 323 s | 577 s | 637 s | 3.4 GiB | 8.5 |
| 8 and 4 | 296 s | 489 s | 366 s | 580 s | 641 s | 4.5 GiB | 11.1 |
| **8 and 12** | 245 s (above) | 410 s | 415 s | 592 s | 653 s | 5.6 GiB | 21.0 |

So a run that begins with every other place empty has 8 and 12: 112 s less by
itself. Joined, it is 166 s sooner, the short run beside it 92 s later (29 in a
hundred) and the long one 15 s; the three times add up to 59 s less, and the
last is done 16 s later. The last two are small enough to be the noise of one
run each. The first run then uses more of the processors for the same tests:
2735 s of them against 2116 s.

The runs in the lock's log played again as above (200 by then), by arithmetic
and with the speeds of this table, those for two at once a guess: 55 to 59 of
them begin with nothing beside them, and from asked to done is 4.3 min in the
mean against 4.9, and for the runs under 2 min 1.7 against 1.9.

### What a gate of one name builds (2026-12-22, issue 642)

`scripts/gate.sh --tests NAME` after an edit of one line, with one name of the
engine's (`a_larger_ball`, after an edit of the redistance) and one of the
application's (`navcube`, after an edit of the navigation cube). The same
laptop, everything built before, `HANI_CARGO_ALONE=1`, one round before (at
25cd52a1) and the second of two after. Seconds by the gate's own lines:

| | Lints and scripts | Engine | Renderer | Application | In all | Load, before and after |
|---|---:|---:|---:|---:|---:|---|
| Engine's name, before | 24 | 87 | 26 | 40 | 177 | 3.32; 3.85 |
| Engine's name, after | 26 | 46 | not run | not run | 72 | 2.90; 2.65 |
| Application's name, before | 24 | 77 | 25 | 41 | 167 | 3.85; 4.49 |
| Application's name, after | 26 | not run | not run | 18 | 44 | 2.65; 2.36 |

The first round after had 23 and 11 s of clippy in place of 8 and 3, the first
since `Cargo.toml` changed, and the engine's step 53. The same gate took 5 min
15 s on a machine shared with other builds, which is where the issue is from.

The engine's 84 s to build (`cargo test --timings`) are those of one
compilation, the unit tests'. Beside it the plain library is compiled for the
tests in `tests/`, 32 s, and then 13 binaries are linked at a third to half a
second each, 9 of them examples. With the unit tests alone (`--lib`) it is 60 s, and
40 s with the lines alone for the engine's debug information (`Cargo.toml` has
those numbers). The same for the application's own crate gave 14 s in place of
17 and was not taken. What is left is the engine's 1454 unit tests and all that
they use, compiled at level 3 as one crate (issue 647).

### What an application costs to start (2026-12-22, issue 631)

The application's 2,023 tests start it 4,888 times (counted in one run), each
time on the 30 mm ball. The ticket took the ball for most of it, to be made
once and cloned. It is not most of it, and a clone was then no cheaper: a
brick's voxels were its own, so a copy of the ball wrote the same 42 MB (since
mended, the next section). What was done instead is to the start a user runs.

The i7-10850H laptop, dev profile (`opt-level = 3` for the engine), the median
of 25, milliseconds, by a timing test not kept; load 5 to 10 before, 4 to 6
after:

| | 12 threads, before | after | 1 thread, before | after |
|---|---:|---:|---:|---:|
| One application, `Hani::with_tablet` | 29.2 | **17.2** | 86.3 | **52.6** |
| Seeding the ball | 16.7 | 16.8 | 16.6 | 17.0 |
| Copying the ball | 15.8 | 15.7 | 15.6 | 15.7 |
| Meshing its 872 bricks | 8.1 | 7.3 | 47.3 | 39.9 |
| The advice on detail, which asks the body's bounds | 2.1 | 1.1 | 13.1 | 3.4 |
| Drawing the six built-in pictures, twice a start | 4.6 | 0.0 | 4.7 | 0.0 |

The lines are each timed alone and do not add up to the first: memory given
back by one is had cheaply by the next. Three things were mended.

- **A brick with no voxels of its own** beside one that has them gathered its
  34-cubed apron before it was known to be empty: 544 of the ball's 552, none
  of which has a triangle. The layer of each neighbour that the apron reads is
  now read in place (`Volume::neighbourhood_has_no_surface`): 9.6 to 2.7 ms
  for the 552, old and new in one process on one thread.
- **`Volume::surface_bounds`** went voxel by voxel, with a branch and the
  voxel's place worked out for each; it goes a line at a time: 17.0 to 3.3 ms, measured the same way.
- **The built-in decal pictures** are drawn once a run.

The application's tests, already built, `HANI_CARGO_ALONE=1`, one run each:

| | Time | Processor time | Load, before and after the run |
|---|---:|---:|---|
| Before, at 05803276, 2,022 tests | 243 s | 2,622 s | 7.0, 14.6 |
| After, 2,023 tests | 217 s | 2,312 s | 3.4, 15.0 |

The desktop was busier at the start of the first, so some of the difference
may be that. 34 ms a start would be 165 s of processor time (arithmetic); the
rest is not accounted for one by one: other remeshes and bounds in the tests,
and `join_tests`, which no longer runs the old default where it only printed
it.

Tried and dropped: writing the ball a line at a time (16.4 and 16.2 ms, the
compiler did it already; about 9 of them are the system handing out the
memory). Not done: the mesh that is left, 24.5 ms of the 40 in surface nets
for 295,946 vertices; and keeping the ball's meshes between tests, about 38 ms
a start on one thread (arithmetic), which only tests would do, in the door
every remesh goes through.

### A map dragged large (2026-12-23, issue 281)

One move of a displacement map held at its largest was a quarter to a
third of a second. The stamp copied its whole box of the body as it was
before the stroke, 67 million samples, and then asked the map at every
voxel of the box within its reach. Most of that box is out of the map's
reach, or is solid before and after.

**What changed** (`hani-core`, `solid/relief.rs`, `solid/relief/coarse.rs`,
`volume.rs`):

- **No copy.** The stroke's undo record already has every brick an edit
  writes as it was before the stroke, so the stamp reads that
  (`Volume::edit_voxels_since`). A brick the stamp does not write is not
  read at all.
- **Only near what it changes.** The box is judged first in blocks of 4
  voxels a side, from the least and the most each block of the map's own
  field and of the surface's height can be. A block that cannot change is
  left, and one that can only be filled is filled, without asking a voxel.
  Blocks asked voxel by voxel at the largest: 25,949 (Stud), 13,645 (Horn)
  and 19,538 (Shingle), counted, of about a million in the box
  (arithmetic: 67 million over 64).
- **The map's levels are flat arrays**, and not bodies of bricks: a voxel
  asked cost 115 to 140 ns on one thread and costs 109 to 115.

What is set down is, to the bit, what a stamp that asks every voxel sets
down: a property test holds it to that, for maps drawn at random, under the
mask and off the model's edge. It is not always what the code before set
down. That left out a brick by the surface's height and slope at the brick's
middle alone (`stamp.outside(middle)` in `Join::stamp`), which on uneven
ground is an estimate, and so it missed whole bricks of a map about as wide
as what it was set on. The review of pull request 662 counted it, for a Stud
on a ball of radius 34 voxels: none of 12 stamps differ at 32 to 64 voxels
across, 4 of 12 at 80, 11 at 96 and all 12 at 128. With that one skip taken
out of the old code, 0 of 1,044 moves differ. On a ball the size of the
starting one it found no stamp that differs, at 48 to 280 voxels across.

**Measured** in release on the i7-10850H laptop (12 threads) with the two
instruments of "A map held at its largest" above, the same tests on
`origin/main` (`c05c03d3`) and on this branch, one run each, other builds
on the machine waiting while each ran. **The load average was 13.8 as the
first began and 6.7 as it ended, and 5.8 and 8.2 for the second**
(`uptime`). Milliseconds a move, in Sculpt; in Transform within 31 of it
before and 2 after:

| | Voxels across | Before | After | Of it, writing | Of it, finding the size |
|---|---:|---:|---:|---:|---:|
| Stud, at its largest | 280 | 245 | **32** | 191.7 to 18.7 | 35 to 6 |
| Horn, at its largest | 281 | 272 | **21** | 214.7 to 9.7 | 32 to 6 |
| Shingle, at its largest | 301 | 222 | **35** | 162.2 to 19.8 | 33 to 8 |
| Stud, Horn, Shingle | 64 | 6.0 / 7.0 / 6.3 | 3.4 / 3.0 / 2.9 | | |

With symmetry, all the stamps together held to what one may be, Stud /
Horn / Shingle:

| | Stamps | Before | After |
|---|---:|---:|---:|
| No mirror | 1 | 228 / 266 / 212 | **24 / 18 / 28** |
| Mirror X | 2 | 265 / 319 / 272 | **32 / 24 / 35** |
| Mirrors X, Y and Z | 8 | 343 / 409 / 341 | **54 / 50 / 72** |
| Eight copies round an axis | 8 | 361 / 420 / 353 | **56 / 47 / 95** |
| Sixteen copies round an axis | 16 | 457 / 491 / 433 | **81 / 78 / 101** |
| Sixteen copies and three mirrors | 64 | 682 / 670 / 633 | **173 / 147 / 210** |

The release in Transform, which reads the bricks the stroke wrote, is as
it was: 25 to 43 ms before and 24 to 48 after, at the largest.

**No preview was built.** The ticket's other way was a coarse picture of
the map while the pointer moves, set down once on release. One map at its
largest is at about 30 ms without it, and what is drawn is what will be
set down.

**Not done.** With three mirrors or more a move is most of a tenth of a second
or more, in the surface of many maps. The bound on the size is the same 67
million voxels, though nothing is copied now that would need it: it bounds what
a move costs. A map that leans far past its square has a finest level of up to
256 MB (arithmetic), which is kept until the library is read again; one that
leans no further than its own half-width, about 27 MB, and the Stud's is about
4.

### The size a map is held at (2026-12-30, issue 282)

The size is found by walking up sizes a fiftieth apart to the first that does
not fit, and no longer by halving, which jumped over a hole. Every size below
has to be known to fit, since a smaller one may not where a larger does: walked
as it is told, that is 60 to 200 measurements of the ground a move. Three things
make it cost what the halving did (`app/adding/fit.rs`), and a test holds the
answer to that of every size measured in turn, to the bit:

- What fits on the worst ground there can be is known without measuring any,
  and is halved toward (`Heights::worst`).
- What fits with the ground as high as it is and as deep as it could be needs
  only the points of the square that are inside the body, and one read for each
  of the rest (`Heights::under_at_worst`). It settles nearly every size left.
- The mirrors are measured across the cores.

**Measured** with `what_finding_the_size_costs` (`app/adding/fit.rs`), release,
4 processors, load 2.2, the least of five, on a ball of radius 60 voxels. Before
is the halving, with the mirrors across the cores as they are now: it was one
after another, so what is gained there does not show. Milliseconds, Stud / Horn
/ Shingle:

| | Half, voxels | | Halving | Walking up |
|---|---:|---|---:|---:|
| No symmetry | 64 | fits | 0.5 / 0.5 / 0.5 | 0.5 / 0.5 / 0.5 |
| | 128 | fits | 1.0 / 1.0 / 1.0 | 1.3 / 1.3 / 1.2 |
| | 200 | held | 15.9 / 14.9 / 15.3 | 10.3 / 10.2 / 9.8 |
| Three mirrors | 32 | fits | 1.4 / 1.3 / 1.3 | 1.6 / 1.6 / 1.6 |
| | 64 | fits | 4.4 / 4.3 / 4.4 | 6.5 / 6.6 / 6.0 |
| | 200 | held | 52.8 / 52.3 / 57.7 | 35.4 / 45.0 / 44.1 |
| Sixteen copies | 32 | fits | 2.3 / 2.3 / 2.3 | 2.5 / 2.5 / 2.5 |
| | 200 | held | 64.1 / 65.2 / 73.6 | 50.7 / 51.5 / 64.4 |
| Sixteen copies and three mirrors | 32 | fits | 11.4 / 11.3 / 11.3 | 73.6 / 62.4 / 26.4 |
| | 200 | held | 116.3 / 116.8 / 131.4 | 159.7 / 165.3 / 167.1 |

**Dropped:** the sizes across the cores as well as the mirrors, all of them at
once. With three mirrors at 64 it was 43 ms, since every size was still
measured. **Not done:** sixteen copies and three mirrors, 64 stamps.

### What is kept so as not to be made twice has a bound (2026-12-30, issue 460)

Not a change made for speed. The memory of the process as each thing of a library is
asked for once, by `what_the_caches_hold`, release, on the build machine to itself
(load average over five minutes 6.6 before and 5.7 after), in MiB over what it began
with. The maps are taken up for a brush, which builds every size of each; the tile of
one builds less:

| Once these are asked for | Before | After |
|---|---:|---:|
| the 3 maps that come with it | 35 | 36 |
| 6 more, which lean three half-widths past their square | 735 | 415 |
| 24 models and their pictures | 809 | 481 |
| 100 brush pictures of 512 a side | 972 | 610 |
| the brush palette, and a rack of 200 paints | 1189 | 772 |

With twice the maps it would be 700 more before and the same after (arithmetic): the
shapes of maps stop at 384 MiB, the brush pictures at 64, the models at 768 as before.
Let go for the memory, 502 MiB of the 772 came free, the models 94, the maps 344 and
the pictures 64, and 262 of it went back to the system there and then (load average 6.1
over five minutes). The rest the allocator keeps for what is asked for next, so what the
system says is spare is less than what is: Open counts what came free by the first.

In a browser the three stop at 256, 128 and 24 MiB, 408 together where these come to
1,216, a tenth of the 4 GiB a page has (arithmetic; not measured in one). The reasons
are beside them in `app/cache/bounds.rs`.

A frame, the middle of 200, milliseconds:

| | Before | After |
|---|---:|---:|
| the brush palette, the view | 0.237 | 0.231 |
| laid out too | 0.975 | 0.935 |
| a rack of 200 paints, the view | 0.345 | 0.362 |
| laid out too | 1.100 | 1.089 |

An item's file is checked against its hash. The first view of a brush palette of 24
brushes, each with a picture of its own of 1,041,563 bytes, milliseconds, by
`what_the_first_view_of_the_palette_costs`: release, the build machine to itself, two
runs of each by turns, the middle of 9 views and the least and the most:

| The files are hashed | The first view | Load average, 1 and 5 minutes |
|---|---:|---:|
| as the view reads them | 333 (331 to 339) and 336 (333 to 356) | 5.0, 6.1 and 7.2, 7.4 |
| beside the window | 265 (244 to 271) and 228 (223 to 247) | 6.6, 9.0 and 7.2, 6.5 |

Hashing these 24 pictures alone is 104 to 127 (middles of the same runs). Beside the
window it had ended when the view of them had.

Large maps are read and drawn faster than they are hashed. What waited was at first the
bytes read, and is now each file's path: the thread reads it again, a piece at a time.
One view of 24 brushes, in the test profile, with the machine to itself, three views of
each and the most of the three (load average 3.8 and 6.4 over 1 and 5 minutes after the
paths, 3.7 and 4.4 after the bytes):

| 24 files of | In all, MiB | Waiting as bytes, MiB | as paths | Resident after the view, bytes, MiB | paths | The view, bytes, ms | paths |
|---|---:|---:|---:|---:|---:|---:|---:|
| maps 2048 a side, not packed | 1153 | 480 | 0 | 729 | 201 | 3159 | 3214 |
| maps 1024 a side, not packed | 288 | 36 | 0 | 266 | 257 | 1241 | 1218 |
| the same, packed | 52 | 2 | 0 | 233 | 230 | 2071 | 1993 |
| pictures 2048 a side | 96 | 4 | 0 | 156 | 157 | 617 | 613 |
| 16 MiB that is no picture | 384 | 304 | 0 | 462 | 150 | 464 | 382 |

The hashing of the 24 largest maps ended 5.3 s after the view began, 2 s after the view
did, with either. The first view of the 24 pictures of the table before, one run of
each: 207 (205 to 244) with the bytes and 206 (204 to 213) with the paths (load average
5.5 and 6.2).

**Not done:** two maps of the largest kind (330 MiB, by arithmetic) looked at by turns
are each made again when a brush of theirs is next taken up; their tiles are not.

### What hangs past an end is taken off (2026-12-30, issue 719)

A bump of a map that lies wholly past the end of the model is joined to
nothing, and the release takes it off (`solid/loose.rs`): it spreads from the
model through the solid the map wrote, a line of 32 voxels at a time as the bits
of a word. It first looked at the spread of every line's 27 neighbours, copied.
Now it spreads along X, then Z, then Y, each line once and borrowed, and puts
back only the voxels that are marked: over fewer voxels, for the same answer. A
map of grains, release, before and after under the same load: 6.4 to **1.2** ms
at 32 voxels from its middle to its edge, 14.7 to **3.6** at 64, 54.6 to **13**
at 128.

### A map over the end of a model (2026-12-24, issue 707)

Where a model ends inside a map's square the ground is now taken to go on,
and not to be half a square down. Not a change for speed: what is said here is
that it costs none. Where the ground ends there is a little less to ask, since
the shape is no longer draped down a cliff.

Release, a cloud container of 4 processors (Xeon at 2.30 GHz), load 2.6 to
3.2 with nothing else building, `main` (`3bfb9aa`) and the branch by turns,
six runs of each. The median of the runs, each the median of 20 stamps
(`what_a_stamp_costs`, which now has a ball of 60 voxels besides the one of
200), milliseconds, at 240 voxels across:

| | Ball | Before | After | Blocks asked, before | after |
|---|---:|---:|---:|---:|---:|
| Stud | 200 | 20.8 | 20.5 | 13,418 | the same |
| Horn | 200 | 11.3 | 11.4 | 6,949 | the same |
| Shingle | 200 | 15.3 | 15.2 | 9,880 | the same |
| Leaning | 200 | 48.4 | 48.1 | 32,469 | 32,381 |
| Stud | 60 | 24.8 | 22.7 | 16,790 | 15,162 |
| Horn | 60 | 13.0 | 13.0 | 8,310 | 8,057 |
| Shingle | 60 | 18.6 | 16.5 | 12,417 | 10,794 |
| Leaning | 60 | 45.6 | 45.0 | 31,527 | 29,540 |

A whole move in Sculpt at the map's largest, by `what_a_move_of_a_map_costs`,
the median of three runs: Stud 44.1 before and 44.6 after, Horn 28.1 and 28.9,
Shingle 43.0 (37.8 to 45.8) and 45.5 (44.6 to 45.6), which is within what the
runs differ by.

### A map that leans past its square (2026-12-24, issue 670)

Such a map was hollow past the square's edge, since a voxel deep in the
shape was passed over there. Now it is made solid, and a block of voxels
deep in the shape is known to be so without asking it, past the edge as
over the square, so there is less to ask and not more.

Release, a cloud container of 4 processors (Xeon at 2.30 GHz), load 2.2 to
3.7 with nothing else building, `main` (`833df0ec`) and the branch by turns,
six runs of each. The median of the runs, each the median of 20 stamps set
down on a ball of 200 voxels (`what_a_stamp_costs` in `solid/relief.rs`),
milliseconds:

| | Voxels across | Before | After | Blocks asked, before | after |
|---|---:|---:|---:|---:|---:|
| Leaning (the ticket's bump) | 64 | 3.9 | **2.6** | 1,891 | 1,312 |
| Leaning | 180 | 29.5 | **23.5** | 18,470 | 14,751 |
| Leaning | 240 | 60.6 | **49.0** | 41,131 | 32,469 |
| Stud / Horn / Shingle | 64 | 1.5 / 1.1 / 1.2 | 1.5 / 1.1 / 1.2 | 714 / 372 / 461 | the same |
| Stud / Horn / Shingle | 240 | 20.7 / 11.2 / 15.4 | 21.0 / 11.4 / 15.5 | 13,418 / 6,949 / 9,880 | the same |

A whole move in the application, at its largest, by
`what_a_move_of_a_map_costs`, the median of three runs: Stud 45.9 before and
46.2 after, Horn 31.5 and 30.4, Shingle 47.3 and 47.4.

### A copy of a body shares its bricks (2026-12-23, issue 649)

A dense brick of the field was a box, and every copy of a body a copy of all
its voxels. The voxels are now shared until one of the holders writes
(`brick::Voxels`, an `Arc`), and the first write to a brick that another holds
copies that brick.

The i7-10850H laptop, release, 12 threads, the median, milliseconds, by
`cargo run --release -p hani-core --example copy_costs`, one run a side, one
after the other; load 6.6 to 8.1:

| A 30 mm ball | 0.25 mm, 40 MB: before | after | 0.0625 mm, 577 MB: before | after |
|---|---:|---:|---:|---:|
| Seeded anew | 16.8 | 16.5 | 249.7 | 237.5 |
| Copied | 15.9 | **0.11** | 238.4 | **4.8** |
| The copy dropped | 2.2 | 0.006 | 39.4 | 0.09 |
| Every brick of a copy written, in a stroke | 28.8 | 12.7 | 1159.6 (an earlier run) | 891.1 |
| 48 stamps round a ring on a copy, in a stroke | 14.4 | 11.5 | 111.4 (an earlier run) | 81.8 |

So a copy that is wholly rewritten is not dearer than it was, and one that is
sculpted in part has the rest for nothing. What gains is every road that copies
a body: a duplicate, a model placed from the library, a body lent as an insert,
a whole body smoothed, a cut into parts, a boolean. What does not: undo, which
was run length encoded already (1.98 MB for the ring's 72 bricks, before and
after), and the autosave, which reads the body and copies nothing.

**The tests** keep the ball the application opens with, one a process, and each
start copies it (`app/starting_ball.rs`): 16 ms less of one processor a start,
and 4,888 starts a suite come to about 80 s of processor time (arithmetic; the
suite was not timed). The application itself makes its ball anew, as it did. To
keep one there would hold up to 40 MB for as long as it runs, which no figure
counts, for 16 ms at New sculpt.

**A save** is written from such a copy (issue 518, above), and what the press
of it holds is the copy. `what_a_save_holds`, main at 05bf5235 and this change
merged with it, one run a side with the machine to itself, 11 of each, the
median and the worst; load 9.59 falling to 6.92 over the run before and 6.92 to
4.45 over the run after:

| How long the drawing thread is held | Before | After |
|---|---|---|
| The starting ball, painted all over, 42,547,884 bytes: at the press | 22.97 ms (23.77) | **2.05 ms** (2.15) |
| the first dab after it, while the file is written | 2.93 ms (3.82) | 2.36 ms (3.24) |
| a dab with no save under way | 2.26 ms (3.43) | 2.12 ms (2.33) |
| That ball at a third of the voxel, 350,766,026 bytes: at the press | 180.31 ms (192.75) | **66.29 ms** (68.34) |
| the first dab after it, while the file is written | 11.18 ms (13.39) | 9.80 ms (14.92) |
| a dab with no save under way | 9.42 ms (12.86) | 7.66 ms (8.51) |

So the first dab made during a save, which is the one that finds its bricks
shared, is no dearer than it was. The large document is 2,618 dense bricks of
field and 1,437 of paint, all of them 128 KB: the field's 343 MB are shared and
the paint's 188 MB are still copied. A first try at the instrument had a dab and
two undos between one press and the next, and read 24.60 ms for the same press
(72.73 at the worst) and 67.61 on main (178.26). That is thought to be the
allocator, with memory of the round before to make the copy in, and not shown;
the larger figures are the ones quoted.

**What a stamp costs** is the risk, since every write now asks whether the brick
is shared. It is asked once a brick. The budget bench, three turns a side
interleaved, load 6.6 to 8.1: every stamp and every clip is within 7% of what
it was or faster, and where it is slower the turns of the two overlap; the same
build differs from itself by up to 20% between turns. (The cut's encoding, 0.2
to 0.5 ms and not touched, reads 0.76 to 1.21 of what it was.)
`what_a_stroke_costs` on the ball it opens with, four turns a side on all
threads and two on one: within the turns' own spread.

On the 577 MB body, all threads, the edit is 4 to 9% slower by the median in
both of two runs, about 0.1 ms in 2.7. With four turns a side the turns overlap
(Draw 2.60 to 2.69 ms before, 2.53 to 3.07 after, load 6.8 to 15.3); with two a
side they do not (2.26 to 2.27 before, 2.33 to 2.38 after). It is thought to be
the pages of the stroke's record: the instrument is a test, whose ball is a copy
of the one kept, and resampling it left 40 MB of freed voxels to be used again
and now leaves none. With an allocator that gives nothing back, three of the
four rows lose nothing and the fourth, Smooth, still does (2.60 to 2.71). So
that is likely and not shown.

Two things were found by the bench and mended:

- **The record of a stroke took a handle, and the write made the copy.** The
  same one copy, but it moved the body's voxels to new memory on every stroke:
  a slow drag 0.63 to 0.70 ms a stamp, and a cut through the middle of the ball
  4.4 to 9.2 ms, most of it page faults. Now the record gets the copy
  (`Brick::before_a_write`), and the body stays where it is. If another body
  shares the brick, the record does too, and there is still one copy.
- **A stamp of paint** took 14 to 21% longer, though no line of it had changed:
  the compiler had made a call of `Sweep::reach`, which is asked of every voxel.
  It is marked `#[inline]`, and paint is within 5% again.

**What is charged.** A shared brick is counted in full by each that holds it, in
the readings, the undo's cap and the ceiling on a document. That is too much
while it is shared and never too little.

Not done: the mask and the paint, still copied whole, which is what a press of
Save on a painted sculpt now costs; the autosave, which could write a copy on a
thread of its own; and the save of a document past half the memory ceiling,
which still holds the window (all issue 661). The first two were done on
2026-12-24: "The mask and the paint shared between copies" and "The autosave
from a copy of the document", below.

### A stroke laid over the frames after it (2026-12-23, issues 414 and 290)

A stroke along a sketched line was laid whole in the message that applied
it. It now waits in the queue a row of stamps waits in (`app/rows.rs`), in
groups of four moves, and a frame lays groups until it has spent 8 ms, one
at least. And a modifier held, a key that does nothing by itself and a
finger's move no longer have a row's stamps laid all at once.

Measured with `what_a_sketched_stroke_costs`
(`app/sketch_stroke_tests.rs`) and `what_a_flick_costs_with_a_key_in_its_tail`
(`app/rows/tests.rs`), both ignored and run by hand in release, the same
text on `main` at e175ade4 and on the branch, one straight after the other
on the i7-10850H with no other build of this repository running; load
(`uptime`) 10.69 after `main`'s run and 7.89 after the branch's, falling
from the builds before. The best of three for each figure, in milliseconds.
*Longest* is the longest one message held the window, *whole* is all of
them from Apply on.

| Line and brush | Longest, before | after | Whole, before | after | Messages |
|---|---:|---:|---:|---:|---:|
| Round the ball, 689 px, the default | 57.6 | 9.6 | 57.6 | 48.2 | 7 |
| the same, radius 12 mm | 105.2 | 13.6 | 105.2 | 91.1 | 10 |
| the same, the largest | 213.8 | 24.9 | 213.8 | 188.9 | 14 |
| the same, Smooth | 133.1 | 10.3 | 133.1 | 106.7 | 13 |
| A zigzag, 1951 px, the default | 136.4 | 8.9 | 136.4 | 128.3 | 16 |
| the same, radius 12 mm | 339.2 | 11.3 | 339.2 | 260.2 | 30 |
| the same, the largest | 601.6 | 21.8 | 601.6 | 545.3 | 38 |
| the same, Smooth | 386.2 | 10.2 | 386.2 | 312.7 | 36 |

A row's flick at 0.0625 mm, with Shift held and repeating in its tail:

| Stamp | Longest, before | after | Whole, before | after | Messages, before | after |
|---|---:|---:|---:|---:|---:|---:|
| 62 voxels in radius | 140.6 | 106.4 | 245.4 | 250.1 | 2 | 5 |
| 16 voxels | 71.6 | 11.8 | 83.6 | 83.5 | 2 | 8 |

- **The whole is no longer than it was** for a line. That it came out
  shorter in all eight was not looked into, and is not claimed as a gain.
- **The largest brush is a little over a frame**, 22 to 25 ms: a frame
  that has begun a group finishes it.
- **The longest at 62 voxels is one stamp**, which a frame cannot divide.
  What the largest stamp costs is what is left of issue 290.
- The upload and the draw of a real window are not in these figures.

### An outline by its near edges (2026-12-23, issues 393, 410 and 397)

The sweep cutter and the revolve's table each passed over every edge of an
outline for every block or grid point they worked out. Both now ask one
tree of boxes over the outline's edges (`EdgeTree`,
`crates/hani-core/src/outline/tree.rs`), built once for an outline, and lists
of near edges made from it, which give the distance and the side the walk
over every edge gives, to the bit. No outline is thinned. Besides that, the
sweep halves a crossed brick down to boxes of four voxels, dropping the
edges out of reach as it goes, and fills the crossed bricks side by side; a
brick it moves no voxel of is no longer recorded for undo or remeshed; and
the revolve works its table out only as far from the outline as a voxel can
tell, and fills a block of four voxels whole where its middle says that
every voxel saturates.

On the i7-10850H, release, each run with the machine to itself
(`HANI_CARGO_ALONE=1`), "before" being 5ca03696. Load (`uptime`) after the
three instruments, in the order below: 5.66, 4.86 and 8.35 before; 12.54,
5.80 and 9.11 after.

**The bench's cut rows** (`benches/budget.rs`, `cut baseline`), one run:

| Row | Crossed | clip, before | clip, after | bricks changed, before | after |
|---|---|---|---|---|---|
| 16-plane, through | 37 | 3.0 ms | 2.9 ms | 37 | 37 |
| sweep 16, through | 37 | 10.7 ms | 5.3 ms | 37 | 36 |
| sweep 64, through | 79 | 23.3 ms | 8.9 ms | 79 | 36 |
| sweep 1000, through | 79 | 118.1 ms | 19.3 ms | 79 | 36 |
| eye 64, through | 33 | 18.0 ms | 7.3 ms | 33 | 24 |

**A revolve** (`what_a_revolve_costs`, `revolve.rs`, ignored), the best of
three, at a voxel of 0.25 mm:

| Profile | Bricks | before | after |
|---|---|---|---|
| Open, an upright line 10 mm out and 25 tall | 48 | 8.4 ms | 6.2 ms |
| Open, a vase of 64 points | 56 | 9.2 ms | 3.4 ms |
| Open, an upright line 23 mm out and 16 tall | 144 | 28.1 ms | 14.2 ms |
| Closed, 48 points, 3.3 mm round, 10 out | 32 | 4.5 ms | 1.9 ms |
| Closed, 64 points, 8 mm round, 15 out | 120 | 30.4 ms | 7.5 ms |
| Open, the 503 points below | 656 | 132.9 ms | 31.4 ms |
| Closed, 503 points, 20 mm round, 25 out | 656 | 103.6 ms | 24.6 ms |
| Closed, the same of 5000 points | 656 | 309.4 ms | 24.9 ms |
| Closed, 1256 points, 50 mm round, 60 out | 7438 | 1046.8 ms | 144.4 ms |

**A cut drawn with the sketch** (`what_a_sketched_cut_costs`,
`app/sketch_cut_tests.rs`, ignored), at its release, the best of three. The
split is from timers put in by hand for the two runs and not kept: "clip"
is the cut itself, "loose" the count of loose pieces for the status line.

| Drawn | before | of it clip, loose, remesh | after | of it clip, loose, remesh |
|---|---|---|---|---|
| A straight line (a plane) | 23.8 ms | 8, 12, 4 | 24.0 ms | 8, 12, 4 |
| The bowed drag | 51.6 ms | 36, 11.5, 4 | 29.0 ms | 14, 12, 4 |
| A loop, to its depth | 64.7 ms | 35, 22, 6 | 46.0 ms | 17, 22, 5 |
| The same loop, through | 61.2 ms | 34, 22, 5 | 38.8 ms | 12, 21, 5 |
| A jagged loop of 4001 points, to its depth | 908 ms | 863 to 1024, 21 to 26, 10 | 141 ms | 97 to 100, 21, 9 |
| A jagged open line of 3600 | 1928 ms | 1900, 18, 10 | 326 ms | 296 to 308, 15, 9 |

The loop to its depth spends 2.5 ms besides on the cap's probes, and the
jagged one 10.

The "after" of these three is the first form of the change (983a8cbe). In one
run of that form beside the present one (with a weighing still in it that is
told of below), turn about, best of six, load 9.5, the revolves cost the same to
3 in a hundred and the cuts of rings, circles and jagged loops the same to 6 in
a hundred or less; an upright hatch of 1000 strokes cost 237 ms then and 274
now, of 874 on `main`.

**Long edges that slant.** The box round a slanting edge is mostly not the
edge, so in a hatch at 45 degrees nearly every box holds nearly every point
and the tree leaves next to nothing out. Asked at every voxel, for the
distance and again for the side, it was up to eight times dearer than the
walk it took the place of (2177 ms for 277, a hand's 160 strokes, by the
review of the first form). So each box, from the brick down to four voxels a
side, lists the edges near it out of the list of the box round it, when they
are no more than half of what the tree looked at to find the nearest to its
middle; a voxel tries the list, and its side is the middle's, changed by the
edges of the list that lie between the two. The revolve's table does the same
for each block of its grid, with no halving of blocks and with all of what the
tree looked at. By count, 59 edges are read a voxel of a slanting hatch of
400, where it was 660.

A Freehand line hatched back and forth over a ball, Through on, timed at its
release through the application, the best of two, each run alone; load after
12.9 now and 7.3 on `main` (05bf5235, its engine under the same application).
The figures of 983a8cbe are its review's, on the same machine:

| Strokes | upright, `main` | now | 20 degrees, `main` | now | 45 degrees, `main` | 983a8cbe | now |
|---|---|---|---|---|---|---|---|
| 10 | 132 ms | 75 ms | 129 ms | 76 ms | 128 ms | 118 ms | 76 ms |
| 20 | 227 ms | 157 ms | 234 ms | 161 ms | 227 ms | 358 ms | 159 ms |
| 40 | 322 ms | 217 ms | 337 ms | 230 ms | 348 ms | 690 ms | 286 ms |
| 80 | 697 ms | 470 ms | 694 ms | 474 ms | 687 ms | 1903 ms | 463 ms |
| 120 | 620 ms | 464 ms | 615 ms | 463 ms | 627 ms | 2778 ms | 459 ms |

`what_a_sketched_cut_costs` has a row of it, a slanting hatch of 80 strokes:
669 ms on `main` and 471 now.

Whole cuts of a ball of 20 mm in the engine alone, `main`'s code and this one's
turn about in one run, the best of three, load 8.7 after:

| Outline | swept, `main` | now | from the eye, `main` | now |
|---|---|---|---|---|
| Slanting hatch of 32 strokes | 56.5 ms | 37.7 ms | 63.6 ms | 45.1 ms |
| of 100 | 104 ms | 81 ms | 129 ms | 100 ms |
| of 300 | 242 ms | 190 ms | 335 ms | 274 ms |
| of 1000 | 890 ms | 724 ms | 1230 ms | 1028 ms |
| Upright hatch of 1000 | 875 ms | 253 ms | 1174 ms | 310 ms |
| Star of 1001 points | 827 ms | 669 ms | 1207 ms | 944 ms |
| Circle of 4000 points, 0.3 mm round | 224 ms | 5.5 ms | 533 ms | 56 ms |
| The same, 15 mm round | 291 ms | 40 ms | 723 ms | 86 ms |

Tried and dropped: a list of at most 12 edges, whatever the tree would look at
(the first form); a list as long as all the tree looked at, which carried the
whole of a small circle to every voxel, 316 edges a voxel and not 26; and a
list weighed against the tree again in every box within, which mended that and,
once the half was in, changed no time that could be told from the noise.

Considered and dropped: a grid over the outline's box, as issue 393 has it.
A long straight edge lies in as many cells as it is long, and a place far
from the outline walks empty cells to reach it. The tree has its own trouble
with long edges, where they slant, and the lists are what mends it.

Not done, for tickets:

- The loose pieces' count is 12 to 22 ms of every sketched cut, a straight
  line's too, and is now the dearest part of a loop. It does not depend on
  the outline. (Beside the window since issue 679, and 5 to 9 ms of the
  ordinary ones: "A sketched cut's release, measured as the window sends it".)
- The ring of 50 mm at 144 ms is one hitch at Revolve, and grows with the
  bricks it makes; a line of thousands of wiggles still takes 0.15 to 0.4 s
  to cut. Making the body off the interface's thread would hide both. (Both
  are made beside the window since issue 679.)
- A box behind the eye still measures every edge.
- A tight scribble over a ball still takes near half a second, as many edges
  being near every voxel of it. (Beside the window since issue 679.)

### A cap on what the tests cost (2026-12-23, issue 650)

CI holds the processor time of each test binary to a cap, and that of each test
run alone to a limit. The numbers are in `scripts/test_cost.py`, which says what
may be done about a run that goes over. What the figures were made from: main at
e5a7e7b4 on GitHub's `ubuntu-latest`, four processors, one run of all the tests
a job, the user and system time of the test binary, by `wait4`, in seconds.

| Processor of the runner | Jobs | Application | Engine | Offscreen | `hostile_meshes` |
|---|---:|---:|---:|---:|---:|
| Intel Xeon 6975P-C, the reference | 4 | 1,106 to 1,141 | 544 to 588 | 99 to 101 | 19.3 to 19.8 |
| AMD EPYC 9V74 | 1 | 1,152 | 621 | 127 | 20.5 |
| AMD EPYC 7763 | 2 | 1,385, 1,401 | 781, 810 | 144, 150 | 24.9, 25.5 |
| Intel Xeon Platinum 8573C | 3 | 1,312 to 1,509 | 643 to 719 | 118 to 130 | 22 to 26 |
| Intel Xeon 6973P-C | 2 | 1,356, 1,384 | 636, 705 | 127, 124 | 23, 24 |
| AMD EPYC 9V45 | 5 | 846 to 947 | 435 to 488 | 100 to 109 | 14 to 16 |
| Intel Xeon Platinum 8370C, later | 1 | 1,695 | 897 | 129 | 27 |

- **The clock would not do.** The same tests took 302 to 494 s by it for the
  application and 125 to 243 s for the engine, over the runs of `main` since
  pull request 628.
- **Processor time wanders by the model of the processor,** from a fifth
  less than the reference to half as much again, and by up to 7 in a hundred
  either way on one model. So a cap is for the reference and each other model
  has its factor. The caps are a fifth over the middle of the reference's
  figures. The last row is from the CI run of pull request 659, which had pull
  request 632's tests too: those took the application from 1,152 to 1,195 s on
  the EPYC 9V74, and the factor leaves that much out (arithmetic). A model with
  no row is held to twice the cap, and CI warns that it wants one.
- **A test's own time** is by the clock, from the test runner, among three
  others. The few that take over half the limit are run again, each alone,
  straight after their suite, and their processor time is what is held. That
  cost 40 to 138 s by the clock, over the nine of the seventeen jobs above
  that ran it.
- **Tried and dropped:** a small program timed first, to say how fast a runner
  is. It took 2.5 to 3.5 s on one model, and did not go as the tests go.

**The slowest tests, made cheaper.** The same measurement after the cuts, with
the tests `main` had gained by 05bf5235 (2,093 of the application passed where
2,062 had). In seconds of processor time:

| Processor of the runner | Jobs | Application | Engine | Offscreen | `hostile_meshes` |
|---|---:|---:|---:|---:|---:|
| Intel Xeon 6975P-C, the reference | 4 | 978 to 1,016 | 411 to 416 | 97 to 102 | 18 to 19 |
| Intel Xeon Platinum 8573C | 3 | 1,117 to 1,365 | 491 to 564 | 114 to 130 | 21 to 25 |

So on the reference about 11 in a hundred less for the application, and 27 for
the engine. The caps of the two went down with them, to a fifth over the new
middle. On the 8573C the factor for the two is now 1.30, which leaves its
dearest job 12 in a hundred under each cap (arithmetic).

Processor time wanders too much on the desk to say what one test cost, so each
was counted in instructions, in user space, by the processor's own counter
(`perf_event_open`), each test in a process of its own (Intel Core i7-10850H; the counts do not go by the load, and
of a test that draws nothing at random they repeat to the digit). In thousands
of millions:

| Test | Before | After | What it no longer does |
|---|---:|---:|---|
| `passing_over_bricks_changes_nothing_of_a_press` | 489, 536 | 174 to 282, seven runs | draw 32 drags (24 now), as large under two and three mirrors as under none |
| `the_verdict_leaves_..._under_a_layer` | 327 | 134 | draw six strokes for each road, symmetry and mask (three now, each drawn once where the symmetries shared theirs), and make a ball for each |
| `the_detail_gain_flattens_...` | 281 | 186 | a third window for the undo, which is asked of the first two |
| `a_row_is_the_row_it_was` | 230 | 162 | one of its runs a second time |
| `a_modifier_pressed_mid_drag_...` | 201 | 61 | the drag no key breaks, again for each key |
| `an_ordinary_touch_after_a_wash_...` | 193 | 77 | start on a 30 mm ball (24 now) |
| `the_drags_and_keys_do_what_...` | 191 | 69 | open a window for each gesture (one a tool now) |
| `no_touch_of_the_paint_brush_...` | 102 | 38 | start on a 30 mm ball (10 now) |

A test's `with_ball` also no longer makes the 30 mm ball and throws it away.
That was about 53 ms of processor time a test when these were counted. The
tests have since come to keep one starting ball and copy it (issue 649), so it
would be less now.

**A start of the application, made cheaper (2026-12-25, issue 631).** 1,425
tests start the application, some 4,600 times a run on the 30 mm ball. The
ball was a copy already. What cost was its mesh, made again at each start. The
tests now keep the ball's meshes too, and a start hands copies of them on
(`app/starting_ball.rs`). Measured in the dev profile in a cloud container of
four processors, in processor time:

| | Before | After |
|---|---:|---:|
| A start on the 30 mm ball | 41 ms | 5 ms |
| of it, a copy of the ball | 0.2 ms | 0.2 ms |
| A start on a 10 mm ball, which is not kept | 7 ms | 7 ms |
| The application's whole suite, a load of 5 to 6 | 893, 917 s | 736, 734, 726 s |

What is left is in the tests themselves: 34 of the 2,209 are 338 s of the 814
that they take by the clock, summed. On the runner's reference processor the
suite took 794 to 813 s over four jobs before this.

**The dearest tests, one at a time (2026-12-25, issue 631).** Six in pull
request 771, 82 s of processor time to 35, and then the twelve of the sketches,
92.8 s to 59.0 (the middle of three runs of each, alone in a process, dev
profile, a cloud container of four processors, a load of 2 to 3). On the
runner's reference processor the suite took 637 s in one job before the six and
581 s in one after them. The cap is 800 s: the 581 s with room for a runner 34
in a hundred slower, and some 20 s over (arithmetic). Another job, on an EPYC
9V74, was 615 of the same seconds by that processor's factor (arithmetic too).

What the sketch tests spent was not the ball's size. A case with a closed line
took some 0.6 s, of which 0.18 s was 19,000 rays cast to find the points it is
judged at, the same ones each time; 0.06 s the distance of each point to each
of hundreds of edges, most of them far away; and in the mask's tests 0.07 s two
hashes of the whole field, to say that it had not changed. The points are now
kept with the bodies and the view they were found in, an edge whose box is far
off is not measured, and a field is kept, its bricks shared, and compared
(`field_kept` in `app/test_support.rs`).

Part of the engine's saving is the engine, to the same bits as before:

- The brick of a voxel is found by a shift, and the mask's filter does less for
  each value.
- The flood that gives each node of the far field its nearest point of the
  surface (`paint/far_field.rs`) goes a row of eight nodes at a time, with its
  block looked up once or twice a row and not once a node, and passes over a
  block that nothing has reached.
- A thread that meshes keeps its scratch from one brick to the next
  (`mesh/kept.rs`).
- `sample_world` and `gradient_world` read through a `Sampler` made for the
  call. Measured with `sample_costs` (release, i7-10850H, the least of fifteen,
  a load of 5 to 7), against a first go here that looked the brick up once by
  hand: a read 55 to 59 ns before and 32 after, a gradient 373 to 385 ns and
  191 to 193. The sums of what was read are the same.

One test cost its time in the compiler. `the_fixture_is_a_ball_with_a_ripple_on_it`
(`form.rs`) read a box of 128 x 128 x 128 voxels one `sample_voxel` at a time.
Over a volume with no bricks that loop does nothing, so LLVM took its passes
for free and unrolled them, and each left its markers behind: 222,799 of the
223,000 lines of the function as the compiler printed it, all walked again on
each later pass. Whether it does so turned on something else in the crate: it
did at one commit of this work and not at the one before, with that file the
same in both, and a CI build of the tests took 39 minutes in place of 7. The
test now reads the ball's bricks. The compiler alone on the engine's tests, as
CI builds them (`CARGO_INCREMENTAL=0`, dev, i7-10850H): stopped unfinished after
982 s of processor time and 811 s on the clock before, 610 s and 209 s after. An
incremental build did not show it. So a test that reads a whole body goes by its
bricks (`testing/readings.rs`), and not over a box of fixed size.

Not done: more tests were made cheaper and put back, since no rule had been
taken out to see the cheaper one fail. They are listed on issue 650, with what
each costs.

**The engine's tests, made cheaper again (2026-12-24).** Later work had filled
the room: the engine's suite took 511 s on an EPYC 9V74, whose cap was 544, and
684 s of 693 on an EPYC 7763 with pull request 685's own tests. Two halves,
tests only, went in with pull requests 685 and 689. What pull request 688 did
to `redistance` is in the figures after it too. The whole suite, in seconds of
processor time:

| Where | Before both | After the first half and 688 | After both |
|---|---:|---:|---:|
| Intel Core i7-10850H, a load of 5 to 7 | 872.9 | | 391.9 |
| Intel Xeon 6975P-C, the reference, one job | | 410 | |
| AMD EPYC 9V74, one job | | | 353 |

Each test alone, added up, in instructions: 4,980 thousand million before and
3,106 after. About 150 to 200 of that difference is pull request 688
(arithmetic). Why the time fell by more than the instructions did was not looked
into. What the dear ones no longer do is in the two pull requests, test by test.
Most of it was one of three things: a body built again for every case, a relief
worked out over a whole body to be read at a few points
(`testing::relief_round`), and a body larger than its rule needs. The review
of 689 then had three tests ask more and added a fourth: 13 thousand million
together, and about 2 s on the i7, which are not in the figures above.

The cap went from 495 to 455 s. The 353 s are 321 of the reference by the 9V74's
factor of 1.10 (arithmetic, and from one job: no job of the finished work ran on
the reference). A fifth over that is 385. But a job of pull request 685, on
another 9V74, took 579 s where the factors and the job before it said 432, and
its `offscreen` was a third over too: the machine and not the tests. At the 34
in a hundred seen there 321 is 430, and the next job's 356 s with the review's
tests about 436, so 455 lets such a runner pass with some 4 in a hundred over
(arithmetic). The price is that a suite has to grow by about two fifths to be
seen on a common one.

The Smooth of issue 274 (2026-12-25) costs more in every test that smooths: one
job with it took 470 s, where the last five of `main` had taken 420 to 445. The
cap was not raised for it (issue 753, below). Its own tests had been made
cheaper by about 34 s on the i7 before that, and two oracles of the
skipping, which smooth too, by about 12 s after:
they end Smooth's wider move once a frame, as the application does, and find the
same 16, 17 and 2 strokes with the verdict's reach cut to 0.8. What is left over
is the brush's: a stamp of it is up to four or five times the work.

No test is let over the limit of 35 s for one test any more. The two that were,
the drag mirrored twice and the press, count 164 and 109 to 195 thousand million
by themselves, and by what the first took on an EPYC 7763 when it counted 339
(49.6 s) that is 17 s and up to 20 on the reference (arithmetic).

**And again (2026-12-25, issue 753).** The engine's tests had grown from 3,106
to 4,080 thousand million instructions in the days since, 814 of it in 107 new
tests, and CI took 410 to 438 s for them on the reference, under the cap of 455:
a slow runner went over it with no test failed. Tests only, and nothing that
ships. On the Intel Core i7-10850H:

| | Before | After |
|---|---:|---:|
| Each test alone, added up, thousand million instructions in user space | 4,080 | 3,279 |
| The whole suite as CI runs it, seconds of processor time, a load of 7 to 14 | 891.7 | 718.5 |
| The same by the clock, 16 threads | 86.4 | 69.0 |

Pull request 752 came into `main` meanwhile and made it 3,355, mostly in
`brush/stamp.rs`, which it had been changing and which was left alone until
then. Ten of the 24 cases of its dearest test came out after that, which makes
it about 3,260 (the 3,355 less that test's difference, not counted whole again).

On the reference that is about 340 s where it was about 420 (arithmetic, by the
321 s of the 3,106; no job of it had run when this was written).

- **The shared cause was the shape a map is stamped by.** `Relief::of` builds it
  at three sizes, and the finest, 128 voxels across, is about seven tenths of
  that. No stamp of these tests was large enough to read it. They were given a
  shape without it; since "The brushes' pictures" below, each size is built
  when a stamp first reads it, and the tests ask for what the application does.
- **The mirror tests of paint rolled a body's relief again for each touch.** The
  touches now go one after another over one body, whose relief paint does not
  change.
- **The rest is smaller bodies and fewer cases,** in the tests that cost the
  most. In thousands of millions:

| Test | Before | After | What it no longer does |
|---|---:|---:|---|
| `passing_over_bricks_changes_nothing_of_a_press` (its cases are random) | 189 | 85 to 112 | 10 of its 24 cases |
| `whatever_the_map_what_is_lifted_is_what_it_added` | 143 | 33 | build the finest size, and 6 of its 20 cases |
| `the_verdict_leaves_..._under_a_layer` | 92 | 35 | draw three strokes for each road (a layer's one now) |
| `a_long_thin_body_twisted_hard_is_whole` | 87 | 35 | twist a blade of 240 voxels (160 now) |
| `all_four_sides_of_two_planes_take_the_same_paint` | 84 | 41 | roll a relief for each touch, and lay eight stamps (four now) |
| `every_voxel_is_laid_for_any_plane_and_paint` | 65 | 26 | 160 of its 256 cases |
| `a_map_over_the_end_of_a_slab_is_...` | 61 | 35 | look each voxel up by itself, and flood a hash set |
| `both_sides_of_a_plane_between_voxels_...` | 51 | 15 | roll a relief for each touch |
| `a_low_relief_on_a_flat_face_is_kept_...` | 50 | 22 | build the finest size |

Every test whose body, cases or way of asking changed was run, as it was and as
it is, with the thing it guards broken in the code. They are listed in the pull
request with what each was seen to fail by.

**Tried and dropped.** The contracts and debug assertions are 6 in a hundred of
the whole (3,827 with none), spread thin, so they are not the cause. One
thread of rayon in place of four, on four of its processors, before: 387 s of
processor time for 443, and 231 s by the clock for 120, which CI would wait for.
Voxelising a brick by only the triangles near it gave the same bits and saved 3
in a hundred of the tests that use it, which is not worth a change to code that
ships.

The cap went from 455 to 450 s: some 340 for these tests, some 35 for the new
Smooth of pull request 712, and a fifth over the two. So these tests on a runner
34 in a hundred slower than its model, the slowest seen, would take 456 and go over by
1 in a hundred, and with the new Smooth's there is room for one 20 in a hundred
slower (all arithmetic). Issue 650 has the way out of that: to time the runner
and not go by its model alone.

What is dearest now, in thousands of millions: `brush/stamp.rs`, some 575
(`a_drag_mirrored_twice_...` 171, `a_drag_mirrored_in_all_three_...` 122, and
the test above), `rebuild/sides/tests.rs` 101 and `brush/move_grids_tests.rs`
98. None of these but that test was changed.

### A process a test (2026-12-29)

Asked for by the maintainer: "lets move to nextest, and then we can adjust
threads for the GPU tests. I think we can run more than 1 at a time." The
tests run under cargo-nextest, each in a process of its own
(`.config/nextest.toml`), in CI and in `scripts/gate.sh`.

**What was measured, and with what.** A four-core container (Intel Xeon
Processor at 2.10 GHz, 15 GiB), lavapipe (Mesa 25.2.8), the dev profile,
four tests at a time and four rayon threads (as CI's four-core runner has
them), one run each. Processor time is each test binary's under `cargo
test`, and the sum over its tests' processes under nextest, both by
`wait4`.

| binary | tests | `cargo test` | nextest | |
|---|---|---|---|---|
| `hanisculpt` (the application) | 2,391 | 572 s processor, 167 s clock | 801 s processor, 236 s clock | 1.40 and 1.41 times |
| `hani_core` | 1,754 | 312 s processor, 90 s clock | 321 s processor | 1.03 times |
| `offscreen` | 50 | 128 s processor, 106 s clock | 118 s processor, 31 s clock | 0.92 times, a third of the clock |
| `hostile_meshes` | 7 | 16.0 s processor | 15.0 s processor | |

**Where the application's goes.** A test process that builds nothing costs
about 3 ms (723 of the application's tests cost under 20 ms). One that
starts an application costs about 0.1 s more than it did: under `cargo
test` the starting ball and its meshes were made once for the run
(`app/starting_ball.rs`, issue 631) and every later start took copies,
where each process now makes them for itself. Callgrind of one such test,
`m_enters_and_leaves_mask_mode_and_leaves_the_brush_alone` with one rayon
thread, has 65 in a hundred of its instructions in `MeshedAhead::of`
meshing the ball. That overstated it, and so did "some 1,700 tests", said
here at first: 1,451 tests start an application over the ball, and keeping
its meshes on disk took 63 s of the 229 (below, "The starting ball's meshes
on disk").

**Where the clock is won.** The tests that draw had waited for one another
within their binary, by the turn of `hani_gpu::testing` (issues 493 and
247): the Vulkan loader's list of instances is the process's, and two tests
at once could tear it. Each process has its own, so they draw side by side,
and the 50 offscreen tests took 31 s for 106. Over the whole workspace the
clock came out about even on this machine: 374 s under nextest (138 for the
engine and the renderer, 236 for the application) against 365 s under
`cargo test` (90, 106 and 167, and the renderer's library), where the
offscreen tests' third of it now runs beside the rest.

**On GitHub's runner** it came out otherwise for the tests that draw. One job
each way on an EPYC 9V74 (main's at 6bb739c under `cargo test`, pull request
838's under nextest), by `scripts/test_cost.py`:

| binary | `cargo test` | nextest | |
|---|---|---|---|
| `hanisculpt` | 587 s | 982 s | 1.67 times |
| `hani_core` | 403 s | 438 s | 1.09 times |
| `offscreen` | 132 s | 160 s | 1.21 times |
| `hostile_meshes` | 18 s | 21 s | 1.17 times |

The container's offscreen figure, 0.92 times, had lowered that cap, and the
first job of the pull request went over it: a cap is for the runners and is
set from them. The tests' whole run took 479 s by the clock on the runner.

**How many tests that draw at once.** Asked for with the move: "then we can
adjust threads for the GPU tests. I think we can run more than 1 at a time."
The 50 offscreen tests alone on the container (`nextest run -p hani-gpu
--test offscreen`, four rayon threads, one run each):

| at once | clock | processor time | the dearest test |
|---|---|---|---|
| 1 | 97 s | 112 s | 13.7 s |
| 2 | 51 s | 113 s | 14.1 s |
| 4 | 32 s | 114 s | 14.2 s |
| 8 | 32 s | 118 s | 14.6 s |

The clock halves at each doubling up to the processors, and the processor
time hardly moves: lavapipe's threads in one process do not fight another's.
So the tests that draw are given no group of their own in
`.config/nextest.toml`, and run as many at once as nextest runs any test,
one a processor.

**Not rayon's threads.** Four tests at a time with a pool of four rayon
threads each is sixteen threads on four processors, and the gate here runs
one a test (`scripts/cargo-serial.sh`). On the container, one rayon thread a
test took the application's tests to 754 s from 801, and the offscreen tests'
to 114 from 118: a twentieth, against the four tenths the starting ball
costs. CI keeps rayon's own count.

**The caps.** CI holds each binary's processor time to a cap
(`scripts/test_cost.py`, "A cap on what the tests cost" above), measured
under `cargo test`. Each is its old one times the runner's factor above, so
that it keeps the room it had (arithmetic): the application's 800 s to
1,340, the engine's 450 to 490, the offscreen tests' 122 to 148 and
hostile_meshes' 24 to 28.

Not done here: the ball is meshed again by every test that starts an
application. It has since been kept on disk (issue 840, below).

### The starting ball's meshes on disk (2026-12-30)

Issue 840. Each test process meshed the starting ball again (above, "A
process a test"); the meshes are now kept in a file beside the test binary,
stamped with the binary's path, length and time, made by one process under
a lock and read by the rest (`app/kept_by_tests.rs`).

**What was measured, and with what.** The same container, four tests and
four rayon threads at a time, the application's tests, one run each way:
main at 2b87512 against this change, processor time summed
over each test process's `wait4`, as `scripts/test_cost.py` reads it.

| | tests | processor time | nextest's clock |
|---|---|---|---|
| main | 2,523 | 800 s | 236 s |
| the meshes on disk | 2,530 | 735 s | 220 s |

The 1,451 tests that start an application over the ball took 575 s for 638,
0.045 s a test at the median; the other 1,072 took 161 s for 162. The file
is 18.7 MB.

**Where a start goes now.** Callgrind of the same test with the file in
place, one rayon thread: 181 million instructions, against 586 million.

| | share |
|---|---|
| the six built-in decals read into their slots (`Slots::read`, `BUILT_IN`) | 27 in a hundred |
| seeding the ball (`Volume::seed_sphere`) | 23 |
| the starter rack's paint index (`Rack::starter`) | 13 |
| reading the meshes from the file | 12 |
| copying the kept meshes into the application | 10 |

Each of the first three is made once a process. These are shares of
instructions, and they misled: see the next section.

### What a test's start reads (2026-12-30)

Issue 850: what else each test process builds at an application's start.

**Where the time was.** Not where the table above has it. Callgrind counts
the program's instructions and none of the system's work, and most of a
start was the system's: the median of 11 runs of
`m_enters_and_leaves_mask_mode_and_leaves_the_brush_alone` was 21 ms of the
program's processor time and 37 ms of the system's, with 12,204 page faults.
What costs there is the clearing of memory as it is first touched. So the
parts were timed by the process's own clock, in a test not kept (the same
container, four rayon threads, medians of 11 to 15 runs, in ms):

| | before | after |
|---|---:|---:|
| the process, to its test's first line | 3.5 | 3.6 |
| the six built-in decals | 6.2 | not read |
| the whole paint index | 2.6 | not read |
| seeding the ball | 16.0 | 16.3 |
| the first application, those apart | 24.3 | 10.4 |
| a second in the same process | 8.6 | 10.1 |

- **The kept meshes are read into the arrays a start uses.** They had been in
  memory three times: the file's 18.7 MB, the arrays kept for the process, and
  the copy each start was handed. A second start in one process reads the file
  again, which costs 1.5 ms more than a copy did.
- **The built-in decals are read when one is first asked for**
  (`DecalState::built_ins`), which spares the application's own start them too.
- **The starter rack reads its own brand** of the paint index
  (`paint_index::of_brand`), some 450 lines of 11,443. A first run is spared
  the rest until the index is searched.

That test is now 33 ms for 51 to 58.

**The whole suite.** The 2,557 tests both builds have, a process each, four at
a time, four rayon threads, in the order before, after, after, before:

| | processor time | clock |
|---|---|---|
| before (5d49848) | 735 and 763 s | 199 and 206 s |
| after | 704 and 708 s | 190 and 190 s |

The 1,450 of them that start an application over the ball are 23 ms a test
less at the median, 36 s in all; the others are as they were.

**Tried and dropped,** each measured and not worth its lines:

- The loop of `Volume::seed_sphere` by rows, each axis's share of the distance
  worked out once: 16.0 ms before and after. Writing the ball's 40 MB for the
  first time is some 11 of them, by a C program that does only that.
- `Slots::read` weighing a picture's colours by runs: the six decals from 4.4
  to 3.8 ms on one thread.
- glibc's own settings (`GLIBC_TUNABLES`): huge pages made the faults a
  twelfth and the time no less, for the clearing is what costs; the best of
  four was 3 ms of 50.

**What a process a test still costs.** The same tests in one process
(`--test-threads 4`) took 567 s, one run, so 139 s of the 706 are the price of
the processes. About 40 are the starts (28 ms each over the 5 that a start in
a warm process takes, arithmetic) and 8 the empty processes (3.3 ms each). A
rayon pool a process had been some 47 ("Not rayon's threads", above). The rest
is mostly the brushes' pictures ("The brushes' pictures", below).

Not done: the ball itself, 16 ms a start and some 23 s of the run
(arithmetic). It is memory that a test needs if it reads the ball at all; a
smaller ball for the tests that do not need this one would take it back, and
would change what each of them tests.

### The caps, and how far runners of one model differ (2026-12-30, issue 650)

Pull request 849 went red on its caps with all 4,557 tests passing. On a runner of
the same model its last commit but one had been green, and between the two there
is only a merge of `main`. From the logs of 31 jobs of that day (seconds of
processor time, as `scripts/test_cost.py` reads it, on an EPYC 9V74):

| Tests | `41fa2203` | `1b4b75e7`, red | Its cap there | `main` at `7664215e` |
|---|---:|---:|---:|---:|
| `hani_core` | 495 | 625 | 539 | 469 |
| `hanisculpt` | 1,022 | 1,235 | 1,183 | 947 |
| `offscreen`, the same 51 tests in all three | 164 | 202 | 188 | 159 |

The offscreen tests are the same in all three, so 23 to 27 in a hundred of it is
the runner's. The other jobs of the day had come to as much as 0.93 of the
engine's cap and 0.94 of the offscreen tests', so any slow runner would be red.

The caps are now 30 in a hundred over the usual figure of the day, on the
reference processor (arithmetic from the jobs' own factors): the engine's about 456
s, so 600 for 490; the application's 930 to 1,030, so 1,300 for 1,160; the
offscreen tests' about 130, so 170 for 148. The red job would have come to 0.95,
0.93 and 0.94 of them. A binary that is not named may take 7 s for 5, since
`hani_gpu`'s own tests had come to 7 of 7 on one runner.

The engine's tests also cost more than they did in the morning: 458 to 470 s on that
model at five o'clock, 495 with pull request 849. That is tests added, and
not a slower runner.

Later that day pull request 858 went red with all its tests passing: the
application's 1,374 s of 1,326 on an EPYC 9V74, and one test 37.3 s of its 36. That
test is `the_newest_work_is_what_is_in_a_file`, sixteen random runs of saves. Most
of it was `hani_core::testing::field_digest`, 87 ms for a ball of 35 mm
(measured with a clock round it on the build machine), which hashed the field a
byte at a time and is asked for by some 250 lines of tests. It takes two voxels a
step now, and the test makes its two files once in place of once a run. On the
build machine the test's processor time (`time`, the load about 8 to 15) went
from about 38 s, the mean of four, to 17 to 18.5 s, three runs. No case is
dropped, and no cap is changed.

### A yardstick for the caps (2026-12-30, issue 881)

Pull requests 875 and 876 went red on the caps with every test passed, on an
EPYC 9V74 that was 24 to 28 in a hundred slower than that model usually is. So
the caps go by how fast the runner is, and not by its processor's name: every
six seconds or so, before it starts a test, `scripts/test_cost.py run` times
`scripts/yardstick.rs`, and the caps are held against the middle of the times.

**Measured** with eight Linux jobs of one commit (61ce6caa, run 52802274971),
which fell on four models. The yardstick is the median of 131 to 214 readings
a job, in milliseconds of processor time; the tests are in seconds of it.

| Processor of the runner | Yardstick | Engine | Application | Offscreen | `hostile_meshes` |
|---|---:|---:|---:|---:|---:|
| AMD EPYC 9V45 | 20.4 | 405 | 806 | 134 | 13.5 |
| AMD EPYC 9V45 | 20.5 | 417 | 816 | 136 | 13.8 |
| AMD EPYC 9V45 | 21.2 | 427 | 838 | 135 | 14.2 |
| AMD EPYC 9V45 | 22.4 | 441 | 892 | 138 | 14.4 |
| Intel Xeon 6973P-C | 26.1 | 513 | 1,030 | 147 | 19.8 |
| AMD EPYC 9V74 | 28.4 | 576 | 1,117 | 174 | 20.2 |
| AMD EPYC 9V74 | 28.6 | 579 | 1,124 | 176 | 20.4 |
| AMD EPYC 7763 | 34.9 | 726 | 1,397 | 211 | 26.9 |

Over the yardstick, the engine's seconds are within 3.3 in a hundred of their
mean in every job and the application's within 1.1. The offscreen tests' are 9
under to 7 over: they go by it less steeply, so 28 s of their cap is fixed. The
caps of the engine and the application are 11 to 17 in a hundred over these
figures, the offscreen tests' 14 to 29 and `hostile_meshes`' 30 to 56, and at a
model's least reading (below) no cap and no limit of one test is over what it
was there. A test of 40 s is over its limit at every model's (arithmetic).

**What the yardstick is.** Four pieces of work in one process: passes over a
small cube of floats and over a large one, memory touched for the first time,
and a table with many small allocations. Tried beside them and dropped: a loop
of Python and a run of zlib, which were up to 9 in a hundred out for the
application, and pairs of the four. **It is kept as it was measured:** built
with two of the four alone, the large cube took a sixth less time and the table
a quarter more. A new compiler may move it too, so a change of
`rust-toolchain.toml` that turns the caps red wants this table again.

**It does not fit every model.** On the container the agents build on (an Intel
Xeon at 2.1 GHz) the engine took 22.8 to 24.2 s for each millisecond of it,
against 19.7 to 20.8 on GitHub's four: just over the cap. So each model has a
least reading (`AT_LEAST`), and a model with none has caps half as high again,
with a warning. GitHub gives out three models that the eight jobs did not fall
on; theirs are worked out from the caps they had, until a job there at its
usual speed reads the yardstick.

**A slow runner of a model that is usually faster** was not among the eight, and
crowding the container (the engine's tests at two and at four a time, and at
four beside two programs that go through memory) did not slow it. The jobs of
the pull request fell on one. By then `main` had the brushes' pictures (below),
which made the application's tests cheaper:

| Processor of the runner | Yardstick | Engine | Application | Offscreen | `hostile_meshes` |
|---|---:|---:|---:|---:|---:|
| AMD EPYC 9V74, as usual | 28.6 | 561 | 967 | 176 | 21 |
| **AMD EPYC 9V45, slow** | 29.3 | 576 | 1,000 | 189 | 20 |
| Intel Xeon Platinum 8573C, slow | 34.3 | 678 | 1,177 | 188 | 26 |

On the slow 9V45 the engine took 31 to 42 in a hundred more than in the four
jobs above and the yardstick read 31 to 44 more. Every test passed, and by the
caps before these it would have been red for two binaries: 576 s of 492 for the
engine and 189 of 178 for the offscreen tests. The caps here were 675 and 210.
(The 8573C is called slow by its engine, 678 s where another job of the day
took 538.)

The application's seconds are 33.8 to 34.3 for each millisecond in these three,
where they were 39.3 to 40.0, so its cap is 975 for the 1,125 that the eight jobs
gave: 14 in a hundred over (arithmetic).

**Raised on 2026-12-31.** `main` went red after pull request 889 with every test
passed: the engine's 863 s were 1 in a hundred over their cap. Six jobs of that
night, five of `main` and one of a pull request on the same code as the last:

| After | Yardstick | Engine | For each ms | Application | For each ms |
|---|---:|---:|---:|---:|---:|
| 880 | 22.9 | 480 | 21.0 | 805 | 35.2 |
| 894 | 28.4 | 604 | 21.3 | 991 | 34.9 |
| 893 | 25.5 | 528 | 20.7 | 888 | 34.8 |
| 886 | 25.1 | 539 | 21.5 | 921 | 36.7 |
| 889 | 37.0 | 863 | 23.3 | 1,383 | 37.4 |
| 889, in 900 | 34.9 | 780 | 22.3 | 1,278 | 36.6 |

No one test did it: each fix brought its own, the engine's eight and the
application's 49 between the first row and the last, and a slow runner reads a
little dearer for each millisecond than a quick one. The caps were 23 and 39 s
for each millisecond, and are 25.6 and 42 (640 and 1,050 s where it takes 25):
10 and 12 in a hundred over the dearest row, 24 and 21 over the cheapest
(arithmetic). The dearest tests of the engine are four of the stamp's, 76 s of
the 863 together, which are the first to look at when it is lowered again.

**What it costs:** a reading every six seconds over the 412 to 699 s that the
eight test steps took is 1.4 to 4.1 s of processor time (arithmetic; the eight
read it every three).

### The brushes' pictures (2026-12-30)

What "What a test's start reads" could not account for. Each test was run in one shared
process and in a process of its own (a four-core container, one rayon thread,
one run each): 569 s against 725. Of the 155 between them 129 are the starts,
and of the rest most is in few tests: 49 cost over a second more each in a
process of their own, 88 s together. One of them profiled is the palette. It
draws a picture of each of the 31 brushes that come with the application, by
running the brush over a slab (`app/swatch.rs`), and that is made once a
process. (Reading the ball's meshes from their file is 2.9 ms a start, some
4 s of the run.)

**Made cheaper, for the application too,** which waits for them the first time
the palette is drawn. `what_the_pictures_cost`, the dev profile, the same
container:

| | one rayon thread | four |
|---|---:|---:|
| before | 1,991 ms | 1,149 ms |
| after | 765 | 726 |

- **A map's shape is built at the size a stamp reads.** `Relief::of` built three
  sizes, up to 128 voxels across; a picture's stamp is 45 across and reads
  the 32. Each is now built when a stamp first reads it. That alone put the
  wait into the first drag to reach a size, 61 to 76 ms at 64 voxels and 227 to
  287 at 128 (release, `what_a_stamp_costs`), so taking up a map builds them on
  a thread beside the window (`maps::take_up`); in a browser, there and then.
- **The voxeliser passes over a triangle that is surely farther** from a voxel
  than one it has: the triangle's box is asked before the triangle. The field
  is the same to the bit (`io/voxelise/near_tests.rs`). It is every import's.
  The import bench, one thread, two runs each, in ms:

| Voxel | Before | After |
|---|---:|---:|
| 0.5 mm | 2,537 and 2,462 | 1,276 and 1,265 |
| 0.25 mm | 3,483 and 3,341 | 1,879 and 1,966 |
| 0.125 mm | 6,498 and 6,219 | 5,225 and 4,758 |

**Kept on disk for the tests.** One process of a run makes the slabs and the
others read them, as they do the ball's meshes (`app/kept_by_tests.rs`). The
file is 10.6 MB. The test profiled went from 1.9 s to 0.06.

**The whole suite.** The 2,553 tests that every one of these runs had, a
process each, four at a time, four rayon threads, two runs each: 705 and 710 s
of processor time before, 644 and 661 after. The second pair was run an hour
or more after the first, and not in turn with it.

What the container shows is not what CI does: the 6 in a hundred of "What a
test's start reads" did not show there (its test step on an EPYC 9V45 took
686 s before and 686 after). What CI made of this one is in its pull request.

**Tried and dropped:** settling Smooth's stamps by frames in a picture, as the
application does in a stroke: 381 ms for its 400.

Not done: Smooth's picture is over half of what is left, 416 ms of 765. A brush
with no push is run eight times over the ripples, and each stamp of Smooth
makes a blurred copy of the field and the distances to it. No one part of that
stands out, and fewer stamps would be another picture.

### Where the common operations' time goes (2026-12-23, issue 667)

Fifteen operations on one large model, to say which of the engine's shared
costs to mend first. Nothing was made quicker here; what was since is in the
section after this one. The instruments are
`what_the_operations_count` and `what_the_operations_take` (commands under "The
operations, side by side" above).

**The model** is the ball the application opens with at a quarter of its voxel:
4,610 dense bricks of field, all of them painted, 1,246 dense bricks of mask
over half of it. Paint in every brick is the worst case for the paint columns:
a body with no paint pays none of them. "Move, no mask" has no mask, the
resample starts at twice that voxel, and the merge has a second ball (6,073
dense bricks in all).

**Counts.** They do not depend on the machine or its load. Changed is found by
reading the bodies before and after each message, and drawn differently by the
bytes of each brick's mesh, so neither trusts the counters. Written is the
changed voxels' bytes, or the file's for the save. MB is a million bytes. A
brick dropped, or put back whole as an undo does, changes and is not visited.

| Operation | Messages | Voxels visited, M | Changed, M | Bricks marked | Drawn differently | Copied, MB | Written, MB |
|---|---:|---:|---:|---:|---:|---:|---:|
| Draw, 3 mm | 100 | 10.97 | 0.64 | 928 | 208 | 116.3 | 2.6 |
| Draw, largest | 100 | 33.90 | 1.18 | 3,536 | 276 | 389.4 | 4.7 |
| Smooth, largest | 100 | 32.62 | 0.85 | 3,536 | 279 | 389.3 | 3.4 |
| Move, largest, over a mask | 52 | 362.71 | 4.80 | 10,472 | 974 | 628.9 | 16.5 |
| Move, largest, no mask | 52 | 193.15 | 6.60 | 10,752 | 1,556 | 285.4 | 26.4 |
| Paint, 3 mm | 100 | 11.19 | 0.30 | 772 | 191 | 51.6 | 1.2 |
| A ball set down, 240 px | 21 | 490.55 | 162.83 | 43,355 | 11,534 | 507.7 | 651.3 |
| A map set down, at its largest | 21 | 17.26 | 3.82 | 2,848 | 811 | 24.6 | 15.3 |
| A straight cut | 24 | 40.53 | 28.48 | 7,498 | 2,029 | 64.4 | 113.9 |
| A drawn cut, a loop | 132 | 38.24 | 18.01 | 3,232 | 1,016 | 21.8 | 72.0 |
| A revolve | 64 | 207.68 | 25.54 | 4,960 | 1,379 | 0.0 | 102.2 |
| A merge of two bodies | 2 | 197.72 | 117.50 | 23,293 | 4,223 | 45.0 | 398.8 |
| A resample to half the voxel | 1 | 942.21 | 180.78 | 23,293 | 5,230 | 370.9 | 526.4 |
| An undo of the wide Smooth | 1 | 0.00 | 0.27 | 315 | 120 | 18.7 | 1.1 |
| A save | 2 | 0.00 | 0.00 | 0 | 0 | 645.1 | 677.5 |

**Times**, in ms, of the thread that draws: release, the machine to itself
(Intel i7-10850H, 12 threads, no renderer), one run of 95.5 s. The load was
13.55 before it, from runs that then ended, and 7.54 after. A run before it
agreed within 4 in a hundred on every whole over 20 ms. The tree is main at
d7beb8f5, which has shared bricks (658), the large map (662) and the stroke
over frames (665), and not the mesher's kept scratch (671). **The loop and the
revolve, in both tables, are from before the outline measured by its near edges
(659)**, which made both quicker: they are not what those two cost now. Scanning
is reading voxels and writing none.

| Operation | Whole | Copying | Visiting the field | the mask | the paint | Scanning | Meshing | The rest | Longest message |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| Draw, 3 mm | 145.0 | 8.7 | 27.3 | 0 | 19.2 | 61.9 | 21.2 | 6.8 | 10.7 |
| Draw, largest | 300.4 | 34.5 | 47.6 | 0 | 52.5 | 111.4 | 36.5 | 17.9 | 42.3 |
| Smooth, largest | 272.7 | 34.5 | 38.8 | 0 | 50.6 | 90.8 | 36.0 | 21.9 | 36.5 |
| Move, largest, over a mask | 7,079.5 | 89.3 | 505.0 | 5,214.0 | 519.0 | 600.0 | 113.6 | 38.6 | 329.4 |
| Move, largest, no mask | 1,282.3 | 12.3 | 575.3 | 0 | 553.5 | 9.2 | 110.6 | 21.3 | 54.5 |
| Paint, 3 mm | 60.3 | 0 | 0 | 0 | 24.9 | 11.6 | 17.6 | 6.2 | 12.0 |
| A ball set down, 240 px | 1,146.1 | 51.2 | 676.5 | 0 | 0 | 34.8 | 307.1 | 76.6 | 702.0 |
| A map set down, at its largest | 218.1 | 3.5 | 129.0 | 0 | 0 | 11.4 | 42.1 | 32.1 | 26.3 |
| A straight cut | 122.9 | 11.2 | 51.7 | 0 | 0 | 11.4 | 47.6 | 1.0 | 122.8 |
| A drawn cut, a loop | 366.4 | 3.2 | 317.2 | 0 | 0 | 11.3 | 33.2 | 1.5 | 366.3 |
| A revolve | 786.2 | 0 | 744.8 | 0 | 0 | 0 | 29.3 | 12.2 | 783.3 |
| A merge of two bodies | 4,036.0 | 8.2 | 14.6 | 83.2 | 3,706.2 | 39.6 | 151.9 | 32.2 | 4,010.8 |
| A resample to half the voxel | 2,686.9 | 0 | 1,448.3 | 284.4 | 738.0 | 51.1 | 141.0 | 24.1 | 2,686.9 |
| An undo of the wide Smooth | 10.6 | 5.1 | 0 | 0 | 0 | 0 | 4.8 | 0.7 | 10.6 |
| A save | 521.8 | 176.3 | 0 | 0 | 0 | 0 | 0 | 345.5 | 176.8 |

The save's rest is the wait for the writer's thread, which does not hold the
drawing thread. Everything else in the table holds it. (The resample no longer
does: "A resample, beside the window", below.)

**Shares**, arithmetic from the two tables. The first column adds the fifteen
wholes up (19,035 ms), and the masked Move, the merge and the resample are 73%
of that. The second is the mean of the fifteen rows' own shares, each row
weighing the same. Neither is how often a person does each.

| Cause | Of all the time | Mean of the rows |
|---|---:|---:|
| Visiting voxels | 83% | 56% |
| of that, voxels that came out unchanged, at most | 75% | 46% |
| Scanning, writing nothing | 5% | 11% |
| Meshing | 6% | 15% |
| of that, bricks that came out the same, at most | 5% | 11% |
| Copying | 2% | 9% |
| The rest | 3% | 9% |

"At most" since a voxel may have to be worked out to learn that it does not
change, and since a row's time is shared out as if each of its voxels or bricks
cost the same.

**What it says of issue 667's order.**

1. **Step 3 first, visiting, and the mask and the paint before the field.** Of
   15,822 ms of visiting, 5,582 are the mask's, 5,664 the paint's and 4,576 the
   field's. The field's door plans what to skip and runs across the cores.
   `edit_mask` and `edit_paint` run on one core. The first skips nothing in its
   box, and the second only the bricks and the voxels with no surface. The
   masked Move asks nearly the same of a voxel in field and mask. It goes over
   96M of the field, across all the cores, in 5 ns of the clock each, and 198M
   of the mask, on one core, in 26 (arithmetic, from the voxels by grid that
   the instrument prints under its table). Of
   the paint's, 3,706 ms are the merge's union, which is a loop of its own and
   wants a mend of its own, 738 the resample's, and about 1,200 `edit_paint`'s.
   The marks (issue 664) are the last part of this step: at most 865 ms of the
   whole table. (Done since: "An edit marks what it changed", below.)
2. **Step 4 next, long work off the drawing thread.** Seven operations hold it
   for over 100 ms in one message that is not copying: the merge, the resample,
   the revolve, the ball, the loop, the masked Move and the straight cut. The
   resample and the revolve run across the cores already, so step 3 may shorten
   them and is unlikely to bring them under a frame.
3. **Step 2 last, copies.** They are 438 ms of 19,035. Where they do matter is
   the save's press, which is 176 of its 177 ms, and an undo, 5 of 11 ms. Paint
   and mask as shared bricks (issue 661) is for those two and for memory. (Done
   since: "The mask and the paint shared between copies", below.)

**What was not expected.**

- **The mask is the masked Move:** 5,214 of 7,080 ms. The same drag with no
  mask is 1,282.
- **A merge is its paint:** 3,706 of 4,036 ms, on one core. For each voxel whose
  paint in the other body differs from what is there, it asks that body for
  material, which is up to 28 lookups of the field. How much of the time is
  those lookups was not split.
- **Carrying paint is about half of a Draw or a wide Smooth** on a painted body.
  The search for new surface (`carry_paint_onto_new_surface`) is on one core and
  is most of the scanning, and the paint visited is what it then writes through.
- **The mask card reads the whole mask at every move of a masked Move,** about
  590 ms of it (arithmetic: the scanning of the two Moves, one less the other).
  `Volume::mask_fill` says of itself that it cannot be afforded each frame. The
  revision that guards it changes at each move. (Done since: "No whole grid read
  at a move or a release", below.)
- **The end of a stroke reads the body's whole mask and paint** to fold bricks
  of one value, whatever the stroke touched: about 11 ms at each release here.
  (Done since, in the same section.)
- **A shape set down has the whole body meshed again while it is held, as a
  boolean's result, and again when it is baked:** 43,355 bricks marked on a body
  of 4,610, and 11,534 drawn differently. (The bake's marks are nearly all clears, and the
  body's own meshes are handed on to the result since: see the last two
  sections under issue 667.)
- **69 to 92 in a hundred of the bricks a brush, a cut or a set-down marks come
  out the same,** and it matters little to the time, since meshing one is quick.

**What is not counted.** A voxel that is read and not written is timed
(scanning) and not counted. The coarse preview of a shape being dragged, and
what is made of a shape or a map before it is joined, are timed in the rest and
their voxels are not counted. Copies made on the worker threads inside an edit
are in the bytes, and their time is in visiting. So is that of a brick of the
mask or the paint copied for undo inside an edit, on the drawing thread too:
about 22 ms of the masked Move and 6 of the largest Draw (measured by the
review of pull request 673, with plain timers). A boolean group's visiting is
charged to the field, though it folds paint too. Only the active layer's paint
is compared for what changed. What of a time is allocation or page faults was
not separated (scratch made anew for each piece of work would show there). The
upload and the drawing are not here at all: there is no renderer.

### A resample, beside the window (2026-12-23, issues 460 and 667)

The first of step 4 above (step 3 of issue 667 now). The resample is worked out
on a thread of its own from a copy of the document (`app/long_work.rs`), and a
frame puts it in place.
Nothing in it was made quicker. Measured by `what_the_operations_take`, one run
of each, release, the machine to itself, the same laptop. The tree before is
5e8e8725, so these are not the figures of the table above. The load was 7.63
just after the run before, and 7.69 just after the run with it.

| A resample to half the voxel, ms | Before | After |
|---|---:|---:|
| The whole, from the press to the frame that lands it | 3,099.1 | 2,965.4 |
| The longest message | 3,099.1 | 266.1 |

The other fourteen rows are within 3 in a hundred of what they were, or 5 ms.
The whole is not quicker: the next section has it from 2,687 to 3,319 ms from
run to run, with nothing of it changed. The longest message is what this is for.

**What the row says now.** It is the press, the wait for the worker, and one
frame. The parts are of the drawing thread alone, so the visiting, which is the
worker's now, is 0 in them, and the wait is in "the rest" (2,709.4). The counts
of `what_the_operations_count` are of every thread and still have it.

**What still holds the window.**

- **The frame that lands it, 266.1 ms:** 172.2 is meshing every brick of every
  body and 66.7 scanning. It was in the 3,099 before. Meshing on the worker, or
  over several frames, would take most of it, and is not done. (Done since: "A
  long work that stops, and lands in a frame", below.)
- **The copy at the press, 17.1 ms** of copying here, which is new. A probe of
  `Document::snapshot` on this model (taken out again; load 4.90) gave 15.3 to
  18.3 ms, and 0.66 to 0.77 for the field alone, whose bricks are shared. At
  half the voxel it gave 169.4 to 190.7 ms, and 4.3 to 4.45 for the field. So
  over 95 in a hundred of it is the mask and the paint, copied whole. (Shared
  since, and the copy is 0.8 ms: "The mask and the paint shared between copies",
  below.)

**Memory.** The old bodies and the new were both held before, a body at a time.
Now all the old ones are held until all the new are made, and the copied mask
and paint besides (shared since, so no longer). The ceiling is asked before it starts, as it was, and does
not count that copy.

**A pool of its own.** The review of pull request 678 found that a thread was
not enough: what the resample shares out went to the one pool of the process,
and what a stroke shares out was queued behind it, for 2,061.8 ms in one
message by its probe. The work now has a pool made for it, of as many threads
as the window's (`cores::pool_beside_the_window`). Measured by
`what_strokes_take_beside_long_work`: the model at twice the voxel of the table
above (1,154 dense bricks), six strokes of a 3 mm Draw begun right after the
press, 144 messages. Release, the machine to itself, one run of each, the first
with the work put back on the process's pool by hand and nothing else changed.
The load was 6.72 just after it and 7.69 just after the other.

| Beside the strokes, ms | All, one pool | All, its own | Longest, one pool | Longest, its own |
|---|---:|---:|---:|---:|
| Nothing | 98.4 | 99.3 | 3.3 | 3.2 |
| A resample to half the voxel | 3,091.6 | 646.9 | 1,939.6 | 45.1 |
| A Smooth of the whole body | 217.6 | 226.9 | 10.9 | 10.5 |

The resample was no slower for it, by the review's probe: 3,174 ms against
3,161. The strokes are still six times as long as with nothing beside them,
for the two pools share the same cores. A smaller pool would give the window
more and the resample less, and was not tried.

### A merge's paint and the paint carried, by bits (2026-12-23, issue 667)

The first two users of a brick read as rows of bits outside the brushes: the
questions are in `hani-core/src/volume/near.rs`, over the rows of
`volume/settled.rs`. **A merge's paint** asked, for each voxel whose paint in
the other body differs from what is there, whether that body has material
there: up to 28 lookups of the field, on one core. Now the other body says it a
brick at a time (in the band, and not solid throughout with all that is round
it), and the bricks are shared out among the cores. **Paint carried onto new
surface** asked of every voxel of the box whether it is in the band and was not
when the stroke began, by a lookup of each, and looked along the normal by
lookups too. Now a brick that the stroke has not changed, or that has no paint
in it or beside it, is passed over whole; the new voxels are a line's bits now
less its bits then; the 27 bricks a search can reach are looked up once; and
what is found is written into the box round it in each brick, where all of the
stamp's box was walked. The field, the paint, the undo record and the bricks
marked are to the bit what they were (`volume/near/tests.rs`).

Before is 3e22d03d and after is 8b6033d1, by the two instruments of the section
above, on the same machine and with it to themselves: one run before, and two
after. The load was 7.56 before the first, and 4.83 and 10.75 before the
others, from runs that had then ended. Times are in ms, of the thread that
draws, and after is given as the two runs.

| Operation | Whole, before | Whole, after | The paint, before | after | Scanning, before | after |
|---|---:|---:|---:|---:|---:|---:|
| Draw, 3 mm | 142.9 | 89.8, 88.6 | 19.2 | 4.9, 5.2 | 61.5 | 20.8, 21.2 |
| Draw, largest | 304.7 | 189.4, 179.1 | 52.9 | 10.1, 10.0 | 111.8 | 30.8, 31.2 |
| Smooth, largest | 273.3 | 163.3, 159.9 | 50.3 | 7.3, 7.3 | 91.0 | 22.9, 22.9 |
| A merge of two bodies | 3,664.5 | 404.1, 403.1 | 3,345.7 | 76.0, 75.4 | 37.2 | 37.1, 36.8 |

| Operation | Voxels visited, M, before | after | Copied, MB, before | after |
|---|---:|---:|---:|---:|
| Draw, 3 mm | 10.97 | 4.03 | 116.3 | 86.9 |
| Draw, largest | 33.90 | 14.05 | 389.4 | 303.2 |
| Smooth, largest | 32.62 | 13.17 | 389.3 | 298.5 |
| A merge of two bodies | 197.72 | 59.65 | 45.0 | 45.0 |

The voxels changed, the bricks marked, those drawn differently and the bytes
written are the same in every row, and the other eleven rows have every count
the same. Their times are within 5 in a hundred of the run before, but for the
resample: 3,086 ms before, and 3,319 and 2,884 after. It calls neither of the
two, and an earlier run had it at 2,687.

- **What the bits cost, and why none are kept.** By plain timers put in for one
  run: 3.1 ms of the 88 of a Draw at 3 mm, 4.9 of the 180 of the largest and
  4.7 of the 164 of the wide Smooth. That is all that keeping them beside each
  brick could save, less what every write would pay to keep them true. In the
  merge they are 700 ms of the workers' clocks added up, which is the most of
  its 75 ms.
- **What is left of a Draw at 3 mm:** the field 26 ms, meshing 21, the end of
  the stroke folding the whole body's paint and mask about 10, the carry's
  search 10 (the bits in it), copying 8, the carry's writing 5 and the rest 7.
- **The carry stays on one core.** Its search is 10 ms over the whole stroke,
  so there is little in it to share out.
- **Not done.** The carry still marks the whole of its box, as it did, though
  it writes far less. A merge's mask is 83 ms of the 403, on one core, and its
  meshing is 154. A split (`PaintField::adopt_rgba`) still asks for material a
  voxel at a time. Nothing here was run in a browser, where the one thread does
  the merge's bricks one after another: about 0.7 s of bits for this model, if
  its thread is as quick as one of these (arithmetic), where the loop before
  was 3.3 s on one thread here.

### The mask's and the paint's doors plan, and go across the cores (2026-12-23, issue 667)

The first part of step 3 above. An edit of the mask now plans what it visits
as an edit of the field does: a brick it cannot change is not opened, and the
rest are written across the cores when there are enough voxels to pay for it.
The paint's strokes went across the cores already, by a way of their own; a
Move's paint, and any edit of a box of it, did not. The three grids share one plan
(`volume/plan.rs`), and the mask and the paint one way across the cores
(`volume/side_write.rs`). A Move tells each door what it cannot change
(`LockedFills` in `brush/move_stroke.rs`): what lies outside every falloff, a
brick wholly protected, and a brick of one value where all the warp can read is
that value. An edit of the mask marks the bricks that changed and those whose
mesh reads them, no longer its whole box. What each operation leaves is the same
to the bit, which property tests hold against the same edit over every voxel.

One thing is not the same, and was changed on purpose: a stroke of the mask has
one op, taken at its press. A brick that already holds what a stamp lays is
passed over with nothing noted of it, which is right only for a stroke that goes
one way. While the keys could turn a stroke in the middle it left steps of up to
255 as it was, and with that brick passed over it left more of them.

**Before and after**, on the profile's model, in ms of the thread that draws:
release, the machine to itself (Intel i7-10850H, 12 threads, no renderer), one
run each. Before is the head of pull request 673, 3e22d03d, and after is
ab260dd7. Neither has the mesher's kept scratch (671). The load was 9.17 at the
end of the first and 6.68 at the end of the second.

| Operation | Whole, before | Whole, after | The mask, before | after | The paint, before | after |
|---|---:|---:|---:|---:|---:|---:|
| Draw, 3 mm | 142.5 | 128.0 | 0 | 0 | 19.0 | 6.9 |
| Draw, largest | 303.1 | 250.0 | 0 | 0 | 55.1 | 10.5 |
| Smooth, largest | 273.1 | 220.3 | 0 | 0 | 50.2 | 9.7 |
| Move, largest, over a mask | 6,893.9 | 1,651.2 | 5,070.0 | 341.1 | 509.4 | 50.0 |
| Move, largest, no mask | 1,272.6 | 887.9 | 0 | 0 | 552.9 | 78.9 |
| Paint, 3 mm | 57.7 | 57.6 | 0 | 0 | 23.5 | 24.0 |
| A ball set down, 240 px | 1,179.8 | 1,150.1 | 0 | 0 | 0 | 0 |
| A map set down, at its largest | 216.4 | 220.5 | 0 | 0 | 0 | 0 |
| A straight cut | 124.2 | 121.7 | 0 | 0 | 0 | 0 |
| A drawn cut, a loop | 164.0 | 162.3 | 0 | 0 | 0 | 0 |
| A revolve | 191.5 | 186.9 | 0 | 0 | 0 | 0 |
| A merge of two bodies | 3,910.6 | 3,939.3 | 83.1 | 83.0 | 3,587.4 | 3,611.0 |
| A resample to half the voxel | 2,719.9 | 2,634.2 | 266.2 | 270.4 | 706.8 | 713.2 |
| An undo of the wide Smooth | 10.3 | 10.4 | 0 | 0 | 0 | 0 |
| A save | 523.0 | 529.9 | 0 | 0 | 0 | 0 |

The longest message of the masked Move went from 304.7 to 86.3 ms. The rows
below the first six do not go through these doors, and differ by 4 in a hundred
at most, either way, which is what two runs differ by. The merge's and the
resample's paint are loops of their own, which this did not touch.

**Counts**, of the rows that changed; the other nine are the same before and
after, and so are the voxels changed and the bricks drawn differently in all
fifteen. MB is a million bytes.

| Operation | Visited, M, before | after | Marked, before | after | Copied, MB, before | after |
|---|---:|---:|---:|---:|---:|---:|
| Draw, 3 mm | 10.97 | 10.97 | 928 | 829 | 116.3 | 86.9 |
| Draw, largest | 33.90 | 33.90 | 3,536 | 1,664 | 389.4 | 303.2 |
| Smooth, largest | 32.62 | 32.62 | 3,536 | 1,497 | 389.3 | 298.5 |
| Move, largest, over a mask | 362.71 | 188.36 | 10,472 | 7,352 | 628.9 | 338.5 |
| Move, largest, no mask | 193.15 | 174.37 | 10,752 | 7,389 | 285.4 | 111.5 |
| Paint, 3 mm | 11.19 | 11.19 | 772 | 772 | 51.6 | 5.0 |

Of the masked Move, the mask's voxels went from 197.8 M to 62.2 M. The copies
fell because a brick of paint or mask is copied for undo when its first voxel
changes and not when it is opened.

**A small stamp**, in ms a stamp (`what_a_stamp_of_the_mask_costs`,
`what_a_stamp_of_paint_costs`, the same machine and rules). The mask's are one
run each. The paint's are the middle of six runs of each tree, taken by turns.

| Stamp | Before | After |
|---|---:|---:|
| Mask, 3 mm at 0.25 mm: raise, blur, lower | 0.410, 0.212, 0.350 | 0.150, 0.177, 0.147 |
| Mask, 10 mm at 0.25 mm | 11.970, 8.002, 12.045 | 1.920, 2.898, 1.784 |
| Mask, 5 mm at 0.1 mm | 23.274, 14.111, 23.333 | 3.099, 4.970, 3.046 |
| Paint, 3 mm at 0.25 mm: loaded, sponge, varnish | 0.14, 0.63, 0.11 | 0.14, 0.55, 0.12 |

`what_a_stroke_costs` shows no difference it can be held to. The merged tree
(9820f92d) and main (c65d7de6) by turns, two runs each, the machine to itself,
load 8 to 13 at the start of a run, whole strokes in ms on the large model:

| Stroke | Main | This |
|---|---:|---:|
| Draw, 3 mm | 402.7, 344.2 | 330.3, 323.1 |
| Smooth, 3 mm | 350.2, 344.5 | 365.6, 336.6 |
| Draw, 8 mm | 652.3, 696.6 | 547.5, 649.2 |
| Smooth, 8 mm | 598.8, 639.1 | 597.0, 624.2 |
| Draw over a partial mask, 8 mm | 825.3, 846.1 | 827.2, 828.0 |

Two runs of one tree differ by up to 31 in a hundred in a row, and the means of
the two trees by less than 13, either way, over the twenty rows. One run each
before the merge had the 8 mm Draw 4 in a hundred slower, and the 3 mm Draw and
Smooth about a fifth quicker. Neither is more than that spread.

**When the cores pay.** Each grid has a threshold of its own, in voxels visited:
65,536 for the field, as it was, 8,192 for the mask and 2,048 for the paint
(`GridBrick::ACROSS_FROM`). Microseconds a stamp with the real brushes, one core
and then across, stamps back to back (`what_a_stamp_across_the_cores_costs`,
two rounds, given as a range where they differ):

| Radius, voxels | Mask, raise | Paint, loaded | Paint, sponge |
|---:|---:|---:|---:|
| 4 | 28 / 88 | 45 / 43 | 178 / 101 |
| 6 | 50 to 60 / 57 | 93 to 96 / 54 | 406 / 174 |
| 8 | 117 / 132 to 158 | 152 to 157 / 72 to 75 | 706 / 266 to 274 |
| 12 | 338 to 342 / 222 to 227 | 327 to 330 / 133 to 140 | 1,575 / 500 to 694 |
| 20 | 1,420 / 430 to 435 | 905 / 331 to 349 | |

With 3 ms between stamps the workers are asleep and the first of them costs
more: a loaded stamp of paint of 4 voxels of radius loses (about 240 to 373), and
one of 12 gains (1,405 to between 245 and 819).

**Tried and dropped.** One threshold for all three grids, the field's. It was
right by a made-up edit, a distance and a cast, and wrong by the brushes, which
cost more a voxel: a 3 mm stamp of paint, which had always gone across the cores,
went from 0.12 to 0.34 ms and a sponge's from 0.62 to 1.59.

**With the section above.** The two were built side by side, and the tables here
are of this one alone. Together, the merged tree with the kept scratch of 671 as
well, two runs with the load between 5.60 and 7.03 at their ends, in ms: Draw at 3 mm
81.8 and 83.7, the largest 169.4 and 169.1, the wide Smooth 153.4 and 152.3, the
Move over a mask 1,656.6 and 1,644.6, with none 864.1 and 883.0, Paint 54.8 and
54.4, the merge 405.2 and 404.2, the resample 3,035.0 and 3,082.6. The paint
carried is now one edit a layer, with a visit for each brick, and so goes across
the cores when there is enough of it. The voxels visited and the bytes copied are,
for each row, the lower of the two tables'. The bricks marked by a Draw and a
Smooth are 928, 3,536 and 3,536 again and not the 829, 1,664 and 1,497 above: the
carry marks the whole of its box.

**Not done.** The resample, the end of a stroke's reading of the whole mask and
paint, and the mask card's fill, which is most of the 592 ms of scanning that the
masked Move still pays.

### A field made anew, only where it has surface in it (2026-12-23, issue 667)

A resample, a turn and a scale make each new brick from a box of the old field.
One whose box touched any detailed brick was worked out whole, 32,768 blends of
eight voxels, though most of them had no surface in them. All go through
`hani-core/src/rebuild.rs` now, and a shift by part of a brick and a deform ask
the same question.

**Counted first**, on the ball the application opens with (30 mm in radius, 0.125
mm a voxel, 1,154 dense bricks). "All one end" is that every old voxel the new
brick is read from holds the same end of the band.

| Made anew | Bricks worked out | Came to one value | Read from all one end | Kept in detail | Of the kept, voxels at an end |
|---|---:|---:|---:|---:|---:|
| To half the voxel | 13,518 | 8,908 | 8,134 | 4,610 | 88.5% |
| To nine tenths | 2,602 | 1,127 | 1,109 | 1,475 | 88.6% |
| To 1.11 times | 1,882 | 0 | 914 | 1,882 | 0% |
| To twice | 320 | 0 | 12 | 320 | 0% |
| Turned 30 degrees about Y | 2,121 | 954 | 674 | 1,167 | 86.7% |
| Turned 30 degrees about (1, 2, 3) | 2,670 | 1,489 | 1,007 | 1,181 | 86.0% |
| Scaled by 1.5 | 6,317 | 3,699 | 3,480 | 2,618 | 88.6% |

**What was done**, in three parts. (1) A brick read from all one end is answered
from the old field's rows of bits, before anything is copied. (2) In a brick
that is not, the same is asked of boxes of 16, 8 and 4 voxels a side, and one
that is all one end is filled. (3) Where the map takes each axis to itself, as a
change of voxel size does, the blend is made a row and a plane at a time and
each is used for every new voxel between the same ones. A resample has (1) and
(3), a turn and a scale (1) and (2), a deform (2) with boxes of 8, and a shift
(1), its voxels copied a row at a time.

**The field alone**, by the example `rebuild_costs`: release, 12 threads of an
i7-10850H, the machine to itself, least and median of seven runs (five for the
twist) in ms, and the processor's ms a run over all threads. Before is c65d7de6.
The load was 10.5 before the first and 7.7 before the second, left by runs that
had ended. The bricks kept and the sum of every bit are the same in every row.

| Row | Before | Processor | After | Processor |
|---|---:|---:|---:|---:|
| To half the voxel | 1,450.2 / 1,459.6 | 17,136 | 64.3 / 65.7 | 694 |
| To nine tenths | 278.2 / 291.3 | 3,383 | 27.1 / 27.7 | 301 |
| To twice | 41.9 / 43.3 | 474 | 25.2 / 26.3 | 289 |
| Turned 30 degrees about (1, 2, 3) | 449.2 / 522.4 | 5,693 | 88.0 / 96.1 | 984 |
| Scaled by 1.5 | 1,038.2 / 1,182.1 | 13,533 | 149.5 / 155.1 | 1,780 |
| Shifted by (5, 3, 7) voxels | 62.7 / 68.0 | 777 | 19.9 / 20.3 | 221 |
| Twisted 90 degrees | 1,231.2 / 1,298.8 | 15,226 | 598.4 / 612.5 | 7,114 |

On one thread, as in a browser (two runs each; not run in a browser): to half
the voxel 9,705 ms before and 307 after, and the turn 2,820 and 582 (the least
of each).

**Which part gave what**, five runs of each, the least in ms:

| Parts | To half | To nine tenths | To twice | Turned | Scaled by 1.5 |
|---|---:|---:|---:|---:|---:|
| None | 1,472.5 | 297.8 | 43.9 | 541.9 | 1,114.6 |
| 1 | 591.7 | 172.3 | 54.3 | 300.3 | 454.2 |
| 1 and 2, down to boxes of 4 | 215.2 | 55.3 | 30.6 | 89.8 | 153.0 |
| 1 and 2, down to boxes of 8 | 249.6 | 65.2 | 29.9 | 100.1 | 177.5 |
| 3 | 123.5 | 40.1 | 26.1 | | |
| 1 and 3 | 62.0 | 27.7 | 26.0 | | |

Rows are the most of a resample's gain, and the question asked of the brick
halves what they leave. With rows, asking of smaller boxes too was not tried.

**The whole resample**, by the two instruments of the operations, while it
still held the window (c65d7de6 and f93164f7): the counts once each, the times
twice each, one straight after the other. The load
was 7.57 and 5.53 before the runs after the change, and 8.84 and 8.83 before the
runs before it.

| A resample to half the voxel | Before | After |
|---|---:|---:|
| Whole, ms | 3,309.7, 3,210.7 | 1,272.1, 1,260.6 |
| The field | 1,869.0, 1,895.8 | 60.2, 60.7 |
| The mask | 281.8, 267.5 | 273.8, 272.4 |
| The paint | 890.3, 778.3 | 727.3, 716.4 |
| Scanning | 66.8, 66.3 | 51.5, 51.2 |
| Meshing | 173.0, 173.3 | 134.9, 135.6 |
| Voxels visited, M | 942.21 | 675.68 |
| of them, the field's | 442.96 | 176.42 |
| Copied, MB | 370.9 | 147.7 |

The voxels changed, the bricks marked and drawn differently and the bytes
written are the same, and the other fourteen operations have every count the
same. The scanning and the meshing were not touched; that they came out lower,
and the paint too, is the state of the machine and not this work.

**Beside the window**, with the two sections before this one in it, which is
what a user has. Before is 5a36a2c5's `hani-core/src` in the tree of after,
8235f568: two runs of each by `what_the_operations_take`, release, the machine
to itself, the same laptop. The load was 6.29 before the first run and 9.36 after
the second without the change, and 5.77 and 6.42 with it.

| A resample to half the voxel, ms | Before | After |
|---|---:|---:|
| The whole, from the press to the frame that lands it | 3,177.6, 3,331.7 | 1,109.6, 1,110.5 |
| The longest message, which is that frame | 272.6, 264.1 | 206.3, 207.4 |
| of it, meshing | 177.8, 170.1 | 132.1, 132.6 |
| of it, scanning | 67.2, 66.7 | 50.7, 50.8 |
| The copy at the press | 17.2, 17.4 | 17.1, 17.3 |

Nothing of the frame was changed, and why its meshing and scanning are a
quarter less again is not known. Of the other rows only a Move with no mask is
out of what two runs differ by, 968.9 and 865.2 before and 710.9 and 705.3
after. What it calls was only moved, a blend and a row's bits given names of
their own, and that is not explained either.

**What the status line counts by.** By throwaway timers round the three parts
in three runs of the same resample (load 3.51 to 8.67 at their ends), 1,154 full
bricks of field took 59 to 65 ms, 366 of mask 129 to 138 and 1,154 of paint 686
to 700: about 52, 360 and 600 microseconds a brick, so a brick was counted as 1, 7
and 11 (`resample.rs`) until the section after this one. They are of that body: a throwaway probe of the core
alone, on a 60 mm ball whose paint changes every eight voxels, had 60, 301 and
314 (medians of five, load 6.60 after). The same ball at 0.0625 mm took 147 ms to
twice the voxel, the field 93 of them, so the weights are those of *finer*. All
three are told a brick at a time.

- **Not done here.** The mask and the paint of a resample are about 830 of the
  1,110 ms left, in loops of their own: the next section. A quarter turn
  (`rotate.rs`) moves whole bricks and blends nothing, so there was nothing to
  skip.
- **Coarser, a solid brick is stored in detail.** To 1.11 times the voxel, 914
  of 1,882 bricks kept are 32,768 copies of one value, -2.7, for the end of the
  old band rescaled is not the end of the new. That is what it was and is left
  as it was. (Mended since: "A body made coarser", below.)

### A mask and a paint made anew, only where they differ (2026-12-24, issue 667)

What the section before left: a mask and a paint take the nearest old voxel for
each new one and blend nothing, and a resample, a shift, a turn, a scale, a
quarter turn and a deform each did it a voxel at a time, once for the mask and
once for the paint. There is one gather for both now, and for all six,
`hani-core/src/rebuild/sides.rs`.

**Where the time went**, by a throwaway probe of the parts on one thread, to half
the voxel, on the painted and half masked ball of `rebuild_costs` (30 mm in
radius, 0.125 mm a voxel):

| | Mask | Paint |
|---|---:|---:|
| New bricks asked of | 13,155 | 13,518 |
| Answered by the old bricks | 9,137 | 2,593 |
| Worked out | 4,018 | 10,925 |
| of them, came to nothing | 832 | 5,775 |
| of them, came to one value | 769 | 0 |
| Of the voxels of the rest, nothing | 28% | 79% |
| Finding the bricks to ask of, ms | 1.5 | 2.3 |
| Working out where the voxels come from, and reading them, ms | 638 | 1,767 |
| Looking for one value at the end, ms | 16.5 | 54.1 |
| Storing, ms | 3.1 | 32.0 |

So it was the loops' own arithmetic, a library call of `round` three times a
voxel, and of the causes the operations share, visiting voxels that do not
change.

**What was done.** (1) `region::nearest` rounds as `round` does with no call, the
same for every `f32` there is. (2) A new brick read from a box of one value is
answered before it is opened: the bits of 676 say this of a field's bricks, and a
mask and a paint keep none, so a box no larger than a brick is looked through.
(3) A resample and a shift take each axis to itself, so where a row comes from is
worked out once a brick, and what comes from one old brick is copied after one
look for it. (4) A turn and a scale ask again of halves of the brick, by the
walk the field has. (5) A quarter turn's mask and paint run across the cores.
A deform has (1) and no more.

**Every row of `rebuild_costs`** on that body and on one of 3 mm: release, 12
threads of an i7-10850H and then one, the machine to itself, medians in ms of the
engine's whole operation, the field with it. For the turns, the scale and the
twist that is `Volume`'s part alone: letting go of the gizmo also puts the
distances back (`redistance.rs`) and meshes. On a painted, half masked ball of
30 mm (release, 12 threads, the machine to itself, load 5.8 to 8.0, middle of
three) a turn of 30 degrees was 828, 1,876 and 34 ms in those three parts and is
208, 1,862 and 34; a scale by 1.5 was 2,068, 402 and 78 and is 414, 426 and 78.
So after a turn it is the distances that are left (the next section). The load was 7.86, 8.08 and 1.40 at the
start, between and at the end of the runs before, and 6.14, 6.78 and 1.55 of
those after. The bricks and the sum of every bit are the same in every row. The
quarter turn was put in the example after the first runs: its before is of the
commit that made the two loops one, the load 4.63 at the start.

| Row | Before | After | Before, one thread | After, one thread |
|---|---:|---:|---:|---:|
| To half the voxel | 544.7 | 119.0 | 2,740.5 | 540.3 |
| To nine tenths | 184.3 | 47.7 | 824.6 | 206.0 |
| To twice | 45.5 | 31.2 | 159.6 | 99.6 |
| A quarter turn | 185.5 | 41.4 | 231.8 | 232.6 |
| Turned 30 degrees | 881.8 | 185.2 | 4,887.4 | 1,367.5 |
| Scaled by 1.5 | 2,119.3 | 369.3 | 12,402.7 | 2,478.2 |
| Shifted | 79.0 | 38.4 | 415.1 | 134.1 |
| Twisted 90 degrees | 1,006.8 | 778.7 | 5,697.6 | 5,654.8 |
| 3 mm, to half the voxel | 6.0 | 1.4 | 25.8 | 5.1 |
| 3 mm, to nine tenths | 5.5 | 0.5 | 19.3 | 1.5 |
| 3 mm, to twice | 1.8 | 0.9 | 4.5 | 2.7 |
| 3 mm, a quarter turn | 2.0 | 0.7 | 1.9 | 2.1 |
| 3 mm, turned 30 degrees | 17.8 | 3.7 | 100.0 | 16.7 |
| 3 mm, scaled by 1.5 | 20.4 | 6.5 | 114.5 | 34.5 |
| 3 mm, shifted | 1.6 | 0.4 | 5.2 | 1.3 |

**A real painted sculpt**, by the same probe, in the tests' release build, so not
to be set beside the table above: 0.25 mm a voxel, 335 full bricks of field, six
layers with 1,363 full bricks of paint between them, and no mask. Medians of five
in ms, 12 threads; the load was 6.82 at the start before and 7.04 after.

| Row | Whole, before | Its paint | Whole, after | Its paint |
|---|---:|---:|---:|---:|
| To half the voxel | 870.0 | 1,047.4 | 135.8 | 59.4 |
| To nine tenths | 332.9 | 301.4 | 59.3 | 23.3 |
| To twice | 65.2 | 27.8 | 41.6 | 4.5 |
| Turned 30 degrees | 576.2 | 523.7 | 146.5 | 91.5 |
| Scaled by 1.5 | 1,271.4 | 1,177.3 | 266.1 | 186.4 |
| Shifted | 93.6 | 61.2 | 55.9 | 21.4 |

The whole and its paint are timed apart, which is how the first row has a part
larger than its whole: that row is noisy. On one thread it is 4,968.5 before and
407.7 after, its paint 4,862.6 and 215.7. Its paint came out as the ball's did:
of the 2,501 bricks of its largest layer that were worked out 1,006 were nothing,
and 72 in 100 of the voxels of the rest.

**In the application**, *finer* on the large painted, masked body, two runs each,
the load 5.45, 2.94 and 2.34 at the start, between and at the end of those after:

| A resample to half the voxel | Before | After |
|---|---:|---:|
| The whole, from the press to the frame that lands it, ms | 1,109.6, 1,110.5 | 349.2, 344.2 |
| The longest message, which is that frame, ms | 206.3, 207.4 | 218.4, 209.4 |
| Voxels visited, M | 675.68 | 431.78 |
| of them, the mask's | 141.26 | 86.61 |
| of them, the paint's | 357.99 | 168.76 |

The frame was not touched. The counts are taken with a line out of the
instrument that threw away what a worker counted while the meshes were looked at;
with it in, the mask read nought.

**What the status line counts by.** By throwaway timers in the same two runs, 1,154
full bricks of field took 61 and 65 ms, 366 of mask 13.4 and 13.4, and 1,154 of
paint 37.9 and 38.2: about 54, 37 and 33 microseconds a brick, so a brick is
counted as 3, 2 and 2.

- **Not done.** A deform's mask and paint are still read a voxel at a time, and
  where each voxel comes from is worked out again for every layer: a twist is no
  quicker on one thread.
- **Paint that no surface is near** is carried as it was.

### The distances put back, across the cores and only where they move (2026-12-24, issue 687)

What the section before left: letting go of a turned model held the window for
about two seconds, and 1.8 of them were `Volume::redistance`
(`hani-core/src/redistance.rs`), which a turn, an uneven scale, the deforms and
the form tools all end in.

**Where the time went.** On a bare 30 mm ball at 0.125 mm a voxel, turned by 30
degrees, one thread, of 5,673 ms: 157 asked whether the pass was needed, 244
seeded the voxels beside the surface, 5,134 swept, and 139 asked for the figure
afterwards. With 12 threads only the sweeps got quicker, to about 1,010 ms: the
other three ran on one core. And the sweeps went to every voxel of every brick
taken, eight times a solve, though a voxel can move only when one of its six
neighbours has. Of the causes the operations share that is visiting voxels that
do not change, and work left on one core.

**What was done.** (1) The question before runs across the cores and stops at its
first yes. (2) The seeds are made across the cores. (3) A brick keeps a bit for
each voxel that has a neighbour lowered since it was last worked out, and a sweep
goes only to those, in the order it always had. (4) A brick is solved again only
if a neighbour handed it a value that marks something. (5) The figure after is
worked out only where it is read: `Volume::gradient_drift`, asked for by the
benches and the tests.

**The field is the same to the bit.** A voxel's new value is worked out from its
six neighbours and nothing else, so one whose neighbours have not moved would be
given what it has. The sums of every bit are the same in all ten rows below, and
the tests hold the pass to the old one, kept plain in `redistance/plain.rs`, on
one thread and on four. The one exception is a sign: a value so small that its
seed rounds to nought may keep the other sign of nought, and no way to such a
value from the application was found. On a ball of 14,892 voxels in the band, a
solve went to 42,603, counted.

**The pass alone**, by the rows "distances after" of `rebuild_costs`: bare ball,
release, an i7-10850H, the machine to itself, medians in ms, of three runs before
and seven after on 12 threads and of one on one thread. The load was 4.90 at the
start and 11.26 at the end of those before, and 13.48 at the end of those after;
on one thread 10.60 and 1.71 before, and 7.04 at the end after.

| After | Before | After | Before, one thread | After, one thread |
|---|---:|---:|---:|---:|
| A turn of 30 degrees | 1,645.2 | 134.4 | 5,673.3 | 587.1 |
| A scale by 1.5 | 373.8 | 30.8 | 376.3 | 170.5 |
| An uneven scale | 1,295.7 | 98.0 | 4,050.1 | 433.7 |
| A twist of 90 degrees | 1,944.9 | 134.5 | 6,206.1 | 583.4 |
| An inflate by 0.5 mm | 1,967.2 | 143.8 | 6,094.8 | 607.9 |
| 3 mm, a turn | 27.2 | 5.6 | 25.5 | 5.0 |
| 3 mm, a scale | 3.6 | 0.5 | 3.6 | 1.9 |
| 3 mm, an uneven scale | 25.8 | 4.5 | 24.5 | 4.1 |
| 3 mm, a twist | 26.8 | 5.5 | 26.6 | 4.2 |
| 3 mm, an inflate | 30.5 | 7.0 | 26.9 | 4.9 |

A scale up by half does not drift past the tolerance, so what is timed there is
the question. A smaller one can: see below.

**All three parts of letting go**, on the painted, half masked ball: made anew,
the distances put back, and the mesh, in ms, medians of five by a throwaway probe,
the machine to itself. The load at the end was 5.54 before and 8.09 after on 12
threads, and 1.05 and 1.72 on one.

| | Before | After | Before, one thread | After, one thread |
|---|---:|---:|---:|---:|
| A turn | 192 / 1,801 / 34 | 191 / 112 / 34 | 1,365 / 6,209 / 225 | 1,399 / 592 / 230 |
| A scale by 1.5 | 409 / 414 / 76 | 490 / 33 / 102 | 2,849 / 388 / 536 | 2,907 / 170 / 524 |
| An uneven scale | 121 / 1,273 / 26 | 144 / 104 / 31 | 807 / 4,198 / 165 | 827 / 432 / 170 |
| A twist | 1,013 / 1,792 / 33 | 1,009 / 131 / 39 | 5,639 / 5,702 / 220 | 5,612 / 580 / 227 |
| An inflate, its pyramid too | 2,849 / 1,909 / 35 | 1,758 / 143 / 44 | 10,977 / 5,874 / 232 | 8,050 / 604 / 234 |
| 3 mm, a turn | 3.6 / 30.2 / 0.6 | 4.5 / 5.7 / 0.7 | 17.6 / 29.7 / 2.0 | 18.0 / 4.9 / 1.9 |

The first and third parts of the turn, the scales and the twist were not touched:
where they differ is the machine. The pyramid of a form tool runs the pass itself,
which is why the first part of an inflate is quicker.

**Is the pass needed after a turn?** It is not left out. What was measured, by a
throwaway probe, on a ball whose true distance is known:

- The pass runs in full after every turn without a scale, and after a move by
  part of a voxel: the drift is 0.98 after one degree, 0.91 after thirty and 0.77
  after the move, against a tolerance of 0.1.
- An even scale runs it from 0.3 to 1.1 (a drift of 0.103 to 0.977) and not from
  1.37 to 5 (0.001 to 0.015), and a turn baked together with a scale by 2 does not
  run it (0.005). Measured by the reviewer's probe on balls of 3 mm at 0.125 mm
  and of 5 mm at 0.2 mm.
- The drift is at the band's edge, where the read blends true distances with the
  flat value past it. After 30 degrees no voxel within 1.75 of the surface is past
  the tolerance, and 1,006 of 364,864 are between 1.75 and 2; from 2.25 to 2.5 it
  is 345,217 of 392,645. The normal is off by 0.05 of a degree at most within one
  voxel of the surface, and by up to 20 at the edge.
- One turn leaves the surface where it would be either way: the worst voxel beside
  it is off by 0.0019 of a voxel without the pass and 0.0022 with it.
- Turned again and again without it the fault creeps in. After twelve turns of the
  3 mm ball nearly every voxel from 1.25 to 2.75 is past the tolerance and some
  from 0.75, with normals off by up to 4.9 degrees there and 41 at the edge; with
  the pass the worst is 1.04. The surface itself is off by 0.098 of a voxel at worst
  without and 0.099 with.

So the mesh of one turn would not show it, and what reads further out, or is made
from the body again, would.

- **Not done.** All of it is still on the drawing thread. What is left of a twist
  is the making anew, a second on this body.

### No whole grid read at a move or a release (2026-12-25, issue 667)

Three things read every voxel of a grid for a small answer: the per cent on the
mask card, at each move that changes the mask; the fold at a release, over the
whole mask and each layer of paint; and the model's lowest point, at a release
while overhangs are shown, which no ticket had. The doors that write a mask or a
layer now note which bricks they wrote (`volume/kept.rs`). The card adds up only
those and what is kept of the rest, and a release folds only those.
`surface_bounds`, and the lowest point through it, reads bricks from the outside
in and stops at the first layer with surface in it.

Release, a cloud container of four processors (Intel Xeon, 2.1 GHz), before
(473a635f) and after by turns.

**The common operations**, by `what_the_operations_take`, three runs of each,
medians in ms, load 1.4 to 3.1:

| Operation | Whole, before | After | Scanning, before | After |
|---|---:|---:|---:|---:|
| Draw, 3 mm | 124.4 | 92.3 | 34.1 | 11.9 |
| Draw, largest | 236.1 | 202.6 | 46.6 | 23.4 |
| Smooth, largest | 193.0 | 174.1 | 37.1 | 15.5 |
| Move, largest, over a mask | 2,394.1 | 1,669.7 | 684.5 | 11.4 |
| Move, largest, no mask | 1,143.5 | 1,125.0 | 17.6 | 0.4 |
| Paint, 3 mm | 91.9 | 68.9 | 20.6 | 0.2 |
| A ball set down, 240 px | 1,470.4 | 1,401.8 | 64.2 | 0.0 |
| A map set down, at its largest | 366.4 | 315.8 | 20.8 | 0.0 |
| A straight cut | 194.2 | 157.4 | 19.9 | 0.0 |
| A drawn cut, a loop | 290.0 | 292.3 | 20.9 | 0.0 |
| A revolve | 261.6 | 258.9 | 0.0 | 0.0 |
| A merge of two bodies | 610.7 | 585.1 | 48.2 | 23.2 |
| A resample to half the voxel | 597.0 | 514.0 | 57.2 | 0.1 |
| An undo of the wide Smooth | 15.5 | 16.5 | 0.0 | 0.0 |
| A save | 814.2 | 829.2 | 0.0 | 0.0 |

The last two do not reach what changed, and their runs overlap (15 to 18 and 15
to 17; 787 to 836 and 794 to 836). So do the loop's. The scanning a Draw and a
Smooth still have is the search for new surface to carry paint on to.

**Each by itself**, by a probe that is not kept: a ball painted all over and half
masked. The large one is 60 mm across at 0.0625 mm, three runs, load 1.3 to 2.1.
The small one is 20 mm across at 0.5 mm, eight dense bricks, 33 runs, load 2.1 to
3.9. Medians, in microseconds. A stroke is eight stamps and its release.

| | Large, before | After | Small, before | After |
|---|---:|---:|---:|---:|
| `mask_fill` | 33,421 | 33 | 90 | 0.1 |
| A stroke that does nothing | 16,846 | 0.1 | 9 | 0.1 |
| `lowest_point` | 27,867 | 966 | 83 | 44 |
| `surface_bounds` | 24,695 | 907 | 55 | 36 |
| A mask stroke, radius 3 voxels | 15,835 | 33 | 54 | 43 |
| Radius 12 | 15,280 | 841 | 819 | 808 |
| Radius 48 | 24,271 | 7,375 | 7,683 | 8,030 |
| Radius 160 | 231,219 | 211,018 | 215,970 | 216,745 |
| A paint stroke, radius 3 voxels | 14,897 | 66 | 16 | 0.6 |
| Radius 12 | 17,193 | 720 | 30 | 1.1 |
| Radius 48 | 21,173 | 3,781 | 1,148 | 1,105 |
| Radius 160 | 46,434 | 27,362 | 2,952 | 2,276 |

(The small columns are the medians of the last 24 of those runs.) On the small
body the wide mask strokes are level: run against the one beside it, after is
0.998, 1.007 and 1.012 of before for radius 12, 48 and 160, and is the slower in
16, 18 and 21 of the 33.

**The first try was slower there.** It added a brick up at each write of it, and
a mask stroke of 12 voxels on the small body took 1,037 us for 898. A write now
only notes its brick, and what it adds up to is read when it is asked.

**Nothing else changed.** 150 random plans, 731 steps of edits, strokes, undos,
filters, inversions, copies, turns, resamples and files, gave the same project
file, statistics, bounds and undo bytes before and after.

Not done: `stats` and `world_bounds` still go over the list of bricks, without
reading a voxel (0.16 and 0.07 ms on the large body); and what a person's one
action reads whole, a merge or a filter, is as it was.

### The mask and the paint shared between copies (2026-12-24, issue 661)

A copy of a body shared the field's dense bricks (issue 649) and had the mask's
and the paint's copied whole. All three are the same `brick::Voxels` now, shared
until one holder writes. The marks a stroke leaves, a duplicate, a save and the
work beside the window all copy a body, so all of them have it.

Release, 12 threads of an i7-10850H, the machine to itself. Before is the engine
of f47ca806 with the instruments of this change, one straight after the other.
Each cell of the first two tables is the least and the median, in ms.

**A copy of a body**, by the example `copy_costs`, on the ball the application
opens with, masked and painted all over. 41 runs at 0.25 mm a voxel (load 2.5 to
9.9), and five at 0.0625 mm, with a second's rest before each (load 2.6 and 2.8 at the
ends of the two).
"Written" is every dense brick of it given one new voxel.

| | 0.25 mm, before | After | 0.0625 mm, before | After |
|---|---:|---:|---:|---:|
| Duplicated | 20.3 / 20.4 | 0.10 / 0.10 | 429 / 430 | 10.2 / 10.4 |
| The copy dropped | 2.8 / 2.9 | 0.01 / 0.01 | 60.8 / 61.7 | 1.1 / 2.3 |
| Mask written, nobody else holding it | 10.8 / 11.1 | 6.0 / 6.9 | 533 / 545 | 376 / 385 |
| Mask written on a copy | 11.1 / 11.3 | 7.2 / 7.4 | 543 / 546 | 428 / 429 |
| Paint written, nobody else holding it | 3.6 / 3.8 | 2.9 / 3.1 | 62.4 / 64.2 | 51.0 / 54.2 |
| Paint written on a copy | 3.8 / 3.9 | 5.0 / 5.1 | 64.4 / 65.0 | 79.8 / 84.2 |
| An edit of the whole that changes nothing | 5.7 / 5.9 | 4.5 / 5.3 | 164 / 172 | 167 / 168 |

**The cost of a shared brick has moved to its first write.** It is the row of
the paint written on a copy: 15 to 19 ms more for the whole of it at the fine
voxel, where the copy itself is 420 less.

**Strokes**, a ring of 48 stamps on the same ball. "On a copy" has the body it
was copied from still there, as a stroke right after a press of Save does. Load
7.5 falling to 3.8 before, and to 2.5 after.

| 0.0625 mm | Own body, before | After | On a copy, before | After |
|---|---:|---:|---:|---:|
| Draw, 3 mm | 132 / 147 | 144 / 146 | 131 / 136 | 135 / 136 |
| Draw, 10 mm | 1,710 / 1,716 | 1,703 / 1,713 | 1,694 / 1,708 | 1,707 / 1,716 |
| Mask, 3 mm | 157 / 160 | 147 / 152 | 162 / 167 | 151 / 154 |
| Mask, 10 mm | 3,498 / 3,521 | 3,284 / 3,316 | 3,553 / 3,565 | 3,355 / 3,360 |
| Paint, 3 mm | 109 / 112 | 111 / 112 | 110 / 117 | 113 / 115 |
| Paint, 10 mm | 595 / 602 | 601 / 613 | 594 / 606 | 614 / 625 |

| 0.25 mm | Own body, before | After | On a copy, before | After |
|---|---:|---:|---:|---:|
| Draw, 3 mm | 23.9 / 24.5 | 24.5 / 24.6 | 25.5 / 25.6 | 23.6 / 23.7 |
| Draw, 10 mm | 77.6 / 80.3 | 79.5 / 81.4 | 76.2 / 86.5 | 85.6 / 89.7 |
| Mask, 3 mm | 15.1 / 15.9 | 14.1 / 15.5 | 12.4 / 13.0 | 11.7 / 12.6 |
| Mask, 10 mm | 90.7 / 109 | 91.7 / 103 | 109 / 113 | 97.8 / 102 |
| Paint, 3 mm | 24.1 / 24.8 | 27.6 / 28.7 | 23.4 / 24.0 | 22.5 / 23.2 |
| Paint, 10 mm | 59.8 / 73.9 | 65.6 / 74.8 | 68.7 / 71.0 | 69.4 / 72.4 |

At the fine voxel the mask is about 5 in a hundred quicker and a 10 mm Paint 1
to 3 slower. At 0.25 mm the rows go both ways. The largest rise is the 3 mm Paint
on its own body, 4 ms of 25, and the same stroke on a copy is a little quicker:
it is taken for noise and was not run again.

**A press of Save**, by `what_a_save_holds`: the median and the worst of 11, one
run of each, load 4.9 to 5.7.

| | The press, before | After | Until it is down, before | After |
|---|---:|---:|---:|---:|
| The starting ball, painted all over | 1.84 (1.94) | 0.19 (0.26) | 31.3 (57.4) | 31.2 (37.4) |
| That ball at a third of the voxel, 350 MB | 64.2 (79.0) | 1.94 (4.53) | 302 (327) | 227 (265) |

**In the table of the operations** (`what_the_operations_take`, two runs of each,
load 4.8 to 6.0 before and 3.4 to 6.0 after), in ms:

| | Before | After |
|---|---:|---:|
| A save, its longest message | 187.8, 189.0 | 5.6, 5.6 |
| A resample to half the voxel, copying at the press | 17.6, 17.7 | 0.8, 0.8 |

**A press of Duplicate** on the large model is 352 to 357 ms before and 165 to 172
after, three of each, load 4.2 to 10, by the review of pull request 683. Of the
165 to 172, 133 to 139 is making the mesh, which this did not touch.

**A whole resample**, *finer* on the same model, with the gather of the section
before this one under both sides. Two runs of each by turns, load 1.4 to 7.2 at
their beginnings, in ms. The shift is one run before between two after, load 3.0
to 8.6 at their beginnings, by `rebuild_costs`, with the same sum of every bit in
all three:

| | Before | After |
|---|---:|---:|
| The whole, from the press to the frame that lands it | 341.4, 340.7 | 318.1, 319.8 |
| Of that, copying | 17.9, 17.5 | 0.8, 0.8 |
| `Volume::resampled` alone, a masked and painted ball, least of 7 | 125.0, 123.6 | 124.4, 127.1 |
| A shift by 5, 3 and 7 voxels, a masked and painted ball, least of 21 | 40.0 | 41.3, 41.1 |

Between the two changes there was a slowdown. On the loops over the voxels of the
mask and the paint that the gather replaced, sharing alone made the whole 120 to
170 ms longer, and `Volume::resampled` of a masked and painted ball 1,624 ms where
it was 733. What in the loops took it was not found. They are gone, and it is
gone with them.

**Three faults of the first tries**, each found by these instruments. (1) With the
opening of a brick inline in the loop over its voxels, an edit that changes
nothing was slower than before, so the opening is a call of its own. (2) What an
edit did to a brick was kept beside the loop in something with a destructor, and
a stroke of paint took 8 in a hundred longer. It is kept with the brick now. (3)
This laptop's clock has two states, and rows run one after another at the fine
voxel were read by turns in either, which is why they rest before each run.

**What is charged** is the field's rule: a shared brick in full to each body that
holds it, so no figure on screen and no ceiling has changed. It is too much while
it is shared and never too little.

Not done: the autosave, which could write a copy on a thread of its own (done
the same day, the next section), and the save of a document past half the memory
ceiling, which still holds the window.

### The autosave from a copy of the document (2026-12-24, issue 661)

The autosave was encoded a piece a frame from the document, and given up at the
first thing done to it. It is now written from a copy taken when it begins, on
the thread a save is written on and by the same code (`app/writer.rs`), and what
is done after that does not stop it.

`what_an_autosave_costs`, release, the i7-10850H laptop, the machine to itself,
two runs a side, the median and the worst of 11 in ms. The load was 6.7 falling
to 2.5 (a build before it) and 3.1 to 2.9 before, 8.7 to 7.0 and 7.0 to 5.3
after:

| The starting ball, painted all over, 42,547,884 bytes | Before | After |
|---|---:|---:|
| The frame that begins it | 0.65 (1.55), 0.76 (1.73) | 0.32 (1.31), 0.51 (0.91) |
| The longest frame until it is down | 11.4 (12.7), 11.5 (12.9) | **0.04 (0.06), 0.05 (0.05)** |
| Until it is down, the hand still | 219 (220), 220 (220) | 67 (68), 84 (102) |
| Until it is down, a dab every tenth of a second, of 5 | never in 3 s, five of five in both | **38 (38), 72 (83)** |
| A dab at once after it began | 3.36 (4.12), 2.68 (2.92) | 2.12 (2.67), 2.38 (2.75) |
| A dab with no autosave | 2.93 (3.88), 2.42 (2.66) | 1.92 (2.56), 2.08 (2.25) |

| That ball at a third of the voxel, 350,766,026 bytes | Before | After |
|---|---:|---:|
| The frame that begins it | 1.27 (4.78), 1.27 (3.59) | 2.51 (3.05), 3.57 (8.67) |
| The longest frame until it is down | 49.0 (66.4), 64.1 (71.9) | **0.02 (0.06), 0.06 (0.07)** |
| Until it is down, the hand still | 1580 (1601), 1574 (1590) | 288 (304), 505 (542) |
| Until it is down, a dab every tenth of a second, of 5 | never in 3 s, five of five in both | **474 (477), 472 (512)** |
| A dab at once after it began | 7.30 (12.7), 7.07 (13.0) | 7.75 (9.87), 7.88 (11.9) |
| A dab with no autosave | 6.88 (11.5), 6.73 (22.9) | 6.61 (7.47), 6.63 (22.2) |

So the drawing thread is held for the copy, 2.5 to 3.6 ms on the large body, and
for nothing after it. The first dab after the copy finds its bricks shared and
copies them: 1.1 and 1.3 ms more than one with no autosave, where before it was
0.4 and 0.3 more. In the second run after, the disk took nearly twice as long as
in the first, for a save measured with it too.

**What a shorter pause of the hand would cost** is those two, a frame that is
2.5 to 3.6 ms longer (8.7 at the worst) and a first dab about 1 ms longer, and
no more of the disk, since the interval and not the pause says how often the
file is written. The pause was not changed.

**A write given up** has to stop soon, since a save's thread and the closing
window wait for its thread; what draws does not (issue 702, below). The thread looks at a flag at each megabyte and each painted
brick. That was not enough: the sync at a file's end cannot be stopped, so the
part is now synced every 16 MB. The wait, at 11 moments spread over a write, and
what the same does to a save, which is written by the same code
(`what_a_save_holds`), load 8.7 to 4.3:

| | Synced at the end | Every 16 MB |
|---|---:|---:|
| Given up and waited for, 42.5 MB | 0.01 (11.9) | 0.47 (7.14), 2.12 (16.2) |
| Given up and waited for, 350.8 MB | 86.0 (223) | **7.04 (18.0), 1.97 (14.3)** |
| A save until it is down, 42.5 MB | 28.0 (49.5) | 30.7 (51.5), 54.8 (63.0) |
| A save until it is down, 350.8 MB | 227 (231) | 252 (261), 475 (492) |

The save's second figure is of the run in which the disk was slow. By the first
it takes about 25 ms longer on the large body, on the thread that writes and
not the one that draws.

**Giving one up holds nobody** (2026-12-25, issue 702). A change the memory
ceiling had no room for beside the copy waited for the thread to leave it, which
is the wait in the table above. It now tells the thread and goes on; what is
changed until the thread has left the copy is there twice for that time. That is
shown with a writer a test holds still and not by a clock.
What it costs the thread that draws, at 11 moments spread over a write, by
`what_an_autosave_costs`, release, a cloud machine of 4 cores (Xeon, 2.30 GHz),
load 3.1 falling to 2.2, two runs, the median and the worst in ms:

| | 42.5 MB | 350.8 MB |
|---|---:|---:|
| Given up and waited for, as before | 2.79 (9.30), 2.91 (8.12) | 38.3 (58.2), 26.4 (60.6) |
| Given up and not waited for | **0.00 (0.01), 0.00 (0.01)** | **0.01 (0.13), 0.01 (0.26)** |

While a copy is held each change asks the census of the document, 0.12 ms for
one of 1.8 GB (measured, "Press" in the table of what the ceiling asks costs).

**The save of a document past half the memory ceiling** goes by the same road,
and the window waits for it, as it did. It was not measured.

That wait was taken out on 2026-12-29: "A save that lets its copy go", below.
Not done: a stroke taken back while a copy made in its middle
shares its bricks still copies each once more than it need (item 3 of issue
661).

### An edit marks what it changed (2026-12-24, issues 508 and 664)

An edit marked for the remesh every block its box reached, changed or not. It
now marks by the box round the voxels it changed in each block, grown by what a
mesh reads past them (`volume/altered.rs`), and so do undo, a stamp set down
again, a cut and a merge. How many blocks the operations of the profile mark, by
`what_the_operations_count`, which the load does not touch:

| | Marked, before | After | Drawn differently |
|---|---:|---:|---:|
| Draw, 3 mm | 928 | 462 | 208 |
| Draw, largest | 3,536 | 681 | 276 |
| Smooth, largest | 3,536 | 620 | 279 |
| Move, largest, over a mask | 7,352 | 3,932 | 974 |
| Move, largest, no mask | 7,389 | 3,307 | 1,556 |
| Paint, 3 mm | 772 | 425 | 191 |
| A ball set down, 240 px | 43,355 | 42,521 | 11,534 |
| A map set down, at its largest | 2,848 | 1,376 | 811 |
| A straight cut | 7,498 | 5,485 | 2,029 |
| A drawn cut, a loop | 3,064 | 2,100 | 1,016 |
| A revolve | 4,960 | 4,960 | 1,379 |
| A merge of two bodies | 23,293 | 23,293 | 4,223 |
| A resample to half the voxel | 23,293 | 23,293 | 5,230 |
| An undo of the wide Smooth | 315 | 159 | 65 |

The ball, the revolve, the merge and the resample mark whole bodies, for reasons
of their own, and are as they were. Without those four it is 5.0 marked for one
drawn differently before and 2.5 after (arithmetic). What is left over is the
grown box: a mesh reads two voxels past its block, and what is there does not
always change its triangles.

**The times**, by `what_the_operations_take`, in ms: `main` before the change and
again after it, with the change between. The load at the beginning of the three
runs was 6.7, 8.2 and 7.3. The six operations whose meshing moved most:

| | Whole, before | After | Meshing, before | After |
|---|---:|---:|---:|---:|
| Draw, 3 mm | 85.8, 85.5 | 80.2 | 18.4, 18.3 | 14.0 |
| Draw, largest | 166.3, 166.2 | 150.3 | 31.9, 32.5 | 16.5 |
| Smooth, largest | 155.3, 153.5 | 137.6 | 32.5, 32.5 | 14.8 |
| Move, largest, over a mask | 1,649.1, 1,669.0 | 1,670.7 | 87.5, 87.9 | 64.2 |
| Move, largest, no mask | 712.8, 707.3 | 745.0 | 96.3, 96.8 | 69.8 |
| A map set down, at its largest | 208.2, 208.0 | 207.6 | 38.1, 37.6 | 30.7 |

The two Moves are no quicker as a whole: meshing is a small part of them, and the
whole of the second went from 680 to 745 over four runs with the change in. The
straight cut is even (118.0 and 119.4, then 121.6): it saves 6 ms of meshing and
spends 10 on finding what it changed of blocks it used to drop unread. The merge
is 398.6 and 399.4, then 405.8. The map copies for 8.7 ms where it was 3.4, and
the undo for 6.0 where it was 4.3 and 4.4: they read what they put back. Meshing
over the whole table is 940 and 956 before and 840 after (arithmetic).

**A stroke**, by `what_a_stroke_costs` in the same three runs, edit and remesh
over the stroke, in ms:

| | Before | After |
|---|---:|---:|
| Draw, the ball it opens with, 3 mm | 22.1 + 28.4, 22.4 + 30.7 | 23.8 + 30.4 |
| The same, creases on | 21.1 + 59.8, 24.0 + 63.1 | 22.3 + 59.0 |
| Smooth, the ball it opens with, 3 mm | 48.7 + 28.8, 49.0 + 27.0 | 49.9 + 30.1 |
| Draw, four times the voxels across, 3 mm | 173.9 + 69.9, 174.3 + 70.0 | 175.4 + 58.1 |
| Draw, four times the voxels across, 8 mm | 479.5 + 113.9, 449.2 + 107.6 | 418.3 + 77.5 |
| Smooth, four times the voxels across, 8 mm | 438.3 + 114.7, 422.3 + 101.3 | 450.5 + 83.5 |

On the smallest model the edit is about 1 ms longer over a stroke of 122 frames.
Fewer blocks are meshed there (492 where it was 604), and what that saves is
less than these rows differ by between runs of one build. With creases on, the
review of pull request 698 found the stroke dearer, edit and remesh together:
77.6 and 75.2 ms on `main`, 80.8 and 81.9 with the change, by turns, load 3.1 to
7.5. That is about 0.04 ms a frame (arithmetic).

**The first try was slower than what it saved.** It compared every voxel of
every row that had changed. The merge went from 397 to 496 ms, the straight cut
from 120 to 140, and the largest Draw from 168 to 185. Three things put that
right. A block's box is looked for from its faces inward, no further than the
first change. A brush does not look at a row that the box so far has in it. And a
block that a merge brings where there was none is marked whole, not read.

The instrument was at fault in one row: the strokes made before its undo left
meshes the renderer was never given, and each counted as drawn differently by
the undo. 120 was 65. It now also fails if an operation leaves a block drawn as
it was that ought to be drawn differently.

Not done: the merge, a split, a new body and the resample still have the
application mark every body whole.

### Smooth that brings a lump down whole (2026-12-24, issue 274)

The Smooth of issue 274 brings what stands on ground under the brush down to
that ground, its top with its sides, where the one before could cut a needle.
Its shape was right in the second attempt and its cost was not: a frame of one
stamp of 100 voxels was 46.5 ms on twelve threads, where `main` took 7.2. The
maintainer: *"The new smooth sounds great, yes try and make it faster before
merge."*

**What it costs**, by the example `stroke_work`: a ball four times the brush's
radius, strength 0.5, the mean of a frame in ms, release, an i7-10850H. Each cell
is `main` (833df0ee) / the law as it first stood, merged with that `main` / now.
The load was 14.1 falling to 6.4 for the first, 14.0 to 5.7 for the second and
8.5 to 5.3 for the third, each with nothing else building.

| Radius, voxels | One thread, one stamp a frame | One thread, two | 12 threads, one | 12 threads, two |
|---|---:|---:|---:|---:|
| 12 | 0.61 / 4.13 / 2.79 | 1.66 / 7.14 / 4.81 | 0.59 / 3.76 / 2.70 | 3.48 / 6.56 / 5.96 |
| 30 | 2.80 / 14.1 / 8.89 | 7.97 / 22.1 / 14.8 | 1.22 / 7.73 / 4.60 | 4.10 / 11.2 / 8.92 |
| 48 | 7.56 / 34.2 / 20.1 | 22.2 / 49.5 / 33.5 | 1.83 / 11.8 / 6.86 | 7.80 / 20.0 / 12.5 |
| 60 | 10.1 / 52.4 / 28.4 | 34.3 / 72.4 / 45.6 | 2.62 / 15.9 / 7.62 | 12.0 / 25.2 / 14.5 |
| 100 | 28.2 / 157 / 89.3 | 99.2 / 232 / 138 | 7.22 / 46.5 / 18.8 | 34.3 / 70.0 / 33.0 |
| 128 | 46.8 / 268 / 147 | 167 / 385 / 225 | 12.3 / 77.1 / 29.3 | 60.9 / 112 / 49.4 |

The limits set were 20 ms a frame on twelve threads up to 60 voxels, and at 100
voxels by frames of one, and one and a half times `main` at 100 by frames of two.
All were met here, the one at 100 voxels by frames of one by 1.2 ms, of a mean:
the median is 17.2, 95 in a hundred are under 24.6 and the worst was 31.8. This is
a smooth ball, and before the read of what is joined, below: with it, and over
bumps, that limit is not met. A frame of one is still 2.4 to 4.6 times `main`'s, and one
of two between a fifth less, at 128 voxels on twelve threads, and 2.9 times.

**Where the time goes**, one frame of one stamp of 100 voxels on one thread,
summed by probes since taken out: 16 ms the stamp's own blend, which `main` has
too, 5 the copy of its box, 60 the wider move's arithmetic (47 its first step and
12 the further ones), 5 the write. So of the causes the operations share it is
none: it is this operation's own arithmetic, and it was mended there.

**What was done.** (1) A voxel's move is worked out four at a time
(`brush/reach/frame/wider.rs`). (2) A row of voxels is asked first, by bits, which
of it stands near enough the surface to move, and a brick further from every
stamp than the move reaches is not read. (3) The pushes of the values past the
band's end are made by the core that moved the brick, and only those that cross
into another brick after it. (4) The sweeps that carry the distance out from the
blurred surface solve a cell again only where a neighbour of it has changed, as
the pass of issue 687 does. (5) They are made on another core while the stamp's
blend is written.

**The surface is the same to the bit** as before that work: the hashes of the
fields after 60 strokes are equal. `wider_tests.rs` holds the four at a time, brick by
brick, to every voxel one at a time and then every push, and a test in `way.rs`
holds the sweeps to sweeps that solve every cell. A brush that smooths and does
more, and Smooth of the whole body, give `main`'s fields to the bit.

**The read of what is joined, and bumps.** The review of pull request 712 found
that the move wore a shelf over the ground and filled the gap under a plate, and
that the table above has no rough ground in it. So the move reads how far each
cell of its copy is from the stamps through what is joined to them
(`brush/reach/frame/joined.rs`), and leaves out a brick with no surface in it that
is joined. By an example since taken out, on the same machine and twelve threads,
strength 0.5: the mean of a frame in ms before that read (9619a6d2) / with it,
each timed twice by turns, the load 3.2 to 7.1. The bumps are waves over a ball
four times the brush's radius, by their height and width in voxels.

| Radius, stamps a frame | Smooth ball | 2 high, 14 wide | 8 high, 14 wide | 8 high, 40 wide |
|---|---:|---:|---:|---:|
| 60, one | 7.7, 7.6 / 8.2, 8.2 | 8.9, 10.1 / 9.4, 10.0 | 9.9, 11.2 / 10.4, 10.6 | 9.4, 10.0 / 9.8, 10.3 |
| 60, two | 15.0, 14.9 / 15.6, 15.5 | 16.4, 19.3 / 17.4, 18.9 | 18.4, 21.0 / 18.8, 20.3 | 17.3, 19.7 / 18.0, 20.1 |
| 100, one | 18.8, 19.0 / 20.0, 21.3 | 19.8, 23.9 / 20.8, 24.4 | 21.4, 29.2 / 23.3, 27.1 | 20.5, 24.3 / 21.6, 25.4 |
| 100, two | 33.0, 33.2 / 34.3, 37.0 | 34.6, 40.1 / 35.3, 40.2 | 37.5, 43.4 / 38.7, 44.8 | 35.5, 41.4 / 37.1, 42.8 |

So the read costs 0.4 to 1.9 ms a frame by the first turns; by the second it is
between 2.1 less and 3.8 more, which is the machine's. At 100 voxels a frame of
one stamp is at the limit of 20 ms on the smooth ball and past it over any of the
bumps, where it was at it or past it without the read too. At 60 voxels it is met
on all of them by one stamp a frame. By two it is at the limit over the bumps 8
high and 14 wide, with the read and without.

The way was then let run a quarter of the radius further, since a tall lump had
kept a needle. By turns with the shorter one, on a busier machine (load 5.8 to
8.6), it costs no more: at 100 voxels by one stamp 30.1 and 24.9 the shorter, 25.2
and 22.7 the longer. The longer one timed twice more by itself, load 6.1 to 7.5,
at 100 voxels and one stamp a frame: 21.2 and 22.2 on the smooth ball, 24.7 and
24.5, 31.0 and 27.8, and 25.3 and 25.9 over the bumps in the table's order. At 60
voxels and two stamps, 15.5 and 15.7, 19.2 and 24.4, 23.2 and 23.3, 19.4 and 19.1.

The read as first written cost 1 to 3 ms a frame. By timers since taken out, at a
radius of 100: carrying the way out was 2.9 ms and is 0.85, and reading a cell's
share, which is done only where something in reach is not joined, was 5.2 and is
0.73. The one worked out each neighbour's place and asked it of the grid, 26 times
a cell, and now has a table of them; the other looked round every cell, and now
only round those with a share to lose, and no further than the first neighbour
over the surface. Both to the same fields.

The way has since had to be near the straight line as well, so that a shelf is
kept however near its wall is to the stroke. That costs nothing the clock shows:
without it / with it, by turns, three times, at 100 voxels and one stamp a frame,
35.1, 34.9 and 24.9 / 35.3, 35.2 and 22.6 on the smooth ball, and 42.6, 40.9 and
30.3 / 41.6, 31.7 and 30.8 over the bumps 8 high and 14 wide. The machine
was busy with other work (load 6.8 to 11.2), so only the difference is to be read
from these.

- **Not done.** The way carried out beside the stamp's own blend, as the sweeps
  are, which would take the read off a frame of one stamp.
- **Not done.** A first stamp made whole inside the edit, which is what keeps
  `main`'s frames of one so far under these: the move goes past the ball and takes
  further steps, so every stamp waits for its frame's end. No limit was set at 128
  voxels, and there a frame of one is 29 ms. Not timed in the application, nor in
  the browser, which has one thread.

### A fill's walk through the band (issue 686, 2026-12-24)

Made for what it paints and not for speed: the walk asked the six voxels
across a voxel's faces and now asks all twenty-six round it, so that what a
fill takes does not hang on the order of a hash set. Three ways of doing it,
on a ball of 40 mm radius at 0.5 mm, bare, filled whole with nothing to stop
it (482,662 voxels), and the same ball with up to a fifth of a voxel of noise
on its distance. The whole of `Volume::fill_colour`, release, the least and
the median of 7, two runs of each by turns, load 2.1 to 3.2 on a cloud
container of four processors (Xeon, 2.1 GHz), which is not the machine of the
tables above. In ms:

| | The ball | With noise on it |
|---|---:|---:|
| Before, asking six | 452 / 469, 427 / 447 | 659 / 694, 634 / 651 |
| Asking twenty-six, each voxel's nearest kept in a hash map | 1,329 / 1,404, 1,352 / 1,422 | 2,054 / 2,129, 1,977 / 2,123 |
| As built: each voxel's nearest worked out a brick at a time, from its apron | 276 / 342, 264 / 271 | 594 / 605, 597 / 609 |

The middle row and the last also have the standard library's hash sets of the
fill replaced by the engine's own. On the ball with noise, `main` took
616,184, 616,193 and 616,210 voxels in three of its runs, and this takes
622,273 in all of them. That ball is rougher than a sculpt: the fill takes 29
in a hundred more voxels of it than of the bare one (arithmetic). On balls
worked with 240 dabs of a brush the review of pull request 692 counted 1 voxel
more than `main` in 1,200 to 8,600. What it costs in memory while it runs is
128 KB a brick the fill comes to (arithmetic).

### One upload a frame (2026-12-24, issue 723)

The renderer put a block's mesh in its buffers by three `Queue::write_buffer`s,
and `wgpu` makes, maps and destroys a staging buffer for each. The pool now packs
its meshes into mapped parts of 2 MiB, sends a part when it is full or when
something is about to be drawn, and maps it again when the card is done with it
(`hani-gpu`'s `staging.rs`). No caller changed.

**The machine of this section has a graphics card**: a laptop with an i7-10850H
(12 threads) and a GeForce GTX 1650 Ti Max-Q, Vulkan, driver 620.70.06. Other
work was on it, so the load is given with each table.

**Where the time went**, by `cargo bench -p hani-gpu --bench uploads`, before the
change, load 2.4 to 5, the middle of 21 runs (7 for the whole ball), in ms on the
thread / until the card is done. The blocks are what strokes of Draw dirty on the
30 mm ball at a 0.0625 mm voxel, and then the whole ball:

| | 64 blocks, 2.5 MB | 293 blocks, 10.2 MB | 681 blocks, 22.2 MB | The ball, 276 MB |
|---|---:|---:|---:|---:|
| `upload_brick`, as it was | 0.58 / 1.34 | 2.62 / 5.10 | 5.43 / 10.24 | 67.9 / 126.4 |
| of it: packing the bytes | 0.18 | 1.05 | 2.57 | 36.6 |
| the writes and the submit | 0.28 / 1.03 | 1.26 / 3.78 | 2.74 / 7.51 | 36.4 / 94.9 |
| the writes with no byte copied | 0.15 | 0.51 | 1.15 | 15.2 |
| One new staging buffer | 2.34 / 3.89 | 7.34 / 12.23 | 14.0 / 23.5 | |
| One kept staging buffer | 0.32 / 0.96 | 1.33 / 3.52 | 2.77 / 7.40 | |
| The same, filled across the cores | 0.25 / 0.91 | 1.05 / 3.29 | 2.23 / 6.86 | |
| Kept parts of 4 MB (`StagingBelt`) | 0.30 / 0.92 | 1.30 / 2.58 | 2.94 / 5.00 | 39.7 / 55.3 |

So the calls were a fifth of the thread's time at 293 blocks and the bytes most of
the rest, copied twice: once into the pool's own vector and once into `wgpu`'s
staging. Three things follow. The staging must be **kept**: a new mapped buffer is
nearly three times slower than what there was, since it is filled with zeros first. It
must be in **parts**, or the card waits for the last byte before it copies the
first. And the cores save a fifth of what is left, which was not taken: it is
0.3 ms at 293 blocks, and the parts would have to be planned before they are
filled.

**The size of a part**, load 4 to 9, two runs of each by turns, `upload_brick`
before its packing was made quicker as well:

| | 293 blocks | The ball |
|---|---:|---:|
| `write_buffer`, as it was | 2.64 / 5.48, 3.17 / 6.06 | 93.2 / 155.2, 90.7 / 158.4 |
| 8 of 1 MiB | 2.59 / 2.83, 2.02 / 2.51 | 61.8 / 62.0, 61.6 / 61.8 |
| 16 of 1 MiB | 2.03 / 2.47, 1.98 / 2.26 | 61.4 / 61.6, 62.2 / 62.4 |
| **4 of 2 MiB** | 2.19 / 2.83, 1.98 / 2.47 | 59.6 / 60.0, 58.0 / 58.5 |
| 8 of 2 MiB | 2.20 / 2.74, 2.23 / 2.74 | 59.1 / 59.5, 60.5 / 60.9 |
| 16 of 2 MiB | 2.23 / 2.75, 2.22 / 2.68 | 58.7 / 59.1, 66.9 / 67.2 |
| 4 of 4 MiB | 2.18 / 3.15, 2.18 / 3.33 | 58.2 / 59.2, 59.0 / 60.0 |
| 8 of 4 MiB | 2.22 / 3.30, 2.21 / 3.41 | 58.8 / 59.7, 60.0 / 60.7 |
| 4 of 8 MiB | 2.16 / 4.23, 3.00 / 4.92 | 57.7 / 59.7, 58.2 / 59.8 |

More parts than four buy nothing, and larger ones only make the card begin later.

**Before and after**, `main` at 55b7a740 and this, two runs of each by turns, load
2.6 to 5.7 at the beginning of each, in ms on the thread / until the card is done:

| `upload_brick` | Before | After |
|---|---:|---:|
| 64 blocks | 0.65 / 1.51, 0.69 / 1.61, 0.68 / 1.44 | 0.46 / 1.10, 0.40 / 0.96, 0.40 / 0.98 |
| 293 blocks | 3.18 / 5.51, 2.58 / 5.40 | 1.70 / 2.82, 1.41 / 2.39 |
| 681 blocks | 5.52 / 10.38, 5.94 / 11.32 | 3.65 / 4.87, 3.60 / 4.79 |
| The ball | 79.2 / 137.3, 75.7 / 143.3 | 54.4 / 55.6, 54.1 / 55.3 |
| The ball, the pool new and to grow | 95.0 / 153.7, 83.0 / 147.9 | 64.4 / 65.6, 66.8 / 68.1 |

The row of 64 is of three more runs of each, load 6.2 to 8.5: the first two pairs
disagreed (0.58 / 1.30 then 0.63 / 1.26, and 0.68 / 1.60 then 0.34 / 0.92), the
first with something beside it that slowed the rows next to it as well.

**The operations**, by `what_the_operations_take`, which now has a renderer on the
card and columns for it, in the same turns (load 2.6 to 12 at the beginning). ms
over the whole operation, on the thread / until the card is done:

| | Blocks | MB | Before | After |
|---|---:|---:|---:|---:|
| Draw, 3 mm | 462 | 21 | 6.3 / 13.3, 6.5 / 13.8 | 4.1 / 9.1, 4.2 / 9.7 |
| Draw, largest | 681 | 28 | 7.8 / 16.0, 7.8 / 16.2 | 5.5 / 9.3, 5.3 / 9.4 |
| Smooth, largest | 620 | 25 | 6.7 / 13.4, 6.8 / 13.7 | 4.7 / 8.7, 4.7 / 8.6 |
| Move, largest, over a mask | 3,932 | 116 | 31.2 / 64.0, 30.4 / 63.8 | 21.5 / 36.8, 21.7 / 38.0 |
| Move, largest, no mask | 3,307 | 120 | 31.7 / 64.2, 31.3 / 64.2 | 21.9 / 36.2, 22.0 / 35.2 |
| Paint, 3 mm | 425 | 19 | 5.5 / 12.1, 5.5 / 12.0 | 3.5 / 8.6, 3.6 / 8.3 |
| A ball set down, 240 px | 42,521 | 437 | 122.3 / 230.1, 123.0 / 229.8 | 96.7 / 99.1, 98.2 / 100.1 |
| A map set down, at its largest | 1,376 | 70 | 17.8 / 35.2, 18.0 / 35.7 | 12.3 / 17.5, 12.9 / 17.4 |
| A straight cut | 5,485 | 93 | 23.9 / 44.2, 24.1 / 45.1 | 17.8 / 18.5, 16.5 / 17.6 |
| A drawn cut, a loop | 2,100 | 68 | 17.1 / 33.4, 17.5 / 34.1 | 13.0 / 14.6, 12.8 / 14.3 |
| A revolve | 4,960 | 91 | 23.2 / 45.6, 23.7 / 46.0 | 17.4 / 18.7, 17.5 / 18.9 |
| A merge of two bodies | 23,293 | 306 | 101.4 / 177.3, 101.5 / 176.8 | 69.6 / 70.5, 70.9 / 71.7 |
| A resample to half the voxel | 23,293 | 276 | 149.2 / 260.7, 151.9 / 262.2 | 55.1 / 56.4, 55.0 / 56.3 |
| An undo of the wide Smooth | 159 | 6 | 1.9 / 3.4, 1.8 / 3.4 | 1.1 / 1.8, 1.1 / 1.8 |

The upload is outside the other columns, as it is outside the message in the
application. "Blocks" are meshes made, those with no surface left among them. The
merge is of before issue 713, since which it meshes 21,587 blocks, 275 MB, and
their upload is 54.7 / 55.9 (one run, load 7.4). Of the rows that issue added, the
longest is the ring cut's: 140.5 / 143.8 for 293 MB, where its undo, with as
much, takes 62.4 / 63.8. The card had gone to sleep in the 3 s the cut computes:
kept awake, it takes 62.3 / 63.6, and the undo after 3 s of sleep 143.2 / 146.2
(the review of pull request 735, one run each).

**Memory.** Kept between frames: the parts, made as they are needed, 8 MiB at most
(arithmetic). In flight before: every byte of the frame a second time, so 276 MB
for the ball (from reading `wgpu`: a staging buffer lives until its submission is
done), and none between frames.

**What is left is the bytes.** Packing alone is 1.0 of the 1.4 to 1.7 ms at 293
blocks, and 36 of 54 for the ball: 24 bytes of position and normal, 12 of the mask,
the paint and the finish, and 4 an index. Issue 57 (smaller vertices) is the mend
for that.

Not done: the browser keeps `write_buffer`, a call a run as before. There `wgpu`
copies a mapped range into the program's memory and out again, and a thread may
not wait for the card (read, not run).

**No wait for the card** (2026-12-25, issue 739). As first built, a frame of more
than the four parts hold waited on this thread for the card to give one back,
which a card that had slept took long to do: the ring cut's 140.5 ms above. By the
bytes of each frame of `what_the_operations_take`, which no machine changes, the
largest frame of a stroke, of paint or of a Move is 2.2 to 5.3 MiB of the 8, and
every operation on a whole body is one frame of 65 to 384 (the ticket has them
all). Now
a block that finds no part back goes by `write_buffer`, as every block did
before, and the parts are taken up again as they come back.

Measured with `benches/uploads.rs` on a GTX 1650 Ti (Vulkan), the machine alone,
one run of each: the whole ball, 21,654 blocks and 275.6 MB, in ms on the drawing
thread, with the spread, and then until the card is done. The second row leaves
the card alone for 3 s before each run:

| Row | Before, with the wait | After |
|---|---|---|
| upload_brick | 54.23 (53.97 to 54.56), 55.40 | 53.19 (52.77 to 53.49), 57.63 |
| upload_brick, the card asleep | 135.25 (133.64 to 138.26), 138.60 | 88.60 (69.73 to 93.61), 150.39 |
| 293 blocks, 10.2 MB | 1.75, 2.65 | 1.69, 2.55 |
| 681 blocks, 22.2 MB | 3.64, 4.88 | 3.67, 4.95 |

So with the card awake it is level, and with the card asleep the thread is held
89 ms where it was 135. The card is then done 12 ms later than before, which
nothing on this thread waits for. The cuts and the other operations were not
timed again.

```
HANI_CARGO_ALONE=1 scripts/cargo-serial.sh bench -p hani-gpu --bench uploads
```

While the card sleeps, the bytes that do not go in the parts are held by `wgpu` a
second time until it is done, as all of them were before the parts (from reading).

### Paint that follows a small Move, and what it costs (2026-12-25, issue 503)

A Move copies each voxel's paint from the voxel nearest to where its material
was, so a drag of less than half a voxel moved the field and no paint. What the
copy is out by is now kept for the next lock (`paint/drift.rs`). It is a mend and
not a gain: it costs a pass over the bricks that hold more than one paint in
reach, at each event.

Release, a cloud container of four processors with no graphics card, before
(173e4732) and after by turns. `what_the_operations_take`, medians of three runs
in ms, load 1.6 to 3.2; each row is 52 messages on a painted ball:

| Operation | Whole, before | After | Visiting the paint, before | After | The rest, before | After |
|---|---:|---:|---:|---:|---:|---:|
| Move, largest, over a mask | 1,521.0 | 1,995.6 | 87.0 | 133.4 | 47.7 | 261.8 |
| Move, largest, no mask | 1,062.5 | 1,403.6 | 112.1 | 137.1 | 28.5 | 214.8 |

That is 9.1 and 6.6 ms a message (arithmetic). The longest message went from
60.4 to 67.0 and from 52.4 to 58.6. Some of the difference is in columns the
change does not touch (visiting the field, 686 to 796 over the mask), which is
the machine. The drift is read at a lock alone, so working it out once, where a
lock or a gesture ends, would take most of this away. It is not done.

Any other stroke that changes paint puts the drift back to none round it, at its
end. With the whole top of a moved body painted (128 by 96 voxels), that end took
1.2 to 2.3 ms in all, load 1 to 2; a body with no drift does none of it.

`what_a_stroke_costs` has two rows more, a Move without a mask and over one.
With its sizes changed for one run, on the ball at a quarter of its voxel, not
painted, two pointer events a frame, the edit of a frame in ms, median, load 2.5
to 3.0:

| Brush | No mask, four threads | One | Over a mask, four threads | One |
|---|---:|---:|---:|---:|
| 3 mm | 12.2 | 42.2 | 32.0 | 104.7 |
| 6 mm | 62.3 | 246.0 | 178.4 | 675.5 |
| 20 mm | 68.0 | not run | 204.3 | not run |

So a masked Move is about three times one without, and the 20 ms that the ticket
aims at for 6 mm is not met. The run on one thread was stopped at 200 s, before
its 20 mm.

### A save that lets its copy go (2026-12-29, issue 747)

A save writes from a copy of the document, and a change that the memory ceiling
has no room for beside the copy waits. It waited until the file was down; it now
waits until the writer has read the last of the copy and let it go, which is
before the file is synced, read back and renamed. And only that change waits:
the save of a document past half the ceiling no longer holds the window.

`what_a_save_holds`, release, 12 threads, load 0.94 before it, the median of 11
and the worst, in ms:

| Document | Charged | File | The press | Until the copy is let go | Until the file is down |
|---|---:|---:|---:|---:|---:|
| A painted ball | 62.5 MB | 5.2 MB | 0.27 | **13.80 (18.19)** | 18.02 (27.67) |
| The same at a third of the voxel | 531.7 MB | 49.1 MB | 4.66 | **144.20 (148.01)** | 152.70 (155.98) |

So on a disk that answers it is 4 to 9 ms less. What it is for is a disk that
does not: the sync is the part that hangs.

Not done: a disk that stops while the file is still being written, with the copy
held, is waited for by such a change as before.

## One table of sections (issue 436, 2026-12-17)

The project file's sections became one table read and written by one
loop each (`io/project/sections.rs`), and the reader takes one container
and one field version. Measured with `what_a_save_and_an_open_cost`
(`io/project.rs`, ignored; `cargo test --release -p hani-core --lib --
--ignored --nocapture what_a_save_and_an_open_cost`), a document of
9,295 bricks, 411 MB on disk, five rounds each, the median and the range:

| | Save | Open | Load (1, 5, 15 min), before and after the run |
|---|---|---|---|
| Before (`origin/main`) | 299 ms (297 to 301) | 297 ms (296 to 300) | 2.38, 6.00, 6.77; 4.42, 6.08, 6.76 |
| After | 297 ms (296 to 299) | 296 ms (295 to 297) | 6.45, 5.84, 6.84; 4.52, 8.71, 8.35 |

The same within what this machine resolves at this load. Each section is
still held whole in memory between its length and its decode, as it was.

## The renderer: looked at, and not built

Nothing below was changed, because nothing below can be judged on a machine
that draws on its CPU. The replay is there to judge it with.

- **Redraw on change** (issue 50). Built on 2026-11-30: the section before
  this one.
- **Fewer draw calls** (issue 56). The pool draws a brick a call. Drawing many
  in one needs either a device feature iced does not ask for, or runs of
  bricks that are neighbours in the index buffer, with the padding between
  them made harmless. Upstream measured 1.13 ms for 5435 bricks; the ticket's
  9.5 ms at the pool's design size is that figure multiplied, not measured.
- **Smaller vertices and 16-bit indices** (issue 57). Indices are made
  absolute when a brick is uploaded, so one has to hold a position in the
  whole pool and cannot be 16 bits until that is undone. Why they are absolute
  is not written down in the pool; the comment that pointed at a reason now
  says so.
- **Overdraw** (issue 58). Back faces are drawn on purpose: the pipeline's
  comment is that sculpting means looking into cavities and through openings
  that are mid cut, and that culling belongs with a mesh that is reliably
  closed. Left as it is.
- **The stamp and the remesh as GPU compute** (issue 59). Not attempted. A
  compute shader would run here, on the CPU, and say nothing about a graphics
  card. The case for it is also weaker than it was: on one core a Draw stamp
  at 48 voxels takes a third less time and its remesh two fifths less, and
  what was left in the stamp, the brush's arithmetic a voxel at a time, has
  since been taken four voxels at a time on the CPU (issue 52) with the
  bit-for-bit tests still holding. A compute path cannot keep those, and
  what it may differ by is still the maintainer's to decide.

## Measured in the plan's stages

Moved here from `docs/STUDIO-PLAN.md` on 2026-12-16 (issue 466), when the
accounts of its finished stages were cut. Each says what it was measured
with as the plan recorded it; where no machine is named it was the build
machine of the time, the one under "What every number here was measured
on". None has been measured again since.

**The form pyramid** (`pyramid.rs`, 2026-11-22; release build, a shared
four core container):

| | |
|---|---|
| Relief on a flat face, worst over four tilts and five phases | 0.020 voxels of the level |
| A slot 4 voxels wide and 12 deep, read at its floor | 0.0, -0.6, -3.6, -9.6 mm at levels of 2, 4, 8 and 16 voxels |
| Memory, six levels | 36% of the field (`f32`) |
| Build, a ball of 1,154 bricks | 1.7 s |

**Decimated export** (`io/export/decimate.rs`, 2026-11-22; release build,
one thread, a 60 mm ball), triangles:

| voxel | full mesh | at 0.01 mm | at 0.03 mm | at 0.1 mm | time |
|---|---|---|---|---|---|
| 0.5 | 135,324 | 24,464 | 8,146 | 2,466 | about 2 s |
| 0.25 | 542,556 | 24,830 | 8,520 | 2,658 | about 7 s |
| 0.125 | 2,170,860 | 26,632 | 9,294 | 2,788 | 30 s |

About 14 microseconds a triangle of input, nearly all of it sampling each
triangle every half voxel. Without the witness check a cone's sharp tip
lost up to 156% of the tolerance.

**The paint fill**, 2026-11-23 (release, one core): 66 ms to fill a ball of
43,290 voxels, about a microsecond and a half a voxel. One click is capped
at 150,000 voxels of surface.

**A gated paint stamp** (`what_a_gated_stamp_costs`, release, one core of
the build container): 0.4 ms a stamp against 0.04 ms loaded on a brush 12
voxels in radius; 5.5 ms against 0.7 ms at 40 voxels.

**The form tools** (release, the starting ball at a quarter millimetre):
the pyramid 0.5 s, a bulk of 1 mm 0.8 s, the redistance after it 0.5 s, a
detail gain 0.3 s.

**Unwrap and bake** (release, a 24 mm cube at a quarter millimetre with a
slot cut in it and a ball let into one corner, decimated from 125,408
triangles to 10,004): 28 charts, the unwrap 10 ms, the bake at 1024 texels
0.46 s, 14 texels to the millimetre. **GLB:** a ball 30 mm in radius at
full detail (543,000 triangles) with a 1024 texture is 15 MB, of which the
picture is 39 KB.

**Paint in the file**, 2026-11-23, on the fixture of a 40 voxel ball with a
flat coat on one side and a different paint in every voxel of the other:
106,938 painted voxels in 32 bricks are 4,194,304 bytes in memory and
448,080 in the file, about a ninth.

**A map held at its largest** (issues 278 and 277, 2026-12-04): the
property test of what a map lifts, at the old bound of one voxel, 2,000
draws with one past it took 885 s; 4,000 draws in release, none past it,
took 2,076 s at that bound, and 4,000 at the bound of two voxels, all
passing, 2,054 s (`MOST_APART`, set at 2.0 at the maintainer's word on
loose bounds for a property test).

**Smooth, round three** (2026-11-29): the band of a strong Smooth of 30
voxels is off by more than a tenth at 6,066 voxels of 67,348 after its two
passes, against 61,653 of 101,911 for the old brush after its 47.

**Smooth, round seven** (dev profile, 2026-12-01, a voxel of one; round
six run on its own tree with the same probe):

| What | Round six | Round seven |
|---|---|---|
| A bump 10 across on a ball of 60, two passes of a brush of 15 at 0.8: the top comes down | 4.66 | 4.49 |
| The same at 0.4 | 2.43 | 3.53 |
| The same, a brush of 30 at 0.4 | 4.05 | 5.31 |
| The plain ball under those passes comes in, brush 15 at 0.8 | 0.06 | 0.48 |
| at 0.4 | 0.04 | 0.36 |
| brush 30 at 0.4 | 0.05 | 1.78 |
| A stroke by frames of 3 from the same stroke stamp by stamp, brush 15 at 0.8, the bump | 0.09 | 0.18 |
| A plane under 60 stamps at 0.8 on one place moves | 0.14 | 0.008 |

The two sides of a mirrored stroke by frames came out 0.084 voxels apart
after a pass at 0.8 (0.033 in round six, 0.0008 stamp by stamp; making the
first stamp's twin whole gave 0.092). A bump under a brush of 30 at 0.4
came down 5.39 by frames of two stamps and 4.68 by frames of four or more.

### A deform's list of bricks, from the voxels and not the bricks (issue 682, 2026-12-24)

Where a body can come to was taken from the box of its stored bricks, which
rounds out to 32 voxels. A taper goes on past the ends of the body, so on a
thin plate the corner of a brick was thrown many times as far as any of the
body. It is taken from the box of the voxels now. `rebuild_costs`, release, 7
runs of each row, before and after by turns and twice over, load 2.5 to 3.9 on
a cloud container of four processors (Xeon, 2.1 GHz), which is not the machine
of the tables above. Least / median in ms:

| Row | Before | After |
|---|---:|---:|
| A plate 40 mm square and half a voxel thick, tapered to 0.5 | 1,517 / 1,531, 1,503 / 1,529 | 160 / 166, 166 / 178 |
| The ball of 30 mm, twisted by 90 degrees | 859 / 878, 854 / 863 | 865 / 889, 882 / 921 |
| The same, painted and masked | 1,544 / 1,658, 1,535 / 1,598 | 1,503 / 1,537, 1,560 / 1,737 |

The sum of every bit is the same in every row. A ball gains nothing: its
voxels fill the box of its bricks but for part of one, and what the twist
costs there is the rebuild itself.

### A deform's boxes, worked out and not sampled (issue 709, 2026-12-24)

Which bricks a deform makes, and which of those are all one value, were judged
from a few places in each box with a fixed number of voxels added round them.
A hard twist steps over that. Both boxes are worked out from the deform now,
and they are smaller than the padded ones, so more bricks are known to be of
one value without a voxel of them being read. `rebuild_costs`, release, 7 runs
of each row, before and after by turns and three times over, load 2.8 to 3.6 on
a cloud container of four processors (Xeon, 2.1 GHz). Least / median in ms:

| Row | Before | After |
|---|---:|---:|
| The ball of 30 mm, twisted by 90 degrees | 960 / 1,086, 859 / 870, 853 / 977 | 434 / 443, 437 / 464, 431 / 453 |
| The same, painted and masked | 1,596 / 1,632, 1,506 / 1,515, 1,526 / 1,562 | 1,090 / 1,095, 1,095 / 1,113, 1,087 / 1,120 |
| A plate 40 mm square and half a voxel thick, tapered to 0.5 | 171 / 181, 160 / 164, 159 / 162 | 75 / 78, 74 / 78, 76 / 81 |

The sum of every bit is the same in every row. Not timed: a bend, and the whole
of letting go of the gizmo in the application.

### A body made coarser, its inside held as one value again (2026-12-24, issue 681)

Values are held in voxels, so on larger voxels the old end of the band is short
of the new one, and each brick of the inside was stored as 32,768 copies of a
value that nothing takes for solid. It is put at the new end wherever every
voxel within 3 of it is at the same old end (`rebuild/ends.rs`), which no mesh
reads. Of the causes the operations share this is visiting voxels that do not
change: every later pass over the body went through them.

The rows that begin "coarser" of `rebuild_costs`: release, before (ac554c0) and
after by turns and twice over, the least of seven runs of each in ms, load 2.1
to 3.7 left by the runs before, on a cloud container of four processors (Xeon,
2.1 GHz). *Smoothed* is the whole body smoothed once, of what the resample made.
Megabytes are arithmetic, 128 KB a full brick.

| Made coarser | Full bricks | MB | The resample | Smoothed after |
|---|---:|---:|---:|---:|
| The ball of 30 mm, to 1.11, before | 1,882 | 235 | 38, 39 | 2,930, 2,499 |
| after | 1,039 | 130 | 70, 71 | 1,727, 1,607 |
| to 1.5, before | 640 | 80 | 35, 29 | 1,541, 1,361 |
| after | 591 | 74 | 59, 49 | 1,284, 1,180 |
| to 2, before | 320 | 40 | 30, 27 | 724, 661 |
| after | 320 | 40 | 47, 37 | 594, 496 |
| The same sculpted, to 1.11, before | 1,912 | 239 | 41, 39 | 3,109, 2,792 |
| after | 1,051 | 131 | 82, 69 | 1,681, 1,500 |
| to 1.5, before | 670 | 84 | 41, 33 | 1,784, 1,370 |
| after | 593 | 74 | 47, 49 | 1,157, 999 |
| to 2, before | 320 | 40 | 39, 28 | 812, 622 |
| after | 320 | 40 | 38, 36 | 507, 481 |

On one thread, as in a browser (not run in one), the least of two runs: the ball
to 1.11 went from 166 to 266 ms and the Smooth after it from 9,143 to 4,475; the
sculpted ball to 1.5 from 117 to 185 and from 4,511 to 3,192.

- **The resample itself is slower:** each full brick is read twice more, once
  for its rows of bits and once to put the ends back. On a larger body, a
  rippled ball of 30 mm at 0.0625 mm, `main` and this by turns three times
  over (load 2.6 to 3.0; on one thread twice over), the least of the runs in
  ms: to 1.11 times 171, 172, 160 to 319, 323, 325, to 2 times 106, 96, 124 to
  143, 161, 140, to 3 times 101, 99, 107 to 116, 110, 116; on one thread 601,
  847 to 1,315, 1,277, then 366, 376 to 627, 461, then 322, 358 to 440, 370.
  Most of that is mended: the next section. Finer, nothing is
  done and nothing changed: the bricks kept and the sum of every bit are the
  same.
- **A brick was asked whether all round it is at one end, before its voxels were
  made, below twice the voxel only.** It is not asked any more (the next
  section). With the question and without it, least
  in ms on four threads, a throwaway switch on that ball: 295 and 377 to 1.11,
  195 and 200 to 1.5, 163 and 170 to 1.75, 125 and 124 to 2, 104 and 104 to 3.
  The review of pull request 722 measured it dearer than what it spares from 2
  up, on a ball of its own.
- **Tried and dropped:** every old end at the new one, as a scale does. It is
  one line and changes the mesh: every one of 32 bricks of a ball at 1.5 times.
- **Not done.** Within 3 voxels of the band an end is still short, and what asks
  for "in the band" by its ends takes it for a distance there: the form pyramid
  and `surface_bounds`. A plate and a hollow do not, up to twice the voxel; from
  about 2.9 times both are up to a voxel or so too thick, their seeds being
  found from values cut short.

### Which voxels are settled, found in fewer steps (2026-12-25, issue 729)

Issue 729 took what a coarser resample had come to cost for its reading: the
rows of bits, and the writing of the ends. Timers round the parts of it said
otherwise. To 1.11 times on one thread, in ms summed over the bricks, of about
1,100: the old field copied out 155, the new voxels worked out 265, their memory
78, the rows of bits 37, the ends written under 1, and **467 in `settled_lines`**
(`volume/settled.rs`), which says of each voxel whether all within a reach of it
is at the same end. Every brush asks the same of each full brick under it. So it
is the engine's to mend, and not the resample's (issue 667).

- It looked at each of the `2 * reach` neighbours along each axis in turn. It
  doubles what it has looked at now, so a reach of 3 takes three steps an axis
  and not six, and one of 16 six and not 32; and a brick with nothing at one end
  of the band is not asked about that end. 467 to 122 ms.
- In the resample itself, the bits of a new brick are taken as it is made, and
  one that came from one end of the band stays one value until some of its
  voxels are known to differ. Before the first of these two this was worth
  little (285 to 261 ms on four threads, within the noise on one). It is kept
  for what it takes out: a second pass over every brick, and the question asked
  round a brick with the bound on when it was worth asking.

The rows "coarser: rippled" of `rebuild_costs`, new: a rippled ball of 30 mm at
0.0625 mm, 4,686 full bricks. Release, before (dd4cc5ef) and after by turns, the
least of seven runs on four threads and of five on one, in ms, load 2.0 to 2.8
left by the runs before, on a cloud container of four processors:

| Made coarser | Four threads, before | After | One thread, before | After |
|---|---|---|---|---|
| to 1.11 times | 299, 326, 308 | 211, 221, 211 | 1,132, 1,134 | 793, 775 |
| to 1.5 times | 195, 214, 213 | 141, 165, 140 | 694, 729 | 533, 564 |
| to 2 times | 138, 142, 145 | 104, 110, 116 | 511, 509 | 356, 413 |
| to 3 times | 101, 107, 99 | 101, 98, 91 | 370, 364 | 312, 321 |

The sum of every bit is the same in every row, and in those of the other two
balls.

**The brushes gain little.** `stroke_profile`, two runs of each by turns, ms a
stamp: a Draw of 40 voxels 2.79 and 2.80 to 2.60 and 2.56. A Draw and a Smooth of
12, a Smooth of 40, an Inflate and a Crease of 24 are within the noise.

- **Tried and dropped:** the lines taken 32 at a time, for the compiler to do
  several at once along them too. 128 ms against 122.
- **Not done.** The resample still works out every voxel of a brick with any
  surface in it, though most are at an end: copying and working out are now
  more than half of it.

### A long work that stops, and lands in a frame (issue 679, 2026-12-25)

**The landing.** The frame that put a resample in place meshed every body,
asked each for the bounds of its surface and for how much of it its mask covers,
and let the old bodies go. The worker makes the meshes now, and the old bodies
are let go on a thread of their own. `what_the_operations_take`, release, before and after by turns and
three times over, load 1.4 to 3.1 on a cloud container of four threads (Xeon,
2.1 GHz):

| A resample to half the voxel, ms | Before | After |
|---|---:|---:|
| The longest message | 319.1, 322.3, 318.1 | 4.7, 2.7, 4.9 |
| The whole, from the press to the frame that lands it | 585.8, 554.0, 545.2 | 600.0, 550.3, 600.7 |

The two questions were each a scan of the whole body, and with those left to the
window the longest message was 29 and 47 ms. For a while the worker asked them
and the body kept the answers. Issue 667 has since made both cheap where they
are asked (`hani-core/src/volume/kept.rs`), so that is gone. With it in, and
nothing kept for this, the longest message is 6.1, 5.0 and 5.5 ms, 0.1 of it
scanning, and the whole 610.7, 544.4 and 536.5 (the same machine, load 1.7 to
3.1).

**The stop.** A work asks between one piece and the next whether it is still
wanted. `what_a_stop_takes`, the same machine, three runs, a stop at each tenth
of the way and the longest of the nine:

| The work | Whole, ms | From the stop to the worker's end, ms, at most |
|---|---:|---:|
| A resample to half the voxel | 623, 647, 613 | 50, 53, 44 |
| A resample to twice the voxel | 218, 214, 200 | 10, 17, 6 |
| A Smooth of the whole body | 4,278, 4,433, 4,290 | 54, 146, 75 |

The Smooth's paint carried onto the new surface was 183 ms in one piece that did
not ask, which is taken to be the 146; it asks at each brick now, in the third
run. Nothing waits for the worker's end: the next work may begin at the stop.
These are from before issue 681 put the ends of the band back in a body made
coarser; its two passes over the bricks ask as well, and were not timed.

**Strokes beside one.** `what_strokes_take_beside_long_work`, by turns, twice.
The work ends at the first stroke, where it ran on under all six:

| Beside the strokes, ms | All, before | All, after | Longest, before | Longest, after |
|---|---:|---:|---:|---:|
| Nothing | 127.4, 123.7 | 120.4, 128.6 | 6.3, 6.0 | 5.6, 6.7 |
| A resample to half the voxel | 286.6, 252.2 | 127.7, 124.0 | 23.0, 12.4 | 17.2, 5.7 |
| A Smooth of the whole body | 185.1, 178.2 | 121.1, 135.6 | 10.2, 8.8 | 5.7, 7.5 |

**Memory.** The meshes made ahead are 299 MB for a body of 1,367 MB, summed from
their lengths; the window made as many at once before. What the ceiling is asked
before a resample is what the new bodies come to, and not that the old ones are
held until they are in place: a quarter of the new at half the voxel, by
arithmetic. It was so before.

### The merge, the cuts and the revolve beside the window (issue 679, 2026-12-25)

Each was done in the press. Now the press copies the bodies it is of, whose
bricks are shared; the worker does the work on the copies and meshes them; and
one frame puts them in the document (`hani-core/src/written.rs`). None of the
four was under 100 ms on the large model, so none stays in the press.
`what_the_operations_take`, release, before and after by turns and three times
over, load 1.5 to 2.3 on a cloud container of four threads (Xeon, 2.1 GHz):

| | Longest message, before, ms | After | Whole, before, ms | After |
|---|---:|---:|---:|---:|
| A merge of two bodies | 523, 509, 504 | 9.5, 6.8, 7.1 | 548, 534, 528 | 584, 604, 549 |
| A revolve | 308, 312, 308 | 3.0, 3.7, 3.3 | 312, 315, 312 | 338, 432, 321 |
| A drawn cut, a loop | 300, 295, 301 | 6.3, 6.3, 6.2 | 300, 295, 301 | 310, 318, 309 |
| A straight cut | 156, 153, 154 | 5.4, 5.8, 5.5 | 157, 153, 154 | 180, 184, 180 |
| A merge of a small body into the large | 23.9, 25.0, 26.6 | 10.4, 7.6, 13.6 | 23.9, 25.0, 26.6 | 31.5, 24.3, 33.7 |

The whole is longer, by some 10 to 120 ms, and why was not looked into. The merges
after are of three runs by themselves, not by turns, made once their press was
mended: it was 24.6, 24.9 and 24.9 ms, nearly all of it `Document::merge_plan`,
which reads the bricks a merge would change to say whether to ask first. It read
them on one core, and reads them across the cores now. The copy is most of what
is left of the cuts' longest message, 5.1 of 5.4 ms.

`what_a_stop_takes`, the same machine, two runs, a stop at each tenth of the way
and the longest of the nine:

| The work | Whole, ms | From the stop to the worker's end, ms, at most |
|---|---:|---:|
| A merge of two bodies | 504, 562 | 16.8, 7.2 |
| A drawn cut, a loop | 301, 322 | 4.8, 3.3 |
| A straight cut | 152, 151 | 9.5, 9.2 |
| A revolve | 302, 306 | 1.6, 1.2 |
| A resample to half the voxel | 527, 488 | 29.4, 28.7 |
| A resample to twice the voxel | 226, 219 | 4.1, 5.6 |
| A Smooth of the whole body | 4,272, 4,408 | 33.7, 33.4 |

What the status line says of how far each is was weighed by the same run: at
half the time a merge says 45 to 49 per cent, a drawn cut 48 to 53, a revolve 47
to 51 and a straight cut 79, whose cutting is quicker than the drawn one's and
is weighed with it.

### The crumbs a cut leaves, taken off with it (issue 400, 2026-12-31)

Not a change made for speed: a cut now looks for the pieces of 64 voxels or
fewer that it left of a larger one and takes them off (`cut/crumbs.rs`), in the
bricks it changed and those beside them, beside the window with the rest of the
cut. `what_a_sketched_cut_costs`, release, one build with the step switched off
and on in turn, two runs of each, the worst of three cuts; 12 threads, load 6.5
to 8.2. The step's own time is by a timer put in by hand and not kept, all six
cuts:

| Drawn | In place without, ms | In place with, ms | The step, ms |
|---|---:|---:|---:|
| A straight line | 35, 36 | 38, 39 | 2.1 to 5.2 |
| The bowed drag | 41, 46 | 52, 45 | 2.0 to 7.4 |
| A loop, to its depth | 56, 68 | 49, 82 | 2.7 to 10.7 |
| The same loop, through | 48, 37 | 31, 63 | 2.7 to 4.1 |
| A jagged loop of 4001 points, to its depth | 238, 202 | 234, 234 | 17 to 45 |
| A jagged open line of 3600 | 547, 545 | 559, 595 | 20 to 48 |
| A slanting hatch of 80 strokes, through | 696, 660 | 731, 714 | 54 to 61 |

The last three left 3606, 5370 and 39987 loose pieces, and leave 0, 0 and 15.
What each crumb was cut from is counted in the field as it was, up to 512
voxels, and is in these figures.

A crumb of a body in which the walk met nothing larger has the largest piece to
be found. The body was walked whole for it; now its bricks are asked first
whether one holds a piece of more than 64 by itself. A shell 1.6 voxels thick,
none of whose 4446 bricks is solid throughout, beside a block cut down to two
crumbs, four cuts in each of two runs of either, by turns, load 3.3 to 7.7: the
step took 47 to 67 ms walked whole and 0.8 to 1.5 ms asked, of a cut of 0.6 to
1.0 ms. Those two are by a probe not kept.

The review of the pull request timed what is above before that was mended, on a
shell of 3402 bricks beside a ball, with the machine to itself, load 4 to 6,
three runs each, against the commit before: Part 72 to 80 ms where it was 62 to
65, and a split along the mask 127 to 166 where it was 102 to 187. The ring cut
was not timed.

### The crumbs the bake of a combining folder leaves (issue 400, 2027-01-01)

Not a change made for speed: the bake takes off what its *Cut* and *Keep* rows
leave, by the same walk. A ball of 15 mm radius at a voxel of 0.1 mm, 696
bricks, and one row; `Document::bake_boolean` alone, release, one build with the
step taken out and one with it, run by turns, three runs of each, each the
median of nine bakes; a cloud container of four processors, load 2.6 to 3.4. By
a probe not kept:

| The row | Without, ms | With, ms |
|---|---:|---:|
| A cut by a ball of 4 mm | 5.6, 5.5, 6.0 | 6.9, 7.1, 7.5 |
| A cut by a ball of 10 mm | 25.9, 26.3, 27.4 | 33.1, 32.5, 39.0 |
| A keep by a ball of 14.9 mm | 70.3, 69.6, 75.7 | 80.1, 81.0, 87.7 |
| A cut by a ball of 30 mm that grazes it | 168, 170, 171 | 188, 193, 195 |
| An add of a ball of 10 mm | 7.3, 7.2, 7.4 | 7.1, 6.3, 7.5 |

An *Add* walks nothing. Every run of cuts with an *Add* between it and the next
is a walk of its own, of all the bricks the bake changed.

### A sketched cut's release, measured as the window sends it (issue 397, 2026-12-31)

Not a change made for speed: the section above took the cut and the count of
its loose pieces out of the release, and `what_a_sketched_cut_costs`
(`app/sketch_cut_tests.rs`, ignored) went on timing the whole of it, since the
tests' helper for a release waits for the cut. It sends the release alone now,
and then frames until the cut is in place. Release, two runs one after the
other, each the worst of three; a cloud container of four processors, load 3.2
and 3.3 after:

| Drawn | The release, ms | Longest frame, ms | In place after, ms |
|---|---:|---:|---:|
| A straight line | 1.0, 1.0 | 0.2, 0.2 | 26, 23 |
| The bowed drag | 0.5, 0.5 | 0.2, 0.2 | 38, 35 |
| A loop, to its depth | 2.8, 2.7 | 0.2, 0.2 | 50, 46 |
| The same loop, through | 1.0, 0.8 | 0.2, 0.2 | 39, 36 |
| A jagged loop of 4001 points, to its depth | 12.4, 12.5 | 0.3, 0.5 | 189, 181 |
| A jagged open line of 3600 | 3.1, 3.1 | 0.3, 0.4 | 431, 439 |
| A slanting hatch of 80 strokes, through | 1.2, 1.2 | 0.2, 0.3 | 545, 556 |

The count of loose pieces, by a timer put in by hand and not kept, three runs
at load 3.2: 5.1 to 9.1 ms of the first four, 7.4 to 12.2 of the jagged two and
17.0 to 19.5 of the hatch, which leaves 39,987 of them.

Not done: the hatch is still over half a second in coming, with the status line
and Stop meanwhile. In a browser, which has no thread to give, the page waits
for the whole of it; that was not measured.

### A body taken apart beside the window (issue 667, 2026-12-25)

Split into loose parts, the split along the mask, Part with its keys and the
ring cut were each done in the press. They go the way of the merge now, above:
the press copies the body, the worker divides it and meshes the parts, one frame
puts them in its place (`hani-core/src/cut/apart.rs`, `app/apart.rs`). Split is
two such works, the walk that finds the parts and, once its card is answered,
the split. `what_the_operations_take` with these rows alone, release, before and
after by turns and three times over, load 2.1 to 2.8 on a cloud container of four
threads (Xeon, 2.1 GHz). Each figure's three runs are from least to most:

| | Longest message, before, ms | After | Whole, before, ms | After |
|---|---:|---:|---:|---:|
| A split into loose parts, the walk with it | 1815, 1903, 2362 | 5.9, 6.0, 7.1 | 2422, 2606, 3102 | 1779, 1996, 2071 |
| A split along the mask | 1601, 1644, 1659 | 5.9, 6.1, 6.2 | 1601, 1644, 1659 | 702, 727, 910 |
| A part, with keys | 1054, 1104, 1143 | 6.7, 6.8, 9.8 | 1055, 1105, 1144 | 1059, 1086, 1144 |
| A ring cut of an arm | 2838, 3131, 3244 | 6.2, 6.9, 9.5 | 2838, 3131, 3244 | 975, 1043, 1052 |

What is left of the longest message is nearly all the copy at the press. The two
splits are quicker as a whole because each part's paint was taken from the body
on one core, a brick after another, and is taken across the cores now
(`Volume::adopt_rgba`). The ring
cut's row is of three turns of its own, later the same day, against `main` with
the packed brick in it, load 2.0 to 2.6. Four fifths of it was the building of
its two bodies, on one core, with a look into a map for every voxel and a copy of
every brick (`Volume::severed_side`; a probe that is not kept, which took as long
on the window's thread, on another and on the long work's pool). It is across the
cores now, looks once a brick, and shares the bricks the cut leaves as they were.

`what_a_stop_takes`, the same machine, two runs, a stop at each tenth of the way
and the longest of the nine:

| The work | Whole, ms | From the stop to the worker's end, ms, at most |
|---|---:|---:|
| The walk for loose parts | 563, 632 | 5.1, 4.2 |
| A split into loose parts | 1199, 953 | 42.0, 26.7 |
| A split along the mask | 728, 843 | 20.8, 21.2 |
| A part, with keys | 1045, 1171 | 399.4, 375.1 |
| A ring cut of an arm | 1159, 1014 | 35.5, 36.6 |

Before the paint was asked in as well the two splits went on for 1,217 and 678 ms
(one run). Part does not ask while it looks for where its keys go, which is its
first third, and says 0 per cent for as long. The ring's walk asks, but nothing
says beforehand how far it has to go: it says 0 per cent for the first
half.

**Still in the press**, one run of each, the longest message, ms: a twist 5,038,
a bend 5,274, a taper 2,493, a bulk 11,137, a detail gain 2,965, a resize 292; a
shell 106,025, an extract 115,461, and one peeled off 117,298, nearly all of
these three their own arithmetic. The undo of a split, a part or a ring cut is
250 to 305, nearly all of it meshing.

### An export, beside the window (issue 518, 2026-12-30)

An export was one call on the thread that draws: the mesh, its check, its
thinning, its pictures, the file and its syncs. It goes the way of the merge
now: the press copies the document, which shares its bricks, and the worker does
the rest, the sync and the rename too (`app/exporting.rs`).
`what_an_export_costs` (`app/exporting_tests.rs`, ignored), release, on a cloud
container of four threads, one run of each, load 0.3 before the build of the run
before the change and 2.7 before that of the run with it, nothing else building.
The starting ball painted all over is 542,556 triangles, and at a third of the
voxel 4,884,732:

| | Held, before | At the press | Longest frame until it is there | There after |
|---|---:|---:|---:|---:|
| The ball: STL | 167.5 ms | 1.6 ms | 0.4 ms | 210 ms |
| OBJ | 500 ms | 0.4 ms | 0.1 ms | 375 ms |
| 3MF | 439 ms | 0.7 ms | 0.1 ms | 372 ms |
| PLY | 186 ms | 0.5 ms | 0.1 ms | 184 ms |
| OBJ with its picture | 1.8 s | 0.8 ms | 0.1 ms | 1.7 s |
| GLB | 3.7 s | 0.6 ms | 0.1 ms | 3.6 s |
| STL at *Standard* | 6.4 s | 0.7 ms | 0.1 ms | 5.7 s |
| GLB at *Standard* | 7.1 s | 0.5 ms | 0.1 ms | 6.8 s |
| At a third of the voxel: STL | 1.7 s | 4.5 ms | 0.1 ms | 1.6 s |
| OBJ | 3.3 s | 7.8 ms | 0.4 ms | 3.3 s |
| 3MF | 4.4 s | 10.8 ms | 0.1 ms | 4.3 s |
| PLY | 2.4 s | 5.1 ms | 1.5 ms | 2.2 s |
| OBJ with its picture | 16.6 s | 5.2 ms | 22.5 ms | 13.4 s |
| GLB | 26.5 s | 4.8 ms | 0.5 ms | 22.1 s |
| STL at *Standard* | 56.8 s | 9.4 ms | 2.3 ms | 58.8 s |
| GLB at *Standard* | 59.1 s | 5.7 ms | 10.1 ms | 57.9 s |

A frame here is what the application does for one and not the drawing of it: no
picture is drawn in a test. The export and the frames share the machine's four
threads, which is thought to be the two frames of 22.5 and 10.1 ms; it was not
looked into. Nothing was made quicker, nor meant to be. These are single runs,
and the whole took from 25 % less (OBJ of the ball) to 25 % more (its STL) than
the one call before; how far two runs of one build differ was not measured. Nearly all of an export at *Standard* is the thinning
(timed by itself after, 5.9 s for the ball and 54.2 at a third of the voxel),
whose first sweep over the edges is about four fifths of it and the next two
most of the rest (a probe that is not kept, on balls of 20 mm at 0.25 and 0.12
mm and at three tolerances). The percentage on the status line is told by those
shares.

### A model made ready, beside the window (issue 230, 2026-12-30)

The time went to the operation's own work, reading, parsing and voxelising a
mesh, all of it in one call on the thread that draws; the mend is the way the
long works go, and nothing was made quicker. `what_a_model_holds`
(`app/models/tests.rs`, ignored), release, on a cloud container of four threads,
load about 3, one run of each: a mesh of 303,420 triangles, a binary STL of 14.5
MB, taken in hand and dragged out on the starting ball at 0.25 mm. "Longest" is
the longest of the release and the frames after it, the landing among them; a
frame here is what the application does for one and not the drawing of it.

| | Held as it is taken in hand | Ready after | Longest, set down | Down after |
|---|---:|---:|---:|---:|
| Its own body, 16 mm, before | 576 ms | 577 ms | 501 ms | 501 ms |
| now | under 1 ms | 617 ms | 8 ms | 583 ms |
| Its own body, 35 mm, before | 516 ms | 517 ms | 822 ms | 822 ms |
| now | under 1 ms | 727 ms | 11 ms | 896 ms |
| Placed, 16 mm, before | 539 ms | 540 ms | 498 ms | 498 ms |
| now | under 1 ms | 525 ms | 6 ms | 603 ms |
| Placed, 35 mm, before | 525 ms | 526 ms | 868 ms | 868 ms |
| now | under 1 ms | 563 ms | 13 ms | 869 ms |

What is left of the longest is the landing: the undo entry, the meshes handed
on, and for one that is placed the join drawn. It grows with the shape, and a
shape larger than 35 mm or at a finer voxel was not timed.

### The mask at a vertex, blended (issue 743, 2026-12-24)

A vertex reads the mask from the eight voxels round it, as it reads the paint,
where it read one of them. Every brick of a ball 300 voxels in radius meshed on
one thread, 1,658 bricks with a surface and 1.86 million vertices, the median of
fifteen passes, by a probe that is not kept. `8a59b0fa` and the branch by turns,
three runs each on the laptop of the first tables, with cargo to itself, load 5
to 12 as each began. The least and the most of the three medians, ms:

| The ball | Before | After | A brick, after less before |
|---|---:|---:|---:|
| With no mask and no paint | 196 to 204 | 194 to 201 | nothing |
| A third of it masked, with a soft edge | 202 to 215 | 237 to 240 | 18 us |
| A swell of mask over all of it | 206 to 216 | 266 to 269 | 34 us |
| Painted in a checker, no mask | 344 to 352 | 330 to 331 | 9 us less |

The last column is arithmetic, of the middle one of the three. A stamp that
meshes 30 bricks of a masked body takes 0.5 to 1.0 ms more, over all threads
together (arithmetic). The paint gained because its eight voxels and where the
vertex is among them are had the quicker way that the mask now shares.

### A body that goes, and the ones that stay (issue 713, 2026-12-25)

Every brick of every body was marked for the remesh whenever a body left the
document or was moved by the gizmo, in case the mesh pool had refused some of
them while it was full. That is done only when the pool did refuse some now.
`what_the_operations_count` and `what_the_operations_take`, with thirteen rows
added: the ball at a quarter of its voxel, 4,610 dense bricks, painted all over
and half masked. Release, one run of each, load 1.5 to 2.6 on a cloud container
of four processors, which is not the machine of the first tables. There is no
graphics card in it, so the upload is in none of the times.

| Operation | Marked, before | After | Drawn differently | Whole, ms, before | After | Meshing, before | After |
|---|---:|---:|---:|---:|---:|---:|---:|
| A small body deleted beside the large | 21,626 | 0 | 0 | 321.5 | 26.9 | 290.9 | 0.0 |
| An undo of a small body added | 21,626 | 0 | 0 | 296.5 | 0.4 | 292.3 | 0.0 |
| A small body merged into the large | 21,962 | 596 | 212 | 337.7 | 83.1 | 277.6 | 16.0 |
| The large body merged into a small one | 23,293 | 21,587 | 4,223 | 641.1 | 611.6 | 338.2 | 293.0 |

The delete's 26.9 ms is a walk of the whole document, for its totals. In every
other row the counts are the same to the last figure, and the times of a row
that nothing changed differ by up to 28 in a hundred between the two runs.

**Left as they are**, from the run before:

| Operation | Marked | Drawn differently | By no body before | Whole, ms | Meshing, ms |
|---|---:|---:|---:|---:|---:|
| A split into loose parts | 22,522 | 4,459 | 2,179 | 2,217.0 | 305.7 |
| Its undo | 22,658 | 4,459 | 2,179 | 307.3 | 276.2 |
| A split along the mask | 25,267 | 6,114 | 4,128 | 1,447.9 | 415.9 |
| Its undo | 21,626 | 4,175 | 2,189 | 285.0 | 253.6 |
| A part, with keys | 43,252 | 5,595 | 3,719 | 1,167.4 | 401.4 |
| Its undo | 21,626 | 4,175 | 2,299 | 315.0 | 282.0 |
| A ring cut of an arm | 44,620 | 4,455 | 2,263 | 2,372.9 | 267.3 |
| Its undo | 22,310 | 4,411 | 2,219 | 344.8 | 311.5 |
| A resize | 21,626 | 4,175 | 4,175 | 351.5 | 289.8 |

*By no body before* is the meshes that no body had at that brick: what would
still be meshed if every mesh could go with its brick from one body to another.
A resize changes every mesh, for they are in millimetres. The splits, the part
and the ring cut are their own arithmetic: meshing is 11 to 34 in a hundred of
them, and about half of that could go. It would save the undos, and a large
body merged into a small one, 0.15 to 0.3 s each (arithmetic, from the counts),
for passing the pool's slots between bodies in order with what is queued.

### A brick at rest is packed (issue 674, 2026-12-24)

The project file wrote every brick of the shape whole, 131,072 bytes, though
most of a brick is the two constants inside and outside, and every brick of the
mask. Undo history held the shape as runs, and the mask and the paint whole.
All of this was taken on a laptop with a person at it (i7-10850H, 6 cores, 12
threads), in release, with the load said.

**Which coding.** Bytes a dense brick on average, how many times smaller that
is, and the time to pack and to read every brick on one core, in ms, best of 3,
load 4.8. *Runs* is a list of lengths and values, as the paint has; *lines* is
what was built: the two ends of the near values on each line of 32, and those
values as they are; *guessed* is lines with each value coded as its difference
from what its neighbours foretell. Every coding gave back every bit.

| Body (dense bricks) | Runs | Lines | Guessed |
|---|---:|---:|---:|
| An import of 1.8 million triangles (1,275) | 26,890, 4.9; 43, 22 | 16,402, 8.0; 41, 21 | 11,308, 11.6; 134, 110 |
| A long made-up sculpt (1,676) | 43,270, 3.0; 75, 35 | 28,159, 4.7; 54, 27 | 17,494, 7.5; 208, 179 |
| The bench's ball (3,153) | 25,377, 5.2; 132, 49 | 15,442, 8.5; 82, 43 | 9,249, 14.2; 258, 206 |
| A box (1,016) | 15,753, 8.3; 26, 10 | 666, 197; 18, 6 | not taken |
| A cut body (708) | 22,515, 5.8; 23, 10 | 14,099, 9.3; 20, 10 | 6,804, 19.3; 57, 43 |
| A real sculpt (335) | 34,557, 3.8; 14, 6 | 21,830, 6.0; 9, 5 | 14,508, 9.0; 35, 30 |

Lines are 1.54 to 1.64 times smaller than runs and no slower, so lines were
built. The guess is 1.4 to 2.1 times smaller again for three to seven times the
time. The largest brick in lines came to 132,650 bytes, more than whole, so a
brick that does not pack is kept whole.

**The file**, to and from memory: median of 7 in ms, before and after by turns
and each twice, load 4.3 to 6.6. The autosave is written by the same writer.

| Body | Bytes before | Bytes after | Save before | Save after | Open before | Open after |
|---|---:|---:|---:|---:|---:|---:|
| The import | 169,776,569 | 21,227,640 | 67.6, 67.4 | 30.2, 30.9 | 153.2, 151.6 | 75.8, 72.0 |
| The long made-up sculpt | 227,440,539 | 49,403,513 | 92.2, 90.7 | 56.9, 56.1 | 247.9, 243.2 | 127.8, 126.7 |
| The ball, masked and painted | 436,015,390 | 69,596,904 | 263.6, 260.8 | 220.7, 220.3 | 611.7, 609.4 | 347.3, 343.4 |
| The box | 133,211,861 | 721,981 | 54.9, 54.6 | 11.7, 12.1 | 144.8, 144.5 | 47.2, 47.2 |
| The cut body | 92,815,802 | 10,000,637 | 38.1, 38.4 | 14.8, 15.0 | 75.7, 75.0 | 17.2, 17.5 |
| The real sculpt, 1,363 bricks of paint | 61,803,818 | 25,208,731 | 80.8, 80.4 | 77.7, 76.9 | 128.5, 128.0 | 95.8, 94.8 |

The copy taken at the press of *Save*, on the thread that draws, is not touched
and reads the same: 0.2 to 2.8 ms.

**With one thread**, as the browser has, the same rows with
`RAYON_NUM_THREADS=1`: natively and not in a browser, which was not timed. Load
2.8 to 5.6.

| Body | Save before | Save after | Open before | Open after |
|---|---:|---:|---:|---:|
| The import | 65.8, 63.8 | 31.8, 35.2 | 153.5, 151.2 | 86.6, 91.9 |
| The long made-up sculpt | 92.6, 88.9 | 62.0, 65.3 | 247.7, 242.1 | 133.5, 145.7 |
| The ball, masked and painted | 272.4, 263.4 | 237.8, 219.5 | 618.5, 603.9 | 388.9, 357.8 |
| The box | 55.2, 53.5 | 12.5, 11.5 | 147.4, 143.5 | 52.0, 48.2 |
| The cut body | 38.2, 37.4 | 18.3, 14.8 | 75.9, 74.7 | 19.7, 17.7 |
| The real sculpt | 80.2, 78.9 | 86.1, 76.4 | 129.1, 127.0 | 114.2, 100.4 |

**The end of a stroke**, which files its undo entry on the thread that draws.
Packing all of it there was tried first and dropped: the shape's end was no
slower, but the end of a Mask stroke of 10 mm went from 9.3 ms to 68.7 and its
undo from 30 to 610. A mask's and a paint's bricks are handed to the history as
they are, which costs what it did, and packed behind the window after. `ends` of
`copy_costs`, a ball of 30 mm at 0.0625 mm (4,610 dense bricks), median in ms,
two turns each, load 1.6 to 9.6:

| Stroke | End before | End after | Undo before | Undo after | Undo once packed | Entry before, MB | Entry after, MB |
|---|---:|---:|---:|---:|---:|---:|---:|
| Draw, 3 mm | 7.8, 4.1 | 6.8, 8.0 | 76, 64 | 63, 68 | the same | 18.4 | 11.2 |
| Draw, 10 mm | 15.4, 10.5 | 12.7, 15.0 | 184, 174 | 147, 167 | the same | 60.2 | 37.7 |
| Mask, 3 mm | 6.0, 2.1 | 5.8, 5.3 | 12, 7 | 12, 6 | 14, 8 | 40.0 | 20.4 |
| Mask, 10 mm | 8.8, 4.5 | 9.5, 5.7 | 27, 20 | 28, 21 | 45, 41 | 256.7 | 159.6 |
| Paint, 3 mm | 4.8, 1.6 | 4.8, 1.3 | 14, 23 | 15, 9 | 18, 14 | 71.8 | 5.5 |
| Paint, 10 mm | 5.9, 6.1 | 6.2, 2.0 | 34, 32 | 29, 25 | 43, 43 | 187.0 | 14.7 |

Draw's two rows were taken again, 25 runs each, since the turns disagreed:
median 8.5 and 4.1 before against 6.9 and 6.9 after at 3 mm, 15.8 and 11.4
against 12.7 and 12.9 at 10 mm. The two turns of one build differ by more than
the builds do, so nothing is shown but that it is not slower beyond that. The
packing behind the window took 62 to 524 ms, and the longest a frame waited on
it was 0.72 ms.

### The mask's brush on one side, beside through (issue 695, 2026-12-25)

With *Through* off a stamp of the mask works out which voxels are on its side:
the slope of each voxel of the surface, and for those on no surface the nearest
one along a line. `what_one_side_costs` (`mask/one_side_tests.rs`), release,
the middle one of 13 stamps of each, by turns, voxels of 0.25 mm, three runs, a
cloud container of 4 processors at a load of 2.2 to 2.7. Through / one side, in
ms:

| Stamp | Ball, 20 voxels | Ball, 100 | Wall of 12, 20 | Wall of 12, 100 |
|---|---|---|---|---|
| Raise | 0.7 / 1.3, 0.8 / 1.6, 0.8 / 1.6 | 42.8 / 48.1, 45.6 / 52.0, 43.8 / 53.7 | 0.7 / 1.5, 0.8 / 2.0, 0.8 / 2.7 | 40.8 / 33.9, 40.8 / 34.0, 46.5 / 39.2 |
| Lower | 0.5 / 0.9, 0.6 / 1.1, 0.6 / 1.1 | 27.9 / 32.2, 28.2 / 31.4, 29.6 / 34.1 | 0.7 / 1.9, 0.7 / 2.0, 0.8 / 1.9 | 24.4 / 19.8, 25.6 / 21.5, 27.2 / 22.5 |
| Soften | 0.7 / 1.6, 0.8 / 1.7, 1.0 / 2.0 | 47.3 / 51.6, 48.1 / 56.4, 55.8 / 66.9 | 0.8 / 2.2, 0.9 / 2.4, 1.1 / 2.4 | 44.2 / 48.8, 49.6 / 50.7, 50.3 / 52.6 |

At 100 voxels one side is at most 11 ms the dearer, and on a wall raising and
lowering are the quicker for it, since the far half's bricks are left out.
Softening on the ball was 59 ms the dearer at first. Two things were in it, both
of them asking the same again. Each brick followed its lines out to the surface
a voxel at a time, where every brick of a column asks one surface brick the
same: the first and the last surface along each line of a brick are worked out
once a stamp, when first asked for. And each voxel at the face of a brick looked
the brick beside it up in a map: a brick has its six at hand.

Through lays what it laid before there was a choice, to the bit: the mask after
13 stamps, by its hash at every third voxel, in these six cases at both sizes,
against `main` at cb7edb81.

### A brick is opened at its first change, and a folder's result shares (issue 667, 2026-12-25)

An edit of the field made every brick it visited dense, and copied it for the
stroke's record, before it knew whether it would change it. The bricks it
visited, changed, and opened for nothing (tiles made dense, and dense ones),
counted by a probe that is not kept, on 473a6352, one stroke each at the
largest radius on the model of `what_the_operations_take`:

| Operation | Visited | Changed | Tiles opened for nothing | Dense opened for nothing |
|---|---:|---:|---:|---:|
| Draw | 1,170 | 313 | 788 | 69 |
| Smooth | 1,159 | 292 | 801 | 66 |
| Inflate | 1,371 | 1,046 | 271 | 54 |
| Move | 3,648 | 1,068 | 2,403 | 177 |
| A ball set down | 2,228 | 2,131 | 97 | 0 |
| A map set down | 1,216 | 832 | 336 | 48 |

Each brick is opened at its first change now (`volume/side_write.rs`, the mask's
and the paint's way), so the last two columns are nought by construction, and a
test holds it.

**A shape set down** was thought to mesh the body twice. The second time meshes
only what the bake changed: 850 bricks with a mesh, 46 ms, and 18,288 marks that
clear the folder's row. The first is the dear one, 373 ms: the body is meshed
again under the folder's row (one run, by a probe). That is as it was. But the
folder's result was written out again brick by brick where the shape is nowhere
near, and is the body's own bricks there now, shared.

`what_the_operations_take`, release, three runs of each by turns, load 1.4 to
2.3 at their ends on a cloud container of 4 processors, in ms, before and after:

| Operation | Whole, before | After | The field's visiting, before | After |
|---|---|---|---|---|
| A ball set down, 240 px | 1,540, 1,555, 1,556 | 1,182, 1,131, 1,253 | 920, 928, 920 | 464, 421, 502 |
| A map set down, at its largest | 445, 397, 483 | 412, 409, 487 | 263, 223, 288 | 237, 234, 286 |
| A revolve | 444, 442, 448 | 333, 342, 383 | 376, 377, 370 | 270, 275, 302 |
| Draw, largest | 269, 240, 229 | 237, 220, 265 | 117, 99, 98 | 104, 94, 112 |
| Smooth, largest | 196, 199, 179 | 204, 197, 180 | 65, 67, 61 | 74, 68, 61 |
| Move, largest, no mask | 1,441, 1,400, 1,563 | 1,509, 1,502, 1,591 | 1,102, 1,078, 1,185 | 1,176, 1,167, 1,224 |

The brushes gain nothing that shows here. In these three pairs two things came
out dearer, the unmasked Move's visiting, by 3 to 8 in a hundred, and the ball's
meshing, 434, 429 and 441 before and 499, 477 and 534 after. **Neither is the
change's**, looked into on 173e4732 with probes that are not kept:

- **The Move is level.** In the engine alone, 330 drags of 100 voxels of radius a
  run, three runs of each by turns: the least 34.8 to 35.5 ms before and 35.1 to
  35.3 after, the middle 42.3 to 45.3 and 40.4 to 44.6. The first drag of a
  stroke, which opens the bricks, is level too. In the application, its visiting
  took 1,065 and 1,150 ms before and 1,118 and 1,138 after. So what a
  brick is asked before it is opened does not show.
- **The ball's meshing is the same bricks**, 21,769 marked while it is held and
  20,752 at the bake, before and after. What moves its time is the memory the
  meshes are the first to touch. The body meshed under the folder's row took 417
  and 396 ms with 89,130 and 86,201 page faults before, and 334 and 368 with
  16,332 and 2 after. This time it was the quicker with the change, and in the
  engine alone it is level or a little quicker. Why the first three pairs had it
  the other way was not found: their faults were not counted.

**The same to the bit**, by a probe that is not kept: hashes of the field, the
mask, the paint, the undo entries and the bricks marked, over 12 random models
with three strokes for each brush, masked, inverted and painted among them, and
over 16 folders for each of Add, Cut and Keep, hard and soft, and their bakes.
All as on 173e4732. A displacement map was not among them.

**Tried and dropped:** the first form of the door called the edit from two
places, for the rows before the first change and for those after. A map's
visiting went from 212 to 252 ms to 400 to 421 (three runs), most likely since
its arithmetic was no longer made part of the loop. One call mended it.

### A folder's result is drawn with the meshes its rows have (issue 667, 2026-12-25)

A combining folder's result is drawn in place of its rows, and was meshed
whole when it came to be: for a shape first set down, the whole body again.
Since the section above, the result holds a row's own bricks where that row
alone reaches. A mesh reads its brick and the 26 round it, so where all 27 are
the very same bricks, the mesh is the same mesh.

**Counted first**, on b006fd55, by a probe that is not kept: the bricks of
results that were meshed and have a surface, and how many of them are a row's
own with the same neighbours. A ball set down on the model of
`what_the_operations_take`, bare, and one body put in a folder:

| Operation | Of results, with a mesh | A row's own |
|---|---:|---:|
| A ball set down | 4,892 | 3,941 |
| The set-down undone (a cancel) | 0 | |
| The bake | 0 | |
| A folder made: Add | 7,056 | 7,032 |
| A folder made: Cut | 2,164 | 2,164 |
| A folder made: Keep | 0 | |
| Combining turned on, or an ungroup undone | 2,164 | 2,164 |
| Combining turned off, or a folder ungrouped | 0 | |
| A folder's eye opened | 2,164 | 2,164 |

A redo of the set-down and an undo of the bake are as the set-down. A cancel
marks 18,622 bricks and all are clears, 4 ms. The bake meshes 962 bricks, all
of bodies, and by identity none is handed on: it writes them anew, though the
folder drew the same. That is left, at 47 ms.

**What is done.** `Document::take_handed_on` (`handed_on.rs`) takes such bricks
out of what is to be meshed, by which brick it is and never by its values. A
mesh is made of more than the field, so a brick is handed on only from a row
that is shown and added, whose mask stores nothing in the 27, and which shows
no finish; paint and creases come out the same from both. The renderer keeps
one mesh for the two (`MeshPool::hand_on`), and uploads nothing.

`what_the_operations_take`, release, three runs of each by turns, on a cloud
container of 4 processors at a load of 2.3 to 3.0, in ms, before (b006fd55) and
after. The model has a mask over part of it, so the second pair is the same
model with none:

| A ball set down, 240 px | Before | After |
|---|---|---|
| Whole | 956, 941, 957 | 813, 906, 817 |
| Meshing | 420, 423, 435 | 288, 346, 307 |
| Upload | 292, 290, 298 | 213, 226, 202 |
| Handed on, blocks | 0 | 1,953 |
| **No mask:** whole | 873, 970, 887 | 678, 706, 630 |
| Meshing | 369, 407, 380 | 163, 171, 137 |
| Upload | 296, 302, 289 | 106, 102, 107 |
| Uploaded, MB | 438 | 181 |
| Handed on, blocks | 0 | 4,373 |

The upload is lavapipe's, which is this machine's processor.

**A stroke on a row of a combining folder** is a row of the table now (*Draw,
3 mm, on a row of a folder*), since the section above changed what the folder's
result holds and did not time one. In ms, whole, three runs of each: before
that section (dd4cc5ef) 152, 145, 150; after it (b006fd55) 142, 147, 144. So it
got no dearer. In a second three by turns, b006fd55 against this: 147, 150, 116
and 146, 128, 127, which is level within what the runs differ by. 82 of its 924
blocks are handed on: a stroke's own bricks are near the other row here. It
costs more than the same stroke on a body in no folder (102 to 107 ms on
b006fd55) since the result is folded, meshed and uploaded besides the row.

**Found on the way, and mended:** with *Creases* on, a combining folder's
result had no mesh at all, so a folder, or a body with a shape set down on it,
went from the screen; and the result's paint was blended by equal weights where
a body's is weighed by where the vertex is, since issue 743, so the two were
drawn a little differently.

**Not done.** A masked brick is meshed for the result as before, since a result
shows no mask, and so is every brick of a row with a varnish, since it shows no
finish. The bake's 962 bricks. A row that cuts or keeps, whose mesh is drawn
see-through in its own right. And the graphics card's own time was not
measured: there is no card here.

### A Move ends with its paint whole (issue 754, 2026-12-25)

A Move copies paint from the nearest voxel and blends the field from the eight
round the place, so at the band's edge a voxel can come into the band with the
paint of one that is out of it, which is none. Later Moves draw it inward. Each
lock of a Move now ends with a carry of paint onto that material, once, at the
release or before the next lock.

**What it leaves bare**, by a probe that is not kept: a flat body painted all
over, voxel 1, Move at radius 20, 100 drags of up to 8 voxels at one place. Bare
voxels within 0.75 of the surface, of about 3,500, for two seeds:

| | Seed 1 | Seed 2 |
|---|---:|---:|
| No carry, as it was | 209 | 525 |
| The stamping brushes' carry, at the end of each drag | 41 | 75 |
| This one | 0 | 0 |

**What it costs**, on the large painted ball of `what_the_operations_take` (Move
at its largest, with a mask and without), release, 4 processors, in ms, by a
clock round the two calls that is not kept. The lowest and the highest, of as
many as the number in brackets:

| | On one core, load 3.4 | Across the cores, load 3.3 | Again, load 2.0 |
|---|---|---|---|
| The carry, with a mask, 3 a drag | 11.7 to 19.0 (9) | 6.1 to 10.9 (9) | 5.0 to 9.5 (18) |
| The carry, no mask, 1 a drag | 18.0 to 20.3 (3) | 8.2 to 12.6 (3) | 7.3 to 13.2 (6) |
| The remesh at the release | 4.9 to 6.1 (6) | 4.7 to 8.3 (6) | 4.5 to 7.3 (12) |
| **The two at a release** | 21.3 to 26.4 (6) | 12.7 to 20.9 (6) | 10.5 to 19.6 (12) |

One release of those 18 is over 20 ms, at 20.9. A lock made in the middle of a
drag has the carry in its event, and what that marks is meshed with the event's
own bricks.

So the search for what takes paint runs across the cores, for the stamping
brushes too, which share it. For those it is level: `what_carrying_paint_costs`,
two runs of each, 0.04 ms an event on one core and 0.08 across them at 3 mm, and
0.10 against 0.06 and 0.09 at 10 mm.

### The relief under a brush at a new place (issue 772, 2026-12-25)

The sponge and the drybrush show what they would catch from the rolling ball's
relief, which is worked out beside the window at each new place. The preview came
20 to 120 ms late, and at 0.15 mm a voxel the window's thread was held for up to
22 ms at a time.

**Where it went**, by clocks in `paint/far_field.rs` that are not kept:

- *Late:* the three floods of a job were 75 to 85% of it. Each node looked at 26
  others a pass, and for each looked up a point among tens of thousands. The
  bricks are shared and not copied, so copying was nothing. The voxels asked for
  beyond the ring are the ball's own margin, and are needed.
- *Held:* not the preview, 0.1 to 6 ms, but the question of which bricks a job
  reads, 12 to 15 ms: for each brick of the body, a look for each of the hundreds
  of places a chunk could be in.

So it was the relief's own arithmetic, which every reader of it pays, and it is
mended there.

**What changed:** a node keeps the place of its point beside the point's number,
and four nodes in a row are measured together; a block and what is round it are
gathered into one piece first, so that a row is never in two. The blocks a flood
covers are listed by the span each point's band covers, across the cores. A brick
is held against the box round all the chunks, and then against the chunks
themselves where they are fewer than the places. **No reading changed by a bit:**
every depth over 21 cases (a figure at 0.25 and 0.1 mm, a ball at 0.15, seven
balls each, whole and in pieces), before and after, by a comparison that is not
kept.

`HANI_SHAPE_HOVER=1 cargo run --release -p hani-core --example shape_costs`: 40
places 2 mm apart round a 30 mm ball, 4 processors, load 3. The middle of three
runs, before / after, ms. The last column is the most of the three:

| Voxel | Ring | Late, median | Late, most | The window's thread held, most |
|---:|---:|---:|---:|---:|
| 0.25 mm | 0.5 mm | 20 / 8 | 25 / 11 | 3.3 / 0.5 |
| 0.25 mm | 1 mm | 24 / 10 | 35 / 15 | 3.1 / 0.6 |
| 0.25 mm | 2 mm | 36 / 17 | 50 / 25 | 5.5 / 1.1 |
| 0.25 mm | 5 mm | 60 / 26 | 75 / 35 | 6.0 / 3.8 |
| 0.15 mm | 0.5 mm | 24 / 8 | 34 / 12 | 11.8 / 0.5 |
| 0.15 mm | 1 mm | 47 / 17 | 59 / 22 | 21.9 / 1.0 |
| 0.15 mm | 2 mm | 112 / 37 | 142 / 49 | 22.2 / 4.0 |
| 0.15 mm | 5 mm | 52 / 27 | 87 / 37 | 10.8 / 8.6 |

The other readers, by `HANI_SHAPE_ROUND_THREE=1` on the figure at 0.1 mm, two
runs of each, load 2 to 3:

| | Before | After |
|---|---:|---:|
| The whole body, a 1 mm ball | 423, 425 ms | 179, 178 ms |
| The whole body, a 0.5 mm ball | 1692, 1709 ms | 714, 773 ms |
| The chunks under a sculpt stroke, ready after its end | 346, 360 ms | 125, 140 ms |
| A 1 mm drybrush's first stamp, ready to lay | 123, 125 ms | 67, 68 ms |
| The most memory while the whole body is worked out, one run | 109 MB | 183 MB |

What is kept is the size it was; the memory is the places held by the node, 8 KB
a block and not 2, for as long as a flood runs.

**In a browser** it is no quicker, and at 0.25 mm somewhat slower: the review
timed every 13th chunk of a body one at a time, as the browser asks, as
WebAssembly under node, the middle of six turns: 751 ms before and 841 after
for a 0.5 mm ball at 0.25 mm, 1568 and 1839 for a 1 mm one, 373 and 428 for a
2 mm one, and at 0.15 mm 4947 and 4775 for a 1 mm one. The quicker question of
which bricks a job reads takes 0.8 to 1.0 ms a chunk back, which leaves about
5% and 13% for the first two (arithmetic). The whole of a smaller body in one
job had looked level: the same code as WebAssembly under node, a 12 mm
ball at 0.25 mm on one thread, was 1.20 to 1.24 s before and 1.22 to 1.43 after
for a 0.5 mm ball, 1.31 to 1.36 and 1.38 to 1.42 for a 1 mm one, 0.36 to 0.37 and
0.36 to 0.38 for a 2 mm one. Built with WebAssembly's vector instructions
(`-C target-feature=+simd128`), which the web build did not ask for then, it was
0.56, 0.65 and 0.17 s.

**The web build asks for them since 2026-12-27** (issue 803, `docs/WEB.md`). The
engine as WebAssembly under node 26 on the build machine, with and without, at
0.25 mm a voxel, the middle of five turns taken in turn, on balls with folds in
them:

| | Without | With |
|---|---:|---:|
| The relief of a 10 mm ball, 0.5 mm ball, two chunks a frame | 2193 ms | 935 ms |
| The same, 1 mm ball | 6063 ms | 2595 ms |
| Draw, 3 mm, 24 stamps with their remesh, a 30 mm ball | 29 ms | 25 ms |
| Clay, the same | 23 ms | 21 ms |
| Meshing the whole of that ball | 18 ms | 16 ms |
| Paint over a wash all over it, 24 stamps with their remesh | 528 ms | 526 ms |

Both builds made the same number of triangles in every row. The probe is not
kept. Not measured: a sculpt stroke over a wash, whose turn the probe's time ran
out before, and any of it in a real browser.

**Tried and dropped:** eight nodes a row left to the compiler, which measured
them one at a time and gained a fifth; and missing out, in the second pass at a
step of one, the blocks nothing had changed round, which gained nothing that
could be told from the noise.

**Not done:** the preview is still one to three frames late at a new place, and
shows nothing meanwhile, as before. Asking ahead for the chunks round the ring
would hide most of that, for work that is often thrown away.

### A coat that reads the relief (2026-12-31, issue 449)

Not a change made for speed. A spongechop kept out of a crease by the field's bend
at a voxel. It reads the crease a wash pools by now, so it wants the relief of the
whole body, which on a body nobody has painted a wash on is not there. It is
therefore laid beside the window, on a copy of the body, and is told and can be
stopped as the other long work is; the relief hears a stop between two of its floods.

The rest went the other way: a coat gathered the surface of every voxel of a brick,
on one core, and then laid. It lays as it walks now (`edit_paint_by_slope`), 64
bricks at once across the cores. `examples/coat_costs.rs`, a ball of 30 mm, four
threads, the least of three, with another build running beside it (load 3.4 to 6.5);
the range is of three runs:

| ms | 0.25 mm, before | after | 0.1 mm, before | after |
|---|---:|---:|---:|---:|
| Base coat | 145 to 155 | 15 to 42 | 902 to 956 | 96 to 226 |
| Zenithal | 185 to 200 | 34 to 76 | 1165 to 1227 | 218 to 486 |
| Spongechop, the shape read | 664 to 693 | 209 to 438 | 4046 (one run) | 1218 to 2754 |
| Spongechop, the shape not read | 659 to 699 | 1388 to 2063 | 3979 to 4297 | 6696 to 6725 |

All of a row's "before" held the window. After, the first two still do and the
spongechop does not, except in the browser, which has no thread to lay it beside.
"Read" is a relief the body has already, from a film or from a spongechop before:
the copy it is laid on is given it. What the frame that puts the coated body in place takes was not
measured.

**One walk over the voxels that hold paint** (`each_paintable`, `paint/field.rs`) in
place of the airbrush's, the decals' and Smooth's own. One of each on a ball of 15 mm
at 0.1 mm, the least of 25, in turn, twice at a load of 3.7: a spray of 8 mm 9.3 to
9.5 ms before and 9.5 after, a decal of 14 mm 11.8 and 12.3 to 12.5, Smooth at 7 mm
7.3 to 7.5 and 6.5 to 6.7. Two more turns of each at a busier moment lay on both
sides of each other. The probe is not kept.

### Films right in the first picture of a model opened (2026-12-26, issue 800)

A wash, a glaze or a contrast pools by the relief, which was asked for by the
first picture and worked out beside the window. So a project opened was drawn
with its films flat; its bodies had the usual *Pooling reach* until the next
frame, so a reach that was set threw the first answer away; and then a brick a
frame was put right.

`cargo run --release -p hani-core --example films_at_open -- FILE REACH POOLING`
opens a project and steps frames 16.7 ms apart as the application does. A painted
body of 840 bricks at 0.25 mm, two washes and a glaze over 287 of them, reach
2.9 mm, 12 threads, three runs. The time from the start of the first picture:

| | As it was | Settings and relief first |
|---|---:|---:|
| The first picture, a quiet machine | 166 to 176 ms, flat | 459 to 505 ms, right |
| Every film right, a quiet machine | 5635 to 5806 ms | 459 to 505 ms |
| The first picture, load average 8 to 9 | 239 to 590 ms, flat | 867 to 1592 ms, right |
| Every film right, load average 8 to 9 | 6298 to 8731 ms | 867 to 1592 ms |

Taken once more with what follows, load average 4 to 6: 494 to 506 ms, right, of
which the relief is 215 to 217.

**Only where a film reads it, and for a second at the most.** The first form
asked for the relief under every painted brick, and the review found what that
costs where a ground coat covers a fine body. A ball, its ground coat all over
and one wash 2 mm across, the relief before the first picture (each reading one
run, load average 4 to 8):

| Body, *Pooling reach* | Every painted brick | Where a film lies |
|---|---:|---:|
| 40 mm across at 0.1 mm, 1.0 mm | 965 ms | 46 ms |
| 40 mm at 0.1 mm, 0.5 mm | 2853 to 4396 ms | 118 ms |
| 40 mm at 0.1 mm, 0.25 mm | 3337 ms | 60 ms |
| 80 mm at 0.1 mm, 1.0 mm | 3917 ms | 32 ms |

The picture asks by the same rule now, so the work beside the window is less too.
A wash all over a fine body needs all of its relief, and there the second stops
it; the rest is worked out beside the window as before. A flood once begun is
not stopped, so it goes in batches. As many at once as seemed to fit was the
first form of that, and the review found it overrun, as chunks at the end of a
body are cheaper than those in its folds. A wash all over bodies at 0.1 mm,
1000 ms given, one run each, load average 4 to 8:

| Body, *Pooling reach* | As many as seemed to fit | Batches of 0.1 s, each at most twice the last |
|---|---:|---:|
| Ball of 40 mm, 0.5 mm | 2418 ms | 1040 ms |
| The same, 1.0 mm | 700 ms, all of it | 1009 ms, not all of it |
| Folds, 0.8 mm sheets in a 40 mm cube, 0.5 mm | 29045 ms | 1034 ms |
| The same, 1.0 mm | 3333 ms | 1030 ms |
| The folds on a 3 mm rod, 1.0 mm | 5176 ms | 998 ms |

The most the review found of the batches is the folds on the rod at a reach of
0.25 and 0.5 mm: 1217 to 1666 ms in eight runs.

The batches cost the body of the first table some of its time: 386 to 388 ms of
relief where one flood took 226 to 227 in the same minutes, and the first picture,
right, in 668 to 679 ms where it was 505 to 513. **Tried and dropped:** batches
of 0.2 s (323 to 328 ms there, but the folds up to 2680), and growth by 3, 4 and
8 with no limit of time to a batch (up to 6192).

Not timed in the application's window. In a browser, which has one thread, the
films are still put right as the shape is read: only the settings come first.

**Left as it was here:** one brick a frame, for the times films still wait (a
change of *Pooling reach*, the end of a stroke). One took a median 7 ms to put
together across every core and 2.5 to mesh, two 19 to 21 and 3 to 4, twelve 31
to 50 and 5 to 7, on a busy machine. A brick costs less since issue 238, and a
frame takes what it has room for since issue 936: the last section.

### What a Move costs, with a mask and without (2026-12-25, issue 503)

A Move warps its lock by the whole drag at every event, and visited nearly every
voxel of the ball to do it. At 6 mm on the ball at a quarter of its voxel, two
events a frame, 8.43 million voxels of the field were visited and 0.31 million
changed. So it was visiting first, which an engine door could take away, and
then doing the same work twice a frame. Three things were done:

- **An edit says by the voxel what it leaves alone, and is told what the brick
  holds** (`Leave` in `volume.rs`), at the mask's and the paint's doors as at
  the field's (since issue 860 all three are asked in one pass: the
  next section). Move is the first to use it there: the lock knows which blocks of
  4 voxels held one value (`brush/locked_fills.rs`), and a block that comes from
  one value and holds it is passed over. Blocks of 8 were tried and are slower.
- **Of the moves of one frame only the last drag is laid**, and any that uses
  its lock up (`Hani::move_to`): the next lays the whole drag anew.
- **What the paint is out by is worked out once**, as a lock is let go
  (`MoveStroke::leave_the_drift`).

`what_a_stroke_costs` with its sizes changed for the run, medians of three runs
by turns, release, four processors, load 2.9 to 3.6, before (f8117ce8) and after:
the edit of a frame in ms, median and 95th.

| | Before | After |
|---|---:|---:|
| 3 mm, no mask | 13.4, 15.7 | 3.5, 7.7 |
| 6 mm, no mask | 73.5, 91.1 | 10.7, 19.2 |
| 20 mm, no mask | 81.5, 96.3 | 11.9, 24.4 |
| 6 mm, half the ball masked, a soft edge | 63.5, 85.3 | 7.6, 34.5 |
| 20 mm, the same | 67.6, 98.7 | 8.4, 41.2 |
| 3 mm, partly masked everywhere | 35.2, 40.3 | 14.9, 28.7 |
| 6 mm, partly masked everywhere | 205.3, 244.8 | 61.6, 143.3 |
| 20 mm, partly masked everywhere | 217.9, 259.3 | 65.8, 154.7 |

`what_the_operations_take`, a painted ball, 52 messages, a frame after each, so
that the second of the three does nothing here; medians of three, load 1.4 to
2.7:

| Whole, ms | Before | After | The rest, before | After |
|---|---:|---:|---:|---:|
| Move, largest, over a mask | 2,414.8 | 997.0 | 308.2 | 119.2 |
| Move, largest, no mask | 1,684.5 | 639.2 | 267.8 | 42.4 |

The rest is where the drift was: 3.6 and 4.3 ms a message less (arithmetic).

**The aim, 20 ms a frame at 6 mm, is met** without a mask and with half the ball
masked, by the median. It is not by the 95th over a mask, nor at all where the
mask is partial at every voxel. There no block has one value of the mask, so its
pass visits every voxel in reach and blends it from eight: 78 of 146 ms with two
drags a frame, measured before the second of the three. And a lock is used up in
half the distance over a mask, so that more frames lay two drags and copy a lock.

**The paint is not `main`'s to the bit after a second lock.** What it is out by was
written at every event, also for a voxel that a later event left out of the band,
and a lock after that could read it. Neither is the nearer to where the material
came from. By a probe that is not kept, 150 bodies with one to three gestures of
four locks each: of the voxels within one of the surface 3,781 have another
colour, up to 159 of 14,803 in one body, and of those with paint on both sides
1,623 are nearer now and 1,649 were nearer before, 1.61 voxels off on average
either way. With several moves a frame the field can differ slightly as well: a
drag within a quarter of a voxel of the last one laid is passed over, and the one
before it may now not have been laid.

`benches/budget.rs` has a row for a Move over a mask at each radius, its mask
partial everywhere. On this machine it is within its budget at a radius of 12
voxels (1.7 ms by the 95th, of 4) and over at 40 (11.0 of 4) and at 80 (51 of 8),
where Draw, Smooth, Pinch and the plain Move are over as well.

### Where a Move's voxel comes from is worked out once (2026-12-30, issue 860)

A lock of Move wrote the field, then the mask, then each layer of the paint, and each
of these planned the bricks and worked out again where every voxel comes from: the
falloff of every copy of the brush, the mask, the drag. Over a mask with *Radial* 8
the mask's pass was 34 ms of a lock of 100. This is the engine's part, which one write
of all the grids takes away (`Volume::edit_together` in `volume/together.rs`): one
plan, one source a voxel, and each grid still visits only the voxels it asked for. And
a copy of the brush that does not reach the box being written is no longer asked about
at each voxel of it (`Warp::over`): most of eight round an axis do not. What a lock
leaves is the same to the bit.

One lock, radius 40 voxels, flat to 0.95 (the first row: not at all), the core alone, by
a probe since taken out, release, both versions built first and run by turns, three
times each, milliseconds, the lowest and the highest of three medians:

| | One thread, before | after | All threads, before | after |
|---|---:|---:|---:|---:|
| One brush, no mask | 7.6 to 7.7 | 8.2 to 8.3 | 2.2 to 4.4 | 2.0 to 4.9 |
| One brush, masked | 8.5 to 8.9 | 7.0 | 2.6 to 2.9 | 1.8 to 2.7 |
| *Radial* 8, no mask | 118 to 119 | 73 to 75 | 42 to 49 | 18 to 27 |
| *Radial* 8, masked | 143 | 78 to 79 | 56 to 71 | 22 to 26 |
| Three mirrors, masked | 126 to 129 | 95 | 36 to 42 | 28 to 33 |
| *Radial* 8, masked and painted | 260 to 261 | 173 to 177 | 126 to 175 | 67 to 117 |

The load was 2.4 to 6.6 on one thread and 5.0 to 7.3 on all of them. The gain with
copies and no mask is of copies that keep apart, as these do. With *Radial* 8 crowded
round the axis, where every copy reaches every box, the review of pull request 896 has
138 ms before and 141 after on one thread.

**One brush with no mask is slower.** It has nothing to share, and pays for the way the
rest is shared. By the table that is 0.6 ms a lock on one thread, which is about 1 ms an
event of the application, and on all threads it was lost in the noise. The review's
scene shows it there too: a ball of 15 mm on a lattice of 0.2, 60 locks of each by
turns, the medians, load 5 to 8 on all threads and 1.6 to 5 on one:

| A lock, no mask, ms | Before | After | |
|---|---:|---:|---:|
| 8 mm, flat to 0.95, all threads, two runs | 1.30, 1.26 | 1.40, 1.35 | 7 % |
| 8 mm, flat to 0.95, one thread | 5.81 | 6.52 | 12 % |
| 8 mm, curve to the middle, one thread | 6.09 | 6.81 | 12 % |
| 3 mm, one thread | 0.83 | 0.96 | 16 % |

In the application, a drag of 18 mm in events of 3 mm, a frame after each, a brush of
8 mm on a lattice of 0.2, flat to 0.95 over a mask, all threads, the median of 13 runs
by turns and the lowest and highest, load 5.2 to 8.8. "Waits" is how long another tool
does, chosen as the pen is lifted, for what the drag is still owed:

| | Before, ms | After, ms |
|---|---:|---:|
| One brush, an event | 18.4 (14.6 to 25.8) | 14.4 (12.9 to 23.7) |
| One brush, the frames owed after it (5 to 8) | 120 (56 to 168) | 79 (54 to 103) |
| One brush, another tool waits | 90 (44 to 137) | 68 (37 to 92) |
| *Radial* 8, the worst frame | 117 (81 to 190) | 83 (76 to 140) |
| *Radial* 8, another tool waits | 436 (330 to 612) | 306 (226 to 347) |
| Three mirrors, the worst frame | 148 (122 to 214) | 97 (75 to 162) |
| Three mirrors, another tool waits | 578 (476 to 724) | 408 (284 to 564) |
| One brush, curve to the middle, no mask, an event | 7.4 (4.6 to 14.2) | 8.1 (5.1 to 14.9) |
| The same, in events of 0.5 mm | 5.6 (3.1 to 7.6) | 5.4 (3.5 to 10.7) |

The issue has 1,207 and 1,724 ms for these waits, and no change since brought them
down: they are of one thread. The probe they are from ran under nextest, for which
`scripts/cargo-serial.sh` gives rayon one thread, and a window has them all. The same
probe as above on one thread (`RAYON_NUM_THREADS=1`), three runs of each by turns, load
1.5 to 3.5:

| On one thread | Before, ms | After, ms |
|---|---:|---:|
| *Radial* 8, another tool waits | 1,168 (1,159 to 1,177) | 730 (724 to 738) |
| Three mirrors, another tool waits | 1,649 (1,633 to 1,683) | 1,172 (1,172 to 1,183) |
| One brush, an event | 29.9 (29.7 to 30.3) | 25.4 (25.3 to 25.4) |
| One brush, curve to the middle, no mask, an event | 16.0 (15.9 to 16.2) | 17.5 (15.2 to 17.7) |
| The same, in events of 0.5 mm | 11.6 (11.5 to 12.0) | 12.6 (12.6 to 12.8) |

**Copies whose boxes meet at a corner** now lock as far round themselves as copies a
diameter apart or less always have. They did not, and voxels in such a corner were read
from past the copy, up to 1.8 voxels wrong (the review: *Radial* 4 gripped 1.45 radii
off the axis, a brush of 16 voxels). It is a lock that costs more and no event.
*Radial* 4 on a ball of 150 voxels, a brush of 40, no mask, release, 11 of each by turns
in one build, the medians in ms, load 3 to 5. "First" is a lock whose memory is new,
"again" one in the memory of the lock before it:

| Apart, in diameters | Curve, first, before | after | again, before | after | Flat to 0.95, again, before | after |
|---|---:|---:|---:|---:|---:|---:|
| 0.95, all threads | 12.2 | 12.5 | 2.8 | 2.8 | 2.3 | 2.2 |
| 1.01 | 2.1 | 12.3 | 0.9 | 2.7 | 1.9 | 1.9 |
| 1.1 | 3.4 | 17.5 | 1.5 | 3.1 | 2.1 | 2.4 |
| 1.3 | 3.3 | 17.5 | 1.6 | 3.3 | 1.9 | 2.3 |
| 1.45 | 3.1 | 3.5 | 1.6 | 1.5 | 2.1 | 1.9 |
| 1.1, one thread | 4.2 | 14.5 | 3.5 | 5.8 | 3.5 | 3.6 |
| 1.3, one thread | 4.1 | 15.1 | 3.4 | 6.3 | 3.3 | 3.6 |

On one thread an event is within 0.8 ms of what it was in every row, of 28 to 43. The
boxes of *Radial* 4 along the lattice part at 1.41 diameters; in a turned frame two can
meet at up to 1.73 (arithmetic).

**What is left of a lock,** with *Radial* 8 over a mask: 6 to 7 ms of 22 to 26 are the
copies it reads from, and the rest is the warp itself. With paint the copies are 27 to
43 ms and what the paint is out by, worked out as the lock is let go, 12 to 22.

**Tried and dropped:** one warp for the whole drag in place of locks. Traced back
through the drag at each voxel it was 2,779 ms an event over a mask, flat to 0.95; as a
map carried from event to event 21.6 ms for one brush, with no undo, paint or remesh in
it, about 1,040 ms for the drag with *Radial* 8 by arithmetic where the locks took at
most 1,170, and slower than the locks on the plain curve. Writing a voxel at a time in
place of a row was 7.7 ms against 7.5 for the warp of one brush.

### What sculpting on a painted model costs (2026-12-27, issue 238)

Reported by the maintainer: sculpting lags on a painted model beside a plain
ball. A new measurement, `what_a_stroke_on_paint_costs` (`app/replay.rs`), lays
one stroke on a project given to it, on the same with its films hidden, on the
same with no paint, and on a plain ball of its voxel size. The project is one of
the maintainer's, 0.25 mm a voxel, 335 dense bricks, two washes and a glaze over
its paint, and is not in the repository.

**Where the time went:** 64 of 70 ms a frame on putting the layers together. A
brick that was marked had its whole stack put together, 32,768 voxels with a
crease for each that a film lies on, and a stamp marks the bricks round the one
it is in as well, for the mesh. That is visiting voxels that do not change, and
every brush and every paint tool paid it, so it is mended where they share it
(issue 667): the box of voxels a write changed, which every write works out
already, is kept with each marked brick (`volume/dirty.rs`). Only those voxels,
and the one round them that a crease is read from, are put together again, in the
brick that is there, its rows across the cores. A mask is no part of the paint
and marks the mesh alone.

Release, 12 threads, a 3 mm brush, ms a frame. Before is one run at a45e2e49,
load 7; after is the span of four runs, load 3 to 7, the last of them on the code
as it landed.

| | Frame, median, before | After | On paint, median, before | After |
|---|---:|---:|---:|---:|
| Draw, as it is | 69.7 | 14.7 to 18.0 | 64.5 | 9.1 to 10.8 |
| Draw, films hidden | 9.3 | 3.6 to 6.6 | 4.6 | 1.0 to 1.9 |
| Draw, no paint | 3.8 | 2.4 to 5.9 | 1.7 | 0.5 to 0.9 |
| Draw, a plain ball | 0.7 | 0.6 to 1.0 | 0 | 0 |
| Smooth, as it is | 75.3 | 39.3 to 50.2 | 50.8 | 7.6 to 14.9 |
| Smooth, films hidden | 33.7 | 22.2 to 22.6 | 4.0 | 1.4 to 1.5 |

The longest frame of Draw as it is went from 209 to between 75 and 114 ms; it is the first,
with 29 stamps in it. After the stroke the films under it are put together again
as their relief arrives, a brick a frame: 7.3 ms at the median and 39 at the worst
before, 3.9 to 8.1 and 17 to 23 after.

**A whole stack put together again**, which a change to a layer does and a stamp
does not, is level with films and slower without.
`what_putting_the_layers_together_costs`, the least of 15, by turns with the
commit before, one round:

| Stack | One thread, before | After | 12 threads, before | After |
|---|---:|---:|---:|---:|
| Half a coat of paint over it | 16.4 ms | 23.4 ms | 2.9 ms | 4.2 ms |
| And a gloss varnish over all | 23.6 ms | 32.1 ms | 4.3 ms | 5.9 ms |
| A metal, half a coat of glaze over it | 133.0 ms | 129.0 ms | 25.8 ms | 26.9 ms |
| And a gloss varnish over all | 124.0 ms | 132.6 ms | 27.9 ms | 26.8 ms |

It was 28.0 and 41.4 ms for the first two on one thread until the layers were
read a row at a time and the blend was inlined.

**Tried and dropped:** the field for a crease read from bricks looked up once
(`Near`), and the light of a film's own colour from a table. Both give the same
paint, and together they took nothing off that shows: 1161 ms on paint over the
stroke against 1127.

What was left then of a frame of Draw was the films' own arithmetic, about half
of it the crease of a voxel and half its blend. The browser has one thread and
was not measured.

**Taken again on 2026-12-31**, at 3cfc4407, release, 4 cores and no graphics
card. The aim of issue 238 is 5 ms a frame at the most on the relief, or on
putting a film together again. `shape_costs` with `HANI_SHAPE_ROUND_THREE=1`, on
its figure of 30 mm at 0.1 mm a voxel, three runs, load 2 to 3, after a local
sculpt stroke over a wash:

| | When the ticket was opened, 12 threads | 2026-12-31, 4 cores |
|---|---:|---:|
| On the relief, the longest frame | not kept | 0.16 to 0.21 ms |
| Putting the wash together again, the longest frame | 17.5 ms | 3.5 to 4.6 ms |
| The wash is whole again, after the stroke's end | 1010 ms | 703 to 733 ms |

So the aim is met on that figure, and that says nothing of a larger model with more
films over it.

A frame of a stroke, by `what_a_stroke_on_paint_costs`. With no project named it
now strokes a figure of its own (`testing::painted_figure`): 75 mm at 0.25 mm a
voxel, 145 dense bricks, a light coat, two washes and a glaze. It is a smaller
model than the project of the table above, so that the two tables are not a
before and an after. The middle of five runs, and their span, load 1.7 to 3.4, a 3 mm
brush, ms a frame:

| | Frame, median | On paint, median | Longest frame |
|---|---:|---:|---:|
| Draw, as it is | 5.1 (5.0 to 7.4) | 3.0 (3.0 to 4.5) | 31 (30 to 42) |
| Draw, films hidden | 3.3 (3.0 to 4.3) | 1.4 (1.3 to 1.7) | 18 (17 to 22) |
| Draw, no paint | 1.4 (1.2 to 1.7) | 0 | 12 (11 to 16) |
| Smooth, as it is | 13.0 (12.9 to 15.4) | 3.8 (3.4 to 4.2) | 135 (118 to 144) |
| Smooth, films hidden | 11.1 (10.9 to 12.3) | 1.6 (1.6 to 1.8) | 114 (105 to 123) |

**While the stroke is down, only what a mesh reads.** A mesh reads the paint of the
eight corners of each cell the surface is in, and of the voxels a stroke of Draw put
together with a film in them those were 36 in a hundred (counted, on the figure). So
in and beside the bricks a stroke has written, a film is put together there alone
until the stroke ends (`mesh::lines_read`); its end has the whole of it put together
again as before, since the relief under it is worked out anew. What is drawn of the
body is the same to the bit. A combining folder's result, whose surface is not the
body's own at a joint, may show the film there late until the stroke has ended.

The large project of #807, by the lead: release, 12 threads, load 8 to 12, a 3 mm
brush, three runs of each by turns, ms, each run:

| | Before | After |
|---|---:|---:|
| Draw, a frame, median | 21.5, 18.6, 20.8 | 11.6, 13.1, 10.1 |
| Draw, on paint, median | 10.6, 8.5, 10.7 | 3.6, 4.1, 3.2 |
| Draw, the longest frame | 106 to 112 | 89 to 94 |
| Smooth, a frame, median | 39.6, 39.4, 43.3 | 30.4, 32.5, 32.6 |
| Smooth, on paint, median | 9.8, 8.1, 9.9 | 3.0, 3.3, 3.3 |
| Smooth, the longest frame | 265 to 266 | 247 to 255 |
| Smooth, the stroke's end, its undo entry | 4.4, 4.6, 2.2 | 7.0, 7.2, 7.7 |

The figure, on the 4 cores and by the five runs above, the middle and the span:

| | Before | After |
|---|---:|---:|
| Draw, a frame, median | 5.1 (5.0 to 7.4) | 4.4 (4.1 to 5.5) |
| Draw, on paint, median | 3.0 (3.0 to 4.5) | 2.3 (2.1 to 2.7) |
| Smooth, a frame, median | 13.0 (12.9 to 15.4) | 12.3 (11.6 to 12.8) |
| Smooth, on paint, median | 3.8 (3.4 to 4.2) | 2.6 (2.5 to 2.8) |
| Smooth, the stroke's end, its undo entry | 5.6 (5.1 to 7.3) | 5.5 (4.9 to 6.7) |

**The end of a stroke of Smooth is 3 to 5 ms longer on the large project, and why is
not known:** nothing in it was changed, and on the figure it is what it was.

**Issue 238 stays open.** On the large project what a frame spends on paint is within
5 ms at the median and not at the 95th percentile, which is 7 to 11. After the stroke
nothing changed: 224 to 229 frames until all is right, a median 8.2 to 8.8 ms and 21
to 31 at the worst. The browser was not measured.

### What is behind the side a stamp is on (issues 706 and 773, 2026-12-29)

Paint is asked for more than the way a surface faces where some of it is turned
away from the stamp (`brush/behind.rs`). A ball of 400 voxels across, a wall 8
voxels through, and a saw of ridges 34 voxels high on a deep block, 0.1 mm a
voxel, one stamp a stroke; medians of 12, by turns with the rule as it was in one
release build, in milliseconds. A container with 4 cores and no graphics card,
under a load of 2.6 to 3.2. The mask is its brush with *Through* off.

| | Loaded, before | After | Smooth, before | After | Mask, before | After |
|---|---:|---:|---:|---:|---:|---:|
| Ball, radius 12 voxels | 0.31 | 0.44 | 0.55 | 0.64 | 0.90 | 1.0 |
| Ball, 48 | 2.5 | 2.9 | 3.8 | 4.1 | 7.7 | 8.0 |
| Ball, 100 | 9.9 | 11.6 | 15.9 | 17.8 | 43.3 | 43.7 |
| Wall, 12 | 0.32 | 0.43 | 0.51 | 0.62 | 1.1 | 1.2 |
| Wall, 48 | 2.6 | 3.3 | 5.0 | 5.3 | 5.5 | 5.9 |
| Wall, 100 | 10.9 | 12.9 | 19.3 | 22.0 | 23.9 | 25.4 |
| Saw, 12 | 0.30 | 0.42 | 0.49 | 0.62 | 1.4 | 1.5 |
| Saw, 48 | 3.6 | 19.8 | 6.1 | 21.6 | 8.9 | 24.5 |
| Saw, 100 | 15.6 | 101 | 29.6 | 117 | 41.7 | 116 |

With mirrors on, the second stamp of a loaded stroke, medians of 7 in the same
build, on forms that are the same on both sides of x and of y:

| Radius 48, then 100 | No mirror, before | After | X, before | After | X, Y and Z, before | After |
|---|---:|---:|---:|---:|---:|---:|
| Flat | 2.3, 8.4 | 2.8, 10.7 | 4.5, 16.5 | 6.2, 19.1 | 16.1, 68.4 | 23.3, 72.9 |
| Wall of 8 voxels | 3.0, 14.4 | 3.8, 14.5 | 6.4, 23.6 | 8.3, 26.5 | 27.6, 105 | 34.1, 105 |
| Ridges of 66 degrees | 4.8, 19.8 | 16.9, 63.4 | 10.2, 42.2 | 22.9, 96.1 | 38.6, 173 | 77.2, 325 |
| Saw | 3.6, 13.9 | 20.8, 100 | 8.2, 30.9 | 27.6, 112 | 29.5, 119 | 72.0, 314 |

The same of Smooth:

| Radius 48, then 100 | No mirror, before | After | X, before | After | X, Y and Z, before | After |
|---|---:|---:|---:|---:|---:|---:|
| Flat | 3.3, 13.2 | 3.7, 13.9 | 5.8, 23.6 | 8.0, 25.7 | 17.4, 70.3 | 25.8, 78.1 |
| Wall of 8 voxels | 4.9, 21.2 | 5.5, 26.0 | 11.2, 45.1 | 12.6, 45.9 | 42.6, 176 | 50.4, 179 |
| Ridges of 66 degrees | 7.4, 30.8 | 16.7, 73.1 | 16.6, 66.0 | 29.6, 111 | 58.0, 242 | 92.7, 377 |
| Saw | 5.8, 23.7 | 22.0, 98.3 | 12.5, 47.2 | 32.3, 131 | 46.0, 184 | 84.2, 344 |

On open ground, and on a flat wall, it is one look at the way the surfaces face,
at the voxels beside the surface alone. On the saw nearly half of what is under
the brush is turned away, and the cost is the line let through the form from
each cell of it: of 92 ms at 100 voxels some 10 were the way over the surface
and 59 the rest (measured in the test profile). A mirror's twin has the answer
of the first twin round which the model is the same to the bit, so it is worked
out once for a form that is mirrored, and again for each twin where it is not.
Whether it is, is found once for a brick and kept while the shape stays as it
is: by the stroke, of paint, of Smooth and of the mask. **Not met:** 15 to 20 ms
a stamp at a radius of 100 voxels on such shapes. The next part
takes it to between a half and two thirds, after the first stamp of a stroke.

**Tried on the way:** the first form asked each voxel by itself and took 109 ms
on the wall at 48 and 464 at 100, and 1282 on the saw at 100. A cell of the
drawn surface answering for the six or so voxels over it, the eight corners of a
cell read from one brick, and what is wholly turned away and out of reach not
asked at all brought it here.
A flat wall was asked too, 32.7 ms a stamp at 100 voxels, until it was seen that
of two surfaces back to back one is always more than 60 degrees from the stamp or
turned right about and got to over one that is not.

**Kept from stamp to stamp (issue 839, 2026-12-30).** Neither paint, Smooth nor the
mask changes the shape, so what the shape alone says is kept: which cell of the
surface a voxel is of, and where the line in from it comes out
(`brush/behind/kept.rs`). What a stamp reaches is found by rows of 32 cells
(`brush/behind/reached.rs`). `what_ridges_cost`, a stroke of 8 stamps 0.15 of a
radius apart, 0.1 mm a voxel, release, medians of 5 strokes, five runs of each by
turns, 4 cores and no graphics card, load 1.2 to 3.8. The stamps after the first, in
ms:

| Radius 100 voxels | Flat, before | After | Ridges of 66 degrees, before | After | Saw, before | After |
|---|---:|---:|---:|---:|---:|---:|
| Loaded | 20.2 to 25.2 | 20.5 to 23.9 | 147 to 162 | 71 to 85 | 110 to 136 | 60 to 72 |
| Loaded, X and Y | 79 to 86 | 72 to 81 | 402 to 429 | 218 to 257 | 318 to 335 | 184 to 213 |
| Smooth | 30.1 to 33.7 | 28.1 to 34.6 | 150 to 169 | 82 to 99 | 124 to 144 | 68 to 82 |
| Drybrush | 35.5 to 39.3 | 32.5 to 40.4 | 192 to 203 | 106 to 126 | 140 to 166 | 89 to 98 |

| Radius 48 voxels | Flat, before | After | Ridges, before | After | Saw, before | After |
|---|---:|---:|---:|---:|---:|---:|
| Loaded | 3.9 to 5.2 | 4.2 to 4.8 | 42.0 to 45.5 | 17.8 to 22.6 | 29.2 to 32.3 | 17.0 to 19.8 |

A brush of 12 voxels, four runs of each by turns, load 1.4 to 3.8:

| Loaded | Flat, before | After | Ridges, before | After | Saw, before | After |
|---|---:|---:|---:|---:|---:|---:|
| The first stamp | 0.8 to 1.1 | 0.5 to 1.4 | 2.4 to 3.2 | 2.9 to 3.6 | 1.4 to 2.0 | 1.9 to 2.0 |
| The others | 0.5 to 0.6 | 0.4 to 0.6 | 2.4 to 3.2 | 1.7 to 2.5 | 1.7 to 1.9 | 1.3 to 1.6 |

The first stamp of a stroke has nothing kept: at 100 voxels it is 96 to 118 ms on the
saw before and 102 to 120 after, and 136 to 144 and 107 to 133 on the ridges. At 12 it
was twice as dear at first (2.9 to 3.6 ms on the saw). Bricks that the stamp's box cuts,
which are most of a small one's, were read whole and then again cut; the ways every
block of a brick leans were found, asked for or not; and a dozen bricks were shared out
across the cores, which cost more than reading them, as it did the search below.

Held of the bricks under the last stamp, until the next or the end of the stroke: 62 MB
on the saw at 100 voxels and 75 on the ridges, and 124 and 151 with X and Y (counted),
besides 16 KB a brick with surface in it for the rows of cells (arithmetic). The catch
preview holds the same while it is shown.

**Where the time went:** of some 95 ms in the question on the saw at 100 voxels 19
were what is reached, on one core. The rest was some 300 ms of processor time, of
which the lines were only about 125 and finding each voxel's cell most of what was
left. **Not met:** within 20 ms of open ground. It is some 37 to 51 over. In a run of the
release build with a print round each part some 7 ms of a later stamp were what is
reached and 15 to 24 the marks. The rest, some 30, is the painter's own, which has
more surface under the brush there than on the flat.

**Tried on the way:** asking whether the brush gets to a voxel before which way it
faces was slower, as nine in ten do. A voxel as near to two cells was first asked
again at every stamp, which on ridges along the lattice is many: both are kept now.

**The search for paint to carry on one core.** A few bricks shared out across the
cores cost more than looking through them. A coated ball at 0.1 mm a voxel, three
stamps of Draw and one search, medians of 40 by turns, load 1.5 to 2.7:

| Radius, voxels | Bricks in the box | Shared out | One core |
|---:|---:|---:|---:|
| 3 | 1 | 0.12 ms | 0.01 ms |
| 6 | 2 | 0.32 | 0.05 |
| 9 | 8 | 0.61 | 0.33 |
| 12 | 18 | 0.78 | 0.63 |
| 18 | 27 | 1.29 | 1.39 |
| 24 | 27 | 1.54 | 2.23 |
| 48 | 125 | 3.5 | 7.1 |

So it is shared out from 27 bricks. Stopping at a surface turned away costs
the search nothing that shows up to a radius of 12 voxels, and 1.1 to 1.3 ms, 1.2
to 1.5 and 2.7 to 3.2 at 18, 24 and 48.
That was one layer on a ball. On a painted model it doubled the search, which
issue 935 mended:

**The search for paint to carry asks less (issue 935).** Said by the maintainer:
*"Larger brush sizes seemed to have gotten slower especially for large brushes."*
Stopping at a surface turned away (`cb8dcb0b`) took the slope of the field, six
reads, at each of the 14 steps of every search, in every layer again. Counted over
one stroke on a painted model of 335 dense bricks, as it is:

| | Inflate, 12 mm | Clay strips, 12 mm |
|---|---:|---:|
| Voxels new to the band | 30,501,894 | 1,498,502 |
| Searches, one a layer | 66,822,474 | 7,792,517 |
| That found paint | 17,672,257 | 509,572 |
| Slopes read | 802,690,549 | 104,860,442 |
| That stopped a search | 91,891 | 125,547 |

So 74 and 93 searches in 100 found nothing and walked all 14 steps to say so, and
one slope in about 8,700 and one in about 840 stopped a search. Now the paint is looked at
first, and the slopes are read only as far as paint was found and once for all
layers; the steps are worked out once a voxel; and where 1,024 voxels or more of a
brick ask a layer, those with no paint within reach are left out, a row at a time.
The paint is the same to the bit, by the tests that carry it a voxel at a time.

`what_a_stroke_on_paint_costs`, ms over the whole stroke, 8 cores, the machine held
for it, load 4.4 to 6.3. `f49bbfca` is from before the stop; it ran once with each
of the other two, which ran twice:

| Search for paint | `f49bbfca` | Before | After |
|---|---:|---:|---:|
| Clay strips, 12 mm | 544, 551 | 1072, 1007 | 107, 124 |
| its films hidden | 470, 510 | 1086, 1104 | 69, 93 |
| Inflate, 12 mm | 3893, 4260 | 7789, 7712 | 1304, 1310 |
| its films hidden | 4057, 4016 | 7919, 7454 | 1190, 1350 |
| Smooth, 8.7 mm | 239, 259 | 363, 361 | 146, 155 |
| its films hidden | 202, 224 | 363, 363 | 137, 140 |
| Draw, 3 mm | 145, 186 | 239, 235 | 162, 195 |
| its films hidden | 102, 90 | 236, 224 | 115, 124 |

| Whole frames | `f49bbfca` | Before | After |
|---|---:|---:|---:|
| Clay strips, 12 mm | 2900, 3460 | 2132, 2027 | 1253, 1319 |
| its films hidden | 2525, 2805 | 1943, 2005 | 1001, 1058 |
| Inflate, 12 mm | 12416, 13865 | 11032, 11042 | 4245, 4255 |
| its films hidden | 6090, 5985 | 10057, 9641 | 2798, 2921 |

The longest search of a Clay strips stroke went from 315 to 366 ms to 43 to 45,
and with its films hidden from 345 to 348 to 19 to 44. A small brush with its films
hidden is still a little over `f49bbfca`: 115 to 124 ms a stroke and not 90 to 102.

Smooth and Draw came out of those runs with longer whole frames than before, so the
review of pull request 939 took the two searches by turns from one binary, the
machine held, load 3.7 to 11.5. Medians, ms a stroke, the films showing:

| | Pairs | Search before | After | Whole before | After | Whole shorter after |
|---|---:|---:|---:|---:|---:|---:|
| Smooth, 8.7 mm | 6 | 486 | 168 | 5860 | 5402 | 6 of 6 |
| Draw, 3 mm | 6 | 365 | 259 | 1286 | 1340 | 2 of 6 |
| again | 4 | 347 | 216 | 1256 | 1150 | 3 of 4 |
| again | 14 | 371 | 246 | 1293 | 1276 | 8 of 14 |

So Smooth is quicker, and Draw at 3 mm is the same as far as that can show: what its
search saves goes again outside it, and why is not known.

**Tried on the way:** leaving out what is out of reach in every brick, however few
voxels ask, took Draw at 3 mm from about 235 to between 550 and 743 ms, as it reads up to 6,348 rows
of a layer. Never leaving it out took Inflate 2,006 to 2,065 ms. From 256, 1,024 and
4,096 voxels the large brushes did not differ by more than they do from run to run,
and Smooth was quickest from 1,024. Packing a row's bits eight voxels at a time
gained nothing. Rounding a step to its voxel without a call is worth about a quarter
of the search: Inflate took 1,589 to 1,740 ms with `round`, and 1,214 to 1,313
without.

`HANI_COST_BRUSHES="Clay strips:12,Inflate:12"` gives that measurement its brushes
and their sizes in mm; left out, they are Draw and Smooth at 3.

**A mirror's twin, and what it asks (issue 730).** Each read of the field under a
twin went through a matrix, six a voxel for its slope, and before that a copy of
the field was taken for them. The walk has the voxel's value and slope at hand,
and turned to the stamp's side they are the stamp's to the bit, so no twin, and no
stamp, copies the field any more. A drybrush and a sponge, 0.25 mm a voxel, one
stamp and the same with X on, by turns in one process, medians of 10 and three
runs of each, load 1.4 to 3.8, 4 cores; the twin is the two less the stamp:

| | Stamp, before | After | Twin, before | After |
|---|---:|---:|---:|---:|
| Ball, 40 voxels | 5.3 to 6.5 ms | 5.1 to 6.1 | 6.2 to 7.6 | 4.9 to 6.2 |
| Ball, 100 | 38.6 to 44.0 | 36.3 to 41.8 | 40.0 to 49.0 | 29.9 to 39.1 |
| Rough, 40 | 5.6 to 7.3 | 5.3 to 6.1 | 5.6 to 8.0 | 5.1 to 6.6 |
| Rough, 100 | 88.8 to 95.6 | 81.4 to 85.3 | 41.0 to 54.0 | 31.8 to 37.3 |

On the rough form a twin costs less than its stamp, which works out the ball for
the both of them. How far round a place the model must be alike for that is now
how far the ball really reads (`field_read_within`), and asked of voxels where it
was asked of whole bricks: 67 voxels where it was 78 for a ball of 20
(arithmetic).

**The catch preview with symmetry (issue 261).** `what_the_catch_costs`, release,
the edge of a box at 0.25 mm a voxel, three runs, load 2.9 to 3.1, ms a pointer
move:

| Brush | No mirror | One plane | Three planes |
|---:|---:|---:|---:|
| 2 mm | 0.20 to 0.21 | 0.49 to 0.62 | 1.01 to 1.13 |
| 5 mm | 1.11 to 1.37 | 2.12 to 2.23 | 4.70 to 5.05 |
| 10 mm | 3.35 to 3.73 | 5.79 to 6.32 | 17.0 to 17.2 |

Where twins overlap, the average of the most that any lays is worked out in 16
steps. By turns with a build that took the most of their averages, that is 15.2
to 15.7 ms before for the last, and no difference that shows in the others.

### The light on a drawn vertex, read a voxel wider (issues 251 and 178, 2026-12-30)

Every vertex the window draws is lit by the field a voxel either side of it, where
the mesher's own normal reads one cell; and *Creases* is read at the vertex, where
it was read at the middle of its cell. One brick on one core, a ball of 30 mm at
0.25 mm a voxel with 400 dabs of Clay on it, 408 bricks and 298,192 vertices,
medians of 20 by turns, three runs of each build (`main` at abe250ed):

| Microseconds a brick | Before | First written | Bricks round it looked up once | A row of four at a time | As it is |
|---|---:|---:|---:|---:|---:|
| Creases off | 82 to 88 | 161 to 171 | 148 to 155 | 136 to 141 | 108 to 110 |
| Creases on | 149 to 160 | 181 to 188 | 168 to 172 | 153 to 158 | 122 to 124 |

The last step writes the twelve rows out with no loop, leaves out the second
differences where no crease is shown, and reads a row at a brick's face as a
slice. `what_a_stroke_costs`, medians a frame in milliseconds, two runs of each by
turns on 4 cores, load 2.5 to 3:

| | Remesh, before | After | Whole frame, before | After |
|---|---:|---:|---:|---:|
| Draw, the ball, 3 mm | 0.42, 0.43 | 0.51, 0.49 | 0.72, 0.74 | 0.82, 0.80 |
| The same, creases on | 0.59, 0.59 | 0.56, 0.56 | 0.88, 0.89 | 0.88, 0.85 |
| Draw, four times across, 3 mm | 0.92, 0.96 | 1.17, 1.28 | 3.16, 3.30 | 3.54, 3.68 |
| The same, creases on | 1.68, 1.61 | 1.53, 1.43 | 4.01, 3.94 | 3.92, 3.80 |
| Smooth, four times, 3 mm | 0.92, 0.91 | 1.21, 1.19 | 7.37, 7.68 | 7.86, 7.81 |
| The same, creases on | 1.58, 1.59 | 1.37, 1.34 | 8.32, 8.24 | 8.18, 7.96 |
| Move, four times, 8 mm | 2.79, 2.72 | 3.51, 3.69 | 14.7, 14.2 | 14.9, 15.4 |

In `benches/budget.rs` the remesh of a fast drag went from 0.45 to 0.51 ms to 0.56
to 0.65, and with a brush of 80 voxels from 1.64 to 1.70 to 2.16 to 2.26.

These were taken with the wider normal everywhere. Since then the mesher's own is
kept where the two part, at a hard edge and a thin wall (`Reading::facing`): 113
and 128 microseconds a brick in one run on a quiet machine, 109 and 125 at the
least.

**The threshold, measured on four rules.** The two readings blend from the wider to
the mesher's as they part by the degrees said. An edge of a cube at 10 pixels a
voxel, by how far the light takes to go from 10 to 90 per cent of the way across
it; a stroke of clay, by how far a normal is off its neighbours'; and a wall of
1.4 voxels, by how far its normals are off its faces:

| | Edge, voxels | Clay, degrees | Wall, degrees |
|---|---:|---:|---:|
| The mesher's normal | 1.43 | 1.73 | 7.0 |
| The wider one everywhere | 1.79 | 1.04 | 11.1 |
| 1 to 3 degrees | 1.44 | 1.41 | 6.9 |
| 2 to 4 | 1.46 | 1.25 | 6.9 |
| **3 to 6, taken** | 1.53 | 1.11 | 6.9 |
| 5 to 10 | 1.67 | 1.05 | 8.7 |

What it gives up, on the mesh: a rod of 2 voxels is 6.0 degrees off, for 6.3 with
the mesher's normal and 3.4 with the wider one everywhere. Of what the wider one
mends of the hatch, clay strips keep 87 per cent, *Draw* 76, *Clay* 55 and
*Flatten* 97.

So a remesh costs about 30 per cent more with *Creases* off, and less than it did
with them on. **Not done:** a way that only a brick with a crease pays for. The
hatch the wider reading takes away is over a whole stroke and not at its creases.

### A sketch's shading at 4K, and a ray begun at the body's box (issues 608 and 614, 2026-12-30)

At 4K a move of a closed line up in Edit was over 20 ms, as were the frames
that shade it. Measured with `what_a_closed_line_up_costs`
(`app/sketch_shade_tests.rs`, ignored; `cargo test --release -p hani-app --
--ignored --exact app::sketch_shade_tests::what_a_closed_line_up_costs
--nocapture`): a circle of 0.45 of the view's height on the ball of a new
document (0.25 mm) and on one of 0.1 mm voxels, Through on, no mirror, with
the 8 ms a frame the application gives the look. A cloud machine of four
cores at 2.3 GHz with nothing else run on it, no graphics card; load
(`uptime`) before and after each run 0.9 and 3.1, then 2.0 and 3.3. "Lands" is
the frames from the view's rest to the shading.

| | 1080p, 0.25 mm | 1080p, 0.1 mm | 4K, 0.25 mm | 4K, 0.1 mm |
|---|---|---|---|---|
| A move, before (median, worst) | 4.9, 8.0 ms | 5.9, 12.5 ms | 20.6, 29.5 ms | 19.9, 30.8 ms |
| A move, after | 1.7, 2.2 ms | 2.1, 2.7 ms | 4.8, 5.8 ms | 5.4, 6.6 ms |
| The frame that shades, before | 6.6, 8.3 ms | 6.1, 11.2 ms | 24.7, 31.4 ms | 20.0, 24.8 ms |
| The frame that shades, after | 2.6, 4.1 ms | 2.3, 3.0 ms | 5.4, 6.1 ms | 5.3, 6.4 ms |
| A frame of the look, before | 9.9, 11.8 ms | 10.8, 12.5 ms | 12.3, 21.8 ms | 13.0, 19.8 ms |
| A frame of the look, after | 8.1, 8.6 ms | 8.2, 8.7 ms | 8.1, 8.6 ms | 8.2, 8.9 ms |
| Lands, before | 22 frames | 43 | 94 | 167 |
| Lands, after | 13 frames | 28 | 55 | 99 |
| Lands, after, on one thread | 43 frames | 84 | 179 | 330 |

With Mirror X on, whose twin is now shaded with the line, a move at 4K is 5.6
and 6.7 ms (worst 7.6 and 9.1), where with the twin's line alone it was 22.3
and 20.8. No frame of any row after was over 20 ms. (On one thread, with
Mirror X, 1 of 1,710 frames of the look was, at 24.3 ms, in a later run.)

- **The move** was the tracing, which made a list for every cell of the grid,
  nearly all of which no edge is in, and copies of the whole grid; and the
  cutter's distance to every edge of the outline, twice for each crossing.
  A cell with no edge is now passed over, the grid is read where it is, and a
  crossing is found by halving, asking only which side a point is on.
- **The look's budget** now counts from when the frame began on the shading.
  The cutter (1.1 to 1.5 ms) was outside it, and so was the list of the points
  not looked at (0.6 ms at 1080p, 2.6 to 3.6 at 4K), which is now taken a
  piece at a time.
- **The ray.** With those two alone the look landed later than before (25
  frames at 1080p on the 0.25 mm ball, 204 at 4K on the 0.1 mm one), for its
  budget held more. The pick has long begun its march where the ray enters the
  body's box and marched nothing for one that misses it; the sketch's rays did
  not. They are now the same call (`RayBody`), which is engine work every
  caller shares. The box is the exact one: with the box the pick keeps, which
  may be a brick larger all round, the same rows were 20 and 168 to 182 frames.

**Not done:** a ray that skims a wall for its whole length goes on at the least
step, a quarter of a voxel, and no longer gives up after 512 of them. 256 such
rays along 4,000 voxels were 157 ms on one thread in the test profile, against
5.3 with the old bound (measured in the review of pull request 865). A wall
seen exactly edge on can so take one frame of the look past 20 ms. Looking 64
rays at a time and not 256 would hold that to a quarter, and was dropped: the
shading landed in 28 to 48 in a hundred more frames (no mirror, load about 3).

On one thread, which is what the browser has, the shading lands in about 0.7
to 5.5 s at 60 frames a second (arithmetic from the frames). It was not run in
a browser.

### A map released as a body that is a distance (issues 284, 286, 313 and 316, 2026-12-30)

Not a change made for speed: the sides of a map's own body are put right by the
brushes' redistance, and a piece is kept by its true distance from the body before.
`solid::lifted` alone, a release build on 4 processors, the best of 3, a ball of
radius 200 voxels, milliseconds, what is added and what is taken:

| Map | Voxels across | Before | After |
|---|---:|---:|---:|
| Stud | 128 | 5.4, 4.2 | 12.3, 8.4 |
| Horn | 128 | 2.1, 2.7 | 6.4, 7.0 |
| Shingle | 128 | 2.7, 3.9 | 12.9, 16.5 |
| Stud | 240 | 19.1, 20.8 | 25.7, 28.4 |
| Horn | 240 | 9.4, 10.5 | 24.0, 27.4 |
| Shingle | 240 | 15.1, 15.0 | 45.7, 47.1 |

Most of it is the redistance of the bricks that the band round a side reaches. A
first cut solved only those with a side in them, and the Shingle at 240 was 39.6 and
40.8. What brought it there, each read on that map: a brick read a line at a time
took the build from 20 to 30 ms to 6 to 10; the bricks at a side solved and no
others; and a brick's pieces found by runs of bits and not voxel by voxel
(`label_dense`, which Split has as well, with the same labels), which took the pieces
from 6 ms to 2. How far a point is off the body before is 1 to 2 ms.

With the redistance left out a release is 12 to 21 ms at 240, no more than before. A
ray meets the body as well then, but on a ball of radius 40 with maps 64 across 164
to 936 voxels a map read over 0.75 of a voxel further than they are. With it, 240
bodies seated at random have 99 such voxels between them, in 9 bodies; the first cut
had 383, in 30. Of 480 at other seats 64, in 14, and 2.0 at the most. Those left are
where two sides meet in a voxel, which is where the pass starts from, or in a brick no
side comes within a voxel of. A side taken anywhere in the band leaves 87, in 6, and
was 57 and 64 ms for the Stud.

**Not done:** the Shingle at 240 voxels is 31 to 32 ms more, over the 20 a release was
given: whole bricks are solved, where only the band about a side needs it.

### Dabs of a layer in any order (2026-12-30, issue 384)

Not a change made for speed. A dab has a voxel when it gives it more by however
little, and not by a ten thousandth, so a few more are written at a brush's rim.
`what_a_layer_costs`, whose stamps are dabs, milliseconds a stamp, both versions built
first and run in turn, three times each, 4 processors:

| Brush | Voxels | Before | After |
|---|---:|---:|---:|
| Draw | 12 | 0.73 to 0.80 | 0.73 to 0.75 |
| Draw | 48 | 11.2 to 11.4 | 9.4 to 11.6 |
| Clay | 48 | 9.6 to 11.5 | 8.5 to 11.7 |
| Smooth | 24 | 7.3 to 7.6 | 7.6 to 7.8 |
| Smooth | 48 | 29.8 to 32.6 | 32.9 to 35.3 |
| Draw with half a smooth | 48 | 40.3 to 41.0 | 41.9 to 43.6 |

The other rows are within what they differ by from run to run. A stroke that is a line
has the rule it had, and what it leaves is the same to the bit (36 strokes).

Equal dabs on one spot cost more: each gives every voxel what the last gave it, to
the bit, and so is worked out in full, where before all but the first were passed
over. Twenty of them, milliseconds a stamp, by a probe of the review of pull request
871 (best of three or four, load 3.6 to 3.9): Draw at 48, 4.7 before and 10.9 after;
Draw at 100, 33 and 77; Draw with half a smooth at 100, 45 and 103. In a row of spaced
dabs at 100: Draw 61.8 and 62.8, Clay 61.9 and 67.8.

### What the memory ceiling missed (issues 557, 661 and 679, 2026-12-30)

Changes made for the memory, and one of them costs time. A release build with a
counting allocator, 12 threads, load (`uptime`) 6 to 13, MB of 2^20 bytes. A ball in a
coat with a wash over the whole of it.

**A wash's relief** (`examples/what_a_relief_takes.rs -- VOXEL REACH RADIUS`), worked out
in the background as entering Paint asks for it:

| Ball, voxel, rolling ball (mm) | Most held, before | After | Kept, before | After | Until it is there, before | After | Longest frame, before | After |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| 30, 0.1, 0.5 | 1,317 | 519 | 278 | 157 | 8.8 s | 13.1 to 13.6 s | 15.3 ms | 13.6 to 22.4 ms |
| 30, 0.1, 1.0 | 369 | 293 | 69 | 40 | 2.3 s | 2.8 s | 6.2 ms | 5.0 ms |
| 30, 0.05, 0.25 | 5,321 | 1,069 | 1,125 | 625 | 40 s | 58 s | 105.6 ms | 121.8 ms |

The surface was flooded at once. It is flooded 2,048 chunks at a time, each part with
the margin that its result depends on, stage by stage, so the relief is one flood's to
the bit. What is held beyond what is kept is then 253 to 444 MB in the three rows,
where it was 300 to 4,196; what is kept grows with the surface that pools, and is
counted in `most_composed` as one dense brick of paint for each brick that pools. How
many at a time, on the first row, worked out here and now:

| Chunks at a time | Most held | Time |
|---:|---:|---:|
| 512 | 362 | 20.9 to 21.4 s |
| 1,024 | 439 | 15.9 s |
| **2,048** | 517 | 13.1 to 13.7 s |
| 4,096 | 715 | 11.5 to 12.1 s |
| all of them | 1,319 | 8.6 to 9.0 s |

Several balls are worked out one after another and not at once. With those of three
touches (0.63, 0.75 and 1 mm) besides the pooling's, the first row is 890 MB at the
most, 528 kept, in 44.6 and 45.5 s, where it was 25.3 s.

**A press while a drybrush's stamp waits.** A press, an undo or another brush chosen
has the stamps that wait laid first, and that worked out everything asked for of every
ball, all over the body, on the window's thread. It works out what those stamps and the
films under them read (`PaintStroke::lay_waiting`), and the rest goes on in the
background. The first row's ball, half a second after Paint is entered, stamps of a
2 mm brush (a ball of 1 mm) on its far side; before, the engine's call alone; after,
with the stamps laid and the films put together, two runs, load 7 to 18:

| The brush's ball | Before issue 557 | With the relief in parts | After, one stamp | After, 20 stamps of one size over 19 mm |
|---|---:|---:|---:|---:|
| Never used on the body | 15.4 s | 21.0, 21.2 s | 0.43, 0.57 s | 0.98, 1.1 s |
| Used before, asked for all over it | 19.2 s | 25.6 s | 0.52, 0.62 s | 1.4, 1.8 s |

The pen's pressure changes the brush's size, and so the ball. Each ball the waiting
stamps read is worked out once (`Tally::times_rolled`), so a pen that wavers costs
little more than one that does not, and one pressed on steadily a flood for each of the
balls it goes through. Twenty stamps, the first line of the table, after issue 557, six
runs each, load 14 to 18, on a machine that others built on:

| Brush | Size along the stroke | Least to most | Median |
|---|---|---:|---:|
| 2 mm | one | 0.71 to 1.45 s | 0.85 s |
| 2 mm | pressed on, from half to all of it | 1.78 to 5.57 s | 1.89 s |
| 4 mm | one | 1.41 to 2.27 s | 1.98 s |
| 4 mm | to and fro between two balls | 1.46 to 3.05 s | 1.53 s |
| 4 mm | within a hundredth | 1.10 to 2.04 s | 1.85 s |
| 4 mm | pressed on, from half to all of it | 2.16 to 5.76 s | 2.91 s |

A stamp asks for its ball a band (three voxels) past its own box, since the foot of a
voxel at its edge lies out there. On ground whose shape nobody has read, 200 strokes of
40 stamps with it and 200 without, turn about: 12.97 ms a stamp against 12.91 for a
2 mm brush, 17.74 against 17.50 for a 4 mm one (medians).

One stamp of a 10 mm brush holds the window 2.1 and 2.5 s. What is left is the flood: of one
stamp 0.17 to 0.21 s for its ball and 0.33 to 0.47 for the 144 chunks under four bricks
of film, beside a background that has every thread at work; finding the bricks is
0.3 ms. A brick finished so is taken out of what is asked for and out of a copy being
made; one already being worked out is worked out twice, and is the same.

Who needs all of it: nobody. An export needs every film and no brush's ball
(`Volume::finish_films`). A press, an undo, a save, a flatten, another brush, what a row
owes and the end of a gesture need what waits, and no more.

A wash's stroke is not slower. `shape_costs` with `HANI_SHAPE_ROUND_THREE=1`, the best
of five, the worst frame:

| | Before | After, two runs |
|---|---:|---:|
| A sculpt stamp while the whole wash waits for the relief | 6.91 ms | 7.06, 7.29 ms |
| A frame on the relief meanwhile, the mean and the worst | 0.06, 0.20 ms | 0.06, 1.44 and 0.06, 0.37 ms |
| The end of a stroke over a wash | 1.7 ms | 1.5, 1.7 ms |
| The chunks under it ready | 137 ms | 137, 137 ms |
| The worst frame that puts the wash together again | 10.9 ms | 6.7, 6.6 ms |
| A drybrush of 1 mm and of 5 mm, never used, ready to lay | 50, 67 ms | 51, 69 and 67, 84 ms |

**The copy a long work holds** (`Volume::to_write_aside`), of the 30 mm ball at 0.1 mm
with two layers and a mask, charged 1,209 MB (these of 10^6 bytes): 239.2 MB of its own
before, for it put the layers together anew in the press, and 2.7 after, for it shares
what the body composed.

**A file read** (`tests/what_a_read_takes.rs`, the test profile, 229,377 bricks of one
value each), as multiples of what the file is charged:

| | Most held, before | After | Kept, before | After |
|---|---:|---:|---:|---:|
| A body | 7.22 | 5.72 | 5.71 | 5.72 |
| Eight bodies | 5.91 | 5.72 | 5.72 | 5.72 |
| A mask | 9.35 | 7.76 | 7.84 | 7.76 |
| Paint, a colour a brick | 6.82 | 3.27 | 3.76 | 2.69 |
| Paint, a colour a voxel | 2.28 | 1.00 | 1.00 | 1.00 |

Such a file is the worst there is: a brick of one value is charged little, and what is
left is the maps' own room and the marks for the remesh, which the opened document
holds.

**Tried and dropped:** plain parts with the margin a stroke's few chunks have, of which
up to 21 blocks in 278 differed from one flood; that margin made wider for every flood,
which a wash's stroke would pay on each stamp; a job for each region, filed as it is
done, with which the film arrives in patches; and two dense bricks charged for each
that pools, which brings the 0.05 mm ball to 5,557 of the 6,144 MB there are where one
brings it to 4,602 (arithmetic).

**Not done:** the balls that a drybrush and a sponge ask for are at most four, and not in
the charge: 371 MB for the three above. A body hollowed all over keeps up to 162 KB of
relief a brick, against the 131 counted. Neither was looked at on a screen. Four balls
share nothing: each has a reach of its own, and most a lattice of their own, so one
part's flood does not serve another's. A press with 20 stamps waiting still holds the window past a second.

### An edit that reads from more than a brick away (2026-12-30, issue 874)

Not a change made for speed. A brick of one value was asked about the 26 bricks beside
it however far the edit reads, and so was left as it was where something two bricks off
reached into it. It is asked about as many as the reach crosses. The other way, to visit
such a brick whole, was built and measured beside it. `what_a_layer_costs` with these
sizes, a dozen stamps in a row on a ball of 150, milliseconds a stamp, best of three,
two runs of each, three threads (what `scripts/cargo-serial.sh test` gives one; one
thread takes about three times as long):

| Brush | Size, strength | Before (wrong) | Asked as far as it reads | Visited whole |
|---|---|---:|---:|---:|
| Draw | 48, 0.3 | 8.7 to 9.1 | 8.9 to 9.3 | 9.3 to 9.4 |
| Draw | 84, 0.8 | 48.9 to 49.8 | 52.8 to 53.0 | 57.9 to 58.4 |
| Draw | 100, 0.8 | 73.9 to 76.1 | 84.9 to 85.4 | 96.1 to 96.5 |
| Clay | 100, 0.8 | 57.6 to 59.0 | 58.1 to 59.1 | 59.1 to 59.2 |
| Draw with half a smooth | 100, 0.8 | 158.4 to 161.2 | 188.7 to 190.2 | 179.5 to 189.6 |

An edit that reads no more than a brick away asks what it asked. The blur of a layer
that smooths is made over more than that from a size of about 45 voxels, and over 88 at
100. How far such a layer has to ask was counted against the same strokes with nothing
skipped, 300 of them, of one or two dabs whose size a pen changes:

| The blur's part of the reach | Strokes that differ | Most, voxels |
|---|---:|---:|
| In full | 0 | 0 |
| All of it cut to a brick, as before | 10 | 2.4 |
| The larger of the push and a brick | 9 | 3.2 |
| The push, and a brick more for the blur | 1 | 0.000002 |

and 1.9 for the last of them in 400 of two or three dabs. So a layer that smooths and
does anything else asks in full.

**Smooth by itself does too, since issue 887.** It was left at a brick for its cost, and was
out by up to 0.96 of a voxel in those 400 strokes, by up to 2.17 in 16 of 40 of twelve dabs
whose size and pressure rise and fall together, and by 0.00001 where one dab is all there
is. `what_a_layer_costs`, milliseconds a stamp, best of five, three runs of each by turns,
four cores at a load of 1.5 to 3.7, nothing else running:

| Smooth, as a layer | A brick away (wrong) | In full |
|---|---:|---:|
| 100, 0.8 | 104, 100, 118 | 116, 134, 115 |
| 48, 0.3 | 27.7, 26.2, 32.3 | 27.3, 31.0, 26.3 |
| 24, 0.3 | 6.5, 6.7, 7.9 | 5.9, 7.9, 7.3 |
| 12, 0.3 | 3.9, 3.8, 4.5 | 3.6, 4.3, 5.0 |
| 8, 0.3 | 1.9, 2.0, 2.3 | 2.0, 2.1, 2.5 |

About 12 more at the largest, by the middle of the three. The others are within what they
differ by from run to run, and at 24 and under it asks what it asked.

Of 40 further strokes of twelve such dabs, on a flat slab, 38 differed from the same with
nothing skipped before, by up to 2.68 voxels, and 4 do now: two by rounding, two by 0.06
and 0.08. No brick is left out in those. How far round a dab the blur is made again goes
by the bricks the dab gave more than any before it, more of them with nothing skipped, and
where two dabs differ in size the last to blur a spot says how widely. With the same box
blurred again both ways, none of the 40 differs. Strokes of one or two dabs of random size
and pressure seldom do: none of 400, and in the review 2 of another 1,000, by up to 0.1.

### A sweep of the airbrush in one pass (2026-12-31, issue 448)

One move of the airbrush is up to sixteen sprays along its line. Each was a pass of its
own over the voxels, with a write and a remesh, and the frame that delivered the move
sprayed once more after it, for next to no time and at the full cost. The puffs of a
move are now laid together (`Volume::spray` takes a list), and that frame leaves its
time to the next. `what_painting_costs` in the test profile, on four cores at a load of
about 3, a move of 25 pixels and its frame, mirrored in X, by three runs of each:

| Spot | Before | One remesh a move | One pass | And one spray a frame |
|---|---:|---:|---:|---:|
| 2 mm | 4.1 | 4.0 to 4.2 | 2.2 | 1.6 to 1.7 |
| 5 mm | 18.4 to 19.5 | 17.5 to 18.8 | 14.5 to 15.3 | 8.6 to 8.8 |
| 10 mm | 58.7 to 59.9 | 57.4 to 58.6 | 53.5 to 53.8 | 28.6 to 28.9 |

The figures are ms. One remesh alone, tried first, was next to nothing: of a move at
10 mm about 11 to 18 ms went on working out what each voxel takes, 7 to 8 on laying it
and 4 to 8 on the remesh, by a clock put round each in one run.

### Films put right at the pace of the frame (2027-01-01, issue 936)

Films that wait for their relief were put right one brick a frame, and a step of
*Pooling* put every one together in the slider's own message. The maintainer:
"Glaze loading speed/display just seems really janky now", and "Once I messed
with the pooling sliders for an existing layer, it began to show, but
calculations are really slow."

The same example, `films_at_open`, which now also takes a stroke of Clay over a
film (twelve stamps), a step of each slider, and a second of each dragged. The
body of 840 bricks at 0.25 mm of issue 800, two washes and a glaze over 287 of
them, reach 2.9 mm, pooling 1.0, 12 threads, release, three runs each. Other
builds stood still meanwhile, yet the load average was 5.6 to 8.9 before and 6.9
to 8.6 after:

| | Before | After |
|---|---:|---:|
| Opened, the relief not read in time: every film right | 5202 to 5497 ms | 2112 to 2853 ms |
| The longest frame of those | 22 to 30 ms | 26 to 33 ms |
| Frames over 16.7 ms of those | not counted | 13 to 29 of 124 to 163 |
| After the stroke: every film right | 567 to 592 ms | 320 to 358 ms |
| The longest frame of those | not kept | 23 to 24 ms |
| A step of *Pooling*: its message | 490 to 546 ms | 0 ms |
| The same: every film right | with the message | 2330 to 2506 ms |
| A step of *Pooling reach*: its message | 314 to 381 ms, drawn flat | 0 ms, drawn as it was |
| The same: every film right | 5158 to 5436 ms | 2544 to 2717 ms |
| A second's drag of *Pooling*: every film right, from its start | not taken | 3398 to 3573 ms |
| The same of *Pooling reach* | not taken | 3736 to 3926 ms |
| The longest frame of a step, of either | | 26 to 33 ms |
| The longest frame of a drag: *Pooling*, *Pooling reach* | | 29 to 35 ms, 30 to 49 ms |

Where the relief is read before the first picture, in the second an open gives
it, nothing waits after: two runs of the three (973 and 976 ms). The third ran
out of time, and its last films were right 211 ms after the first picture.

- **The application has the clock and the engine the queue.** `films_next`
  (`paint/ball.rs`) goes by what the last frame's films took, put together and
  meshed: one more where that was under its room, and by the pace where it was
  over. The room is 12 ms, and 3 while a stroke is down (`app/shape_reading.rs`).
  A frame put 2 or 3 right at the median, in 7 ms and 4 to 5 of meshing.
- **A stroke's go ahead.** They show the shape as it was, where someone is
  looking. Behind what a step of *Pooling* had left, a stroke of twelve stamps was
  right after 782 to 1880 ms at the median, by where on the body it was, and ahead
  of it after 189 to 288 (the review's measurement, one run each at three places,
  load average 6 to 7.5, before the rule that follows). After each eight of a
  stroke's one of the others has its turn, so that strokes without a stop starve
  none.
- **Of the others the oldest go first, and neighbours together.** A brick marked
  anew keeps its turn, so that a slider in motion starves none; of one turn, the
  bricks of a block of 4 x 4 x 4 follow one another, as two side by side share 18
  of the 27 that are meshed for each (arithmetic).
- **A reach is read to its end before the next.** The films go on by the ball they
  are drawn by until the new one is read under all of them. Begun afresh at each
  step, a drag would show nothing until it stopped.

**Tried and dropped:** twice as many as the last frame where those were cheap, as
the relief's own batches go. What a brick costs goes by how much film is in it, 1
to 14 ms for one in the same run, and ten after eight cheap ones took 63 ms.

**Not done:** what one brick costs, which is the reading of the crease at every
voxel of film and the stack over it. It is why a frame can still be long: a
dense brick alone is most of one. A step of *Pooling* changes none of what was
read by the ball, and reads it again. Not timed in the application's window nor
in a browser, and the 3 ms under a stroke is a choice and not a measurement.
