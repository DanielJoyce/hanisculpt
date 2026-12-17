<!-- SPDX-License-Identifier: AGPL-3.0-only -->

# HaniSculpt: the plan, and where it stands

What each stage of the work is, how far it got, what is still open, and
the decisions that shape it. What was measured is in
[`PERFORMANCE.md`](PERFORMANCE.md); the rules of each part of the code are
in [`guidelines/`](guidelines/README.md); a tool with a design of its own
has its own document, linked from its row. How each finished stage was
built, and what building it found, was cut from here on 2026-12-16
(issue 466) and is in git: this file as it stood at commit `6278c1c`.

## Where it stands

Kept current as stages land. The last column is what each stage said it
left when it landed; some of it has been done since, and what is still
wanted has a ticket.

| Stage | State | Left open when it landed |
|---|---|---|
| S0 Groundwork | **Done**, 2026-11-22 |  |
| S1a Decimated export | **Done**, 2026-11-22 |  |
| S1b Parting with keys | **Done but for a preview**, 2026-11-23 | A preview of the cut faces and keys while the line is dragged; an exploded view |
| S1c Overhang view | **Done**, 2026-11-23. Not in the first plan |  |
| S2 Mini painting | **Done**, 2026-11-23. Painting by filament slot and *Mix paints* removed 2026-11-25, the slot channel 2026-12-15 (issue 190); paint is colour layers ([`PAINT-RACK.md`](PAINT-RACK.md)) | Broad occlusion from the form pyramid was not built; pooling reads the rolling ball instead (row below) |
| S3 Brush engine, surfaced | **Mostly done**, 2026-11-23 | The gesture warps (twist, an elastic grab); a Layer brush capped at a height above the stroke's start |
| S4 Form tools | **Begun**, 2026-11-23: bulk the body and the detail gain | The bulk brush and form smooth. Posing is not planned |
| S5 Unwrap and bake | **Done**, 2026-11-23, and the occlusion and normal maps 2026-11-26 |  |
| P Painting engine | **Done**, 2026-11-23 (P1 to P4). The recipes it was to retire (P5) went with *Mix paints*, 2026-11-25, and the slot channel, 2026-12-15 (issue 190) |  |
| B A brush is its settings | **Done**, 2026-11-23. B5, brushes that stamp a shape, came as the brushes that add and vector displacement (C), 2026-11-24 |  |
| M Reading sizes | **Done**, 2026-11-23 |  |
| C Brushes to hand | **Done**, 2026-11-24 |  |
| U Workspaces | **U1 to U4 done, U5 in part, then R1 to R3**, 2026-11-26; four tabs a workspace, 2026-12-11 (issue 270): [`WORKSPACES.md`](WORKSPACES.md) | U5: Transform's placement (issue 77), a drawn falloff (issue 78) and pressure curve (issue 76) |
| Paint rack | **Done**, all six stages, 2026-11-25: [`PAINT-RACK.md`](PAINT-RACK.md) |  |
| Ring cut | **Done**, all four stages, 2026-11-26: [`CUT-RING.md`](CUT-RING.md), issue 105 |  |
| Modelling tools | **Done**, 2026-11-26: [`MODELLING-TOOLS.md`](MODELLING-TOOLS.md). Not in the first plan; asked for by the maintainer |  |
| Name and welcome screen | **Done**, 2026-11-26, at the maintainer's word: *Eitri Sculpt* first, then **HaniSculpt** with Haniko the same day ([`HANIKO.md`](HANIKO.md)) |  |
| Web version | **Runs, and opens and saves**, 2026-11-26: [`WEB.md`](WEB.md) | One core; no autosave and no settings kept between visits; the rest under "Not done" in `WEB.md` |
| Help | **Done**, 2026-11-26 |  |
| Snip and report | **Done** on the desktop, 2026-11-26 |  |
| Reference pictures | **Done**, 2026-11-27 | placing a picture by dragging it in the viewport; more than one picture a plane; mipmaps, so a picture seen small shimmers |
| Brush pictures of your own | **Done**, 2026-11-27 | removing a kept picture from inside the application; a brush file handed to someone else does not carry its picture with it; in a browser the pictures last the session |
| Save, Save as new, Revert | **Done**, 2026-11-27 | Paint's palette under the pointer draws the rack but is still sized as the brush grid; the tools that are not palette brushes (mask, cut, deformers, revolve) have no kept settings to save; a brush of the user's own already saved over by another kind has no way back, and one that came with the application and was saved over by another kind still stands in its group, among Transform's parts if that group is Add |
| Interface size | **Done**, 2026-11-27 | Auto asks the monitor once, at the first frame, and not again when the window moves to another; the other icon buttons on rows (a body's eye and solo, a layer's) keep their 11 px icons, to keep rows as tall as they were |
| Insert turn and depth | **Done**, 2026-11-27 | a picture of a cable or a map, which do not turn; the cost of a body's picture was not measured (a shape's three pictures took 0.01 s in the test run) |
| Print, pegs, ring speed | **Done**, 2026-11-27 |  |
| Glaze, and paint edges | **Done**, 2026-11-27 |  |
| Brush edges fade out | **Done**, 2026-11-27 |  |
| Sponge and drybrush without texture | **Done**, 2026-11-27 |  |
| Tooltips | **Done**, 2026-11-27 |  |
| A dragged part follows the gizmo | **Done**, 2026-11-27 |  |
| Paint carried onto a sculpted surface | **Done**, 2026-11-27 |  |
| About | **Done**, 2026-11-27 |  |
| Pooling reach | **Done**, 2026-11-28 | a glaze does not pool, by design: Glaze's blend reads no shape |
| Every kept setting has a control | **Done**, 2026-11-28 | no test fails a new kept setting that has no control; `update.state` and the crash and journal files are the application's own record, not settings, and have none |
| Extract and peel: smoother faces | **Done**, 2026-11-28 | the shell's inner wall, built the same way, was not smoothed; the side wall still follows the mask's threshold seed by seed |
| Touch gestures | **Done**, 2026-11-28 | a two-finger twist does not roll the view; no one has tried it on a real tablet yet |
| Extract and peel: feathered by the mask | **Done**, 2026-11-28 | no paint is carried onto the plate; the threshold of one voxel was chosen on the screen and not measured |
| Sponge preview of what it will catch | **Done**, 2026-11-28 | its cost was not measured; it walks the same voxels as the drybrush's, which `what_the_catch_costs` measured at 5.7 ms for a 10 mm brush |
| About: the graphics adapter, and Updates | **Done**, 2026-11-28 | asked without the window's surface, so on a machine with two adapters it could in principle name another than the window's (the line's tooltip says what it is) |
| Tooltips on every button, held by a test | **Done**, 2026-11-28 | the test reads the source, so a button made some other way (a new helper named otherwise) is not caught; the folding headings `ui::section` and `ui::disclosure` have no tip, their caret saying what they do; a menu entry's tip, shown below it, covers the entry beneath while it shows |
| Boolean groups: combine, show, bake | **Done**, 2026-11-28 | a folder is not yet moved with the gizmo as one (next); a result is drawn in clay, without its rows' paint; see-through rows are not tinted by their operation; the joins are hard, with no blend **The soft joins moved to the folder's chip, 2026-11-28**: the one number under the list, shown for a row that joined and not for the base, moved the list as rows were chosen ("it jumps up and down showing / hiding soft blend at the bottom"). A second chip on a combining folder brings up SOFT JOINS in the Inspector (first on the Model tab since issue 270, piece 2), a number a row. |
| Folders under the gizmo | **Done**, 2026-11-28 | the ceilings are summed over the folder's bodies, and a refusal names no coarser voxel as a body's does |
| The insert brush: placed, joined when done | **Done**, 2026-11-28 | no screen check of moving a placed shape before it is joined (the folder gizmo's own check covers the move) **A cut is made at once, from 2026-11-28**, the same day: the maintainer found the cutter left see-through over its hole in the way ("it should just avoid that as it takes a click to dismiss"). And a soft join no longer touches the body away from the shape: the end of a band was being taken for a distance, and the whole body's outer band was lowered (`BoolOp::apply_soft`). |
| Radial symmetry | **Done**, 2026-11-28 | stage two (the next row) makes the frame the body's and keeps the radial copies in the file |
| Symmetry local to the body | **Done**, 2026-11-28 | the planes are not drawn moving while a handle is held, only once it is let go; a body added, or copied, starts in the room's frame rather than its own middle; a body with radial copies that does not straddle the axis is not refused them |
| Symmetry: the three gaps closed | **Done**, 2026-11-28 | an imported body starts in the room's frame |
| Boolean groups: paint and tint | **Done**, 2026-11-28 | a varnish's finish on a row is not drawn on the result; a nested combining folder's paint is worked out again for each level, once per brick meshed |
| Symmetry settings per body | **Done**, 2026-11-28 | settings were not undone with Ctrl+Z (the next row); a folder has no symmetry of its own, and sculpting reads the body in hand's |
| Symmetry settings undoable | **Done**, 2026-11-28 | a plane turned off by itself (the body moved away from it) is not a step, so an undo does not turn it back on |
| The pen, from the compositor | **Done** under Wayland, 2026-11-27 | Windows and macOS keep the readers they had; under X11 nothing changed; the window is not moved or resized by a pen on the title bar or the frame (the compositor wants a mouse's press for that); the pen's wheel and the tablet's own buttons and rings are not read; two pens at once are taken for one; a tooltip and a menu under the pen were tested through iced's loop and not seen on a screen; what pointer the compositor draws for the pen was not looked at; not tried on GNOME or a wlroots compositor |
| The pen's and the tablet's buttons | **Done** under Wayland, 2026-11-28, issue 222 | under X11, Windows and macOS the pen's buttons are the system's (the X server, and Windows, make the pen a mouse themselves, so a button set to undo would still be a right click there) and the rows set what is used only under Wayland; the tablet's rings and strips, and its buttons' modes, are not read; whether KWin hands the pad's buttons of the maintainer's Intuos to a window, and not to its own settings, is not known; the pen's other settings (pressure, the curve, tilt) are still not kept in a file |
| Clay under a leaning pen | **Done**, 2026-11-27 | how fast clay builds up was left as it was, about 0.35 of the radius a pass and 23.6 mm after fifteen with a mouse (issue 179; since done, the row below); not seen on a screen after the change, the session having been locked; the mask and paint brushes still lean; a faint cross-hatching of triangles in a stroke's shadows, seen by the maintainer, is issue 178 |
| How fast clay builds up | **Done**, 2026-11-27, at the maintainer's word, of issue 179: "strength should affect build up ( the setting ) which of course clay uses" | below a strength of about a quarter a pass goes as the square of the strength (the plane and the blend both follow it), so Clay at its own default of 0.15 lays a tenth of a millimetre a pass where it laid six tenths, and whether its default strength should rise is the maintainer's to say; fifteen passes still stand taller than Draw's (6.80 mm at 0.3 to 4.04), not looked into; the brush pictures of Clay and the brushes like it are, by the rule, lower than they were, and were not looked at; not seen on a screen, the session having been locked |
| Test time | **Looked into**, 2026-11-27 (issue 199); the core built at `opt-level = 3` in the dev profile; the application's long tests cut, 2026-12-15 (issue 195) | no test sets a shape down at the largest size, since one release of a ball alone there measured 2.3 s and 1.39 GB at the peak; the core's long tests (197), a pool a test (196), the gate's other commands, which are the maintainer's (198), and CI (183 to 185). **The gate's release run of the core is dropped**, by the maintainer on 2026-11-27 ("#198 drop it"): it ran the dev run's tests again less the four that need debug assertions, for about 107 s an edit to the core, and CI never ran it. `CLAUDE.md` no longer names it, nor how long any test takes. Found on the way and not about speed: releases are published unsigned, so no copy is offered an update (181); the tests read and delete the user's real crash report (194; mended on 2026-12-09: an application a test builds is handed a folder of the test's own for its files, the free functions of `paths.rs` give a test build a folder of the test binary's, and no test makes a virtual input device unless `HANI_TEST_UINPUT=1` is set: the three that make a pen or a puck skip without it, and CI sets it); a property test of the bend's inverse failed once on macOS and its seed was not kept (182; it failed again on Linux on 2026-11-30 with the case in the log, a slight bend's radius swallowing the point's own place, and the bend's maps were written again without that difference). The survey of the codebase with `tokmd` is issues 186 to 193 |
| Glazes, washes and contrasts as films | **Done**, 2026-11-27 | metallics, gloss and varnish under a physically based renderer; a near-empty channel over white comes out up to 7 levels light; the cost of a Glaze layer's occlusion is not measured |
| Breaking up `app.rs` | **Done**, 2026-11-27, the first step of issue 189 | `Hani`'s 150 fields, `message.rs` and `panel.rs`, which are the issue's later steps |
| Timeline removed | **Done**, 2026-11-27, at the maintainer's word (*"Pull it out"*) |  |
| Lighting, stage one: the model | **Done**, 2026-11-27, stage one of issue 203 | the Lighting block, the material chooser and the settings they keep (stage two); a slot paint's finish drawn; flakes in the paint's picture; WebGL2 checked by translating the shader, not by running it in a browser |
| Lighting, stage two: the block | **Done**, 2026-11-28, stage two of issue 203 | dragging a light on the model or on a small ball; shadows cast by one part on another; an environment picture from a file; a material a body; the paint's picture on the rack and in the designer lit by the rig (it keeps its own light) |
| Finishes that blend | **Done**, 2026-11-28 | flakes in the rack's paint pictures; a slot paint's finish drawn; the chrome horizon stepped by the mesh's normals |
| Sparkle size | **Done**, 2026-11-28 | a paint's own sparkle size; flakes in the rack's pictures |
| Varnish clear, a kind of its own, and a flatten that keeps the metal | **Done**, 2026-11-29, issue 240 | a merge of bodies brings no metal |
| The rolling ball: pooling, drybrush and sponge | **Done**, 2026-11-28 | a frame that puts a waiting wash together again takes up to 20 ms, against 5; in a browser the relief is worked out on the window's thread; the tangent planes' error on tight curves |
| The library, stage one | **Done**, 2026-11-28, stage one of issue 215: [`LIBRARY.md`](LIBRARY.md) | Stages 2, 3, 4 and 6 of `LIBRARY.md`; renaming and removing are not reached from the interface; the old folders are not removed |
| Insert brushes hold several models | **Done**, 2026-11-28, issue 218, with stage five of the library ([`LIBRARY.md`](LIBRARY.md)) | a model is made ready on the thread that draws; a group handed to somebody does not take its models; nothing removes a model from the library; stepping through models from the keyboard |
| Smooth that reaches, and Smooth all over | **Done**, 2026-11-29, in seven rounds (issue 271, closed not planned 2026-12-06) | a ball comes in by a blur's worth a pass and a wall under about half the brush's radius wears through, both by design now; the two sides of a mirrored stroke come out 0.084 voxels apart by frames; how much a stroke takes varies with the events to a frame by up to an eighth; the press's residue; the strength of the button is not kept; not seen on a screen since round six |
| The tool menu is Space's, at the pointer | **Done**, 2026-11-30, issue 240, the menu's part | Space is a fixed key, in no file (there are no bound keys to add it to); the pen's lower button, which was a right click, no longer opens the menu: under Wayland it can be set to *The tool's menu*, and under X11, Windows and macOS (issue 236: the system makes the pen a mouse before the application sees it) a pen user must press Space; the audit of every icon button (the second pull request) |
| One component for an icon in a button | **Done**, 2026-11-30, issue 240 | the palette's tiles, the insert brushes' models and the designer's picture are tiles and not icon buttons, and their textures are still made at a fixed pixel count (soft, not small, above a factor of 1); the scan cannot see a picture handed to `button` from a variable |
| The insert brush joins by one voxel unless asked | **Done**, 2026-11-29, issue 240 | a soft join wider than a voxel that rounds its crease and leaves a neighbour alone, and a field that is a distance again after one without the shading changing (a ticket); brushes and groups kept with `join:3` are not changed and still draw their neighbours together, since nothing tells a chosen 3 from the old default, and are the user's to set by hand; not seen on a screen |
| Redraw on change | **Done**, 2026-11-30, issue 50 (part of #62) | the redraws the pen asks for while it is still or away, ten a second where a tablet is plugged in and one every five seconds where none is; the devices listed in Preferences are brought up to date at the next input |
| A sampler that keeps its brick | **Done**, 2026-11-30, issue 54 (part of #62) | a sampler kept a thread for `Lent` and `Draped` (they make one a read), the lent body copied dense for a drag, the other callers of `sample_world`; not seen on a screen, nothing looks different |
| Ghost cells and the brush ring | **Done**, 2026-11-30, part of issue 240 | the operations themselves are not changed (the soft join is another piece of issue 240, and the engine's redistance is for the whole body and not a stroke's region); the stamps still ask a voxel beside the surface at its step down the gradient where that step lands off it; at 0.25 mm a voxel and a 2 mm brush the preview costs 0.06 to 0.11 ms more than the squares did (0.35 to 0.40 ms, measured); the preview meshes the active body and not a folder's drawn result or a mirror's twin (as the squares did); a large brush on a fine model still costs about a tenth of a second a move on the window's thread (49 ms against main's 104 at 0.1 mm and 10 mm, the reviewer's measure), less than main's; judged on pictures rendered offscreen and not in the running application |
| Maps held at their largest, and a map's own body without its plate | **Done**, 2026-12-04, issue 278 and the first two parts of issue 277 (its foot, mesh models dragged large, is open) | what a map lowers is not in an added body, and what it raises is not in a cutter; a move of a map at its largest is a third of a second, and up to twice that with sixteen stamps ([`PERFORMANCE.md`](PERFORMANCE.md)); what fits is read at 25 by 25 points, so over a narrow hole the size held can jump; a map is still stamped in Sculpt and not placed as the other inserts are |
| A picture each, and no stamp in Paint | **Done**, 2026-12-05, issues 275 and 265 |  |
| A workspace's brush, whole | **Done**, 2026-12-10, issues 296, 298 and 266 |  |
| What an action said, over the prompt | **Done**, 2026-12-10, issue 283 and item 3 of issue 269 | what a refused stamp says is tested only by its words, since issue 277's hold keeps a drag from asking for one too big |
| Flakes under the Sky | **Done**, 2026-12-12, issue 367 | a clear coat over a metallic reflects about each flake as the metal does (one lobe), where a real coat would mirror about the smooth surface; with the whole ball in view at 0.2 mm under Studio, 82.6% of the ball keeps its colour when the camera moves a little, from 92.4% |
| A preset keeps its changes | **Done**, 2026-12-12, issue 372 | no mark on a changed preset; the lights are still written half a second after the last change (since issue 425, 2026-12-16, a close writes them as well) |
| A layer's row chooses it | **Done**, 2026-12-12, issue 375 | a double press on a row does not begin a rename as a body's does (the second press lands in the active row's field only when it is on the name); the rows give no sign under the pointer but the pointer's hand; macOS and Windows were not run |
| The dock's width, dragged | **Done**, 2026-12-12, issue 377 | the application does not know its window's width, so a window narrower than the dock and the rail gives the viewport nothing (the handle is still there to drag back); no narrower than 276, which the blocks were laid out for; the rail on the left is not dragged; a browser does not keep the width; the handle has no tip and no key; macOS and Windows were not run |
| Performance | **Under way**, since 2026-11-24: [`PERFORMANCE.md`](PERFORMANCE.md) | Its tickets, in `PERFORMANCE.md` and issue 62 |
| The sketch | **Done**, 2026-12-14, issues 385 to 390: [`SKETCH.md`](SKETCH.md) | Each stage's own, in `SKETCH.md` |
| The view's projection | **Built**, 2026-12-15, issue 416 | the brush, the gizmo, the ring cut and the decal take the camera's sight lines and sizes but no test drives them orthographic; at the zoom floor a point far down a pick ray is drawn up to about 3 px off its pixel, made by unprojecting through the inverse of the whole matrix (`OrbitCamera::ray`), as on main; a closed sketch in perspective is still shaded as a cone and swept as a prism (ticket 399; orthographic the two are one); the shortcut is not in the keys table, which binds brushes only; a browser keeps neither setting; not seen on a screen; macOS and Windows were not run |
| A number entered is kept, and a close keeps what is owed | **Done**, 2026-12-16, issues 425 and 374 | the pen's Pressure, Curve and Tilt (issue 268); a replay that quits does not flush; the puck's settings that fail to write say so only in the log |

## What the open stages still need

- **S1b, parting with keys:** a preview while the line is dragged (the
  cut faces, the keys, and what could not be keyed; today the status line
  says it afterwards and undo is the way back), and an exploded view, as
  an offset in the view and not a transform of the bodies.
- **S3, the brush engine:** the gesture warps on `MoveStroke`'s machinery
  (a twist, an elastic grab by regularised Kelvinlets), which keep volume
  by construction; a Layer brush, a draw capped at a fixed height above
  the surface the stroke began on, which needs a region locked for the
  whole stroke and its memory measured first; curves from speed and from
  distance along the stroke.
- **S4, form tools:** the bulk as a brush, and form smooth (relax the
  form and keep the surface's detail: the field moved by the difference
  between the smoothed form and the form, a blend with no gain). The
  posed transform and a form scale on any brush were drawn and are not
  begun. Before either, measure what one trilinear resample takes off a
  ripple four voxels wide; if it shows, the warps want a cubic sampler.
- **U5, each workspace its own** (`WORKSPACES.md`): Transform's placement
  (issue 77), a drawn falloff (issue 78), a drawn pressure curve
  (issue 76).
- **The library** (`LIBRARY.md`, issue 215): stages 2, 3, 4 and 6.
- **The web version** (`WEB.md`, "Not done"): one core, no autosave, no
  settings kept between visits.
- **Performance** (`PERFORMANCE.md`, issue 62) and **test time**
  (issues 199, 195): their tickets.
- **Signing and distribution:** the packages are not signed by Apple or
  Microsoft (the update manifest is signed by this project). What was
  weighed: the Microsoft Store (MSIX), SignPath's free signing for open
  source, and Apple's developer programme at 99 USD a year. Nothing is
  chosen.

## Decisions

**The north star**, said by the maintainer on 2026-11-22: *"I still want
it to be a 3d printing app but I want the sculpting and painting to be
improved. This will then drive improvements to the printing part (full
color printing, slicing etc.)."* When a choice is between a better picture
on screen and a better object off the printer, the object wins. Slicing
stays out: the application hands off to slicers (`README.md`,
"Printing").

**D1. UVs are an export artefact, never working state.** No brush, pattern
or paint consults a UV. The decimated export mesh is unwrapped once, at
export, and the atlas is thrown away afterwards (`unwrap.rs`).

**D2. Paint is volumetric and lives in the band.** Colour in layers, four
bytes a voxel in a layer (`paint/field.rs`), so it survives every cut,
merge, move, warp and resample with the field it sits in. It was drawn
first as a slot byte a voxel naming a recipe; the maintainer, 2026-11-23:
*"Don't worry about filament painting. Pull that out if it simplifies
things. I want a real painting engine."* The slot channel went whole in
issue 190, 2026-12-15.

**D3. One derived structure, the form pyramid, serves the features that
want the form under the detail:** the same solid at two, four, eight times
the voxel size (`pyramid.rs`), for the form tools and the detail gain.

**D4. The mini painting techniques are the brush with geometry gates,**
not tools of their own. A wash's deposit follows the crease; a drybrush
and a sponge are gated on what stands proud (`paint/touch.rs`).

**D5. The field is the oracle for everything downstream of it.**
Decimation accepts a collapse by sampling the field at the new vertex;
the bake finds the true surface from a texel with one Newton step. Neither
needs a second mesh to compare against.

**How it is tested**, decided by the maintainer on 2026-11-23: *"let's
move off mutation testing it seems to eat a lot of time and this isn't
aerospace software. Let's go with integration testing, property testing
where needed, and debug/test time contracts (use contracts crate)."* How
that is done is in `CLAUDE.md` and `guidelines/tests.md`.

**Severed, and trunk.** The maintainer, 2026-11-26: *"Stop worry about
upstream. I am gonna sever the repos"*, and then *"Let's switch to main
trunk development. Studio branch can be retired going forward."*
HaniSculpt is its own repository, and work goes into `main`.

**The gate's release run of the core is dropped**, by the maintainer on
2026-11-27: *"#198 drop it"*.

**A workspace has the brush it was left with**, the maintainer,
2026-12-10: *"A workspace has the brush it was left with: kind, size,
strength, Stamp, the picture and tip, whatever had been changed on it"*
(issues 296, 298, 266).

**The default Smooth is the smooth that reaches** (2026-11-29): its reach
is 0.6 of strength times pressure times radius, and Shift smooths at the
Smooth brush's strength whatever brush is in hand (`brush/reach.rs`).

## Retired decisions

- **D6, add and do not modify**, which kept new work out of upstream's
  files for the sake of merging from upstream: set aside 2026-11-24, and
  retired 2026-11-27 (*"#189 retire d6 and break up app."*). What is kept
  is that a new feature goes in a module of its own.
- **D7, every gate upstream holds stays held:** replaced by the gate in
  `CLAUDE.md`.

## Not planned

- **Dynamic topology and automatic retopology.** A body is a field;
  decimation reduces triangles and makes no quads or edge flow.
- **Sculpt layers** (recorded sculpt deltas, as ZBrush's Layers).
- **Parametric CAD.**
- **Web, cloud and account features.** The browser build is the
  application, run locally; nothing is signed into.
- **Adaptive extraction straight from the field** (octree dual
  contouring), until a cut edge measures visibly rounded in a print.
- **A paint lattice finer than the field**, and **pigment flow
  simulation**.
- **Posing**, as a rig.
