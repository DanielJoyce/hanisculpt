# The sketch: one way to draw in the viewport

Status: designed 2026-12-14, issue 385. All five stages of section 6 are
built (issues 386 to 390), and each says what is not done. A figure in this
document is arithmetic unless it says what measured it.

## 1. What was reported

The maintainer, 2026-12-14:

> When using cut on the default sphere the line isn't projected all the way
> through the sphere, leading to leftovers. Also the line is hard to steer /
> make curves in, and the keep/discard side seem to keep flipping back and
> forth. I think we need to unify how we draw lines/closed curves in the
> viewport, make it easy to draw straight lines, curves, poly lines / closed
> curves, optionally editable, etc. Then use this engine for masking /
> cutting / revolve / brushes / etc

## 2. What the code does today

Read from the code on 2026-12-14, at `050c23e`. None of it has been
reproduced in a test yet: stage K2 begins with the tests that fail this way.

The cut has one gesture, a left drag, and guesses from the path what was
meant (`cut::read_stroke`, then in `crates/hani-app/src/cut.rs`, both gone
since K2): a **line** when the
path stays within 10 px or 6 in a hundred of its chord, or turns anywhere
through more than 60 degrees; a **lasso** when its ends come within 28 px; a
**curve** otherwise. The three are not cut alike:

| Reading | What is cut | Depth |
|---|---|---|
| Line | one plane through the eye, everything to the left of the direction drawn | all the way through |
| Curve | the convex hull of the stroke and of two points 8 spans past its ends | stops at a cap, unless shift is held |
| Lasso | the convex hull of the stroke | stops at a cap, unless shift is held |

The three faults follow from that table.

- **Leftovers.** A drag meant as a line that bows past the tolerance is a
  curve. A curve is a bounded hull, so what lies past the hull stays. It also
  gets a depth cap, set one band behind the deepest place a handful of probe
  rays leave the model (`Hani::depth_cap`, `app/cutting.rs`); the probes are
  spread over the hull, most of which is off the ball, so the ones that land
  on it land off its middle, where the far side is nearer than the far pole.
  The cap falls in front of the back of the ball and the back stays.
- **The side flips.** A line takes what is left of the direction drawn. A
  curve takes its hull, which lies on the hollow side of the bow. The two
  rules have nothing to do with each other, and a hand moving across the
  tolerance changes the reading, and with it the shaded side, from one motion
  event to the next. A bow that changes its hollow side does it again.
- **Hard to steer.** A turn of more than 60 degrees anywhere makes the stroke
  a straight line between its ends, so that an aimed line survives the aiming.
  A deliberate curve with a tight bend is thrown away by the same rule. The
  two wishes cannot both be met by one freehand drag.

Besides these, a curve and a lasso are cut as their hull, not as drawn (a C
takes the gap in the C), and at most 16 sides.

Elsewhere the viewport draws paths four more ways, none sharing code with the
cut or with each other:

| Tool | Gesture | Drawn by | Editable |
|---|---|---|---|
| Part's Line (`app/part_tool.rs`) | the cut's drag; anything but a line is refused | GPU overlay | no |
| Revolve's profile (`app/revolve.rs`) | one freehand drag, thinned, not smoothed | an iced canvas layer | no: the release makes the body |
| Ring cut (`app/ring_cut.rs`) | press and drag a radius | GPU overlay | yes, by handles of its own |
| Measure (`app/measure.rs`) | two clicks on the surface | an iced canvas layer | no |
| Brush strokes (`app/strokes.rs`) | freehand, with a lazy lead as an option | the brush ring | no |

The mask has no shape of its own: a region is masked by holding Ctrl with the
cut. No brush draws a straight line. There is no spline anywhere. Distance to
a segment is written twice in the application and once more in the core;
thinning a pointer path three times; a ray onto a plane facing the camera six
times.

## 3. The decision

**The shape is chosen, not guessed, and one module draws it for every tool.**
That module is the *sketch*: a line, a polyline, a curve or a freehand line,
open or closed, drawn on the glass of the viewport, shown as it will be used,
and, when the tool asks for it, left up to be edited before it is applied.

This takes back two decisions of the cut tool's first plan (2026-08, retired
with this document's stage K2; it is in git):

- "one drag and no shape picker, the shape is inferred". The inference is
  what was reported. The strip of shapes it put off for want of room goes on
  the bar over the viewport, which has had the room since the tool strip
  became the rail;
- leaving a cut that is not convex for later. A sketch is cut as drawn
  (section 5 below).

### 3.1 What the cut keeps from its first plan

These stand, and `app/cutting.rs` is where each is done:

- **The straight line's plane through the eye**, bit for bit.
- **The cut-off piece is destroyed**, driven to outside by `max(field,
  cutter)`, so the cut face closes as arithmetic. Keeping both is the Ctrl
  route.
- **Ctrl turns the cut into a selection**: the same region written as a
  feathered mask in place of a removal, which *Split off* on the mask's card
  can lift off as a body of its own.
- **The mirror**: with a plane of symmetry on, the twin is cut in the same
  gesture, depth cap included.
- **One undo entry** for the whole gesture across every body it crosses; a
  cut that changes nothing records none. It acts on what is drawn (solo
  narrows it; a hidden body comes back bit for bit), and a mask is honoured
  in every shape.
- **The depth cap** for a closed shape with Through off, measured by rays
  (5.3), and said when it cannot help: *nothing behind it to spare, the cut
  went through*.
- **Loose pieces are counted** after a cut (`CutAway::loose_pieces`, within a
  ceiling of bricks set from its measured cost) and appended to the status
  line: *, 2 loose pieces*. The crumbs it left, pieces of 64 voxels or fewer
  cut from one of more than 512 and not masked, are off the body by then
  (issue 400, `cut/crumbs.rs`), and nothing says so.
- **What the status line says, in this order**: the mask that blocked the
  cut and the body it is on; *the cut crossed 3 bodies and found nothing to
  remove*; *the cut missed the model*; and on success *cut 812 bricks*, with
  the bodies, the mirror and the depth after it.
