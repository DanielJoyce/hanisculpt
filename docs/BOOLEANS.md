<!-- SPDX-License-Identifier: AGPL-3.0-only -->

# Boolean groups

Asked for by the maintainer on 2026-11-28: *"I want hierarchy to support
nesting with groups and Boolean ops between nodes resulting in a groups and
group nodes can be transformed with the gizmo, and the Boolean ops can baked
in which collapses nodes and replaces them with the result. The Boolean is a
bit tricky because the order can matter in some cases ( union vs diff ) so
think about a way to show this and spend some time getting it right."*

## What a boolean group is

A folder in the bodies list is a **group**, as it has been: it holds rows and
changes nothing about them. A group can be made a **boolean group**. Then its
children are its operands, read **top to bottom**, and what the group shows
is one solid:

```text
result = child 1
result = result  op 2  child 2
result = result  op 3  child 3
...
```

Each child after the first carries one operation:

| Chip | Operation | What it does to the result so far |
|---|---|---|
| **+** | Add (union) | adds the child's solid |
| **−** | Cut (difference) | takes the child's solid away |
| **∩** | Keep (intersection) | keeps only what is also inside the child |

The first child is the **base**, and its chip says so: an operation on the
first row would have nothing to work on.

A child that is itself a group stands for its own result: a boolean group
for its fold, a plain group for the union of everything in it. So groups
nest, and the nesting is the brackets.

## Why the order is a fold, top to bottom

Order matters: `(A + B) − C` is not `A + (B − C)` when `C` overlaps `A`.
Three ways of showing that were weighed.

1. **A tree of binary nodes**, each with two slots, as a CSG tree is drawn
   in a textbook. Every bracket is explicit, but a chain of five cuts is
   five levels deep, past the eight the list allows, and the list stops
   reading as a list of parts.
2. **An operation per row with an unordered set**, as some modellers do:
   unions first, then differences. Simple, and wrong for exactly the case
   the maintainer named: a part added back inside a hole after the cut
   cannot be said.
3. **A left fold down the list**, as a modifier stack or a feature
   timeline reads. The order on screen is the order applied, and moving a
   row up or down is how the order is changed, with the drag the list
   already has. Brackets are a nested group.

The third is taken. What keeps it honest is that the order is shown, not
implied:

- the chips on the rows, read down the list;
- the group row's tooltip spells the fold out with every bracket, as
  `((Body 1 − Hole) + Boss)`, so what the rows mean is never a guess;
- a row moved within a boolean group changes the result at once, on the
  model, so the order is seen as well as read.

## In the list

- A folder row has a **∪** chip. Pressed, the folder combines its rows; lit,
  it does, and its tooltip spells the fold out with every bracket.
- A row inside a combining folder has a chip with its operation, **+**,
  **−** or **∩**, pressed in turn through the three; the first row says
  **Base**.
- A folder that combines, with a row that joins, has a second chip beside
  the **∪**: a rounded corner. Pressed, **SOFT JOINS** comes up first on the
  Model tab (the Layers tab in Paint), with a number for each row that
  joins: how far its join to the rows above is rounded, from none to three
  voxels. Pressed again it is put away. It was one number under the list,
  for the body in hand, shown where that body joined and gone where it was
  the base, so the list moved up and down as rows were chosen (found by the
  maintainer on 2026-11-28).
- In COMBINE, on the Model tab of Sculpt, Transform and Print, **+**, **−**
  and **∩** put the body in hand and the body below it into a new folder
  that combines them, the one below the base and the one in hand added, cut
  or kept. **Bake** shows while the
  body in hand is in a combining folder.
- A hidden row is left out of the fold, which is how a cut is tried with
  and without.

## On the model

- A combining folder's result is drawn in place of its rows, in their paint
  and finish as a bake would leave it: the base's, and an added row's where
  that row has material and is painted; a cut or a kept face bare. Worked out at each vertex as
  a brick of the result is meshed (`result_paint.rs`), so nothing more is
  kept, and a stroke of paint on a row shows on the result as it lands.
  Where one row alone reaches, its own mesh is drawn, and not a second one
  (`handed_on.rs`).
- While the body in hand is inside it, the rows that cut or keep are drawn
  see-through, as the Others button draws bodies, so that what does the
  cutting can be seen, picked and sculpted: reddened for a cut, bluer for a
  keep (`hani_gpu::tint`).
- The result follows its rows as they change, a brick at a time: every body
  shares one lattice, so each operation is a pointwise `min` or `max` of two
  fields and a brick of the result depends on that brick of each row and
  nothing else. A stroke on a row, or a row moved with the gizmo, shows in
  the result as it lands. A change to the arrangement (a chip, a row moved
  in the list, an eye, an undo) builds every result again, on every core.

## Baking

**Bake** collapses a combining folder into one body that holds its result,
named as the folder was, where the folder was: the base, with each row after
it applied in turn, and nested folders collapsed first (a plain one as the
union of what it holds). The base keeps its paint and its mask; what an
added row brings is carried as a merge carries it, its metal, chrome and
varnish on layers of their own (`paint/joined.rs`), and a cut face is bare.
The crumbs that its cuts and keeps leave go with them, as with any cut
(`cut/crumbs.rs`, issue 400): a piece of 64 voxels or fewer, cut from one of
more than 512, that is not masked and that no row added after the cut is a
part of. The folder shows them until then, and an export of it unbaked has
them. A folder in the folder loses its own before it joins the rows above
it, so where it cuts, it cuts less by them than was shown. One undo puts the
folder, its rows and the base's field back. A folder with a hidden row is
not baked: the row would be lost or left out, and the status line says to
show it or delete it. Nor is one whose body would come to more layers of
paint than a body holds.

## Saved

