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
left when it landed, and some of it has been done since. Each stage still
open names its ticket, here and under "What the open stages still need".

| Stage | State | Left open when it landed |
|---|---|---|
| S0 Groundwork | **Done**, 2026-11-22 |  |
| S1a Decimated export | **Done**, 2026-11-22 |  |
| S1b Parting with keys | **Done but for a preview**, 2026-11-23, issue 511 | A preview of the cut faces and keys while the line is dragged; an exploded view |
| S1c Overhang view | **Done**, 2026-11-23. Not in the first plan |  |
| S2 Mini painting | **Done**, 2026-11-23. Painting by filament slot and *Mix paints* removed 2026-11-25, the slot channel 2026-12-15 (issue 190); paint is colour layers ([`PAINT-RACK.md`](PAINT-RACK.md)) | Broad occlusion from the form pyramid was not built; pooling reads the rolling ball instead (row below) |
| S3 Brush engine, surfaced | **Mostly done**, 2026-11-23, issue 512 | The gesture warps (twist, an elastic grab); a Layer brush capped at a height above the stroke's start |
| S4 Form tools | **Begun**, 2026-11-23: bulk the body and the detail gain; issue 513 | The bulk brush and form smooth. The posed transform is not planned |
| S5 Unwrap and bake | **Done**, 2026-11-23, and the occlusion and normal maps 2026-11-26 |  |
| P Painting engine | **Done**, 2026-11-23 (P1 to P4). The recipes it was to retire (P5) went with *Mix paints*, 2026-11-25, and the slot channel, 2026-12-15 (issue 190). A fill is the same paint every time, 2026-12-24 (issue 686) |  |
| B A brush is its settings | **Done**, 2026-11-23. B5, brushes that stamp a shape, came as the brushes that add and vector displacement (C), 2026-11-24 |  |
| M Reading sizes | **Done**, 2026-11-23 |  |
| C Brushes to hand | **Done**, 2026-11-24 |  |
| U Workspaces | **U1 to U4 done, U5 in part, then R1 to R3**, 2026-11-26; four tabs a workspace, 2026-12-11 (issue 270): [`WORKSPACES.md`](WORKSPACES.md) | U5: how high an insert sits as it is dragged (issue 77), a falloff that can be edited (issue 78), a pressure curve that can be drawn on (issue 76) |
| Paint rack | **Done**, all six stages, 2026-11-25: [`PAINT-RACK.md`](PAINT-RACK.md) |  |
| Ring cut | **Done**, all four stages, 2026-11-26: [`CUT-RING.md`](CUT-RING.md), issue 105 | a point of a bent cut moves only along its own angle; the see-through view keeps a slab round a bent face rather than following it; no more than eight points; the pegs are not drawn while a handle is dragged |
| Modelling tools | **Done**, 2026-11-26: [`MODELLING-TOOLS.md`](MODELLING-TOOLS.md). Not in the first plan; asked for by the maintainer |  |
| Name and welcome screen | **Done**, 2026-11-26, at the maintainer's word: *Eitri Sculpt* first, then **HaniSculpt** with Haniko the same day ([`HANIKO.md`](HANIKO.md)) |  |
| Web version | **Runs, and opens and saves**, 2026-11-26: [`WEB.md`](WEB.md), issue 514 | One core; no autosave; the pictures, maps and models taken in last until the page is closed; the rest under "Not done" in `WEB.md` |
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
| Sponge preview of what it will catch | **Done**, 2026-11-28 | its cost was not measured; it walks the same voxels as the drybrush's, which `what_the_catch_costs` (removed 2027-01-01, issue 934) measured at 5.7 ms for a 10 mm brush |
| About: the graphics adapter, and Updates | **Done**, 2026-11-28; the window's own adapter, 2026-12-16 (issue 507) | in the browser wgpu names no adapter, so the line says only that it is WebGPU's |
| About: the licence, and a link to the third-party notices (issue 494) | **Done**, 2026-12-30 | the crates' own licence texts are not in the program, at the maintainer's word; in the browser the text is in Inter, which has no fixed width, so its centred headings sit a little off |
| Tooltips on every button, held by a test | **Done**, 2026-11-28; replaced by the row below | |
| Tooltips where they say something (issue 206) | **Done**, 2026-12-30 | the two tests ask what is drawn, on the screens they put up (`app/tips_tests.rs`), so a card or a state not put up there is not asked; whether a tip that uses other words than its label is worth having is for a reader; a menu entry's tip, shown below it, covers the entry beneath while it shows |
| Boolean groups: combine, show, bake | **Done**, 2026-11-28 | a folder is not yet moved with the gizmo as one (next); a result is drawn in clay, without its rows' paint; see-through rows are not tinted by their operation; the joins are hard, with no blend **The soft joins moved to the folder's chip, 2026-11-28**: the one number under the list, shown for a row that joined and not for the base, moved the list as rows were chosen ("it jumps up and down showing / hiding soft blend at the bottom"). A second chip on a combining folder brings up SOFT JOINS in the Inspector (first on the Model tab since issue 270, piece 2), a number a row. |
| Folders under the gizmo | **Done**, 2026-11-28 | the ceilings are summed over the folder's bodies, and a refusal names no coarser voxel as a body's does |
| The insert brush: placed, joined when done | **Done**, 2026-11-28 | no screen check of moving a placed shape before it is joined (the folder gizmo's own check covers the move) **A cut is made at once, from 2026-11-28**, the same day: the maintainer found the cutter left see-through over its hole in the way ("it should just avoid that as it takes a click to dismiss"). And a soft join no longer touches the body away from the shape: the end of a band was being taken for a distance, and the whole body's outer band was lowered (`BoolOp::apply_soft`). |
| Radial symmetry | **Done**, 2026-11-28 | stage two (the next row) makes the frame the body's and keeps the radial copies in the file |
| Symmetry local to the body | **Done**, 2026-11-28 | the planes are not drawn moving while a handle is held, only once it is let go; a body added, or copied, starts in the room's frame rather than its own middle; a body with radial copies that does not straddle the axis is not refused them |
| Symmetry: the three gaps closed | **Done**, 2026-11-28 | an imported body starts in the room's frame |
| Boolean groups: paint and tint | **Done**, 2026-11-28 | a varnish's finish and a mask on a row are not drawn on the result; a nested combining folder's paint is worked out again for each level, once per brick meshed |
| Symmetry settings per body | **Done**, 2026-11-28 | settings were not undone with Ctrl+Z (the next row); a folder has no symmetry of its own, and sculpting reads the body in hand's |
| Symmetry settings undoable | **Done**, 2026-11-28 | a plane turned off by itself (the body moved away from it) is not a step, so an undo does not turn it back on |
| The pen, from the compositor | **Done** under Wayland, 2026-11-27 | Windows and macOS keep the readers they had; under X11 nothing changed; the window is not moved or resized by a pen on the title bar or the frame (the compositor wants a mouse's press for that); the pen's wheel and the tablet's own buttons and rings are not read; two pens at once are taken for one; a tooltip and a menu under the pen were tested through iced's loop and not seen on a screen; what pointer the compositor draws for the pen was not looked at; not tried on GNOME or a wlroots compositor |
| The pen's and the tablet's buttons | **Done** under Wayland, 2026-11-28, issue 222 | under X11, Windows and macOS the pen's buttons are the system's (the X server, and Windows, make the pen a mouse themselves, so a button set to undo would still be a right click there) and the rows set what is used only under Wayland; the tablet's rings and strips, and its buttons' modes, are not read; whether KWin hands the pad's buttons of the maintainer's Intuos to a window, and not to its own settings, is not known; the pen's other settings (pressure, the curve, tilt) are still not kept in a file |
| Clay under a leaning pen | **Done**, 2026-11-27 | how fast clay builds up was left as it was, about 0.35 of the radius a pass and 23.6 mm after fifteen with a mouse (issue 179; since done, the row below); not seen on a screen after the change, the session having been locked; the mask and paint brushes still lean; a faint cross-hatching of triangles in a stroke's shadows, seen by the maintainer, is issue 178 |
| How fast clay builds up | **Done**, 2026-11-27, at the maintainer's word, of issue 179: "strength should affect build up ( the setting ) which of course clay uses" | below a strength of about a quarter a pass goes as the square of the strength (the plane and the blend both follow it), so Clay at its own default of 0.15 lays a tenth of a millimetre a pass where it laid six tenths, and whether its default strength should rise is the maintainer's to say; fifteen passes still stand taller than Draw's (6.80 mm at 0.3 to 4.04), not looked into; the brush pictures of Clay and the brushes like it are, by the rule, lower than they were, and were not looked at; not seen on a screen, the session having been locked |
| Test time | **Looked into**, 2026-11-27 (issue 199); the core built at `opt-level = 3` in the dev profile; the application's long tests cut, 2026-12-15 (issue 195), and again with the engine's, 2026-12-22: whole bodies read a brick at a time, one body made for many cases, a small one where size is not the rule (on the maintainer's laptop `cargo test` ran the application's in 413 s before and 247 s after, the engine's in 224 s and 116 s; the second pair beside other builds); the start each test makes of the application, 86 ms of one processor to 53, 2026-12-22 (issue 631), and its ball copied from one a process and not seeded, some 16 ms less, 2026-12-23 (issue 649) | no test sets a shape down at the largest size, since one release of a ball alone there measured 2.3 s and 1.39 GB at the peak; the core's long tests (197), a pool a test (196), the gate's other commands, which are the maintainer's (198), and CI (183 to 185). **The gate's release run of the core is dropped**, by the maintainer on 2026-11-27 ("#198 drop it"): it ran the dev run's tests again less the four that need debug assertions, for about 107 s an edit to the core, and CI never ran it. `CLAUDE.md` no longer names it, nor how long any test takes. Found on the way and not about speed: releases are published unsigned, so no copy is offered an update (181); the tests read and delete the user's real crash report (194; mended on 2026-12-09: an application a test builds is handed a folder of the test's own for its files, the free functions of `paths.rs` give a test build a folder of the test binary's, and no test makes a virtual input device unless `HANI_TEST_UINPUT=1` is set: the three that make a pen or a puck skip without it, and CI sets it); a property test of the bend's inverse failed once on macOS and its seed was not kept (182; it failed again on Linux on 2026-11-30 with the case in the log, a slight bend's radius swallowing the point's own place, and the bend's maps were written again without that difference). The survey of the codebase with `tokmd` is issues 186 to 193 |
| Glazes, washes and contrasts as films | **Done**, 2026-11-27 | metallics, gloss and varnish under a physically based renderer; a near-empty channel over white comes out up to 7 levels light; the cost of a Glaze layer's occlusion is not measured |
| Breaking up `app.rs` | **Done**, 2026-11-27, the first step of issue 189 | `Hani`'s 150 fields, which are the issue's later steps (a feature's messages are beside its handler since 2026-12-31, issue 456; `panel.rs` is the window's frame alone since 2026-12-31, issue 457) |
| Timeline removed | **Done**, 2026-11-27, at the maintainer's word (*"Pull it out"*) |  |
| Lighting, stage one: the model | **Done**, 2026-11-27, stage one of issue 203 | the Lighting block, the material chooser and the settings they keep (stage two); a slot paint's finish drawn; flakes in the paint's picture; WebGL2 checked by translating the shader, not by running it in a browser |
| Lighting, stage two: the block | **Done**, 2026-11-28, stage two of issue 203 | dragging a light on the model or on a small ball; shadows cast by one part on another; an environment picture from a file; a material a body; the paint's picture on the rack and in the designer lit by the rig (it keeps its own light) |
| Finishes that blend | **Done**, 2026-11-28 | flakes in the rack's paint pictures; a slot paint's finish drawn; the chrome horizon stepped by the mesh's normals |
| Sparkle size | **Done**, 2026-11-28 | a paint's own sparkle size; flakes in the rack's pictures |
| Varnish clear, a kind of its own, and a flatten that keeps the metal | **Done**, 2026-11-29, issue 240; a merge and a bake of bodies keep it too since issue 243 | |
| The rolling ball: pooling, drybrush and sponge | **Done**, 2026-11-28 | a frame that puts waiting washes together again takes some 12 ms, and up to 33 where a brick is dense (issue 936), against 5; in a browser the relief is worked out on the window's thread; what a large drybrush misses: the tops of close forms and the lips of fine lines (issue 239), the middle of a flat top (issue 256), and a few spots on a dome |
| The library, stage one | **Done**, 2026-11-28, stage one of issue 215: [`LIBRARY.md`](LIBRARY.md) | Stages 2, 3, 4 and 6 of `LIBRARY.md`; removing is not reached from the interface, nor renaming but for a model |
| Insert brushes hold several models | **Done**, 2026-11-28, issue 218, with stage five of the library ([`LIBRARY.md`](LIBRARY.md)) | a model is made ready on the thread that draws; a group handed to somebody does not take its models; nothing removes a model from the library; stepping through models from the keyboard |
| Smooth that reaches, and Smooth all over | **Done**, 2026-11-29, in seven rounds (issue 271, closed not planned 2026-12-06) | a ball comes in by a blur's worth a pass and a wall under about half the brush's radius wears through, both by design now; since issue 274 (2026-12-24) a lump comes down whole instead of being cut to a needle; what only stands near the ground under the brush, a shelf or an arm, is left to the stamps' own blends, but not where the gap between is about as thin as a cell of the brush's copy, nor where a thin post right under the stroke holds the shelf up; the two sides of a mirrored stroke come out 0.049 voxels apart by frames where they are far from each other, and up to 0.01 where their balls meet (90 strokes); how much a stroke takes varies with the events to a frame, by up to a fifth, and what a first pass leaves standing of a steep lump by twice (2.15 to 4.37 voxels of one 12 high, and 1.29 to 1.70 before that change); the press's residue; the strength of the button is not kept; not seen on a screen since round six |
| The tool menu is Space's, at the pointer | **Done**, 2026-11-30, issue 240, the menu's part | Space is a fixed key, in no file (there are no bound keys to add it to); the pen's lower button, which was a right click, no longer opens the menu: under Wayland it can be set to *The tool's menu*, and under X11, Windows and macOS (issue 236: the system makes the pen a mouse before the application sees it) a pen user must press Space; the audit of every icon button (the second pull request) |
| One component for an icon in a button | **Done**, 2026-11-30, issue 240 | the palette's tiles, the insert brushes' models and the designer's picture are tiles and not icon buttons, and their textures are still made at a fixed pixel count (soft, not small, above a factor of 1); the scan cannot see a picture handed to `button` from a variable |
| The insert brush joins by one voxel unless asked | **Done**, 2026-11-29, issue 240 | a soft join wider than a voxel that rounds its crease and leaves a neighbour alone, and a field that is a distance again after one without the shading changing (a ticket); brushes and groups kept with `join:3` are not changed and still draw their neighbours together, since nothing tells a chosen 3 from the old default, and are the user's to set by hand; not seen on a screen |
| Redraw on change | **Done**, 2026-11-30, issue 50 (part of #62) | the redraws the pen asks for while it is still or away, ten a second where a tablet is plugged in and one every five seconds where none is; the devices listed in Preferences are brought up to date at the next input |
| A sampler that keeps its brick | **Done**, 2026-11-30, issue 54 (part of #62) | a sampler kept a thread for `Lent` and `Draped` (they make one a read), the lent body copied dense for a drag, the other callers of `sample_world`; not seen on a screen, nothing looks different |
| Ghost cells and the brush ring | **Done**, 2026-11-30, part of issue 240 | the operations themselves are not changed (the soft join is another piece of issue 240, and no stroke uses the engine's redistance over a list of bricks); the stamps still ask a voxel beside the surface at its step down the gradient where that step lands off it; at 0.25 mm a voxel and a 2 mm brush the preview costs 0.06 to 0.11 ms more than the squares did (0.35 to 0.40 ms, measured); the preview meshes the active body, which is what a stroke paints, and not a folder's drawn result (a mirror's twins are shown since 2026-12-30, issue 261); a large brush on a fine model still costs about a tenth of a second a move on the window's thread (49 ms against main's 104 at 0.1 mm and 10 mm, the reviewer's measure), less than main's; judged on pictures rendered offscreen and not in the running application |
| Maps held at their largest, and a map's own body without its plate | **Done**, 2026-12-04, issue 278 and the first two parts of issue 277 (its foot, a mesh model dragged far in every mirror, is held by a test since 2026-12-30, `app/model_drag_tests.rs`) | what a map lowers is not in an added body, and what it raises is not in a cutter; a move of a map at its largest is 21 to 35 ms since issue 281 (2026-12-23; it was a third of a second), and with three mirrors most of a tenth of a second, 35 to 45 ms of it finding the size, which with sixteen copies besides is 160 (issue 282, 4 processors, [`PERFORMANCE.md`](PERFORMANCE.md)); over a hole narrower than the points the surface is measured at, the size a map is held at can still step by up to a fiftieth (issue 282); where the model ends under a map, a crack narrower than half the square and deeper is bridged, and between two ends at different heights a little solid can still be missing (issue 719, 2026-12-30, took off what is joined to nothing); a map's own body is a distance at its sides and keeps a piece by how far it truly rises (issues 284, 286, 313, 315 and 316, 2026-12-30), and a map 240 voxels across with an overhang takes 25 ms more to release for it; a map is still stamped in Sculpt and not placed as the other inserts are |
| A picture each, and no stamp in Paint | **Done**, 2026-12-05, issues 275 and 265 |  |
| A workspace's brush, whole | **Done**, 2026-12-10, issues 296, 298 and 266 |  |
| What an action said, over the prompt | **Done**, 2026-12-10, issue 283 and item 3 of issue 269; a job that ends saying nothing leaves the line, what it says is seen over the prompt, and the rebuild banner's button is an action, issue 488, 2026-12-20 | what a refused stamp says is tested only by its words, since issue 277's hold keeps a drag from asking for one too big |
| Flakes under the Sky | **Done**, 2026-12-12, issue 367 | a clear coat over a metallic reflects about each flake as the metal does (one lobe), where a real coat would mirror about the smooth surface; with the whole ball in view at 0.2 mm under Studio, 82.6% of the ball keeps its colour when the camera moves a little, from 92.4% |
| A preset keeps its changes | **Done**, 2026-12-12, issue 372 | no mark on a changed preset; the lights are still written half a second after the last change (since issue 425, 2026-12-16, a close writes them as well) |
| A layer's row chooses it | **Done**, 2026-12-12, issue 375 | a double press on a row does not begin a rename as a body's does (the second press lands in the active row's field only when it is on the name); the rows give no sign under the pointer but the pointer's hand; macOS and Windows were not run |
| The dock's width, dragged | **Done**, 2026-12-12, issue 377 | the application does not know its window's width, so a window narrower than the dock and the rail gives the viewport nothing (the handle is still there to drag back); no narrower than 276, which the blocks were laid out for; the rail on the left is not dragged; the handle has no tip and no key; macOS and Windows were not run |
| Performance | **Under way**, since 2026-11-24: [`PERFORMANCE.md`](PERFORMANCE.md); the common operations profiled side by side, 2026-12-23, issue 667, and the first of what it put in order: a merge's paint, and the paint a stroke carries, visit only the voxels that matter; the mask's and the paint's edits are planned and run across the cores; a field resampled, turned, scaled, shifted or deformed works out only what has surface in it; and the mask and the paint of a body resampled, turned, scaled or shifted, only what is not all one value; and the distances put back after one of these work out only the voxels that can still move, across the cores (issue 687); and a body made coarser holds its inside as one value a brick again (issue 681); a body that leaves or moves no longer has the others meshed again (issue 713); and a frame's meshes go to the graphics card in one upload, a large batch in about half the time until it has them (issue 723); and no move, stroke's end or mask card reads a whole mask or layer of paint; the paint follows a Move of less than a voxel, and a frame of a large Move takes about a seventh of the time without a mask and under a third over one (issue 503); an edit of the field opens a brick at its first change, and a combining folder's result shares the bricks only one row reaches, and is drawn with that row's meshes there (issue 667) | Its tickets, in `PERFORMANCE.md` and issue 62; the engine work the profile puts in order, issue 667 |
| The sketch | **Done**, 2026-12-14, issues 385 to 390; a cable along it (stage K6), 2026-12-20, issue 571; a closed shape shades the surface seen that its cut and its mirror's take, issues 399 and 614 (section 5.4); a stroke along a line is laid over the frames after Apply, 2026-12-23, issue 414; a cut takes the crumbs it leaves with it, 2026-12-31, and so does the bake of a combining folder, 2027-01-01, issue 400: [`SKETCH.md`](SKETCH.md) | Each stage's own, in `SKETCH.md` |
| The view's projection | **Built**, 2026-12-15, issue 416; what is left, issue 420 | the sculpt brushes, the paints, the mask, the airbrush's size, the ring after a change of lens and the gizmo's handles are driven in both views (`app/both_views_tests.rs`, `gizmo.rs`), the cuts and the measure only in the one they open in; no render test is orthographic; the shortcut is not in the keys table, which binds brushes only; not seen on a screen; macOS and Windows were not run |
| A number entered is kept, and a close keeps what is owed | **Done**, 2026-12-16, issues 425 and 374 | the pen's Pressure, Curve and Tilt (issue 268); a replay that quits does not flush |
| Gestures end where they were made | **Done**, 2026-12-16, issue 496: a gesture held (the mask's Amount, a Soft join, Radial copies) ends on the document it was made on; a person's deed, a button of the puck among them, pays what is owed first | issue 491 |
| One project format, one table of sections | **Built**, 2026-12-17 and 2026-12-31, issue 436: one container (5) and one field version (2 then, 3 since issue 674) are read, an older file refused by name; the sections one table in `io/project/sections.rs`, the format in `guidelines/formats.md`; the old settings files and folders no longer read, nor the folders pictures and maps were kept in before the library | not seen on a screen |
| One settings store | **Stage one built**, 2026-12-18, part of issue 450: `settings.rs` and its registry (`settings/registry.rs`), with the worker threads, the interface's size, the dock's width and the lens on it in `settings.conf`; a write changes the lines of the keys this run set and no other; a file from a newer version, or one that could not be read, is never written over; since 2026-12-31 each key's control is worked in a test, which reads the key back out of the file (issue 452), and one rule says when a setting is written: as a change is finished, half a second after one that says no end, and at the close, a failed write tried again (`app/still.rs`, issue 451); a file with no `format` line is set aside, and the start says so, and says which file it could not read; since 2026-12-31 every plain setting is on it: pooling, the sketch's, the welcome screen's, the updater's, the printer's, the slicer's and the rack in hand in `settings.conf`, the SpaceMouse's in `spacemouse.conf`; in a browser the same files are texts in the page's `localStorage` (issue 453) | the lights, the keys, the filaments, the decals' slots and the recent list keep writers of their own, which in a browser, but for the recent list, put texts in the page's storage too (`files/kept.rs`); macOS and Windows were not run |
| What is kept between runs | **Built**, 2026-12-31, issues 454 and 588: the window's place, size and whether it was maximised, brought back to the main screen if it would come up off every one; the folder the file dialogs start in; *scale with model*; LIGHTING shown; each tool's size, falloff and strength, as it was left (`tools.conf`); and new in Preferences, orbit's and zoom's speed and direction and the autosave's two times | the double click's time, the count of recent files and the theme stay constants, as the maintainer decided; the window was seen on X alone, with one screen; macOS, Windows and Wayland were not run |
| The mask drawn where it is held | **Built**, 2026-12-24, issue 743: a vertex takes the mask as it takes the paint, blended from the eight voxels round it by one reader (`volume/corners.rs`), where it took one of the eight and drew bare spots on the masked side of a thin slanted wall, and spots of mask on the other | in a wall under 2 voxels both sides share voxels, and up to 7 in a hundred of the masked side is still drawn less than half masked; at 2 voxels the other side shows a faint tint in places; the mask's edge on a thick body is softer by up to a voxel; not seen in the application; macOS and Windows were not run |
| The memory ceiling, a Preference | **Built**, 2026-12-21, the decided half of issue 557: one number for bodies and paint, 6 GB by default (or the machine's memory where that is less), set in Preferences from 1 GB to what the machine has (`app/ceiling.rs`); a new layer (added, or suited to a touch), a coat, a Fill, a decal's layer and every setting of a layer that recomposes are refused before they would pass it, and a stroke of any brush begun on a document past it, with the document's size and the ceiling, and leave no undo entry; a change that adds nothing is never refused; past it, Save and the autosave name the Preference, and raising it lets Save through at once; a file or a library model over it is refused with both numbers; since 2026-12-28 there is no limit beside it on how many bricks a sculpt has, so what is under it is saved and opened (issue 666); since 2026-12-29 every door measures by the writer's charge, a gizmo's bake, a copy of a body, the largest shape, a finer working size, a mask's filter and an import too, and a working size or an import is held to what it came to before anything is let go (issue 607); and a file or a model is held to what the computer can spare as it is opened too, never under 1 GB, a crash net refused so being kept and offered again (`app/read_room.rs`, issue 757); since 2026-12-30 the doors count the reference pictures and Save and Open do not, what a wash's relief keeps is counted with the composite and worked out 2,048 chunks at a time (1,315 MB at the most is 517 on a 30 mm ball at 0.1 mm, measured), a painted file is read without holding its bytes beside its bricks, an import is held to what the computer can spare, an insert is asked with its mirrors as it is set down, and a flatten never comes to more | a stroke is asked at its press and can pass the ceiling by one stroke, and past it no stroke is taken, Erase and Smooth too (the lead's default); a spongechop is asked as if each layer covered the body, 12 to 25 percent early (measured, `docs/PERFORMANCE.md`); a uniform paint brick a change names that already holds what it lays is counted, up to 128 KiB a brick early (`paint/growth.rs`); the few balls a drybrush or a sponge keeps are bounded and not counted; a wash's crease is there later on a large fine body (13.6 s after entering Paint where it was 8.8, the same ball); a browser's ceiling is 4 GB and cannot be set; not seen on a screen; macOS and Windows were not run |
| Shift in Paint blends paint | **Built**, 2026-12-22, issue 575: a *Smooth* touch, which Shift and the pen's Smooth button mean under every touch of Paint; each stamp takes the active layer's paint some of the way to its mean under the brush, and the shape is never written (`paint/smooth.rs`) | a wide brush gone over many times brings what it covers to one colour, where a local blur would keep a broad gradient; no preview of what it will do; not seen on a screen; macOS and Windows were not run |
| Paint stays on its side of a thin wall | **Built**, 2026-12-24, issue 648: a stamp lays nothing on a surface turned away from it, by one rule (`brush/facing.rs`) that every touch laid by the brush, Smooth and the catch preview ask; whole down to side on, gone at about 96 degrees. Since issue 706, 2026-12-29, a surface turned away and still in plain sight, a ridge's far flank or the next of a fold, takes it too, and the back of a fold takes none (`brush/behind.rs`); since issue 773 a sculpted surface takes no paint through a thin wall (`paint/carry.rs`) | the far flank of a tall ridge steeper than 55 degrees, or a low one from about 70, stays bare, and the next flank of a sharp fold, so that the back of a leaf does too; sharp folds take some paint on their back; about 0.1 s a stamp at 100 voxels' radius on deep ridges at the trough, and the far edge of a leaf much narrower than the brush takes some; a stamp of 100 voxels on a deep saw of ridges takes 60 to 72 ms after the first of a stroke, which takes 100 (issue 839); a wall of about one voxel shares its voxels between its sides; not seen in the application; macOS and Windows were not run |
| The mask's brush through a thin part, or on one side | **Built**, 2026-12-25, issue 695: *Through* on the bar beside *Brush*, on to begin with and kept (`mask.through`); off, a stroke raises, lowers and softens the mask on the side it is pressed on, by the paint's rule, and what is on no surface goes with the nearer one (`mask/one_side.rs`) | a wall of about one voxel shares its voxels between its sides; what the paint's rule does not hold this does not either; not seen in the application; macOS and Windows were not run |
| A save leaves the thread that draws | **Built**, 2026-12-23, part of issue 518: *Save* and *Save as* copy the document at the press and write it on the thread the autosave is written on (`app/saving.rs`, `app/writer.rs`), one write at a time; the marker, the crash net and "saved" follow the answer; Quit, New, Open, Import, Recover and the end of an update wait for it, and do not go ahead if it fails; a close, New, Open, Recover or Import that a save has held for five seconds offers to go ahead, naming what is not written, its button greyed for the first second and a half, and a save gone on from is left to a writer of its own, so that later saves do not stand behind it, it takes nothing from a later save of the same work, and opening the file it has still to reach, by whatever road that file is named (`files/place.rs`), waits for it, and it gives way to a later save that is in its file when it comes to be put there (`files/replacing.rs`), but for the moment between that look and the rename; a save that waits behind another is encoded ahead of its turn where a change needs its copy's room; a close that an autosave nobody wants holds goes ahead by itself after as long (`app/save_waits.rs`, 2026-12-25 and 2026-12-29, issue 747); what a file chosen or a mesh read replaces is asked about when it replaces it, if something changed since the first answer (`app/let_go.rs`); a browser's saves go through the same queue and its kept sculpts through the same door (2026-12-24, issue 660), and a name another kept sculpt has is asked about (issue 696), as is one another tab has kept a sculpt under since (issue 710; all seen in headless Chromium); an autosave that fails is tried again an interval later and said once | the copy is the whole of what a press costs, 1.9 ms for a file of 350 MB painted all over where the save was 222 (measured, `docs/PERFORMANCE.md`), since a copy shares the bricks of the field, the mask and the paint until one is written (2026-12-24, part of issue 661); the autosave is written from a copy too, by the same road, and work no longer gives it up (2026-12-24, issue 661); a change the ceiling has no room for beside a copy being written gives the autosave up, which is not waited for, and waits until a save has let its copy go (issues 702, 747), without end on a disk that stops in the middle of the file; what a cut, a merge, a stroke and other changes add is not known beforehand and is seen at the next change; an autosave's folder on a disk that does not answer still holds the window as one is begun; of all this only the close past a frozen disk was seen on a screen (in Xvfb); macOS and Windows were not run |
| An export leaves the thread that draws | **Built**, 2026-12-30, issue 518: STL, OBJ, 3MF, PLY, OBJ with pictures, GLB, *Open in OrcaSlicer* and the fit test are made and written beside the window by the door of the long works (`app/exporting.rs`, `app/long_work.rs`), from a copy that shares the document's bricks and has its colours as they are seen (`Document::snapshot_as_seen`); the file is of the press, to the byte; a stroke, an undo, New and Open go on beside it; *Stop* and a failure leave the older files and no part, several files being synced before the first is put in place; the window's closing waits for it, with the card a save has | it has the one slot of the long works, so a second export is refused while one runs; the copy's memory is not counted against the ceiling, as no long work's is; where a rename fails after the first of several, those already in place stay, and the status line names the file and says which are new (issue 515); in a browser it is done at the press, as before |
| A model leaves the thread that draws | **Built**, 2026-12-30, issue 230: a model of an insert brush is read, parsed and voxelised beside the window when it is taken in hand or its picture comes into view (`app/making.rs`), one at a time, the one in hand first, ended when it is of no more use; a press before it is ready sets nothing down and the prompt says so; the making at the size it is dragged to is a long work (`app/set_down.rs`), its shape drawn as the drag had it until it lands whole as one undo entry, on the body it was dragged out on and after what was done meanwhile, and joined at once where the insert was put away; the longest the window is held went from 868 ms to 13 (measured, `PERFORMANCE.md`) | it has the one slot of the long works, so a model is not dragged out while another work runs; a body moved meanwhile is given the model where the drag had it; the reading of the file does not hear *Stop* until it is done; *Add body* still writes its file in the press; in a browser it is made in the press, as before |
| A restart into an update, and two copies at once | **Built**, 2026-12-28, issues 568, 569 and 823: what was done while an update installed is asked about before the new build is started, *Cancel* stays with nothing installed twice, and a build that will not start leaves the window (`app/restart.rs`, with the order at its head); a copy claims the name its crash net is written at with a lock (`files/lock.rs`, `app/net.rs`), and another neither offers, writes, moves nor removes it | a system that ends the process while an update installs ends the install with it (closing the window does not, 2026-12-29, issue 823: `Hani::leave`); the new build is tried for up to two seconds with the window held; nets are offered in the wrong order after the clock was set back; two copies that set one setting: the last to write wins; not seen on a screen; macOS and Windows were not run |
| A graphics card that stops | **Built**, 2026-12-25, part of issue 739: lost between two frames, the window is opened again on a new device and sent everything, undo and tools as they were; lost within a frame, which `wgpu` ends the process for, the panic hook writes the crash net and starts HaniSculpt again, which offers it (`card.rs`, `app/lost_card.rs`) | seen with a device destroyed on purpose on a software adapter under X11: not on a real card, Wayland, macOS or Windows; nothing in a browser; the other half of the issue, an upload that no longer waits for the card, is built: 89 ms on the drawing thread where a card that slept held it 135 (measured on a GTX 1650 Ti, `PERFORMANCE.md`) |
| Long work beside the window | **Four parts built**, 2026-12-23 and 2026-12-25, part of issues 460, 667 and 679: one door for work on the document that is longer than a frame (`app/long_work.rs`), made out of what the whole-body Smooth had, with Smooth, the resample (*finer*, *coarser*), the merge, the straight and the drawn cut, the revolve, the splits (loose parts, along the mask), Part and the ring cut on it, each worked out on copies and taken into the document in one frame (`hani-core/src/written.rs`); one at a time, how far it is on the status line with a *Stop* beside it; ended there and then, and said so, if what it was made from changes (field, mask, paint, bodies, voxel size), so that the next can begin at once; its meshes made with it, so that the longest a resample holds the window is 3 to 6 ms where it was 320, a merge 7 to 10 where it was 510, a cut 5 to 6 where it was 155 or 300, a revolve 3 to 4 where it was 310, and a split, a part or a ring cut 6 to 10 where they were 1,050 to 2,800 (measured, `PERFORMANCE.md`); landed when no body is in the hand, no card is up and the workbench is not; on a pool of threads of its own, so that a stroke beside it is not queued behind it | a deform, a bulk, a detail gain, a shell and an extract still hold the window, and so does the undo of a split; a line drawn for a cut or a revolve is gone if the work is stopped or ended; a change undone again while a work runs has ended it all the same, for a body's counts only go up and the history does not number its states; a document with a combining folder is meshed by the window as before; the memory ceiling does not count what a work holds beside the document, its result, up to a second document, until it lands; the copy at the press shares its bricks and, since 2026-12-30, what its paint was put together into (2.7 MB where it was 239, measured on a painted 30 mm ball at 0.1 mm); the browser puts what it did in place before the next click is acted on (issue 679); the browser does it in the press, as before; *Stop*, a Smooth, a resample, a drawn cut, a revolve and a merge seen under Xvfb with a software renderer, a stroke that ends one and how far those last three are not; macOS and Windows were not run |
| A brick at rest is packed | **Built**, 2026-12-24, issue 674: one coding of a brick (`hani-core/src/brick/stored.rs`), the shape as the heads of its lines and its near distances as they are, the mask and the paint as runs, and the whole brick where neither is smaller; the file, the autosave and undo history all hold it, and a mask's or a paint's undo entry is packed behind the window (`undo/packing.rs`) | a guess of each distance from its neighbours, which makes the shape 1.4 to 2.1 times smaller again for three to seven times the time; blocks smaller than a brick, or packed ones, in the body itself (issue 667); an entry counts whole until it is packed, so a very large one can push others out that would have fitted; the browser's share of the packing a frame was not measured there; not seen on a screen |

## What the open stages still need

- **S1b, parting with keys** (issue 511): Part's Line parts on the
  release and says afterwards what it cut and keyed, undo being the way
  back; a preview of the cut faces and keys before it cuts is wanted. The
  ring way proposes its cut, with its pegs, before anything is parted, and
  the hierarchy's Explode draws the bodies apart as a view
  (`app/explode.rs`); whether that is the exploded view the stage meant is
  the maintainer's to say.
- **S3, the brush engine** (issue 512): the gesture warps on
  `MoveStroke`'s machinery (a twist, an elastic grab by regularised
  Kelvinlets), not begun; curves from speed and from distance along the
  stroke, not begun. The Layer brush the stage drew is there as *One
  layer*, build-up off (`brush/compound/layer.rs`), its height set by the
  strength.
- **S4, form tools** (issue 513): the bulk as a brush, and form smooth
  (relax the form and keep the surface's detail: the field moved by the
  difference between the smoothed form and the form, a blend with no
  gain); a form scale on any brush. None is begun. What one trilinear
  read takes off a ripple is measured at eight voxels crest to crest
  (`form.rs`, `a_ripple_survives_a_bulk_and_not_an_inflation`: a bulk of
  3 or 9 voxels keeps 96 or 98% of it), not at the four that decides
  whether the gesture warps want a cubic sampler.
- **U5, each workspace its own** (`WORKSPACES.md`): how high an insert
  sits as it is dragged (issue 77), a falloff that can be edited
  (issue 78), a pressure curve that can be drawn on (issue 76). The
  falloff and the pressure curve are drawn already.
- **The library** (`LIBRARY.md`, issue 215): stages 2, 3, 4 and 6.
- **The web version** (`WEB.md`, "Not done", issue 514): one core, no
  autosave, no picture, map or model taken in kept between visits, WebGPU only.
- **Performance** (`PERFORMANCE.md`, issue 62) and **test time**
  (issues 199, 195): their tickets.
- **Signing and distribution** (issue 181): the application trusts the
  maintainer's two keys since 2026-12-25, and `scripts/sign-release.sh`
  signs with the live one and publishes nothing the application would
  refuse. Since issue 728 it is releases that are signed, by
  `sign-published.yml` once the maintainer has published one, and a copy
  is offered releases only; a copy from before the keys is never offered
  one. Not done: the signing of a real release, the standby's copies
  tried, and one update watched on a desktop. The
  packages are not signed by Apple or
  Microsoft; what was weighed is the Microsoft Store (MSIX), SignPath's
  free signing for open source, and Apple's developer programme at 99 USD
  a year, and nothing is chosen.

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
the voxel size (`pyramid.rs`), for the form tools (bulk the body, the
detail gain, `form.rs`).

**D4. The mini painting techniques are the brush with geometry gates,**
not tools of their own. A wash is a layer's blend, which pools in the
creases (`paint/layers.rs`, `paint/occlusion.rs`); a drybrush and a
sponge are the paint stamp with a gate on what the brush catches
(`paint/catch.rs`).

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
(issues 296, 298, 266), and, of Transform and Print, *"Share Sculpt's"*.

**The default Smooth is the smooth that reaches** (2026-11-29), and its
reach is a quarter of the brush's radius (`REACH`) whatever the strength;
the strength says only how much a stamp lays. The maintainer, 2026-12-01:
*"Smooth is smooth. Sharp edges and fine details go away. Strength should
not affect area."* Since 2026-12-24 a lump comes down to the ground under it
whole, top and sides together (issue 274): the maintainer, of the second
attempt, *"The new smooth sounds great, yes try and make it faster before
merge."* Shift smooths at the Smooth brush's strength whatever
brush is in hand (`brush/reach.rs`), an insert, a cable and the stamp in
Sculpt too (issue 570, `app/shift_smooths.rs`). Whether a stroke smooths
is taken at its press and held to its release, for every tool, and a
line of the Stroke strip or the mask's strip used at its release is laid
with what its drag began as (issue 576). The maintainer, 2026-12-21:
*"In general shift should be disabled while in a stroke."* Whether a
stroke of the mask masks or unmasks is held in the same way (pull request
677). In Paint,
Shift blends paint and never touches the shape (issue 575,
`paint/smooth.rs`). The maintainer, 2026-12-21: *"Smooth in paint should
be blend instead. I mean you can still call it smooth but it should
blend."*

**A drag has one end** (issues 583, 584, 609), whether its button comes up
or something takes it from the hand: a stroke is kept as its release keeps
it, and a part not yet set down is given up. `app/dropped_drag.rs` says
which for every kind of drag, and which doors ask it. A stroke keeps the
layer it was pressed on: a change of the layers ends it first
(issue 684). A line being drawn goes with its tool or its shape (issue
406). A pointer that comes back into the window with nothing heard of it
since it left ends its drag where it was last seen (issue 398).

### The maintainer's words that still rule a tool

Asked for when a finished stage was built, and still how the tool must
behave. Each also stands beside the code or the document that keeps it,
where one is named.

- **Brush edges** (2026-11-27): a brush has *"a smooth fade to 0% at the
  ring"*, not *"some kind of edge / border when painting / masking"*.
- **Sponge and drybrush** (2026-11-27): *"You should be able to turn off
  the sponge and drybrush speckles/bristles/etc entirely"*; and
  (2026-11-28) *"the larger the sponge the less it should get into
  crevices"* (`paint/catch.rs`, `paint/ball.rs`).
- **Paint under a sculpt** (2026-11-27): *"if I am sculpting over a painted
  voxel, try as much as possible to have the paint carry to the new voxels
  instead of getting the unpainted surface color"*.
- **Glazes and contrasts** (2026-11-27): *"I want contrast paints and
  glazes to work properly tinting / covering paint underneath"*
  (`paint/layers.rs`); and (2026-11-28) *"when laying transparent glazes or
  contrast over a metal it loses its sparkle. Also where different kinds
  of paint overlap and feather into each other there is a jagged edge"*
  (`hani-gpu`'s offscreen tests).
- **Varnish and flattening** (2026-11-29): varnish *"should go on clear and
  not have milky or white coloring"*, and *"Flatten layers removes most of
  the metallic effect"* was a fault (`PAINT-RACK.md`, and the offscreen
  tests).
- **Sparkle size** (2026-11-28): *"Just a global is fine for now."*
- **Materials** (2026-11-28): *"let them choose the color of plastic and
  resin, but pewter and greenstuff stay fixed."* (`app/lighting.rs`).
- **About** (2026-11-27): *"move build and platform and feature flags
  compiled with to that, all non-help info goes there"*, the simple logo in
  Help and the full one in About; and (2026-11-28) *"Updates should just say
  None Available"*.
- **Extract and peel** (2026-11-28): *"where the mask is zero extraction
  doesn't happen and where it is 100% the extraction is full thickness and
  where it is in between it is a scaled thickness"* (`MODELLING-TOOLS.md`).
- **The insert brush** (2026-11-28): treat it *"like the transform insert
  brush but the only difference is that it is unioned (or subtracted) with
  the target when done"* (`app/placed.rs`); and (2026-11-29) of its join,
  *"One voxel is fine for smooth"* (`BOOLEANS.md`).
- **Symmetry** (2026-11-28): *"symmetry is local to the object not
  global"*; *"Each body should have its own settings. Yes. Just like
  zbrush"*; *"Make symmetry setting changes undoable too"*
  (`brush/symmetry_frames.rs`).
- **The pen's buttons** (2026-11-28): in Preferences *"the matching button
  should light up when you press its counterpart on the tablet ... The
  action its mapped to though should not happen of course"*
  (`devices/pen/buttons.rs`).
- **The tool menu** (2026-11-30): *"Lets swap right click for context menu
  and use space bar like zbrush does to bring it up"* (`app/at_pointer.rs`).
- **Icon buttons** (2026-11-30): *"we likely need our own components that
  will listen to our prefs"*: an icon in a button is `crate::ui`'s
  `icon_button` or `picture_button`.
- **A picture each** (2026-12-04): *"a bitmap picked for a sculpt brush is
  kept for a paint brush. They should be separate"*
  (`app/picture_in_hand.rs`).
- **The library** (2026-11-28): *"shared by all sorts of brushes ( where it
  makes sense ) ... We could store hashes for easy de-duping."*
  (`LIBRARY.md`).
- **Lines in the viewport** (2026-12-14): *"unify how we draw lines/closed
  curves in the viewport"*, and *"A closed shape should be a "cylinder"
  that punches through"* (`SKETCH.md`).
- **Test builds** (2026-11-27): *"compiling hani core fully optimized. We
  should also compile the test deps in general at some basic level of
  optimization"* (the root `Cargo.toml`'s profiles).

## Retired decisions

- **D6, add and do not modify**, which kept new work out of upstream's
  files for the sake of merging from upstream: set aside 2026-11-24 for
  the performance work, which cannot be done from outside the loops it is
  about (*"The code is ours, so do what needs to be done."*), and retired
  2026-11-27 (*"#189 retire d6 and break up app."*). What is kept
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
- **The posed transform** (the gizmo and the mask, the unmasked part
  turned, moved or scaled and blended across the feather), since
  2026-11-23: the plan's own addition, never asked for, and the
  maintainer said so when it came up.