- One shot per arming.

The name: `paths` is taken by the files on disk (`hani-app/src/paths.rs`) and
`pen` by the tablet. A sketch is what a modeller calls a profile drawn to be
spun or cut with.

## 4. The sketch

### 4.1 What it is

A list of **knots** in widget pixels, each a *corner* or *smooth*, and
whether the list is **closed**. Between two knots the line is straight if
either is a corner at that end of a run, and otherwise the centripetal
Catmull-Rom curve through the run of smooth knots: it passes through every
knot, so a knot is its own handle and there are no tangent handles to learn.
The sketch is *flattened* to a polyline, to a tolerance of a quarter pixel,
whenever it is drawn or used; what is drawn and what is used are the same
flattening.

### 4.2 The shapes and how each is drawn

Chosen on the bar over the viewport, a segmented control, kept for each tool.

| Shape | Gesture | Knots |
|---|---|---|
| **Line** | press, drag, release. A rubber band from the press to the pointer. With Shift held the angle is held to steps of 15 degrees | two corners |
| **Polyline** | a click for each point; the next segment follows the pointer. A click on the first point closes it. A double click, or Enter, ends it open | corners |
| **Curve** | as Polyline | smooth |
| **Freehand** | press, drag, release. Released within 28 px of where it began, it is closed, and the first point lights while the pointer is in reach of it | smooth, fitted: the path thinned by Douglas-Peucker at 3 px, and the two knots of any span whose curve strays more than 6 px from the stretch of path it stands for made corners, which makes that span straight |

In Polyline and Curve a press that is dragged sets its point where the button
comes up, so a point can be placed with care. Backspace takes the last point
back. Escape drops what is being drawn, and with nothing drawn puts the tool
down. A pen and a finger are the left button, as everywhere else.