The arrangement is saved in a section of its own at the end of the file
(`HANIBOOL`, a row of the table of sections in `io/project/sections.rs`):
for each row that combines or does not add, its place in the table and one
byte. A document with none has no such section and is byte for byte what
it was. The results are not saved; they are built again on load.

## Fields

`min(a, b)` for an add, `max(a, -b)` for a cut, `max(a, b)` for a keep, on
distances held in the narrow band. The cut and the keep are exact only near
the surface they make, which is all the band holds anywhere.

## Soft joins

A row's soft join, from none to three voxels, is the polynomial smooth
minimum of the two fields (a smooth maximum for a cut and a keep), worked
out at each voxel from the two values there. It rounds the crease where
the two surfaces cross. **It also draws together shapes nearer than its
width, touching or not:** midway between two shapes `g` apart both values
are `g / 2`, and the result is `g / 2 - soft / 4`, so at three voxels
shapes under one and a half voxels apart are bridged and shapes up to
three apart bulge toward each other (arithmetic). The tooltip on each
*Soft join* number says so.

- **The insert brush joins by one voxel unless asked.** Until issue 240 a
  shape set down in Sculpt was joined with a soft join of three voxels by
  default, and the maintainer found shapes set down near each other drawn
  together: "like the other meshes have a force field. Doesn't even have
  to touch." It was made none, and a hard crease is drawn with a dark
  fringe (issue 251); the maintainer: "One voxel is fine for smooth".
  Where a field is nought a voxel or more from the other shape the two
  values are a voxel or more apart and a join of one voxel is hard there,
  so that surface is not moved, and only shapes under half a voxel apart
  are bridged (arithmetic). The mesher puts the surface on an edge from
  the values at its two ends, up to a voxel off it, so measured through
  the pointer (`app/join_tests.rs`), against each ball as if set down
  alone, a crossing moved by up to 0.12 of a voxel with the other a voxel
  off, 0.006 two off, and none from four (a sixth, 0.021 and none, on an
  edge pointing straight at the other: arithmetic); the old three voxels
  bridged them a voxel and two apart. A brush file that names no join
  reads as none, as it always has; a new insert brush is written with
  `join:1`; a brush or group kept with `join:3` keeps it, and still draws
  its neighbours together.
- **Past the band.** Where either field is at the end of its band (it says
  "at least this far", not how far) the join is hard.
- **A soft join is baked as it is shown**, to the bit but for the crumbs
  that go (Baking, above), at every width: the bake works out the same
  smooth minimum at each voxel (`fold_tests.rs`). So its values beside the
  crease are the smooth minimum's, lowered where no surface is, and not
  distances. Counted on two balls from two voxels deep to two apart, added,
  cut and kept: 30 values within half a voxel of nought with no surface
  beside them for the hard join, 33 by one voxel, 62 by three, the same
  shown and baked. What reads them as a surface is to take the surface from
  the mesher's crossings instead (pull request 248, for the paint and the
  ring).
- A plain folder among the operands is the hard union of its rows, as the
  bake has always collapsed it; it was drawn with its rows' own softness.

**Tried and not shipped** (the history of pull request 246, so that none
is tried again blind):

- *A join weighted by where two shapes meet.* A meeting was a voxel where
  `|a| + |b|` is under a voxel, and the softening reached round it to
  `2 soft + 1` voxels. Shapes a voxel apart resting on a ball were the hard
  join to the bit; but a dab near a crease cost 59.3 ms against 2.1 on
  main, each brick reading the bricks round it.
- *The same, the meeting a cell both surfaces cross and the softening
  licensed only where a voxel faced the two faces the meeting did.* It
  left shapes that did not cross the hard join to the bit and rounded a
  ball's crease with the body voxel for voxel. It did not pass: two balls
  a voxel apart at three voxels, at the default lift, were bridged, 14
  voxels at 1 mm, 22 at 1.5, 4 at 2, 1 at 4 (14, 23, 30, 64 for the
  smooth minimum); the second ball's own crease with the body runs 1.6
  voxels from the first, and a fillet three voxels wide laid in it
  reaches the first whichever way it faces. A dab near a crease cost
  27.5 ms against 2.1.
- *A soft join made a distance again at the bake.* The voxels it moved
  were solved for their distance to the surface by the narrow band's
  sweep over each brick and four voxels round it. Solving every voxel
  moved the surface the folder showed, a crossing by up to 0.61 of a
  voxel on a cut leaving a thin wall. Holding the voxels with a
  neighbour on the other side kept every crossing, but the mesher's
  normal reads all eight corners of a cell, and a corner across a
  diagonal was solved: normals turned at the bake by up to 3.7 degrees on
  an add and 36 on a cut leaving a thin wall (184 of 346 cells). Holding
  every voxel with any of its 26 neighbours across changed no cell, and
  left the values it was for (ghosts 15 to 14, 7 to 7, 11 to 11). Either
  way the bake cost three to eight times main's on the cores (99 to 102
  ms against 25 to 27 for a 4 mm ball on a 30 mm figure at 0.1 mm, 345
  to 354 against 44 to 45 for a plate set flush).

## Moving a folder

With the Transform tool up, pressing a folder's row puts the gizmo on the
folder, about the middle of every body under it; pressing a body's row, or
picking a body on the model, puts it back on that body. A drag draws every
body under the folder, and a combining folder's result, through the drag's
map while the handle is held, and on the release each body is built again
at the whole placement from its field as it was when the gizmo armed, so
drags do not compound. Putting the gizmo away commits one undo entry for
the whole folder; Escape puts every body back. See `app/group_gizmo.rs`.

## Not done

- A varnish's finish on a row is not drawn on the result until it is
  baked.
- Picking a point on a result picks the row whose surface is there.