Nothing is read from how the hand moved. A Line is straight however it got
there, and a Freehand line is what was drawn however straight it is: no
point of it is more than 6 px (twice the fit's 3 px) from the path drawn.

### 4.3 Editing, when it is asked for

**Edit**, a toggle on the bar, kept for each tool.

- Off: the end of the gesture applies the sketch. This is the cut as it is
  today, one drag and it is done.
- On: the finished sketch stays up with its knots drawn as dots, and the bar
  gains **Apply** (Enter) and **Drop** (Escape). Until then:
  - drag a knot to move it;
  - click on the line to put a knot there;
  - double click a knot to change it between a corner and smooth;
  - drag a knot onto its neighbour, or press Backspace with the pointer on
    it, to take it out;
  - turning or panning the view leaves the sketch where it is on the glass.

A knot is taken within 12 px, the nearest first, which is the ring cut's
reach for its handles.

Every action has a control or a pointer gesture as well as its key: a
tablet has no keyboard.

### 4.4 What it means, for a tool that takes a region

An **open** sketch divides the view by the **straight line through its two
ends**, with what was drawn between them. It is carried on along that
straight line past each end, out of the view, and what lies to the **left of
the direction from its first point to its last** is the side taken: the rule
the straight cut has always had, now the only rule. No direction is read from
the stroke itself, so a hook at the release moves the side by no more than it
moves the last point. A **closed** sketch takes its inside.
**Flip**, on the bar (and a key), takes the other side or the outside
instead. It goes back to off when the tool is put down, and is not kept: a
cut that comes up flipped from last week is a trap.

The side taken is shaded from the moment there are two points, and what is
shaded is the region the cut takes, the same one, built once
(`Hani::open_region`), so a sketch that crosses itself or the straight line
through its ends shows what that does before anything is cut: it takes
alternate regions. Inside is by the
even-odd rule, as the revolve's outline is.

### 4.5 Where it is drawn

One iced canvas layer over the viewport, pushed on the scene's stack where
the revolve's layer is (`app/panel.rs`), with no `update` of its own: the
viewport goes on publishing the pointer, and the sketch reads it in
`on_pointer`. The line, the knots, the shaded side, the lit first point, and
for each mirror a faint line where the twin's cut meets the surface. `cut_preview.rs`, which drew the cut into the GPU
overlay at a depth in front of the model, goes: a drawing on the glass has no
depth to get wrong, and the browser draws the overlay's lines without a depth
bias (`docs/WEB.md`).

### 4.6 The code

- `hani-core/src/outline.rs`: geometry in two dimensions with no screen in
  it. Distance to a segment, the even-odd test and the signed distance to a
  closed polyline (lifted from `revolve.rs`, which then uses it), thinning,
  Douglas-Peucker (from the old `cut.rs`), the flattening of a run of knots.
- `hani-app/src/sketch.rs`: the sketch and its gestures as a state machine
  over press, move, release, keys and the clock for a double click. Pure: no
  camera, no document, no iced. This is where the property tests are.
- `hani-app/src/app/sketching.rs`: what `Hani` holds (one sketch, and which
  tool it is for), the wiring into `on_pointer` and the keys, the bar's
  controls, the layer, and the pixel-to-world helpers every consumer shares:
  one ray onto a plane facing the camera, in place of six.

## 5. From the glass to the model

### 5.1 Two projections, and why two

- **An open sketch is projected from the eye.** Its sheet is every point
  whose picture on the glass is on the line, so the cut lands under the line
  at every depth, front and back, as the straight line's plane through the
  eye always has. A sheet has no width to keep constant, so there is nothing
  for perspective to spoil.
- **A closed sketch is swept along the view direction**, the same outline
  front and back, as the lasso has been since a loop drawn round a lump was
  found to leave a hole at the back twice the width of the one at the front
  (`cutter_from_hull`'s comment has the arithmetic). It is exact where it is
  anchored and off elsewhere by the offset from the view's axis times the
  change of depth over the distance to the eye.

  **The anchor moves** from the depth of the view's target to the depth of
  the surface under the sketch: the median depth of the first hit under each
  point of the flattened outline, on what is drawn, and the target's depth
  when nothing is hit. Arithmetic, for the ball a new document opens with, 30
  mm in radius and about 90 mm from the eye: an outline 15 mm off the axis,
  anchored at the target, meets the near surface (about 64 mm away) 15 × 26 /
  90 = 4.3 mm from where it was drawn. Anchored on that surface it meets it
  where it was drawn.

**In an orthographic view the two are one** (issue 416): the sight
lines are parallel, so an open sketch's sheet from the eye is its sheet
swept along the view, and it is built as a sweep; the cut's straight
line is the plane through the line along the view, and a closed sketch
is exact at every depth. The camera's `ViewFrame` (`camera.rs`) is the
one place that says which.

One rule for all would be simpler. A sweep for open sketches would put a
nearly straight polyline millimetres from where a Line through the same
points cuts; a projection from the eye for closed ones would bring the
widening hole back.

### 5.2 The cutter in the core

`hani_core::clip` takes planes today, and only their intersection, so only a
convex region. Beside them comes a **sweep**: an outline in two dimensions, a
frame (an origin and three axes), which of the two projections, which side is
taken, and for a closed one an optional far cap. Its value at a point is a
signed distance in millimetres, positive where material goes, as a plane's
is:

- swept: the exact distance in two dimensions from the point's place in the
  frame to the outline, which in three is the exact distance to the swept
  surface;
- from the eye: the distance to the nearest facet of the fan the outline
  makes with the eye, each facet a flat wedge between two rays; behind the
  eye nothing is taken;
- the cap, when there is one, by the minimum, as planes combine now.

That is one distance and no seams. The plan's warning stands against what it
warned of, a union of convex pieces, whose value is zero along every seam
inside the region; an exact distance to the outline has no seams to be zero
on.

A brick is classed from the value at its middle and the half diagonal of its
box, since the value changes by no more than the distance moved: wholly kept,
wholly taken (and dropped, as now), or crossed. A crossed brick is written
voxel by voxel through `write_cut_brick`, which already takes any distance.
The cost per voxel must not grow with the number of segments drawn: by a
table of the distance on a grid of half a voxel in the frame, as the revolve
has, or by keeping for each brick only the segments within reach of it; the
stage measures both ways it tries and says which.

A cutter is then planes or a sweep (`Cutter`), and `Document::clip_cutters`,
the mask's `cutters_mask` and `Symmetry::mirrored_cutters` take either. A
sweep is mirrored by its frame; even-odd does not care which way the outline
winds. A straight Line stays one plane, so every test that pins today's plane
cut bit for bit stands untouched. Nothing here is written to a file: undo
keeps bricks, and replay keeps the pointer.

### 5.3 The depth of a closed cut

The maintainer, on 2026-12-14, after K2 landed: "A closed shape should be
a "cylinder" that punches through. Same with a line ( curved or straight ).
It should be a "infinite" surface that cuts through." So a closed shape is
a cylinder along the view, the sweep of 5.1 and not a cone from the eye,
and it **goes through unless Through is turned off**, for the cut and the
mask alike (K3's pull request, issue 388). A `sketch.conf` that already
holds a value keeps it. An open line was already an endless surface
through the eye.

**Through**, a toggle on the bar, kept, on unless turned off, greyed while
the shape cannot close (Line). Off: the cut stops a band behind what the outline encloses
and a band short of what stands behind that, or says there was nothing behind
to spare. On: all the way through. Shift at the release, which was the only
way to ask and could not be seen until it was held, goes; Shift is the Line's
angle steps.

The cap is still measured by rays, and the rays are spread inside the outline
itself, on a grid over its box kept where the even-odd test says inside, not
along lines from a centroid that a shape that is not convex may not contain.
An open sketch has no cap and no toggle: a line that divides the view cuts
through, which is the first fault of the report.

### 5.4 What a closed sketch shades (issue 399)

The maintainer, on 2026-12-20: "Shade what goes". The layer shaded the
closed outline on the glass, which in perspective is a cone from the eye,
while the cut is the prism of 5.1. Of the Freehand U the review drew on the
ball, 176 of 325 points shaded stayed and 76 not shaded went, judged at
every depth inside the ball. So the layer now shades each surface point
seen whose material the cut, or the mask, will take, and the cut stays the
prism.

- **What is seen** is the first surface of the bodies drawn under a grid of
  points 4 px apart over the view (`STEP_PX`), one ray each, on every core,
  each ray begun at the body's box and stopped at the first surface it meets
  (`hani_core::RayBody::first_crossing`), however deep the body.
  Only the points under the part of the view the shading can be in are
  looked at (`Hani::shading_window`): the box on the glass of the bodies'
  boxes, cut across to the outline's box where the cut takes the inside
  and is swept; with Flip on, the bodies' boxes whole. What each point shows
  is kept while the view, the viewport, the history and the bodies drawn
  stay as they were, so a line that grows looks only under what it has newly
  reached, and it is looked at afresh for each new sketch.
- **A frame's worth to a frame.** The look under a line just closed, or
  after the view rests, is longer than a frame: 13 frames on the starting
  ball at 1080p and 99 on a ball of 0.1 mm voxels at 4K, measured in
  `docs/PERFORMANCE.md`; on one thread, as in the browser, 43 and 330. Not
  on a thread, as the smoothing of a body is: that owns a copy of each body,
  9 to 11 ms of the frame on the starting ball and about 88 ms on the finer
  one. So it is done 256 rays
  at a time for as long as the frame has (`Sketching::look_budget`, the
  8 ms a row of stamps has, `rows::A_FRAMES_WORTH`, the building of the
  cutter in them), frames are asked for
  until it is done (`Why::Look`), and until then the line is drawn alone.
  A frame that spent half its budget on the look leaves the shading,
  which costs a few milliseconds more, to the next. Whatever it was
  looking at that changes meanwhile (the view, the viewport, the history,
  the bodies drawn) begins it again.
- **While the view moves** (a drag that turns, pans or zooms it, two
  fingers, a flight to a face of the cube, the SpaceMouse pushed past its
  dead zone: `Hani::view_moving`), nothing is looked at and the line is
  drawn alone, for what was seen is of another view and a shading of it
  would lie. Once the view rests, it is looked at once, as above. A turn of
  the wheel is a change of view at rest: each is looked at.
- **What goes** is asked of the cutter itself: at each move
  `Hani::closed_cutter` builds the sweep the Apply would, with Flip and
  Through as they are, and each point seen is asked of it
  (`Sweep::takes`, the sign of `Sweep::value`). The prism's rule is
  written once, in the core. A point with no surface under it is not
  shaded, in perspective and orthographic alike: nothing there goes. For
  the cut, a point its body's mask protects (`hani_core::mask::masked`,
  the line the mask draws, at the voxel nearest) is not shaded either, for
  the cut leaves it; with Ctrl held the cut selects the mask, and that
  shades what it will mask, as the mask's own sketch does. (Part's ring is
  no sketch: it proposes a band and shades nothing.) With a mirror on, each
  twin of the cutter is asked with it, as each is cut. The
  mask's own sketch shades the same surface whatever its Apply will do,
  adding, clearing with Ctrl or softening with Shift
  (`Hani::mask_sketch_op`), for each is laid on the region the shape covers
  (`Volume::cutters_mask`).
- **The region** is traced between the points taken and those not by
  marching squares, each crossing placed by halving where what goes stops
  between the two points of the side it crosses, and filled
  even-odd as before. The traced edge is within a step (4 px) of the true
  one (arithmetic: it lies on a side whose two ends disagree).
- What is shaded is only what is seen: the far side of the model, and a
  part of it hidden behind another, are not shaded, though the prism goes
  through them with Through on.
- **How it is held** (`app/sketch_shade_tests.rs`, and the closed-loop
  properties of `app/sketch_cut_tests.rs` and `app/sketch_mask_tests.rs`,
  which now draw in perspective too): at the points just under the
  surface seen, more than 8 px from the region's edge and from the line,
  a point is cut, or masked, if and only if it is shaded. On the surface
  seen the old shading of the U agreed, as the U is anchored on what it
  was drawn over; what the surface seen showed wrong was a loop half off
  the body, a part standing in front of another, a rod seen nearly end
  on, and Through off. Nothing is shaded where no body is seen, with Flip
  on as off. Three tolerances: a loop narrower than a step may be cut and
  shade nothing; a point within a voxel of the cut's wall is not judged,
  as the wall is written into voxels and the surface seen can graze it
  well inside the 8 px; and the mask is judged outside its feather of 2
  voxels and one voxel more, as it is read at the nearest voxel.
- An open line shades the very region its cut takes (`Hani::open_region`),
  less the surface seen that the mask spares (issue 614): only with a mask
  on a body drawn is the view looked at for it, and until that look is done,
  and while the view moves, the region is shown whole. Its twin through a
  mirror stays a faint line (K2, round three).

## 6. The stages

One a pull request, in this order. Each ends with what is not done. All
six are built; the sixth came after, from a report of the maintainer's.

### K1. The sweep, in the core (issue 386)

**Built**, 2026-12-14: `crates/hani-core/src/outline.rs` and
`crates/hani-core/src/cut/sweep.rs`, with `docs/PERFORMANCE.md` for what it
costs. Where it went otherwise than written here: a crossed brick is written
by the sweep's own fill, which measures a voxel only against the segments
near its block of eight and writes the value to the bit, with `cut_voxel`
as the plane cut does, not through `write_cut_brick`; and a swept brick is
classed by how far its box reaches across the frame and along it, not by
its half diagonal, which took in nearly three times the bricks the planes of
the same prism do. A table of the distance, as the revolve has, was not
built (it is not the value to the bit). Not done: open outlines (K2 closes
them), and a brick that reaches the eye's plane tests every segment.

Since 2026-12-23 (issue 393) the segments near a box are found by a tree of
boxes over the outline (`EdgeTree`, `outline/tree.rs`), which the revolve's
table asks too, and are listed for a box and the boxes within it where they
are few beside what the tree has to look at, as the long edges of a slanting
hatch are. The crossed bricks are cut side by side. The values are the same
to the bit. A box behind the eye still tests every segment.

`outline.rs`, `Sweep`, `Cutter`, and the cut, the mask and the mirror taking
either. The revolve reads its outline through `outline.rs` and makes what it
made. No control changes: the application goes on building planes.

Tests: the swept value against a brute-force distance for random outlines
and points (property); a one-plane cutter still bit for bit the plane cut; a
C-shaped outline takes the C and leaves the gap; an outline that encloses
material drops whole bricks and promotes a bounded number, as the convex test
holds a prism to; a mirrored sweep is the sweep of the mirrored body; a mask
through a sweep spares what the cut would take. A bench beside `fastest_cut`
with a before (a 16-sided prism as planes) and an after (the same as a
sweep, and a 64-point outline).

### K2. The sketch, and the cut on it (issue 387)

**Built**, 2026-12-14: `crates/hani-app/src/sketch.rs` (the state machine,
pure, with its property tests), `app/sketching.rs` (what `Hani` holds, the
bar, the layer, `sketch.conf`) and `app/cutting.rs` (the cutters and the
cut), rewritten. Where it went otherwise than written here:

- A Line is one plane through the eye, made from the two rays; Flip negates
  it. An open Polyline, Curve or Freehand line is a sweep projected from
  the eye whose outline is in picture coordinates (a unit in front of the
  eye): the line, carried on along the straight line through its ends past
  each end and closed round the half of the picture on the left of the way
  from its first point to its last (its right with Flip on). Carried `4E`,
  where `E` is how far the scene reaches from the middle of the picture,
  and never less than twice the distance from either end to a corner of the
  view or a point of the line, past which the region in the view does not
  change; never past 89.94 degrees off the axis. Far enough that the
  closing is at least `2E` clear of anything that could be cut, near enough
  that the outline stays within a few digits of single precision
  (arithmetic, in `OPEN_REACH`'s comment). The layer shades that region and
  the cut takes it, from one function (`Hani::open_region`).
- Changed in review (round two): the first round carried each end on 16 px
  along the way the stroke was going there, and took the side from that,
  with the layer and the cutter each choosing a reach of their own. A U
  whose arms leaned in by 1 to 3 degrees had its two tails cross, and the
  shading and the cut took opposite sides; a degree of lean flipped the
  side. The tails are now the straight line through the ends, which never
  cross, and the region is built once.
- Changed in review (round three): the twin through a mirror was the
  sketch's shaded region mirrored on the glass, which is right only in a
  view along the mirror plane: turned by 0.6 in yaw and 0.4 in pitch it
  shaded 3100 points of the ball where the twin's cut took 502 (the
  review's probe, on a 2 mm grid). A mirrored region
  seen from one eye is not a region on the glass, so the twin is now a
  faint line and no shading (`app/sketch_twin.rs`): up to 64 points spread along the line, each
  cast to the first surface under it along the cut (from the eye for an
  open line; along the view from the anchor for a closed one), mirrored
  there, and brought back to the glass. A point with nothing under it is
  not drawn. Its image lies on the mirrored cutter, which is where the
  twin's cut meets the surface wherever the model is symmetric across the
  plane, as a model sculpted under a mirror is. Since issue 401 it goes on
  with the parts an open cut is carried on by, as far as a body reaches; it
  breaks where the surface jumps in depth, a steep step being halved until
  it is seen to be a slope or a jump; and what the model hides from the eye
  is drawn dotted, one more ray a point, at most 128 over all the twins.
- Changed in review (round three): a Freehand line closes when it is
  released with its ends within 28 px, whether or not the pointer left that
  reach; the first round also asked that it had, and a circle of 12 px
  drawn with its ends 2 px apart stayed open and took half the ball by its
  2 px chord. Closed, it takes a small pit or is refused for its area. A
  short straight stroke inside the reach encloses nothing and is refused.
- What is shaded is what goes is said of an open line, where the layer
  shades the very region the cut takes. A closed shape is exact where it is
  anchored, on the surface it was drawn on, and off elsewhere as section
  5.1 says. (Since issue 399 a closed shape shades the surface seen that
  its cut takes, and its twin's: section 5.4.)
- A Freehand line is fitted within 6 px of the path drawn (twice `FIT_PX`):
  a span whose curve strays further is made straight between its knots.
  The review measured the first round's fit 41.9 px astray at a square
  corner.
- The loose pieces the review counted (44 after a U across the ball, 6
  after a C) were looked for again: the U leaves none. The C left pieces
  of 5, 1, 1, 1 and 1 voxels on the ball's far surface along the straight
  line through its ends, and so did a Line drawn there, one plane: they are
  the plane's where it grazes the surface, not the sketch's. Such crumbs go
  with the cut since issue 400
  (`a_cut_leaves_no_crumbs_and_says_nothing_of_them`). A U whose ends are
  past the ball leaves the ball's sides beyond its arms (3464 and 1967
  voxels): outside the U and below the straight line through its ends, so
  the rule keeps them, and nothing joins them to the body below the U. The
  six fragments of their rims were crumbs
  (`the_sides_a_u_leaves_stay_and_their_rims_go`).
- Flip on a closed shape takes its outside, which always goes through:
  Through is greyed while Flip is on, and for a Line, and not hidden. Flip
  has no key: F is Frame. It is off each time the cut is taken up.
- Only the cut's shape is kept, with its Edit and its Through, and Part's
  Edit: Part's Line offers the Line alone, so it has no shape to keep.
- Ctrl is read when the sketch is applied, not at the press.
- A closed outline enclosing less than 4 square voxels at its anchor is
  refused, in place of the old width in voxels; a sketch whose ends are
  within the click's slop is refused, as a click was.
- The cap's rays are an 8 by 8 grid over the outline's box, those inside it
  cast, and up to 64 of the outline's points moved half a voxel inward,
  across the line; the anchor reads up to 64 outline points.
- The pixel-to-world helpers were not gathered into one: the sketch uses
  its own (`onto_facing_plane`), and the six elsewhere are as they were.
- A press, a move and a release while a sketch is up go to it whatever the
  pointer is over in the view, and a right press or a second finger during
  a drag is ignored. Undo leaves a sketch up. A sketch whose tool goes (a
  key, the rail, another workspace or document) or whose shape is changed
  is dropped, its button down or not: the drag ends there, and its release
  does nothing (issue 406; until 2026-12-29 the release did what the press
  began). A click, a line of one point and a closed shape that encloses
  nothing are refused each in its own words (`sketch::Undrawn`, issue 567).

Not done: the rectangle and the ellipse; parting along a curve; a
sketch's knots cannot be moved by a key; the twin is a
mirror of the drawn cut's surface, right only where the model is symmetric
across the plane, not broken where the surface jumps in depth, and drawn
whether or not the model hides it; it was not seen on a
screen.

`sketch.rs`, `app/sketching.rs`, the layer, the bar. The cut and Part's Line
drawn with it: the cut offers all four shapes, Edit, Flip and Through; Part's
Line offers the Line alone, since a parting takes one plane, with Edit. Ctrl
still masks. `cut::read_stroke`, the hull, the 16-side ceiling,
`cut_preview.rs` and Shift for through go. The help page is rewritten, with a
section on drawing.

Tests, first, failing on `main` as the report says: a bowed drag across the
ball a new document opens with leaves material behind it; the same drag's
shaded side changes as the bow crosses the tolerance. Then: each shape's
gesture; a Line is one plane and takes the same side as before; an open
Curve takes one side whole and nothing is left behind the ball; a C-shaped
Freehand loop leaves the gap; Flip; Through and its cap, with a loop round
the whole ball leaving nothing; editing (move, add, change, take out, Apply,
Drop); Escape; one undo entry; the mirror; every control reachable without a
key.

### K3. The mask's shapes (issue 388)

**Built**, 2026-12-14.

With the mask in hand the bar's strip is Brush, Line, Polyline, Curve,
Freehand. Brush is the mask as it is. The others draw a sketch that masks its
side or its inside through `cutters_mask`, with the mask's own add and erase
and its feather, Flip, Through and Edit as for the cut. Ctrl with the cut
goes on working.

As built (`app/sketch_mask.rs`, `volume/mask_region.rs`):

- The mask is a third user of the sketch, `CutDrag::Mask` with
  `Offer::MASK` (all four shapes, closing), through the same state machine,
  layer, keys, Edit, twin and region as the cut. `apply_sketch` builds the
  cutters as it does for the cut and hands them to the mask.
- The region is `cutters_mask` with the *Feather* of the bar
  (`settings::MASK_FEATHER`, kept, 1 to 20 voxels either side; issue 407),
  which starts at the 2 voxels Ctrl with the cut has always used. It is the
  line's: the depth of a closed shape fades over no more than the narrow
  band, or a wide one would mask the wall behind. It is laid onto each drawn
  body's mask by `Volume::lay_mask_region` as one undo entry of the bricks
  it changed:
  **Add** takes the greater, **Erase** takes the region away
  (`min(p, 255 - r)`), **Soften** blends one pass of the mask card's Blur
  in by the region. The body's distances are not touched.
- Keys: the mask's meaning wins where the two meet. Ctrl or Alt, or the
  pen's eraser, unmasks, and the eraser with Ctrl or Alt adds, as the brush
  reads them; Shift
  (or the pen's Smooth) softens. So the mask's Line has no 15 degree steps:
  Shift cannot be both, and the mask's own meaning was kept. Ctrl with the
  cut still masks, unchanged. Which way it goes is what its drag began
  with, as Shift is, where the release is the Apply (issue 601).
- Through and depth are the cut's: a closed shape through, or with
  Through off to the depth the cut would stop at. Flip, Through and Edit are greyed as the
  cut's. The shape, Edit and Through are kept in `sketch.conf`
  (`mask_shape = brush` for Brush); Flip is not.
- The brush's radius, strength and falloff are greyed while a shape is
  chosen, and the ring under the pointer is not drawn.
- Found by the mask's property test, and mended for the cut as well: a
  Freehand drag's picture ended at the last point kept, at least 2 px
  apart, while the release added the pointer. A hook of 2 px at the end
  of a chord of 60 px turned the straight line through the ends by about a
  degree (arithmetic), so the cut and the mask took a sliver the shading
  had not shown, 14 points of the ball for the cut and 67 of the shell for
  the mask on that drag (measured by the tests' judges). The picture now
  ends at the pointer, as the release does. Entering another
  workspace drops a sketch up (the mask is in both Sculpt and Paint).

The S and U drags and the brackets, which changed the greyed size
and strength with a shape chosen, do nothing there since issue 442.

Not done: it was not seen on a screen.

### K4. The revolve's profile (issue 389)

The profile is a sketch, in any of the four shapes, with Edit on unless it is
turned off, so a vase is drawn, pulled into shape by its knots, and then
spun with **Revolve** on the bar. The layer draws the axis and the faint
mirror as `AxisLayer` does. A closed sketch is spun as a ring: its own
outline, with no caps to the axis, which is the "second line" the core's
notes say it lacks.

**Built**, 2026-12-14.

As built (`app/revolve.rs`, `revolve.rs` in the core):

- The revolve is the third user of the sketch, `CutDrag::Revolve` with
  `Offer::REVOLVE` (all four shapes, closing), through the same state
  machine, keys and Edit as the cut and the mask. Its own press, move and
  release collection is gone. A Freehand line is fitted as every sketch's
  is, within 6 px of the path drawn (`FIT_BOUND_PX`), so the profile spun
  is the fitted line and not every point of the drag; a Freehand line let
  go with its ends within the closing reach (28 px) closes, and is spun as
  a ring, unless it is a small ball's outline drawn a little off the axis
  (never further than the reach from where it began, an end nearer the axis
  than its ends are to each other, and they three quarters or more of its
  furthest from its start: closed, it was spun round a hole, issue 412), or
  either
  end is within the axis' snap (`AXIS_SNAP_PX`,
  4 px), when it stays open whatever the distance between its ends: the
  axis closes it, and a ball's outline drawn from the axis and back is a
  ball (`Sketcher::set_open_beside`). The cut's and the mask's Freehand
  lines close as before.
- The bar, while the axis is up: the four shapes and Edit, and with a
  sketch up **Revolve** (Enter) and **Drop** (Escape). No Flip and no
  Through. Freehand with Edit on to begin with; with Edit off the release
  spins. The shape and Edit are kept in `sketch.conf` (`revolve_shape`,
  `revolve_edit`), apart from the cut's, the mask's and Part's.
- The layer draws the dashed axis and the line's mirror across it, faint,
  closed if the line is. No region is shaded and there is no mirror twin.
  Shift steps the revolve's Line by 15 degrees, as the cut's.
- The line stays on the glass. Revolve maps it onto the plane through the
  target facing the eye and spins it about the camera's up through the
  target, as the camera has them when Revolve is pressed, so the view may
  be turned, zoomed or the window resized while the line is up.
- An open line is spun as before, folded and closed to the axis, to the
  bit: the core's fingerprint test of three open profiles is unchanged.
- A closed line is a ring (`Revolve::closed`): points within half a voxel
  of the axis are put on it and the rest folded to one side, an edge lying
  on the axis is left out of the distance (so a loop with a side on the
  axis is filled to it, with no wall there), and the distance is tabled as
  the open profile's is, both only as far from the outline as a voxel can
  tell (issue 410). One with points more than half a voxel either
  side is refused (`CrossesAxis`). A line of either kind nowhere half a
  voxel deep is `TooThin`, which is asked of the outline and not of the
  table's points, so it does not go by where the line is drawn (issue 409),
  but for widths within a few hundredths of a voxel of the least.
- The axis is sticky by pixels. Half a voxel is 1 px at the opening view
  (0.125 mm at 0.1245 mm a pixel, arithmetic), which no hand holds: a half
  disc drawn 1 to 5 px off the axis spun round a hole, and 2 px across it
  was refused (the review of pull request 408). So before the line is
  spun, its knots within `AXIS_SNAP_PX` (4 px on the glass) of the axis
  are put on it, a span between two such knots made straight (a smooth
  one bowed 5.3 px off the axis, measured, which the fit allows), and
  every point of the flattened line within 4 px is put on the axis. The
  core's half voxel stays as the floor beneath it. Past 4 px on the far
  side a closed line is `CrossesAxis`. Four is the review's cases, a hand
  3 px either side, and a pixel to spare; a knot is a point of the path
  drawn, so the fit adds nothing to it.
- A line refused with Edit on stays up with its status line
  (`CrossesAxis`, `TooThin`), to be mended by its knots; with Edit off it
  goes, as a refused cut's does.
- When the axis goes: another tool, or leaving Transform, puts it away
  with its line, and so does taking up measuring; putting it up drops
  another tool's sketch, named on the status line, and puts measuring
  down; while it is up Transform does not take up measuring of itself
  when the gizmo is refused (the body selected hidden), which had the
  press first; Escape puts away the line first and then the axis; a new or
  opened document drops the line and leaves the axis up; undo leaves a
  line up where it is. The body made is one undo
  entry, named "Revolved", the axis put down after it as before.

Not done: a profile kept after the body is made, to edit and spin again;
an axis placed or tilted by hand; a partial turn; a rectangle or an
ellipse; a self-crossing closed line is spun by the even-odd rule, its
alternate regions, which is what the core does and not something the
layer shows; it was not seen on a screen.

### K5. A brush stroke along a sketch (issue 390)

In Sculpt and Paint the bar gains **Stroke**: Drawn, as now, or Line,
Polyline, Curve. With one of those a press draws a sketch instead of
stamping, and applying it walks the flattened line on the glass, takes the
surface under each step as a drawn stroke does (`surface_under`), and lays
the brush along it at its own spacing, as one stroke and one undo entry.
Where the line leaves the model the stroke lifts and comes down again where
it returns. Shift's angle steps do not apply while Shift is Smooth: the
stage says which gives way.

**Built**, 2026-12-14.

As built (`app/sketch_stroke.rs`):

- The stroke is the fourth user of the sketch, `CutDrag::Stroke` with
  `Offer::STROKE` (Line, Polyline and Curve, closing), through the same
  state machine, keys and Edit as the cut, the mask and the revolve. The
  bar in Sculpt and Paint, with the brush tool, has **Stroke**: Drawn,
  Line, Polyline, Curve, a tip on each; with a shape, **Edit**, and with a
  line up **Apply** (Enter) and **Drop** (Escape). No Flip, no Through, no
  region shaded and no mirror twin drawn. (Transform has it for a cable
  alone: K6.)
- Applied, the line is not stroked by a rule of its own. Its flattened
  points are walked on the glass in steps of at most 2 px
  (`stroke_pixels`), and each step goes through the road a pointer takes:
  the press (`sculpt_press` and the press's tail, `drag_begun`, taken out
  of `on_pointer` for both), a move to each step through `pointer_in`,
  and the release. The moves wait in the queue a row of stamps waits in
  (`app/rows.rs`), in groups of four, which is a hand's frame of them
  (`A_HANDS_MOVES`), and each frame lays the groups it has 8 ms for, one
  at least. The brush takes `surface_under` and spaces its stamps
  as it always does. So a sketched Line lays, to the byte, the field, the
  paint and the mask a drawn stroke along the same pixels lays, for a
  sculpt brush, the brush turned over with Ctrl, the paint brush, a
  mirror, a masked patch and a row of a picture stamped, at whatever rate
  the drawn stroke's frames come; and it is one undo entry.
- Smooth is the exception, Shift's and the Smooth brush alike. It makes
  its wider move once a frame, so it follows how many moves a frame
  brings. A sketched Smooth makes it once for each group of four moves,
  however many groups a frame of the screen lays, so it is to the byte a
  drawn one of four moves a frame, on every machine (issue 414; until
  then it was made once for 64).
- While it is laid the status line says *laying the stroke*. What reads
  or changes the body, the brush or the view, a turn of the wheel too,
  lays the rest first: undo then takes the whole stroke back, and a save, a
  new document, a close, another workspace or the next press finds it
  whole. A pointer moved, a modifier and a key that does nothing by
  itself wait. The table is `lets_rows_wait` of `app/message_class.rs`.
- While it is laid the pressure is full, the lazy lead off and the pen's
  lean nothing, and the three are put back after, with the ring where the
  pointer is. The keys are read at Apply as a press reads them: Shift
  smooths, Ctrl, Alt or the eraser turns the brush over (it carves, or
  with the paint brush takes paint off). So Shift does not step a
  Line by 15 degrees here, as the mask's does not.
- Off the model: as a drawn stroke, nothing is stamped where the pointer
  meets no surface, and the stroke goes on when the line comes back over
  the model, from its last stamp (`Stroke::advance`). So the stamps that
  bridge a gap are laid on the straight between the last stamp before it
  and the first point after, as a mouse's are: across a hole or from one
  body to another that is through the air between them. The drawn stroke
  does the same, and the stage holds to it; whether a stroke should lift
  there instead is a question for both.
- A closed line is stroked round the loop and ends where it began.
- The line is the body in hand's wherever it begins, over another body too,
  where a pointer's press would choose that one; hidden, or outside the solo
  scope, it is refused as a press is. A click with Line or Freehand is no
  line, and chooses the body under it as a click with Drawn does; with a
  Polyline or a Curve a click is a point (issue 415).
- The strip is greyed (issue 333) for a brush that drags one press: Move,
  a picture pressed once (a row, with *Along* above zero, is laid), a
  part being added, the paint brush's Fill, Decal and Airbrush, and while
  the eyedropper waits for its press. The mask brush has no strip: its
  shapes are K3's.
- What puts a line down: Drawn chosen, or another shape, a brush the
  strip is greyed for, another tool, another workspace, measuring or the
  revolve's axis taken up, a new or opened document. Another stamping
  brush keeps it up, and lays itself along it. Undo leaves it up. A press
  on the navigation cube is the cube's, and a right press while
  the line's button is down is ignored.
- Edit is kept in `sketch.conf` (`stroke_edit`), off to begin with. The
  strip is not kept: Drawn at each start.
- What it costs is in `docs/PERFORMANCE.md` (`what_a_sketched_stroke_costs`):
  the drawn stroke's cost, over the frames after Apply.

Not done: pressure or taper along the line; a preview of the brush's width along the line;
a rectangle or an ellipse; Freehand, which is the drawn stroke; a sketch
kept after it is laid, to lay again. It was not seen on a screen.

### K6. A cable along a sketch (issue 571)

Reported by the maintainer on 2026-12-20: *"the pipe/tube brushes don't
seem to actually use the new curve settings. It would be nice to preview
the actual state of the tube mesh to be created/added when dragging the
line nodes around."*

**Built**, 2026-12-20.

As built (`app/sketch_tube.rs`, the tube's mesh in
`app/insert_preview.rs`):

- With a cable in hand, *Cable* (laid) or *Hung cable*, the Stroke strip
  of K5 is live, in Sculpt and on Transform's Place, where Apply adds the
  cable as a body of its own as a drag there does (Paint puts a cable down
  and takes up the paint brush), and offers Freehand besides
  (`sketch::CABLE`). With Drawn the drag lays or hangs the cable as it
  always did. With a shape a press draws the sketch, through the same
  state machine, keys and Edit as K5's.
- What the cable follows is `Hani::cable_line`. Laid: each pixel of the
  line, in steps of 2 px (`stroke_pixels`), is dropped onto the model
  along the view as the drag's pointer is (`Hani::cable_point`), and a
  point kept each `LAID_STEP` of the radius, as the drag keeps them
  (`laid_takes`, which both ask), with the line's last. Off the model in the middle of the line nothing is found and the cable
  runs straight to where the line comes back, as the drag's does. An open
  line's ends off the model are kept, through the air at the depth of the
  cable where it meets the model (`Hani::laid_along`, issue 592). Hung, a Line or a Polyline: each
  knot is an end on the model and between each two the cable hangs by
  *Sag* (`solid::hang`, as the hung drag's); a knot off the model hangs
  nothing and the status line says so. Hung, a Curve or Freehand: the
  line itself, through the air, at the depth of the model under it
  (`Hani::sketch_anchor`, as a cut's outline is put), with no sag.
- A closed sketch is a loop, with a last run back to the first point and
  no ends.
- The tube is the surface of the very pieces Apply joins, their mirrors
  among them (`Hani::preview_cable`, which the hung drag uses too), and
  not a mesh swept along the path, which folded through itself at a sharp
  turn and a crossing (issue 592): surface nets on a grid that is only
  where the surface is (`insert_preview::surface_of`). Where the cable is
  added to the body in hand its distance is eased into the body's by the
  join's own formula (`solid::nearer`), so the soft join is drawn, and what
  lies inside the body is left out. A hung cable that still waits is joined
  when the next line is begun (`Hani::sketch_pressed`), as at the press of
  a drag, so the tube is drawn on the body Apply finds. Under a mask the
  whole cable is drawn. A cable whose copies are too many to mesh each where
  it is (`insert_preview::too_many_copies`: a long thin one, mirrored) is
  meshed once without the join, and the others are that mesh carried
  (`copied`), through each other where they cross. The cells are sized for
  all the copies together (`carried_cell`), and past two million triangles
  no more copies are drawn (`MOST_CARRIED`). A body of its own, and a cable taken
  away with the invert key (drawn red), are drawn whole and with no join.
  Runs that are straight on to a fiftieth of the radius are drawn as one,
  and a cell is a quarter of the radius, up to three quarters for a very
  long cable. It is made again only when what it is made from changes
  (`Sketched`: the sketch, the view and the viewport, the radius, *Held
  off*, *Sag*, the ends, *Soft join*, whether it is a body of its own or
  taken away, the symmetry, the active body and the history's revision),
  after every message. A knot dragged moves it at the next frame, as the
  line itself moves.
- Apply (Enter) is `Hani::lay_cable`: the drag's own pieces, join and
  setting down (`set_down`, taken out of `add_released` without change),
  so one gesture and one undo entry. Escape adds nothing.
- The cable's thickness is its own (`Owner::Cable`, `app/tool_own.rs`,
  issue 446): `self.brush.radius` while the cable is in hand, which both
  the tube and Apply read.
- In Sculpt, Shift at Apply, or a pen's button set to smooth, smooths
  along the line (issue 570): `Hani::tube_wanted` asks
  `Hani::smooths_over`, the rule's home, and the line goes to
  `lay_stroke_along`, which lays it as a Shift drag along it would, the
  Smooth brush at the cable's thickness, setting nothing down. No tube
  is drawn while it is held.
- A move of a knot remakes the tube in 2 to 7.5 ms in release at the
  worst, and a move of a Freehand line of 5,083 pixels in 6 to 21; the
  tables are under "The cable's preview is its surface" in
  [`PERFORMANCE.md`](PERFORMANCE.md).

Not done: under a mask the tube shows the whole cable, of which Apply adds
what the mask lets through; a shape, a body or a map being dragged out is
drawn without its soft join. Paint puts a cable down, and is to: the
maintainer saw no use for one there (2026-12-30, issue 592).

## 7. Not in any stage

Each is a ticket when someone wants it.

- **A rectangle and an ellipse.** Two more ways to make a closed sketch.
- **Parting along a curve.** A parting needs a face to raster and a
  direction for its pegs (`part.rs`), and has them for a plane only.
- **Measure and the ring's handles** on the sketch's knots and its
  pixel-to-world helpers. (The cables are K6.)
- **Pressure along a sketched stroke**: it is laid at full strength.
- **A sketch kept after it is applied**, to be applied again or changed.
