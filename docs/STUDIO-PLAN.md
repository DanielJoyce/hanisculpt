<!-- SPDX-License-Identifier: AGPL-3.0-only -->

# HaniSculpt: the Studio plan

Status: **proposed, 2026-11-22.** Nothing in here is built. This is the design
for the long-lived `feature/studio` branch, written before any code, in the
manner of [`CUT-TOOL-PLAN.md`](CUT-TOOL-PLAN.md).

## Where it stands

Kept current as milestones land. Each row links to the section that says what
was built and what was measured.

| Milestone | State | What a user gets |
|---|---|---|
| S0 Groundwork | **Done**, 2026-11-22 (sections 5 and 6) | *show creases* in the viewport. The rest is foundations |
| S1a Decimated export | **Done**, 2026-11-22 (section 7.1) | A *Detail* choice on export: Full, Fine, Standard, Draft |
| S1b Parting with keys | **Done but for a preview**, 2026-11-23 (section 7.2) | Cut tool with **alt** held (Print's cut, then Transform's Part with its *Line* way since issue 270, piece 3c): the body becomes two, with pegs and sockets. *Print a fit test…* (in PARTING KEY since piece 3c) writes a plate of sockets and a peg, to find the clearance a printer needs |
| S1c Overhang view | **Done**, 2026-11-23 (section 7.3). Not in the first plan | *show overhangs* on the export panel (CHECK, on Print's Export tab, since issue 270, piece 5): what leans past the angle a printer manages is tinted, and an export says how much |
| S2 Mini painting | **Done but for broad occlusion**, 2026-11-23 (section 8), which waits for S4. Its painting by filament slot and *Mix paints* were removed on 2026-11-25 at the maintainer's word; the colour paint and the paint rack (`PAINT-RACK.md`) are what paints now, and the slot channel under them went on 2026-12-15 (issue 190) | Paint brush: *Mix paints* (removed), then a rack of paints; *Loaded*, *Drybrush*, *Sponge* and *Fill*; a flat view; export as PLY in colour, and 3MF with each painted triangle on the loaded filament nearest its colour |
| S3 Brush engine, surfaced | **Mostly done**, 2026-11-23 (section 6.3). A textured tip and the gesture warps remain. Its Crease button and PRESETS block became the palette of milestone B | *Stamp* with six images or any picture, one at a time or in a row *Along the stroke*, *Lazy*, *Size from pressure* |
| S4 Form tools | **Begun**, 2026-11-23 (section 9): bulk the body and the detail gain. The bulk brush and form smooth remain. Posing is not planned (section 9.3) | A FORM block (RESHAPE on the Model tab since issue 270, piece 2): thicken or thin a body by millimetres, soften or exaggerate its detail, with the surface texture kept |
| S5 Unwrap and bake | **Done**, 2026-11-23 (sections 10.4 and 10.5), and the occlusion and normal maps on 2026-11-26 (10.6 and 10.7): unwrap, the base colour bake, OBJ with a picture, and GLB with occlusion, roughness, metal and normals | Export as *OBJ+PNG* or *GLB*: the paint, washes and all, as a texture that stays sharp however far the mesh is decimated |
| P Painting engine | **Usable**, 2026-11-23 (section 15): the storage, the view and the brush. Painted colour is on screen, in the project file and in every export that carries colour | The paint brush lays a colour: *Paint*, *Glaze* or *Erase*, put on *Loaded*, as a *Wash*, with a *Drybrush* or a *Sponge*, at any opacity, with a soft edge. *Pick from model* takes a colour back off it |
| B A brush is its settings | **Done but for B5**, 2026-11-23 (section 16): files in the right directories, one generic brush, the palette, a picture across the tip, build-up on or off, lines or dabs. Brushes that stamp a shape (B5) are a later stage | BRUSHES: twenty-one that come with the application, upstream's six among them, and the user's own, a file each. *What it does* shows a brush as five amounts to change. *Profile*: five shapes and a flat middle. *Picture across the tip*, *Builds up* or *One layer*, and *Set down* as a line or every so many widths |
| M Reading sizes | **Done**, 2026-11-23 (section 17) | A scale bar in the corner of the viewport that follows the zoom, and *Measure*: two clicks on the model, and the straight-line distance between them drawn and read out |
| C Brushes to hand | **Done**, 2026-11-24 (section 18): the palette at the pointer, brush files, insert brushes, cables, the workbench, thirty-six brushes on the palette in three groups, the ones that add among them, each with a picture of its stroke on its button, a true pinch, a fillet of up to eight voxels where an insert meets the body, and vector displacement brushes, read from OpenEXR files | `p` brings every brush up under the pointer. *Import* takes brush files in. ADD: a ball, box, cylinder, cone or ring, or a copy of any body, set down by a drag; a cable laid along the model or hung between two points; each baked in or left a body of its own. WORKBENCH: the model is set aside and a ball, or a copy of the body in hand, takes its place to try a brush on |
| B Brushes as settings | **Begun**, 2026-11-23 (section 16): where the files go, and the generic brush in the engine. The palette and build-up follow | Settings, brushes and autosave each in the folder the operating system keeps for them |
| U Workspaces | **U1 to U4 done, U5 in part, then R1 to R3**, 2026-11-26; every block folds, each workspace its own, 2026-12-11 (issue 270, piece 1 of 5), and an undo or a redo opens and shuts no panel, 2026-12-11 (issue 343); STRUCTURE on Sculpt's Model tab too, shut there, a body added there keeping the tool in hand, and a Reset each for LIGHTING and UNPAINTED MATERIAL, 2026-12-11 (issue 345); four tabs, Pick, Tool, Model and Scene, 2026-12-11 (piece 2 of 5); the Tool tab in Sculpt and Paint, BRUSH split into SIZE, FALLOFF, EFFECT and TIP, MASK and CUT while in hand, WORKBENCH from Model, 2026-12-11 (piece 3a); the Tool tab in Transform, ADD split into PLACE and MODELS while a part is in hand, SYMMETRY last, the revolve to the Parts tab as A REVOLVED PROFILE, and no strength or falloff for a part (issue 333), 2026-12-11 (piece 3b); Part on Transform's rail, the ring and the parting line with PART and PARTING KEY, Sculpt's cut carving only, Print's rail Measure alone with nothing in hand, 2026-12-11 (piece 3c); Paint's tabs, PAINT IN HAND and TOUCH on the Tool tab, the Layers tab LAYERS, FILM, COATS, VARNISH, each layer's *Metal* and *Chrome*, 2026-12-11 (piece 4); Print's Export tab FILES, WITH THE PAINT, CHECK, SLICER AND PRINTER and FILAMENTS, Preferences five panels that fold (PEN, TABLET BUTTONS, SPACEMOUSE, INTERFACE SIZE, THIS APPLICATION), and in a browser the controls of Preferences, of the Export tab, of the welcome screen and of the menus that would do nothing there not drawn, 2026-12-11 (piece 5, the last). A map of where everything is now heads `WORKSPACES.md`. The design, the maintainer's decisions and each stage are in [`WORKSPACES.md`](WORKSPACES.md) | Four tabs in the panel: what the workspace offers to pick from, the Tool in hand (in Sculpt and Paint the brush in SIZE and FALLOFF, and in Sculpt EFFECT and TIP, under a head row of Save, Save as new and Revert, with MASK, built from the Space card's own controls, while the mask is in hand; in Transform PART and PARTING KEY while Part is in hand, PART built by the bar's own function; in Paint PAINT IN HAND, and TOUCH while the paint brush is in hand; with a part in hand, in Transform or as Sculpt's shape to bake in, PLACE and MODELS, Strength and the falloff greyed in Sculpt), the Model (STRUCTURE, COMBINE, RESHAPE, HOLLOW AND EXTRACT, RESOLUTION, SIZE AND FACING; in Paint the Layers tab, LAYERS, FILM, COATS and VARNISH) and the Scene (LIGHTING, UNPAINTED MATERIAL, REFERENCES, DISPLAY), Print without Tool, each workspace back on the tab it was left on. Every block of the panel under a heading that folds (the Library's groups, LAYERS, COATS and BODIES too since issue 270, some of the headings new or renamed), each workspace remembering which are open for the session, every slider a number that takes typing, every icon-only button named on hover, one text size for controls, Inter shipped with the application. Edit and View menus, a status bar, Preferences (five panels that fold, kept open or shut for the session), and every key on one card (`?`). A context bar over the viewport with the tool menu (Space) built from it, a rail of tool kinds, and keys 1 to 8 on the palette's first eight. Four modes (Sculpt, Transform, Paint, Print), each with its own rail, bar, palette on P, keys and settings (the cut carves in Sculpt, Part parts in Transform, Print opens with nothing in hand and a left drag turns the view), switched in the title bar, by Ctrl and 1 to 4, and back by Tab; the bodies list in every mode. The falloff and the pressure curve drawn. On the bodies list's heading, *Explode* (the parts drawn apart to pick one, travelling apart and back) and *Show only the active body* (R3, 2026-11-26), and *The others see-through* (every body but the active one screened to glass and left out of the pick, 2026-11-26) |
| Paint rack | **Done**, all six stages (layers; the index and racks; brush sizes and the airbrush; the sponge and the one-click coats; stamps and decals; varnish), 2026-11-25: [`PAINT-RACK.md`](PAINT-RACK.md) | *Varnish*, matte, satin or gloss, coated over a body or brushed on a Varnish layer, drawn as a highlight in the viewport and exported as a GLB's roughness. A *Decal* touch: a picture pressed on, dragged to size and turned, as a decal in its own colours or a stamp in the paint in hand, on a decal layer, from six that come with the application or any picture taken in; a picture of a few flat colours read as up to eight slots, each a swatch that takes the paint in hand, a metallic or chrome slot laid as metal on a layer of its own, kept with the picture (2026-11-28, issue 216, stage 1). COATS: a *Base coat*, a *Zenithal* (from a light set once, two or three primers, a cone, shadows) and a *Spongechop* (dark, middle, light and a contrast) in one press each, on layers of their own; a sponge that keeps out of recesses and can prefer the light, in fine, coarse or torn foam. An *Airbrush* touch that builds while held, with flow, overspray and a spot that widens with distance; brush sizes from Detail to Large. Racks of paints in Paint's library, filled from an index of 9,909 hobby paints from 34 brands searched by name or by nearest colour, colours of the user's own made in a paint designer (name, kind, hex, channels, a mixer), each paint shown on a slapchopped ball, the first eight on the keys; a paint chosen chooses its touch, and a wash, stain or contrast gets a layer of its blend. LAYERS in the Paint mode: up to sixteen a body, each with a name, a blend (Normal, Multiply, Screen, Glaze, Wash, Contrast), an opacity, an eye and a lock; new, duplicate, move, merge down, flatten, delete, every one an undo; kept in the project file; carried by Move, Bulk, a split and every transform. |
| Ring cut | **Done**, all four stages, 2026-11-26: [`CUT-RING.md`](CUT-RING.md), issue 105 | Drag a ring round what to cut (with Transform's Part since issue 270, piece 3c; Sculpt's cut until then); a cut proposed across it, drawn as a band on the surface; *Split in two* makes that piece a body and leaves the rest alone. Handles slide, tilt and size the cut, the band following, and the rest of the model goes see-through while it is adjusted. *Part with pegs* keys the two, the pegs draggable on the cut face. Eight points on the band drag up or down the part and the cut bends through them, a collar's line; *Flat* puts it back. *Line* is the cut through everything |
| Modelling tools | **Done**, 2026-11-26: [`MODELLING-TOOLS.md`](MODELLING-TOOLS.md). Not in the first plan; asked for by the maintainer | *Shell* in FORM (HOLLOW AND EXTRACT on the Model tab since issue 270, piece 2): a body hollowed to a wall. EXTRACT (the same panel since): the masked surface thickened into a body of its own, with a thickness, a share inward and an offset, as a *New part* that leaves the body as it was or peeled off it. DEFORM in Transform (RESHAPE, Sculpt and Transform, since): *Twist*, *Bend* or *Taper* along X, Y or Z. REVOLVE in Transform (on its Parts tab since, as A REVOLVED PROFILE, issue 270, piece 3b): a line drawn beside an upright axis on the screen, spun round it into a new body; since 2026-12-14 (issue 389, stage K4 of [`SKETCH.md`](SKETCH.md)) the line is a sketch, in any of the four shapes, edited by its points before **Revolve** spins it, and a closed line is spun as a ring |
| Name and welcome screen | **Done**, 2026-11-26, at the maintainer's word: *Eitri Sculpt* first, then **HaniSculpt** with Haniko the same day ([`HANIKO.md`](HANIKO.md)) | The application is *HaniSculpt* in its title bar, wordmark (Haniko's badge beside it, and as the window's icon), About line, dialogs and messages (and, from the same day's second pass, everywhere else: the crates are `hani-core`, `hani-gpu` and `hani-app`, the binary is `hanisculpt`, a sculpt is saved as `.hani` with new magic bytes while a `.brokkr` file still opens, and the settings, brushes and autosave folders move to `hanisculpt` on first start). The welcome screen opens with the HaniSculpt lockup and has no links to TinkerAtlas: its articles, its sign-in and its Join and Visit buttons are gone, and with them the requests they made; the keys took their place |
| Web version | **Runs, and opens and saves**, 2026-11-26: [`WEB.md`](WEB.md). Not in the first plan; asked for by the maintainer | The application in a browser on WebGPU, sculpting included, published to GitHub Pages from `main` through the `pages` branch. *Save* keeps a sculpt in the browser's IndexedDB, *Sculpts in this browser…* lists them to open, download or delete, *Save to computer* and every export download a file, and *Open…* and *Import and replace…* read one from the computer. It runs on one core and has no autosave |
| Help | **Done**, 2026-11-26. Not in the first plan; asked for by the maintainer | A **?** in the title bar, before the window buttons, and *Help* in the Help menu, open a card of three pages kept as Markdown in `docs/help/`: *What it is*, *Getting around* and *How it works*, one a tab, with links between them. A search box finds the parts of every page that hold every word typed, and a result opens its page. Every heading of the panel, and each tab of the help, says what it is for when the pointer rests on it. The welcome screen and *What it is* link to the repository |
| Snip and report | **Done** on the desktop, 2026-11-26. Not in the first plan; asked for by the maintainer | **Ctrl ?**, or Help, *Snip and report…*: the window frozen, a part of it dragged out, drawn on in orange, white or black, a title and a comment, then *Copy picture*, *Save picture…* or *Open an issue on GitHub*, which opens the new-issue page with the title and comment in it and the picture on the clipboard (`app/snip.rs`). Not in a browser, where iced's screenshot cannot read the frame back |
| Reference pictures | **Done**, 2026-11-27. Not in the first plan; asked for by the maintainer | REFERENCES in Sculpt and Transform: a PNG or JPEG on the front, side or top plane, drawn behind the model in a pass of its own (`hani-gpu/src/reference.rs`), placed by opacity, width, across, up and depth, flipped or hidden; a floor grid under the model. Saved in the `.hani` as a tagged section after the paint layers (`hani-core/src/reference.rs`), the pictures as their own files' bytes. Not done: placing a picture by dragging it in the viewport; more than one picture a plane; mipmaps, so a picture seen small shimmers |
| Brush pictures of your own | **Done**, 2026-11-27. Asked for by the maintainer: "Brushes should support custom bitmaps as part of the brush designer" | A picture taken in for the stamp or the tip is kept in `brush-pictures` beside the brushes (`app/brush_pictures.rs`), listed in the picture picker after the six that come with the application, and named by a brush kept with it (`stamp:<name>`, `tip:<name>`), so choosing the brush takes its picture up again. A brush file naming a picture this machine has not got keeps the picture in hand and says so. Kept in the library since 2026-11-28 (row "The library, stage one"). Not done: removing a kept picture from inside the application; a brush file handed to someone else does not carry its picture with it; in a browser the pictures last the session |
| Save, Save as new, Revert | **Done**, 2026-11-27. Asked for by the maintainer: "some kind of per items settings system (brush / tool dirty, save or save as new button)" | The brush in hand remembers the palette brush it was taken up as (`app/keeping.rs`). At the top of BRUSH (of the Tool tab, over its panels, since issue 270, piece 3a), and of ADD for a brush that adds: *Save* over it (one that came with the application becomes the user's own version, marked on the palette and restorable as before), *Save as new…* with a name field, *Revert*. The row always stands, Save and Revert greyed until the brush differs, so nothing under it moves. Since 2026-12-10 (issue 297) Save never turns a kept brush into another kind (one that strokes, moves, paints, sets down a part, lays a cable, presses a map; `keeping::Sort`): a part taken up by Place in Transform was reckoned a changed Draw, and Save made Draw add balls. Such a brush has changed from nothing, so Save is greyed and Save as new keeps it, under the part's own name with the first free number ("Ball 2"); Revert still takes up the brush it was taken up over, since it writes nothing; and the Save message refuses it whatever sent it. Since 2026-12-10 (issue 267) the user's own brushes that add, one kept in Transform among them, are offered on Transform's palette under *Yours* (on the *Parts* tab and under the pointer), and their sculpting brushes in Sculpt alone; what each workspace's grid offers is `app/offered.rs`, which the palette under the pointer is sized by too. Not done: Paint's palette under the pointer draws the rack but is still sized as the brush grid; the tools that are not palette brushes (mask, cut, deformers, revolve) have no kept settings to save; a brush of the user's own already saved over by another kind has no way back, and one that came with the application and was saved over by another kind still stands in its group, among Transform's parts if that group is Add |
| Interface size | **Done**, 2026-11-27. Asked for by the maintainer: "some kind of UI scaling based on screen size and density ... provide preview of button sizes" | Every size was already in logical pixels over the system's density; `app/ui_scale.rs` adds the application's own factor over it, given to iced's `scale_factor`. *Auto* asks the monitor's height (undoing its own factor so it does not chase itself) and draws at that over 1080 lines, in eighths, 1 to 2. A size chosen on a 75% to 200% slider is drawn first in a *Preview* of a few controls and applied with *Apply*; `interface.conf` keeps it. The hierarchy's three buttons are 26 px squares with 14 px icons (`theme::HIT`, `theme::ICON_BUTTON`). Not done: Auto asks the monitor once, at the first frame, and not again when the window moves to another; the other icon buttons on rows (a body's eye and solo, a layer's) keep their 11 px icons, to keep rows as tall as they were |
| Insert turn and depth | **Done**, 2026-11-27. Asked for by the maintainer | For a shape or a body in hand to add, ADD shows it traced on the processor against its own distance field (`app/insert_turn.rs`), up the picture out of the surface and the surface a translucent plane, the part under it darker. A drag turns it (across about the normal, up and down tipped), a right drag looks round it, *+X* to *-Z* stand that axis out of the surface, *Held off* moves the plane. The turn is applied in the frame the surface gives a placement, so it holds wherever it is set down, and is kept in a brush (`turn:` in its file). Not done: a picture of a cable or a map, which do not turn; the cost of a body's picture was not measured (a shape's three pictures took 0.01 s in the test run) |
| Print, pegs, ring speed | **Done**, 2026-11-27. Found by the maintainer | Print opens with the cut (with nothing in hand, a left drag turning the view, since issue 270, piece 3c), and comes back to it after a cut or when measuring is put down (it opened measuring, and measuring came back each time). The ring cut's bar has Round or Square and the peg size (PARTING KEY's alone since issue 270, piece 3c), and the proposal's pegs follow every key setting; square keys in the core. A dragged ring is fitted roughly (4.3 ms a move against 26.7, measured) and exactly when let go. See `CUT-RING.md` |
| Glaze, and paint edges | **Done**, 2026-11-27. Found by the maintainer: glaze "just seems to make everything darker without the color taking effect", and paint edges in "colored tris alternating with the other color instead of just a nice blend" | A glaze, as a stroke and as a layer's blend, multiplied what was under it by its colour: a red over a mid grey came to (88, 9, 9). It is now a film of its hue that gives back half the lightness it takes (`paint/stroke.rs`, `tinted`): the same red over the grey is (149, 84, 84), worked out. A first try gave the paint under it the glaze's colour at its own lightness, channel by channel, and on a screen a dark blue over white came out a bright cyan; dropped. Each mesh vertex took the paint of one voxel, so along an edge between two colours neighbouring triangles took one or the other; it now takes the coverage-weighted mean of the eight voxels at its cell's corners (`paint/field.rs`, `rgba_blended_at_cells`), and on a screen at 2 mm across the edge is a blend. The finish codes (metal, varnish) are still read from one voxel. A wash was looked at and left as it is: it darkens a flat by about a third of its tint and a crease by more. On 2026-11-28 the strength of the film became a setting: **Keeps light**, under Opacity in the paint panel while Glaze is the mode, from none (the whole film, as dark as light through the colour) to all (every shade under it kept), 50% to start (`Pigment::glaze`). The layer blend Glaze keeps the usual half |
| Brush edges fade out | **Done**, 2026-11-27. Found by the maintainer: the brushes "instead of a smooth fade to 0% at the ring ... almost always has some kind of edge / border when painting / masking" | Two causes, both the mask's. A mask stamp blended each voxel toward full by its weight and rounded, and a stroke is a stamp every few voxels, so a voxel settled at `255 - 0.5 / weight`: under the smooth falloff that is solid to 7 mm of a 10 mm brush and gone by the 10th, measured by a test as [255 x 7, 247, 190, 59, 0]. A mask stroke now gives each voxel the most weight any stamp of it gave, applied once to what the voxel held when the stroke reached it (`hani_core::mask_stroke`), so across a stroke the protection is the falloff, to within two levels at any stamp spacing. And the shader tinted any protection above nought with a floor of 0.3, a step at the brush's radius however the mask faded; it is now `1 - (1 - m)^2`, lifted near nought with no step. On a screen the mask's edge fades into the clay. A paint pass was measured and needed nothing: at radius 8 it is 255 down the middle and 11, 3, 0 over its last 1.5 mm, and a test now holds it there. A mask stroke at less than full strength now goes that share of the way and no further, where it used to reach nearly full in one stroke; the mask's strength starts at 1.0. Blur is as it was |
| Sponge and drybrush without texture | **Done**, 2026-11-27. Asked for by the maintainer: "You should be able to turn off the sponge and drybrush speckles/bristles/etc entirely" | A fourth foam, **Smooth**, lays the sponge's share of a coat at each point with no specks (`paint/touch.rs`, `Foam::Smooth`); its Speck slider is hidden. A drybrush with no streaks already laid paint wherever the shape said whatever the bristle; a **bristle marks** switch now says so, sets Streaks to none when off and back to 0.5 when on, and hides Streaks and Bristle while off. On a screen a smooth sponge stroke at 35% is an even grey band where a Fine one is black specks. The property that every foam covers its density holds a smooth sponge to the mean paint it lays instead of the points it catches. A smooth sponge's preview of what it will catch was not drawn, as no sponge's was: the next row |
| Tooltips | **Done**, 2026-11-27. Found by the maintainer: "Many buttons are missing tooltips" | Every button that showed only an icon had a tip already, held to it by a test; a button with a word on it had none, and Glaze, Wash, Sharpen or Peel off do not say what they do. About sixty now do, on hover, in the house's way of saying what a control does there and not in a caption: the paint modes and touches, the sponge's foams, the brush falloffs, the mask's verbs, filters and generators, a layer's name, blend, lock and order, the rack's order and edit, the coats, the ring cut's actions and peg shapes, the line or ring choice, measuring, the detail and print-size buttons, the workbench, keeping a brush, the interface size, the designer's quick colours (that row was taken out on 2026-12-10, issue 244). What each says of an enum's variants is in `app/tips.rs`, one exhaustive match an enum, and a test holds every one to a short phrase. `ui::segmented_tips` is `ui::segmented` with a tip on each choice. Seen on a screen: the tips show, and the context bar's falloff row is laid out as before. Dialog answers, menu entries and lists of names were left without tips, and no test failed a new worded button without one: the next row |
| A dragged part follows the gizmo | **Done**, 2026-11-27. Found by the maintainer: "Poor feedback when using gizmo with transform->inserted sub meshs, no kind of realtime update to see them being rotated / moved" | While a handle was held only a wireframe box followed the pointer; the part stayed where it was until the release rebuilt its field at the new placement, one resample a gesture, which is kept. Now the part's mesh as it stands is drawn through the drag's map on the graphics card every frame of the drag: the placement now after the placement it was built at (`app/moving.rs`). Each body's entry in the renderer's per-instance buffer, which held Explode's offset, now holds a linear part too, three columns less the identity's so that the zeroed entry every other body uses is still the identity (`hani_gpu::spread`, 16 bytes an entry to 64); the shader turns the normal by that part's cofactors, right under any scale, and the frustum test uses the box round the moved box. Explode's offset is applied after the drag's map, to the same entry. Tests: the map takes a point of the pinned placement to the live one; a drag through the pointer path publishes it and the release and an escape clear it; offscreen, a body drawn at half size covers a quarter of its pixels, turned it covers what it covered, and with no map it is where it was to the pixel. On a screen: the default ball held mid-drag along X is drawn moved with the gizmo, and stays there rebuilt after the release. On 2026-11-28 the two left undone: the overhang tint and the ring cut's see-through now read a dragged part where the drag has it (the shader takes its world position and normal through the drag's map, with Explode's offset, kept in the spare `w` of the three columns, taken back off), held by an offscreen test that fails with the old line; and turning was looked at on a screen, a box placed on the ball and turned about X, drawn turned while held and kept turned after the release |
| Paint carried onto a sculpted surface | **Done**, 2026-11-27. Asked for by the maintainer: "if I am sculpting over a painted voxel, try as much as possible to have the paint carry to the new voxels instead of getting the unpainted surface color" | Paint is held through the narrow band, three voxels either side of the surface, so a stroke that moves the surface less than that kept it already; further, and the surface reached voxels the band never held, and the clay showed. After each pointer event's stamps, each voxel that has come into the band since the stroke began and holds no paint now takes the paint of the nearest painted voxel along the surface's normal, inward or outward, in every layer (`hani_core::paint::carry`, called from `app/paint_carry.rs` over a box round the event's stamps and one round each mirror's). Only a voxel new to the band, so the edge of a painted patch a stroke passes beside does not creep sideways; only along the normal, so the paint comes from the column the new material stands on. Tests: a slab painted and raised 4 mm in a square is painted on the raised top and as it was beside it; a square raised half over a painted stripe is painted over the stripe and bare beside it; through the pointer path, a coated ball drawn out past the band shows its coat where, without the carry, it was bare after seven strokes raising it 1.65 mm. Cost, measured: 0.18 ms of a 1.03 ms event at 3 mm, 0.63 ms of 1.95 ms at 10 mm (`docs/PERFORMANCE.md`). On a screen a red ball drawn into a mound at 9 mm is red all over. On 2026-11-28 the Move brush and the form tools, first written down here as not done, were looked at and needed nothing: Move warps the paint with the material, and Bulk and Detail pull each new surface voxel's paint from where it came from. Two application tests now hold it: a long Move pulling the ball's edge out past where it was, and a 2 mm Bulk, each keep the coat. A shell's inner wall is new surface that stood on nothing painted, and is left bare |
| About | **Done**, 2026-11-27. Asked for by the maintainer: "add an about screen, move build and platform and feature flags compiled with to that, all non-help info goes there, and in help and about, use the logo. You can use the simple icon logo in help, use the full logo with HaniSculpt in the about screen" | The version, the build (its ordinal and commit), the licence and the update channel's freshness were lines at the foot of the Help menu, under its actions. They are on an About card now (`app/about.rs`), opened by **Help, About HaniSculpt** and closed by its button or Escape, under the lockup, with the platform (the system and processor, or a browser) and what it was compiled with (debug assertions, the `uinput` feature, each on or off) and a link to the repository. The Help card's title has the mark beside it. The Help menu keeps its actions, the update tick and the update offers. Seen on a screen: the menu, the card and Help's mark. The graphics adapter was not named: the next row |
| Pooling reach | **Done**, 2026-11-28. Asked for by the maintainer: "is there a preference somewhere adjusting the strength of the AO effect for the purposes of helping glazes / contrast paints? I didn't see a slider in prefs or paints. It should shrink/expand the bleed of AO and the intensity / shading" | There was one, the intensity: **Pooling**, at the foot of Paint's LAYERS block, kept in `paint.conf`; easy to miss. Now beside it is **Pooling reach**, how far round a recess washes and contrasts pool: the occlusion's six rays step out 0.5, 1, 2 and 4 mm at the usual reach, and the setting scales those steps from a quarter (1 mm, the finest creases) to four times (16 mm, a whole form). The slider shows the longest step in millimetres. Both are held on every body (`Volume::set_pooling_reach`, which puts the pooling layers together again), kept in `paint.conf` (`reach = ...`), and shown in three places, the same setting in each: LAYERS, the Wash and Contrast touches' settings, and a PAINT block in Preferences (in one since issue 270, piece 4: FILM on Paint's Layers tab). Tests: at the bottom of a trench 8 mm wide and 5 mm deep the occlusion is under 0.1 at a quarter of the reach and more than 0.3 higher at four times; the reach is held to its range and NaN is the usual; the setting reaches every body, one made after it on the next frame. Seen on a screen: the two sliders under the Wash touch and in Preferences. Not done: a glaze does not pool, by design: Glaze's blend reads no shape |
| Every kept setting has a control | **Done**, 2026-11-28. Said by the maintainer: "every setting in a file needs to be editable in the ui" (now a rule in `CLAUDE.md`) | Each file under the settings directory was gone through. Most had their controls already: `cores.conf`, `interface.conf`, `paint.conf`, `welcome.conf`, `update.conf`'s check, `keys.conf` (a palette tile right-clicked and a key pressed), `brushes.conf` and `rack.conf` (the brush and rack in hand). Five had none, and do now (`app/kept_settings.rs`): the printer's host and port (`printer.conf`, PRINTER in Preferences; Print's SLICER AND PRINTER since issue 270, piece 5); the slicer's preset folder (`slicer.conf`, SLICER in Preferences, empty to find it by itself); a build the update offer was told to skip (`update.conf`, a row in Preferences while one is skipped, with Offer it again; in THIS APPLICATION since issue 270, piece 5); the SpaceMouse's `stale_ms` (Still after, in its block); and the filament slots (`filaments.conf`), whose name, colour and material are fields in Print's FILAMENT block (FILAMENTS since issue 270, piece 5), Enter keeping them, a colour held to #RRGGBB. And the recent files (`recent`), which File now clears. By the other rule of the same day, the SpaceMouse block's status is a few words with the whole sentence as its tooltip. Tests: what the printer's and slicer's fields keep is what their readers read back, and what cannot be is refused; a slot's fields change the palette and a colour that is not #RRGGBB is not kept; a skipped build is offered again; the recent files clear. Seen on a screen: PRINTER, SLICER and Still after in Preferences, the slots' fields in FILAMENT. Not done: no test fails a new kept setting that has no control; `update.state` and the crash and journal files are the application's own record, not settings, and have none |
| Extract and peel: smoother faces | **Done**, 2026-11-28. Found by the maintainer: "when you do peel / and possibly extract the back face is very rough and voxelized" | Measured on a ball with a cap masked, a 2 mm plate all inward, by `what_the_faces_of_a_plate_measure` (each face's radius over a grid of directions, root mean square against its neighbours): the front face 0.0003 mm, the back 0.0021, and the side wall round the cap 0.0655, a quarter of a voxel, which was the jagged rim seen. The wall was `-to_rest` on the masked side and `to_masked` on the other: a jump at the wall, not a crossing of nought, so the mesher put it wherever the voxels fell. It is half their difference now, continuous, and the wall measures 0.0215 (0.0168 from a feathered mask). Then what the reach built, the back face and the wall, is smoothed twice, each voxel near the surface half itself and half its six neighbours' mean, leaving the voxels where the plate is the body's own surface exact: back 0.0009, wall 0.0093 (0.0138 feathered), front unchanged. A try at moving the wall to where a feathered mask crosses half, between the nearest seeds either side, made it worse (0.0684), the nearest seeds changing from voxel to voxel; dropped. Peeled, the body is cut by the plate grown a quarter of a voxel (`PEEL_GROWTH`): where the plate's front face was the body's own surface the two fields met at nought without crossing, and the mesher drew sparkles round the rim. Seen on a screen: the plate's rim and the cut's wall far smoother; what sparkle is left is at the cut's sharp floor edge, as any sharp edge in this renderer shades. Not done: the shell's inner wall, built the same way, was not smoothed; the side wall still follows the mask's threshold seed by seed |
| Touch gestures | **Done**, 2026-11-28. Asked for by the maintainer: "the wasm build, I can't zoom or pan on my touch tablet so we need some kind of gestures support ( for wasm and native tablet builds )" | A touch was the left button and nothing else (a Windows pen arrives as one), and a second finger was refused: a tablet could sculpt and could not move the view. Each contact now reaches the application as its finger (`PointerEvent::Touch`), on the desktop and in the browser alike, and `app/touch.rs` reads them. One finger on the model is the left button, held back until it has moved 8 pixels or 120 ms have passed so that the first finger of a pinch does not sculpt; lifted before either, a tap, a click. One finger off the model turns the view as the right button does. Two fingers slide the view by their middle and zoom it by their spread, toward what is under their middle; a stroke or a turn under way when the second lands is ended there, and once two have been down nothing starts until all are up. A finger moving with none down, a pen in range, is a hover. The web page's canvas takes `touch-action: none`, so the browser does not pinch-zoom or scroll the page under a gesture. Replays record touches. Tests: one finger dragged on the model sculpts and off it turns the view and leaves the model; two fingers spread zoom in and slid slide the view, and nothing is sculpted though the first landed on the model, nor by the finger left down; a held finger becomes a stroke on the frame past the hold and a tap leaves no drag; a pen hover hovers; the viewport routes each contact as its finger. Seen in a browser (headless Chromium with touch, the web build): a tap closed the welcome card, and a pinch on the ball zoomed the view from the 10 mm scale bar to the 2 mm one. Not done: a two-finger twist does not roll the view; no one has tried it on a real tablet yet |
| Extract and peel: feathered by the mask | **Done**, 2026-11-28. Asked for by the maintainer: "where the mask is zero extraction doesn't happen and where it is 100% the extraction is full thickness and where it is in between it is a scaled thickness" | *Feather by mask* in EXTRACT (HOLLOW AND EXTRACT since issue 270, piece 2), on by default: any protection puts a voxel in the plate's footprint, and the plate's two faces are scaled about the offset by the mask at the nearest masked seed, read trilinearly between voxels (`Volume::mask_between`), so a 2 mm plate over a mask that ramps from full to nothing is held by `a_feathered_plate_is_as_thick_as_the_mask_is_full` to about 2 mm where it is full, about 1 mm where it is half, under half a millimetre near its edge and nothing past it, and still square with the switch off. Seen on a screen: a 6.6 mm plate over a soft-brushed mask tapered as asked, but its edge, where the plate was thinner than a voxel, frayed into hair. The plate now ends where its share of the thickness is under one voxel (`MOST_FEATHER_EDGE`), and the edge was seen clean on the same strokes. Peel cuts the body by the same plate, so a peeled feather leaves a shallow dish. Not done: no paint is carried onto the plate; the threshold of one voxel was chosen on the screen and not measured |
| Sponge preview of what it will catch | **Done**, 2026-11-28. Left not done by the drybrush's preview, and asked for by the maintainer among the features missed | With the Sponge touch, over the model and no button down, each point under the ring is tinted by the share the sponge would cover there (`Volume::sponge_would_catch`, `Sponge::share`, the drybrush's question and the sponge's answer through one shared walk). The specks are drawn from a seed each stroke takes afresh, so the share is shown and not the specks. Seen on a screen first as an even orange over the whole ring whatever the settings: the drybrush's squares, a little wider than a voxel, stacked their tint over a full field. The sponge's now tile, with a fainter floor, and with *Toward the light* at one the tint fades down the ball and stops short of the ring's foot. Tested in the core on a cube (a flat shows its density, edges show more with *More on edges*, the face from the light nothing) and in the application on a box. See `docs/PAINT-RACK.md`. Not done: its cost was not measured; it walks the same voxels as the drybrush's, which `what_the_catch_costs` measured at 5.7 ms for a 10 mm brush |
| About: the graphics adapter, and Updates | **Done**, 2026-11-28. Left not done by the About card, and asked for by the maintainer among the features missed; then, of the card's Updates line: "Updates should just say None Available" | The Updates line, which said how long since the last check succeeded ("no update check has succeeded yet"), says **None available**, or the build on offer when there is one (`about::updates_line`). How fresh the last check is stays in the diagnostics' updater line (`update::outcome_line`). Tested on the line with nothing on offer and seen on a screen. A **Graphics** line on the About card: the adapter's name and its backend, here "llvmpipe (LLVM 20.1.2, 256 bits) (Vulkan)" (`app/adapter.rs`). iced picks the adapter inside its compositor and hands the viewport a device that cannot say which adapter it came from; iced's own answer (`iced::system::information`) needs its `sysinfo` feature, a crate of its own and on Windows the `windows` crate, for one line. So when About is first opened the adapter is asked for again on the task pool, as iced asks: the backends `WGPU_BACKEND` names or all, the power preference `WGPU_POWER_PREF` names or high performance. The line says "asking…" until the answer comes and is not asked again. Tested: the naming on a made-up adapter, a real ask on the build machine that answers with one line, and that a second opening does not ask again. Seen on a screen. Not done: asked without the window's surface, so on a machine with two adapters it could in principle name another than the window's (the line's tooltip says what it is) |
| Tooltips on every button, held by a test | **Done**, 2026-11-28. Left not done by the row above, and asked for by the maintainer among the features missed: tooltips on every button, with a test | Every button now says what it does on hover: the menu bar and every menu entry (a recent file's tip is its whole path), the dialogs' answers (save, discard, cancel, delete, merge, split, stand it up), the welcome screen, the cards' Close buttons, Help's search results, the shelf, the snip card, the bug report, the brush palette's tiles and its keep, import, read again and add, the stamp's pictures, the decals, the rack's search results, the dock's tabs, the cable ends, the texture sizes and formats, the patterns, the shapes added as bodies, the SpaceMouse's two, the cube's faces. `ui::segmented` is gone: `ui::segmented_tips` is the one row of choices, and takes a tip of any text (the paint sizes' tip names the radius). The new enums' tips are in `app/tips.rs`, held to a short phrase with the rest. `every_button_says_what_it_does_on_hover` replaces the icon-only test: in every source file but `ui.rs`, outside its test modules and comments, every call of `button`, `button_secondary` or `toggle` must be the first argument of a `tip(`. Taken out of one tip (About's Close), the test fails and names it; put back, it passes. Seen on a screen: the File menu's tip and a menu entry's. Not done: the test reads the source, so a button made some other way (a new helper named otherwise) is not caught; the folding headings `ui::section` and `ui::disclosure` have no tip, their caret saying what they do; a menu entry's tip, shown below it, covers the entry beneath while it shows |
| Boolean groups: combine, show, bake | **Done**, 2026-11-28. Asked for by the maintainer: "hierarchy to support nesting with groups and Boolean ops between nodes resulting in a groups ... and the Boolean ops can baked in which collapses nodes and replaces them with the result. The Boolean is a bit tricky because the order can matter ... think about a way to show this and spend some time getting it right" | The design and why a left fold down the list was chosen over a tree of binary nodes or an unordered set: `docs/BOOLEANS.md`. A folder combines its shown rows top to bottom, the first the base, each after it added, cut or kept by its own chip; a nested folder is a bracket. The fold is spelled out with every bracket in the folder chip's tooltip. Core: `hani_core::combine`, results kept per combining folder, built whole when the arrangement changes (a hash of the rows, their places, eyes and states, checked on every message) and a brick at a time from the bricks an operand changed (`take_dirty`), the deepest folders first; meshed as a body is. Saved in a tagged section of its own, `HANBOOLS`, which an older build stops before. Undo: one change, `Change::Boolean`. Bake collapses nested folders first and applies each row into the base with a merge's recording, one entry. In the application (`app/booleans.rs`): the chips; in Transform, +, −, ∩ with the body below, and Bake; operands hidden behind the result and, while the body in hand is inside, the rows that cut or keep drawn see-through. Tested: in the core, the order applied (A + B − C against A − C + B), a nested folder as a bracket, every voxel of a result against the fold of its operands for four choices of operation after an operand is edited, a hidden row left out, a state change undone, the file round trip and no section without booleans, a bake equal to the result and undone whole, a bake refused over a hidden row; in the application, cut with the body below and undone, what is drawn and what is see-through, a bake and its undo. Seen on a screen: a cube moved into the ball with the gizmo, cut by it live, the ball see-through; baked, one body with the bite. Not done: a folder is not yet moved with the gizmo as one (next); a result is drawn in clay, without its rows' paint; see-through rows are not tinted by their operation; the joins are hard, with no blend **The soft joins moved to the folder's chip, 2026-11-28**: the one number under the list, shown for a row that joined and not for the base, moved the list as rows were chosen ("it jumps up and down showing / hiding soft blend at the bottom"). A second chip on a combining folder brings up SOFT JOINS in the Inspector (first on the Model tab since issue 270, piece 2), a number a row. |
| Folders under the gizmo | **Done**, 2026-11-28. Asked for by the maintainer with boolean groups: "group nodes can be transformed with the gizmo" | `app/group_gizmo.rs`. With the Transform tool up, a folder's row pressed puts the gizmo on the folder about the middle of every body under it, and the row is marked; a body's row or a body picked on the model puts it back on the body. The session is the single body's, kept a body at a time: each field as it was when the gizmo armed is held, each drag bakes every body again from it at the whole placement (the route code moved out of `rebake_gizmo` into `bake_placed` for both), the held drag draws every body under the folder and the folder's own result through the map (the spread takes a list of moving bodies now, `set_moving_rows`), and putting the gizmo away commits one entry of `WholeVolume` changes, or Escape puts them all back. Tested: a folder pressed takes the gizmo and a body row gives it back; a placement moves both bodies by the same amount, is one entry, and is undone whole; through the real pointer path, a combining folder dragged by its X arrow moves both its bodies and its result together and a body outside it not at all. Seen on a screen: a cube with its see-through cutter dragged left as one past a cylinder that stayed. Found on the same screen and fixed: the menu bar's tooltips, drawn under the button, covered the first entry of the menu that opened there (Edit's over Undo); the menu bar and the menus' entries now show theirs to the side (`ui::side_tip`). Not done: the ceilings are summed over the folder's bodies, and a refusal names no coarser voxel as a body's does |
| The insert brush: placed, joined when done | **Done**, 2026-11-28. Asked for by the maintainer: "when using the insert brush who not treat it like the transform insert brush but the only difference is that it is unioned (or subtracted) with the target when done. This should let us remove the max drag size check yes? And simplify the code?" | `app/placed.rs`. In Sculpt a shape, a body lent as a shape or a hung cable dragged out is no longer joined into the body in hand on the release: it is built as a body of its own as in Transform and put with the body in hand into a folder that combines them (`app/booleans.rs`), the body the base and keeping its name, the shape added, or cut where Ctrl or Alt was held, with the brush's soft join. It can be moved with the Transform tool. It is joined when done: the next shape's press, or the insert put away for another brush, bakes the folder; so does Bake. Two undos take it all back, the first leaving it placed. For the soft join a boolean row now has a blend, the polynomial smooth minimum (or maximum for a cut and a keep) over up to the narrow band, 3 voxels, saved in the spare bits of the row's byte and set by a *Soft join* slider under the boolean verbs for the body in hand (one undo entry a drag). The insert's slider ends at 3 voxels for that reason, where the solid's own join went to 8. Laid cables and maps are joined as before. The question about the size check: it cannot simply go. A shape dragged toward the horizon of the surface goes on for ever, and building it as a body costs memory as its surface grows and time as its box does: it is now bounded by the memory there is (a sixteenth of the room under the volume ceiling for the shell of a box, arithmetic in the module), 253 voxels from its middle on an empty document at 0.25 mm against the fixed 160. Half the room was tried first: 724 voxels, and the tests' drags past the horizon, several at once, had this machine's kernel kill one for memory. The code is simpler where the shape is set down (`set_pieces` and its whole-join-on-every-release path are gone) and not elsewhere: the join a laid cable and a map use stays. Tested: a shape placed with its soft join and the body unchanged, the next press joining it and placing a cut, the insert put away joining that and leaving the body its name; a soft add filling the crease and saved; the slider's one entry; the size bound; the older insert tests through a release that takes the shape as done (two undos for a shape now; the soft join's fill growing with its width, no longer faster than linearly in the narrower range). Seen on a screen: a ball dragged out on the body, placed with its fillet and listed as "+ Ball" under the body; Draw chosen, joined, one body. Found on the screen and fixed: the join renamed the body to the folder's "Group 1"; the folder now takes the body's name. Not done: no screen check of moving a placed shape before it is joined (the folder gizmo's own check covers the move) **A cut is made at once, from 2026-11-28**, the same day: the maintainer found the cutter left see-through over its hole in the way ("it should just avoid that as it takes a click to dismiss"). And a soft join no longer touches the body away from the shape: the end of a band was being taken for a distance, and the whole body's outer band was lowered (`BoolOp::apply_soft`). |
| Radial symmetry | **Done**, 2026-11-28. Asked for by the maintainer: "I want to add radial symmetry with a configurable number" | A mirror was a sign per axis; a copy is now an orthonormal map and an offset (`hani_core::Flip`, `linear` and `offset`), so one kind of copy carries a reflection, a turn and both. `Symmetry` gains `radial` (1 to 16 copies, 1 is off) and `radial_axis`, and the copies are every turn of `TAU / n` round the axis times every combination of the planes that are on, so three planes and six copies lay 47 twins (`MAX_MIRRORS` is 127). Every brush, the move anchors, the paint touches, the clip and the cut preview take a copy's `point`, `direction` and `source_of` in place of a sign. A `SymmetryFrame` (an origin and a turn) is carried by `Symmetry` and is the identity for now: it is what stage two moves with the gizmo. In the application (`app/radial.rs`), a Symmetry section in the Settings tab of Sculpt and Paint (the Tool tab since issue 270, piece 2): the three mirrors, Radial copies (a number, shown off at 1) and Round X, Y or Z; the context bar keeps only the mirrors, as it is clipped at 1280 pixels wide. The cursor draws a half-plane spoke per copy. Tested: in the core, copies round each axis land where a turn puts them and a frame carries the planes; in the application, the count and axis set and held to the most, and a press with six copies round Z lowering the field at all five other places. Seen on a screen: six strokes evenly round the ball, looked at from the top. Not done: stage two (the next row) makes the frame the body's and keeps the radial copies in the file |
| Symmetry local to the body | **Done**, 2026-11-28. Asked for by the maintainer: "when you transform a node with the gizmo the symmetry transforms with it (ie symmetry is local to the object not global)" | Core (`hani_core::symmetry_frames`): a frame (an origin and a turn) per body, held only where it is not the room's, so a document whose bodies never moved holds none. Undo: one change, `Change::SymmetryFrame`. Saved in a tagged section of its own, `HANSYMMS`, after the boolean groups, with the radial copies and their axis (`ProjectState::radial`), and only when there is a moved frame or radial copies; an older build stops before it and opens the file with the room's frames. In the application (`app/symmetry_frame.rs`): every brush, the paint and mask strokes, the stamps, the insert, the cut and its preview, and the cursor's planes read the session's planes and copies in the active body's frame. The gizmo's commit, on a body and on a folder, carries each moved body's frame by the whole placement in the same undo entry, so Escape and undo leave or put back body and frame together. Whether a body straddles a plane is asked in its frame, so a body moved off the middle of the room keeps its mirror. Recentre, under Symmetry, puts the active body's frame back, one undo step, and turns off a plane the body then misses. Tested: in the core, a frame set, undone and redone, the room's held as nothing, a frame moved by a placement keeping a point on its plane, the section and the whole file round trip and no section for nothing, a frame that is not one left the room's; in the application, a body moved and turned keeps one entry, its frame at its middle, its X mirror not refused and laid across the moved plane, undone and redone with the body; a folder moving every frame under it; Recentre one body and undone; Recentre turning off a missed plane. Seen on a screen: the ball moved 78 mm along X with the arrow, the X mirror turned on and drawn through the ball, a stroke on its left half copied across that plane. Not done: the planes are not drawn moving while a handle is held, only once it is let go; a body added, or copied, starts in the room's frame rather than its own middle; a body with radial copies that does not straddle the axis is not refused them |
| Symmetry: the three gaps closed | **Done**, 2026-11-28. Asked for by the maintainer, of the not-done list of the row above: "continue on those gaps" | `app/symmetry_frame.rs`. While the gizmo holds a body, or a folder above it, the planes are read through the gizmo's placement, so they are drawn and asked where the body is drawn, handle held or not, and the overlay is rebuilt as the gizmo is; the kept frame is still only moved when the gizmo is put away, in its one entry. A new body has a frame of its own: a primitive, a shape set down as a body or a revolve, through its own middle; a copy, a shell or an extract, the frame of the body it came from. The frame is set as the row is made and is not an undo step of its own: the row's undo takes the body away and its redo brings it back with the frame still held. Radial copies round an axis that misses the active body (the axis's two planes not both straddled, asked in the frame) are refused when asked for and turned off when such a body is chosen, with a status line, as a mirror plane is. The test that held a primitive added clear of the ball to turning the mirror off now holds it to keeping the mirror through the cube's own middle: that is what the body's own symmetry means for it. Tested: the planes at the gizmo's placement before the commit and back with it; a cube's frame at its middle and a copy keeping a turned frame; radial refused for a body off the axis, turned off on choosing it, allowed round the axis it lies along. Seen on a screen: with X on, the plane through the ball while the arrow is still held, the ball and plane moved together, and still there after the release. Not done: an imported body starts in the room's frame |
| Boolean groups: paint and tint | **Done**, 2026-11-28. Asked for by the maintainer, of the boolean groups' not-done list: "continue on those gaps" | A result is drawn in its rows' paint as a bake would leave it, rather than in clay: `hani_core::result_paint`, which the mesher's lookup hands a result to (`mesh_one`). At each vertex of a brick of the result, the base's paint and slot, then each added row's where that row has material, which is what the bake's `union_colour_from` and `union_paint_from` do to the voxels; a cut or kept face bare. A nested combining folder stands for its own fold, a plain folder for the union of its shown children. Nothing is stored: the paint is read from the rows when a brick is meshed, and a row's paint changing marks its bricks, which refolds and remeshes the result's. The rows drawn see-through while their group is in hand are tinted by what they do, reddened for a cut and bluer for a keep, lit as the pixel was: `hani_gpu::tint`, a code carried in the spread entry's fourth component above the share screened away (two for each step, so an untinted body's number is unchanged), taken apart in `sculpt.wgsl`. Tested: in the core, a red ball with a blue ball added and a bare one cutting, the result red on the base's top, blue on the added ball's far side, bare in the cut, and the bake's mesh the same paint at both points; in the gpu crate, every share and tint coming back out, and the shader's decode lines held to the Rust's; in the application, the cutter's entry decoding to a cut and the share unchanged. Seen on a screen: a ball coated red, a box set into it and made to cut: the result red with a bare grey cut face, the box drawn see-through and reddish (175, 132, 129 sampled, from clay grey); turned to a keep, the box bluish (129, 145, 172) and the kept piece red where the ball's surface was. Not done: a varnish's finish on a row is not drawn on the result; a nested combining folder's paint is worked out again for each level, once per brick meshed |
| Symmetry settings per body | **Done**, 2026-11-28. Asked for by the maintainer: "Each body should have its own settings. Yes. Just like zbrush" | `hani_core::symmetry_frames` now holds a body's whole `Symmetry` (which planes, the radial copies and their axis, and the frame) where it differs from off in the room's frame; `Hani` has no session symmetry left. The controls show and set the active body's (`symmetry_settings`, `set_symmetry`), so choosing a body shows its own; a new body starts with none; a copy, a shell or an extract takes its source's, settings and frame. Settings are not undo steps, as a mirror toggled in ZBrush is not; the frame still moves with the body's undo. Saved in a new section, `HANSYMM2`: per body its planes as bits, its radial copies and axis, and its frame. The section of the day before, `HANSYMMS` (frames and one radial setting for the session), is still read, and a file from then has its session mirrors (from its view) and radial copies laid on every body, which is what they meant when it was saved; the file's view still records the active body's planes for an older build. Three tests pinned the shared behaviour and are restated: choosing a body the plane missed no longer turns the plane off, it shows that body's own; a primitive added clear of the ball starts with its own, off; radial copies stay on the ball when another body is chosen. Tested besides: in the core, each body's symmetry through a whole file, no section for none, the old section read, settings keeping the frame and refused on a folder; in the application, a copy keeping its source's mirror. A body whose copies are off but whose radial axis was changed keeps the axis: found when the axis was dropped on the way to six copies round X. Seen on a screen: X on for the ball, a box added: with the box chosen no mirror lit, with the ball chosen again X lit. Not done: settings were not undone with Ctrl+Z (the next row); a folder has no symmetry of its own, and sculpting reads the body in hand's |
| Symmetry settings undoable | **Done**, 2026-11-28. Asked for by the maintainer: "Make symmetry setting changes undoable too" | A new change, `Change::Symmetry`, puts a body's whole symmetry back. `Document::set_symmetry_settings` answers it, and the caller keeps it as a step or drops it. Kept for what the user does (`set_symmetry_recorded` in `app/symmetry_frame.rs`): a mirror toggled by the bar, the panel, the key or the SpaceMouse, the radial axis, Recentre. A drag of Radial copies is one step from where it started, made when the slider is let go; a value typed into the field has no release, so a change still open is made a step before an undo or a redo is applied, and the typed value is undone too. Dropped for what the application does by itself: a plane turned off because the body no longer reaches it, and a file's old session settings laid on its bodies. Two tests pinned the old order and are restated: in the gizmo test the mirror turned on after the move is now undone first, then the move; in the keyboard control test x then ctrl+Z takes the mirror back, and a second ctrl+Z the stroke. Tested: in the core, settings undone and redone without moving the frame; in the application, a toggle and the axis each one step, undone and redone, a drag through four values one step, a typed value undone. Seen on a screen: X on from the bar, then Edit, Undo: X off. Not done: a plane turned off by itself (the body moved away from it) is not a step, so an undo does not turn it back on |
| The pen, from the compositor | **Done** under Wayland, 2026-11-27. Asked for by the maintainer: "please fix tablet handling using the octotablet crate, iced filters the events out" | The pen's pressure was read from the kernel's event nodes, which wants the user in the `input` group; where they are not, as on the maintainer's desktop, a pen sculpted at full strength and the panel said to change the system. Where the pen went was left to the compositor making it a mouse, which GNOME does for no window. Under Wayland the pen is now asked of the compositor over the tablet protocol, by `octotablet`, on the connection the window has (`pen/seat.rs`): where it is, how hard, how it leans, which end, which button. No device is opened and no group is needed. A window that asks is sent no mouse for the pen, so a widget round the whole interface (`pen/layer.rs`) hands each step of the pen to what is inside as the pointer event it stands for, with the pointer at the pen, overlays first as iced does it: buttons, sliders and menus take the pen as they take a mouse, the lower barrel button is the right button and the upper the middle. Each sample's pressure is published ahead of its event and kept beside the move it belongs to (`app/pen.rs`), so the several samples of a frame each press their own stamps; they used all to be pressed as the last was. The kernel reader stands down once the compositor answers, and stays for X11. octotablet 0.1.0 as published ended the process at startup on KWin (it binds the protocol at the compositor's version with definitions a version behind, and libwayland aborts on the first event it has no name for); it is taken from its repository at the commit that has the one-line fix, and the compositor's offer is read first so that the next version of the protocol is refused and not fatal. Tested: the frame put in a hand's order, each sample's pressure, a pen taken away with its tip down, the barrel buttons, the eraser, a tool with no pressure, the lean; through iced's own loop, a button pressed by a pen, the interface's scale, the sample ahead of its event, whose the pointer is, and an overlay's press kept from what is under it; the moves of a frame each at their own pressure; the offer refused a version ahead. Seen on a screen, KWin on Wayland with the user not in `input`: the maintainer's Wacom Intuos listed by name and sculpting with pressure from 0.39 to 0.67 and tilt, a pen tap choosing Clay; and a virtual pen over `/dev/uinput` (`scripts/drive.py`, which has pen commands now) arriving within half a pixel of where it was aimed, its pressure rising sample by sample from 0.09 to 1.00, its lean as set, the upper button the middle, the lower the right, the eraser told from the tip. Not done: Windows and macOS keep the readers they had; under X11 nothing changed; the window is not moved or resized by a pen on the title bar or the frame (the compositor wants a mouse's press for that); the pen's wheel and the tablet's own buttons and rings are not read; two pens at once are taken for one; a tooltip and a menu under the pen were tested through iced's loop and not seen on a screen; what pointer the compositor draws for the pen was not looked at; not tried on GNOME or a wlroots compositor |
| The pen's and the tablet's buttons | **Done** under Wayland, 2026-11-28, issue 222. Asked for by the maintainer: "When setting up tablet in prefs where you select what a button does the matching button should light up when you press its counterpart on the tablet so you can easily see which is which. The action its mapped to though should not happen of course", and then "I meant the pen and tablet buttons. I don't have a space mouse" | `pen/buttons.rs`, `app/pen_buttons.rs`. Each of the pen's buttons has a row in the PEN column of Preferences (TABLET BUTTONS, a panel of its own, since issue 270, piece 5), a list to choose from: *Right button* and *Middle button* (what the lower and the upper were, fixed, and what they start as, so nothing changes until a choice is made), *Nothing*, the SpaceMouse's presses (Undo, Redo, Frame model, Reset view, Toggle symmetry, run by `run_puck_button`, the code the SpaceMouse runs), *Smooth while held* (as Shift held is) and *Carve or erase while held* (as Ctrl or Alt held is: carving, erasing paint, unmasking, through `Hani::smoothing` and `Hani::inverting`, which every stroke asks now). A third button (`BTN_STYLUS3`) has a row once one has been pressed there or is set. The tablet's own buttons are read: octotablet already bound the pads the compositor offers and handed their buttons to `pen/seat.rs`, which dropped them; each is now a row, counted over every pad, starting as *Nothing*, as many as the compositor says the pads have, or as have been pressed. The translator in `pen.rs` makes a button set to the right or the middle that mouse button, as before, and every other one a step of its own that the layer publishes as `Message::PenButton` and hands to nothing as a mouse event; it keeps what each press was made, so a release lets go of that whatever the button has been set to since. With Preferences up every button is only itself: its row is lit for as long as it is held and for `BUTTON_LIT` (0.9 s, the SpaceMouse's) from the press at the least, so that a tap is seen, and nothing is done, at the press or when the card closes. Kept in `pen.conf` (`lower_button = right`, `upper_button = middle`, `third_button = none`, `pad_button_N = ...` for each that is set); no file, a file from before this, or a line not understood reads as the defaults. Tested: the file, an old one and nonsense in one; through the translator, the third and the tablet's, two buttons that are one mouse button, a pen leaving lets go of its buttons and not the tablet's, and two property tests (any presses, releases, comings and goings and changes of setting leave nothing down, and with Preferences up no button set is a mouse's); through iced's own loop, the defaults to the event and the place, a button set to an action is no mouse button, nothing is nothing, with Preferences up none is a mouse's, said once with an overlay up, a tablet's button does not take the pointer from the mouse, and a release lets go of what its press was made; in the application, undo once, the tablet's, smoothing and carving held, lit in Preferences and not acted on and dark on release and not done when closed, a tap lit, nothing under another card, the rows, and a property test (any presses with Preferences up run nothing and leave nothing held). Not seen on a screen, and no button pressed on a real tablet: the session was not to be used, and nobody here could press one. Not done: under X11, Windows and macOS the pen's buttons are the system's (the X server, and Windows, make the pen a mouse themselves, so a button set to undo would still be a right click there) and the rows set what is used only under Wayland; the tablet's rings and strips, and its buttons' modes, are not read; whether KWin hands the pad's buttons of the maintainer's Intuos to a window, and not to its own settings, is not known; the pen's other settings (pressure, the curve, tilt) are still not kept in a file |
| Clay under a leaning pen | **Done**, 2026-11-27. Found by the maintainer, the day the pen first reached the brush: "the build-up setting lays down smoother than the 'one layer' setting. I see a lot more 'noise' and grain in it. Also the 'build up' setting is often over-eager, rapidly building up and sometimes shooting off into space"; and of the mouse, "It's a lot less than using the tablet. A lot lot less" | `app/pen_strokes.rs`. *Tilt steers stroke* leaned every stamp's normal by the pen's lean, and for a brush that levels to a plane that tipped the plane about each stamp's own centre: a layer was a row of wedges, and a stroke that builds up set each stamp on the face the last had tipped and tipped it again. A brush that levels (Clay, Flatten, and everything made of them) now takes the surface's own normal (`Hani::stroke_lean`); a brush that pushes is steered as before. Measured by a test kept for it (`measure_a_pen_as_a_hand_holds_it`): Clay strips, one layer, a pen forty degrees over, 4.3 to 5.6 thousandths of a millimetre rough before and 0.7 to 0.8 after, a mouse 0.9; Flatten building up, scribbled with the pen leaning across, 5.52 mm tall before and 0.31 after. Tested: a leaning pen lays, to the bit, the layer an upright one does, and raises nothing it flattens; Draw is still steered; which brushes are kept from the lean. Tried and dropped: not laying a stamp whose centre is off the surface, which changed no number measured. The driving scripts wait longer for the compositor to take up the virtual pointer (every click missed on this desktop) and refuse while the session is locked (a locked compositor draws no window, which read as a startup hang for an hour). Not done: how fast clay builds up was left as it was, about 0.35 of the radius a pass and 23.6 mm after fifteen with a mouse (issue 179; since done, the row below); not seen on a screen after the change, the session having been locked; the mask and paint brushes still lean; a faint cross-hatching of triangles in a stroke's shadows, seen by the maintainer, is issue 178 |
| How fast clay builds up | **Done**, 2026-11-27, at the maintainer's word, of issue 179: "strength should affect build up ( the setting ) which of course clay uses" | `hani_core` `brush/build_up.rs`. In a stroke that builds up, a brush that levels to a plane held off the surface (Clay, Clay strips, Scrape, any compound brush with a `plane`) holds it `radius * plane * strength * pressure` off the stamp's centre, and never more than `MAX_STAMP_VOXELS` (one voxel) off it: Draw's cap, read the same way, so no stamp lifts the middle of the surface further than a stamp of Draw moves it. Before, the plane was 0.35 of the radius up whatever the strength, 4.2 voxels with a 3 mm brush at 0.25 mm voxels, and nothing capped a stamp: that was the runaway. The classic kernel, the engine's and the compound brush's call the one function and are still the same to the bit (the equivalence tests pass unchanged). One layer (`compound/layer.rs`) is not changed. Measured with `measure_what_strength_does_to_a_pass` (a mouse, Clay strips, 3 mm, the tallest off the 30 mm ball), strength 0.05 / 0.10 / 0.15 / 0.30 / 0.50 / 0.75 / 1.00: one pass 0.21 / 0.42 / 0.62 / 1.32 / 2.56 / 27.92 / 59.25 mm before and 0.01 / 0.05 / 0.10 / 0.32 / 0.54 / 0.82 / 1.13 after (Draw 0.05 / 0.10 / 0.15 / 0.30 / 0.49 / 0.73 / 0.96); fifteen passes 3.99 / 8.02 / 11.84 / 23.60 / 43.25 / 57.76 / 59.25 before and 0.23 / 0.87 / 2.00 / 6.80 / 12.26 / 21.57 / 25.67 after; one layer 1.06 at 0.3 before and after. Tried and dropped: capping the lift (the weight times the plane's height) and not the plane's height, as first designed; one pass was then 1.04, 1.08 and 1.13 mm at 0.5, 0.75 and 1.0, the slider doing nothing over its top half. Tested: a property that no stamp of Clay or of a compound brush with any plane lifts the middle past the cap, for any size, strength, pressure and voxel; the plane's height follows the gain and keeps its sign; in the application, a pass of Clay strips building up is taller at each of 0.1, 0.3, 0.5, 0.8 and 1.0 and never as tall as the brush's radius, half the pressure lays less, one layer is 1.06 mm as it was. Not done: below a strength of about a quarter a pass goes as the square of the strength (the plane and the blend both follow it), so Clay at its own default of 0.15 lays a tenth of a millimetre a pass where it laid six tenths, and whether its default strength should rise is the maintainer's to say; fifteen passes still stand taller than Draw's (6.80 mm at 0.3 to 4.04), not looked into; the brush pictures of Clay and the brushes like it are, by the rule, lower than they were, and were not looked at; not seen on a screen, the session having been locked |
| Test time | **Looked into**, 2026-11-27, and the first change made. Asked by the maintainer: "we have a lot of tests and they seem to take a long time. Spend some time investigating"; and then, of the first proposal, "That's sounds good compiling hani core fully optimized. We should also compile the test deps in general at some basic level of optimization" | Issue 199 has what was found and the tickets it was split into. Every test was timed with libtest's own report (dev profile, twelve threads, the build machine): the application's 1109 tests take 265 s, the core's 1199 unit tests 81 s. It is the running and not the building (after an edit to the core the gate compiles for about 185 s and runs for about 427 s); it is a few tests and not the number of them (nine of the application's are about 460 core-seconds, and 474 of them add up to half a second); and every test queues on rayon's one global pool, so a test that takes 0.3 s alone reports 42 s in the suite. **Changed here:** `hani-core` is built at `opt-level = 3` in the dev profile (`Cargo.toml`), with debug assertions, overflow checks and the contracts still live. Measured, each suite run whole: the core's unit tests 78.3 s to 57.2 s, the application's 255.6 s to 205.6 s, and 55 s to 71 s to rebuild both after a line changed in `Volume::redistance`. Level 2 was measured too (65.2 s, 231.2 s, 62 s) and not taken. The dependencies, the tests' own among them, were already at level 3. **The application's long tests cut**, 2026-12-15 (issue 195): each to what it asserts, on a ball as small as its rule allows (`with_ball` in `app/test_support.rs`), and seven hand-written comparisons of a field (six private `same_field`s, of which pen_strokes's read the surface under pixels and adding's one voxel in nine, and form's `same_values`) replaced by `hani_core::testing::same_field`, which compares a brick at a time and is turned on for the application's tests by the core's `test-support` feature. Measured, each test alone by name on the build machine, both binaries built in a build directory of their own, under a load of 5 to 10 from other builds: the ten that were cut or put on a smaller ball, 156.1 s to 22.4 s summed, and the drag held to the largest shape 1.87 GB to 95 MB at its peak resident size (`/usr/bin/time`). Not done: no test sets a shape down at the largest size, since one release of a ball alone there measured 2.3 s and 1.39 GB at the peak; the core's long tests (197), a pool a test (196), the gate's other commands, which are the maintainer's (198), and CI (183 to 185). **The gate's release run of the core is dropped**, by the maintainer on 2026-11-27 ("#198 drop it"): it ran the dev run's tests again less the four that need debug assertions, for about 107 s an edit to the core, and CI never ran it. `CLAUDE.md` no longer names it, nor how long any test takes. Found on the way and not about speed: releases are published unsigned, so no copy is offered an update (181); the tests read and delete the user's real crash report (194; mended on 2026-12-09: an application a test builds is handed a folder of the test's own for its files, the free functions of `paths.rs` give a test build a folder of the test binary's, and no test makes a virtual input device unless `HANI_TEST_UINPUT=1` is set: the three that make a pen or a puck skip without it, and CI sets it); a property test of the bend's inverse failed once on macOS and its seed was not kept (182; it failed again on Linux on 2026-11-30 with the case in the log, a slight bend's radius swallowing the point's own place, and the bend's maps were written again without that difference). The survey of the codebase with `tokmd` is issues 186 to 193 |
| Glazes, washes and contrasts as films | **Done**, 2026-11-27. Asked for by the maintainer: "dig around the paint engine and fix it ... Mostly I want contrast paints and glazes to work properly tinting / covering paint underneath", and "The contrast paints and glazes need to pool more around details. The default AO level I think needs to be higher" | The three seen-through blends were each a rule of their own on sRGB values: a wash multiplied, a contrast took only how light the undercoat was and never its hue, a glaze took its colour's hue and gave back half the lightness (a black glaze over white came out lighter than a mid grey), and the *Glaze* button tinted only its own layer and over bare voxels laid a half coat that covered the layers under it. Now one model, a film in linear light (`paint/layers.rs`, `Film`): it tints, light through it and back off what is under it, and covers by its body, `hidden = 1 - (1 - body)^t`, `seen = (1 - hidden) under colour^t + hidden colour`, the thickness `t` the kind's own (a glaze 0.35, a wash 0.2, a contrast a full coat) and more in a crease, less on an edge. A glaze pools now too, and *Pooling* is 2.25 to start, from 1.5. *Glaze* is a layer's blend and nothing else: the glaze stroke and *Keeps light* are gone, and the layer follows the brush, *Paint* to a Normal layer, *Glaze* to a Glaze layer, the *Wash* and *Contrast* touches to their own, *Erase* to none (`suit_the_layer_to_the_brush`), so an ordinary touch after a contrast covers again; a drybrush after a contrast is now on a Normal layer. Tested in the core by worked fixtures and properties (a contrast over white is its colour; over a yellow and a blue as light it differs; a black glaze over white is below mid grey; a film is never lighter than both undercoat and paint, is darker in a crease over a lighter undercoat, and less coverage is less of it) and in the application by its messages (a glaze tints the layer under it and leaves it the same to the byte; paint after it covers; each layer change is one undo). Looked at in pictures of the arithmetic (`charts_of_the_paints`), not in the window. The finding on a physically based renderer, and what was tried and dropped: [`PAINT-RACK.md`](PAINT-RACK.md), section 1. Not done: metallics, gloss and varnish under a physically based renderer; a near-empty channel over white comes out up to 7 levels light; the cost of a Glaze layer's occlusion is not measured |
| Breaking up `app.rs` | **Done**, 2026-11-27, the first step of issue 189. At the maintainer's word, of the issue: "#189 retire d6 and break up app." (decision D6, below) | Moved and not changed, one commit a module. `app.rs` went from 25,228 lines to 3,971: the struct and the small types beside it, the constructors, `update`, `dispatch`, the history and the message predicates. Its one `impl Hani` of 180 methods became an `impl Hani` in each of fourteen child modules of `app`: `outliner.rs` (5,480 lines with five test modules), `mask_ops.rs` (2,254, three), `gizmo_ops.rs` (1,766), `document_io.rs` (1,451), `camera_ops.rs` (973), `strokes.rs` (962), `input.rs` (843), `cutting.rs` (650), `working_size.rs` (498), `meshing.rs` (395), `lifecycle.rs` (369), `overlay.rs` (320), `diagnostics.rs` (172) and `build_stamp.rs` (48). The grab-bag `mod tests` went to `stroke_tests.rs`, `cut_tests.rs`, `prompt_tests.rs`, `saving_tests.rs`, `camera_tests.rs`, `import_tests.rs` and a `test_support.rs` for the helpers they share. The edits beyond the cut are visibility (`pub(super)` on 126 methods and nine test helpers), `use` and `mod` lines, and a header on each new file. Checked with a fingerprint of every fn, taken before the first move and after each: 725 fns, 400 of them tests, the same names with the same hashes; `cargo test -p hani-app` runs the same 1109 and ignores the same 16. **What it bought, measured**: `cargo test -p hani-app --no-run` after a one-line change (a `black_box` as the first statement) to `invert_mask` and to `on_pointer`, each done twice with a different number and the second build taken, on the build machine while other work shared its twelve cores: before, 44.5 s and 49.4 s for the mask operation and 57.0 s and 53.5 s for `on_pointer`, at load averages of 27 to 31; after, 22.4 s and 31.3 s, and 37.1 s and 25.9 s, at 16 to 27. About a third to a half off an incremental rebuild of the application's tests, with the load as noisy as the numbers say. Not done: `Hani`'s 150 fields, `message.rs` and `panel.rs`, which are the issue's later steps; `ISSUE_URL` is still in `app.rs` |
| Timeline removed | **Done**, 2026-11-27, at the maintainer's word (*"Pull it out"*). Upstream's, from 2026-08-25 | Nothing above the viewport now. The strip of stored views and its play button are gone; a file saved with keys opens with them dropped. The `.hani` layout went to version 4 the same day, with no key trailer: older files still open, and an older build refuses a new file by its version |
| Lighting, stage one: the model | **Done**, 2026-11-27, stage one of issue 203. Asked for by the maintainer: "Mini paint metallics look kinda matte because of the fine metal particles. I think we also need some kind of lighting system to really make it show which also helps with the gloss / matte varnish." The design is in `crates/hani-gpu/src/lights.rs`; paint's side in [`PAINT-RACK.md`](PAINT-RACK.md), section 8, "As built: finishes as surfaces, metallics and chrome" | The viewport is lit by a rig of up to four lights, each with the camera or fixed in the world, and a global light (a sky and a ground); every surface by one model, a wrapped diffuse term and a GGX highlight by a roughness and a metalness. The default rig and the default clay are the matcap's numbers: the clay and unvarnished paint are today's picture to within 4 levels of 255 (measured on a GTX 1650 Ti, offscreen; the matcap's cool fill is the clay's own, a two-tone material, so that paint keeps its colour). Varnish is a clear coat as rough as its finish; a metallic is a rough metal with a fine sparkle fixed to the model; a **Chrome** box in the paint designer makes a metallic nearly a mirror of a sky, a horizon and a ground. Five clay materials are in the shader (clay, polystyrene, green stuff, pewter, resin), the clay chosen. About 0.8 ms more a full-screen frame on that card ([`PERFORMANCE.md`](PERFORMANCE.md)). Seen in offscreen renders, not in the window. Not done: the Lighting block, the material chooser and the settings they keep (stage two); a slot paint's finish drawn; flakes in the paint's picture; WebGL2 checked by translating the shader, not by running it in a browser |
| Lighting, stage two: the block | **Done**, 2026-11-28, stage two of issue 203. Asked for by the maintainer: "Maybe a way to set lights which move with the camera vs a global illumination vs lights fixed globally", and of the materials: "let them choose the color of plastic and resin, but pewter and greenstuff stay fixed." The code is `crates/hani-app/src/app/lighting.rs`; the presets and the two angles are `crates/hani-gpu/src/rigs.rs`; the help page is [`help/lighting.md`](help/lighting.md) | A LIGHTING section, first in the dock's second tab of every workspace, opened and shut by *View > Lighting*. Presets *Studio* (the default rig), *Lightbox* (a key, a fill and a rim fixed in the world), *Overhead* (one strong fixed light from above and a sky) and *Sky* (the global light alone); changing the rig after made it the user's own, and since issue 372 (2026-12-12) the preset stays lit and remembers its lights as left. Up to four lights, one shown at a time: on, with the camera, round and up in degrees, strength, colour, and under *Shape* wrap, falloff and highlight (what Studio's lights have that a plain one does not). The global light's strength, sky and ground. The unpainted material: clay, polystyrene and resin each with a colour of its own (resin's three ready choices beside it), green stuff, pewter. *Reset* (since issue 345, 2026-12-11, LIGHTING's puts back the lights alone and UNPAINTED MATERIAL has its own, for the material alone; since issue 372, LIGHTING's puts back the lit preset's alone). The colour control is the paint designer's, moved to `app/colour_field.rs` and used by both. Everything is kept in `lighting.conf`, written half a second after the last change, and every value kept has its control. Held by ten integration tests driving the application by its messages; the presets were tuned on the offscreen contact sheet. Not seen in the window. Not done: dragging a light on the model or on a small ball; shadows cast by one part on another; an environment picture from a file; a material a body; the paint's picture on the rack and in the designer lit by the rig (it keeps its own light) |
| Finishes that blend | **Done**, 2026-11-28. Found by the maintainer: "when laying transparent glazes or contrast over a metal it loses its sparkle. Also where different kinds of paint overlap and feather into each other there is a jagged edge." The design and what was measured are in [`PAINT-RACK.md`](PAINT-RACK.md), section 8, "After use: finishes that blend" | A glaze, a wash or a contrast over a metallic or chrome keeps the metal and its sparkle, tinted by the film, dimmed only by the share the film hides (a full contrast on a flat keeps seven eighths). A metal, chrome or a varnish feathered into other paint fades as the colour does, with no staircase of triangles, and a soft edge of any paint is drawn where it was laid. The finish is four amounts a voxel (`paint/finish.rs`: how metal, how much of it flakes, how much clear coat, how rough the coat) put together up the stack by coverage, blended to each vertex by where it is in its cell (the colour too, which wandered by up to half a voxel), carried as a third `Unorm8x4` (12 bytes of attributes a vertex, from 8) and interpolated by the shader. A varnish over a metal now leaves it metal, as rough as the coat. Tested by properties and fixtures in the core, a mesh test, a Rust twin of the shader's mix, and offscreen: a gloss and chrome feathered into matte step at most 1.0 and 3.4 levels between neighbouring pixels, from 28.4 and 37.9. Seen in offscreen pictures, not in the window. Not done: flakes in the rack's paint pictures; a slot paint's finish drawn; the chrome horizon stepped by the mesh's normals |
| Sparkle size | **Done**, 2026-11-28. Asked for by the maintainer: "Oh and maybe a slider to adjust sparkle size in metallic paints. Just a global is fine for now." What was measured is in [`PAINT-RACK.md`](PAINT-RACK.md), section 8, "After use: the sparkle's size" | *Sparkle*, in millimetres, beside *Pooling* in LAYERS and in Preferences under PAINT (in FILM alone since issue 270, piece 4): how big a metallic paint's flakes are drawn, 0.05 to 1 mm, 0.2 unless set, one size for every metallic. Kept in `paint.conf` as `sparkle`; an older file reads 0.2. Handed to the shader each frame in a new uniform word (`hani_gpu::Uniforms::sparkle`), so no remesh. Close in, the share of neighbouring pixels across a flake edge is 0.26, 0.069 and 0.014 at 0.05, 0.2 and 1 mm; a small size fades to smooth metal from the whole ball's distance, by the fade that was there; no size loses more of its colour at a flake edge when the camera moves than another, so the fade was not retuned. Seen offscreen, not in the window. Not done: a paint's own sparkle size; flakes in the rack's pictures |
| Varnish clear, a kind of its own, and a flatten that keeps the metal | **Done**, 2026-11-29, issue 240. Found by the maintainer: "Applying varnish via settings should go on clear and not have milky or white coloring"; a varnish from the rack "seems to go on as white without affecting surface finish"; the paint card showed a varnish as a white *Paint*; "Flatten layers removes most of the metallic effect". The causes and what was measured are in [`PAINT-RACK.md`](PAINT-RACK.md), section 8, "After use: varnish that goes on clear" | A varnish's coat leaves the colour under it alone and changes only its shine: a white reflection of the lights and the sky as much as the coat is smooth, and none of the room the lights light (`Surface::finished`, `clarity`, `Surface::room`). Over near black a matte coat took the mean from 16.1 levels to 35.6, and now to 15.7; gloss to 26.0 from 42.4 (GTX 1650 Ti, offscreen). Over a bare metal material a coat changes only its roughness, and over a shining one a gloss keeps its shine (after review: varnished bare pewter had gone black). *Varnish* is a kind of paint: the index files every paint named a varnish, and the clear coats of Tamiya, Mr Hobby, Mr Paint, Reaper and Revell by product, as one with its finish (59 of them), a search by colour leaves them out, a rack paint keeps its finish, and one taken up makes a Varnish layer and lays its finish by any touch, the colour in hand left alone and showing the varnish; a colour chosen by any road goes back to a paint layer. Its picture is a slate ball varnished with it; the paint card has *Finish* in place of a colour, and the *Kind* list says on hover what the chosen kind does, the help page *Paints* every kind in full. A rack kept before reads an index varnish as one; a document keeps the white paint the old fault laid. A flatten keeps any metal on a metal layer and a chrome one of the same colour, and the varnishes, so a stack looks as it did to a level (a property over any stack); with paint over a shown varnish, the varnishes are rebuilt on new layers; past the layer limit it is refused. Merge down puts a tint over a metal into that metal where the metal is whole and keeps the rest of the tint on its layer, and refuses a merge that would lose a metal or make plain paint metal, or that would throw away paint not seen; a decal stamp with a varnish in hand stamps its finish on the Varnish layer; paint feathered onto a bare metal is lit between the two (after the second review). A flatten of a 30 mm figure at 0.1 mm in release, four layers one of them metal: 471 ms, main's 994, on a loaded machine. Seen offscreen, not in the window. Not done: a merge of bodies brings no metal |
| The rolling ball: pooling, drybrush and sponge | **Done**, 2026-11-28 (section 15.9, "Built, 2026-11-28: the rolling ball"). Found by the maintainer: "The pooling / wash effect still doesn't work well. Maybe AO is not a good proxy and we need something else? The dry brush barely works at all. And the larger the sponge the less it should get into crevices" | A glaze, a wash and a contrast pool by how deep a point lies under a ball of the *Pooling reach* (now a radius in millimetres) rolled over the surface, and thin where it is convex at the ball's size: folds fill, a fine line goes dark by its depth, a crest stays pale, a flat between fine lines stays a flat. A drybrush catches what is convex at the size of a ball half its own, so a large brush finds broad crests a small one does not, on forms of any thickness. A sponge is that ball: a large one stays out of a crevice a small one paints. The previews and the paint pictures read the same. A wash put together is about three times faster and a sculpt stamp under one twice as fast; the first read of a ball and the end of a stroke that changed the shape pay for it (`PERFORMANCE.md`). Round two (convexity for what stands up, a depth that runs on across cells, built only where read) and round three (one flood a read, worked out off the window's thread: a first stamp laid about 0.1 s after asking, the whole body ready in about 0.45 s, the end of a sculpt stroke 1 ms): see the section. Not done: a frame that puts a waiting wash together again takes up to 20 ms, against 5; in a browser the relief is worked out on the window's thread; the tangent planes' error on tight curves |
| The library, stage one | **Done**, 2026-11-28, stage one of issue 215: [`LIBRARY.md`](LIBRARY.md). Asked for by the maintainer: "We need a bitmap/vector displacement/insert brush librar(ies) that is shared by all sorts of brushes ( where it makes sense ). The current bitmaps become part of the library. We could store hashes for easy de-duping." | Pictures and maps of your own are kept in one library (`app/library.rs`), each a file named by the SHA-256 of its bytes, with a plain text index of names, kinds and tags. The same picture or map taken in twice is one item, listed once, and every name it was taken in under finds it. What was in `brush-pictures` and `maps` is taken in at the start, those folders left as they are, and every name a brush file used goes on finding its picture or map. Not done: decals (stage 2), the one picker (stage 3), brush files naming an item by hash (stage 4), shapes (stage 5), the sponge and drybrush taking a height (stage 6); renaming and removing are not reached from the interface; the old folders are not removed |
| Insert brushes hold several models | **Done**, 2026-11-28, issue 218, with stage five of the library ([`LIBRARY.md`](LIBRARY.md), "Stage 5"). Asked for by the maintainer: "Insert brushes should support multiple models per brush with the user able to select which model is the current item being inserted. All the current insertable models then go into a 'simple shapes' insert brush. Users can create a new insert brush group and then add models to it and supply a nane such as 'Gears' or 'bolts' or whatever." | `app/insert_brushes.rs`, `app/models.rs`. An insert brush is a brush on the palette holding a named group of models, one in hand, chosen from a row of their pictures in ADD and in the palette under the pointer; choosing another is not a change of the brush. *Simple shapes* holds the five shapes, which stopped being five buttons (Knob, a ball held off, went with them; a key a user put on one of the six picks Simple shapes with that shape in hand, and a brush file naming one takes up the five with it in hand). *New insert brush* under *+ Add a brush*, then *Add body* (the active body's shape, no paint, no mask), *Add file…* (OBJ, STL, 3MF, HaniSculpt), *Remove*, and the name of the one in hand. Its file: `add:Models, model:<name>, …, hand:<name>`. A model is kept as its exemplar, byte for byte, in the library, made ready from it on first use and, for a mesh, made again from it at the size it is set down at, so it does not wear; what was made is a cache in memory. Refused over 64 MiB a mesh, 256 MiB a body, from measurements. Found on the way and fixed in the core: a body lent smaller than it was kept lowered the body's outer band over its whole box (`Join::join_slab` now leaves the body where the solid's distance is only "at least"). Not done: a model is made ready on the thread that draws; a group handed to somebody does not take its models; nothing removes a model from the library; stepping through models from the keyboard |
| Smooth that reaches, and Smooth all over | **Done**, 2026-11-29, section 19. Asked for by the maintainer: "Also smooth doesn't seem strong enough. And there should be a 'smooth' transformation that is a button you can click to apply smoothing to the current object at some strength, repeatedly." | `brush/reach.rs`, `app/smooth_body.rs`. A big or strong Smooth stamp also moves the surface toward a copy of it smoothed over 0.6 of the strength times the radius (half until round three): at 0.8 a bump a third of the brush's width is halved in one or two passes where it took 3 to 47, and a ball rounds off less for the detail taken. *Smooth* and *Strength* at the foot of DEFORM (RESHAPE since issue 270, piece 2) smooth the whole body a click at a time, off the window's thread, one undo a click. Round two (2026-11-30) brought the cost down (runs of four, a copy kept for three stamps, a blur of only the cells read) and, from an offscreen picture, scales a stamp's moves where they were cut off, which had sunk knobs whole into a ball. Round three (19.5): the six-neighbour blend kept under the wider move, so knobs round off rather than sinking as pucks (the sharpest bend along a knob falls every pass); the reach 0.6 of strength times radius from 1.9 voxels, so the default 3 mm Smooth at 0.4 on 0.25 mm halves a 10-voxel bump in 5 passes (main 24) and 0.1 is main's brush; Shift at the Smooth brush's strength; the next copy made a part a stamp. Round four (19.6): in the application the wider move of a frame's stamps after its first is made once at the frame's end, across the cores (`brush/reach/frame.rs`); the 3 mm brush at 0.0625 mm is 1.8 times main's by the least of three and 8 events a frame 17.8 ms; the "quiet" skip was dropped for the look. The cost as round four left it was accepted on 2026-11-30, and what is left of it is a ticket. Round five (19.7), from the review: the smoothed copy outlives only Smooth's own writes (a Draw between two strokes of Smooth had left it taken for current); a frame ends on every way out and its kept stamps are three at most; a light touch of a big brush makes a copy no finer than a twelfth of its radius; a click of *Smooth* is a pass of the 3 mm brush, not one stamp, and leaves no voxel near nought without a crossing. Round six (19.8), from the second review: no scale for the whole stamp, a form the second blur takes and the first does not goes, the body's rounding is taken out of the copy, a flat wall is kept, and a big brush pressed lightly only blends; more strength never leaves a ridge, a horn, a bump or a step on thick ground standing taller, within a tenth of a voxel on the table and a twentieth in the property test. Round seven (19.9, 2026-12-01), after the maintainer tried round six on a screen ("Smooth is smooth. Sharp edges and fine details go away. Strength should not affect area."): the reach is a quarter of the brush's radius whatever the strength, which now says only how much a stamp lays; one blur, and the second blur and every rule that came with it are gone (the hold, a form past the hold, a form small beside the first blur, the body's rounding taken out, a body left to the blend, a flat wall kept, the cut-over for a big brush pressed lightly); the copy's surface is read below the voxel as the blend leaves it, which stopped a crust the removed rules had hidden. A stamp costs about half of round six's. Not done: a ball comes in by a blur's worth a pass and a wall under about half the brush's radius wears through, both by design now; the two sides of a mirrored stroke come out 0.084 voxels apart by frames; how much a stroke takes varies with the events to a frame by up to an eighth; the press's residue; the strength of the button is not kept; not seen on a screen since round six |
| The tool menu is Space's, at the pointer | **Done**, 2026-11-30, issue 240, the menu's part. Found by the maintainer: "Right clicking brings up menu, icons inside don't respond to ui scale size. popup window always appears towards top of screen, not under mouse pointer. Lets swap right click for context menu and use space bar like zbrush does to bring it up" | `app/at_pointer.rs`, `ui.rs` (`icon_button`). Space brings the tool's card up at the pointer over the 3D view; Space again, Escape or a press elsewhere puts it away; a right click opens nothing, a right drag still orbits and a right click on the navigation cube still opens the cube's menu. A pen button can be set to *The tool's menu*. It came up at the top because the card was kept in the view by a guessed height of 660 (`y.min((view_height - 660).max(0))`: a view of about 620 makes that 0); a widget now places it by the size it lays out at, the corner at the pointer and turned about it at the right and bottom edges. Its six pattern buttons were bare drawings in a button with iced's padding, about 7.7 pixels of room for a drawing of 14 (arithmetic: (186 - 5 x 4) / 6, about 27.7 wide, less 10 each side), and are the one icon button component now; the card is 260 wide, as the falloff's five choices are, where "Smooth" ran past its button at 210. Tested: for any pointer, window and card that fit, the card is inside the window and touches the pointer (property test); the widget's own layout; Space opens it at the pointer, is inert with any modifier, under a gesture and on a repeat, and Space again, Escape and a press away close it; a right click opens nothing and a right drag orbits; Space is inert off the view, under a card, with a modifier; a real `text_input` through iced's loop takes Space as a space and the key handler never hears it; the pen button. Not seen on a screen. Not done: Space is a fixed key, in no file (there are no bound keys to add it to); the pen's lower button, which was a right click, no longer opens the menu: under Wayland it can be set to *The tool's menu*, and under X11, Windows and macOS (issue 236: the system makes the pen a mouse before the application sees it) a pen user must press Space; the audit of every icon button (the second pull request) |
| One component for an icon in a button | **Done**, 2026-11-30, issue 240, the maintainer's second ask: "Since we keep having icon buttons with icon scaling issues we likely need our own components that will listen to our prefs or investigate what ice does" | `ui.rs` (`icon_button`, `picture_button`, and the notes at its head), `docs/WORKSPACES.md` (the audit). iced multiplies the whole interface by one factor, so a size in logical pixels follows it and the component does not apply it; what went wrong three times (the hierarchy's buttons, the Preferences preview, the tool card) was a drawing given too little room by a button that kept iced's default padding. Every icon in a button (about thirty sites in the title bar, the bodies list, the rail, layers, the rack, joins, the keys card and the tool card) now goes through the one component, and a test reads the source and fails an icon or a picture put in a button any other way. The rack's and the colour in hand's swatches are made at the interface's factor times the system's (heard from the window), and the pictures kept are let go when that changes, so they are sharp as well as the right size and a size chosen over and over keeps no old ones. Tested: the scans, which read the whole of every file but the bodies of test modules (they had stopped at the first `#[cfg(test)]` declaration, in `app.rs` at line 65, and missed about 4,000 lines), and find a `Button::new`, a picture in a container and a hand-made icon; the builder in any order; every measure of every shape taking the factor (`measures`, which the button is built from, not the built button); the picture pixels and the pictures let go. Seen changes, said: the lit Explode, Solo and See-through buttons, the Preferences preview and Add a body while adding draw dark ink on the accent where they drew the dim one (it reads better); the tool card's pattern buttons are 26 high where they were 24. Not seen on a screen: the sizes of the title bar, the bodies list and the rail were kept as they were (fitted shapes keep their padding), but nothing was looked at. Not done: the palette's tiles, the insert brushes' models and the designer's picture are tiles and not icon buttons, and their textures are still made at a fixed pixel count (soft, not small, above a factor of 1); the scan cannot see a picture handed to `button` from a variable |
| The insert brush joins by one voxel unless asked | **Done**, 2026-11-29, issue 240. Found by the maintainer: "When using the insert brush to insert something next to something else ( the regular brush that modifies an existing object ), the inserted mesh will become distorted by any already inserted meshes near them, like the other meshes have a force field. Doesn't even have to touch." | The design is under *Soft joins* in [`BOOLEANS.md`](BOOLEANS.md). The cause: a shape placed in Sculpt was joined with a soft join of 3 voxels unless asked otherwise, and a soft join is the smooth minimum of the two values at each voxel, which draws together shapes nearer than its width whether they touch or not: measured through the pointer, two balls a voxel apart were bridged (18 voxels at 1 mm, 56 at 4 mm). It was made nought; a hard crease is drawn with a dark fringe (issue 251), and the maintainer: "One voxel is fine for smooth". So `DEFAULT_BLEND` is one voxel, for the brush, the insert brushes that come with the application and a new insert brush (written with `join:1`); a brush file that names no join reads as none, as it always has; a brush or group kept with `join:3` keeps it. A join of one voxel leaves a surface a voxel or more from the other shape where it is and bridges only gaps under half a voxel (arithmetic). Measured through the pointer against each ball as if set down alone (`app/join_tests.rs`), balls of 1 to 4 mm: a crossing on an edge between voxels moved by up to 0.117 of a voxel a voxel apart, 0.006 two apart, none four and eight apart, nothing bridged, the mesher reading voxels up to a voxel off the surface; 0.25 and 0.4 of a voxel apart, bridged. The old three voxels bridged 18 to 56 voxels a voxel apart and 3 to 4 two apart. The two *Soft join* numbers share one tooltip and one range, to three voxels. A folder is baked as it is shown, to the bit, at every width, as on main: a soft join's values beside the crease are the smooth minimum's and not distances (on two balls at seven gaps, 30 values within half a voxel of nought with no surface beside them hard, 33 by one voxel, 62 by three, the same shown and baked); pull request 248 has the paint and the ring read the surface from the mesher's crossings instead. A nested folder is baked by its own row: it was baked as an add whatever its chip said (1563 voxels apart, 387 in sign, for a soft cut; the same on main). A plain folder in a combining one is drawn as the hard union the bake makes of it. A folder's bricks are refolded on every core (`examples/soft_join_costs.rs`). Tried and not shipped, in the history of pull request 246, each with its numbers under *Soft joins* in BOOLEANS.md: a join weighted by where two shapes meet (a dab near a crease 59.3 ms against 2.1); the same licensed by the faces a meeting sees (still bridged balls of 1 to 1.5 mm a voxel apart, their own crease with the body 1.6 voxels from the neighbour; a dab 13 times dearer); a soft join solved for its distances at the bake, holding the voxels beside the surface (normals turned by up to 36 degrees on a thin wall) or the corners of every cell it crosses (the values left as they were), three to eight times main's bake on the cores either way. The bake runs main's code; on the cores the balls bake in main's time (least of 27, 9.5 against 9.2 ms for the 4 mm ball, 49.8 against 48.7 for the 10 mm), and the plate set flush dearer after the parallel fold (23.4 against 14.8), its bake main's when the fold is made sequential; a move is two to four times cheaper (`docs/PERFORMANCE.md`). Not done: a soft join wider than a voxel that rounds its crease and leaves a neighbour alone, and a field that is a distance again after one without the shading changing (a ticket); brushes and groups kept with `join:3` are not changed and still draw their neighbours together, since nothing tells a chosen 3 from the old default, and are the user's to set by hand; not seen on a screen |
| Redraw on change | **Done**, 2026-11-30, issue 50 (part of #62). Taken on at the maintainer's word: "Maybe we need to take on some of the perf tickets then." Not seen on a screen: what to look for is in [`PERFORMANCE.md`](PERFORMANCE.md), "Redraw on change" | A window with nothing moving draws nothing: no frame, no interface built, no model drawn. Frames are asked for only while something moves or is owed one, and every reason is one list in the code (`app/redraw.rs`, `Hani::why_frames`): a message just handled, the first frame, a stroke or any drag, a finger down, a camera flight, Explode's parts travelling, the airbrush held, the SpaceMouse pushed or a press of it not taken, a body's picture to ask for or draw, the shape being read for paint, the crash net being written, a replay or a recording. What is kept for later (the crash net begun, the lights kept, a lit row going out, a body's picture once its geometry settles) is on a timer of the application's own; the SpaceMouse wakes the window from its reader thread; the pen on Wayland, whose news only a redraw reads, has its widget ask for a redraw every frame for half a second after the pen does something, every tenth of a second while it is still or away, and every five seconds where no tablet is listed; a tremor of the pen while it hovers is not something it does, and a stroke loses no sample. The pen read from the kernel wakes the window while Preferences shows its readout, and costs full frames while it is in range there. Measured by the coordinator on the maintainer's card: an idle window from 33 to 34% of the card and 7.1 W to 1.1% and 3.8 W, and from 19 to 26% of a core to 0.3%. A recording (`HANI_RECORD`) never idles. The frame stats readout says *idle*. Not done: the redraws the pen asks for while it is still or away, ten a second where a tablet is plugged in and one every five seconds where none is; the devices listed in Preferences are brought up to date at the next input |
| A sampler that keeps its brick | **Done**, 2026-11-30, issue 54 (part of #62). Taken on at the maintainer's word: "Maybe we need to take on some of the perf tickets then." Measured in [`PERFORMANCE.md`](PERFORMANCE.md), "A sampler that keeps its brick" | The ring under the pointer, the pick, a body lent as an insert shape, a displacement stamp and the heights it is draped on read the field through a `Sampler` (`hani_core` `volume/sampler.rs`) that keeps the brick it last found: a read in it looks nothing up, where `sample_world` looked up eight bricks a read and `gradient_world` forty-eight. The same answers to the bit (a property test against `sample_world`, `gradient_world` and their `_before` forms, and every instrument's sum unchanged). A read is four times faster and a gradient four and a half; the ring a third of what it was (0.7 to 2 ms a ring on a 30 mm figure at 0.1 mm to 0.33 to 0.68); a pick a half to a third; a lent body set down hard one and a half to three times faster, a displacement stamp one and a half to four and a half. The import did not move by more than the machine did. Not done: a sampler kept a thread for `Lent` and `Draped` (they make one a read), the lent body copied dense for a drag, the other callers of `sample_world`; not seen on a screen, nothing looks different |
| Ghost cells and the brush ring | **Done**, 2026-11-30, part of issue 240. Found by the maintainer: the sponge's preview "finding "ghost" cells in the octree that are apparently occupied for sampling, but produce no geometry", "missing squares which should be hit", and "the brush cursor doesn't always project to the surface"; and by the lead on a screen, the squares overlapping in zigzag rows with gaps between them on the untouched ball and standing off the horns like scales | The drybrush's and sponge's catch preview is the drawn surface itself: the mesher's own triangles under the ring, from the mesher a brick at a time, tinted by what one dab at the pointer would leave the mesh showing at each corner, falloff and opacity in. No ghost, no hole and no gap by construction, on any field and at any tilt. A fill reaches what is joined to where it was poured by drawn surface, and no longer walks across a soft join's gap (a voxel that is a corner of a cell the mesher draws through is never taken for a ghost), and on a true distance paints what is drawn exactly as it did (plates half a voxel thick, small balls, wedges and cone tips included), leaving bare only ghosts, which are drawn nowhere; on a sheet thinner than a voxel, drawn with holes, it stops at a hole wider than a voxel or so, where main's ran on. The ring is always the brush's size: on the surface where there is surface under it, and fainter and dashed on its own flat circle where there is none, with no spikes. Measured against the mesh the viewport is sent, in [`PAINT-RACK.md`](PAINT-RACK.md) ("Ghosts, holes and the ring"), with which operations leave ghosts (the soft join, Inflate) and holes (Draw, Clay, Inflate, Move, Flatten at small brushes), what the old drawing got wrong case by case, and what each reader of the surface does with them. Not done: the operations themselves are not changed (the soft join is another piece of issue 240, and the engine's redistance is for the whole body and not a stroke's region); the stamps still ask a voxel beside the surface at its step down the gradient where that step lands off it; at 0.25 mm a voxel and a 2 mm brush the preview costs 0.06 to 0.11 ms more than the squares did (0.35 to 0.40 ms, measured); the preview meshes the active body and not a folder's drawn result or a mirror's twin (as the squares did); a large brush on a fine model still costs about a tenth of a second a move on the window's thread (49 ms against main's 104 at 0.1 mm and 10 mm, the reviewer's measure), less than main's; judged on pictures rendered offscreen and not in the running application |
| Maps held at their largest, and a map's own body without its plate | **Done**, 2026-12-04, issue 278 and the first two parts of issue 277 (its foot, mesh models dragged large, is open). Found by the maintainer: "If I do it with the stud or horn it crashes", "if I draw out the rivet too large on the sculpt insert brush it doesn't crash but disappears instead", and "Displacement brushes look nice until released, then the brush and some kind of square base is inserted as well." Section 18, "Mended, 2026-12-04". Not seen on a screen | A displacement map dragged out past what its stamp can copy stays at the largest that can be set down, in every mirror, found from the map in hand on the surface under it, and the status line says *At its largest*; it took the application down. With symmetry on, the stamps of every mirror together are held to what one may be (half the size across with three mirrors or eight copies), so that a move is not seconds. A picture stamp does the same, and each stamp of a row of them; it was taken away. In Transform, where an insert is a body of its own, a map released is what it added to the body it was dragged on, with a root of a voxel and a half and no plate, and with Ctrl or Alt what it took out, as the cutter (`hani_core`, `solid/lifted.rs`). Not done: what a map lowers is not in an added body, and what it raises is not in a cutter; a move of a map at its largest is a third of a second, and up to twice that with sixteen stamps ([`PERFORMANCE.md`](PERFORMANCE.md)); what fits is read at 25 by 25 points, so over a narrow hole the size held can jump; a map is still stamped in Sculpt and not placed as the other inserts are |
| A picture each, and no stamp in Paint | **Done**, 2026-12-05, issues 275 and 265. Found by the maintainer: "a bitmap picked for a sculpt brush is kept for a paint brush. They should be separate". Section 6.3, "Mended, 2026-12-05 (issues 275 and 265)". Not seen on a screen | The picture a brush presses as a stamp or lays across its tip, and whether it is across the tip, are Sculpt's own and Paint's own (`app/picture_in_hand.rs`): picking one in either leaves the other's as it was, and a change of workspace changes neither: the picture picked and a tip turned on are found so after a visit to Paint, by whichever workspaces the way back goes. *Stamp* is Sculpt's: Paint's STROKE does not offer it, and the paint brush never presses one, where with Stamp on a drag pressed the picture into the model under every paint tool. Paint is held to its tools, so the mask put down there no longer leaves Sculpt's brush in hand to sculpt with. Not done then, and mended on 2026-12-10 (the row below): the brush itself came back from Paint as the palette's brush last lit, not the brush that was in hand; and the paint brush could be left in hand in Sculpt |
| A workspace's brush, whole | **Done**, 2026-12-10, issues 296, 298 and 266. Found in the review of pull request 295; the maintainer: "A workspace has the brush it was left with: kind, size, strength, Stamp, the picture and tip, whatever had been changed on it", and, of Transform and Print, "Share Sculpt's". Section 6.3, "Mended, 2026-12-10 (issues 296, 298 and 266)". Not seen on a screen | Sculpt, Transform and Print have one brush and Paint has its own (`app/brush_in_hand.rs`), each kept whole while the other is in hand: kind, size, strength, falloff, what was changed of it, Stamp, the picture and tip, and the kept brush it was taken up as. Sculpt keeps its part in hand as Transform does, and a part in hand is over the brush and does not change it: put away, the brush under it comes back as it was. Paint's first brush is the shaping brush made the paint brush. The brush is back before the rail takes the tool up over it, so the mask put down in Sculpt after Paint leaves Sculpt's brush. Revolve is put away on the way out of Transform. For the session only |
| What an action said, over the prompt | **Done**, 2026-12-10, issue 283 and item 3 of issue 269. Found by the adversarial review of pull request 280; the maintainer has written nothing on it. Not seen on a screen | `app/said.rs`. What an action writes to the status line is kept with what was in hand (workspace, tool, brush, part, measuring, stamp) and shown over the prompt of an insert, a stamp or measuring until the next press of the left button on the model or the view, an undo or a redo, or until what is in hand changes; then the prompt is back. Another brush taken up from the palette is a change, of the same kind or not; saving the one in hand under a new name is not. A press of the right or middle button, which turns or slides the view, begins nothing and leaves it. A press takes the status line off the bar and does not empty it: if nothing is said in its place by the end of the gesture it is put back, under the prompt. Frames, pointer moves, the wheel and modifier keys are not actions and never win over a prompt. A drag held at its largest still shows that. A map none of whose heights is above zero (read from the map, on the grid its shape is built on, and not from what the drag lifted) only lowers, and released in Transform says so instead of *drag further*, with words of its own when Ctrl or Alt turned it to only raise; a map with heights both ways is sent further. A shape placed in Sculpt says it is joined when done, and its prompt no longer names the Transform tool. Tested by messages and pointer events, with a property test over random sessions. Not done: what a refused stamp says is tested only by its words, since issue 277's hold keeps a drag from asking for one too big |
| Flakes under the Sky | **Done**, 2026-12-12, issue 367. Found by the maintainer: "It looks like something broke the metallic paints sparkle when the settings were broken from brushes. Please fix" | Nothing had broken: a flake's leant normal (`glint`) was read only in a lamp's highlight, and the maintainer's lights were the Sky preset, which has no lamp, so the three sizes of *Sparkle* drew the same picture to the byte. What a surface reflects of the sky, the ground and the room is now taken about `glint` too, in `shade` in `sculpt.wgsl` and in `hani_gpu::lights::shade`, and the shader's flakes have a Rust twin (`hani_gpu::flakes`) and a test holding the two together. Measured offscreen (GTX 1650 Ti), neighbouring flakes close in under the Sky are 0.02 levels of lightness apart before and 15.0, 14.7 and 11.5 after at 0.05, 0.2 and 1 mm; under Studio 13.2, 12.6 and 12.0 before and 21.8, 20.8 and 19.1 after, which is accepted. Of 212 offscreen pictures, the 170 with no metallic in them are the same to the byte, and so is a metallic whose flakes are all faded out. No flake roughness of its own was needed. Seen offscreen, not in the window. Not done: a clear coat over a metallic reflects about each flake as the metal does (one lobe), where a real coat would mirror about the smooth surface; with the whole ball in view at 0.2 mm under Studio, 82.6% of the ball keeps its colour when the camera moves a little, from 92.4% |
| A preset keeps its changes | **Done**, 2026-12-12, issue 372. Found by the maintainer: "Adjusting sliders in lighting causes lighting button to become deselected. Selecting the lighting button again causes the changes to be forgotten" | Three causes in `app/lighting.rs`: any change to the lights set the lit preset to none; a press on a preset put its rig in as shipped; and a file naming a preset was read as that preset shipped. Now a preset is always lit, the lights shown are its own, and each preset keeps its lights as left (`Setting::others`), through a restart: the lit one pressed again changes nothing, another shows its lights as left or as shipped, and LIGHTING's *Reset* puts the lit one alone back as shipped. `lighting.conf` keeps the lit preset by name and a block of keys for each preset changed; one as shipped, or reset, is kept by name alone and follows the build. Old files read: a named preset is that preset as shipped, lights with no preset are Studio's. No control and no words added. What was typed or open for the lights and not entered is dropped on a press and on Reset. Held by eight new tests and two property tests (`WORKSPACES.md`, "A preset keeps its changes"). Not seen on a screen. Not done: no mark on a changed preset; the lights are still written half a second after the last change (since issue 425, 2026-12-16, a close writes them as well) |
| A layer's row chooses it | **Done**, 2026-12-12, issue 375. Found by the maintainer: "In painting mode, can't select layer to make it active", and then: "You're clicking in the text box, I am trying to click on the row itself" | In LAYERS (`app/layers.rs`) only the name of a row that was not the active one took a press: a button, drawn with a border as a field is, so it read as the place to rename and the rest of the row did nothing. Now the whole row is a `mouse_area` that sends `LayersMessage::Chosen`, as a body's row sends `BodySelected`, and the name is words; the eye and the Lock are buttons and capture their press before the row sees it. The press is taken on the button going down, as a body's row takes it, where the name took it on the button coming up. Tested by `a_row_pressed_anywhere_is_the_active_layer`, which presses the name, the blend, the room between them and the Lock on the dock as drawn, and the rows through the whole window a pass of iced's loop at a time (`pressing::press_in_passes`, new); with the row's press taken out it fails. Looked at on a screen, on KDE Wayland, by `scripts/drive.py`: a press on a row's blend and one beside its name each lit the row. **Not done:** a double press on a row does not begin a rename as a body's does (the second press lands in the active row's field only when it is on the name); the rows give no sign under the pointer but the pointer's hand; macOS and Windows were not run |
| The dock's width, dragged | **Done**, 2026-12-12, issue 377. Asked for by the maintainer: "can we make the width of the side bar adjustable too?" | `app/dock_width.rs`. The room between the viewport and the dock, 8 wide, is a handle: a `mouse_area` whose pointer says sideways, that takes hold on a press and puts the width back to 276 on a double press. While it is held a layer over the whole window says where the pointer is and when the button comes up, and the dock is as much wider as the pointer has gone left of where it was first said to be: 276 to 640, whole. The viewport's own release lets go too, for a button that comes up off the window. Kept in `dock.conf` (`width = 320`), written when the handle is let go at another width and when it is put back; the handle is the setting's control. Seen on the screen and mended before it landed: the layer was wrapped round the interface only while held, which made the widget tree another shape at the press and at the release, so every widget began again (what was scrolled, what was typed) and a double press was never one; the interface is now the first child of a stack either way. Tested by messages (a drag, the limits, a release off the window, a double press, the setting there and back, and any sequence of them as a property), and by presses: the handle where the room is, the dock laid out at its width, and a double press through the whole window with the widgets' state carried from press to press (`pressing::Window`, new), which fails with the wrapping as it was. Looked at on KDE Wayland with `scripts/drive.py`: dragged to 412 and to 352, kept and come up at; a double click back to 276; dragged past the limit, 640. **Not done:** the application does not know its window's width, so a window narrower than the dock and the rail gives the viewport nothing (the handle is still there to drag back); no narrower than 276, which the blocks were laid out for; the rail on the left is not dragged; a browser does not keep the width; the handle has no tip and no key; macOS and Windows were not run |
| Performance | **Under way**, since 2026-11-24. Not a milestone of this plan: its tickets, its measurements and what each change did are in [`PERFORMANCE.md`](PERFORMANCE.md) | Two lines of phase timings behind the Info toggle, and a stroke that can be recorded and replayed for a table of what it cost |
| The sketch | **Done**, 2026-12-14, designed the same day: [`SKETCH.md`](SKETCH.md), issue 385. K1 built, 2026-12-14 (issue 386): a cutter in the core that need not be convex, the sweep of a closed outline, taken by the cut, the mask and the mirror. K2 built, 2026-12-14 (issue 387): the cut drawn as a Line, Polyline, Curve or Freehand line, open or closed, chosen on the bar with Edit, Flip and Through; an open line cuts all the way through the left of the straight line through its ends, with what was drawn between them, and the layer shades the very region the cut takes; a closed one its inside to behind what it circles; with a mirror on, the twin is a faint line where its cut meets the surface; Part's Line drawn the same way, a Line only. The shape is no longer guessed from the drag, so the bowed drag that left material behind the ball and flipped its side mid-drag is mended. Not seen on a screen. Found by the maintainer: with the cut "the line isn't projected all the way through the sphere, leading to leftovers ... hard to steer / make curves in, and the keep/discard side seem to keep flipping", and asked for: "unify how we draw lines/closed curves in the viewport". K3 built, 2026-12-14 (issue 388): with the mask in hand the bar offers Brush, Line, Polyline, Curve and Freehand; a shape masks what the cut would take, added, unmasked with Ctrl or Alt, or softened with Shift, as one undo entry, with Flip, Through and Edit as the cut's and the twin masked; Brush is the mask as it was; Through is on by default for the cut and the mask, so a closed shape punches through as a cylinder along the view, asked for by the maintainer: "A closed shape should be a "cylinder" that punches through"; not seen on a screen; the feather has no control and the S and U drags are not stopped. K4 built, 2026-12-14 (issue 389): the revolve's profile is a sketch, Line, Polyline, Curve or Freehand, Freehand with Edit on to begin with, the shape and Edit kept; Revolve on the bar spins it about the axis as the view has it then; an open line kept more than 4 px from the axis is spun as before, to the bit (nearer than that it is taken as on the axis, which changes the body there), and a closed one as a ring with no caps, refused if it crosses the axis; the axis is sticky by 4 px on the glass, a Freehand line with an end at the axis stays open, and a line refused with Edit on stays up; not seen on a screen; no profile kept after the body is made, no axis placed by hand, no partial turn. K5 built, 2026-12-14 (issue 390): with a brush in hand in Sculpt or Paint the bar offers Stroke: Drawn, Line, Polyline, Curve; a shape draws a line, and Apply (or the release, with Edit off) lays the brush along it as one stroke and one undo, walked in steps of at most 2 px through the pointer's own press, moves and release, at full pressure with the lead and the lean off, so it lays to the byte what a mouse dragged along those pixels lays (sculpt, the brush turned over with Ctrl, paint, mirror, mask, a stamped row), but for Smooth, which is laid as a drag 64 moves to a frame and so differs from one drawn slower; Shift smooths and does not step the Line; Edit kept, off to begin with; the strip not kept, Drawn at each start, greyed for Move, a stamp pressed once and the paint brush's Fill, Decal and Airbrush; not seen on a screen; no pressure or taper along the line, laid in one message, no width preview. | `outline.rs`, `sweep.rs` (K1); `sketch.rs`, `app/sketching.rs`, `app/sketch_twin.rs`, `app/cutting.rs` (K2); `app/sketch_mask.rs`, `volume/mask_region.rs` (K3); `app/revolve.rs`, `revolve.rs` (K4); `app/sketch_stroke.rs` (K5). Five stages, all built: a cutter that is not convex (K1), the sketch with the cut and Part's Line on it (K2), the mask's shapes (K3), the revolve's profile (K4), a brush stroke along a sketch (K5) |

| The view's projection | **Built**, 2026-12-15, issue 416. Asked for by the maintainer: "We need a setting for perspective adjustment, and a toggle to turn it on / off ( perspective/orthographic projection )" | `app/view_lens.rs`, `camera.rs`. **Field of view**, in the View menu under a separator of its own: 10 to 90 degrees, 45 as shipped. A change of angle dollies the camera by the ratio of the tangents of the half angles, so what is at the target keeps its size on the screen and only how much nearer things loom changes; the zoom's floor and ceiling move with it, so the closest view of a detail is the same at every angle. Kept in `view.conf` (`field_of_view = 45`), written at every change of angle, typed or dragged (at first only when the slider was let go, so a typed angle was lost: found by the review of pull request 417). A project file keeps the distance the 45 degree lens would stand at (`OrbitCamera::reference_distance`), so its format is unchanged and a file opens the same size at its target under any angle. Thumbnails (`hani-gpu/src/thumbnail.rs`) and preview pictures (`app/preview_pictures.rs`) have cameras of their own and keep 45; the navigation cube's is orthographic already; there is no turntable in the code. Tested by messages: the number sets the angle and 10 mm at the target spans the same pixels at 10, 25, 60 and 90 degrees; the floor and ceiling see the same height at the target at every angle; a view saved at 20 degrees opens the same size at 80; the setting reads back and holds to its range. **Perspective**, a switch above the number, on as shipped, and the key **O**: off, the view is a true orthographic one (`glam`'s `orthographic`), as high as the perspective view was at its target, and the camera does not move, so turned back on the view is the one that was left; the number is greyed while it is off. Its box runs `4 r` either side of the target along the view (`r` the content's radius), so nothing is cut by a near plane at any zoom and a pick ray starts in front of all the content. One place knows the projection: `OrbitCamera` (`sight`, `toward_viewer`, `depth`, `world_per_pixel`, `front`, `reach`) and its `ViewFrame`, which the sketch's picture, its open line (swept along the view orthographic, from the eye in perspective) and the cut's planes take; `eye()` is left only as the origin of depths. The brush, the gizmo, the ring cut's ring and handles, the decal's drag, Revolve's plane, the grab's plane, the airbrush's spread, Coats' From view and the navigation cube ask the camera. Thrown while something is half drawn, it ends it as a change of workspace does (`end_an_open_stroke`): a stroke is finished, a line of a cut or of Part is dropped; a drag of the gizmo goes on, pinned again. Kept in `view.conf` (`perspective = true`). Tested: a point anywhere along the sight line through any pixel lands on that pixel, for any camera from a hundred zoom floors out, either projection, within 0.05 px orthographic and 0.3 px in perspective, and nearer in, at the target's depth, within a fifth of a voxel (two property tests); a pixel is what `world_per_pixel` says at any depth, and orthographic the same at every depth; the wheel's anchor stays under the pointer orthographic, to the floor; the switch keeps the size and gives the view back to the bit; the box holds the content at every zoom; the shading is the cut, and the mask, for any open line under both projections, and a line that surely crosses the model shades it and changes the document (the two property tests, which a collapsed picture in either projection fails); an angle typed and entered is kept; the switch and O from the View menu, the number greyed; the switch mid-stroke finishes the stroke; the frustum culls by its sides with an orthographic matrix whose near plane is behind the eye. **Not done:** the brush, the gizmo, the ring cut and the decal take the camera's sight lines and sizes but no test drives them orthographic; at the zoom floor a point far down a pick ray is drawn up to about 3 px off its pixel, made by unprojecting through the inverse of the whole matrix (`OrbitCamera::ray`), as on main; a closed sketch in perspective is still shaded as a cone and swept as a prism (ticket 399; orthographic the two are one); the shortcut is not in the keys table, which binds brushes only; a browser keeps neither setting; not seen on a screen; macOS and Windows were not run |
| A number entered is kept, and a close keeps what is owed | **Done**, 2026-12-16, issues 425 and 374. Found in the audit of issue 422: a number typed and entered was applied and never written, and nothing was written at quit | A number's release is part of its type (`ui::Release`): entering a value sends what letting go of its slider sends, for each of the eleven numbers that have one (Pooling, Pooling reach, Sparkle, the puck's Deadzone, Still after and three sensitivities, the mask's Amount, a Soft join, Radial copies), so the settings are written and the undo entry made; a slider pressed and let go without moving sends nothing. A close request, and the restart that installs an update, first pay what is owed (`app/flush.rs`): a slider not let go, the lights changed and not yet still, the dock's handle held at a new width; with nothing owed nothing is written. Every swap of the whole document (a new sculpt, an open from a file, the recent list, the autosave, the browser's shelf or a replay, an import, the workbench either way) goes through one door, `Hani::replace_document`, which first ends every gesture in progress (the mask's Amount, a Soft join, Radial copies) on the document being left, and pays what is owed there, so none becomes an undo entry of the other (`Hani::end_gestures`, issue 496). What a number owes is paid as well by the next thing done that is not that number's (`Hani::pay_what_others_owe`): a run of Up and Down or Ctrl and the wheel over a slider, which step it with no release, is written, or made one undo entry, then, and at a button of the puck, which comes on the frame (`Hani::pay_what_is_owed_for_a_button`); what nobody does now pays nothing (`Class::done_by_a_person`): the frame, the pointer moving or over the turn picture, any modifier, lock or dead key pressed alone, the SpaceMouse moving and the pen, and an answer that comes back (a file picked, a download, a printer's reply, a timing, the browser's shelf), so a drag held across them is one gesture. The frame no longer commits a mask Amount it took for orphaned, which made the dock's slider an entry a frame and compounded the filter (issue 496). A replay that quits, and the restart for an update, leave through the close's flush. The pooling, the dock's width, the lights and the puck read and write through the application's `Places`, and their tests write in folders of their own. The Close of Help, About, the shortcuts, Preferences and the browser's shelf says *Back to where you were* (`ui::close_button`). A SpaceMouse setting that cannot be written says so on the status line. Held by tests driving the application by its messages and reading the files back. Not seen on a screen. Not done: the pen's Pressure, Curve and Tilt (issue 268); the puck's settings are written in place and not whole and renamed |

On numbers: every figure is either **sourced** (a `file:line` in this
repository, or the README's measured tables) or explicitly labelled
**estimate**. Estimates are there to be replaced by measurements, and each
milestone starts with the measurement that replaces them.

---

## 1. The ask

Extend HaniSculpt from "a sculpting tool for people who print what they make"
into a full sculpt and paint application in the ZBrush mould. Six things were
named:

1. Texture unwrapping.
2. A flexible brush engine.
3. Export with feature preserving mesh decimation.
4. Parting: break a model into pieces that register with keys.
5. Adjusting volumes while preserving fine detail, *if the engine can do it*.
6. A "mini painting mode": washes (speed and contrast paint, borrowing from
   ambient occlusion), drybrush, sponge chop, and detail paint.

The short answers, before the long ones:

| Ask | Verdict | Where the engine helps | Where it fights |
|---|---|---|---|
| Decimated export | Yes, and better than a mesh tool can | The field is an O(1) oracle for "how far is this vertex from the real surface" | Nothing structural |
| Parting with keys | Yes, nearly free | `max` and `min` are exact booleans; an offset field is an exact clearance | Peak memory is 2x, as for every split |
| Mini painting | Yes | Cavity and occlusion fall out of the field; paint survives every sculpt edit | Paint resolution is tied to voxel size; a voxel holds one paint, so no soft blends (section 8.2) |
| Flexible brushes | Yes | Every brush is already "weight times kernel" | The stamp loop is the hottest code in the project and is gated by a benchmark |
| Volume with detail | **Yes.** See section 9 | Domain warps carry detail by construction, and the engine already prefers them | Each warp is one lossy resample; one gesture is bounded by invertibility |
| UV unwrapping | Yes, as an **export artefact only** | Baking needs no cage and no ray casts | It is the newest mathematics here, and the upstream spec forbids it |

### The north star, stated by the maintainer on 2026-11-22

> *"I still want it to be a 3d printing app but I want the sculpting and
> painting to be improved. This will then drive improvements to the printing
> part (full color printing, slicing etc.)."*

This stays a printing application. Sculpting and painting are being improved
**so that there is more worth printing**, and each improvement is expected to
pull a printing capability after it:

| Studio work | The printing work it drives |
|---|---|
| Paints (S2) | Full colour output: each paint names the filament it prints in (done), and a PLY with a colour a vertex for full colour processes (done); a textured file follows in S5 |
| Decimation (S1a) | Files a slicer loads in seconds; later, handing a slicer geometry sized to the process |
| Parting and keys (S1b) | Parts sized to a bed and oriented to print without support |
| Overhang view (S1c) | Seeing, while sculpting, what will need support, and how much of it an export has |
| Detail gain (S4) | Detail exaggerated to survive a given nozzle or layer height |
| Unwrap and bake (S5) | Textured output for full colour processes that take an atlas: OBJ with a picture (done), GLB (done) |

When a design choice is between a better picture on screen and a better object
off the printer, the object wins. Slicing itself stays out of this plan: the
application hands off to slicers (`README.md`, "Printing"), and whether it
should ever slice is a decision to take once full colour output shows what the
existing slicers cannot be told.

---

## 2. What is already here

Read from the code on 2026-11-22, at `a2bf0eb`.

**The field.** A sparse map of 32³ bricks (`brick.rs:12`) of `f32` signed
distance in voxel units, clamped to a band of 3 voxels either side of the
surface (`brick.rs:30`). One voxel size per document; every body shares one
lattice, so a boolean between two bodies is a brick by brick `min` or `max`
with no resampling (`body.rs`, module header). Solid interior and empty space
cost one value per brick.

**Two byte fields beside it.** A mask (`mask.rs`, 8 bits of protection) and a
filament slot (`colour.rs`, a slot index, deliberately not a colour). Both are
sparse maps *inside* `Volume` and *outside* `Brick`, each with its own undo
recorder (`volume.rs:428`), and both module headers argue that placement at
length. Those arguments are accepted here unchanged.

**Brushes.** `Brush { kind, radius, strength, falloff, pattern }`
(`brush.rs:706`) with eight hard coded kinds (`brush.rs:279`). Three blend
toward a legal target (smooth, flatten, clay); the rest are domain warps that
read the field from a shifted position, because anything with gain above one
"turns its own rounding error into visible crust" (`brush.rs:36-42`). Move is a
gesture rather than a stamp: it locks the field at the press and re-warps from
the *total* drag (`brush.rs:1851`).

**Booleans and cuts.** Plane and convex cuts as `max(field, cutter)`
(`clip.rs:647`, `clip.rs:671`); merge as `min` (`merge.rs:196`); split into
loose parts (`split.rs:677`) and split by mask (`split.rs:753`).

**Resample, warp, redistance.** `Volume::resampled` (`resample.rs:86`),
`Volume::warped` (`transform.rs:194`), and a narrow band fast sweeping pass that
restores the distance property (`redistance.rs:162`), already run after every
gizmo bake (`app.rs:3018`).

**Meshing and display.** Surface nets per brick with a one voxel apron
(`volume.rs:842`), 24 byte vertices plus one `Unorm8x4` attribute per vertex
with the mask in byte 0, the slot in byte 1, and **two bytes still free**
(`mesh_pool.rs:263`, `sculpt.wgsl:69-83`). Shading is one matcap. A painted
slot already swaps the clay albedo for a filament colour while keeping the
matcap lighting (`sculpt.wgsl:105-112`).

**Export.** A welded, validated mesh (`export.rs:333`) at full voxel density
to STL, OBJ and 3MF. No simplification of any kind: the README's 60 mm ball at
a 0.055 mm voxel is **11,216,268 triangles** (`README.md:409`).

### What is missing, stated as defects rather than wishes

1. **Export density is the voxel density.** A flat cut face is meshed at one
   vertex per voxel. Slicers do not need eleven million triangles and several
   refuse them.
2. **There is no way to make two parts that fit.** Cut discards one side; split
   keeps both but gives them a flush face and nothing to register on.
3. **Colour is a slot index.** That is correct for filament and useless for
   paint.
4. **A new brush is a new arm in one long function** (`Brush::stamp`,
   `brush.rs:1226`). There is no stamp image,
   no stroke mode but spaced dots, no way to gate a brush on geometry, and no
   preset a user can save.
5. **Inflate destroys detail.** It offsets every level set along its own
   normal, so grooves close and bumps fatten. There is no "low subdivision
   level" to step down to.
6. **Nothing knows where the crevices are except one mask recipe**
   (`generate.rs:127`), and nothing displays them.

---

## 3. The decisions

Seven decisions carry the whole plan. Each is argued in its own section; they
are collected here so that disagreeing with one is cheap.

**D1. UVs are an export artefact, never working state.** No brush, pattern or
paint operation ever consults a UV. Unwrapping happens to the *decimated export
mesh*, once, at export, and the atlas is thrown away afterwards. This is what
keeps `pattern.rs:28`'s promise (patterns are world space, no unwrap needed)
true, and it is why unwrapping cannot destabilise sculpting.

**D2. Paint is volumetric and lives in the band, as a paint number a voxel
and a table of recipes a document.** The number is the slot byte upstream
already has; the recipe is a base coat, a wash and a highlight. Paint
therefore survives every cut, merge, move, warp and resample, which no UV or
vertex scheme does when the topology changes under it, and it does so
through code that already exists and is already tested. (First drawn as an
RGB field of its own; section 8.2 says why that was dropped before it was
built.)

**D3. One derived structure, the form pyramid, serves three features.** The
same solid at two, four, eight times the voxel size gives depth below the form
for washes, smooth base normals for detail preserving volume tools, and seam
hiding for the unwrapper. One piece of work, three customers. (First drawn as
a pyramid of coverage; see section 5.2 for why it is distance fields.)

**D4. The mini painting techniques are not special tools. They are the brush
engine with geometry gates.** A wash is a multiply brush whose deposit follows
occlusion. A drybrush is an opaque brush gated on convexity and stroke
direction. Building the gates once pays for requirements 2 and 6 together.

**D5. The field is the oracle for everything downstream of it.** Decimation
accepts a collapse by sampling the field at the new vertex. Baking finds the
true surface from a low polygon texel with one Newton step. Neither needs a
second mesh to compare against.

**D6. Add, do not modify.** This is a long-lived branch on a fork of a moving
upstream. New code goes in new modules; `app.rs` (24,047 lines) receives
dispatch hooks only; no upstream file is reformatted or refactored for taste.

Set aside by the maintainer on 2026-11-24 for the performance work, which
cannot be done from outside the loops it is about: *"The code is ours, so do
what needs to be done."* It still holds for new features. See
[`PERFORMANCE.md`](PERFORMANCE.md).

Retired for structure by the maintainer on 2026-11-27, of issue 189:
*"#189 retire d6 and break up app."* The reason for the rule was a fork
that merged from a moving upstream, and the fork was severed on
2026-11-26, so there is no upstream left to merge from and nothing for
keeping `app.rs` in one piece to protect. What is kept is the half that
was good practice on its own: a new feature goes in a module of its own.
A restructuring goes in a pull request that moves code and does not
change it. The first was `app.rs` itself, broken up along the seams the
issue lists; see "Breaking up `app.rs`" in the table above.

**D7. Every gate upstream holds stays held.** `cargo fmt`, clippy with
`-D warnings`, the full suite, and the budget benchmark that exits non-zero.
Each milestone begins with a baseline measurement and each new byte parser
ships a fuzz with a control (`CONTRIBUTING.md`).

### What this does to the build spec

`docs/BUILD-SPEC.md:36-42` lists what the project will not build. This plan
deliberately crosses three of those lines on this branch:

| Spec entry | This plan | Why it is not the thing the entry feared |
|---|---|---|
| UV unwrapping | S5 | Export only (D1). The entry exists to keep a UV dependency out of the sculpt loop, and it still is. |
| Polypaint or vertex colours | S2 | Crossed, and more narrowly than first drawn: no colour is stored per voxel or per vertex. The slot byte upstream already has names a paint recipe (section 8.2). |
| Sculpt layers | Not built | Paint layers are deferred (section 12); recorded sculpt deltas remain out. |
| IMM / insert mesh | Not built | Keys are closed form solids, not a mesh library. |
| Auto retopology | Not built | Decimation reduces triangles; it does not produce quads or edge flow. |

Decimation, parting and the volume tools cross none of them and are candidates
to offer upstream. Painting and unwrapping are fork scope unless upstream
changes its mind.

---

## 4. The architecture, in one picture

```mermaid
flowchart TB
    subgraph DOC["Document state: saved, undoable, per body"]
        F["Distance field<br/>f32 per voxel, band of 3"]
        M["Mask<br/>u8"]
        SL["Filament slot<br/>u8"]
        P["Paints  NEW<br/>a table of recipes a document;<br/>the slot names one"]
    end

    subgraph DER["Derived: never saved, rebuilt lazily"]
        CP["Form pyramid  NEW<br/>the same solid at 2x, 4x, 8x ..."]
        SIG["Signals  NEW<br/>cavity, occlusion, form normal"]
    end

    subgraph ENG["Brush engine  REFACTORED"]
        ST["Stroke"] --> PL["Stamp plan"]
        PL --> W["Weight =<br/>falloff x alpha x pattern x gates x mask"]
        W --> OP["Operator"]
    end

    subgraph VIEW["Viewport"]
        MESH["Surface nets per brick"]
        GPU["Pool: position, normal,<br/>attributes A and B"]
        SH["Shader: matcap, paint view,<br/>cavity, wash preview"]
    end

    subgraph OUT["Export  EXTENDED"]
        WELD["Weld + validate"]
        DEC["Decimate  NEW<br/>field verified"]
        UV["Unwrap  NEW"]
        BAKE["Bake  NEW"]
        WR["STL, OBJ, 3MF,<br/>GLB, PLY, PNG"]
    end

    F --> CP --> SIG
    F --> SIG
    SIG --> W
    M --> W
    OP --> F
    OP --> M
    OP --> SL
    OP --> P
    F --> MESH
    P --> MESH
    SIG --> MESH
    MESH --> GPU --> SH
    F --> WELD --> DEC --> UV --> BAKE --> WR
    DEC --> WR
    F -. "oracle" .-> DEC
    F -. "oracle" .-> BAKE
    P --> BAKE
    SIG --> UV
```

The crate boundary does not move. Everything above except `VIEW` lives in
`hani-core`, which stays free of UI, windowing and GPU dependencies.

---

## 5. Shared groundwork (milestone S0)

Three pieces that every later milestone stands on. None changes what the
application does; all are proven by equivalence or measurement before anything
is built on them.

### 5.1 `SparseField<T>`

`mask.rs` (2,075 lines) and `colour.rs` (985 lines) are the same sparse map
written twice by hand: absent means default, a `Uniform` tile costs no heap, a
dense brick is `32³ x size_of::<T>()`. The first draft of painting would have
made a third and a fourth copy. The recipe design of section 8.2 needs
neither, so this is not built until something needs a new field.

A generic `SparseField<T: Pod>` is written **for the new fields only**. The
existing two are left exactly as they are (D6); folding them in is a refactor
to offer upstream, not one to carry on a fork.

### 5.2 The form pyramid

**Built 2026-11-22, and not as first drawn.** This section originally
described a pyramid of *coverage*: one byte a cell holding the fraction of it
that is solid. That was worked through before any of it was written and
dropped, for a defect on the simplest input there is. On a flat face the solid
fraction is a ramp across one cell, and a trilinear read of that ramp at the
face is not one half: it swings 0.0625 either side as the face moves across
the lattice, which is 0.125 of occlusion against about 0.5 for a real crease.
A wash painted from it would have drawn the voxel grid on every incline.

What is built instead, in `pyramid.rs`: **each level is a complete distance
field of the same solid at twice the voxel size of the one below.** The
distance to a plane is linear and trilinear interpolation reproduces a linear
function exactly, so a flat face reads zero at every level whatever its phase.

The distance band is 3 voxels deep (`brick.rs:30`), so the field alone cannot
answer any question at a scale wider than that. The cavity mask already hits
this wall: it reads curvature from a 7 point Laplacian (`generate.rs:29`),
which sees crevices a voxel or two wide and nothing broader. Level `k` of the
pyramid has its own 3 voxel band, which reaches `3 * 2^k` voxels of the
original.

- **A level is made** by taking each coarse voxel as the tent weighted mean of
  the 27 fine voxels round it (centred, so every level shares the document's
  lattice origin; exact on a plane; a low pass, so a groove narrower than the
  level is bridged instead of aliased). `redistance` then rebuilds the band
  outward, and the voxels the mean got exactly right are put back afterwards.
- **Solid interior stays one value per brick** and empty space stays absent,
  as in the field.

Three things are read from it:

| Signal | Definition | Customer |
|---|---|---|
| Relief at level `k` | The level's distance at a point on the fine surface: negative in a recess the level bridges, positive on a protrusion, zero on a flat | Washes, zenithal, seam placement |
| Form normal at level `k` | The level's gradient | Volume tools (section 9) |
| Base surface at level `k` | The level's zero set | Detail gain (section 9) |

**Measured, release build, a shared four core container:**

| | |
|---|---|
| Relief on a flat face, worst over four tilts and five phases | 0.020 voxels of the level (the coverage design: 0.125 by construction) |
| A slot 4 voxels wide and 12 deep, read at its floor | 0.0, -0.6, -3.6, -9.6 mm at levels of 2, 4, 8 and 16 voxels |
| Memory, six levels | **36% of the field** (the estimate here was 8%, for bytes; these are `f32`) |
| Build, 1,154 brick ball | 1.7 s |

The memory figure is four times the estimate and is recorded in the module with
the two ways down from it: store a built level as one byte a voxel, or drop the
first level's storage once the second has been derived from it. Neither is
taken yet.

**Freshness.** The pyramid is derived, never saved and never in an undo entry.
It is rebuilt whole by whoever needs it (entering paint mode, pressing a form
brush, exporting), never in the per-frame path. Rebuilding only what an edit
touched is the obvious next step and is not built.

### 5.3 The fine cavity signal

**Built 2026-11-22**, in `signals.rs`. The Laplacian divided by the gradient
length, as `generate.rs` computes it, made available per mesh vertex.

The open question this section used to end on is settled, and by neither of
the two answers it offered. The signal is **computed at mesh time and cached
nowhere**, at the centre of each vertex's lattice cell: the mean of the
stencil over the cell's eight corners, which comes out as a compact form over
the 4x4x4 block round the cell. Nearly all of that block is in the apron the
mesher has already gathered. Where it overhangs, by one voxel on the cells
along a brick's faces, the missing samples are read from the volume. Both
bricks either side of a seam therefore evaluate one expression over the same
32 stored values, and a test holds them to the same byte.

It costs 32 reads a vertex, so it is **off unless asked for**:
`Document::mesh_dirty_with_cavity` sits beside `mesh_dirty` and a mesh made
without it carries an empty run that every reader takes as flat.

One byte, 128 for flat, on a square root curve so that the nearly flat part of
the range, which is most of a real surface, gets most of the levels.

Brushes will evaluate the same measurement per voxel from the stamp snapshot,
which is already grown by one voxel for this purpose (`region.rs:12`). That
arrives with the first brush that gates on it.

### 5.4 The first visible payoff: crease shading

**Built 2026-11-22.** A view toggle, *show creases*, that darkens creases and
lifts edges, the way ZBrush's cavity matcaps and Blender's viewport cavity do.
It is a view, like the mask tint: it changes nothing a stroke does, no voxel,
no undo entry, and it does not dirty the document.

- The cavity byte travels in byte 2 of the per-vertex attribute, which was
  free. Byte 3 is still free, and is where the broad relief from the pyramid
  goes when paint mode needs it.
- The setting is a feature size in millimetres (1.0, the finest thing a
  filament printer resolves), so it means the same thing at every voxel size.
- Switching it on or off remeshes every body, because the signal is in the
  mesh. That is the one way it differs from the mask and paint toggles, which
  are a uniform write.
- An offscreen pixel test holds it: creases darker, edges lighter, flats
  unchanged, strength zero byte for byte the picture without it. Six shader
  mutations were run against that test; two survived its first version (the
  sign of the curvature backwards, and the strength ignored) and the test was
  strengthened until both were caught.

### 5.5 The brush seam

The engine of section 6, landed with **no new behaviour**: the six stamping
kinds implemented a second time in `brush/engine.rs` and pinned bit for bit
against the untouched original, in the idiom `Skipping::On` against
`Skipping::Off` already uses (`brush.rs:1221-1225`). A ratio benchmark,
`benches/engine.rs`, is the second gate: the engine may not be slower than the
brush it stands beside.

**Amended 2026-11-22, when this was built.** The first draft of this section
said the existing kinds would be *routed through* the new pipeline. They are
not, and that is deliberate. `brush.rs` is left exactly as upstream wrote it,
apart from one line declaring the child module, and the old stamp path is the
**live oracle** the new one is compared against. Two things follow. Upstream
changes to `brush.rs` merge without conflict (D6). And when upstream changes
what a brush does, the equivalence test fails and names the brush, which is the
moment to bring the engine back into step on purpose. The application keeps
calling `Brush` for the classic brushes; new operators, gates and tips exist
only in the engine. Move and Paint have no engine form: Move is a gesture, and
Paint writes another channel that arrives with S2.

**Amended 2026-12-15: the engine is gone (issue 428).** The compound brush of
section 16 took its place, and nothing outside its own tests and its
benchmark called `brush/engine.rs` after that. Both are deleted, and the
crease's depth (`CREASE_DEPTH`) now lives in `brush/compound.rs`. The live
oracle is the same one: `Brush`, which the application still calls for a
classic brush, and `one_action_is_the_classic_brush_of_that_name` holds the
compound of each one action to it, to the bit. See section 16.

---

## 6. The brush engine (S0 seam, S3 surface)

### 6.1 The shape

Today a brush is an enum variant. In ZBrush a brush is a *composition*, and the
composition is the flexibility. The same split, in this engine's terms:

```mermaid
flowchart LR
    IN["Pointer sample<br/>position, pressure,<br/>tilt, time"]
    subgraph STR["Stroke: where stamps land"]
        direction TB
        S1["Spaced (today)"]
        S2["Drag rect"]
        S3["Anchored gesture (Move)"]
        S4["Spray, lazy, curve"]
    end
    SYM["Symmetry<br/>(unchanged)"]
    DYN["Dynamics<br/>pressure, tilt, speed,<br/>distance, random<br/>to radius, strength,<br/>rotation, load"]
    PLAN["Stamp plan<br/>frame, boxes, constants<br/>resolved ONCE per stamp"]
    subgraph LOOP["Per voxel"]
        direction TB
        TIP["Tip<br/>falloff LUT x alpha image<br/>x pattern"]
        GATE["Gates<br/>cavity, occlusion, facing,<br/>slot, mask"]
        WT["weight in 0..1"]
        OPR["Operator"]
        TIP --> WT
        GATE --> WT
        WT --> OPR
    end
    CH1["Field"]
    CH2["Mask"]
    CH3["Slot"]
    CH4["Paint"]
    IN --> STR
    STR --> SYM
    SYM --> DYN
    DYN --> PLAN
    PLAN --> LOOP
    OPR --> CH1
    OPR --> CH2
    OPR --> CH3
    OPR --> CH4
```

```rust
/// A brush as data. Serialisable, user-saveable, composed of orthogonal parts.
pub struct BrushDef {
    pub stroke: StrokeMode,   // how stamps are placed along the gesture
    pub tip: Tip,             // falloff curve, optional alpha image, pattern
    pub op: Operator,         // what one weighted voxel does, and to which channel
    pub dynamics: Dynamics,   // input to parameter curves, resolved per stamp
    pub gates: Gates,         // geometry and channel conditions on the weight
    pub scale: FormScale,     // Detail, or Form { sigma_mm }: see section 9
}
```

The existing `Brush` struct stays as it is and converts into a `BrushDef`. The
application, the benchmarks and every test in the 5,568 line `brush.rs` keep
calling what they call today. (As built, the `BrushDef` of `brush/engine.rs`
was replaced by the compound brush of section 16 and deleted in issue 428;
`Actions::of` is what a classic kind converts into now.)

### 6.2 The rules new operators must obey

These are `brush.rs`'s own, restated because every new operator is a chance to
break them:

1. **The weight stays in 0..=1** (`pattern.rs:12`). Gates and alphas multiply; nothing adds.
2. **A field operator either blends toward a legal distance or warps where the
   field is read from.** Nothing multiplies a difference from a local average
   inside a stamp loop.
3. **One stamp moves the surface at most one voxel** (`brush.rs:89`).
4. **Read reach is declared**, because a read outside the snapshot clamps
   silently instead of failing (`brush.rs:44-55`).
5. **Dispatch happens once per stamp, not per voxel.** The operator is a
   generic parameter of the inner loop, so the loop monomorphises exactly as
   the match arms do now.

### 6.3 What gets added, in order of value

| Part | Addition | Notes |
|---|---|---|
| Gates | Cavity range, occlusion range, facing, slot filter | Built in S0 with the signals; the paint brushes of S2 are the first customers |
| Operator | Paint operators (section 8) | S2 |
| Operator | Crease (pinch plus inverted draw in one warp) | **Built** (S3.1). Scrape and Fill were listed here too and are not needed: upstream's Clay blends toward a plane held just off the surface and keeps only the half that adds, and inverted it is a plane just under the surface keeping only the half that removes. That is a fill and a scrape already |
| Tip | Alpha image: a greyscale stamp, bilinear sampled in the stamp frame | The image type and its reading are **built** (S3.2), decoded in `hani-app` and handed to core as heights. As a tip on ordinary strokes it is not wired yet |
| Stroke | Drag rect: one stamp placed at the press, sized and turned by the drag | **Built** (S3.2), as a gesture |
| Operator | Displace: draw whose depth is the alpha's value | **Built** (S3.2), inside the gesture and not as a kernel: a kernel is held to one voxel a stamp |
| Dynamics | Curves from pressure, tilt, speed and stroke distance to radius, strength, rotation | Pressure to radius **built** (S3.1), as one share. Pressure to strength and tilt to lean were upstream's already. The rest follows the alpha, which is what rotation is for |
| Stroke | Lazy (stabilised), spray (jittered), curve (along a drawn spline) | Lazy **built** (S3.1). A row of stamps along the stroke **built** (S3.4) |
| Operator | Gesture warps on the `MoveStroke` machinery: twist, elastic grab (regularised Kelvinlets) | Volume preserving by construction |
| Operator | Layer: draw capped at a fixed height above the stroke's starting surface | Needs a stroke long locked region; memory to be measured first |
| Presets | One flat `key = value` file per brush under the config directory | **Built** (S3.3), as one file with a line a brush. The format `palette.rs` and `printer.rs` already use |

The digit keys keep meaning the classic brushes in the order they have always
had (`brush.rs:344`, "Appended and never reordered").

#### Built, 2026-11-23 (S3.4): the stamp, along the stroke

With the stamp up, *Along the stroke* turns one stamp sized by the drag
into a row of them at the brush's size: rivets down a seam, stitches,
scales, the links of a chain. A slider sets how far apart, from half a
stamp's width (overlapping, a rope) to four.

This is the "alpha as a tip on ordinary strokes" of the table above, done
the other way round. An image multiplied into a brush that stamps every
quarter radius is a smear of that image. What a row of rivets wants is the
image whole, at intervals, facing the way the row runs, and the stamp
gesture already presses an image whole. So a row is that gesture, begun
and ended once for each stamp, and the core did not change.

- **A stamp is laid a step behind the pointer**, because until the pointer
  has gone a step on there is no telling which way the stamp should face.
  The first is at the press, and a press with no drag lays nothing.
- **Where a step ends is looked for on the screen and not in space.** The
  straight line from one stamp toward the pointer cuts under a curved
  surface: by 3 mm for a 12 mm step on the starting ball. The first
  version stepped along that line and dropped the point back onto the
  surface down the field's gradient, and a test of a long step found that
  it cannot: three voxels under the surface the field is flat and has no
  gradient to follow. What is always on the surface is whatever is under a
  pixel. So the next stamp's place is the point under the line the pointer
  drew, from the last stamp's pixel to where the pointer is now, that is
  one step from the last stamp, found by halving. On the test's ball the
  second stamp of a 12 mm step lands 12.15 mm round it where 12.08 is
  exact, and is as tall as the first.
- **A row is a stroke**: it can be led by the lazy brush, it mirrors, it
  engraves when inverted, and it is one undo.
- A preset holds the spacing (`along:1.5`), and *Rivet row* is one of the
  starting five.

Tested by cutting a profile through the model along the drag and counting
the bumps: as many as the drag is steps long, a step apart, the brush's
size, and for a bar (which is longer one way than the other) the same
length along a row dragged up the view as along one dragged across it.

#### Mended, 2026-12-05 (issue 279): a row that keeps up

The maintainer, of *Rivet row*: "The stitch repeat brush is pretty quick
but the bolt/boss repeat brush is slow and nothing is shown for several
seconds." Two faults, each measured first (`what_a_row_of_stamps_costs`;
the tables are in `docs/PERFORMANCE.md`):

- **A stamp was laid and not drawn.** The moves of the pointer that arrive
  between two frames are handled together and meshed once, by the last of
  them. A row asked for the remesh only at a move that laid a stamp, and
  the remesh passes over every move but the last, so a stamp laid by any
  other move waited, changed and not drawn, for a later stamp laid by the
  last move of a frame. With three moves to a frame 18 frames of 32 left a
  stamp unmeshed; with twenty-four, a row of 21 stamps meshed none while
  the button was down. Every test of a row drove one move to a frame,
  where every move is the last. Now whichever move lays a stamp, the last
  move of the frame meshes it.
- **Every brick of a stamp's box was made dense and visited**, and 94 to
  97 in a hundred of them came out as they went in: 10 to 21 ms a stamp
  for a brush 16 voxels in radius, 210 to 300 ms for one at the largest a
  stamp may be. The core's stamp (`hani_core::brush::stamp`) now passes
  over a brick under no stamp, or deeper than the stamp reaches, or
  holding one value with nothing else in reach of a read; within a brick
  it visits, over the voxels under no stamp; and with no mirror it copies
  what the stamp can reach and not the whole box. The same field and the
  same undo entry, to the bit.

And **what a frame has no time for waits for the next**
(`app/rows.rs`). One move of the pointer can owe many stamps. A move is
kept and laid from, in order, while the frame has time (8 ms of stamps;
a frame lays at least one); the rest is laid from in the frames after,
each drawn, before any later move is. A stroke let go with stamps owed
ends when the last is laid, one undo entry as ever, and anything that is
not the frame or the pointer (an undo, a save, a key, another press)
first has everything owed laid. Nothing owed is dropped, and the row is
the row it was: each move is kept with the camera it was made under, and
its stamps are placed on the surface the stamps before them left.

Held by: each stamp meshed in the frame it is laid in, at 1, 3, 8 and 24
moves a frame; a long fast move laid one stamp a frame over the frames
after it, the release waiting, the field to the bit the field of the
same move laid at once (see "to the bit" under what is not done), and
one undo; an undo, a press and a number set
each finishing the row first; twelve rows laid with all the time there
is and with none, each to the bit the field the loop of `fb60a0f`
leaves; and in the core, a press that passes over bricks against one
that visits them all, on fixtures and as a property. Twelve rows and two
single stamps hashed at `fb60a0f` and after: the same fourteen numbers.

**What the review of pull request 289 found** (the same day, a second
commit):

- **With Dynamic on, a row's tail was laid with a resized brush.** The
  remesh asked whether a stroke was under way of the button, which is up
  while a row let go is still being laid, so the first frame after the
  release measured the document and Dynamic resized the brush under the
  stamps still owed: a row of eight laid at once was seven laid over
  frames. A row with stamps owed is now a stroke under way to that
  question (`Hani::stroke_under_way`); the brush is resized when the last
  stamp is laid, as after any stroke.
- **A press with its top along its normal had skewed axes** (the core,
  `Frame::of`): what was left of `up` across the surface was rounding,
  and made a unit it pointed anywhere. `fb60a0f` has the same axes and
  visits every voxel, so there it is only a stamp turned at random; what
  passes over what a stamp cannot reach takes the axes for square, and
  wrote another field. Not a press the application makes. Under a
  thousandth of its length across the surface, `up` now points any way
  across it, as none does, and a contract holds the axes square.
- **Nine mends no test held** each have one that fails with the mend out:
  a move laid from the view it was made in, the puck's button, the crash
  net, the replay, a press made on a frame, the most moves kept owed, and
  in the core a read past a copy's rim, the narrow copy's cover, and the
  depth a brick is under a stamp to. The replay's test found a fault of
  its own: what was owed at a replay's end was laid all at once after the
  last frame of its table. A replay now goes on a frame at a time until
  nothing is owed.

Not done:

- The thirteen picks a stamp are as they were (0.1 to 0.4 ms a frame, not
  a cause).
- A stamp at the largest it may be (62 voxels in radius) is still 38 to
  45 ms a frame on a body of 4610 dense bricks, and 100 to 117 ms for the
  first of a row: the copy of the field, and the two million voxels
  under it. With a mirror the copies are still of the whole boxes.
- A press or a key while stamps are owed lays them all at once: about
  half a second on the ball in the dev profile (the reviewer's figure).
- **To the bit, where the body stays in the bricks it was in.** A row
  laid over frames and the same row laid at once differ by up to 0.00018
  of a voxel where a stamp puts the body into a brick it was not in
  (7,219 voxels in the reviewer's fixture): the pick is clipped to a box
  kept only at the remesh, on `main` too, and a row laid over frames is
  remeshed between its stamps.
- A finger, and a Windows pen in Ink mode, have everything owed laid at
  every move, and so does every key pressed, repeats among them: only
  the mouse's move, release and modifiers let a row wait.
- A mirrored stamp across the plane it faces along is pressed on one side
  only, and where the two faces look at each other from further apart
  than a stamp's box, the far one is written with the rim of the near
  one's copy. On `main` to the bit, and kept so here.
- A right press, or a body added, with a stroke's button down leaves the
  stroke open with no undo entry: on `main`, for Draw as for a row.
- Not seen on a screen.

#### Mended, 2026-12-05 (issues 275 and 265): a picture each, and no stamp in Paint

The maintainer, on 2026-12-04: "a bitmap picked for a sculpt brush is kept
for a paint brush. They should be separate". And issue 265, read from the
code on 2026-11-30 and not seen: in Paint, a stroke with Stamp on would
sculpt the model.

**What was wrong**, traced and then driven by the application's messages
on `e3a8520` before anything was changed:

- There was one picture in hand for the whole application, one toggle for
  laying it across the tip and one for Stamp, whichever workspace was
  open. Paint's STROKE section showed *Stamp* and, under it, the picker
  with Sculpt's picture lit. A picture picked there was Sculpt's after.
- **No paint tool has a use for any of it.** Every touch of the paint
  brush is reached through `Hani::sculpt_to`, which asked whether Stamp
  was on before it asked which brush was in hand. With Stamp on in Paint,
  a drag under each of the eight touches (Loaded, Wash, Contrast,
  Drybrush, Sponge, Fill, Airbrush, Decal) changed the field and laid no
  paint. None of them reads the picture or the tip toggle otherwise: a
  decal's picture is its own.
- The rail turns Stamp off on the way into Paint (the paint brush is
  taken up as a classic brush is), so Stamp was on in Paint when it was
  turned on there, or when the rail had nothing to take up.

**What is whose now** (`app/picture_in_hand.rs`):

- **The picture in hand, its name, and whether it is across the tip** are
  held once for the brushes that shape the model and once for the ones
  that paint it. Sculpt, Transform and Print are the one (Transform's
  palette is Sculpt's, and Print shows none of this); Paint is the other.
  Each starts as the application does: the rivet, and not across the tip.
- **Whatever picks a picture picks it for the workspace that is open**:
  the picker, a brush kept with one (`stamp:<name>`, `tip:<name>`), a
  file taken in. A file is asked for through a dialog, and the window may
  be in the other workspace by the time it is read: it goes to the one
  that asked.
- **A change of workspace changes neither's picture and neither's tip.**
  (Since 2026-12-10 the picture and the tip are a part of the whole
  brush each bench keeps: "Mended, 2026-12-10" below.)
  What is in hand is kept before the rail takes its tool up, and after it
  has, changed over where the workspace opened has brushes of the other
  kind and put back as it was where it has the same. The rail's way back
  to Sculpt takes a brush of the palette up again, which sets the picture
  and the tip as that brush has them, and on the way out it asks which of
  the palette's brushes is in hand, of the picture in hand among the
  rest. With the order turned round, to see what the tests held, the star
  picked in Sculpt came back the rivet, and a tip turned on came back
  off.
- **By every way back.** The first version (`06c08bd`) changed over only
  between the two kinds, and the review of pull request 295 found the
  tip still lost from Paint to Print, or to Transform, and then to
  Sculpt: the paint brush is still in hand under Print's cut, so the rail
  takes the palette's brush up on the change from Print to Sculpt, which
  is within one kind. Hence "put back as it was" above. Tested straight,
  by Print, by Transform, by both in either order, and with a part in
  hand in Transform, which the rail takes up on the way in.
- **Stamp is the shaping brushes'.** Paint's STROKE does not offer it (it
  has *Lazy* and *Size from pressure*), a message for it there is passed
  over, and no drag in Paint asks about it, whatever it was left at in
  Sculpt. The status line's prompt for a stamp is not shown in Paint.
- **Paint is held to its tools**, as Transform and Print are
  (`Hani::keep_to_the_mode`): painting, the mask and measuring. Stamp
  was one way a drag in Paint sculpted and the mask was another. Paint
  remembers the mask as its tool; come back to with the mask up, the
  brush under it was Sculpt's, and the mask put down left that brush in
  hand in Paint. By the messages on `e3a8520`: *Rivets*; Paint; Mask;
  Sculpt; Paint; Mask; the rail's Brush lit in Paint, and a drag changed
  the field and laid no paint. Now whatever leaves a tool in hand that is
  not Paint's, the paint brush is taken up, and Sculpt finds *Rivets*
  again. **Shift over the paint brush still smooths the model**, in Paint
  as anywhere (`Hani::effective_brush`): that is meant, is the one drag
  in Paint that changes the field, and has a test of its own.
- **Lazy, size from pressure and the falloff** are the one setting in
  every workspace, as they were. (Each brush's own since 2026-12-10:
  "Mended, 2026-12-10" below.)
- **A row with stamps owed** reads the picture as each stamp is laid. A
  change of workspace, or another picture picked, is a message, and every
  message but the frame and the pointer has everything owed laid first
  (`app/rows.rs`): the row is whole, from the picture it was begun with.

Nothing of this was kept in a file between runs and nothing is now: no
new setting, so no new control. A brush's own picture is in the brush's
file, as before.

Held by tests through the messages and the pointer
(`app/picture_in_hand/tests.rs`), each run with its mend out and
failing: a picture picked in either workspace against the other's, by
name and by what it is; a picture picked over a kept brush's, and the
tip toggle with the stroke it makes, after a visit to Paint by every way
back; Transform and Print with Sculpt's; a kept brush chosen in each; a
file read in the workspace that did not ask; Stamp's message in Paint; a
drag under each of the eight touches with Stamp on; the mask put down in
Paint; a drag in Paint after each of Sculpt's five tools was left in
hand, with Stamp on and off, come into straight and by the mask, with
the mask up and down (forty walks: the field's every bit is as it was);
and a change of workspace with stamps owed.

Not done:

- **The rail does not bring back the brush that was in hand.** (Mended
  on 2026-12-10, issue 296: "Mended, 2026-12-10" below.) It brings
  back the brush of the palette that was last lit on some way out of
  Sculpt, or Draw if none ever was, and then the picture and the tip are
  put back over it. So a stamp with the star picked for it (which is no
  brush of the palette) comes back from Paint as Draw with Stamp off and
  the star in hand; and, the reviewer's: *Rivets*; Paint; Sculpt; then
  Clay with a tip turned on and the scale picked; Paint; Sculpt gives
  "RIVETS, CHANGED", a brush of Draw's kind with the scale across its tip
  and Stamp off, and Clay is lost. Amounts of its own, one layer, dabs
  and the lead go the same way (read from the code). All of it so on
  `e3a8520`, but the tip. A line for a ticket.
- **The other way round, the paint brush can be left in hand in
  Sculpt** (mended on 2026-12-10, issue 298, below), by the messages here: Sculpt left with the mask up; Paint;
  Sculpt, where the mask is up over the paint brush; the mask put down,
  and the rail's Paint is lit in Sculpt and a drag lays paint (the field
  as it was). Not mended: Sculpt is not held to its tools, and holding it
  would refuse the paint brush taken up by its message outside Paint,
  which the tests do in twenty-two files (counted with `grep`). A line
  for a ticket.
- Paint's own picture has no control in Paint, since no paint tool takes
  one: it is what a paint brush with a picture across its tip would use.
- Not seen on a screen. To look for: STROKE in Paint with no *Stamp* and
  no gap where it was; Draw with a picture of your choosing across its
  tip still so, with that picture lit, after a visit to Paint and back by
  Print; *Scales* still *Scales* after one; and *Rivets* in Sculpt, then
  Paint, the mask, Sculpt, Paint, the mask put down: the paint brush in
  hand, and a drag laying paint.

#### Mended, 2026-12-10 (issues 296, 298 and 266)

Found in the review of pull request 295, by its reviewer's probes:
*Rivets*; Paint; Sculpt; then Clay with the scale across its tip; Paint;
Sculpt gave "RIVETS, CHANGED" and Clay was lost; and a kept stamp with
the star picked over it came back from Paint as Draw with Stamp off. The
maintainer: "A workspace has the brush it was left with: kind, size,
strength, Stamp, the picture and tip, whatever had been changed on it."
Asked on 2026-12-10 whether Transform and Print keep a brush of their
own, the maintainer said "Share Sculpt's".

**The cause.** Nothing kept the brush. On the way out of Sculpt the rail
noted which brush of the palette was lit (`rail_last_brush`, a place on
the palette), and on the way back its Brush took that place up again,
from the palette: whatever had been changed on the brush, and any brush
that was no brush of the palette, was gone. Pull request 295 kept the
picture and the tip over that and nothing else. And Sculpt left with the
mask came back to the mask with the paint brush still under it, since
`Rail::Mask` never touches the brush: the mask put down left the paint
brush in hand (298). Revolve was never put away on a change of
workspace (266): its toggle is in Transform alone, and Escape was the
only way out of it elsewhere.

**What is whose now** (`app/brush_in_hand.rs`):

- **Two brushes, one a bench**: the one that shapes the model (Sculpt,
  Transform and Print) and the one that paints it (Paint). The one not
  open is kept whole (`Held`): its kind, size, own strength and falloff,
  the amounts of its own, the round cross-section and the plateau,
  building up, the dabs, the lead and the size from pressure, Stamp with
  its height and spacing, the picture and whether it is across the tip
  (pull request 295's set, now a part of this one), and which kept brush
  it was taken up as. A brush that comes back changed still says "Clay,
  changed", and Save, Save as new and Revert mean what they meant.
- **The lead, the size from pressure and the falloff are each brush's
  own.** They were one setting in every workspace, as pull request 295
  had them; a brush file keeps them, so they are a part of the brush, and
  Paint's brush has its own. Paint's, the first time Paint is opened, is
  the shaping brush made the paint brush, as `BrushKindChanged(Paint)`
  made it on main: the shaping brush's size, falloff, lead, size from
  pressure and stamp height and spacing, at the paint brush's strength,
  with what is the paint brush's alone put away. (The first round made
  it the application's brush, 3 mm; the review found it, and it is put
  back.)
- **Not the brush's**: the pattern, which multiplies every brush's
  weight; the strength each kind was last used at; and a part in hand,
  which is the workspace's. Transform keeps its own for Place, and Sculpt
  now keeps its own, a shape baked in. A brush of the palette taken up in
  Transform or Print is the shaping bench's, and its part goes to Sculpt
  with it.
- **The order of a change of workspace.** A stroke open is ended, as
  letting go ends it. The brush in hand is read before anything else of
  the change touches it. What was being added, measuring and Revolve are
  put away. The bench entered has its brush back, then the rail takes up
  the tool the workspace was left with over it, then the brush is taken
  back once more over whatever the tool's way in did to it, with Sculpt's
  part. So the mask put down in Sculpt after Paint leaves Sculpt's brush,
  and a drag sculpts. Sculpt is not held to its tools.
- **The rail's Brush, after Move or Paint**, takes up the brush that was
  in hand when the rail left it, whole, with its part, and no longer a
  place on the palette.
- **A part is over the brush and does not change it** (the second round,
  after the review). A part taken up puts away what of the brush would
  shape round it (`StudioState::put_away`): the review's probe, *Rivets*;
  Transform; Place; the gizmo; Sculpt, brought Rivets back as Draw with
  Stamp off, Crease without its amounts, and Clay without its tip. And
  Transform left with Place in hand came back with Stamp on under the
  part, a part and a stamp in hand at once. Now the brush in hand when a
  part is taken up is held under it (`StudioState::under_part`), in
  `Hani::add_changed`, which every part taken up goes through: Transform's
  Place and a shape of Sculpt's alike, so it is one mechanism for both.
  The part put away gives it back as it was; the workspace left keeps
  the brush under the part; a brush taken back with a part in hand goes
  under it. The size is the hand's (a cable's thickness is the brush's
  size), and so is the kept brush it says it is; what else is changed
  with a part in hand goes with the part. The stamp taken up, or amounts
  of the brush's own, put the part away first and are taken up on the
  brush under it. A part put away by a tool of the paint brush's kind, a
  brush of the palette or a swap of the two brushes is put away as on
  main, since the brush is changed then. Not mended by the hold: the
  part's own setup (separate, blend, lift and the rest, one `AddState`)
  is still one between Sculpt's part and Transform's.

- **The model made another size while a brush is kept.** A brush's size
  is in millimetres. The working size changed scales the brush in hand
  with the model, and a mesh taken in sets it to a twentieth of the mesh;
  the brushes kept, the other bench's and the one the rail keeps under
  Move, are scaled and set the same way (`Hani::sizes_kept`). A file
  opened sets the brush in hand from the file, as before, and leaves the
  kept ones, which are held to what the file's lattice allows when taken
  back.

Nothing of this is kept in a file: a restart begins with the
application's brush in both, so there is no new setting and no new
control. Said in Help (`docs/help/getting-around.md`).

Held by tests through the messages and the pointer
(`app/brush_in_hand/tests.rs`), each comparing the whole brush: the two
probes of the review of pull request 295 (Clay with the scale across its
tip; a kept stamp with the star picked over it); every change a brush
can have, back from Paint, Transform and Print, with Paint's own changed
the other way; the mask put down in Sculpt after Paint; each of Sculpt's
tools left in hand, and a part, and the paint brush over a part; a brush
taken up in Transform; a stroke open on the way out, in Sculpt and in
Paint; a kept brush forgotten, restored or saved over while away; a new
sculpt and a file opened while away, a file with a finer lattice, the
working size changed and a mesh taken in; the strength a kind was last
used at; Revolve; and a property test that walks any of the four
workspaces with any change of the brush between, and holds each bench to
the brush it was left with as the application's own `Held` reads it and
as the test reads it field by field (its seeds are committed). The
second round added: the review's Place road (Rivets, Crease and Clay
with the tip, the whole brush and its name); Sculpt finding the brush
under Transform's part; Transform left with Place in hand; the stamp
taken up over a part; the round, the stamp's height and the strength
under the mask each by the road it could be lost on; Paint's first
brush, and a mesh taken in before Paint is first opened; and in the
property test a step for every field of `Held`, a part put down, and
after every step the assertion that a part and a stamp are never in
hand at once.

Each mend was taken out by hand and the tests run again. In the first
round each took at least one test down, but the review found two that
did not, the round and the stamp's height, because no test changed
them, and the strength fell to the property test alone; with the second
round's tests each of the three takes down the named test and the
property test, and the round the stamp over a part as well. The first
round's took down: the brush taken back before the rail (the strength
a kind was last used at, lost to the palette's first brush); taken back
after it (three, the property test among them); the change-over between
the benches (twenty-four); Revolve; the open stroke (both); Sculpt's part
(two); the part that follows a brush taken up in Transform (two); the
rail's kept brush whole (three); the size held to the lattice (the file
with the finer lattice); no part under the paint brush (two); the falloff
and the lead (four); the kept brush it was taken up as (six); the
picture and the tip (twelve); Stamp (two); the strength (the property
test); and the kept sizes scaled on a resize and set on an import (one
each). The second round's: the brush held under a part (the Place road,
Sculpt under Transform's part and the property test);
given back (the Place road, Transform left with Place and the property
test); a brush taken back going under the part (Transform
left with Place and the property test); the brush under
kept on the way out (Sculpt under Transform's part, a picture test and
the property test); the stamp and amounts giving the brush back first
(the stamp over a part); Paint's first brush made from the shaping
brush (four, the property test among them).

Not done:

- Not seen on a screen. The checks are on issue 299.
- macOS and Windows were not run (CI runs Linux on a pull request).

#### Built, 2026-11-23 (S3.3): presets

*Superseded the same day by the palette of section 16 (stage B3): the
five starting presets became brushes that come with the application, the
one file became a file a brush, and Crease became a brush like the rest.
What follows is what was built first.*

`hani-app/src/app/presets.rs`, and a PRESETS block above the STUDIO one:
a button for each brush kept, a small one beside it that forgets it, and a
box to name the brush in hand and keep it.

A brush here is a dozen settings in two places: the classic brush's (which
brush, how big, how hard, which falloff) and the studio block's (an
operator or the stamp, the lazy stroke, size from pressure). A preset is
all of them at once. A machine with no file starts with five, which are
there to show what the studio block is for: *Fine crease*, *Long line*,
*Rivets*, *Rivet row* and *Clay build*.

**The file** is `brushes.conf` in the config directory:

```text
Fine crease = brush:Draw, size:1.5, strength:0.3, falloff:Smooth, studio:Crease, lazy:12
Rivets = brush:Draw, size:3, strength:0.15, falloff:Smooth, stamp:Rivet, height:0.35
```

Those are two of the starting five as the application writes them. A line
written by hand may leave out whatever it does not care about.

One file with a line a brush, where the table above said a file a brush:
a line is a brush already, and one file is one thing to copy to another
machine. It is the user's to edit, so it is read forgivingly. A setting
that makes no sense is left at its default and the rest of the line kept,
a number out of range is brought into it, and a name is made one the file
can hold (no `=`, no `#`, no line ends) by dropping what it cannot.

**Taking a preset goes through the doors the panel's own controls use**,
and the one that mattered is strength. Each brush remembers its own, and
with the mask tool up the strength in hand is the mask's. A preset taken
then puts its strength in the brush's own slot, where it waits until the
mask is put down, and a preset kept then keeps the brush's and not the
mask's.

**What a preset does not hold:** a stamp picture read from a file (the
preset says "the stamp, with the picture in hand"), a surface pattern, and
the paint brush's touch, which belongs to the paint rack.

#### Built, 2026-11-23 (S3.2): the stamp

`hani-core/src/brush/alpha.rs` and `brush/stamp.rs`. A *Stamp* button in
the STUDIO block. With it up, a drag on the model presses one image into the
surface: press where it goes, drag to size it and to turn it, let go. The
top of the image points along the drag. Inverted, it engraves. Six images
come with it (dome, rivet, bolt, scale, star, bar) and any PNG or JPEG can
be one, its brightness read as height, sixteen bits of it where the file has
them.

```mermaid
flowchart LR
    P["Press: the point and<br/>the surface normal are fixed"] --> D["Each move of the drag:<br/>size and turn from the pointer,<br/>measured in the surface's plane"]
    D --> C{"Does the copy of the<br/>field still cover it?"}
    C -->|no| L["Put the field back.<br/>Copy a larger box"]
    C -->|yes| W
    L --> W["Rewrite the whole box from the copy:<br/>new(p) = copy(p - n * height * image * near)"]
    W --> D
    W --> R["Release: one undo entry"]
```

**It is a gesture and not a stroke**, on the terms upstream's Move sets out.
A stroke's stamps each move the surface by no more than a voxel because they
overlap and compound. A rivet is one image as tall as it is, so every event
of the drag is worked out from the surface as it was at the press, and a
stamp dragged out and back in is the stamp it ended as, to the bit.

**Only the near side moves.** The plain warp shifts the whole column under a
texel, all the way through the model: a rivet on a breastplate would dent
the inside by as much as it raised the outside. So the shift is whole down
to a band under the surface, where it is exact, and then fades to nothing
over twice the stamp's height. A plate's far side is untouched to the bit
when the plate is thicker than that. Thinner, it is not, and cannot be: the
material has to come from somewhere.

**Mirrors** each have their own copy, and where two overlap across the plane
both take the higher stamp at every voxel, so the order they are written in
does not show. A mirror image's `right` is reflected and not recomputed,
because a cross product turns a left hand back into a right and would press
the image the wrong way round on the far side.

**Limits.** A stamp's box is at most 320 voxels a side, which at a quarter
millimetre is a stamp about 25 mm across; larger is refused and the field
put back. The side of a stamp is steeper than the field's gradient is
supposed to be, as after a Move, until the field is redistanced. And the
image is not yet a tip for ordinary strokes: a textured brush is the same
image as one more factor on the weight, and is the next thing here.

#### Built, 2026-11-22 (S3.1): the engine, where a user can reach it

Under the classic brush's own controls, a STUDIO block:

- **Crease.** A groove cut and pinched in one stamp, or inverted a pinched
  ridge. Its kernel is Pinch's warp and Draw's shift, the other way round,
  in one read of the field: 60% of Draw's depth, so a groove is cut over a
  few stamps and can be stopped part way. It has no upstream brush to be held
  to, so it is held to a slow reference written from its definition, a hash
  lookup a sample with no snapshot and no plan, and to the kernel rules: one
  stamp moves the field no more than a voxel, nothing outside the brush
  moves by a bit, nothing under full protection moves.
- **Lazy.** The brush trails the pointer on a lead of up to 80 pixels. Inside
  the lead nothing moves; past it the brush is pulled straight toward the
  pointer and stops a lead short. For panel lines, seams and lettering, and
  it leads the paint brush and the Fill as well as the sculpt brushes.
- **Size from pressure.** One share from 0 to 1: at 1 a pen at half pressure
  is half the brush. A mouse reports full pressure and is not affected.

**A studio operator borrows a classic brush's settings.** Upstream's brushes
are an enum with a digit key each, a remembered strength each and a button
each. An operator added to that enum is a change to upstream's hottest file
and to every `match` on it. So Crease is chosen BESIDE the classic brush: the
radius, strength, falloff and pattern are still the classic brush's, and the
operator replaces only what one weighted voxel does. Choosing any classic
brush puts it away, and shift still smooths. The panel's heading says
CREASE; the tool strip still lights the classic brush, which is the honest
picture of whose settings are in use and is also the part most likely to
want revisiting.

Upstream's files took one field, one message arm, one line in the brush
chooser, and four changed lines in the two strokes.

**Drift.** More operators means more gradient drift. `redistance` is band
restricted and gates on measured drift (`redistance.rs:137`), so S3 measures
running it at stroke end on the touched bricks only, and adopts it if the
budget allows.

---

## 7. Print pipeline (milestone S1)

Two independent features that cross no line in the build spec and could go
upstream as they are.

### 7.1 Decimated export

```mermaid
flowchart LR
    V["Volume"] --> E["export_mesh<br/>weld on cells,<br/>validate"]
    E --> Q["Edge collapse queue<br/>ordered by quadric error"]
    Q --> C{"Candidate<br/>collapse"}
    C --> L["Link condition<br/>keeps it manifold"]
    L --> N["No flipped or<br/>sliver triangle"]
    N --> SB["Slot boundary<br/>stays on its line"]
    SB --> O["FIELD ORACLE<br/>abs(d) / abs(grad d)<br/>at new vertex and<br/>triangle samples<br/>is under tolerance"]
    O -- "all pass" --> A["Accept"]
    O -- "any fails" --> R["Reject,<br/>keep the edge"]
    A --> Q
    R --> Q
    Q -- "queue empty or<br/>target reached" --> VAL["validate again:<br/>the same hard gate"]
    VAL --> REP["Report:<br/>triangles before and after,<br/>max deviation in mm,<br/>verified or estimated,<br/>watertight or refused"]
```

**The control is a tolerance in millimetres, not a percentage.** "No point of
this file is more than 0.02 mm from what you sculpted" is a statement about a
print; "keep 6%" is not. Presets are named for the process: resin, 0.4 mm
nozzle, draft. A target triangle count is the secondary control, for people
exporting to a renderer.

**Why the field makes this better than a mesh tool can do it.** A mesh
decimator has to estimate deviation by accumulating quadrics, because its only
reference is the mesh it is destroying. This engine can simply *ask*: the
distance from a proposed vertex to the true surface is one trilinear sample.
Quadrics order the queue; the field accepts or rejects. Dividing by the
gradient length corrects for brush drift in the same way `generate.rs` already
does.

**The honest limit:** the oracle is only valid inside the band, so a verified
tolerance cannot exceed about 2 voxels. Looser than that, the decimator falls
back to accumulated quadric error and **the report says "estimated" instead of
"verified"**.

**What "feature preserving" means here, concretely:**

- Sharp edges survive because a quadric built from two differently oriented
  plane sets is steep across the edge and flat along it. That is the algorithm,
  not an add-on.
- Flat regions collapse to almost nothing. A cut face goes from one vertex per
  voxel to a handful of triangles.
- **Filament slot boundaries do not move.** A painted boundary is already cut
  exactly by `split_paint_boundaries` (`mesh.rs:255`). Its edges get boundary
  quadrics and its vertices may only collapse along it. A slot is an index:
  a boundary that drifts prints in the wrong filament. (So until pull
  request 485 removed the slot channel, 2026-12-15: a 3MF's slots come from
  the colour paint now, and decimation locks no paint boundary.)
- No collapse may create a degenerate or flipped triangle. The build spec names
  this failure from SindriCAD's history (`BUILD-SPEC.md:177`) and the
  post-decimation `validate` is the gate that proves it did not recur.

**Build or depend.** In house, in `hani-core/src/io/export/decimate.rs`,
**estimated at 800 to 1,200 lines with tests.** The algorithm is thirty years
old and well documented; the two things that make this version worth having
(the field oracle and the slot constraint) are not available in any library's
API. Candidates that exist and are **unverified by this plan**:
`meshopt` (C++ bindings), `meshopt-pure` and `baby_shark` (pure Rust). The
first day of the milestone evaluates one of them as a **dev-dependency used
only as a differential test oracle**, which costs the shipped binary nothing.

**Cost, estimate:** tens of seconds single threaded at eleven million
triangles. It runs in an iced `Task` with progress and cancel, never on the
drawing thread. If measurement says it must be faster, bricks give a natural
parallel pre-pass: decimate each brick's interior with its seam vertices
locked, then run one global pass over what is left.


#### Built, 2026-11-22, and what building it found

`hani-core/src/io/export/decimate.rs`, and a *Detail* choice in the export
panel: **Full** (every triangle, the default, and byte for byte what an export
was), **Fine** (0.01 mm), **Standard** (0.03 mm), **Draft** (0.1 mm).

**Measured**, release build, one thread, a 60 mm ball:

| voxel | full mesh | at 0.01 mm | at 0.03 mm | at 0.1 mm | time |
|---|---|---|---|---|---|
| 0.5 | 135,324 | 24,464 | 8,146 | 2,466 | about 2 s |
| 0.25 | 542,556 | 24,830 | 8,520 | 2,658 | about 7 s |
| 0.125 | 2,170,860 | 26,632 | 9,294 | 2,788 | 30 s |

The result barely depends on the voxel size, which is the claim that the
tolerance belongs to the shape and the print. A cube of 18,252 triangles comes
back as the 12 triangles of a cube, with every corner nearer its true place
than the full mesh has it.

Five things in the design above turned out wrong or incomplete, each found by a
test and each recorded in the module:

1. **The field can judge one direction only.** "The new surface is near the
   sculpt" does not imply "the sculpt is near the new surface", and the
   difference is a corner: the first version took a cube to 12 triangles with
   one corner 0.84 of a voxel out and every check passing. Each collapse is now
   held the other way too, through four witness points per vertex.
2. **The mesher and the field disagree about where the surface is**, by up to
   a third of a voxel (surface nets averages; the field interpolates). Every
   vertex is stood on the field before anything is collapsed, or a tight
   tolerance could collapse nothing.
3. **A triangle has to be sampled densely.** Its middle and the middles of its
   edges are enough when it is a voxel across and not when it is twenty. An
   independent reading found results 16% past the tolerance until triangles
   were sampled every half voxel.
4. **The distance correction for brush drift may only go one way.** Dividing by
   a slope above one flatters the result; two estimates of such a slope
   disagreed by 60% at a kink.
5. **It is not fast.** About 14 microseconds a triangle of input, almost all
   of it item 3: the eleven million triangle case would take two and a half
   minutes. The estimate above said tens of seconds. Parallelising over bricks
   is the next thing to do to it.

Taking the witness check OUT again was also tried, when a cube and two balls
said it had stopped mattering. A cone said otherwise: without it a sharp tip
lost up to 156% of the tolerance.

Every check in the decimator has a test that fails without it: fifteen
mutations were run against the suite, and the suite was extended until all
fifteen were caught. Halving the witnesses to save memory let three of those
checks be deleted unnoticed, which is how the tests' slack came down from a
twentieth to a fiftieth.

**Still to do here:** the export runs on the update thread, as every export
already did, so a large decimation freezes the window for its length. Moving
exports to a task is its own piece of work and is the first thing owed.

### 7.2 Parting with keys

```mermaid
flowchart TD
    A["Arm the Part tool<br/>place a plane: drag a line,<br/>or the plane handle"] --> B["Preview: both sides tinted,<br/>exploded apart in the VIEW only"]
    B --> C["Cross-section on the plane<br/>rasterised at voxel pitch"]
    C --> D["Islands:<br/>connected regions of the section"]
    D --> E["2D distance transform per island<br/>= inscribed radius everywhere"]
    E --> F{"Does a key fit?<br/>radius at least 3 voxels,<br/>wall at least the minimum"}
    F -- "yes" --> G["Auto place at the pole of<br/>inaccessibility; a second key or<br/>a D-profile to stop rotation"]
    F -- "no" --> H["Flag the island by name:<br/>too thin for a key, with its width;<br/>glue only, or use a pin hole"]
    G --> I["Depth check along the normal<br/>in BOTH parts, with wall margin"]
    I --> J["User adjusts: drag, add,<br/>delete, change kind"]
    H --> J
    J --> K["Apply: ONE undo entry"]
    K --> L["A = max(D, plane)<br/>B = max(D, -plane)"]
    L --> M["A = min(A, key)<br/>B = max(B, -(key - clearance))"]
    M --> N["Two bodies in a folder,<br/>loose pieces reported"]
```

**The split.** Both halves, from one plane: `A = max(D, plane)` and
`B = max(D, -plane)`. Exact, closed, and flat faced as a property of the
arithmetic, which is `clip.rs`'s whole argument.

**The keys.** A key is a closed form solid: a tapered cylinder, a D-cut or hex
profile for anti-rotation, a magnet pocket, a pin hole. Closed form distance
functions are 1-Lipschitz, so the brick classification `primitive.rs:14-29`
uses carries over, and no interior brick is promoted dense.

- The peg is a union: `A = min(A, key)`.
- The socket is a subtraction of the **offset** key:
  `B = max(B, -(key - clearance))`. Subtracting a constant from a true distance
  function *is* the exact offset solid, so the clearance is correct everywhere
  including round the chamfer, with no second modelling step.
- Magnet pockets and pin holes subtract from both.

| Key kind | Parts | For |
|---|---|---|
| Peg and socket | Male on A, female on B | The default. Tapered so it prints without support and self-centres |
| D-profile or hex peg | Same | A single key on an island too small for two |
| Pin hole | Hole in both | Pinning with rod or a filament offcut, the miniature painter's habit |
| Magnet pocket | Pocket in both | Swappable parts. Sized by magnet diameter and height |

**Clearance** is per side, in millimetres, and belongs to the printer rather
than the model, so it is stored the way `palette.rs` stores filaments.
Defaults (estimates from common practice, to be tuned): 0.2 mm for filament,
0.08 mm for resin. A later increment generates a **tolerance coupon**: one
printable strip of pegs and sockets at five clearances, so the user measures
their own printer instead of trusting a default.

**What the lattice can and cannot hold.** A surface position is sub-voxel, so
a clearance of 0.4 voxels on a flat or gently curved face is represented
accurately. A sharp edge is not: it rounds at about a voxel. Keys are therefore
chamfered by design, and the tool **refuses a key narrower than 3 voxels**
(the same floor `README.md:365` gives brushes) and names the voxel size that
would allow it.

**New core surface.** One generalisation: `clip` currently takes planes. It
gains a `Cutter` trait (a distance function plus a Lipschitz bound), so a
plane, a convex set of planes and an oriented key are the same classified
`max`. Union with a closed form solid is the mirror image. Both mark dirty by
voxel range grown by one, which is the trap `merge.rs:32-39` documents.

**Memory.** Two outputs while history holds the original is a 2x peak, as for
every split (`split.rs:97`, "The uncomfortable thing"). The existing guard
predicts it and refuses by name.

**The exploded preview is a view, not a transform.** `body.rs` is emphatic
that a body has no transform and that adding one gives away the lattice
property. The preview is a per-body offset uniform in the renderer, in the same
category as the mask tint.

#### Built, 2026-11-22

`hani-core/src/cut/part.rs`, and one gesture: **the cut tool with alt held**.
The same straight drag as a cut, read at the release like ctrl and shift.
Instead of a side going, the active body becomes two bodies named A and B,
with pegs on the first and sockets in the second. The tool card reads
*PART, KEEP BOTH* while alt is down. One undo puts the body back.

What the engine does, each with a test:

- **Both halves**, closed and printable, whose volumes add up to the body's
  less the clearance round each socket.
- **The clearance is the clearance.** Measured as the gap between a peg's
  side and its socket's wall: within 0.3 of a voxel of what was asked.
- **Islands.** A plane through two separate masses finds two cut faces and
  keys each.
- **A second key** on any island with room for one well clear of the first,
  the same size as the first, to stop the parts turning.
- **A key is checked against the solid it lives in**, on its axis and round
  the rim of its socket's wall: shortened where the second part is thin, left
  out and the island named where it is too thin or too narrow.
- **Three kinds**: peg and socket, pin hole, magnet pocket.
- **The lattice floor**: a key narrower than 3 voxels is refused.

Thirteen mutations were run against its tests. Five survived the first pass
and each was answered with a test; one of those tests found a real fault. A
body parted under Mask All came back as **two whole copies of itself**,
because the call that was meant to take the mask off a half leaves an empty
mask *of the same polarity*, and an empty inverted mask protects everything.
No test had a masked fixture until a mutation that deleted the unmasking
turned out to change nothing.

**Owed, in the order it is worth doing:**

1. ~~Settings in the panel.~~ **Done.** Kind, radius, depth and clearance
   are in the EXPORT section, under *Parting keys*, and a test holds that
   they reach what gets cut.
2. **A preview before the release**: the cut faces, the keys, and what could
   not be keyed, drawn while the line is being dragged. Today the status line
   says it afterwards and undo is the way back.
3. **The exploded view**, as a view-only offset.
4. ~~The tolerance coupon.~~ **Done**, 2026-11-23: see below.

#### Built, 2026-11-23: the fit test

*Print a fit test…* under the clearance slider writes a small STL: a
plate with six sockets, cut at clearances from 0.05 to 0.40 mm, and one
peg to try in them. The socket the peg goes into the way its owner wants
is the clearance to set. For a pin hole or a magnet pocket there is no peg
in the file: the pin or the magnet is the peg.

The clearance belongs to the printer, the filament and the day, and no
number in a panel is right for all of them. The comment over the slider
has said since it was written that "a test print is the only real answer",
and until now the application left the making of that test to its user.

**It can be trusted because it is the thing itself.** The sockets and the
peg are cut by the lines that cut a real part's (`Key::solid`, and the
socket as that solid grown by the clearance), for the key as it is set in
the panel, at the document's own voxel size. Measured on the plate: each
socket is wider than the peg by its own clearance to within 0.3 of a
voxel, at the height they meet.

**Telling the sockets apart.** The plate has one corner cut off, at the
tight end, and the sockets loosen in order from there. No letters: any
small enough to fit would not survive the lattice or the nozzle.

Nothing in the document changes. The pieces are made beside it and go to
the file, standing on the bed as they print: sockets opening upward, the
peg pointing up.

**Deferred:** freeform parting surfaces (through `split_masked`, which needs a
crisp boundary rather than a feathered one), dovetails, a "fit to bed"
assistant that proposes a grid of planes from the printer's bed
(`slicer.rs:329`), embossed part marks, and hollowing with drain holes.

### 7.3 Overhangs

Not in the first plan. It is here because of the north star: the question
"will this print as it stands" is asked of a sculpt while it is being
sculpted, by a chin, an arm, the underside of a cloak, and nothing in the
application answered it.

#### Built, 2026-11-23 (S1c)

*show overhangs* on the export panel, with one setting: how steep a lean
from upright the printer manages, 20 to 80 degrees, 45 to begin with. What
leans further and faces down is drawn in a red-orange nothing else in the
viewport is. With the view on, an export also says how much of what it
wrote overhangs.

**The rule** is `hani_core::overhang`: a surface leaning `a` from upright
and facing down has a normal whose downward part is `sin(a)`, so the test
is one comparison, and it is the same comparison in the shader, which is
handed the sine and not the angle. Up is +Y, as it stands in the viewport
and as the export writes it.

**The plate.** The underside of a model resting on the bed faces straight
down and needs no support, so nothing counts within one first layer
(0.3 mm) of the lowest point. Only that: the underside of a ball is a real
overhang a hair above the point it stands on, and is drawn as one.

Finding the lowest point took two goes. The bounds the engine already kept
of "voxels near the surface" reach three voxels under the surface, and a
plate three voxels too low is under the whole model: every flat underside
would have been called an overhang. A test of where the plate is found it,
half a millimetre low. `Volume::lowest_point` reads the lowest layer of
those voxels for how far each is from the surface, and the least of them
is the distance up to the lowest point: right to 0.15 of a voxel on balls
at three voxel sizes.

It is a scan of the model, and the shader wants the plate every frame, so
it is kept and found again only when the undo history's counters or the
document's rough bounds have changed. A test counts the searches.

**Checked against geometry and not against itself.** The overhanging share
of a ball has a closed form, `(1 - sin a) / 2`, and the mesh measure is
within 0.01 of it at 30, 45 and 60 degrees. The render test works out,
for every pixel of a ball seen from below, which point of the ball it
shows and whether the rule calls that an overhang, and compares that with
whether the pixel came out tinted: 99% of the ones that should be, none of
the ones that should not, with a band a few degrees wide left out either
side of the line.

**Limits.** It judges the model as it stands; turned over in the slicer it
is another print. It knows nothing of bridges, which a printer spans
without support between two walls, so a short bridge is drawn as an
overhang. And it is a view of the surface, not a support generator.

---

## 8. Mini painting (milestone S2)

### 8.1 What a miniature painter actually does

The mode is modelled on the bench, not on Photoshop, because the bench
techniques are what was asked for and they are all *geometry driven*:

| Step at the bench | What the paint physically does | The signal that reproduces it |
|---|---|---|
| Prime, often zenithal (dark from below, light from above) | Spray lands where the nozzle can see | Normal against a direction, times directional occlusion |
| Basecoat | Opaque colour, area by area | Plain brush; later, a fill that stops at creases |
| Wash or shade | Thin pigment runs off high points and pools in recesses | Cavity and occlusion |
| Contrast or speed paint | The same, with enough pigment to tint the flats too | The same, with a stain term |
| Drybrush | A nearly dry brush catches only raised edges, in streaks along the stroke | Convexity, facing against the stroke, streak noise, a load that runs out |
| Sponge or stipple | Random speckle, heavier on exposed edges | Per-stamp cellular noise, optional convexity bias |
| Edge highlight | A fine light line on sharp edges | Strong fine convexity |
| Detail | Small opaque marks | Plain brush at small radius, stabilised |

"Slapchop" (prime black, drybrush grey then white, contrast paint over the
top) becomes three clicks and a few strokes, which is the point of the mode.

### 8.2 Storage: a paint is a recipe, and a voxel names one

**This section was first written as a second field of four bytes a voxel:**
red, green, blue and a finish, deposited by brushes. It was redrawn on
2026-11-22, before any of it was built, once the engine had been read with
that field in mind. Three things were against it.

- **The slot field is woven through everything.** Rotating, shifting,
  resampling, warping, merging, splitting, the Move brush, undo and the
  project file each carry it, and each has a test that fails without it:
  about 350 mentions across 17 files (counted with `grep` over
  `crates/hani-core/src`). A second field is that sweep again, in
  upstream's hottest files, on a fork that has to keep merging them. It is
  the opposite of D6.
- **It doubles the memory of a painted model.** +100% of the field
  (`colour.rs:8`), against the +25% a slot costs, which `colour.rs` gives as
  the reason a slot is an index in the first place.
- **A wash painted into colour is dead the moment it lands.** It is right for
  the surface as it was. Sculpt a fold deeper afterwards and the shadow stays
  where the old fold used to be.

What was built instead is in `hani-core/src/paint.rs`:

```mermaid
flowchart LR
    V["Voxel: one slot byte<br/>(upstream's colour field,<br/>unchanged)"] --> M["Mesh vertex:<br/>slot, and the crease signal"]
    T["Document: paint table<br/>slot n is paint n,<br/>up to 63"] --> U["Uniform: four vectors a paint"]
    M --> SH["Shader, per pixel:<br/>base, wash film, highlight"]
    U --> SH
    T --> EX["Export: the same arithmetic<br/>on the CPU (Paint::shade)"]
```

A **paint** is a base coat, a wash and a highlight:

| Part | What it holds | What it does |
|---|---|---|
| Base | sRGB colour, finish | The colour of the paint |
| Wash | pigment colour; `stain`, `flow`, `edge` | A film of thickness `T = stain + flow * recess - edge * edge_amount`, never below 0, that passes `pigment^T` of the light |
| Highlight | colour; `amount`, `start` | Mixed in on edges sharper than `start`, up to `amount` at a full edge |

`recess` and `edge_amount` are the two halves of the crease signal of section
5.3, scaled by the view's gain so that "a full crease" is a size in
millimetres whatever the voxel size.

**The wash is Beer-Lambert, and that one line is the whole "abuse of ambient
occlusion".** Where the film is thin (an edge, `T` near 0) the base shows
through nearly untouched: that is the highlight a contrast paint leaves by
itself. On a flat it passes about `pigment^stain`: the tint. In a crease (`T`
of 2 or 3) it passes `pigment^3`: darker *and more saturated*, which is how a
contrast paint behaves and what a multiply by a grey ramp gets wrong. A shade
wash and a contrast paint are the same recipe at two settings of `stain`.

**What this buys, beyond not doing the sweep:**

- **Nothing new per voxel.** A painted model costs what a filament-painted one
  costs today, and every transform, the undo and the project file already
  carry the byte without knowing what it now means.
- **Non-destructive, everywhere at once.** Changing a wash's colour or how far
  it flows recolours every voxel wearing that paint in the same frame, and
  touches no voxel. There is no "apply", so there is no preview that can
  disagree with the result.
- **Washes follow the sculpt.** The film is worked out from the surface each
  time the surface is drawn. A fold cut after painting gets its shadow.
- **The print bridge is short.** A paint can name the filament it prints in,
  and then the slot field already IS the multi-colour print instruction the
  3MF writer consumes.

**What it costs, and it is real:**

- **No blends.** A voxel is one paint or another, so the boundary between two
  paints is an edge and never a gradient. Speckle, stipple and a drybrush's
  broken edge are all things an index holds well. A soft airbrushed fade from
  one colour to another is not something it can hold at all. Section 8.6 has
  the way out if that turns out to matter.
- **63 paints a document**, because the shader is handed the whole table: four
  vectors a paint, 4 KiB of uniform.

**Saved** as an optional tagged trailer after the timeline keys: the eight
bytes `BRKPAINT`, a length, the table. Written only when the document has
paints, so a file without them is byte for byte what upstream writes and
`CONTAINER_VERSION` did not move. (Bumping it to 4 with a mandatory trailer
was tried first and broke 28 of upstream's project tests, which pin the
bytes.) Version 4 came later, on 2026-11-27, for another reason: the
timeline was taken out and its keys with it, so the paint tag now follows
the last body's streams directly. The reader is forgiving in one direction only: a damaged paint table
gives back the sculpt with no paints, and never refuses the file. It has a
mutation fuzz with a control.

### 8.3 The techniques, as recipes and as gated strokes

Each row of the table in 8.1 lands in one of two places. If the technique is
"everywhere the geometry says", it is a term of the recipe and costs no
stroke. If it is "where I put the brush, and only on what the geometry says",
it is the paint brush with a gate from the brush engine (D4), writing a paint
number.

| Technique | Where it lives | State |
|---|---|---|
| Basecoat, detail | The paint brush, writing a slot | Built (upstream's brush, the rack on top) |
| Wash, shade | Recipe: the wash | **Built** |
| Contrast or speed paint | Recipe: the wash with a stain, over a pale base | **Built**, one click |
| Edge highlight, overall drybrush | Recipe: the highlight | **Built** |
| Drybrush as a stroke | Gated brush: writes the paint in hand only on what stands up, more on the side the brush comes at, in bristle streaks, until it runs out | **Built** (S2.2) |
| Sponge or stipple | Gated brush: a speckle covering a set share of the surface, optionally more on edges. With the eraser it chips paint off | **Built** (S2.2) |
| Zenithal prime | Recipe term: lighten by normal against a direction, times broad occlusion | After S4, which makes the pyramid incremental |
| Fill: by area, bounded by the model's creases and edges; the whole body | A flood on the surface shell, and one pass over the body | **Built** (S2.4) |

"Slapchop" is then a paint: pale base, contrast wash, a near-white highlight
with a low `start`. One click on *Contrast* and one slider.

**One stroke is one coat**, which the first draft needed a coverage buffer to
guarantee, is free for a loaded brush: writing a slot twice is writing it
once. For a gated brush it is a rule the gate has to keep. A voxel under a
stroke is under eight or so overlapping stamps, and if each rolled its own
dice a sponge set to cover a tenth of the surface would cover more than half.
So nothing in a gate is random per stamp: whether a voxel is caught is a
function of where it is, of the shape there, and of a seed fixed from the
press to the release. Two stamps over one voxel agree. A second stroke has a
second seed and adds to the first, as a second pass with a real sponge does.

### 8.4 The two copies of the arithmetic

`Paint::shade` on the CPU and `sculpt.wgsl` on the GPU compute the same
colour. One formula in two languages is a known hazard, and the repository's
remedy is used: `the_shader_shades_a_paint_the_way_the_engine_does` pins the
shader's lines and evaluates a Rust transcription of them against
`Paint::shade` over a table of paints and creases, in the manner of
`the_base_luma_the_shader_divides_by_is_the_clays`. An export bakes with the
CPU copy, so what is exported is what was on screen. (Removed in pull
request 485, 2026-12-15, with `Paint::shade`, the shader's recipes and the
slot channel they drew; what holds the shader to the engine now is named
in `docs/guidelines/gpu.md`.)

### 8.5 The paint view

- **Lit:** the paint's colour times the matcap's lighting term. This is the
  filament path that already existed, reading a recipe where there is one and
  the palette where there is not.
- **Flat** (built): the paint's colour alone, because a wash is shading and
  a painter has to be able to see it without the viewport's own light on
  top. A plain paint drawn flat is one colour over the whole body, to the
  byte.
- **Finish** (later): gloss and metallic read a second matcap. The finish is
  saved with a paint today so that paints mixed now keep it.
- **Thumbnails** draw a painted body with its washes, at the viewport's gain.

**The rack.** With the Paint brush chosen, the panel offers the filament
slots and a *Mix paints* button. Mixing makes one plain paint per filament
slot, in the filament's colour, so nothing already painted changes colour;
from then on the panel shows the rack and an editor for the paint in hand:
name, then one coat at a time (base, wash, highlight), each with a range of
24 starting colours, three channel sliders and its own amounts. The wash has
three ready-made kinds: None, Shade (the base's own hue, darker, in the
recesses) and Contrast (the colour moves into the wash over a pale
undercoat).

### 8.6 The honest limits

- **No blends**, as 8.2 says. The named way out is a second, optional field
  of blend weights between a voxel's paint and one neighbour paint, which is
  one more byte and not three, and is not built until a painter asks for it.
- **Paint resolution is the voxel size.** A 32 mm figure at 0.1 mm is 320
  paint cells tall. The boundary between two paints is cut at half-triangle
  precision by the mesher (`mesh.rs`), which is finer than the cells, and a
  wash is shaded per pixel from an interpolated signal, which is finer again.
- **Fill needs a line it can see, and so does the eye.** Seen on a screen on
  2026-11-23 (section 13): on rivets 3 mm in radius at a quarter millimetre
  a fill stops at each rivet's bevel and leaves it as a ring. On rivets
  1 mm in radius, which stand 1.4 voxels tall, the bevel is hardly a line
  at all and some fills come out with ragged, spilling edges. And the edge
  of any paint is stepped at the size of a voxel, which at a close zoom is
  several pixels. Detail at the limit of resolution is fragile under paint
  as under everything else; the cure is the same, a finer voxel.
- ~~**The wash sees fine creases only.** It reads the fine cavity signal of
  section 5.3, a few voxels wide. The broad occlusion that darkens the inside
  of a cloak comes from the pyramid, through the one free attribute byte.
  That waits for S4, because the pyramid is rebuilt whole today and a wash
  that lagged a second behind every stroke would be worse than none.~~
  Superseded on 2026-11-28 by the rolling ball (section 15, "The rolling
  ball"): a glaze, a wash and a contrast pool by how deep each point lies
  under a ball of the *Pooling reach* rolled over the surface, read from a
  lattice of distances to the surface kept beside the body and built again
  when a stroke that changed the shape ends. Not from the pyramid, which
  was measured and does not answer the question; section 15 says why.
- **No pigment flow simulation.** The wash is a transfer function of
  geometry, not a fluid. Gravity pooling is a possible extra term, not a
  solver.
- ~~Editing a paint is not in the undo history yet, and a paint cannot be
  removed.~~ Both built on 2026-11-23: see S2.5 below.

#### Built, 2026-11-23 (S2.6): the zenithal undercoat

*Lit from above* on a paint's base coat, 0 to 1: the paint is lighter
where the surface faces up and darker where it faces down, as on a model
primed dark from below and light from above before its colours go on.

```text
undercoat = 1 + amount * (0.35 * up - 0.55 * down)
```

`up` and `down` are the two halves of the normal's vertical part, so a
surface that faces sideways is left alone and a paint's own colour is the
colour of its upright faces, which is what the rack shows. Uneven for the
reason a crease is darkened further than an edge is lifted: a shadow can
go most of the way to black and still read as that paint, and a light
lifted as far would clip.

It is under everything, in the painter's order: the base coat is lifted or
darkened first, the wash is a film over that, and the highlight is laid on
last and shaded by neither.

**Where it earns its place is the exports.** In the viewport the matcap
already lights the model. A texture, a PLY and a full colour print have no
light of their own, and a model with its shading painted in reads as a
solid thing where a flatly coloured one does not. The bake reads the way
the MODEL faces, from the field, and not the normals a decimated mesh
happens to carry.

Table 8.1 drew this as "normal against a direction, times
directional occlusion". This is the first half. The second, that spray
does not land where the nozzle cannot see, is the broad occlusion that
still waits for the pyramid.

One more float a paint in the file, which is table version 3. Versions 1
and 2 still read, with no undercoat.

**Checked.** The shader and the engine agree on 980 cases of paint, crease
and facing. A render test compares every pixel of a ball in one paint,
drawn flat, with the recipe's colour for the normal of the point of the
ball that pixel shows: within 4 levels of 255, all of them. A cube bakes
to exactly the recipe's top, bottom and side colours on its top, bottom
and side faces, with the mesh's own normals deliberately wrong.

#### Built, 2026-11-23 (S2.5): paints in the history, and a paint removed

A **Remove** button beside *Add a paint*, and ctrl+Z for everything the
rack does: the document's first paints, a paint added, a paint edited, a
paint removed.

**The paint table moved into the document** (`Document::paints`), out of
the application, and the history gained one change for it
(`Change::Paints`, the whole table, as `Change::WholeMask` is the whole
mask). It was the application's because that was the smallest hook into
upstream's types when paints began. Removing a paint is what made that
wrong: a removal changes the table and the voxels together, and they have
to come back together.

**Why removing a paint touches the model.** A voxel names its paint by
number. Take paint 2 out of a table and paint 3 is paint 2, so every voxel
that said 3 has to say 2, on every body, hidden ones too, or the model
changes colour from that paint on. `hani_core::paint::remove` does both
halves: the voxels of the paint removed are bare, the voxels of every
later paint are a number down, and a number past the end of the table,
which is a filament slot and never was a paint, is left alone. The table
and each body's renumbered bricks are one undo entry.

Two things were tried on paper and dropped before any code:

- **Leaving the number alone and marking the paint dead.** No voxel
  changes, and it sounded cheap. But a slot with no paint already means "a
  filament slot" to the shader, the bake and the 3MF writer, so a dead
  paint would have been a third thing for each of the three to know, a new
  byte in the file, and a number that could not safely be given to the
  next paint added while any voxel still held it.
- **Undo in the application, beside the history.** The history does not
  say which entry is on top, so the application would have had to guess
  when its removal had been undone from a count of entries, and a count
  moves for other reasons.

**A slider is one step.** A slider sends a message for every pixel it
moves, and a drag is one undo step and not two hundred. An edit is merged
into the entry before it when that entry was the same setting of the same
coat of the same paint and nothing has been pushed, undone or dropped
since. What is chosen and not dragged (a swatch, a finish, a kind of wash)
is a step each time.

**Limits.** The renumbering goes through the recorded way into the colour
field, which opens only the voxels a brush could have painted. A voxel
that was painted and has since been buried deeper than the band keeps its
old number: nothing draws it and no export reads it, but if the surface is
carved back down to it, it shows as whichever paint has that number then.
And undoing a removal is refused while a body it touched is hidden, as
undoing a stroke on that body would be.

#### Built, 2026-11-22 (S2.4): fill, coat, and the flat view

`hani-core/src/paint/fill.rs`. A fourth touch beside Loaded, Drybrush and
Sponge: **Fill** pours the paint in hand where the pointer is, and it runs
until one of the model's own lines stops it. Two checkboxes say which lines
count, creases and edges, and a slider says how sharp a line has to be.

- Click a panel and the panel is painted, up to the middle of the lines
  round it.
- Click IN a groove and the fill runs along the groove and stays in it. That
  is panel lining, which at the bench is a fine brush and a steady hand.
- A fill replaces the paint it starts on and spreads only through that
  paint, and the mask stops it, as for every paint stamp.
- *Coat the body* paints all of the active body in one pass, for a model
  with no lines to stop at. *Flat colour* draws paint with no light on it,
  so a wash can be judged without the viewport's shading on top.

**Three versions, and what each one got wrong.** This was expected to be a
flood fill with a threshold, and it was the hardest thing in the milestone.

```mermaid
flowchart TB
    V1["1. Flood the band; stop where the<br/>viewport's crease signal is strong"]
    V1 -->|"leaks where a groove meets an edge:<br/>the SUM of two curvatures is zero there"| V2
    V2["2. The two curvatures separately,<br/>from the field's second derivatives"]
    V2 -->|"weak exactly where three faces meet:<br/>0.25 of a full edge at the voxel that mattered"| V3
    V3["3. How far the NORMAL turns between<br/>a voxel and each of its neighbours"]
    V3 -->|"right at junctions, but the flood<br/>still leaked: 3,538 voxels on the wrong face"| V4
    V4["4. Flood only the shell at the surface,<br/>then spread that answer through the band"]
```

The last leak was not about the signal at all. Paint is in the whole band,
and inside a sharp convex edge NO voxel's nearest surface point is the edge:
those on one side of the diagonal are nearest one face and those on the
other the other. A flood through the band stepped from the first to the
second without ever meeting the line. So the flood runs in the shell, the
voxels within one of the surface, where a line is a row of voxels it has to
cross. Every other voxel of the band then takes the answer of the shell
voxel it leads down to.

Two smaller things the tests found: a field cut by a plane is flat along the
diagonal inside a concave corner, so "the face neighbour nearer the surface"
does not exist there and 242 voxels were left bare until all 26 neighbours
were asked; and along a straight edge three neighbours in a row are equally
near, and taking the first made a voxel beside the mask follow a masked one.

**Cost, measured** (release, one core): 66 ms to fill a ball of 43,290
voxels, about a microsecond and a half a voxel painted. One click is capped
at 150,000 voxels of surface, which is about a second and a half at worst.

**Limit.** A fill is only as good as the lines. A groove that fades out, or
a gap of a voxel in one, lets it through, and the answer is the sharpness
slider, the mask, or a brush. *Show creases* shows the lines it will read.

#### Built, 2026-11-22 (S2.3): a painted model in a file

A paint is worked out on screen and stored nowhere, and a file has to hold
something. There are two things it can hold, for two kinds of machine, and
`hani-core/src/paint/bake.rs` makes both for one export and throws them
away. Neither changes the document.

```mermaid
flowchart LR
    S["Slot a voxel<br/>+ paint table"] --> M["Export mesh<br/>(dense or decimated),<br/>a slot a vertex"]
    M --> C["Bake: Paint::shade at each vertex,<br/>from the field's own curvature there"]
    M --> F["Bake: each paint to the filament<br/>it names, or the nearest"]
    C --> PLY["PLY: a colour a vertex<br/>full colour processes and services"]
    F --> TMF["3MF: a filament a triangle<br/>the writer that already existed"]
```

- **PLY, in colour** (`export/ply.rs`, the fourth export button). Binary,
  little endian, in the layout MeshLab writes. Each vertex is the engine's
  own `Paint::shade` of the curvature at that vertex, at the viewport's
  gain, so a wash pools in the file where it pooled on screen. A body
  painted by filament slot with no paints mixed is exported in its
  filaments' colours. Unpainted surface is a clay grey.
- **3MF, by filament.** A paint number is not a filament number, and with
  paints in use the 3MF writer was being handed paint numbers. Each paint
  now names the filament it prints in (*Prints in*, on the base coat), or
  names none and takes the loaded filament nearest its colour on a flat.
  Paints mixed from the filament slots name the slot they came from, so a
  model painted by slot prints exactly as it did. A document with no paints
  is not touched by any of this and writes the file it always wrote.

The paint table's format went to version 2 for the filament byte. Version 1
is still read.

**Limits.** A colour belongs to a vertex and is blended across a triangle,
so the edge between two paints is one triangle wide in a PLY where in a 3MF
it is exact. Doubling the vertices along it would keep it sharp and open the
mesh, which a print service checks first. And a decimated mesh has fewer
vertices to hold a wash in: for a wash in a PLY, export at *Full* until S5
bakes paint into a texture. A wash cannot survive a filament printer at all;
the machine has four colours.

#### Built, 2026-11-22 (S2.2): drybrush and sponge

`hani-core/src/paint/touch.rs`. Three buttons over the rack: *Loaded*,
*Drybrush*, *Sponge*, each of the last two with its sliders. They work on
filament slots too, without any paints mixed.

- **Loaded** is upstream's paint stamp, called and not copied.
- **Drybrush** catches a voxel when `raised * (0.5 + 0.5 * facing) * load`
  is more than `(1 - catch) + streak * (bristle - 0.5)`. `raised` is the
  crease signal's convex half at the viewport's gain, so the brush catches
  what *show creases* lights. `facing` is 1 where the surface faces into the
  stroke. `bristle` is noise sampled twelve times more slowly along the
  stroke than across it. `load` runs from 1 to 0 over a set distance. A flat
  is never caught, whatever the sliders say.
- **Sponge** catches where smooth noise falls under the density. The noise is
  passed through its own measured distribution first, so the density is a
  share of area: 30% asked for covers 30% of a flat, to within the 8 points
  the test allows on a patch of about 250 specks.

Three things building it found, each now a test:

- **Noise on a lattice plane is different noise.** A flat face along the
  world's axes can cut value noise exactly on one of its lattice planes,
  where it is a blend of four numbers and not eight. A sponge at 60% covered
  50% of the test cube's top. The texture is now turned by a fixed rotation
  before it is sampled.
- **"The cell above" is not mirror-symmetric.** The gate asks its question at
  the surface point nearest each voxel, in the cell that holds the point. A
  point exactly on a lattice plane is in two cells, on a lattice point in
  eight. Picking one made a mirrored drybrush differ from its twin by one
  voxel in 29 along a cube's edge. Such a point now takes the mean of every
  cell it is in, summed in sorted order because a mirror visits them in
  another.
- **The gate is asked at the surface, for the whole band.** Paint is written
  through the band so it survives the surface moving a voxel. Every voxel on
  a line through the band gets the answer of the surface point under it, so
  the speckle at depth is the same speckle.

**Cost, measured** (`what_a_gated_stamp_costs`, release, one core of the
build container): on a brush 12 voxels in radius, 0.4 ms a stamp against
0.04 ms loaded. On a brush 40 voxels in radius, 5.5 ms against 0.7 ms. That
is under one frame a stamp at any brush size a painter is likely to hold,
and over one for two or three stamps of the largest. It is all on the stroke
path, per voxel, single threaded, and has not been optimised.

#### Built, 2026-11-22 (S2.1)

- `hani-core/src/paint.rs`: `Paint`, `Wash`, `Highlight`, `PaintTable`,
  `Paint::shade`, the table's byte format and its reader.
- `hani-core/src/io/project.rs`: the optional `BRKPAINT` trailer. All 71
  project tests pass unchanged apart from eight fixtures that gained
  `..ProjectState::default()`.
- `hani-gpu/src/paints.rs`: `PaintBlock`, the table as the shader reads it.
  The uniform grew by 4,096 bytes.
- `sculpt.wgsl`: 14 lines in the paint branch.
- `hani-app/src/app/paints.rs`: the rack, the editor, the handlers. Upstream
  files received two fields, four message arms, two call sites and three
  one-line hooks.

`Paint`, `PaintTable`, `PaintBlock` and the shader's paint branch were
removed in pull request 485 (2026-12-15). The trailer is no longer
written, and a reader steps over an old one.

**Measured in pixels, on the real shader** (`tests/offscreen.rs`, a cube with
a slot cut in it, drawn by lavapipe): a plain paint is a filament of its
colour to the byte; a shade with no stain darkens the slot's inside corner by
more than 10 levels of luma and leaves the flat and the edge exactly as they
were; a contrast paint's saturation falls in the order crease, flat, edge;
a highlight reaches the edge and neither the flat nor the crease.

---

## 9. Volume with detail preserved (milestone S4)

> *"Some way to adjust volumes while preserving fine details (is this possible
> with Hani's engine?)"*

**Yes.** And the reason is already written in `brush.rs`.

### 9.1 Why inflate loses detail and move does not

Inflate subtracts a constant from the field. Every level set moves along **its
own** normal, and a fine groove's two walls have normals that point at each
other, so they meet and the groove is gone. That is a morphological dilation,
and no parameter fixes it.

Move reads the field from a displaced position: `D'(p) = D(p - u(p))`. Whatever
was at `p - u` arrives at `p`, detail included, because nothing about the
detail is recomputed. `brush.rs:40` says it in one line: warping where the
field is read from "cannot introduce detail that was not there". It also cannot
remove any, provided the displacement field `u` is **smooth compared with the
detail**.

ZBrush gets the same effect by stepping down subdivision levels: edit the
coarse cage, and the fine displacement rides along. This engine has no levels.
It has something equivalent: **a displacement field computed from the form and
applied to everything.**

### 9.2 The mechanism

```mermaid
flowchart TB
    subgraph LOCK["At the press: lock"]
        D0["Field D0<br/>as it is now"]
        V["Form pyramid level k<br/>k = log2(sigma / voxel)"]
        NF["Form normal<br/>n = the gradient of level k<br/>smooth over the detail"]
        D0 --> V --> NF
    end
    subgraph DRAG["Each pointer event"]
        AMT["Amount c<br/>from drag or pressure"]
        MAP["Pull-back map<br/>q = p - c * w(p) * n(p)<br/>integrated in small steps<br/>ON THE COORDINATES"]
        ONE["D(p) = D0(q)<br/>ONE resample, always<br/>from the locked field"]
        AMT --> MAP --> ONE
    end
    subgraph REL["At the release"]
        RD["redistance<br/>on the touched band"]
        UN["One undo entry"]
        RD --> UN
    end
    NF --> MAP
    D0 --> ONE
    ONE --> RD
```

Three details in that picture are load bearing:

1. **The normal comes from the pyramid, not from the field.** `sigma` is the
   user's statement of what counts as detail, in millimetres: features smaller
   than it ride along, features larger than it are the form being changed. In
   millimetres, so it means the same thing at every voxel size, which is the
   argument `generate.rs:51-60` makes for the cavity slider.
2. **Large amounts are integrated on the coordinates, and the field is sampled
   once.** A warp stops being invertible when its gradient reaches one, which
   is why `Brush::max_drag` exists (`brush.rs:764`). Going further by repeating
   the warp would resample the field each time and blur it each time. Composing
   the *map* in small steps and reading the locked field once at the end costs
   vector arithmetic per voxel and exactly one interpolation.
3. **It is a gesture, locked at the press**, on the `MoveStroke` pattern.
   Thirty adjustments within one gesture cost one resample, which is the rule
   `transform.rs:45-52` already states for the gizmo.

### 9.3 The tools this gives

| Tool | What it does | Mechanism |
|---|---|---|
| **Bulk / Slim** | Thicken or thin a mass; scales, pores and wrinkles survive | The warp above, as a brush |
| **Bulk body** | The same over a whole body or everything unmasked | The warp above, global, with a millimetre amount |
| **Form smooth** | Relax the big shape, keep the surface texture | `D' = D + w * (smooth(B) - B)` where `B` is the base at scale `sigma`: a low frequency term added to the field. Blend type, no gain |
| **Posed transform** | Gizmo plus mask: rotate, move or scale the unmasked part, blended across the mask's feather | Per point blended similarity, inverse by fixed point iteration, one resample, then `redistance` as `app.rs:3018` does now |
| **Detail gain** | One slider: soften the detail and keep the form, or exaggerate the detail | `D' = B + g * (D - B)`, once, from a locked field |
| **Form scale on any brush** | The `FormScale` switch in `BrushDef` | Blend brushes apply their edit to `B` and add the difference; warp brushes take their direction from the form normal |

Detail gain above one looks like the thing `brush.rs` forbids (amplifying a
difference from an average). The prohibition is about doing it *per stamp*,
where rounding error compounds across a stroke. Done once from a locked field
it is a single linear operation, clamped and redistanced. It is also directly
useful for print: fine detail that a 0.4 mm nozzle would erase can be
exaggerated on purpose before export.

Posing is worth singling out: gizmo plus mask is how a ZBrush figure is posed,
and `mask.rs:53-54` already guarantees the precondition, since "every path
that writes the mask writes a feathered edge, never a step" was written to keep
exactly this kind of warp invertible.

**Not planned, 2026-11-23.** The posed transform was this plan's own addition
and was never one of the six things asked for (section 1). The maintainer
said so when it came up, and it is not being built. The row stays in the
table above as a record of what the form pyramid could carry, and no more.

#### Built, 2026-11-23 (S4.1): bulk the body, and the detail gain

`hani-core/src/form.rs`, and a FORM block on the panel: a detail size in
millimetres, a *Bulk* amount with its Apply, and a *Detail* multiplier with
its Apply. Both work on the whole of the active body, less what the mask
protects, and each is one undo entry.

**The measurement the plan said to make first**, on a ball 40 voxels in
radius with a ripple 8 voxels from crest to crest and 0.8 of a voxel high:

| | Surface moved | Ripple left |
|---|---|---|
| Bulk by 3 voxels | 2.999 | 96% |
| Bulk by 9 voxels | 8.995 | 98% |
| Thin by 6 voxels | 6.008 | 94% |
| Inflate by 3 voxels | 3.19 | 80% |
| Inflate by 6 voxels | 6.30 | 61% |
| Inflate by 9 voxels | 9.36 | 49% |

A bulk keeps the detail by about the same however far it goes, the few
percent being its one trilinear read. Offsetting the field loses it as it
goes. So the cubic sampler the plan thought might be needed for detail under
5 voxels is not needed at 8, and has not been measured below that.

**The detail gain** is `new = form + gain * (old - form)`, once, from a field
nobody is editing. At a gain of nothing the ripple is 13% of what it was, at
a half 55%, at two 1.97 times.

**The form of a ball is a smaller ball**, and this was the part that took
three goes. Smoothing pulls a surface toward its centre of curvature, so a
level of the pyramid sits inside every bulge, and scaling detail about it
would change the model's size too. On a ball 30 mm in radius at a quarter
millimetre, taking all the detail off moved the surface in by 0.05 mm on
average at a detail size of 2 mm and 0.22 mm at 4.

1. Estimating that from the next coarser level (Richardson) fixed the small
   test ball and made the real one worse at two sizes of four: the coarser
   level is the one least able to hold the model.
2. Smoothing the form itself again by the same steps and adding back what
   that took off is right on average to 0.008 mm, and bringing the form back
   to full resolution to do it cost 45 seconds at a detail size of 8 mm.
3. Bringing it back two halvings only, which is fifteen sixteenths of the
   smoothing, is what is built: under a second at every size, and the
   average within 0.013 mm up to a detail size of 4 mm.

The first measurement of the uncorrected form was along one axis and said
0.017 mm where 300 directions say 0.22. The lattice flatters its own axes.
The table in the module is the 300.

**Cost, measured** (release, the starting ball at a quarter millimetre): the
pyramid 0.5 s, a bulk of 1 mm 0.8 s, the redistance after it 0.5 s, a detail
gain 0.3 s. On the update thread, which is owed a task, as export is.

**One step, not many.** The plan drew the pull-back as a walk in small
steps, re-reading the form's normal at each. A mutant that took one step
where the code took three survived every test, and it was right to: the form
is a distance field, the lines its gradient follows are straight, and the
normal a point starts with is the normal all the way back. The walk is gone.

**And a NaN in the test fixture.** The rippled ball's centre voxel divided
nothing by nothing. Every surface measurement passed, because none of them
looked inside the ball, and the NaN was quietly switching off the
redistance the fixture was supposed to have had. A test that checked the
far field of a bulk, written to kill another mutant, read it.

**Not built yet from the table above:** the bulk as a brush, form smooth,
the posed transform, and the form scale on any brush.

### 9.4 The limits, stated before anyone finds them

- **Detail is carried, not regenerated.** Where a surface grows, its detail
  stretches with it. That is also what subdivision levels do.
- **One gesture is bounded** by the curvature radius of the form and the width
  of the falloff. The map integration extends the range; it does not remove
  the bound, and past it the surface stops following rather than tearing.
- **One warp is one trilinear resample**, and trilinear interpolation
  attenuates features near the voxel scale. **S4 begins by measuring that**:
  the amplitude of a 4 voxel ripple after one warp. If the loss is visible, the
  gesture warps get a cubic sampler. Estimate: it will be needed for detail
  under about 5 voxels.
- **Detail at the limit of resolution is fragile under anything**, here as in
  every other operation (`README.md:365`).

---

## 10. Unwrap, bake and textured export (milestone S5)

Last, because it needs decimation (S1) and paint (S2) to have anything to do.

### 10.1 Unwrap

On the **decimated** mesh, at export, and never anywhere else (D1).

- **Charts** by region growing over faces. The cost of adding a face to a
  chart is its normal deviation from the chart's proxy plane plus a
  compactness term, **minus a reward for ending the chart in a crevice**: the
  occlusion signal says where a seam will not be seen. Masked faces refuse
  seams, which gives the user ZBrush UV Master's "protect" with the tool they
  already have.
- **Flattening, first version:** orthographic projection onto the chart's
  proxy plane with the normal cone capped at 60 degrees, which bounds stretch
  at 2 with no solver at all. **Second version:** least squares conformal maps
  with an in-house conjugate gradient, which allows larger charts and fewer
  seams.
- **Packing** with a skyline packer at uniform texel density, with a gutter
  sized for the bake.

Texel density is derived, not chosen: one texel per voxel captures the paint
losslessly, and a 3,000 mm² miniature at 0.1 mm is 300,000 texels, which fits
a 1024 atlas with room for gutters. **(Estimate from area; measured in S5.)**

**Build or depend.** `xatlas` is the standard and is C++. A pure Rust crate in
its spirit, `uvunwrap`, exists and is **unverified by this plan**. The
milestone's first day evaluates it. The projection charts above are the
fallback, and they are small enough to be the differential oracle either way.

### 10.2 Bake

For each texel inside a chart triangle, take its world position `p` on the low
polygon triangle and step to the true surface:

```text
p* = p - d(p) * grad d(p) / |grad d(p)|^2
```

One or two steps, valid because decimation kept `p` inside the band. Then read:

| Map | Source at `p*` |
|---|---|
| Base colour | Paint field |
| Normal (tangent space) | Field gradient, in the triangle's frame |
| Occlusion | Occlusion signal |
| Height | `d(p)` itself, in millimetres, signed |
| Metallic and roughness | Finish byte |
| Slot id | Slot field |

**No cage, no ray casts, no "the rays missed" artefacts.** On a mesh pipeline
baking is its own craft. Here the question "where is the real surface from this
point" is the question the data structure exists to answer.

### 10.3 Formats

- **OBJ + MTL + PNG**, the lowest common denominator.
- **GLB** (binary glTF), with base colour, normal, occlusion and
  metallic-roughness. The JSON is small and `serde_json` is already in the
  graph (`Cargo.lock:3236`).
- **PLY with vertex colours**, which several full colour print services take,
  and which S2 can ship early since it needs no atlas.
- PNG writing through the `png` crate, already in the lockfile
  (`Cargo.lock:2779`). **To verify at implementation:** that naming it directly
  adds no new crate to the build, which is the bar `Cargo.toml`'s comments set.

The 3MF writer keeps writing filament slots. That is still the right contract
with a slicer.

### 10.4 Built, 2026-11-23 (S5.1): unwrap, base colour, and an OBJ with a picture

`hani-core/src/io/export/unwrap.rs`, `export/texture.rs` and
`export/textured.rs`, and a fifth format on the export panel, *OBJ+PNG*, with
a texture size of 1024, 2048 or 4096. It writes `model.obj`, `model.mtl`
beside it, and a PNG for each body.

**Unwrap.** The first version of 10.1, and plainer than it was drawn:

- A chart is every triangle within 60 degrees of the way its first triangle
  faces, reached across shared edges, and laid flat by looking along that
  way. No triangle is flipped, and stretch is bounded at 2, both by
  construction and both tested.
- Charts start from the flattest triangles. Started in index order, a chart
  on a bevelled cube began on a bevel and took half of each face either
  side of it. The flattest first is the nearest this comes to "end the chart
  in a crevice".
- **Facing the axis is not enough to keep a chart off itself**, which 10.1
  did not say. A ramp that winds round like a spiral stair faces up
  everywhere and lies over itself seen from above. A triangle is only taken
  if it does not overlap what the chart already holds. The first overlap
  test sampled points and let 64 texels of the ramp overlap; the one built
  is exact (separating axes), and so is the test that checks it.
- Packing is in rows, tallest first, at one scale for every chart, the
  largest at which they fit. A skyline packer would waste less. Rows waste
  little enough that the density below is already more than the paint has.

**Bake.** As 10.2 says: each texel's point on its triangle is stepped onto
the surface, once, and the colour is asked for there, which is the paint the
voxel holds shaded by the field's own curvature. The colours at chart edges
are then spread into the margin, so that a blurred lookup at a seam reads
the same colour from either side.

The test this milestone exists for: a ball with a wash in a groove,
decimated until the groove is narrower than the triangles across it. A
colour a vertex (the PLY) loses the groove. The texture has it.

**Measured** (release, a 24 mm cube at a quarter millimetre with a slot cut
in it and a ball let into one corner, decimated from 125,408 triangles to
10,004): 28 charts, the unwrap 10 ms, the bake at 1024 texels 0.46 s, 14
texels to the millimetre. The paint is one value a voxel, which is 4 to the
millimetre, so 1024 already holds it three times over on a model this size,
and the estimate in 10.1 stands. (The commit that built this, and its pull
request, call that model "the starting ball". It was not: the numbers are
right and the name was wrong.)

**Build or depend: built.** The evaluation of `uvunwrap` was not made. The
projection charts were the fallback and they turned out to be enough for a
picture nobody edits by hand, in under 800 lines with nothing new in the
build.
The PNG is written by the `image` crate, which the application already
used; the core has no picture format in it and gained none.

**Not built from this section:** seam hiding and the mask as "protect"
(seams are where they fall; the bake makes them not show), conformal
flattening, the maps other than base colour, and GLB, which is 10.5.

### 10.5 Built, 2026-11-23 (S5.2): GLB

`hani-core/src/io/export/glb.rs`, and a sixth format on the export panel.
The textured formats now sit in a row of their own under the texture size,
since six buttons were one row too wide and the size only means anything
to two of them.

One file: the mesh, and each body's picture inside it as the PNG the
application made. It shares the unwrap and the bake with the OBJ.

**Three things this format means that the others here do not**, each of
which is a line in the writer and a test:

- **Metres.** Everything else written here is millimetres. A glTF is
  metres by its specification, so positions are divided by a thousand. A
  model written in millimetres opens a thousand times too big and nothing
  says why.
- **Y up.** So is the sculpt. This is the one writer that does not turn
  the model.
- **A vertex is one position and one place on the picture.** A vertex on
  the edge of two charts has two places and is written twice.

**The JSON is written by hand**, where 10.3 said `serde_json` was already
in the graph. It is in the application's graph and not the core's, and the
core is where a writer belongs. It is forty lines of fixed shape with one
kind of string in it, the bodies' names, which are escaped and tested with
quotes, backslashes, line ends and a control character in them. The
application's test reads the file back with `serde_json`, so a parser that
is not this one has read it.

**Checked how.** By tests that follow the file's own indices from the
scene down to the bytes and compare them with what went in, for two bodies
with pictures of odd lengths so that the padding is exercised. **Not
checked** against the Khronos validator: it could not be run where this
was built. That is the first thing to do with a file from this writer
anywhere it can be.

**Size.** A ball 30 mm in radius at full detail (543,000 triangles) with a
1024 texture is 15 MB, of which the picture is 39 KB: the mesh is the file. *Detail* is the
control that matters here as everywhere.

**Not built:** the finish as a metal and roughness picture (every material
is the same matt non-metal), normal and occlusion maps, and compression of
the mesh. (The finish was built with the paint rack's varnish, and the
occlusion in 10.6.)

### 10.6 Built, 2026-11-26: occlusion, in the finish's picture

`Unwrap::finish_baked` makes one picture the way glTF packs three maps:
red how open the surface is, green the roughness, blue the metalness. The
occlusion is `Volume::occlusion_at`: six rays over the hemisphere a point
faces, a few millimetres out, so a viewer's ambient light darkens the
recesses. (A wash pooled by the same rays until 2026-11-28; it pools by
the rolling ball now, section 15, and the occlusion stays what it is,
ambient light.) Every
body in a GLB now has this picture, not only a varnished one, and its
material names it twice: as the roughness and metal picture and as the
occlusion picture.

Tests: on a cube with a slot cut in its top, the slot's floor is baked
more shut in than the open top, and with no varnish every baked texel is
the matte non-metal; the GLB names the packed picture as its occlusion;
the application's GLB, read back with `serde_json`, has the occlusion and
a ball reads open in at least nine tenths of its baked texels.

**Measured** (release, four cores, a 24 mm cube at a quarter millimetre
with a slot, decimated to 28 triangles, 1024 texels): the colour bake 0.12
s, the packed picture 0.25 to 0.29 s. The occlusion is most of that: six
rays of four steps a texel.

**Not built:** the normal map, which a decimated GLB wants most and which
needs tangents written beside the normals. Built in 10.7.

### 10.7 Built, 2026-11-26: the normal map

`hani-core/src/io/export/normal_map.rs`. A GLB's third picture is the
sculpt's surface direction in the frame of the triangle under each texel,
so that a mesh thinned to a few thousand triangles is lit as the model is.

**The frame is written, not assumed.** glTF builds a texel's frame from a
vertex's `NORMAL` and `TANGENT`, the bitangent `cross(normal, tangent) *
w`. A file without `TANGENT` has its frame made up by the viewer, by
MikkTSpace, which a bake would have to match exactly. So `tangents` works
one out for each pairing of a position with a place on the picture (the
glTF vertex): the way `u` runs across the triangles round it, made square
to the normal, with `w` the sign that makes the bitangent run the way `v`
does as glTF reads the picture, from its top left down. The writer puts it
in every body's mesh as `TANGENT`, and the bake uses the same tangents,
interpolated across each triangle as a viewer interpolates them. Each
texel's point is stepped onto the surface as every bake here is, and its
normal is the field's gradient there.

Tests: the tangents are unit, square to their normals, and run the way the
picture's `u` and `v` do; on a ball rippled finer than its thinned
triangles, a texel decoded through the frame a viewer builds gives back
the field's normal to within 0.995 in cosine, and at least a quarter of
them lean off the mesh's own normal (the first fixture, a plain ball, had
none that leaned: a smooth ball thinned is still lit right by its own
normals, so it carried nothing to check); the GLB names the normal picture
and reads back a tangent a vertex; the application's GLB of a ball at full
detail is near the flat blue.

**Not checked:** against the Khronos validator, which could not be run
here, or in a viewer, for want of one; that is the first thing to do with
a file from this writer anywhere it can be. The cost of the bake was not
measured; it is a gradient a texel, which is less than the occlusion's
twenty-four samples.

---

## 11. Priorities

### 11.1 The order

Ranked by value to the sculpt, print, paint loop, times certainty, over cost,
subject to what depends on what. Sizes are **estimates in working weeks for one
person with AI assistance**, and each is replaced by a phased plan with
measured baselines when its milestone opens.

| Rank | Milestone | What ships | Size | Why here |
|---|---|---|---|---|
| 1 | **S0 Groundwork** | Brush engine (no behaviour change), `SparseField`, form pyramid, signals, cavity shading toggle, branch and CI hygiene | 2 to 3 | Everything stands on it. Zero user-facing risk. Cavity shading is a visible win by itself |
| 2 | **S1a Decimated export** | Tolerance in mm, field verified, slot boundaries held, report | 2 | Smallest, independent, fixes a pain that exists today, prerequisite for S5, upstream candidate |
| 3 | **S1b Parting with keys** | Plane part, four key kinds, auto placement, clearance, preview | 2 to 3 | Independent. The engine makes it nearly free. Upstream candidate |
| 4 | **S2 Mini painting** | Paint recipes and the rack (done), gated drybrush and sponge strokes, fills, zenithal and broad occlusion, paints to filaments, PLY | 5 to 7 | The headline. Largest. Needs S0's signals and gates |
| 5 | **S3 Brush engine, surfaced** | Alphas, drag rect, displace, dynamics curves, new operators, presets | 3 to 4 | The refactor is done in S0 and exercised by S2; this exposes it |
| 6 | **S4 Form tools** | Bulk and slim, form smooth, posed transform, detail gain | 3 | Needs the pyramid. High value, one real unknown (resample blur) |
| 7 | **S5 Unwrap and bake** | Charts, packing, bake, OBJ+PNG, GLB | 3 to 4 | Needs S1a and S2. Newest mathematics. Only matters once there is paint to carry |
| | **S6 Backlog** | Section 12 | | |

**About 21 to 26 weeks in sequence (estimate).** S1 and S2 do not depend on
each other, so with two streams of work the print track and the surface track
run side by side after S0.

```mermaid
flowchart LR
    S0["S0 Groundwork<br/>seam, pyramid, signals,<br/>cavity shading"]
    S1a["S1a Decimated<br/>export"]
    S1b["S1b Parting<br/>with keys"]
    S2["S2 Mini<br/>painting"]
    S3["S3 Brush engine<br/>surfaced"]
    S4["S4 Form tools<br/>volume with detail"]
    S5["S5 Unwrap, bake,<br/>textured export"]

    S0 --> S2
    S0 --> S4
    S0 -. "signals for<br/>seam hiding" .-> S5
    S1a --> S5
    S2 --> S5
    S2 --> S3
    S0 --> S3

    classDef print fill:#dbeafe,stroke:#1d4ed8,color:#0b1b3a
    classDef surface fill:#fde7c7,stroke:#b45309,color:#3a1d05
    classDef base fill:#e5e7eb,stroke:#374151,color:#111827
    class S0 base
    class S1a,S1b,S5 print
    class S2,S3,S4 surface
```

Grey is groundwork, blue is the print track (and upstream friendly, except S5),
orange is the surface track. S1a and S1b have no arrow into them from S0: they
can start on day one.

### 11.2 Why not painting first

It is the feature with the most words in the request, and it is ranked fourth.
Three reasons:

1. **It cannot start without S0**, and S1a and S1b can. They are useful weeks
   that are otherwise idle.
2. **S1 is where the risk is lowest and the proof is cheapest.** Decimation and
   parting are verified by counting edges and measuring millimetres. Painting
   is verified by looking, which this repository has learned to be careful
   about (`CONTRIBUTING.md`, "a green-but-dead interaction twice").
3. **S1 is the part upstream might take.** Landing it first, cleanly, on new
   files, keeps that door open and keeps the fork's diff small while the larger
   work is still moving.

If the preference is the headline first, S2 moves up to rank 2 and nothing else
changes; the dependency graph allows it.

### 11.3 The first three increments

1. **The brush engine, held to the brush.** *Done, 2026-11-22.* Every stamping
   kind, falloff, pattern, direction, pressure, mask state and mirror through
   both paths, same field and same undo entry bit for bit; eight mutations of
   the engine run against the test, six caught and two shown to be equivalent.
   A recorded hash was the first idea and was dropped: the patterns take roots,
   so a hash is a statement about one machine.
2. **The form pyramid, the cavity signal and crease shading.** *Done,
   2026-11-22* (sections 5.2 to 5.4). The pyramid is distance fields rather
   than coverage; the cavity signal is measured at mesh time and cached
   nowhere; *show creases* is the first thing in this plan a user can see.
3. **Decimation phase 0:** measure what export costs today (triangles, bytes,
   seconds, slicer load time) at three voxel sizes, so the milestone's claims
   have a baseline.

---

## 12. What this plan deliberately does not do

Each with the reason, and the trigger that would reopen it.

- **Paint layers.** A full coverage layer costs as much memory as the geometry
  it sits on (+100% of the field, section 8.2), so a six layer stack on a real
  model is past the ceiling. The first version is one buffer, as a real
  miniature is, with a deep undo. *Trigger:* a measured compact paint brick
  (surface cells only, estimated at 20x smaller) makes layers affordable.
- **Sculpt layers.** Still out, for the build spec's reasons.
- **A paint lattice finer than the field.** Section 8.6. *Trigger:* someone
  painting freehand detail on a body whose geometry does not need the voxels.
- **Adaptive extraction straight from the field** (octree dual contouring)
  instead of decimating a uniform mesh. It could recover the sharp edge of a
  cut that surface nets rounds. Crack free adaptive contouring is intricate,
  and decimation gets most of the triangle saving for a fraction of the risk.
  *Trigger:* cut edges that measure visibly rounded in a print.
- **Quad remeshing and edge flow.** Not what decimation is.
- **Pigment flow simulation.** Section 8.6.
- **Hollowing with drain holes.** It needs distances deeper than the band,
  which is a separate piece of machinery. Adjacent to parting and worth doing;
  not in this plan.
- **Insert mesh brushes.** Alphas and drag rect cover stamped surface detail.
  Stamped *solids* stay out.
- **Radial symmetry, GPU compute for edits, tablet builds.** Unrelated to the
  six asks.

---

## 13. The branch, and living beside upstream

**Severed, 2026-11-26.** The maintainer: *"Stop worry about upstream. I am
gonna sever the repos"*, and then *"we can merge to main"*. HaniSculpt is
its own repository (`DanielJoyce/hanisculpt`), no longer a fork, and
`feature/studio` was merged into `main` the same day. Later that day the
maintainer moved the work to `main`: *"Let's switch to main trunk
development. Studio branch can be retired going forward."* Pull requests
go into `main` from then on, and `feature/studio` takes nothing more. What
follows is how the branch lived beside upstream until then, kept as the
record.

```mermaid
gitGraph
    commit id: "upstream a2bf0eb"
    branch "feature/studio"
    checkout "feature/studio"
    commit id: "STUDIO-PLAN"
    branch "studio/s0-brush-seam"
    checkout "studio/s0-brush-seam"
    commit id: "equivalence harness"
    commit id: "seam, bit identical"
    checkout "feature/studio"
    merge "studio/s0-brush-seam"
    checkout main
    commit id: "upstream moves"
    checkout "feature/studio"
    merge main id: "weekly sync"
    branch "studio/s1a-decimate"
    checkout "studio/s1a-decimate"
    commit id: "baseline"
    commit id: "decimate"
    checkout "feature/studio"
    merge "studio/s1a-decimate"
```

- **`main` mirrored upstream** (`MakerViking/brokkrsculpt`) and carried nothing
  of this plan, until the repositories were severed on 2026-11-26.
- **`feature/studio` is the long-lived integration branch.** It is merged into,
  never rebased, because it is published and other branches hang off it.
- **Each increment is a topic branch** (`studio/<milestone>-<name>`, or a
  session branch) merged into `feature/studio` by pull request.
- **`main` is merged into `feature/studio` weekly.** Small and often: a fork
  that syncs monthly does not sync.

**CI.** `ci.yml` runs on pull requests and on pushes to `main`
(`.github/workflows/ci.yml:4-7`), so a pull request into `feature/studio` is
checked with no change. `release.yml` fires only on `main`
(`.github/workflows/release.yml:28-30`), so this branch can never publish a
build to the beta channel by accident.

**Keeping the diff mergeable (D6), as rules:**

- New features are new files: `export/decimate.rs`, `part.rs`, `paint.rs`,
  `pyramid.rs`, `signals.rs`, `sparse.rs`, `uv.rs`, `bake.rs`, and in the
  application `app/paint.rs`, `app/part.rs`, `app/export_panel.rs`.
- `app.rs`, `volume.rs` and `brush.rs` take the smallest hooks that work.
  Where a hook into a hot upstream file is unavoidable (paint must be read by
  `mesh_brick`; the sweep through `rotated`, `shifted`, `warped`), it is one
  call into a new module.
- No reformatting, renaming or refactoring of upstream code for taste.
- House conventions hold: SPDX header on every new file, no em-dashes in
  prose, fish for any shell command, warnings before command blocks.

### How it is tested, from 2026-11-23

Decided by the maintainer on that day, in these words: *"let's move off
mutation testing it seems to eat a lot of time and this isn't aerospace
software. Let's go with integration testing, property testing where needed,
and debug/test time contracts (use contracts crate)."*

Up to and including the painting engine's brush (section 15.9, P3), each
stage was mutation tested by hand, and its account says so. That stopped
there. It found real gaps, and it cost hours of machine time a stage. From
here a stage is held by three things, and its account says which it used:

1. **Contracts**, on the function they are about. What it requires of its
   caller and what it promises, as `#[debug_requires]`, `#[debug_ensures]`
   and `#[debug_invariant]` from the `contracts` crate. Checked in every
   debug build and so in every test run that is not asked to be a release
   one, and compiled out of a release build entirely: a stamp costs what
   it cost. `#[test_ensures]` for a promise too dear to check outside a
   test. A contract is for what must be true whoever calls: an index in
   range, a result in its range, a count that only grows, paint stored the
   way paint is stored.
2. **Property tests**, with `proptest`, where there is a rule that holds
   for every input and a hand-picked case would be the author's own idea of
   the input twice over: a file that comes back as it went in, a move and
   its inverse, a stroke that does not care what order its stamps came in,
   an undo. Not everywhere. A thing with three cases gets three cases.
3. **Integration tests**: the thing done the way a user does it and the
   result looked at where a user would see it. Messages and pointer events
   through the application, a file written and opened again, a frame
   rendered and its pixels read. These were always here, and are now the
   main thing.

Unit tests on worked fixtures stay where they say something the other
three do not, which is mostly "this number, for this reason".

What a stage runs before it is merged: `cargo fmt`, clippy with warnings
as errors, the core suite in the **dev** profile (a minute, with every
contract and debug assertion live) and again in release, the gpu suite and
the app suite.

### Seeing it run without a screen

Every panel on this branch was built and tested without anybody seeing it,
which is how a preset's name came to have 74 pixels to wrap in. On
2026-11-23 the application was run on a virtual display and looked at, and
this is how, for whoever next works on it from a machine with no screen:

```text
Xvfb :99 -screen 0 1500x950x24 &
DISPLAY=:99 WAYLAND_DISPLAY= HOME=<a scratch directory> ./target/debug/hanisculpt &
DISPLAY=:99 xdotool mousemove 935 388 click 1        # press a button
DISPLAY=:99 import -window root shot.png              # look
```

It wants `libxkbcommon-x11` installed (winit panics without it), a software
Vulkan (lavapipe), and `show_on_startup = false` in the scratch home's
`hanisculpt/welcome.conf` to get past the welcome screen. A scratch
`HOME` keeps it off anybody's real config. Keys do not arrive, there being
no window manager to give the window focus; the pointer and the wheel do.
File dialogs do not open, so export was not driven this way.

**What looking found.** Two faults of layout, both fixed: a button to
forget each preset left the names too narrow, so there is one *Forget* for
the lit preset; and "Drybrush" ran into the edge of a quarter of a row, so
the four touches share the row by the length of their names. And one limit,
now in 8.6: fill on features a voxel or two tall. Everything else did what
its tests said: the row of rivets follows the drag and faces along it, a
wash pools round each rivet, a fill stops at a rivet's bevel, a preset
lights when the brush matches it.

---

## 14. Risks and open questions

| Risk | Likelihood | What contains it |
|---|---|---|
| The brush seam costs the stamp budget | Medium | Equivalence and the benchmark gate land before anything depends on the seam. If it cannot hold 4 ms it is redesigned, not waved through |
| Paint memory surprises a user on a large model | High | Demand predicted and refused by name before every global operation; priming is free; the limit is documented |
| The paint sweep misses one transform and silently drops colour | Medium | One failing-without-it test per transform, the discipline `colour.rs` already records |
| Trilinear blur makes the form tools disappointing | Medium | Measured first in S4; cubic sampler is the planned fallback |
| Upstream refactors `app.rs` or `brush.rs` under the branch | Certain, eventually | Weekly sync, additive files, thin hooks |
| The shader preview and the CPU bake of a wash disagree | Medium | One table driven test evaluating both |
| Unwrap quality is poor on organic shapes | Medium | It only has to be good enough for a bake nobody edits by hand; a library is evaluated first |
| The plan's estimates are wrong | Certain | Each milestone opens with a phased plan and a measured baseline that replaces them |

**Questions for the maintainer of this fork.** None blocks S0; the plan
proceeds on the stated default for each.

1. **Upstream.** Offer S1 (and later S4) to `MakerViking/brokkrsculpt` as pull
   requests, or keep everything on the fork? *Default: build them so they could
   be offered, and decide when S1a is done.* **Answered 2026-11-26:** neither;
   the repositories were severed and HaniSculpt is its own project.
2. **Order.** Print track first, as ranked, or painting first (section 11.2)?
   *Default: as ranked.*
3. **Build or depend** for decimation and unwrapping. *Default: in house, with
   an external crate as a test oracle only.*
4. **One paint buffer, no layers, in the first version.** *Default: yes.*
5. **Paint resolution tied to the voxel size in the first version.** *Default:
   yes.*
6. **Names.** `feature/studio`, milestones S0 to S6, "Studio" for the effort.
   *Default: as written; all three are one search and replace.*

---

## 15. The painting engine (milestone P)

Decided on 2026-11-23, by the maintainer, in one line: *"Don't worry about
filament painting. Pull that out if it simplifies things. I want a real
painting engine."*

### 15.1 Why section 8 is not one

Section 8 was built on upstream's filament painting, because the north star
was a printer with a handful of spools. A voxel there holds a **slot**: one
byte that names one of a few recipes, and the recipe holds the colour, the
wash and the highlight (section 8.2). That gets a miniature painted quickly,
and it is the wrong shape for a painting tool:

- There is no colour under the brush. There is a rack, and the brush picks
  from it. Painting a new colour means mixing a new paint first.
- Nothing blends. A voxel is in one slot or another, so there is no soft
  edge, no opacity, no thin coat over a thick one.
- A wash or a highlight belongs to the recipe and covers everything in the
  slot. It cannot be put where the brush goes and nowhere else.
- A stroke cannot be half strength. Section 8.3's *Loaded*, *Drybrush* and
  *Sponge* are gates on whether a voxel changes slot, and no more.

### 15.2 What a voxel holds now

Four bytes: a colour, sRGB, and a **coverage**. Coverage 0 is bare clay and
is always stored as four zeroes, whatever colour it was last given, so that
"is this painted" is one comparison and a wiped body compares equal to one
never painted. Coverage 255 hides the clay entirely. Between the two the
clay shows through, which is what a thin coat is.

Straight alpha, not premultiplied: an eyedropper reads back the colour that
was painted, at any coverage, and eight bits of colour are not lost at low
coverage.

It lives in a `PaintField` beside the mask and the slots, in the same sparse
bricks (`paint/field.rs`). A brick that is one value throughout is 4 bytes; a
brick with a different paint in every voxel is 131,072 (32,768 voxels of 4
bytes). Only voxels in the narrow band can be painted, as with the slots, so
a painted ball costs its shell and not its volume.

Upstream's slot field is left exactly as it is. It is upstream's code, under
upstream's tests and golden files, and it is what a 3MF's `paint_color`
reads. Section 15.7 says what becomes of the recipes built on top of it.

### 15.3 A stroke is a layer, laid once

The brush does not blend into the surface at each stamp. A stroke that did
would compound: where two stamps overlap the paint would go on twice, a slow
stroke would be darker than a fast one, and at 8 bits a soft stroke of a
hundred stamps is a hundred roundings.

Instead, when a stroke begins the paint it is about to touch is **locked**
(copied aside, brick by brick, as the Move brush already locks the field).
Through the stroke each voxel keeps only a **coverage**: the most any stamp
has given it. What the voxel holds is then always

    blend(what it held when the stroke began, the brush's colour,
          coverage x opacity, the mode)

computed from the locked paint, not from the last stamp's result. Going over
the same place twice in one stroke changes nothing. Going over it in a second
stroke adds a second coat. That is how a real brush with one load of paint
behaves, and it is how every painting program worth using does it.

*Changed 2026-11-25.* The most alone left a paler seam between a pass and
a return laid beside it, and a pale wedge inside a turn, seen by the
maintainer: each is reached only by the brush's soft edges, and the most of
two soft edges is less than either middle. The coverage is now the larger
of the most and what the stroke has deposited as it travelled (each stamp
its reach times the distance moved, a straight pass's middle line being one
coat), held to one coat. A click is still the falloff; going back over
paint in the same stroke still never passes a coat, and now fills the soft
edges where the passes overlap. See `paint/stroke.rs`.

The blend is done in linear light and stored back as sRGB: red over green at
half coverage is the olive it would be on a palette, not the brown that
averaging the bytes gives.

### 15.4 The modes

One brush, one colour, an opacity, and a mode. The gates of section 8.3 are
kept, because they were the good part, and they now scale coverage and no
longer decide a slot.

| Mode | What it does | How |
|---|---|---|
| **Paint** | Covers | Colour over what is there, by coverage |
| **Glaze** | Tints without hiding | Multiplies what is there by the colour, as a transparent film does. Leaves bare clay tinted |
| **Wash** | A glaze that runs into the recesses | A glaze whose coverage is scaled by the fine cavity signal (section 5.3): full in a crease, little on a flat, none on a ridge |
| **Drybrush** | Catches the raised edges only | Paint whose coverage is scaled by the ridge side of the same signal |
| **Sponge** | Stipples | Paint whose coverage is cut by a cellular noise in object space |
| **Erase** | Back to clay | Coverage down, colour kept |

And an **eyedropper**: the colour under the pointer becomes the brush's.

### 15.5 Seeing it

The mesh already carries a slot for each vertex. It carries the four bytes of
paint as well (`BrickMesh::paint`, filled at mesh time and free for a body
with no paint). The shader lays the paint over the clay, or over the slot's
recipe where there is one, by its coverage. Interpolated across a triangle,
which is the softness the slots could never have: a slot is flat-shaded by
necessity, because the number between slot 2 and slot 3 means nothing.

### 15.6 Getting it out

The bake of section 10.2 samples the paint field at each texel and each
vertex, trilinearly, so a PLY, an OBJ with a picture and a GLB all carry
what was painted. For a 3MF, which can only name a filament, each vertex
that is at least half covered takes the nearest of the loaded filaments.
(This said the export would also report how far off the worst of them was.
It does not, and nobody has missed it yet.)

### 15.7 What becomes of the recipes

They are retired, in the last stage and not before the brush that replaces
them is in hand. A document saved with recipes opens with each slot's own
colour, wash and highlight laid into the paint field, voxel by voxel, by the
same arithmetic that drew them, so nothing that was painted is lost. The
*Mix paints* editor goes. The rack stays as what it should have been: a
palette of colours to pick from, and the list of filaments for a 3MF.

### 15.8 The limits

- **A voxel is the smallest thing that can be painted.** At 0.1 mm that is
  finer than a nozzle and coarser than a texture painter expects. Tying paint
  to the lattice is what makes it survive every edit for free.
- **Paint does not follow a sculpting stroke** that grows new surface: the new
  surface is bare. It follows the Move brush, a bulk, and every transform of
  a whole body. Sculpt, then paint. The slots have always had this limit.
- **Nearest, not blended, under a warp or a change of voxel size.** A blended
  sample would smear the edge between paint and bare clay into a halo of
  half-covered voxels each time.
- **No layers.** One coat of paint for each body. The stroke-as-a-layer of
  section 15.3 is within a stroke only.

### 15.9 The stages

| Stage | What | State |
|---|---|---|
| P1 | The storage: the field, every edit that must carry it, undo, the file | **Built**, 2026-11-23 (below) |
| P2 | The view: paint on the vertices, composited in the shader | **Built**, 2026-11-23 (below) |
| P3 | The brush: the locked stroke, the modes, the colour picker, the eyedropper, the fill | **Built**, 2026-11-23 (below) |
| P4 | The exports: bake, PLY, OBJ, GLB, and the nearest filament for 3MF | **Built**, 2026-11-23 (below) |
| P5 | Retire the recipes: convert old documents, remove the editor | Not begun, and waiting on a word from the maintainer (below) |

#### Built, 2026-11-23 (P1): the storage

`paint/field.rs` and `paint/file.rs`, and one or two lines in each upstream
file that has to know.

**The field.** `PaintField`, `PaintBrick`, and `Volume::edit_paint`, which
offers each voxel of the narrow band in a box, with its world position, what
it holds and the protection there, and stores what it is handed back. A
saturated brick is never opened. A stroke that leaves a brick as it found it
leaves no brick.

**Everything that moves a body moves its paint.** One test for each, each
failing without its line: duplicate, shift by whole bricks and by a part of
one, the 24 turns, a warp, a change of voxel size, a split by mask and into
islands, a merge, the Move brush, and a bulk (section 9). A merge takes the
incoming paint only where the incoming body has material; a split gives each
half only the paint on its own surface.

**Undo.** A fourth record in the open stroke, beside the field, the mask and
the slots: each paint brick as it was before the stroke first changed it. A
stroke that changes paint and nothing else is a stroke, and undoes and
redoes. Paint counts toward what a body weighs and toward what the history
holds.

**The file.** A tail of its own after the paint table's, `BRKRGBA1`: for each
body, each brick as one value, as runs of equal values, or whole, whichever
is smallest. The bytes do not depend on the order the bricks were made in. A
file with no paint gains no bytes, and a build from before this skips the
tail. Read on the same terms as the table: a tail that is cut short, claims a
length the file does not have, or will not decode costs the paint and never
the sculpt. Measured on the fixture, a 40 voxel ball with a flat coat on one
side and a different paint in every voxel of the other: 106,938
painted voxels in 32 bricks are 4,194,304 bytes in memory and 448,080 in the
file, about a ninth.

Fuzzed: 3,000 damaged copies of a real section (bytes changed, bits flipped,
cut short, bytes inserted, half of them aimed at the first 400 bytes where
the counts and kinds are), none of which may panic. The control is that both
ends of the reader were walked: more than 200 of them must still read, and
more than 200 must be refused.

**Mutation testing.** 95 mutants across the field, the file, and every hook
in a file that was already here. 65 were caught as first written. The 30
that were not each pointed at something: 22 at a fixture that could not see
the difference (a merge whose incoming bricks held no bare voxel beside a
painted one, a split whose pieces were too far apart for one's band to reach
the other's bricks, a lattice of 1 mm where millimetres and voxels are the
same number, a drag too short for half of it to be told from all of it, an
undo judged by what the stroke before it had marked), one at code that did
nothing (a merge collapsed bricks the end of the stroke collapses anyway,
which is gone), and 7 at the compiler, below. With the tests those asked
for, the 94 that remain are all caught.

**A thing found on the way: the release build can stall.** Seven of the
mutants, and then one ordinary edit, sent `rustc` into a single optimiser
thread for more than ten minutes on a build that takes forty seconds: LLVM's
InstCombine, on one function of the test crate, by a debugger's account of
the stuck thread. It depends on what gets inlined where and comes and goes
with unrelated edits. Nothing in the paint code causes it, and the whole
core suite builds and passes in release as committed. The mutation runs
moved to the dev profile, which does not stall, is quicker to build, and
also has the debug assertions on: two test fixtures of this stage merged
outside a stroke, which only a debug build refuses.

#### Built, 2026-11-23 (P2): the view

A vertex carries its paint to the GPU, and the shader lays it over what is
under it.

**The buffer.** The pool's attribute buffer goes from four bytes a vertex
to eight: the mask, the slot and the cavity as before, and then the paint
as it is stored. One buffer and one upload, so the two cannot be out of
step. It costs 44 MB more for each pair of buffers, 616 MB a pair where it
was 572, whether or not anything is painted. A buffer of its own, made
only when a body is first painted, would save that for people who never
paint and was not thought worth a second thing to keep in step.

**The shader.** The paint is turned into linear light and multiplied by its
coverage in the vertex stage, before it is interpolated. Bare is stored as
black with no coverage, so a triangle that runs from paint to bare would
otherwise fade out through a darkened version of the paint. By arithmetic
and not by measurement: half way across such a triangle, a paint at level
150 over its own colour would draw at 131. Then over the clay, or over the slot's recipe where there is one, by coverage.
Lit by the light on the clay under it, as a slot's colour is, and drawn
flat by the same switch. With the paint view off it is not drawn. A
thumbnail draws it whatever the view says, as it does a slot.

`a_bodys_paint_is_drawn_over_what_is_under_it_by_its_coverage` renders each
of those and reads the pixels back: a full coat is the colour painted to
within 4 levels of 255, and a dark one to within 2; half a coat over a
slot's blue is half way between the two in linear light, which is neither
colour and is not the average of their bytes; paint of the recipe's own
colour on half a ball is one colour all over, edge and all; lit paint is
the picture a filament of that colour gives, and the same picture whatever
slot is under it.

The decode is the engine's own curve, toe and all, held the way the cavity
decode is: the shader's lines, and those lines transcribed and run against
`paint::linear` for every byte. The toe cannot be held by a picture. At
eight bits it is within a level of the curve carried on down.

One thing tidied on the way: the slot's colour and the paint are lit by one
term, taken once from the clay, where the slot used to work its own out.

**Mutation testing.** 17 mutants: 13 against the shader and 4 against the
upload. 14 caught as first written. The other three were the toe and a
power of 2.2 in place of the curve, which got the test above and a dark
coat to judge by, and a paint lit by whatever is under it, which got the
picture of a coat over a slot. All 17 are caught.

#### Built, 2026-11-23 (P3, the engine of it): the brush

`paint/stroke.rs`. Not on the panel yet: that is the next thing, and until
then nothing in the application calls this.

**The stroke is a layer**, as section 15.3 said it would be. A
`PaintStroke` keeps one byte for each voxel it has touched: the most any
stamp of the stroke has given it. A stamp that would give a voxel no more
than it has leaves it alone. One that gives it more lays the pigment over
what the voxel held **before the stroke**, and not over what the last stamp
left.

What a voxel held before the stroke did not need keeping: the open undo
record already holds each brick as the stroke first found it.
`Volume::edit_paint_over` hands that to the edit beside what the voxel
holds now, and costs nothing that undo was not already paying.

**The arithmetic** is `laid(before, pigment, amount)`, in linear light,
straight alpha in and out.

| Mode | Colour | Coverage |
|---|---|---|
| Paint | The pigment over what is there, each by its share | Adds as two films do: `a + c(1 - a)` |
| Glaze | What is there times the pigment, by how much film there is. Over bare clay, a thin coat of the pigment itself, half of what paint would leave | Unchanged over paint |
| Erase | Kept | Down by the amount |

Nothing laid is what was there to the bit. That needs the round trip
through linear light to be exact, and it is: every byte comes back as
itself, which a test holds for all 256.

**What scales a stamp**: the brush's falloff, so a brush has a soft edge
for the first time; the pen's pressure; the mask, in proportion, where a
slot could only be held off or not; a pattern, as a weight where a slot
had a stencil; and what the brush catches.

**What the brush catches** is section 8.3's gates, kept, and made to answer
with how much and no longer with yes or no:

- *Wash*: the recesses. All of it in a full crease, 0.3 of it on a flat,
  none on a full edge. Measured on a slot cut into a cube: 0.8 or more at
  the foot of the walls, 0.3 on the floor, under 0.1 on the lips.
- *Drybrush*: what stands up into the brush, heaviest on the sharpest of it
  and fading down its sides, more on the side the brush comes at, in
  bristle lines, and running out along the stroke.
- *Sponge*: specks, at its density of a flat, each with a rim about a voxel
  wide.

As with the slots, a voxel takes what the surface under it takes, all the
way through the band, so sculpting a voxel deeper does not shuffle the
speckle; a mirrored stamp lays the mirror image, specks and bristles and
all; and stamps of one stroke agree about what they share.

**What it costs**, measured in release on one core of the build container
with `what_a_stamp_of_paint_costs`. Runs differ by about a fifth.

| Radius | Loaded, every voxel new | Loaded, along a stroke | Wash, drybrush or sponge |
|---|---|---|---|
| 12 voxels | 0.22 ms | 0.19 ms | 0.4 to 0.5 ms |
| 40 voxels | 2.7 ms | 1.2 ms | 5.8 to 6.7 ms |
| 50 voxels (5 mm at 0.1 mm) | 5.1 ms | 3.2 ms | 11 to 15 ms |

"Along a stroke" is twenty stamps a quarter of a radius apart, which is
what painting is: most of what a stamp covers, the one before it has
covered already, and is left alone. A brush that asks about the surface
costs what the same brush cost for a slot (section 8.3), and for the same
reason: the curvature under it.

Tried and kept, for a modest gain: the pigment made ready once a stamp, and
both ends of the sRGB curve from tables. The table that encodes is exact
and not approximate, held against the curve at every level's own threshold,
a step either side of it, and 800,000 values between. Tried and dropped
before it was committed: a copy of each brick for the undo record on every
stamp, where the first stamp to change a brick is the only one that needs
it.

**Not here yet**: a flood fill of colour (the slot's fill reads "the same
slot as where I clicked", which has no meaning for colours that blend), and
the eyedropper, which is one line and belongs with the panel.

**Mutation testing.** 58 mutants: against the arithmetic, the stamp, the
catches, and the edit that hands a stroke what was there before it. 48 of
the first 55 were caught as written. Six of the other seven each pointed at
something a test did not look at (an opacity over one, a stamp that lays
nothing still being counted, a voxel off the surface asked about itself and
not the surface under it, the specks changing through the band, every
stroke streaked with the same bristles, a crease counted as raised by a
slot's sponge) and got the test. The seventh was a check for a brush of no
size, which nothing is ever within, and is gone. Four more were written
when the edit moved, for the hooks that moved with it. All 58 are caught.

Mutants not written, because they change the time a stamp takes and
nothing else: the one early way out of a stamp, for a voxel outside the
brush or wholly protected, and the undo copy being taken for every stamp
where once a brick will do.

#### Built, 2026-11-23: contracts and properties on what is there

The first stage held the new way (section 13), and the engine built so far
brought under it.

**Contracts** on the functions of `paint/field.rs`, `file.rs`, `stroke.rs`
and `touch.rs`. Among them: paint is written as it is stored, and a voxel
written reads back; a box edited is inside its brick; a collapse leaves no
brick of nothing; a mesh gets one paint for each cell; a section read is a
field for each body or no fields; what is laid is stored as paint is, an
eraser adds no coverage and paint takes none off; a share of a wash, a
drybrush or a sponge is a share; and what a stroke has covered, it has
covered. One test breaks one on purpose and reads its name back, so that
the contracts being live is itself tested.

**Properties**, in `paint/properties.rs`, fifteen of them:

- Of the arithmetic: nothing laid changes nothing; coverage moves one way;
  more of a stroke is never less of its effect; a full coat is the colour;
  the opacity is a scale on the amount; a glaze never lightens.
- Of the file: any fields come back from their section as they went in and
  as the same bytes each time; no bytes at all make the reader do anything
  but answer, nor a real section with some of its bytes changed.
- Of moving a body: there and back is no move, a turn and its inverse is no
  turn for each of the 24, and after either every voxel holds what the
  voxel it came from held.
- Of a stroke: it is its stamps in any order and any of them laid twice,
  for any pigment over any paint and whatever the brush catches; and
  undone it is what was there, and done again it is the stroke.

All of it passed as first written, which after three stages of mutation
testing is what should happen. The whole core suite is 975 tests and a
minute in the dev profile.

#### Built, 2026-11-23 (P3, on the panel): the colour brush

`app/painting.rs`, and five small hooks in files that were there. The paint
brush now lays colour. Painting by filament slot is behind the second of
two buttons at the top of its block, *Filaments*, untouched, until the
exports read the paint and an old document's slots are laid into it (P4
and P5).

What the panel offers: *Paint*, *Glaze* or *Erase*; *Loaded*, *Wash*,
*Drybrush* or *Sponge*, with the drybrush's and the sponge's own settings as
they were; the colour in hand, from a range of 24, three sliders, or *Pick
from model*; its opacity; the brush's falloff, which a slot had no use for;
*flat colour, no light*; and *Coat the body*. Ctrl or alt takes paint off,
as it unpaints a slot. Taking a colour with the eyedropper paints nothing
and is not a step of the undo history.

**The footprint changed once it was seen on a screen.** As first built the
brush was a ball about each stamp. In the application a stroke came out
hatched at the scale of the lattice: a voxel a layer under the surface is
further from the middle of a ball than the one above it, takes a little
less, and neighbouring vertices of the mesh read from different layers. The
brush is now a disc pressed onto the surface and swept from each stamp to
the next (`stroke::Sweep`): how much of it a voxel is under is measured
across the surface, along the stamps' own normal, to the path between them.
Every voxel on a line through the band takes the same, to the bit, and a
fast stroke is a stripe and not a string of beads. The pen's pressure runs
evenly along each sweep where it stepped at each stamp.

**What the property test found.** "A path is the same paint whichever way
it is walked" failed three times while the sweep was being written, each
time shrunk to two stamps: a sweep took its pressure from the stamp it
arrived at, so the direction chose the pressure; a stamp that had not moved
took the pressure of whichever stamp came first; and on a curved surface
the path's ends were set down along the path's own axis, which is a
compromise between the two, and not along their own. All three are fixed,
and the third is why each stamp is set down square to the surface where it
is as well as swept to. A drybrush is left out of that property, and says
so: its bristles lie along the stroke, and a real one is the same.

**Held by**, in the way of section 13: contracts on the sweep (a brush of
some size, a distance, a pressure in its range); that property; and eight
integration tests that drive the application by messages and pointer
events and look at the body's paint afterwards. A drag lays the colour in
hand with a soft edge on the paint and on nothing else, and is one undo. A
stroke that goes over itself at half opacity leaves 128 of 255 at most, and
a second stroke 192. Ctrl and *Erase* take paint off and lay no colour.
The eyedropper takes a colour, paints nothing, and leaves the history as
it was. *Coat the body* goes by the opacity and the mask. The touch chosen
is the touch laid. *Filaments* paints slots as before. And every state of
the panel draws.

Looked at as well as tested: the picture in the README is the application,
painted with the pointer.

**What the sweep cost.** Measured again with `what_a_stamp_of_paint_costs`,
in release on one core, runs differing by about a fifth. The table under
the engine above is the ball it was first built as, and this is the brush
as it now is:

| Radius | Loaded, every voxel new | Loaded, along a stroke | Wash, drybrush or sponge |
|---|---|---|---|
| 12 voxels | 0.30 ms | 0.35 ms | 0.5 to 0.6 ms |
| 40 voxels | 4.1 ms | 2.3 ms | 7.9 to 9.9 ms |
| 50 voxels (5 mm at 0.1 mm) | 5.6 ms | 5.1 ms | 13 to 14 ms |

About twice what a ball cost along a stroke, where the footprint is most of
the work: each voxel is measured against the path and against the brush set
down at its end, and the box a stamp walks is longer by the step. A stamp
that has not moved is measured once. Paid for a stroke with no hatching in
it. The largest brush on the finest lattice is over the 4 ms a stamp is
meant to keep to, and that is owed.

**Not here yet**: a fill of colour, which the plan owes; and the exports,
which are P4. Until P4 the README says in bold that painted colour is not
in what is exported.

#### Built, 2026-11-23 (P4): the exports

Painted colour is in every file that carries colour. Three additions to
`paint/bake.rs` and one line in the application, because every export
already took its colours from the one bake.

- `PaintField::sample`: the paint at a point between voxels, blended from
  the eight round it, as light already multiplied by coverage, for the
  shader's reason: bare is stored as black, and a blend of straight
  colours across the edge of a patch would darken the paint on its way
  out.
- `Bake::over`: what a slot comes to, with that laid over it by its
  coverage. The shader's compositing line again. `surface_colour` (a
  texel) and `vertex_colours` (a PLY) both end in it, so an *OBJ+PNG*, a
  *GLB* and a PLY carry the paint. A body with no paint pays nothing.
- `Bake::printed_slots`: for a 3MF. A vertex at least half covered prints
  in the loaded filament nearest the colour it was painted, by the
  "redmean" distance the paints already use, and one less covered prints
  as its slot says. The nearest voxel's paint and not a blend, so that the
  rim of a patch is not sent to whichever filament is nearest the colour
  between. A glaze or a thin coat does not change what prints: a machine
  with four spools cannot print a tint.

**A hazard found on the way, and closed with a contract.** A test here laid
a stroke at 0.3 opacity and found vertices more than half covered. It had
not opened an undo stroke, and what a voxel held before the paint stroke is
read from the undo record: with none open there is no "before", and each
stamp laid over the last one's result. The application always opens one.
Nothing said a caller had to. `PaintStroke::stamp_symmetric` now requires
it (`debug_requires(volume.is_recording())`), a debug build refuses a stamp
laid outside one, and thirty-odd stamps in the tests were bracketed to
match.

**Held by**: contracts on the sample (a coverage in its range, a colour no
brighter than its coverage); two properties (asked at a voxel a sample is
the voxel, and between voxels its coverage is between theirs); a core test
that strokes one face of a cube and judges every vertex of the export by
how far it is from the stroke, for the colours and for the filaments, over
clay and over a slot, at full opacity and at 0.3; and an integration test
that paints in the application, exports a PLY, an OBJ with its picture and
a 3MF, and reads the colour back out of each file.

#### Built, 2026-11-23 (P3, the last of it): a fill of colour, and the machine's filaments

**The fill.** *Fill* is a touch of the colour brush as it is of a slot's:
a click pours the colour in hand over the surface until something stops
it. What stops it is what stopped a slot's fill, the model's own creases
and edges at the sharpness the panel sets, and one thing more.

A slot's fill runs over "the slot where I clicked", which is the same slot
or is not. A colour is more or less like another, so a fill of colour is
told how alike is alike: *Runs over paint within N levels*, 32 until it is
changed, an eighth of the way from black to white. Within that of the
paint where it began, in colour and in coverage, it runs on; at paint
further off than that it stops. Bare clay is like bare clay. So a click on
a red panel repaints the red panel and stops at the blue one beside it
with no line between them, and a click on a shaded panel takes the panel
and its shading together.

In the engine it is the slot's flood, which did not change: `fill.rs` was
split into the flood (`Volume::flooded`, which is told what "the same as
where it began" means) and what is laid on what the flood reached. What
it reaches takes the pigment as a stroke at full strength would lay it: by
its opacity, in its mode, less what the mask holds off. So there is a fill
of glaze, and a fill of eraser.

**The machine's filaments** are a row of swatches above the range. A
filament's own colour, painted at full strength, prints in that filament,
because the nearest filament to a filament's colour is itself. With that,
painting in colour does everything painting by slot did for a filament
printer, which is what P5 was waiting to be true.

**Seen on a screen**: five touches in one row cut the end off "Loaded".
They are three and two.

**Held by**: a contract on the likeness (a paint is like itself); a
property of it (alike goes both ways, more tolerance is never less alike,
at the most everything is alike, at none only the same paint is); four
core tests, the first of which holds a fill of colour on a bare body to
exactly the voxels a fill of a slot reaches from the same click, for four
clicks and four settings of the lines; and an integration test that
clicks in the application: on a bare ball, on a stroke of blue across it,
and with the likeness opened right up.

#### P5, and a question for the maintainer

The plan said the recipes would be retired once the brush that replaces
them was in hand. It is in hand. What P5 would take out:

- *Filaments* on the paint brush, and with it painting by filament slot.
- *Mix paints*: the rack, the recipe editor, washes and highlights as
  settings of a paint, the zenithal undercoat.
- About 2,400 lines of `app/paints.rs` and their tests, the paint table in
  the project file, and the shader's recipe block.

What it would put in their place: on opening a document painted the old
way, each slot's colour, wash and highlight laid into the paint as
colour, once.

It has not been begun, for one reason: it removes things that work, and
the maintainer's words were "pull that out if it simplifies things". It
would simplify the panel (one way to paint) and the code. It would also
lose the one thing the recipes do that colour does not: a wash or a
highlight that can be turned up or down after it is on the model. Kept
behind its button it costs nothing and is in nobody's way. So it waits for
a yes.

#### Built, 2026-11-28: the rolling ball

Asked for by the maintainer, of the paint pictures: "The pooling / wash
effect still doesn't work well. Maybe AO is not a good proxy and we need
something else? The dry brush barely works at all. And the larger the
sponge the less it should get into crevices ( this might require a
physics simulation of some kind.)" With a photograph of speedpaint on
bottle toppers: every ridge pale, every fold deep, the run between them
smooth.

**What replaced what.** A Glaze, Wash or Contrast layer pooled by six
rays of occlusion; the drybrush, the sponge, the wash touch and their
previews read the field's curvature over one cell, times a gain. Both are
one signal now, Miller's tangent-sphere accessibility (SIGGRAPH 1994):
the closing of the solid by a ball. `shut` is how deep a point lies under
the ball rolled over the surface from outside; `convex` how convex the
surface, closed by a ball a quarter the size, is there at the ball's size (round two, below; round one
read how far a point stood out of the ball rolled round inside)
(`paint/ball.rs`). A film's crease is `1 - e^(-pooling shut / 0.5 mm)`
less eight tenths of `convex` (`occlusion::crease_of`): smooth,
saturating late, so a fine line goes dark by its depth and a fold by its
width. The drybrush's ball is half the brush's radius, two voxels at the
least, and what is convex at its size is raised; the sponge is the same ball,
and what it cannot reach is spared by as much as its foam does not give.
`Volume::occlusion_at` stays for the GLB's ambient occlusion, the
viewport's show-creases stays, and `paint/bake.rs` keeps its own rule
(it bakes a slot's wash and highlight, not a layer's pooling). The gain
is gone from the stroke and the panel; *Fill* and *Bake* keep theirs,
which are not this signal.

**The distance.** A ball asks the distance to the surface up to its
radius out, and the field holds it for three voxels. Tried and dropped,
measured: the form pyramid (section 9), whose levels are a low pass of
the solid and read a 2 mm trench under a 2 mm ball 0.61 mm deep where
the ball rests 1.23 mm above the floor; and a walk of the ball's centre
up the distance's gradient, which stalled on the middle plane of a slot
and read 1.11 and 1.57 mm for radii two parts in a hundred apart. What is
built (`paint/far_field.rs`): the nearest surface point at each node of
a lattice a quarter to an eighth of the radius apart, by jump flooding (Rong
and Tan 2006); then the points where that distance crosses plus and
minus the radius, flooded again, so each node holds the nearest place
the ball's centre can be. A point's depth is its distance to the nearest
of those its eight nodes hold, by its tangent plane for the first
stretch across it (exact on a plane), less the radius.

**Fresh.** A volume keeps one relief: not saved, not in undo, built when
first read, good until the field changes. A stroke reads it stale; its
end works it out again round the bricks it wrote (`FarField::patch`) and
puts together again the pooling layers near them. A test holds a patched
relief to one built whole from the edited field, to a hundredth of a
millimetre.

**Controls.** *Pooling reach* is the ball's radius, 0.25 to 4 mm, 1 unless
set; a `paint.conf` kept before reads as the same number. *Pooling* is 0
to 3, how fast depth turns into tone. The tooltips of *Catches* and *Into
recesses* say what they do now. No new setting.

**Measured.** In `PERFORMANCE.md`, "The rolling ball": on a figure 30 mm
tall at 0.1 mm a voxel a wash put together is about three times faster
(851 to 314 ms on one thread for 624 bricks), a sculpt stamp under a wash
twice as fast (33.4 to 16.7 ms), a gated stamp the same. Paid for: the
first read of a ball builds its lattice (0.3 s for the pooling's ball on
8 threads, 1.1 s for the 0.5 mm ball of a 1 mm drybrush), 17.6 MB for the
pooling's ball, and the end of a stroke that changed the shape (392 ms
for a ring round the whole body). The thread calibration is unchanged:
the new work's best count on this machine is the one it already chooses.

**Held by.** Property tests (seeds committed): a flat is neither shut nor
convex at any radius, tilt or phase; a larger ball is never nearer a
trench's floor, and two parts in a hundred more radius moves the answer
by a bounded amount; mirror images agree; a sponge's own amount at a
groove's floor never grows with its size; the transfer rises with depth
and pooling and is smooth. Unit tests: a small ball reaches a trench's
floor and a 2 mm one rests 1.23 mm above it; two joined balls are a
crease where they meet; a ridge is convex and a groove is not; a flat
between fine lines is not convex; a rod thinner than the ball has a crest;
the reading runs on across cell faces; the brush's
size decides whether a rounded edge is raised. Integration: a contrast
over a pale coat (the application's charts), a drybrush along a rod 8
and 20 voxels across catches its crest and not its foot, a large sponge
leaves a 2.4 mm groove's floor bare where a small one paints it.
Contracts on the depths and the transfer.

**Seen**, offscreen only (the desktop was locked): the application's paint
charts (`HANI_PAINT_CHART=<dir> cargo test -p hani-app charts_of_the_paints
-- --ignored`), with a new panel of folds and tentacles (`app/paint_charts.rs`):
seven waved tubes over a slab, fine lines 0.15 and 0.3 mm wide engraved
beside them, and a broad hollow, at a tenth of a millimetre a voxel; a
contrast in red, blue and a hide colour, a sepia wash and a green glaze
over a pale coat, a drybrush of 1 and of 4 mm over a dark coat, and a
smooth sponge of 1 and of 4 mm. Before, the films had hard-edged bands of
dark in the gaps between the tubes and none on their crests; after, each
tube is pale along its crest and darkens smoothly into the gaps, the
fine lines are dark, and the hollow is a soft gradient. Two faults seen:
the flat strips between the fine lines read a little proud of the ball
rolled inside, and paled; and a form thinner than the ball's diameter
read nothing proud, so a large drybrush found nothing on it. Both are
mended in round two, below.

**Round two (2026-11-28).** The coordinator held round one's pictures
against the photograph: the films over the folds right, the large sponge
right, three faults.

- *What stands up was the wrong signal.* The ball rolled inside (the
  opening) read the flat between two fine lines as standing out of it,
  pale with a hard edge where the lines end; it found no crest on a form
  thinner than its diameter (a 4 mm drybrush caught nothing on a 3 mm
  panel) and none on a crest broader than itself. Now it is convexity at
  the ball's size: the sum of the curvatures (the Laplacian of the
  distance) by a stencil of half the radius, times the radius, of the
  surface closed by a ball a quarter the size, held to 0..1, where the
  ball touches. About `R/r` on a crest of radius `r`; nought on a flat at
  any tilt (less 0.08, the most a tilted plane read, measured); nought on
  a flat with fine lines cut in it, which the small ball bridges; defined
  on a form of any thickness. Tried and dropped: the surface's own
  distance, by which the flat between lines 1.3 mm apart read a fifth
  convex; and the surface closed by the ball itself, which bridged the
  gaps between close tubes and read their crests about as flat as a
  flat, so that a 4 mm drybrush caught them in blotches (seen on the
  charts). A film thins by it linearly; a drybrush catches by it where its
  ball reaches; a sponge's *Edges* reads it. The inside flood is gone.
- *The depth jumped at every cell face.* It was the distance to the
  nearest centre of the eight nodes round a point, whose candidates change
  at the face: teeth a cell long along crests. Now each node's own
  distance to its centre is carried to the point along the centre's
  normal (exact on a plane, which the point's own distance was not: a
  tilted flat read 0.045 mm shut) and the eight are blended by where the
  point is in its cell. A test walks a trench's floor, a rounded edge and
  a rod's crest a fiftieth of a millimetre at a time.
- *It hitched.* The relief is worked out only where it is read: under a
  stamp, over the bricks a pooling layer has paint in, and near a stroke
  that changed the shape when it ends. A chunk at a time, sixteen nodes
  along an edge and six bricks at the least, each from the volume round it
  alone, so a chunk is the same whichever was asked for first (worked
  out a box at a time, the box being what was not yet, a path painted
  there and back laid different paint; a property test holds it).
  Drawing the charts found a seam in tone at every chunk face: a chunk of
  the closing reaching past what a stamp asked for had been closed over a
  lattice not yet worked out at its far side, and kept. The lattice is now
  worked out past the whole of each chunk first, and a test closes a
  relief a stamp's width at a time and holds it to one closed in a single
  chunk (it read 0.35 mm apart before). The cost is not what was asked:
  `PERFORMANCE.md`, round two.

**Round three (2026-11-28).** The look of round two kept, to the pixel of
the charts, and the cost mended.

- *One flood a read.* What a read is missing is flooded once over the
  union of its chunks and a shared margin, and filed into the chunks.
  What a chunk holds does not depend on which others it was worked out
  with: one more pass of the jump flood at a step of one makes it exact
  enough that a closing worked out a stamp at a time reads the same as
  one worked out at once to the bit, and so does one worked out in the
  background.
- *Never on the window's thread.* The relief is worked out on a pool of
  its own, sized by the thread tuning (no new setting), from a copy of the
  field made a millisecond a frame. A drybrush or a sponge stamp whose
  relief is not ready is kept, with everything it needs, and laid when it
  is, in order, in the same undo step; a stroke released while stamps
  wait ends when they are laid. A film put together before its relief
  lies flat, and is put together again a brick a frame as it arrives.
  What a drybrush or a sponge would catch under the ring is shown once the
  shape under it is read. Entering Paint asks for the whole body, for the
  balls paint has asked for on it; the end of a sculpt stroke sends the
  chunks it touched off and reads the old ones meanwhile. The status line
  says *reading the shape* while a stamp or a film waits.
- *What sees a finished stroke.* Anything but the frame, the pen's
  samples and the pointer moving or coming up (an undo, a redo, a save, an
  export, a change of body or layer, a new press, closing) first finishes
  what waits: the relief still missing is worked out there and then on
  the window's thread, the stamps laid and their stroke ended. Chosen as
  the plain default; it is the one place the window's thread waits for
  the relief. An export also finishes the films, whose colours it bakes.
- *Tested.* The same drybrush and sponge strokes laid with the relief
  ready, asked as each stamp goes and waited for in the background, voxel
  for voxel; a wash that lies flat and then pools as it pools at once; a
  sculpt stroke's relief sent off and come back as one worked out whole;
  and through the application, a sponge stroke whose stamps wait lays
  what it lays at once and is one undo, an undo while they wait finishes
  the stroke first, the catch under the ring waits for the shape, and
  entering Paint reads it ahead.
- *Measured* (`PERFORMANCE.md`, round three): the whole body for a 1 mm
  ball ready about 0.45 s after asking, the relief at most 3.3 ms of any
  frame, the end of a local sculpt stroke 1 ms, its chunks ready 256 to
  274 ms after in four runs of five.

**Not done.**

- **A frame that puts a waiting wash together again takes up to 17.5 to
  20.6 ms**, against the 5 ms asked (round three). It is a brick a frame;
  a dense brick of a wash takes a median 7 ms, of which reading the
  relief is 1 to 2.5 ms and putting the stack together the rest, the
  same work any paint stroke over a wash does on the window's thread.
  Putting a brick together across the cores, or off the window's thread,
  would mend it.
- **The chunks under a local sculpt stroke** were ready 415 ms after its
  end in one run of five, against 300 (256 to 274 in the others): the
  flood over its chunks and their margin covers about two thirds of the
  torso for a 1 mm ball.
- **In a browser** the relief is worked out on the window's thread a
  chunk a frame, some 33 ms a chunk or more (arithmetic from a native
  measurement on one thread); not measured in a browser. A web worker
  would mend it.
- An undo, a save or any other action while stamps wait works the rest of
  their relief out on the window's thread first.
- The tangent planes' error at sharp lips and tight rounds, up to a tenth
  of the radius, carried by two property tests as their tolerance.
- A flat's convexity is read less 0.08, what a tilted plane's nodes carry,
  measured; a dome twelve times the ball's radius keeps half of its 0.17.
- A fine line narrower than half the ball is bridged by the convexity's
  own ball, so its lips are not convex at that size: a 1 mm drybrush
  catches the lips of the 0.3 mm line on the chart and not of the 0.15 mm
  ones. Where the convexity hovers at the catch, a drybrush stipples (one
  tube of the chart under the 1 mm brush).
- A low tube between taller ones, which a 4 mm brush's ball cannot reach,
  is not caught: by design, and seen on the chart.
- A row of tubes 1.2 mm thick and 0.2 mm apart under a 4 mm drybrush:
  the inner crests read 0.06 convex, measured, and are not caught. The
  tubes are a node and a half of the 0.4 mm lattice that ball is read on,
  and the stencil of half the radius lands on the next crest. A crest read
  where the fill under the ball deepens on both sides, on the nodes, was
  tried and changed nothing. The test that wants it is kept, ignored
  (`every_crest_of_a_close_row_is_convex_and_no_gap`). The chart's tubes,
  further apart, are caught along most of their length.
- Two floods a closing settle ties by order, and a mirrored drybrush stroke
  matches its twin in 551 voxels of 662 (674 of 722 with one); the test
  holds it to four in five.
- How far the depth is out, read against the true answer on the floor of
  a square trench (5 widths, 4 depths, 27 radii, 7 points, a 0.125 mm
  field, and 2000 random cases): within 0.85 of the node spacing, under,
  for a ball that nearly fits (0.937); within 0.59 elsewhere, the most
  under on the floor
  near a wall (a 1 mm ball resting on the lips of a trench 1.2 mm wide
  and 0.5 deep read 0.23 mm shut 0.12 mm from the wall, where 0.38 is
  true), so a wash pools less there than it should. Within five percent of a ball
  that just fits between square lips the ball's centres under the lips are
  a spike narrower than a node, whose tip the lattice misses, and the
  floor reads deeper than it is by up to 1.15 of the spacing (0.49 mm
  read at the fit itself, where 0 or 0.2 is true).
  Found when CI ran a property in 9 cases that local runs had not: the
  level's normal had been read at the lower end of the edge it crosses,
  so a mirror image read 0.076 mm shut against 0.004 at the foot of a
  wall; it is read at both ends now, blended, and mirror images read the
  same to the bit but at a tie under the lips (0.22 of the spacing).
- Gravity, which was out of scope.

---

## 16. A brush is its settings (milestone B)

Asked for by the maintainer on 2026-11-23:

> Can we make the brush engine more generic? In ZBrush all the brushes are
> just combinations of basic settings, smoothing, strength, pinch/spread,
> whether or not they have a bitmap, whether or not they build up (clay),
> the stroke cross section profile (Rounded, plateau, etc), strokes or
> repeated stamps. Move isn't a brush of course. Can we get a brush palette
> going with some basic brushes, way to save presets, etc? Also saved app
> config, brushes, etc should go in appropriate home folder (dir_spec). The
> basic brushes would just become core presets.

### 16.1 Where this starts from

Section 6 built an engine in which a brush is parts: a tip, and an operator
chosen from a list. The list is the trouble. Draw, Clay, Smooth, Inflate,
Pinch, Flatten and Crease are seven kernels, a brush is exactly one of
them, and Crease had to be written as an eighth thing because it is Draw
and Pinch at once. A brush that pinches a little while it builds, or
smooths as it flattens, is another kernel each time.

### 16.2 The actions, and a brush as amounts of them

Looked at for what they do to the field, the seven are five actions:

| Action | What it does to a voxel | Whose it was |
|---|---|---|
| **Push** | Reads the field from behind along the stroke's normal, so the surface moves out, or in | Draw; the cut of Crease |
| **Inflate** | Offsets the level set, so the surface swells along its own normals | Inflate |
| **Pinch** | Reads the field from further from the brush's axis, so the surface is drawn toward it. Negative, it spreads | Pinch; the squeeze of Crease |
| **Smooth** | Blends toward the mean of the neighbours | Smooth |
| **Level** | Blends toward a plane: the one under the brush, or one held off it. Filling up to it only, cutting down to it only, or both | Flatten (both, on the surface); Clay (fill, held proud) |

A brush is an **amount of each**, a size and a strength. The two that read
the field from somewhere else add, as displacements, into one read. Then
the offset, then the blend toward the plane, and the smoothing last, of
what the others have made of the voxel. Every brush in that order, with
build-up on and off: the maintainer, 2026-12-13, *"Smooth for every brush
should be the last step. So each brush should follow the same order of
operations."* Until then a stamp smoothed and then levelled, and the plane
had the last word (issue 381). One kernel, and Crease is `push -0.6,
pinch 1` with nothing written for it.

What the invert key does: it reverses what the brush builds (push,
inflate, and which side of the plane it fills). It reverses pinch only
when pinch is all the brush does, which is what the Pinch brush has always
done, and leaves the pinch of a crease a pinch, which is what Crease has
always done.

**The classic brushes are the oracle again.** A brush of one action at
full amount has to do what the classic kernel of that name does, to the
bit, over the same strokes the engine was first held to (section 6): the
arithmetic is arranged so that an amount of nothing adds exactly nothing
and an amount of one multiplies by exactly one. That is the test, and it
is why this can replace the list and not sit beside it.

### 16.3 The rest of what a brush is

- **Profile**: the cross-section of the stroke. A shape (smooth, linear,
  sharp, wide, and round, which is a dome) and a **plateau**: how much of
  the middle is flat before the shape begins. With no plateau the first
  four are the falloff curves upstream has, to the bit.
- **Bitmap**: an image across the tip, one more factor on the weight, laid
  out along the stroke. The six that come with the application or any
  picture, as the stamp has them now.
- **Pattern**: as now.
- **Stroke**: *freehand*, stamps a fraction of a radius apart that read as
  one line; *dots*, stamps a radius or more apart that read as separate
  marks; and for an image pressed to its full height, the *stamp* and the
  *row of stamps* section 6.3 built, which are gestures and stay as they
  are.
- **Build-up**: on, every pass adds to the last, as now. Off, a stroke
  lays one layer however often it crosses itself, on the terms the paint
  brush's coat is laid (section 15.3) and by the same means: what each
  voxel held before the stroke, read back from the undo record, and the
  most any stamp has given it.

Move is not a brush and stays a tool. Paint is its own engine (section 15)
and stays one.

### 16.4 The palette

The Draw to Flatten buttons become a palette of brushes, and each of those
six is a core preset of the generic brush, with a few more that cost only
their settings: Spread, Scrape, Fill, Polish, Crease, Bead, Band. The
user's own brushes follow them. A brush in hand can be changed on the
panel, kept under a name, and forgotten again. A core preset cannot be
forgotten, and one that has been changed can be put back as it came.

### 16.5 Where the files go

Three kinds of file in three places, asked of the operating system through
the `dir_spec` crate:

| | What | Linux | macOS | Windows |
|---|---|---|---|---|
| Settings | The printer, the slicer, the puck, the welcome screen | `~/.config` | `~/Library/Application Support` | `%APPDATA%` |
| Data | Brushes | `~/.local/share` | `~/Library/Application Support` | `%APPDATA%` |
| State | The autosave, the recent files | `~/.local/state` | `~/Library/Application Support` | `%LOCALAPPDATA%` |

each in a `hanisculpt` directory. A brush is data and not a setting: it
is made, and it is worth handing to somebody else.

### 16.6 The stages

| Stage | What | State |
|---|---|---|
| B1 | Where the files go | **Built**, 2026-11-23 (below) |
| B2 | The generic brush in the core, held to the classic kernels | **Built**, 2026-11-23 (below) |
| B3 | The palette, the core presets, and a brush's settings on the panel | **Built**, 2026-11-23 (below) |
| B4 | Build-up on or off, a bitmap for a brush's tip, and a line or dabs | **Built**, 2026-11-23 (below) |
| B5 | Brushes that stamp a shape and not a height: an implicit surface, or a vector displacement map | Later. Asked for as a later stage, and written down here so that it is not lost |

#### Built, 2026-11-23 (B1): where the files go

`paths.rs` asks `dir_spec` where it used to work the answer out by hand.
The answers are the same on Linux and Windows, so nobody's settings
moved. On macOS the three `XDG_` variables are honoured where they were
not.

One thing the crate is not asked. Settings and state have to be different
directories, or an autosave beside the settings reads as a document
somebody chose to keep, and on macOS the platform's answer to all three
questions is one directory. So state and data each go in a directory of
their own inside it there, and wherever an environment points two of the
variables at one place.

Brushes moved from the settings directory to the data directory. A
`brushes.conf` still in the old place is read when the new place has none,
and the next change is written to the new one.

**Held by**: tests that the three kinds are three places, that each is
absolute and under the application's name, that a kind which would share
the settings' directory is put inside it, that on Linux they are where the
specification says, and that brushes in the old place are still found.

#### Built, 2026-11-23 (B2): the generic brush

`brush/compound.rs`. Nothing in the application uses it yet: the palette is
B3.

`Actions` is the five amounts of section 16.2 (push, inflate, pinch, smooth,
level) with the plane a levelling brush works to: how far off the surface
it is held, and whether the brush fills up to it, cuts down to it, or
both. `Profile` is a shape and a plateau. `Compound` is the two of them
with a size, a strength and a pattern, and `Compound::apply` is one kernel
for all of it, with an image across the tip as one more factor when it is
handed one.

**Held to the classic brushes, bit for bit.**
`one_action_is_the_classic_brush_of_that_name` runs each of the six
classic operators and the compound of its one action through the same
stroke, over every falloff, pattern, direction, pressure and mask: 1,728
pairs. Each pair has to leave the same field, the same bricks stored the
same way, and the same undo entry. A second test does it mirrored and at a
radius that has whole bricks of solid under the brush, which is the only
place the decision to skip a brick is exercised. Both passed as first
written, which is what arranging the arithmetic for it was for.

A crease is the classic Crease to within 0.0001 of a voxel and not to the
bit: the classic multiplies its depth in at another place in the product.

**Amended 2026-12-15 (issues 428 and 197).** The "classic operators" above
were the engine's (`brush/engine.rs`), a second copy of the six classic
brushes that only tests reached. The engine is deleted, and the oracle is
now the classic `Brush` the application calls. The test no longer runs all
1,728 cases: it runs 145 of them, a set in which every combination of
values of any three of the six axes comes at least once, made in the test
by a fixed rule and checked by `the_covering_cases_hold_every_combination`. The
whole matrix is kept as an ignored test,
`one_action_is_the_classic_brush_of_that_name_in_every_case`, run by hand
(`docs/PERFORMANCE.md`, "The brush matrix in full"). With no classic Crease
left, a crease is held to its definition read the slow way, to within
0.00001 of a voxel, and to the rules the engine held its own crease to.

**What is new, and held by its own tests**: two actions at once do what
neither does alone; half a push moves the surface less than a whole one
and a negative one cuts; a scraper takes off what stands proud of its
plane and fills nothing; a profile is flat on its plateau, its shape
beyond it and never rises outward; a dome is a dome; and an image across
the tip is nothing where the image is nothing and turns with the stroke.

**Properties**: any amounts at all are brought to what a brush can be, and
legal ones are left exactly as they were; a profile gives a share whatever
it is asked; and whatever a brush is made of, three stamps of it leave
every value within the band, change nothing outside its radius, and get
nothing under a mask that protects everything.

**One rule the amounts keep that a slider would not**: the push and the
inflation together are no more than one stamp may move the surface, a
voxel. Asked for more, both are brought down in proportion. Two actions
that each move the surface a voxel would be two.

**What one kernel for everything cost, and what was done about it.**
Measured with `what_a_generic_stamp_costs_beside_a_classic_one` (ignored,
run by hand in release): a stamp of each classic brush against the generic
brush of the same one action, on the ball the brush tests use, at radii of
8 and of 24 voxels, on the four cores of the build container. It is a
comparison on one machine and not a number for any other.

| The generic brush as | Slower than the classic kernel by |
|---|---|
| First written: each action asked about at each voxel | 24% to 90% |
| One loop compiled for each set of actions, chosen once a stamp | 16% to 72% |
| And for a tip with an image or without, and the profile's division done once a stamp | 0% to 20% |

The last row by brush, at 8 voxels and at 24: Draw 8% and 0%, Clay 20% and
13%, Smooth 3% and 14%, Inflate 8% and 4%, Pinch 10% and 9%, Flatten 10%
and 6%. Runs of the same measurement differ by several percent, so the
small ones are not distinguishable from nothing. The bit-for-bit tests
passed unchanged after each step.

`what_a_generic_stamp_costs_beside_a_classic_one` timed the compound
brush against the engine's kernels, and the table is what it measured
then. With the engine deleted in issue 428 (2026-12-15) it times the
compound against the classic `Brush` itself: from 16% less to 19% more a
stamp, on another machine, in `docs/PERFORMANCE.md`.

#### Built, 2026-11-23 (B3): the palette

`app/presets.rs` and `app/studio.rs`. Upstream's files changed in three
places: the arm for a falloff curve chosen in `app.rs`, and in `panel.rs`
the palette put over the brush's block and the profile put where the
falloff row was.

**BRUSHES**, over the brush's own block: eighteen that come with the
application, three to a row, and the user's own under them, two to a row.
The one that is the brush in hand is lit.

| Brush | What it is |
|---|---|
| Draw, Clay, Inflate, Pinch, Smooth, Flatten | Upstream's six, each as nothing but itself |
| Spread | A pinch turned round |
| Scrape | Cuts down to a plane held 0.15 of a radius under the surface, and fills nothing |
| Fill | Fills up to the plane through the surface under the brush, and cuts nothing |
| Polish | Half a smooth and half a level |
| Crease | A push in of 0.6 and a pinch |
| Bead | Draw, with the cross-section of a ball |
| Band | Draw, flat across six tenths of its width |
| Fine crease, Long line | A crease and a draw, small and on a lazy lead |
| Rivets, Rivet row, Scales | The stamp: one sized by the drag, and two rows |

Crease was a button of its own with a kernel of its own. It is now a brush
on the palette like the rest and the kernel is not called.

**What it does**, put away until asked for: a slider for each of the five
amounts, and for a brush that levels, where its plane is held and which
side of it the brush works. Moving one changes the brush in hand, which is
then lit on the palette only if it has become another brush that is
there. The push and the inflation share the one voxel a stamp may move:
the slider being moved takes what it is given and the other gives way.

**Profile**, where upstream's row of four falloff curves was: the four,
*Round*, and how much of the middle is flat. The four are still
upstream's setting.

**Keep** writes the brush in hand under the name typed, size and strength
and all. It and *Import* are behind **+ Add a brush** at the top of the
palette since 2026-11-24: they were two rows under all thirty-six brushes,
and the maintainer, looking for a way to add one, did not find a button.
The block says nothing but its controls: a line above each row saying what
it was for, and a line under them saying where the files are kept, were
taken out the same day at the maintainer's word (*"Keep ui clean"*), and
what they said is to go in a help page (issue 69).
**Forget** takes away the one that is lit, if it is the user's, and is a
button under the palette only while such a brush is lit.
A brush kept under the name of one that came with the application stands
where that one stood, marked with a star, and its button reads *Restore*.

**A brush still goes by a classic brush.** A great deal of upstream's
`app.rs` asks its brush enum questions: which digit key, which remembered
strength, whether the invert key does anything. Rather than change every
place that asks, a brush with amounts of its own goes by the classic brush
they are nearest, its *family*: Draw if it pushes, then Inflate, then
Pinch, and of those that only smooth or level, Smooth, Flatten, or Clay
if its plane is off the surface or it works one side. The family of a
brush with no opposite is a classic brush with no opposite, which is the
one thing about it that has to be right, and a property test holds it to
the kernel: for any amounts of smoothing and levelling to the plane under
the brush, a stamp with the invert key and one without leave the same
field to the bit.

**Upstream's kernels still run upstream's brushes.** The brush in hand
that is a classic brush with a classic curve is stamped by upstream's
code, called and not copied, as before. The generic brush gives the same
result to the bit and costs up to a fifth more (above), so there was
nothing to gain by routing them through it. Anything else is the generic
brush.

**The files.** One file a brush, `<name>.brush`, in `brushes/` in the data
directory, so that handing somebody a brush is copying a file. The line
inside is the old `brushes.conf` line with the amounts added:

```
Fine crease = brush:Draw, push:-0.6, pinch:1, falloff:Smooth, size:1.5, strength:0.3, lazy:12
```

`brush:` names the classic brush the settings start from and the amounts
after it are what differs, so a line written by hand that says only
`brush:Clay, plane:0.8` is Clay with its plane held further off. A line
with no `size` or `strength` is a brush that leaves those as they are in
hand, which is how the ones that come with the application are. A file
may hold several lines, a pack, and a file somebody else made is read
whatever it is called. `brushes.conf`, in either place it has been, is
read while there is no `brushes/` directory and what it holds is written
out as files; the old file is left where it is. Its `studio:Crease` still
reads as a crease.

**Found by the tests while it was built:**

* A scraper with its plane through the surface under the pointer did
  nothing to a ball, to a ridge run along, or to a ridge run beside. Nothing
  stands proud of a plane that touches a ball; the top of a ridge is the
  plane; and beside a low ridge a ball falls away from the plane faster
  than the ridge rises to it. So Scrape holds its plane under the surface,
  as Clay holds its proud.
* The side of a stroke is lower than its middle even with a profile that
  is flat right across, at a probe beside where the stroke began: the
  later stamps are further from it. Measured, 0.83 of the middle with
  seven tenths flat, against 0.46 for the classic curve. The test asks
  for the difference between those and not for "flat".

**Held by**: contracts (a preset settled is a preset that needs no
settling; the user's brushes stay in the order of their names; a family
is a brush on the field); property tests (any brush at all settles, and
comes back from its file the same brush; amounts are held one way; every
brush has a family, with an opposite exactly when it moves the surface
one way; a family with no opposite has none in the kernel); and
integration tests through messages and pointer events: every brush on the
palette does something to the model and is one undo; upstream's six
chosen on the palette or by upstream's button are the same brush and
leave the same field to the bit; what a brush is made of is what its
stroke does; the profile is the cross-section of the stroke; a brush is
kept, comes back, is changed and is forgotten; one that came can be
changed and put back and not forgotten; the mask tool's strength and a
brush's stay apart; a brush is a file of its own, packs and all; a
damaged file reads without a panic and into range; and the old file is
moved.

**Not done, and known:**

* The palette is names on buttons. A picture of each brush's stroke would
  say more, and wants a renderer for one.
* A brush's size and strength are kept when it is kept. There is no way
  yet to keep a brush that leaves them alone, other than writing its
  file by hand without them.
* The digit keys are still upstream's eight.
* Bead at a high strength shows its stamps as ribs along the stroke
  (`docs/images/studio-brush-palette.png`, second stroke down, at a
  strength of 0.37). A ball's cross-section is upright at its rim, and
  stamps spaced for a curve that tapers do not blend there. Wants the
  spacing to follow the profile.
* A file named for a device on Windows (`CON.brush`) would not be
  written. A brush would have to be called exactly that.

#### Built, 2026-11-23 (B4): a picture across the tip, one layer, dabs

Three settings of a brush on the field, on the panel under its profile,
kept in a preset and in its file (`tip:`, `buildup:off`, `dabs:`), and
three brushes on the palette that are made of them: *Layer*, *Clay
strips* and *Stitches*. Twenty-one come with the application now.

**Picture across the tip.** The picture in hand, which is the one the
stamp presses: one of the six that come with the application or any
picture. Where it is bright the brush works, with its top along the
stroke. The kernel took a picture from B2; this is the button for it.

**Set down** as a line, or every so many of the brush's own widths: the
user's "strokes or repeated stamps". A line is upstream's spacing, a
quarter of a radius. Smooth under shift is a line whatever is in hand.

**Builds up, or one layer.** `brush/compound/layer.rs`, and it is most of
this stage.

A brush builds up: every stamp works on what the last one left, so a
stroke that dwells or crosses itself is taller there. With build-up off a
stroke lays one layer, as section 16.3 said and by the two means it said:

* every stamp works from the field **as it was before the stroke**, which
  is the stroke's own undo record read back (`Volume::snapshot_before`);
* each voxel keeps **the most any stamp has given it**, and a stamp writes
  a voxel only when it gives it more.

Four things section 16.3 did not say, each found by a test or on a
screen (and a fifth, what a layer's smoothing is, under its own heading
below):

1. **How tall a layer is.** A stamp that builds up moves the surface a
   voxel at most, because stamps compound. A layer is laid once from a
   clean field, so that is not its limit, and at that limit a layer would
   be too thin to see. A push at full strength moves the surface half the
   brush's radius. A blend toward the plane, and a pinch, are
   worth four stamps, which is how many a stroke at upstream's spacing
   lays across any one point: the weights of the stamps that reach a
   point on the line, with upstream's smooth falloff, are 1, and 0.844,
   0.5 and 0.156 from the three either side, which is arithmetic and
   comes to four. An inflation is an offset of the level set and is held
   to two voxels, because the field is only kept three either side of the
   surface.
2. **A layer's footprint is measured across the surface.** Weighed by
   distance from the stamp's centre in any direction, as a brush that
   builds up is, a layer of 2.5 voxels came out 2.19: its top is that far
   from the centre however near the axis it is. Found by the first test
   of how tall a layer is. A layer weighs a voxel by how far it is from
   the stamp's axis.
3. **A line is one footprint, swept.** Keeping the most any stamp gives
   each voxel leaves ribs along a line, a little lower half way between
   two stamps than at one: the paint brush found the same (section 15).
   Seen on a screen. Each stamp of a line is the brush swept from where
   the last was put down. Dabs are not joined, which is what makes them
   dabs.
4. **A layer has to be aimed at the surface as it was.** A ray from the
   pointer lands on what the stroke has already built, facing the way
   that faces. Clay's plane is held off the surface and faces the way the
   stamp does, so three passes of clay with build-up off were a strip of
   rubble: seen on a screen. Putting each stamp back along its normal
   (built first) was wrong on the sloping end of a strip, where the
   normal is not the way down. Working out in the core which way the
   surface used to face (built second) meant taking any difference
   between the stamp's normal and the surface as it is now for a pen's
   lean, and a second pass was then steered by the first. What is right
   is for the application, which knows where the pointer is, to aim the
   stamp along the pointer's own ray at the surface as it was and to face
   it the way that faces (`Hani::layer_aim`, `Hani::stamp_facing`,
   two changed lines in upstream's stroke). The core still puts back
   along its normal a stamp that is off that surface, which is all it can
   do without the pointer.

**What "one layer" promises.** A brush that dwells, and dabs set down
over the same ground in any order, leave the field the same to the bit.
(Of dabs that is so on the tests' fixture and not everywhere: a voxel two
stamps weigh alike is the first's. Found by the review of pull request
383, written up under *A layer's smoothing* below, issue 384.)
A line scrubbed back over itself is one layer too and no taller, but not
to the bit: a step of the line is measured across the way its later end
faces, and walked the other way that is the other end.

**What a layer costs.** Measured with `what_a_layer_costs` (ignored, run
by hand in release), forty stamps along a stroke on a ball of sixty
voxels, on the four cores of the build container. A comparison on one
machine.

| Brush, radius | A stamp that builds up | A stamp of a layer | |
|---|---|---|---|
| Draw, 8 voxels | 0.14 ms | 0.28 ms | 1.9 times |
| Draw, 24 voxels | 1.33 ms | 2.10 ms | 1.6 times |
| Clay, 8 voxels | 0.06 ms | 0.16 ms | 2.9 times |
| Clay, 24 voxels | 0.46 ms | 1.23 ms | 2.7 times |

Where the difference goes was not measured. What a layer's stamp does
that the other does not: it copies the field before the stroke over its
whole box, where Clay with build-up on copies nothing; its box is 1.41
times as wide each way, to hold a layer above and below the brush; and it
asks about each action at each voxel, where the generic brush has a loop
for each set of them. **Owed**: the largest brush on the finest lattice
(a radius of 80 voxels) was not measured, and at 1.6 times Draw's cost
there a layer's stamp would be over the 4 ms a stamp is given.

**Held by.** In the core: a layer is as tall as its strength says and no
taller for dwelling, bit for bit, where build-up is; a line has no ribs
and dabs do; a stamp off the surface as it was is put back on it; clay
with build-up off is a strip as thick as its plane is proud, three passes
or one, where clay with build-up on is taller for each; a layer is one
undo, honours a mask, and mirrors; a layer laid with no stroke open is
refused by a contract; and a property: whatever the brush is made of, its
dabs set down twice are its dabs set down once to the bit, what it leaves
is a field, and nothing changes out of its reach. In the application,
through pointer events: Layer scrubbed three times is as tall as scrubbed
once and as tall as strength times radius times a half says, where Draw is
taller for each pass; Clay strips likewise against Clay; one undo; a
stamp mid-stroke is aimed under what the stroke built, at the surface as
it was, facing as it faced; a brush set down in dabs lays as many
separate marks as the drag has room for, and a bar across its tip makes
each narrower; a picture across the tip moves less of the surface than a
plain one, which picture matters, and Smooth under shift does not have
it.

**A layer's smoothing, 2026-12-13 (issue 381).** Reported by the
maintainer: *"When using layer instead of build up for sculpt brushes,
the smooth slider appears to have no effect"*, then *"Clay strips is
where smoothing seems to work very poorly"*, and *"Smooth for every brush
should be the last step."*

What it was: one blend of the field before the stroke toward its six
neighbours, worth four stamps, made before the blend toward the plane.
Measured on the core's fixture (a ball of 30 voxels with a knob of 2 on
it, a brush of 12): a layer of Smooth alone left 1.78 voxels of the knob,
where a pass with build-up on leaves 0.56, and on Clay the plane wrote
over it.

What was built first, and dropped: a blur of the field before the stroke,
as wide as the brush's size says, kept for the stroke and added to what
the other actions read. A knob came down. Clay strips did not change,
because the plane still had the last word, and that is the brush the
maintainer was looking at.

What it is (`brush/reach/laid.rs`, and `lay_one` in
`brush/compound/layer.rs`): the last step of a stamp, and of the layer as
laid.

1. The stamp lays its layer plain: the reads from elsewhere, the offset,
   the blend toward the plane. What each voxel is left holding is kept
   for the stroke beside the most it has been given, with how much of the
   way its smoothing is to go.
2. Where the stamp changed what was laid, and as far round that as a
   change shows through the blur, what was laid is blurred, and each
   voxel goes from what was laid on it its share of the way to where the
   blur puts the surface.

So the field is made from what was laid and from nothing else: the blur
reads what was laid where anything was and the field only where nothing
was. A stamp that gives no voxel more changes nothing and has no copy
made, a brush that dwells lays one layer, and dabs set down in another
order smooth the same to the bit wherever they lay the same: nine dabs
of Smooth, or of a push that smooths, at a brush of 12 voxels on the
fixture.

A review of the first of this (pull request 383) found that last was not
so. What was laid was written back into the field over the box the
smoothing was made in, and the blur reads a margin past that box, into
the smoothing of the stamps before: nine dabs of Smooth set down
backwards differed at 3150 voxels, by 0.0126 of one at most. The write
is gone and the blur reads what was laid. Two things the same review
measured that are not that fault, and are as they were:

* **Clay's dabs are not the same layer in another order**, smoothing or
  none: 8 voxels of the fixture differ, by 0.022 at most, and smoothed
  the blur spreads that over 3966, by 0.020 at most. A voxel two dabs
  weigh alike goes to whichever came first, and each dab of clay has a
  plane of its own. Not chased: issue 382.
* **A mirrored layer that smooths is its mirror image to 0.0024 of a
  voxel**, where one with no smoothing is to 0.0000024. The blur's cells
  are the lattice's and a mirror through the middle of a voxel is not the
  image of any of them.

* **Dabs do not lay the same in another order at every size.** The
  review's second round, nine dabs forwards and backwards at a brush of
  24: Smooth at 0.33 differs at 9720 voxels by 0.00058 of one at most,
  and a push with half a smooth at 24437 by 0.0127. The blur agrees in
  any order; what was laid does not. Where two stamps weigh a voxel
  within a ten thousandth of each other (`MORE`) the first keeps it, and
  with it the voxel's share (Smooth: 1478 voxels, by 0.0006) or what the
  push laid there (128 voxels by 0.026, the same 128 a push with no
  smoothing differs at). The same class as clay's, older than this work
  by the code that was not changed, and not run on `main`. Issue 384,
  with a push with no smoothing at a brush of 36: 1410 voxels, by 2.39 of
  one at most.

The same review found a half mask letting 0.73 of a layer's smoothing
through, where it lets half of a push: the mask was inside the curve of
the share. It multiplies the share once now, and lets 0.48 through.

Three things a picture found:

* **A blur read between two cells leaves creases.** The blurred copy is
  coarse, cells two to a width of the blur. Read straight between the two
  cells either side of a point, as a stamp of Smooth reads it, the surface
  under a brush of 24 voxels came out crossed by a lattice of faint
  creases three voxels apart: that read bends at every cell's middle, and
  a layer writes what it reads. It is read through three cells by a curve
  with no bends in it.
* **The blur is read back as a distance.** A blurred field is not a field
  of distances: it is shallower across the surface than one. Each value
  of it is one distance from a flat surface, which has a closed form, and
  a table reads it back. Measured on the fixture: none of 13,824 voxels in
  the band is off a distance by a tenth after a layer of Smooth, where the
  knob as set down has 136.
* **How far a voxel goes is the brush's shape, not its weight.** All of
  the way in the middle from a strength of a quarter up, as clay reaches
  its plane: tried first, what four stamps that each go their weight
  would leave, which is three quarters of the way at Clay strips' 0.3,
  and the strip's facets still showed. And by the shape with the strength
  left out, because a share worked out from the weight reached all of the
  way a little in from the rim of a strong brush, and left a faint line
  round the stroke.

Measured on the core's fixture, a pass of 9 stamps, in voxels:

| | Without | Smooth at a half | Smooth at 1 |
|---|---|---|---|
| Clay strips at 0.3: how uneven along its top | 0.021 | 0.009 | 0.002 |
| Clay strips at 0.3: how tall over the knob | 6.2 | | 4.5 |
| A push at 0.5 on the plain ball | 3.0 | | 2.26 |
| The same over the knob | 5.0 | | 2.69 |
| Smooth alone at 0.33: what is left of a knob of 2 | 2.0 | | 0.08 |

Uneven is the mean of how far each of 80 points a third of a voxel apart
is from half way between its two neighbours. Scrubbed three times over, a
layer of Smooth moves no voxel a tenth, and a smoothed strip of clay moves
0.40 of a voxel at most, at its flanks, as an unsmoothed one does (a line
walked back is not to the bit: above).

Through the application's messages and pointer events, in millimetres at
a quarter of one a voxel: Clay strips at a radius of 3 is 0.0100 uneven
along its top with the slider at nothing, 0.0067 at a half and 0.0039 at
all, and as tall scrubbed three times as once; a knob of 0.48 under a
layer of Smooth at 0.33 is left 0.08, scrubbed or not, and 0.36 at a
strength of 0.08; a layer of 0.60 that also smooths is 0.46, and over the
knob 0.54 where without the smoothing it is 1.06; one undo.

What it costs: `what_a_layer_costs`, forty stamps along a ball of sixty
voxels, in release on an Intel i7-10850H with 12 threads, a stamp of a
layer in milliseconds. The ranges are over two runs.

| Brush | 8 voxels | 12 | 24 | 48 |
|---|---|---|---|---|
| Smooth, as it was | 0.24 | | 1.45 | |
| Smooth | 1.9 to 2.0 | 3.8 to 6.0 | 10.8 to 12.3 | 31 to 32 |
| Draw with half a smooth, as it was | 0.34 | | 2.01 | |
| Draw with half a smooth | 2.0 to 2.1 | 4.1 to 4.2 | 9.7 to 10.8 | 39 to 40 |
| Clay with half a smooth | 2.0 | 3.9 | 8.6 to 10.2 | 39 |
| Draw | 0.32 | 0.91 | 1.8 | 12.7 |
| Clay | 0.24 | 0.73 | 1.3 | 9.6 |

Five to nine times what it was, for a smoothing that smooths: about
4 ms a stamp at the size a brush comes at (3 mm, 12 voxels), inside the
15 to 20 ms a step is allowed at 24 voxels, and twice over it at 48. One
thing was done about it: a read nearest a cell that, with the 26 round
it, is past an end of the band is that end without being made, which took
Smooth, as first built, from 11.0 to 8.9 ms at 24 voxels and from 43 to
35 at 48. The rest is issue 382, and `docs/PERFORMANCE.md` has where the
time went.

Held by, in the core: two blurred copies made over different boxes agree
to the bit where they overlap, a read cut short is the read made, a ball
of 30 is read back 0.3 smaller (arithmetic: the square of the blur's width
over the radius) and a change shows no further than the margin says; a
blurred ramp is read back as its distance; a layer of Smooth takes a knob
down, more for more strength, no more for scrubbing, to the bit for dabs
set down twice and with no copy made for the second go, nothing under a
mask, and leaves a field of distances; nine dabs of Smooth, and of a push
that smooths, at a brush of 12 are the same field to the bit forwards,
backwards and shuffled, clay's dabs differ no more smoothed than plain, a mirrored
layer of Smooth is its image to a hundredth of a voxel, and a half mask
lets half of it through; a strip of clay is smoother for
half the smoothing and smoother again for all of it and is still a strip;
a push and an inflation that smooth are still a layer; a brush with no
smoothing has no copy made and keeps nothing of what it laid; with
build-up on, a voxel a stamp both levels and smooths holds what levelling
and then smoothing make of it, at 85 voxels of a fixture, and not what
the other order makes; and the property of any layer above, whose
brushes smooth as often as not, holds with it.

**Not done, and known:**

* A layer's smoothing at a large brush is dear, and four more things it
  leaves: issue 382. Among them, with build-up on a stamp now levels and
  then smooths, which changes Polish and any brush with both, and that
  was not looked at on a screen beside what it was; and the pictures of a
  layer's smoothing were rendered from the core, not seen in the
  application's window.
* A pen's lean still steers a layer, but from the surface as it was.
* A tip's picture is laid out from each stamp's own centre, so a line
  with a picture across its tip is the picture dragged, not the picture
  tiled. Tiling it along the stroke wants the distance travelled.
* The Stamp gesture ("Along the stroke") and a brush set down in dabs
  with a picture across its tip now overlap. The stamp presses the
  picture to a height of its own and sizes it by the drag; the brush lays
  it a layer deep at the brush's size. They have not been made one.

---

## 17. Reading sizes off the screen

Asked for by the maintainer on 2026-11-23, while section 16 was being
built: *"some kind of on screen size display, like how maps show a
distance that changes as you zoom, and maybe a quick way to get the
distance between two clicked points."*

#### Built, 2026-11-23

`app/measure.rs`. One field, one message arm and two lines of the pointer
handler in `app.rs`; one arm of the view in `panel.rs`.

**A scale bar** in the bottom left of the viewport: a bar with a tick at
each end and the round number of millimetres it stands for, which is the
longest of 1, 2 or 5 times a power of ten that is no more than 140 pixels
at the zoom in hand. On the starting ball it reads 10 mm, and 5 mm three
clicks of the wheel in.

Under a perspective view a millimetre is not one size everywhere on the
screen. The bar stands for its length **at the point the view turns
about**, across the view, which is where the model being looked at is and
the one direction in which a length there is not foreshortened. It says
"at the middle of the view" under it, so that nobody takes it for more
than that.

**Measure**, a button under the bar: the next two left clicks on the model
are the two ends of a line and not strokes. With one down, the loose end
follows the pointer with a running length. With both down the line stays,
with its length on it and beside the button, until *Clear* or the next
measurement, and the pointer is the brush's again. The right and middle
buttons still turn and pan the view between the two clicks, which on a
model of any size is how the second point is reached. The length is the
straight line between the two points in the model's own millimetres,
whatever the view.

**Drawn by the application and not by the renderer.** The renderer's
overlay is tested against the model's depth, and the straight line
between two points on a ball is inside the ball. What is wanted is a line
across the screen, always in front, with words on it: one transparent
canvas over the viewport, which the icons already cost. It takes no
pointer events, so a drag begun on top of the scale bar still sculpts:
tried on a screen.

**Seen on a screen and changed**: zoomed in, the corner of the viewport is
over the model, the model is pale, and the bar could not be read. It and
the Measure button's words are on dark plates.

**Held by**: two clicks measure the distance between the two points the
pick finds under them, sculpt nothing and leave nothing to undo, and the
next click sculpts; a click off the model is no point; the other buttons
are not the measure's; a measurement put away with one point down leaves
no half of a line; the bar stands for less as the view is zoomed in and
more as it is zoomed out; and two properties: whatever the zoom, the bar
is a round length that fits and is the longest that does; and a point
along the ray through a pixel is drawn at that pixel, which holds the
drawing to the camera's own ray.

**Not done:**

* The measure is a straight line through space. A length along the
  surface, an angle, or the size of the whole model on each axis are
  each a small thing more.
* A measurement is of two points in space and stays where it was put
  when the model under it is sculpted or moved.
* It is not saved with the document.
* Escape does not put a measurement away; the button does.

---

## 18. Brushes to hand, and brushes that add (milestone C)

Asked for by the maintainer on 2026-11-24, with the palette of section 16
in front of them: how is the palette reached, is there a palette at the
pointer, how are brushes loaded and managed, what of brushes that insert
a mesh or lay a cable between two ends, kept as a body of their own or
baked into the one in hand, and a place to design a brush and try it on
a ball that does not matter.

| Stage | What | State |
|---|---|---|
| C1 | The palette at the pointer, on `b`; brush files taken in and read again | **Built**, 2026-11-24 (below) |
| C2 | Insert brushes: a shape set down on the surface by a drag, as a body of its own or baked into the one in hand | **Built**, 2026-11-24 (below) |
| C3 | The cable: a tube laid along a stroke or hung between two points, with a choice of ends | **Built**, 2026-11-24 (below) |
| C4 | The workbench: a ball to try a brush on, apart from the document | **Built**, 2026-11-24 (below) |
| C5 | Vector displacement maps, read from a file | **Built** as C10, 2026-11-24 (below) |
| C6 | The brushes that add, on the palette and in a brush file | **Built**, 2026-11-24 (below) |
| C7 | A picture of its stroke on each brush's button | **Built**, 2026-11-24 (below) |
| C8 | A true pinch and its opposite: the gather | **Built**, 2026-11-24 (below) |
| C9 | A join as wide as is wanted: the fillet where an insert meets the body | **Built**, 2026-11-24 (below) |
| C10 | Vector displacement brushes: a map stamped, three that come with it, and OpenEXR files read | **Built**, 2026-11-24 (below) |

**What a vector displacement brush is here.** In a mesh sculptor a
vector displacement map is how a brush stamps a shape with an overhang,
an ear or a horn, which a height cannot say. This is a sculptor of
distances and not of a mesh, and the thing itself, a shape with any
overhang set into the surface and blended, is what an insert brush does
(C2) with no map in between. Reading the map FILES other programs write
was a separate thing and was not planned when this was written: they
are 32-bit EXR, and the `image` crate's EXR reader is one of the
dependencies this project turned down by name
(`crates/hani-app/Cargo.toml`). It is built now: stage C10, below.

**Materials.** There is no library of them. A document's paints are in
its paint rack and saved with it (section 8), and the machine's
filaments are a settings file. A paint rack that can be kept and taken
into another document, as a brush can, is the same idea and is not
built.

#### Built, 2026-11-24 (C1): the palette at the pointer, and brush files

**`b`** brings the palette up under the pointer: every brush, three to a
row, a short move from where the hand is. ZBrush's key for the same
thing. Choosing a brush takes it up and puts the palette away; so does
`b` again, Escape, or a press anywhere else, which is then not a stroke.
For a hand on a pen and not on a keyboard, *At the pointer* beside the
BRUSHES heading does the same and brings it up in the middle of the view.
Opened near an edge it is kept on the screen.

**Import** takes brush files in: each brush of each file picked is kept
as if it had been kept here, in a file of its own in the brushes
directory, in place of one of the same name. **Read again** reads that
directory again, for files put there by hand while the application was
running. The panel says where the directory is.

Escape also puts away a measurement that is being taken (section 17
listed that as not done).

**Seen on a screen and changed**: with the right-click menu up, the
scale bar and the Measure button were not drawn, because they had been
added to one arm of the view and not the others. They are under every
arm now.

**Held by**: `b` and `B` mean the palette; it comes up at the pointer,
or in the middle of the view when the pointer is off it; a brush chosen
there is the brush in hand; `b`, Escape and a press elsewhere put it
away, and that press sculpts nothing; wherever it is asked for it is all
on the screen; files taken in are brushes kept, a pack's among them, a
file with no brush in it is said and is not fatal, and one too big to be
a brush is refused before it is read.

**Not done**: the key could not be pressed on the build container's
screen, which passes no keys; the palette was seen there by its button
and the key is held by a test of what the key means. *Read again* is
not under test: it reads the directory of whoever runs the tests.

#### Built, 2026-11-24 (C2 and C3): brushes that add

`hani-core/src/solid.rs` and `hani-app/src/app/adding.rs`. An ADD
block on the panel, under the palette.

A body here is a field of distances, so a shape that can say how far any
point is from it is joined to a body by keeping, at each voxel, the
nearer of the two surfaces. No weld and no seam, and an overhang costs
nothing, which is what a vector displacement brush is for.

| In hand | The gesture | What is set down |
|---|---|---|
| Ball, Box, Cylinder, Cone, Ring | Press where it goes, drag to size it and to turn it | The shape, its axis along the surface's normal |
| A copy of a body | The same | Any body of the document, sized to the drag. An imported mesh is a body, so this is the insert-mesh brush |
| Cable | Drag along the model | A tube as thick as the brush, following the surface under the pointer |
| Hung cable | Press at one end, drag to the other | A tube between the two points, sagging by a share of its span |

Since 2026-11-28 (issue 218) the five shapes are one insert brush, *Simple
shapes*, chosen from a row of pictures, and a user's insert brushes hold
models of their own kept in the library: see "Insert brushes hold several
models" in the table at the top and [`LIBRARY.md`](LIBRARY.md), "Stage 5".

**Baked in, or its own body.** Baked in, it is part of the body in hand
from then on, joined softly (a fillet of up to two voxels then, and of
up to eight since C9) or plainly,
and the invert key takes the shape OUT of the body: a socket, a groove.
As a body of its own it is shown on the body in hand while it is dragged,
and when the button comes up that body is put back exactly as it was and
the shape is a new body under it in the list, to be moved, turned, and
merged or not. Either way it is one undo.

**Held off the surface**: from sunk to its top, through half proud, to
resting on it. **A cable's ends**: Round, Collar, Ball or Flange, chosen
for each end. With the mirror on, everything is added on both sides, and
as a body of its own both sides are the one body.

**Four things found by a test or on a screen:**

1. **The runs of a cable must not be filleted to each other.** A soft
   join is a smooth minimum, and done for each run against the field as
   it then stands, each run is rounded into the last and where two
   overlap that is a bulge. Each piece is joined softly to the body **as
   it was before the stroke** (the undo record read back, as the layer
   brush of section 16 does) and plainly to what the stroke has added.
   The same means lets a shape being dragged out be set down again on
   every move without the tries piling up.
2. **A cable has to be aimed at the model as it was.** The pointer's ray
   lands on the cable just laid, and a cable whose next point is on top
   of its last climbs toward the eye: one drag across the ball filled the
   view. Each point is found along the pointer's ray on the surface
   before the stroke, as a layer's stamps are.
3. **A shallow cylinder is not a cylinder squeezed.** The flange and the
   collar were first made by squeezing the cylinder's frame, and a
   distance that has been squeezed is six times too steep along a
   flange's axis: the three voxels the field keeps were half a voxel and
   the flange came out in steps. A cylinder has a depth of its own now,
   and a property holds every form's distance to being one.
4. **A body's box is not the box of its bricks.** A lent body sized and
   centred by the box of its bricks came out the wrong size and off the
   pointer by up to a brick. It is sized by the box of its surface, less
   the band kept round it, found once when the body is chosen.

**How soft a join can be.** Two voxels. The field is kept three voxels
either side of the surface; a smooth minimum reads both distances
wherever they are within its width of each other, and where one is a
clamp and not a distance it rounds off something that is not there. A
wider fillet is a pass of the Smooth brush afterwards.

**Held by.** In the core: each form is a unit shape and its distance is a
distance (a property, for a cylinder of any depth too); a placed form is
inside the box it claims (a property); a solid joined is part of the
body and only where it is, taken out is a hollow, under a mask is
neither, and is one undo; a soft join eases the corner and moves nothing
else; a shape set again leaves no trace of the one before; the runs of a
cable meet without a bulge; a cable hangs as told; a body lent at twice
the size is twice the size and round the point it was set on; and a
property over any form, size, lift, join and direction: what is left is
a field, joining only adds and cutting only takes, and nothing changes
far from the solid. In the application, through pointer events: a shape
is set down where the press was at the size of the drag, out and back in
is the size it ended at, the invert key takes it out, one undo; as a
body of its own the body in hand is bit for bit as it was and one undo
removes the new one; a body is lent to itself; a laid cable is on the
model from end to end and nowhere further from it than its own
thickness; a hung cable is at both ends and sags to where its sag says;
the mirror adds on both sides; and one thing is in hand at a time.

**Not done, and known:**

* These are not on the palette or in a brush file yet: they are chosen
  from the ADD block, and their settings are not kept between runs.
* A hung cable hangs down in the model's own space, between two points
  of one body. Between two bodies it can only start and end on the one
  in hand.
* A cable is round. A strap or a braid is a profile and a pattern more.
* A lent body is a copy taken when it is chosen: change the body and it
  has to be chosen again.
* A body of its own is built dense where it is solid through, where the
  primitives store such bricks as one value: more memory than it needs,
  until it is next edited.
* How long a stamp of these takes was not measured.

#### Built, 2026-11-24 (C4): the workbench

`hani-app/src/app/workbench.rs`. A WORKBENCH block on the panel:
*Try on a ball*, or *On a copy of this*.

A brush is made by changing its settings and seeing what a stroke of it
does, and the only thing there was to stroke was the work. On the
workbench the document is set aside, whole, and a piece that does not
matter takes its place: a ball the size a new sculpt starts at, at the
document's own voxel size so that a brush behaves on it as it will on the
model; or a copy of the body in hand, for a brush being made for that
body's kind of surface. Everything works there as it does anywhere: the
palette, a brush's settings, *Keep*, undo. A line across the top of the
viewport says that this is the workbench and that nothing on it is kept,
with *A fresh piece* and *Back to the model* beside it.

Leaving puts the document back exactly as it was, and the brush that was
made comes back in hand.

**The document is set aside, and not edited and undone.** Trying a brush
on the model and undoing it is what a user does without this, and it
costs them their redo and a place in an undo history that has an end. So
the document, its undo history, where it is saved, whether it has unsaved
work and the view of it are lifted out of the application, held, and put
back on the way out. The test piece has an undo history of its own, which
begins empty and is thrown away with it.

**Nothing that is for keeping happens there.** Saving, exporting,
opening, importing, a new sculpt and closing the window are about the
document, and with a test piece standing in its place they would save the
test piece under the document's name, or ask whether to discard work that
is not the work. Each of them first leaves the workbench and then does
what it does. The crash net is not written while the workbench is up.

**Held by**, through messages and pointer events: from a document of two
bodies with strokes, unsaved work, something to undo and a view of its
own, the workbench holds one untouched ball with nothing to undo; strokes
there change the piece, and undo there undoes them and no more; a fresh
piece is fresh; back at the model its bodies are bit for bit as they
were, with the same undo history, the same unsaved work and the same
view, and the brush chosen on the bench is in hand at the strength it was
given there; the document's own undo then undoes the document. A copy of
the body in hand is that body, seen from where it was, and is tried on
without being touched. And a save begun from the workbench finds the
document, with its unsaved work, and not the piece.

**Seen on a screen and changed**: the line across the top ran under the
view cube, and was shortened.

**Not done, and known:**

* It is the ordinary panel on a piece that does not matter, and not a
  designer with a picture of the brush's stroke as it is changed. That
  picture (a profile curve, a sample stroke) is what would make it a
  brush creator in full.
* The piece is a ball or the body in hand. A test piece with a hollow, an
  edge and a flat on it would show more of a brush than a ball does.
* What the application remembers about rows by their number (which is
  hidden, which is open in the list) is the document's, and is not set
  aside with it: the piece has one row, numbered as the document's first
  is.
* Brushes that add (C2, C3) are not yet brushes on the palette, so one
  cannot be made on the workbench and kept.

#### Built, 2026-11-24 (C6): the brushes that add, on the palette

Listed as not done under C2, C3 and C4, and done here: a brush that adds
is a brush like the rest. Nine come with the application, which makes
thirty: *Ball* (a dome, its middle on the surface), *Knob* (a ball
nearly resting on it), *Box*, *Cylinder*, *Cone*, *Ring*, *Cable*,
*Pipe* (a cable resting on the surface with a flange at each end) and
*Hung cable*. They are on the palette at the pointer too, and the one in
hand is lit.

One set up by hand on the ADD block is kept under a name like any other
brush, with *Keep*, and so can be made on the workbench and brought back.
Its file line names what it adds and how:

```
Pipe = brush:Draw, add:Cable, join:1, lift:1, start:Flange, end:Flange
Washing line = brush:Draw, add:Hung cable, as:body, lift:1, start:Ball, end:Collar, sag:0.4, size:1.25
```

`add` is the shape or the cable; `as:body` leaves it a body of its own;
`join` is how soft the join is, in voxels; `lift` how far off the
surface it is held; `start` and `end` a cable's ends; `sag` a hung
cable's. A brush that adds is that and nothing else: its line's other
settings, a tip or a lead, are dropped, and only its `size` is kept,
which is a cable's thickness. The settings that mean nothing to its
kind are held at nothing, so that two lines that are the same brush read
as the same brush.

**A copy of a body cannot be kept as a brush.** The body is a
document's, and a brush file is not. Asked to, the application says so.
It is still chosen from the ADD block.

**Found by a test**: asked for a brush that is not on the palette, the
application put away the adding brush in hand before finding there was
nothing to take up in its place. It now looks first.

**Held by**: the properties of a brush file (any brush settles, and
comes back from its file the same brush) now cover a brush that adds, of
every kind a file can name, with its numbers in and out of range; every
kind and every end can be named in a file, in any order, and a line of
settings with no `add` is no brush that adds; every brush on the
palette, these nine among them, does something to the model when it is
dragged across it and is one undo; taken up from the palette a brush
that adds is set up as it says and is lit; one made by hand is kept and
comes back as it was made, its thickness with it; and a copy of a body
is refused.

**Grouped, the same day.** Thirty names in one block were a lot of
names to read, so the palette, on the panel and at the pointer, has a
heading for each kind of work: *Sculpt* (fifteen: upstream's six and the
ones that are their settings changed, Layer and Clay strips among
them), *Lines and stamps* (six) and *Add* (nine), and *Yours* over the
user's own. Each group fills its rows of three, and a test holds that
every brush is in one group, once.

The pictures that were not done here are stage C7, below.

#### Built, 2026-11-24 (C7): a picture of its stroke on each brush

`hani-app/src/app/swatch.rs`. Every button on the palette, on the panel
and at the pointer, has a picture of a stroke of its brush over its name.

**The picture is made by the brush.** Not drawn by hand and not a diagram
of the settings: a small slab is made (72 by 28 voxels, a voxel a
pixel), the brush is run along it by the engine that runs it on a model,
and the slab is looked at from above with a light on it. So a brush a
user makes and keeps has a picture the moment it is kept, a brush that is
changed has a picture that changes, and a picture cannot say something
the brush does not do. A stroke is an S across the slab; a stamp is
pressed in its middle, or in a row; a shape is set down in its middle; a
cable is laid along the S, or hung across the top.

Three things in a picture are not as the brush is set, so that it can be
read:

* It is drawn harder than it is set, at a strength of no less than 0.5.
  A stroke at upstream's 0.15 raises the surface half a voxel. The
  picture is of the shape of the stroke and not of how tall it is.
* Its size is the picture's, a little bigger or smaller for a brush that
  says how big it is.
* A brush with nothing to do on a flat slab is given something: one that
  only smooths or levels is drawn on low ripples, and one that only
  pinches or spreads on a ridge along the stroke's line.

**Made once.** A picture is made the first time its brush is drawn, and
kept by the brush's settings for as long as the application runs, so
that two brushes that are the same brush under two names share one.
Measured with `what_the_pictures_cost` (ignored, run by hand, the test
profile, the build container's four cores): the thirty that come with
the application take 285 ms between them, the slowest 54 ms. That is
paid once, the first time the palette is drawn.

**Seen on a screen and changed**: the ripples were first tall and close,
and were all that could be seen, so that seven brushes had one picture
of stripes; they are low and wide now, and a brush that works on what is
there is given eight passes at it. Stamps in a row were too small to be
made out as rivets, and are drawn bigger.

**What the pictures found about upstream's Pinch.** A picture of Pinch
on a ridge was written to show the ridge gathered, and its test failed,
because that is not what the kernel does. It reads the field from nearer
the brush's axis, so a ridge under the brush keeps its top and is
BROADER, with steeper sides: measured on the slab, 7.7 voxels wide at
half its height before and over 12 after. Turned round, which is the
invert key and the brush here called Spread, it reads from further off
and wears the ridge down to a quarter of its height. Upstream's one test
of Pinch asks only that it move a point beside the stroke the other way
from Smooth on a ball, which this does. So Pinch sharpens the SIDES of
what is under it and does not narrow it, and Spread is nearer a brush
that wears a feature away than one that opens it. The kernel is
upstream's and is not changed. The pictures show what the two do, a test
holds them to it as found. The maintainer's answer, the same day: *"Add
true pinch and inverse."* That is stage C8, below.

**Held by**: every brush that comes with the application has a picture
of the right size with no hole in it, that is not the slab it was run
along, and no two have the same picture; Band keeps more of its height
half way out than Draw does, Crease is a groove, a row of rivets is
separate rivets, Smooth takes the ripples out where it went, and Pinch
and Spread do to a ridge what was measured; a picture is the same
however often it is asked for, is made once, is shared by the same brush
under another name, and is another picture for a brush that is changed;
and a property: whatever a brush file says, the brush it makes has a
picture, made without a panic.

**Not done:**

* The picture is from above and of one stroke. It does not show a
  brush's lead (a lazy stroke) or what pressure does to it.
* A stamp or a tip that uses the picture in hand is drawn with a dome,
  because the picture in hand is the application's and not the brush's.
* The first draw of the palette waits for all the pictures at once. They
  could be made a few a frame.

#### Built, 2026-11-24 (C8): a true pinch and its opposite

Asked for by the maintainer when the brush pictures showed what
upstream's Pinch does to a ridge (C7): *"Add true pinch and inverse."*

**A sixth action, the gather** (`Actions::gather`, in
`brush/compound.rs`). It reads the field from further off the stroke's
line by **a share of how far off the line the voxel is**, and that share
is the whole of what makes it a pinch. Upstream's pinch reads from a
fixed step away however near the axis the voxel is, so a voxel beside
the axis reads from most of a voxel off, and the top of a ridge is
smeared flat or lost. A step that is a share of the distance is nothing
ON the line and grows away from it, which squeezes everything toward the
line: a ridge is narrower, and its top, on the line, is where it was.
Negative, it reads from nearer the line by the same share and the ridge
is wider and as tall. The share is 0.2 at full strength and weight, no
more than a half at any voxel so that a spread cannot read from across
the line, and the step is no more than upstream's pinch's 0.85 of a
voxel.

It draws toward the stroke's LINE, where the stroke has a way it is
going, and not toward the brush's axis as upstream's does: a stamp's
pull along the stroke is not wanted, and with only the pull across it a
stroke along a ridge leaves the ridge's length alone. The invert key
turns a gather round when it is all the brush does, as it turns
upstream's pinch round. A stroke that lays one layer (section 16) has it
too.

**Four brushes**, which makes thirty-three:

| Brush | What it is |
|---|---|
| Gather | A true pinch: a ridge under the stroke is narrower and as tall |
| Spread | The gather turned round: wider and as tall |
| Wear down | Upstream's pinch turned round, by what it does. It was called Spread until the pictures showed what it did |
| Ridge | A push of 0.6 and a gather: a ridge with an edge on it, as Crease is a groove with one |

**Pinch is still upstream's Pinch**, with its key and its button, and its
picture shows what it does. *What it does* has a slider for each: *Gather
together or apart*, and *Pinch steeper sided or worn down*, which is the
slider that used to say together or apart. A brush file's line has
`gather:`.

**The palette at the pointer is five across.** At three, thirty-three
brushes were taller than a window of 600 pixels, which a test of exactly
that caught.

**Held by**: in the core, on a slab with a ridge drawn along it, a
gather leaves the ridge under three quarters as wide and within a tenth
as tall, a spread more than a fifth wider and within a tenth as tall,
the invert key turns the one into the other, upstream's pinch on the
same ridge leaves it broader, and a gather on flat ground moves nothing;
the six classic brushes are still their kernels bit for bit, which adding
an action could have disturbed and did not; the properties of the
generic brush and of a layer now include a gather of any amount. In the
application: the four brushes do in their pictures what the table says;
a brush file round-trips a gather; and every brush on the palette still
does something and is one undo.

**Not done:**

* A gather conserves a ridge's height and not its volume: narrower and
  as tall is less material. A pinch that raised what it narrowed would
  be a push as well, which Ridge is by hand.
* Crease is still upstream's push and pinch, held to upstream's kernel.
  A crease made with a gather might be the better crease, and was not
  tried.

#### Built, 2026-11-24 (C9): a join as wide as is wanted

Asked for by the maintainer: *"insert brushes should support adding
smoothing after insert to make things look a bit better."* Until now a
soft join was a fillet of two voxels at most, and anything wider was a
stroke of the Smooth brush by hand.

**The Soft join slider goes to eight voxels**, and a fillet of three is
what a brush that adds has until it is set otherwise (it was one). The
shapes, a copy of a body, and both cables have it; a brush file's
`join:` takes it. `hani-core/src/solid/wide.rs`.

**Why it stopped at two, and what is different.** A soft join is a
smooth minimum of two distances, the body's and the shape's. The body's
field is a distance for three voxels either side of its surface and a
clamp past that, and a smooth minimum read from a clamp rounds off
something that is not there. So for a join wider than two voxels the
body's distance is now WORKED OUT further than it is kept: from the
voxels near the surface, which know where the surface is, a front moves
out a voxel at a time, each voxel handing on the nearest point of the
surface it has heard of. Only where the shape is near, only as far as
the join can reach (three voxels and one and a quarter times its width,
which is arithmetic from the smooth minimum's formula), and only
band-deep on the side that cannot change. A copy of a body has the same
trouble with its own distance, says so, and has it worked out the same
way. The join itself is the same formula at any width, so there is no
step where the narrow one ends and the wide one begins.

**Tried first, and dropped: a blur.** The first build of this stage did
what the request says in so many words, and smoothed after the insert:
it blurred the field along the line where the two surfaces cross. A
blur is even-handed. It fills a crease and wears down a corner alike,
and an insert is all corners. Measured in the core's test fixture, a
ball of radius 30 voxels with a knob of radius 10 on it, by where the
surface was along the line that halves the crease:

| Half-width of the blur, voxels | 0 | 1 | 2 | 3 | 4 | 6 | 8 |
|---|---|---|---|---|---|---|---|
| The crease filled by, voxels | 0.35 | 0.80 | 1.10 | 1.30 | 1.25 | 0.70 | -0.65 |

At its best it filled the crease by a voxel, and at its widest the knob
had melted and the crease was LOWER than the ball had been. A fillet
adds in the crease and nowhere else, at any width: the same fixture,
joined over eight voxels, is filled by between two and four (held by a
test), with the top of the knob and the far side of the ball where they
were to a fiftieth of a voxel.

**What it costs**, measured in the development build the tests and the
build container's screen run in, one run each, on the same fixture:

| Joined | over 2 | over 3 | over 4 | over 6 | over 8 |
|---|---|---|---|---|---|
| A knob of radius 10 voxels | 1.4 ms | 12 ms | 13 ms | 23 ms | 34 ms |
| A knob of radius 25 | 6 ms | 30 ms | 37 ms | 56 ms | 79 ms |
| A hung cable of 24 runs, a run at a time | 2 ms | | 139 ms | | 429 ms |
| The same cable, its runs together | 3 ms | | 29 ms | | 58 ms |

Those are as it was built. It has been made faster since, and a crash at
big sizes found and mended on the way: a ball of 40 voxels joined over
three, 18.7 ms a move to 8.8 on every core. What was done and what it
measured are in [`PERFORMANCE.md`](PERFORMANCE.md), under "A shape's
set-down, profiled at last".

Two things were built and thrown away on the way to those. Sweeping the
whole box about the shape from each of its corners, which is how this
kind of distance is usually worked out, took 83 ms for the small knob
over three voxels, 333 ms over eight, and a second for the cable over
four, on every move of the pointer: nearly all of such a box is far
from one surface or the other. And a front that was let run along the
body's surface to find the rest of it ran along all of it. The last row
is why a shape still being dragged is now set down with all its pieces
TOGETHER (`Join::set`, the `Together` solid): the smooth minimum of the
body with the nearest of several solids is the nearest of its smooth
minima with each, so it is the same join worked out once.

**Seen on a screen**: three balls set down side by side with joins of
nothing, two and six voxels, a box, a cable laid in a zigzag and a hung
cable. The plain join's crease is a ragged line, the two-voxel one is
clean, and the six-voxel one is a fillet that can be seen from across
the model. The cable is webbed to the body along its length.

**Held by**: in the core, a distance worked out is the distance to 0.15
of a voxel on a ball as far as thirteen voxels from it; the wider the
join the more of the crease is filled, and the top of the knob and the
far side of the ball do not move; a wide join takes up where a narrow
one leaves off; a shape taken out has its rim rounded and nothing
added; set again it leaves no trace, and one undo takes the shape and
its join; the runs of a cable joined widely meet without a rib; a body
lent as a shape is joined as a shape is, and the body away from it does
not swell (which a join read from a clamp does); solids set together
are joined as they are one by one; and for any shape, size, lift, width
and direction the field stays in its band, only gains (or, cutting,
only loses), changes nothing further off than a join of that width
reaches, and clears to the body as it was. In the application: a shape
dragged out with the widest join fills more than with the old widest,
leaves no trace of where it was dragged, and is one undo.

**Not done:**

* A join wider than something is thick reaches over the top of it: a
  smooth minimum raises both surfaces wherever they are within its
  width of each other, by up to a quarter of the width. A thin cable
  joined widely is a little thicker for it, evenly along its length.
  That is what this kind of join is, and a fillet that left the cable
  alone would be a different formula.
* The worked-out distance is thrown away after each shape. Over one
  stroke the body it is measured from does not change, so it could be
  kept and a drag would cost less on every move after the first.
* A shape so big that the box about it is more than twelve million
  voxels is joined over two voxels and no wider, silently.
* Not timed in a release build.

#### Built, 2026-11-24 (C10): vector displacement brushes

Asked for by the maintainer three times, the last: *"Vector displacement
brushes would be good to."* `hani-core/src/solid/relief.rs` and
`hani-app/src/app/maps.rs`.

A stamp image is a height at each point of a square. A vector
displacement map is three numbers at each point: the surface there goes
across, up the square and out of it by so much, so it can lean over
itself. A horn that curls, a stud with a neck, a scale with an undercut.

**What a user has.** Three brushes on the palette, in Add, which makes
thirty-six: *Stud*, *Horn* and *Shingle*, each worked out from a
formula and each leaning over itself somewhere. In the ADD block, *A
displacement map* lists them and the maps that have been taken in, and
*Take in a map…* reads an OpenEXR file. The gesture is a shape's: press
where it goes, drag to size and turn it. Ctrl or alt turns the map
inside out, so that what it raises is dug. Baked in or a body of its
own, mirrored by symmetry, one undo. A brush kept with a map in hand
names it (`add:Map, map:<name>`), and a map taken in is copied into a
`maps` directory beside `brushes`, so a brush and its map can both be
handed to somebody else. (Since 2026-11-28 it is kept in the library
instead, and the `maps` directory is taken into it at the start:
[`LIBRARY.md`](LIBRARY.md).)

**A map is made a shape, once.** There are no vertices here for a map
to move. The surface the map describes is built as a grid of points,
each moved by its displacement, closed underneath with a skirt and a
floor, and handed to the voxeliser an imported model goes through. What
comes back is a body: the map's shape standing on a flat plate. It is
built at three sizes (32, 64 and 128 voxels across the square), and a
stamp reads the finest that is no finer than itself, so that what it
reads is a distance for as far as the model's own field is one.

**Draped on the surface.** The plate is flat and a model is not. The
surface under the stamp is measured first, on a grid of 24 cells across
the square, and the shape is read at a point's height above THAT and
not above the stamp's plane.

**A difference, and not a shape.** A stamp adds to the body's own field
the difference between the shape's field and the field of the flat
plate alone, which is what the map DOES to a flat surface. Where the
map does nothing that difference is nothing, and the body is left
exactly as it was.

**What was built first and dropped**, each found by a test or a screen:

1. *The shape joined to the body as a solid, and the air over it taken
   out as another.* The first stamp stood nothing on the ball: a join
   that takes a solid out put back the body as it was wherever it came
   near, which is right in a stroke that only takes out and erased what
   this one had just added. That is fixed in the join whatever a stamp
   does (`taken_out` in `solid.rs`), and is to the last bit what it was
   for a stroke that only takes out.
2. *The same, working.* Seen on a screen: every stamp left a faint
   dotted outline of its square. Where the map does nothing the shape's
   top and the body's surface are the same surface said twice, by two
   fields that do not agree to the last fraction of a voxel.
3. *The two solids held back from the surface by three quarters of a
   voxel where they are level with it.* It hid the outline and thinned
   every low part of every map, and a test of the rim still counted
   voxels changed where the map does nothing.
4. *The difference*, as built. Two more things the same test found on
   the way: the plate's own side was within the band of the square's
   edge, so the plate now goes six voxels past the square; and its
   floor was near enough that two and a half voxels down the plate's
   field was the distance to the floor, so the floor is deeper.

**Reading the files.** OpenEXR, the first layer with red, green and
blue: red across the square, green up it, blue out of it, in
half-widths of the square, which is how Blender's vector displacement
brushes are baked. A file of up to 512 megabytes, read at no more than
512 pixels a side. Read by the `exr` crate at first; since 2026-11-27 by
a reader of our own (`hani-app/src/openexr.rs`, on `miniz_oxide`), which
reads uncompressed, RLE, ZIPS and ZIP, scanline or tiled, and refuses PIZ,
PXR24, B44 and DWA by name. See proposal 6 in `docs/DEPENDENCIES.md`.

**What it costs**, in the development build, one run each: making a map
a shape at its three sizes, 210 to 230 ms, once for as long as the
application runs; a stamp 64 voxels across on the core's fixture ball,
12 to 18 ms.

**Seen on a screen**: two studs, two horns (one turned by the drag), a
shingle and a leaning dome read from an OpenEXR file written for the
purpose, on the starting ball. Each overhangs as its map says, and no
edge of a square can be found. `docs/images/studio-vector-displacement.png`.

**Held by**: in the core, a map is read the way a picture is laid, with
its first row the top of the square, and what is not a map is refused;
each of the three that come with it has air with the shape over it and
the plate under it; a stud stamped on a ball that curves away by more
than ten voxels under its square stands as high as the map says, has
air under its cap, and leaves every voxel past 0.93 of the way to the
rim exactly as it was, to the bit; a map that digs, digs to the depth
it says, and turned inside out raises by as much; cleared it leaves no
trace. In the application: an OpenEXR file is read as it was written,
one bigger than a map may be is read smaller, and what is not one is
said; a map taken in is kept under a name a file can have and is there
to be read again, and one that displaces nothing, or would hide one
that comes with the application, is refused; a brush file names its map
on either side of `add:`; and a map is stamped by a drag, is one undo,
leaves no trace of where it was dragged, digs with the invert key, and
as a body of its own leaves the body in hand as it was.

**Not done:**

* **Not tried on a map made by another program.** The maintainer asked
  for public maps, ears and noses, to test with. What was found: packs
  that are sold or need an account (Superhive, which was Blender
  Market, BlendKit, CGTrader, Gumroad), and one open research set, GenVDM (CVPR 2025), whose
  code repository says it carries `.exr` results and whose data is on
  Hugging Face. The build container's network refused Hugging Face, and
  attaching the repository to the session was refused by its permission
  rules, so none was fetched. The reader is held by files written here.
* Only the one convention of axes. ZBrush's maps can have their axes
  flipped and swapped, and there is no control for that.
* A stamp is not joined softly, and is not held off the surface: the
  Soft join and the lift are not offered for it.
* A map whose displacement is not nothing at its edge is read as
  nothing over its outermost ring of pixels, as a stamp image is.
* Where a stamp's square runs off the edge of the model there is no
  surface to drape on, and the stamp there is as the search leaves it.
* A map cannot be made here, from a sculpt on the workbench.
* A map's shape is built when it is first taken up, which is a pause
  of a fifth of a second.

#### Mended, 2026-12-04: a map held at its largest, and a body of its own without its plate

Issues 277 and 278, reported by the maintainer on the build with pull
request 273 in it. `hani-core/src/solid/relief.rs`, `solid/lifted.rs`,
`brush/stamp.rs`, `region.rs`; `hani-app/src/app/adding.rs`,
`app/studio.rs`.

**Three faults, each reproduced first** by the application's messages
and pointer events, on `origin/main` (`103476f`):

| | Before | After |
|---|---|---|
| Stud, Horn and Shingle dragged far off the model with the mirror on, in Sculpt and in Transform | Each of the six took the application down: "a field region of IVec3(886, 763, 890) would hold 601656020 samples, past the 67108864 limit" (Stud; 597 million for Horn, 494 million for Shingle) | Held at 128.8, 129.2 and 138.5 voxels from the middle, of 255.2 asked for, and the status line says so. (The tests as committed press further from the mirror plane, so that a stamp and its twin can be told apart; there they are held at 137.4, 137.8 and 147.4, and stamped on both sides) |
| A Rivet dragged out 3000 pixels, at a height of 0.02, 0.35 and 1 | 0 voxels of the body moved: it was taken away | 67,419, 203,931 and 88,668 voxels moved: it is at its largest |
| A map 40 voxels across released in Transform: voxels of its body further than three voxels from anywhere the map changed the surface by half a voxel | 12,289 of 14,980 (Stud), 11,996 of 13,895 (Horn), 10,675 of 14,214 (Shingle): the plate | 0 of 2,107, 0 of 1,090, 0 of 1,732 |

**Why a map took the application down.** A stamp reads the body as it
was before the stroke from a copy of the WHOLE of its box
(`Join::stamp`), and a copy holds 64 << 20 samples and panics past it,
on purpose (`region.rs`). The box is the map's square, wider by as much
as the map leans, by its height, and its height takes in how far the
surface under the square is from the square's plane, which is as much
as half the square wherever the square runs off the edge of the model:
it grows as the cube of the drag. The bound on a drag
(`largest_insert_mm`, `app/placed.rs`) counts the shell of a box
against the memory there is, 255 voxels from the middle on the opening
ball, and knows nothing of what a copy holds.

**What it does now.** In the core a stamp cannot panic on its size:
`Join::stamp` returns a result, `TooBig` where the copy would be more
than one holds, with the body as it was, and `Draped::fits` is the same
question asked beforehand. In the application a map's seat is the
largest that fits (`Hani::held`, `app/adding.rs`): the size the drag
asks for where the stamps of every mirror fit (together, in one copy's
worth: "Round two" below), and otherwise the size found
by halving twelve times between nothing and that, each try a real
measurement of the surface under the map in each mirror. Nothing in it
is a number for a map. The maintainer, of a mend that named the three
maps that come with the application: "But that doesn't help if a new
map is added." So what fits turns on the map in hand, on where it is,
on which way the drag turns it and on each mirror, and going on
dragging the same way leaves it where it is, to a part in four
thousand of the drag (under a quarter of a voxel, by the test). The
status line says *At its largest: drag back in to make it smaller*
while it is held. The stamp's box is also what a stamp can change and
no more: it went down to the floor of the plate a body of its own was
built on, a third of a half-width further.

**A picture stamp.** Past 320 voxels a side its box is refused whole
by the core and the field put back, which took the stamp away, and the
refusal's words went to a status line the stamp's own prompt covers.
The drag's radius is now held at `brush::stamp::largest_radius`, which
is arithmetic from what `StampGesture::apply` asks for (a property test
holds it to the refusal itself, wherever the stamp is and however fine
the body). **And a panic the reading found**: the box was judged
against 320 and the copy is the box padded by the stamp's height and a
quarter more each side, so a stamp as high as it is wide, dragged
through 34.1 to 34.9 voxels from its middle, asked for a copy of 411
voxels a side, 69 million samples, which a copy panics on (arithmetic,
then `a_tall_stamp_under_the_limit_is_pressed` in the core, which
panics with exactly that count with the mend taken out; not tried in
the application as it was). The copy is
judged whole now, and padded for a taller stamp only where that fits.

**A body of its own.** In Transform an insert is always a body of its
own, and a map released there was `solid::body` of the map's shape as
a solid: what is under its displaced surface down to the floor of the
plate it was voxelised on, kept to the square. That slab is the square
base. A map has no underside of its own: its shape is a surface moved,
and what is under it is the body it was moved on. So a body of its own
is now made from the two things there are while the stroke is open,
the body as it was and the body as the drag shows it (`solid::lifted`),
reading the bricks the stroke wrote and nothing else:

* With `b` the field before and `d` the field now, in voxels, a voxel
  is part of it only where the two DIFFER there by more than half a
  voxel, the way round that adds; everywhere else it is empty.
* There it holds `max(d, -b - 1.5)`: the displaced surface on top, and
  underneath a **root** a voxel and a half under the surface as it
  was. Without the root the underside is the body's own surface said
  twice, and the union of the two comes to nought along the whole
  join. With a root and no test of where the fields differ, the root is
  a skin a voxel and a half thick over the whole of the body: the plate
  come back thinner (counted, with the test taken out: 2,516 of 4,908
  voxels for a Stud 40 voxels across).
* Its side is a step, where the difference passes half a voxel, so it
  is two voxels thick at its thinnest. A wedge thinning to nothing was
  worked through on paper and dropped: under a voxel thick it is a
  fringe of specks.
* **No speck.** A piece is kept only if somewhere the map raised the
  surface by more than a voxel: it holds a voxel where the two fields
  differ by more than one, or one beside the surface where the surface
  now crosses an edge out of it more than a voxel off the surface
  before. With that taken out the Shingle, 64 voxels
  across on the tests' ball, is five pieces, four of them specks. (The
  rule was at first a voxel that had been outside the body and was more
  than a voxel inside it, which the review of pull request 280 found
  dropping whole reliefs under two voxels high: "Round two" below. The
  reading at the surface is issue 306, after "Round two".)
* With the invert key (the map turned inside out, digging what it
  raised) the body is what the map TOOK, the same construction with
  both fields read inside out: the cutter that makes the change when
  it is taken from the body.

**What a map lowers is not in an added body, and what it raises is not
in a cutter.** A body set beside another can add to it and cannot dig
it. A map that does both, released as a body of its own, leaves its
raised parts; the same map with the invert key leaves the cutter for
what it then digs.

**Held by.** In the core (`solid/lifted/tests.rs`), counted voxel by
voxel for Stud, Horn and Shingle at two sizes, added and taken, and by
a property test for maps of one to three bumps drawn at random (raised
and dug, leaning, with a square that is or is not nought at its edge),
anywhere on a ball, any size, with a twin in the mirror or without,
either way out and either lift: no voxel of the body is outside what
the drag showed; every voxel of it is one where the two bodies differ
by more than half a voxel, so there is no voxel of a plate; no piece of
it is one the map nowhere raised by more than a voxel; its mesh has no
open edge; and united with the body it was draped on it is the body the
drag showed, which is measured and not counted ("Round two" below: 0.61
of a voxel apart at the worst on the fixtures, and held to one voxel).
For the three maps it is one piece. A relief that nowhere raises the
surface by a voxel leaves a body with no brick in it. **For a map that
is not nought at the edge of its square all of
these hold**: its edge is a cliff the shape of the square in the body
the drag shows (the outermost ring of a map is read as nothing), and
the body of its own has that cliff for a side. In the application: the
three reproductions above, a test a map and a workspace so that each
says what it found, and a stud released in Transform with the invert
key held, which is its socket as a body, a voxel or two proud of the
surface it was dug from and nothing out at the rim of its square. Each
new test was run with its mend taken out and fails; the seeds the
property tests found then are committed.

**What it costs** is in [`PERFORMANCE.md`](PERFORMANCE.md), "A map held
at its largest": a move 64 voxels across as before, 7 to 16 ms; a move
held at its largest 275 to 362 ms, and with symmetry on 0.33 to 0.65 of
a second up to sixteen stamps; the release in Transform a quarter of
what it was.

**Round two, 2026-12-05: what the review of pull request 280 found.**
The three faults were mended and nothing panicked; four things were
not right, and each is mended with a test that fails without it.

1. **A relief one to two voxels high was kept or dropped by where the
   surface lay across the grid.** A piece of a map's own body was kept
   if it held a voxel that had been outside the body and was more than
   a voxel inside it. Where the lowest voxels outside the old surface
   are `o` voxels over it, that asks for a rise of more than `1 + o`
   (arithmetic), and on a flat face along the grid `o` is one number
   for the whole face: the reviewer raised a plateau 1.8 voxels with
   `o` at 0.9, 441 voxels of it, and was handed a body with no brick.
   A piece is now kept if it holds a voxel where the two fields differ
   by more than one: where the map raised the surface by more than a
   voxel, wherever the voxel lies. It is the rule the reviewer tried
   (`was - is > 1 && is < 0 && was > -1.5`) said as "inside the lifted
   body and raised by more than a voxel", which is the same voxels: the
   root is what puts a voxel 1.5 under the old surface outside it.
   `a_low_relief_on_a_flat_face_is_kept_wherever_the_face_lies` lifts
   a plateau 1.2, 1.5, 1.8, 1.95, 2.2 and 2.6 voxels high off a flat
   face at five places between two planes of voxels: one piece all
   thirty times, where the first rule dropped eight of them, and one
   0.8 of a voxel high leaves nothing at all five.

   **And the test of it could not fail**: it counted the very voxels
   the rule keeps. What is measured now is the surface: along 33 by 33
   lines through each stamp's square, wherever the stamp raised the
   surface by a third of a voxel or more, how far the point where the
   line meets the body the drag showed is from the body before united
   with what was lifted. Measured: nought for a Stud, and 0.61 of a
   voxel at the worst over the Horn and the Shingle at four seats (on
   top at two sizes, aslant, and with a twin that overlaps it), added
   and taken, and the plateaus; held to one voxel there and in the
   property test, which was also run once at 400 cases and passed. Half
   a voxel of it is the construction's own: the body's side is where
   the two fields differ by half a voxel, so a skirt that rises by less
   is left off. In the application the same measure is on the three
   maps released in Transform: 0.00, 0.62 and 0.62. **How far, and not
   how far down the line**: the distance down the line was measured
   first, as the reviewer measured it, and at the foot of a steep side
   it is the height of the side (1.97 voxels for a Shingle set aslant,
   which is 0.53 from the union). A side steepened so that the mesher
   finds it where the difference passes half a voxel was built, brought
   the worst from 0.61 to 0.53, and was dropped: for eight hundredths
   of a voxel it changes the field beside the body, which the review
   had been over as it is.
2. **The tests named "held at its largest" did not hold the search**:
   they passed with its twelve halvings cut to one. Each now asks that
   a hundredth larger does not fit, and that two drags asking for
   different sizes between what fits and the bound are held at the
   same size (0.04 of a voxel apart at the most, measured). And on a
   ball no test told "fits in every mirror" from "fits in the first":
   `a_map_is_held_by_what_fits_in_the_mirror_too` sets a block down to
   one side of the mirror and presses the map on the other, where the
   twin's stamp is the larger (34.6 million samples to 32.4), and a
   Stud is held at 110 voxels from its middle where on the ball alone
   it is 118. With the search cut to two halvings all eight tests fail
   (to one, with a mirror on, nothing is set down at all); with only
   the first mirror measured, that test alone fails, as the reviewer
   said it would.
3. **With symmetry on, a move of a map held at its largest was
   seconds**: each mirror's stamp was held to a copy of its own. The
   stamps of every mirror together are now held to what one copy
   holds, so with three mirrors or eight copies round an axis a map is
   half the size across it is alone (144 voxels for 283), and with
   sixteen copies 122. A move is then a third to two thirds of a second
   where it was a half to five and a half (measured, in release:
   [`PERFORMANCE.md`](PERFORMANCE.md)). With no symmetry nothing is
   changed.
4. **A row of picture stamps laid with a brush larger than a stamp
   may be laid nothing and said nothing.** Each stamp of a row is now
   held at the largest, as one stamp dragged out is, the row's steps
   with it, and the status line says *At its largest: a smaller brush
   lays smaller stamps* while it is laid. How a row is paced and what
   it costs are untouched (issue 279).

**Issue 306, 2026-12-09: a bump a voxel high, dropped.** The property
test failed once in CI: one low bump leaning far over, 1.05 voxels from
the union where one is allowed. The measure was right (the nearest point
of the union from the worst point, by 20,000 ways and by a grid a
fiftieth of a voxel fine, is 1.0546 and at most 1.0560 away, where
`apart` said 1.0546), and the point is the bump's top: the body lifted
was empty. Under a stamp the field now is not a distance, and under that
top it fell 0.76 over the first voxel down, so the two fields differed
by 1.05 at the surface and by 0.98 at the most at any voxel under it,
and nothing stood proud. A voxel now stands proud also where the surface
crosses an edge out of it more than a voxel off the surface before, the
field before read at the crossing: 1.06 there, 0.75 for a film three
quarters of a voxel high, and the plateau's own height on a flat face
wherever it lies. The bump is then one piece of 99 voxels, 0.52 of a
voxel from what the drag showed
(`a_relief_that_rises_a_voxel_between_voxels_is_kept`). The surface
alone was tried first and dropped: in its first hundred draws the
property test found a map turned inside out whose field is steeper than
a distance, and a piece it then dropped held a voxel more than a voxel
inside the body shown that had been outside it. Both readings are kept,
and both seeds are committed. Then 4,000 draws found a third that was
the measure's: a map turned inside out and lifted as a cutter, read
1.0067 voxels off at the cliff of its rim where 20,000 ways from the
same point found the union 0.3376 away. Its twenty-nine ways had all
missed. Where they put a point past the bound, the test now looks again
over 4,096 ways spread evenly, which is still never less than the true
distance. And so was the draw CI first failed on, before proptest
shrank it: two bumps and a twin, 1.0076 by the twenty-nine ways at a
point the 4,096 find 0.13 off. Shrinking walked from it to the one bump
whose top truly is 1.05 out, which is the fault mended above. That draw
passes now with the reading at the surface taken out (0.99), so it is
the named test that holds the mend, and the seed the measure's.

The review then laid films under a voxel on eleven bodies, and on a ball
with a map already released 1.5 voxels high one 0.9 of a voxel high was
kept, 1,015 voxels: the field before is not a distance there either. It
is 1.0 to 1.62 as steep as one within three voxels of that bump's middle
and surface (central differences), and the reading at the crossing said
1.008. That reading is now divided by how steep the field before is at
the voxel, which makes it a distance again to first order. Films 0.9 and
0.95 high on that body leave nothing, on top and aslant, and 1.15 is one
piece (`a_relief_under_a_voxel_high_on_a_stamped_body_leaves_nothing`).
Where the field before is flatter than a distance, as over a narrow pit
or a narrow bump, a steepness under one made the reading longer, and the
review of 2285aa6 found 27 of 768 films under a voxel kept, up to 1,082
voxels each: a plateau 0.75 high taken out aslant over a pit 6 deep
rose 0.923 at the most, read 1.013 at the crossing, and kept 904
voxels. The steepness is now never less than one, so the division only
ever shortens a reading
(`a_relief_under_a_voxel_high_over_a_narrow_pit_leaves_nothing`; with
that bound taken out by hand it alone of the lifted tests fails, 904
voxels kept). Of the 768, 2 under a voxel are kept, where `origin/main`
keeps none: a plateau and a dome 0.95 high taken out over a groove
carved with a Draw (rising 0.945 and 0.869; 1,005 and 727 voxels),
whose crossing reads 1.035. Taking the steepness at the steeper end of
the edge was tried for those two and changed no count on either set of
films, so it is not in. Of 576 films 1.05 to 1.3 high, 569 are kept,
and none that `origin/main` keeps is dropped. The third round's review
found a third film on that groove among the 576, kept here and dropped
by `origin/main`: a dome 1.05 high, taken out, that rises 0.960 (859
voxels; its crossing reads 1.112). The three are issue 316. That review
also counted, of the 576, 24 kept although they rise under a voxel, 23
of them kept by `origin/main` too: domes on bodies worked with Draw
three times, Draw as a row and Inflate three times, added as well as
taken out, rising 0.771 to 0.999, by the reading at the voxel (issue
312). The help and the changelog say so in a parenthesis. The films that a
steepness under one had kept and that rise over a voxel (21 of the 768
at 0.9 and 0.95 high, rising 1.001 to 1.182, among them those over a
pit released 3 deep, 1.009 to 1.021, and 3 of the 576) are dropped
again, as on `origin/main`. A rise read across a brick face is read the way round that adds
(`a_rise_read_across_a_brick_face_is_read_the_way_round_that_adds`).
Timed on one thread (`what_a_move_of_a_map_costs`, in
[`PERFORMANCE.md`](PERFORMANCE.md)), the reading at the surface adds 2.8
ms by the least and 1.5 to 2.8 by the median to the release of a map at
its largest, and the division 0.3 to 1.1 ms of that. On all threads the Horn at its largest releases in
about 44 ms where `origin/main` takes about 29, in both rounds, and why
spreading it over the cores costs ten times what it costs on one was not
found (issue 314).

**The bound is now two voxels.** The review's 2,000 draws 1.0 to 1.3
voxels high found one more past one voxel: a cutter of two bumps, 1.0063
off by the test's ways, by 20,000 ways and (1.0068) by a grid a fiftieth
of a voxel fine, and the body before alone is as far, so nothing lifted
is near. The first bump's piece, 10 voxels, was dropped: at its voxels
the fields differ by 0.988 at the most and the crossing reads 0.995 at
the most, and the surface between those edges stands 0.006 of a voxel
further. The lift reads the rise at voxels and on edges, and a top
inside a cell falls between them. The maintainer, of that: *"Okay that
seems rather stringent for what is a prop test fed random inputs. I
ain't gonna be mad if you set the delta to 2 voxels or something"*. So
`MOST_APART` is 2.0: the property test holds that the surface is nowhere
two voxels out, and what is kept or dropped near one voxel is held by
the named tests. A surface between one and two voxels out is no longer
seen by it: the review moved the made surface 1.1 in and the maps that
come with the application read 1.13 to 1.62 apart, which failed the old
bound and pass this one. Moved 2.5 out or in, seven of the eight
lifted tests fail, the property test with them, by the voxels outside
the body shown or missing from it; the bound itself read no more than
1.93 in those runs. Rerun with the mends in, at the
old bound of one voxel: the same 2,000 draws, that one past it (885 s);
4,000 draws of the property test in release, none (2,076 s). At the
bound of two, 4,000 draws in release all pass (2,054 s). The two
stamped draws of issue 312 are still kept, by the reading at the voxel:
with that reading taken out none of the 81 draws under a voxel leaves a
body.

**Not done:**

* **Not seen on a screen.** The desktop was the maintainer's while this
  was built. What to look for: a Stud, a Horn and a Shingle dragged far
  off the edge of the model in Sculpt, with a mirror on and off, stay
  the size they reached and the status line says *At its largest*; a
  Rivet the same; with three mirrors on, or copies round an axis, the
  size they stop at is about half what it is alone; a row of rivets
  with the brush at its largest and *Height* at 1 is laid, at the
  largest a stamp may be; and in Transform, a map released and then
  moved away with the gizmo has the body's curve for an underside and
  no square anywhere, with a lip of two voxels round its foot. **And a
  map dragged out until its square runs off the edge of the model**: it
  is stamped on ground that is not there (so on `origin/main` too), and
  how that looks was not seen.
* **What fits is not always one size and everything under it.** The
  surface under a map is read at 25 by 25 points, and a narrow hole in
  the model steps on and off those points as the size changes, so a
  size can fit where a smaller one does not. The size held can then
  jump as the drag goes on (23 voxels in the reviewer's fixture), and
  *At its largest* can show while a larger size would fit. Not mended:
  for a ticket.
* **A move at the largest is a third of a second**, and up to twice
  that with sixteen stamps. For one stamp the largest was not lowered
  for it. What is wanted is a coarse preview while a map that size is
  dragged, or a stamp that reads the body a slab at a time and has no
  box to outgrow. With sixteen copies and three mirrors, 128 stamps, a
  move is over a second, held or not: that is what 128 stamps cost.
* A picture stamp with symmetry on is not held together as a map is.
* **A map is still stamped in Sculpt**, into the body in hand, on every
  move, and not placed as a shape is and united when done. The
  maintainer asked whether that had been so and was reverted; it never
  was (the first map commit dropped it), and it cannot simply be made
  so: a map lowers as well as raises, and a union only adds.
* Held at its largest and turned by the drag, a map's size changes a
  little as it turns: what fits turns on how its box lies across the
  grid. A test turns one and finds it still held and still there; how
  it looks as it turns was not seen.
* The lip round the foot of a body of its own, two voxels high where
  the map's rise passes half a voxel, is a step and not a slope.
* A map's own body reads the whole stroke, which for a map is its
  stamps and nothing else. `solid::lifted` would lift whatever else a
  stroke had done with them.
* Of issue 306: a top that stands inside a cell, between the voxels and
  edges the lift reads, is not read, and a piece may be dropped whose
  surface stands a hundredth of a voxel past one (issue 313); the
  reading at the voxel is not divided by how steep the field before is,
  which keeps some films under a voxel on a stamped body (issue 312);
  three films taken out over a groove carved with a Draw are kept (two
  0.95 high and a dome 1.05 high, rising 0.869 to 0.960, 727 to 1,005
  voxels; issue 316); films that rise just over a
  voxel on some stamped or brushed bodies (a narrow pit or bump, a pit
  released 3 deep, a Smooth laid on a Draw) are dropped (rising 1.001 to
  1.182, 24 of the review's 1,344, all dropped on `origin/main` too); and
  the Horn at its largest
  releases 15 ms slower on all threads, not explained (issue 314).
* Mesh models dragged large (the foot of issue 277), and a soft join
  or a lift for a map (issue 44).

## 19. Smooth that reaches, and Smooth all over

Asked for by the maintainer on 2026-11-29: "Also smooth doesn't seem
strong enough. And there should be a 'smooth' transformation that is a
button you can click to apply smoothing to the current object at some
strength, repeatedly."

### 19.1 Why Smooth was weak

The Smooth brush blended each voxel toward the mean of its six
neighbours. That is one step of diffusion, and diffusion spreads as the
square root of the steps: a form `L` voxels across took on the order of
`L²` stamps to go, whatever the brush's size. Measured with
`examples/smooth_reach.rs` (a bump on a ball, a brush three times the
bump's width, strokes until the bump is half its height): at 0.8 a bump
of 5 voxels took 3 passes, one of 10 took 12, one of 20 took 47. The finer
the voxel, the more voxels a form is, so the same brush did less the finer
the model.

### 19.2 What a stamp does now

`brush/reach.rs`. A stamp of Smooth whose reach, 0.6 of the strength times
the pressure times the radius, is past 1.9 voxels also moves the surface
toward a copy of itself smoothed by a Gaussian of that width, the move
added to the six-neighbour blend the stamp always made (19.5). Under 1.9
voxels it is the stamp it was, to the bit; from 1.9 to 2.8 the wider
smoothing comes in by degrees. (Until round three the reach was half, and
it began at 2.5 and was whole at 5.) The copy is made on a grid of cells some
voxels across, the mean of the field over each, so that its cost does not
grow as the cube of the reach. It is read only at the surface: each voxel
is moved by how far the smoothed surface lies from the point of the
surface under it, so every voxel along a normal moves alike and the band
stays a distance field. Twice-blurred and once-blurred are combined
(`2 d₁ - d₂`, with weights that also cancel the grid's own rounding) so
that a large form is rounded far less than a blur alone would round it,
and the move is held between nothing and the once-blurred move, so that
it never goes the other way. The mask, the falloff, the pattern and the
pressure weigh it as they weigh every brush.

The same stamp is what Shift does and what a pen button set to *Smooth
while held* does: a test strokes with the Smooth brush, with Shift and
with the pen button, and compares the fields to the bit. A brush made
with a Smooth amount takes the same wider smoothing for its share
(`brush/compound.rs`). So a kept brush or a preset
with Smooth in it, Polish among them, smooths harder now, as the plain
brush does, when it is big or strong enough to reach.

`examples/smooth_reach.rs`, a bump on a ball under a stroke of a brush
one and a half times its width, passes to halve the bump, how far a ball
with no bump came in under the same passes, and how many of the band's
voxels are off one by more than a tenth after them:

| bump voxels | brush radius voxels | strength | passes to half, main | now | ball shrink, main | now | band off, main | now |
|---|---|---|---|---|---|---|---|---|
| 2 | 3 | 0.4 | 1 | 1 | 0.01 | 0.01 | 29 of 800 | 29 of 800 |
| 2 | 3 | 0.8 | 1 | 1 | 0.02 | 0.02 | 31 of 799 | 31 of 799 |
| 5 | 7.5 | 0.4 | 6 | 6 | 0.07 | 0.07 | 640 of 4,503 | 640 of 4,503 |
| 5 | 7.5 | 0.8 | 3 | 1 | 0.07 | 0.04 | 642 of 4,503 | 36 of 4,364 |
| 10 | 15 | 0.4 | 23 | 3 | 0.20 | 0.04 | 8,069 of 19,914 | 203 of 17,256 |
| 10 | 15 | 0.8 | 12 | 1 | 0.21 | 0.03 | 8,208 of 19,996 | 686 of 17,312 |
| 20 | 30 | 0.4 | 94 | 4 | 0.42 | 0.07 | 61,627 of 101,887 | 1,950 of 66,694 |
| 20 | 30 | 0.8 | 47 | 2 | 0.42 | 0.09 | 61,653 of 101,911 | 6,066 of 67,348 |

In voxels, and alike at 0.25 and 0.1 mm a voxel; main's columns are
this code with the wider smoothing turned off, which is main's brush to
the bit. Round two's, before the blend was kept and the reach changed:
passes 1, 1, 6, 2, 10, 1, 5, 2; shrink 0.01 to 0.07 but for 0.17 in the
fifth row; band off 29 to 1,327. What a stamp costs is in
`docs/PERFORMANCE.md`.

**Who gets it.** The default Smooth brush, 3 mm, at the strengths a user
sets, on bumps 5 and 10 voxels across (`examples/smooth_reach.rs
defaults`): the reach in voxels, and the passes to halve the bump, main
against now. Main's brush is the same at every reach.

| voxel | strength | reach, voxels | 5-voxel bump, main | now | 10-voxel bump, main | now |
|---|---|---|---|---|---|---|
| 0.25 mm | 0.1 | 0.72 | 20 | 20 | over 40 | over 40 |
| 0.25 mm | 0.2 | 1.44 | 10 | 10 | over 40 | over 40 |
| 0.25 mm | 0.4 (Smooth's own) | 2.88 | 5 | 1 | 24 | 5 |
| 0.25 mm | 0.8 | 5.76 | 3 | 1 | 12 | 1 |
| 0.1 mm | 0.1 | 1.8 | 19 | 19 | over 40 | over 40 |
| 0.1 mm | 0.2 | 3.6 | 10 | 2 | over 40 | 5 |
| 0.1 mm | 0.4 | 7.2 | 5 | 1 | 21 | 2 |
| 0.1 mm | 0.8 | 14.4 | 3 | 1 | 11 | 1 |

So the brush the application opens with, 3 mm at 0.4 on the model it
opens with, 0.25 mm, has the whole of the wider smoothing, and a strength
of 0.1 is main's brush on either voxel, as 0.2 is on 0.25 mm. A pen's
pressure scales the reach as it scales the strength.

**Shift smooths at the Smooth brush's strength**, whatever brush is in
hand, at the radius of the brush in hand, and so does a pen's button set
to *Smooth while held* (`effective_brush`, `app/strokes.rs`). It took the
strength of the brush in hand before round three, and over Draw's 0.15 a
Shift stroke was the old smooth at either voxel. Draw's own strength is
left alone; the Smooth brush's strength is set by choosing Smooth.

### 19.3 What a stamp costs, round two

The pull request as first opened made a big or strong Smooth stamp hold
the window two to eight times as long, and was held back for it.
Round two, all in `brush/reach.rs` and `brush/runs.rs`, measured in
`docs/PERFORMANCE.md`:

- **Runs of four.** A reaching stamp went voxel by voxel, without the
  runs every other brush takes. `Further::write_four` is the write four
  voxels at a time, to the bit (the tests that run every brush with and
  without its runs compare them), and a four all at an end of the band
  with its neighbours is the blend and nothing more.
- **A copy kept for three stamps.** Made a little ahead along the
  stroke, by twice the last stamp's travel, and used while the stamp's
  box is inside it and nothing but these stamps has written the field
  (the field's count of writes). The third stamp moves toward a
  smoothing of the field two stamps old. A pass more for two rows of the
  table above.
- **A blur of only the cells read**, and a row along X that holds one
  value worked out once: about half the blur's work.
- **On one core**, the copy, but for its reading when that is large: on
  a loaded machine each pass across the cores waited for the slowest.

Tried and dropped: reading two voxels a cell along each axis (the copy
four times cheaper for the largest brush, and the surface along a long
stroke more than a voxel uneven); rows half a cell apart (a ball came in
2.4 voxels in three passes of the largest brush).

**Looked at, and a fault found.** `a_long_smooth_stroke_to_look_at` in
`crates/hani-gpu/tests/offscreen.rs` draws three passes of a Smooth of 40
voxels at 0.8 over the bumpy ball the lighting tests use, and three
clicks of Smooth all over at full strength. As round one left it, both
sank each knob whole into the ball: a flat disc with a ring round it
where the knob had met the ball. The move was cut off at what a stamp may
move the surface, a voxel, and for a form much smaller than the reach
the cut-off move is the same everywhere on it, so the form went in as it
was. Now every move of a stamp is scaled alike so that the largest is a
voxel (`scale_for`), estimated from the copy's cells that hold surface,
and a click has one scale for the whole body. Drawn again, the knobs come
down rounded and nothing rings them. The bump table's passes are the same
in every row.

**The grid, looked for.** `smooth_reach terrace`: three passes of the
largest brush, 100 voxels at 0.8 (a reach of 40 on cells of 20), over a
ball of 1200 voxels and one of 300, the surface along the stroke every
half voxel. What of it is at the cell's period: 0.001 voxels on both,
under what is at 13, 17, 23 and 29 voxels (0.001 to 0.02). Nothing of
the grid is left in the numbers, and nothing was seen of it in the
picture. The surface came in 0.31 and 0.08 voxels on average, 0.33 and
0.13 most from that (0.65 and 0.16 before the scale). A bare ball is no
test on its own: the wider smoothing leaves a ball much rounder than its
reach nearly as it is, and a stroke of it over the offscreen tests' ball
wrote nothing.

### 19.4 Smooth all over

`app/smooth_body.rs`, and `Volume::smooth_all_over` in the core. A
*Smooth* button and a *Strength* (0.05 to 1, 0.5 to begin with) at the foot
of DEFORM in Transform, where the verbs on the whole body in hand are. A
click is a stamp of Smooth 16 voxels in radius laid everywhere at once at
the strength, with no falloff, a piece of the body at a time, all read
from the body as it was before the click: less what the mask protects,
the paint carried onto the new surface as a stroke carries it. One click
is one undo entry. On the 30 mm figure at 0.1 mm a click took 170 to 540
ms, so it is worked out on a thread of its own on a copy of the body; a
second click while one runs is refused, with a status line, and a
smoothing of a body that changed while it ran is thrown away. In a
combining folder it smooths the body in hand, as the deformers do. Its
strength is not kept in a file, as the deformers' amounts are not.

**Held by**: in the core, the wider smoothing comes in by degrees and only
past its least; a strong big Smooth halves a bump a third its width in
two passes; a smoothed ball shrinks less than the old brush for the
detail taken; a plane stamped over and over stays where it is; nothing
outside the ball or under the mask moves; the band stays a distance
field; a stamp only blends toward its targets (a property); a knob on a
neck comes down and never up; the coarse blur is the plain blur (a
property); smoothing all over lowers a bump, keeps the mask, undoes, and
is the same every time. In the application, by its messages: a click
lowers a bump and undo puts it back to the bit; a second click smooths
further; a click while one runs is refused; what the mask protects is not
smoothed; the paint stays on; the strength is held to its range; and
Shift, a pen button and the Smooth brush are the same smoothing.

### 19.5 Round three: a smooth that looks like one

Held back again after round two, with four things to do; two of them
decided for it.

**The look.** Round two's close pictures showed the knobs under a big
Smooth stroke coming out as pucks: lower, with a crisp rim where the top
met the side, a crease at the foot, and a dimple on one. The wider move
had taken the place of the six-neighbour blend at full degree, so the
bulk went down and the fine shape went with it unrounded. Now the move is
added to the blend (`brush/reach.rs`, `Further::write` and
`write_four`, to the bit alike): what the old stamp would do at that
strength is still done. Measured along a profile through a knob's middle
(`smooth_reach profile`, `docs/PERFORMANCE.md`): the sharpest bend falls
every pass, at 0.4 and at 0.8, with the default brush and one four times
the knob's width, until it is what the same measure makes of a plain
ball, and no top appears that the plain ball does not show. The dimple
was the wider move alone carrying the knob's place below the surface
round it (0.1 to 0.15 voxels after six passes of the 40-voxel brush); it
is gone with the blend kept. Looked at: `a_long_smooth_stroke_to_look_at`
now draws 1, 2, 3 and 6 passes at 0.4 and 0.8, far and close.

**Shift** smooths at the Smooth brush's strength, whatever brush is in
hand (decided; 19.2).

**The default Smooth is the new smooth** (decided). The law of the reach
is 0.6 of strength times pressure times radius, begun at 1.9 voxels and
whole at 2.8, so that 3 mm at 0.4 on 0.25 mm has all of it, and 0.1 is
main's brush on either voxel (19.2's table). At those defaults a bump 5
voxels across halves in one pass (main 5) and one of 10 in five (main
24). Three quarters, begun at 2.25, took the second in 3 and made every
big brush's copy wider; half, begun at 1.5 and whole at 2.4, took 8.

**The cost.** The next copy is made a part a stamp over the five a copy
now serves, where the stroke will be when it is wanted (`make_next`),
and blurred at the last of them, so a stroke going on in a line makes no
whole copy at any one stamp after its first two. Measured on one core
with `examples/stroke_work.rs`, the work of a stamp, and with
`what_a_stroke_costs` (`docs/PERFORMANCE.md`).

**The crash.** The application's tests died once on round two's branch
with SIGSEGV. The core dump's backtrace (`coredumpctl info`) has the
faulting thread in the Vulkan loader, `vkEnumerateInstanceExtensionProperties`
jumping to a null pointer, called from `wgpu` making an instance for
`viewport::apply_tests::the_meshes_of_a_forgotten_body_come_back_for_reuse`,
while another test thread was in `vkCreateInstance` for
`the_hidden_set_reaches_the_renderer_on_the_frame_it_is_published`: two
instances made at once, the loader's race, of a kind with issue 247. No
thread was in the brush or in anything of this branch. Six more whole
runs of the suite on the merged branch, at load 22 to 36, did not crash.
Not shown on main, where the maintainer's twenty runs did not crash
either; it is rare.

**Not done:**

* **What a stamp costs is not in the budget set for it.** By the least
  of three rounds of `what_a_stroke_costs` (load 16 to 45): the opening
  ball's edit median 0.935 ms a frame against the 0.6 asked (main
  0.288); the 3 mm brush at 0.0625 mm 21.7 against main's 3.9, where 1.5
  times was asked; 8 events a frame 76.3 against the 11 asked. The 8 mm
  brush's 95th percentile, 82.7 against main's 70.6, is within the
  quarter asked (on one core, `examples/stroke_work.rs`, 1.29 to 1.50
  times). What costs it is that the default and the replay's Smooth now
  reach: the ball's stroke at 0.5 had a fifth of the wider smoothing in
  round two and has all of it now, and on one core most of its stamp is
  the copy. Not shown to be the least it can be: coarser cells for a short
  reach, the copy across the cores for a small brush, and one copy for
  the several events of a frame are not tried.
* The band of a strong Smooth of 30 voxels is off by more than a tenth at
  6,066 voxels of 67,348 after its two passes, against 61,653 of 101,911
  for the old brush after its 47; with the wider move in place of the
  blend it was 79. Keeping the blend is what costs it.
* A plane stamped sixty times at one place moves 0.057 voxels (the old
  brush 0.004): the grid's own error, which grows with the reach.
* A click of Smooth all over makes every piece's copy twice, once for
  the scale; what that costs is in `docs/PERFORMANCE.md`.
* Not seen on a screen by a person; the offscreen pictures are the
  nearest. What to look for: a long stroke of a big Smooth over a fine
  model, for a grain left by the grid of cells or a ring round a knob;
  the button's row at the foot of DEFORM; the status line while a large
  body smooths.
* The button's strength is not kept between sessions.
* In the web build the click smooths on the window's thread, which waits
  for it; not measured there.
* The button has no key.

### 19.6 Round four: the wider move once a frame

Held back after round three for the cost alone: the look was right. Four
marks (`what_a_stroke_costs` against main under the same load: 8 events a
frame within 16 ms; the 3 mm brush at 0.0625 mm within twice main's edit
median; the opening ball within 0.6 ms; the 8 mm brush's 95th percentile
within a quarter over main's) and four ways in, each measured
(`docs/PERFORMANCE.md`, "Round four").

**One, kept.** Where the caller ends its frames
(`BrushScratch::smooth_by_frames`, `finish_frame`; the application ends a
frame at the last pointer move of it and at a stroke's end,
`app/strokes.rs`), the first stamp of Smooth in a frame is made whole and
every later one is the old six-neighbour stamp, kept as a record. At the
frame's end the kept stamps' wider move is made once, against one copy a
group, a brick to a core (`brush/reach/frame.rs`). A frame of one stamp is
the stamp to the bit. Tried on the way and dropped: the weights added up
voxel by voxel as the stamps went (the fine stamp 1.4 to 1.5 times main's
on one core); the copy made at the frame's end (a crease across a knob in
the picture); every stamp of a frame kept (the ball's edit 5 to 12 times
main's).

**Two, dropped for the look.** The wider move not written under a
two-hundredth of a voxel, and a brick where nothing passes not touched,
left a plain ball's sharpest bend 0.043 after six passes of the 40-voxel
brush at 0.4 where it is 0.004.

**Three, not tried.** **Four** is one copy a group a frame, by
construction.

**The same to the eye and the table.** The passes to halve within one in
all 32 rows of the table and the defaults; the sharpest bend after six
passes within a hundredth by frames of two (the application's replay lays
two events a frame) and up to 0.023 more by frames of eight with the
12-voxel brush; the offscreen pictures not told from round three's.

**The streaks** on the largest knob after six passes at 0.8 are in the
field: they stay after the whole body is made a distance again, and go
when a large cell reads every row of its voxels in place of every fourth.

**Not done:**

* **Three marks are not met, and the fourth only by the least of three.**
  By the least of three rounds at load 9 to 33: the 3 mm brush 4.47 ms a
  frame against main's 2.46 (1.82 times; by the median 2.44); eight
  events a frame 17.8 ms (median 31.5) against 16; the opening ball 0.70
  against 0.6 (main 0.13); the 8 mm brush's 95th percentile 1.89 times
  main's (median 1.41) against 1.25. On one core a frame's end costs more
  than the stamps' own wider writes it replaces (`stroke_work`, two to
  three times main's at frames of two and eight); it gains by going across
  the cores. What would have to give: for the ball, whose frames are mostly
  of one stamp, the copy across the cores (way three) or a shorter reach for
  the opening brush; for 8 events and the 8 mm brush, a frame's end that
  visits only the band (the volume's settled lines, or each brick's own data
  read in place of a snapshot).
* **A ball shrinks more by frames**: up to 0.13 voxels more at half a bump
  (the 30-voxel brush at 0.4, 0.20 against 0.07), not within a hundredth.
* By frames of eight the 12-voxel brush at 0.8 leaves a sharpest bend of
  0.037 after six passes, 0.014 stamp by stamp, on a plain ball as on the
  knob.
* A mirrored stroke's twins are 0.033 voxels apart (0.013 stamp by stamp):
  the first stamp of a frame is made whole and its twin kept.
* A pen whose pressure changes along a frame comes out 0.30 voxels from
  stamp by stamp of the 4.01 the stroke moved: one reach a group.
* A brush of the studio's own with a smoothing amount (a tip, or a mix of
  actions) makes its wider move a stamp at a time, as in round three.
* The streaks: reading every row of a large cell is sixteen times its
  reading (arithmetic), not measured, not done.
* Not seen on a screen by a person.

### 19.7 Round five: the review's findings

The cost as round four left it was accepted on 2026-11-30 (the
maintainer: "I figure we're gonna ping pong back and forth on
performance", and "I'm willing to accept 15ms or even 20ms to land a
feature"); what is left of it goes to issue 262: a frame's end that reads
only the band, the copy across the cores for a small brush, every row of a
large cell read (the streaks), the 3 mm brush at twice main's, eight
events a frame within 16 ms and the 8 mm brush's 95th percentile within a
quarter over main's (the opening ball's 0.6 ms is met, 0.40), and a faster
press of Smooth all over. Seen on a screen by the coordinator: Shift with Draw in
hand, three passes over a 1 mm horn, leaves a soft rounded knob and the
horns beside it untouched. Round five mends what the adversarial review
found, each measured in `docs/PERFORMANCE.md`, "Round five".

- **A stale copy.** Every brush told Smooth's kept copy it was current, so
  Draw then Shift moved the surface toward a copy of the field before the
  Draw. Now the copy, the next copy, the frame's kept stamps and the way
  the stroke was going outlive only Smooth's own writes
  (`ReachScratch::stamped`, `continues`); any other write, an undo
  included, leaves them behind the field's count of writes, and a volume
  starts its count where no other volume's is. Held to the bit against a
  fresh scratch, in the core and through the application's pointer
  events.
- **Frames.** A frame now ends on every way out: at its last move whether
  that stamped or ran off the model, after the moves of a frame are
  handled, at a stroke's end, and before any other brush's stamp
  (`Hani::end_the_frame`, `Brush::stamp`). A group keeps three stamps at
  most (`frame::MOST_KEPT`, chosen by measuring 1, 2, 3, 4, 6 and none),
  and a voxel the frame's end leaves near nought with no crossing beside it
  is taken to its side's half voxel.
- **A light touch of a big brush.** The copy's cell is never finer than a
  twelfth of the brush's radius (`CELLS_TO_THE_RADIUS`).
- **Smooth all over.** A press at strength `s` does what a pass of the 3 mm
  Smooth brush at `s` does under its middle: four writes against one copy
  (`brush/reach/press.rs`), then voxels near nought with no crossing pushed
  out (`brush/reach/tidy.rs`). The window asks for frames while a body
  smooths (`Why::SmoothBody`) and the status line says how far through it
  is (`PressProgress`), so a press of a second or three does not hold the
  window still; and the copy back from the worker marks for the mesher
  only the bricks the press wrote.
- Small: the compound test's loosened assertion tightened back; `shift_four`,
  `write_four` and `six` are safe functions with the `unsafe` inside.

**Not done:**

* A ball shrinks more by frames than stamp by stamp (round four's table).
* Thin features get none of the wider smoothing: a rod three voxels across
  and a cone's tip came out of the brush to the bit as without it (the
  review), since `scale_for` scales the whole stamp by its largest move.
* The result depends on how many stamps a frame holds, within a tenth of
  the stroke's move (`frame_tests.rs`, `a_stroke_by_frames_is_within_a_tenth_of_its_move`).
* A press on the opening ball took 0.69 to 0.75 s at 0.5 and 0.47 to 0.52
  s at 1.0 on a quiet machine (the least of three, load 3), 0.79 to 1.22 and
  0.57 to 0.88 at load 14 to 16; not measured in the web build, where it
  runs on the window's thread and the window waits. The copy of the body is
  still made on the window's thread (5 to 22 ms measured), and peak memory
  is still about three times the body's (the body, its copy and the undo's
  prior bricks). A press writes every brick the surface is in, so most of
  the surface is meshed again on the window's thread when it lands.
* The button not seen on a screen since round five.

### 19.8 Round six: more strength never smooths less

From the second review of pull request 250, which found that a stronger
Smooth smoothed sharp forms less: under the opening brush three passes
left a ridge of 6 voxels 2.92 high at a strength of 0.5 and 4.74 at 0.8,
and a brush of 30 voxels cut a horn by 17.6 at 0.3 and by 11.5 at 0.8;
that a light touch of a big brush changed the surface more than a firmer
one (14.38 voxels at a pressure of 0.1 against 5.48 at 0.3); and that a
press leaves voxels that say a surface is near where there is none.

**The cause.** Two things, and a third that was the review's fixture.
Every move of a stamp was scaled so that the largest was a voxel
(`scale_for`), and the largest was read off a horn's tip, far outside its
own blurred copy, where a blur's value over its gradient reads tens of
voxels (74.7 for a horn 22 high under a reach of 9): the taller the reach
made that reading, the less everything else under the stamp moved. On
thick ground the code of round five left a horn of 8 voxels under a brush
of 27 standing 11.55 at 0.45 and 13.41 at 0.5. The two blurs were weighed
as `2 d1 - d2` and held between nothing and `d1`: where the second blur
takes a form away and the first does not, that is below nought, and the
hold made the move nothing. And the review's ground was a plate eight
voxels thick with nothing under it, which under a reach wider than it is
thick is itself such a form: that, and not the ridge on it, is what left
the ridge taller at 0.8. On ground all the way down the code of round
five brought the same ridge down further for more strength.

**What a stamp does now** (`brush/reach.rs`). No scale: a voxel's move is
its own, held to a voxel. Where `2 d1 - d2` is the other way by more than
a quarter of `d1`, the surface moves the way `d1` goes by as much, and
where `d1` is half the first blur's own width or more the form is small
beside it whatever the second says. What the blurs take from the large
form a small one stands on, `w^2 / R` on a ball, is read where the two
blurs agree the form is large and taken out of the copy, so that a move
toward the first blur's surface ends at the body and not inside it (a bump
of 20 voxels on a ball of 120 had left a dent a voxel and a half deep). A
flat wall is kept: where the other side of the body is within eight or
nine voxels behind the surface and the surface does not bend, no move
inward is made, and a rod or an edge, which bends, goes as a ridge does.
A body with nothing under the brush that is large beside the reach is
left to the six neighbours' blend. And for a brush over 34 voxels the
wider smoothing comes in between a strength times pressure of 0.094 and
0.139, where its copy's cells, never finer than a twelfth of its radius,
are as fine as its reach; below that it is the blend.

**Measured** (`reach/monotone_tests.rs`, `standing_table`: a ridge, a
horn, a bump and a step on thick ground, two passes, fifteen gains from
0.1 to 1, how tall each stands over the ground beside it). Brushes of 6,
12, 20, 27 and 40 voxels, stamp by stamp: no form stands taller for more
gain by more than 0.073 of a voxel, two rows of 45 over a twentieth (a
ridge of 6 under brushes of 6 and 12) and no other over 0.036; by frames
at 12 and 27, 0.057. The code of round five on the same table: 1.86 (a
horn of 8, brush 27) and 0.11 (brush 12). The review's ridge and horn on
thick ground, three passes: 3.12 at 0.8 against 5.49 at 0.5, and 0.42 at
0.8 against 7.24 at 0.3.

**What moved in the tables.** `smooth_reach` and `smooth_reach defaults`:
every row's passes to halve a bump as before but one (20 voxels at 0.4: 3,
was 4); the ball comes in no more at half in any row and less in four
(0.06 voxels on the strong 30-voxel row, was 0.09), and the band of that
row is off one by a tenth at 496 voxels of 66,322 (6,067 of 67,348). `smooth_reach presses`: as
before. `smooth_reach horns`, the opening ball's 1 mm horn standing 4.50
mm: a press at 0.5 leaves 0.34 mm (4.39 before), and four passes of the
brush from above 4.35, 4.15, 3.81 and 3.17 (4.48, 4.46, 4.43, 4.40). The
press was gentle before because the whole body had one scale, and the
horns set it.

**Not done.**

- Forms on a wall thinner than the reach, with nothing large under the
  brush: left to the blend, at a greater strength where a lesser one
  moves them. On the review's own plate the ridge under the opening brush
  now stands 2.90, 3.16 and 2.84 at 0.5, 0.6 and 0.8 (it was 2.92, 3.16
  and 4.74), and the horn under a brush of 30 5.17 at 0.3 and 11.06 at
  0.8, as it was. Counting such forms as small and moving them wears a
  small body away (a ball of 60 voxels under a brush of 60 at 0.8 came
  in 17 voxels in three passes). A decision for the maintainer.
- The residue a press leaves: not touched.
- A plane stamped sixty times at one place moves 0.14 voxels (0.057).
- What a stamp costs: `docs/PERFORMANCE.md`.
- Not seen on a screen.

### 19.9 Round seven: smooth is smooth

The maintainer tried round six on a screen on 2026-12-01: "Okay so the
smooth tool works great. Just has some weird artifacts probably related to
the special cases you mentioned. Smooth is smooth. Sharp edges and fine
details go away. Strength should not affect area. Take what's there,
remove special cases the sub agents were trying to do and commit that."

**What a stamp does now** (`brush/reach.rs`).

- **The brush's size says how far the smoothing looks**: the blur's width
  is a quarter of the radius (`REACH`), which is what the opening brush
  had at its own strength while the reach went with the strength (0.6 of
  0.4). The strength and the pen's pressure are the stamp's weight and
  nothing else, so a stamp's target is the same at any strength and the
  stamp goes a share of the way to it. A brush under 7.6 voxels' radius is
  the six neighbours' blend, and one of 11.2 or more has the whole of the
  wider smoothing (arithmetic: `LEAST_REACH` and `WHOLE_REACH` over a
  quarter).
- **One blur.** The surface moves toward where a Gaussian blur of the
  field puts it, a voxel at most a stamp. The second blur, weighed against
  the first to keep a large form from rounding, is gone, and with it every
  rule made for where that weighing came out wrong: the hold between
  nothing and the first blur's move, a form past the hold taken to be
  going, a form small beside the first blur moved whatever the second
  said, the large form's rounding read from the copy and taken out of it,
  and a body with nothing large under the brush left to the blend.
- **Nothing tells a wall from a ridge.** `walled`, which read behind the
  surface and across it, is gone, and the stamp's snapshot is its own box
  again.
- **No cut-over for a big brush pressed lightly.** The copy's cell went
  with the reach and the reach with the pressure, so a light touch made a
  fine grid over a big box, and the cell was held to a twelfth of the
  radius and the wider smoothing cut off below it. The cell is an eighth
  of the radius at every pressure now.
- **One target.** The copy's surface is read at the point below the voxel
  as the mean of its six neighbours leaves it, and not as it is. Read as
  it is, the blend and the wider move each took the same voxel-high
  roughness away, and above a weight of two thirds the two together
  overshot by more than they took: a plane stamped sixty times on one
  place at 0.8 grew a crust 0.74 voxels high (0.007 at 0.4). The rules now removed had hidden
  that. It is 0.008 now, where round six left 0.14.

`brush/reach.rs` is about 2,050 lines where it was 2,704.

**Measured** (dev profile, 2026-12-01, a voxel of one; round six run on
its own tree with the same probe).

| What | Round six | Now |
|---|---|---|
| A bump 10 across on a ball of 60, two passes of a brush of 15 at 0.8: the top comes down | 4.66 | 4.49 |
| The same at 0.4 | 2.43 | 3.53 |
| The same, a brush of 30 at 0.4 | 4.05 | 5.31 |
| The plain ball under those passes comes in, brush 15 at 0.8 | 0.06 | 0.48 |
| at 0.4 | 0.04 | 0.36 |
| brush 30 at 0.4 | 0.05 | 1.78 |
| A stroke by frames of 3 from the same stroke stamp by stamp, brush 15 at 0.8, the bump | 0.09 | 0.18 |
| A plane under 60 stamps at 0.8 on one place moves | 0.14 | 0.008 |

A ball of 120 with a bump 20 across under four passes of a brush of 30:
the ball comes in 1.39 voxels at 0.4 and 1.96 at 0.8, and the bump loses
7.73 and 8.72 of its 9.98. One blur of that brush takes 0.47 from that
ball (arithmetic, `σ² / R`), so a pass takes about one blur's worth.

`standing_table` (a ridge, a horn, a bump and a step on thick ground, two
passes, fifteen gains from 0.1 to 1): no form stands taller for more gain
by a thousandth of a voxel stamp by stamp at brushes of 6, 12, 20 and 30,
and by 0.003 by frames at 12 and 30. Round six: 0.073 and 0.057.

What strokes leave of a flat wall, by frames, stamps a quarter of the
radius apart (`what_is_left_of_a_wall`), in voxels:

| Wall | Brush | Strength | After 1 pass | 2 | 4 | 8 |
|---|---|---|---|---|---|---|
| 4 | 8 | 0.4 | 3.8 | 3.5 | 2.8 | 0.0 |
| 4 | 8 | 0.8 | 3.5 | 2.8 | 0.0 | 0.0 |
| 8 | 8 | 0.4, 0.8 | 7.9 | 7.9 | 7.9 | 7.9 |
| 8 | 12 | 0.4 | 7.8 | 7.7 | 7.5 | 7.1 |
| 8 | 12 | 0.8 | 7.8 | 7.5 | 7.2 | 6.4 |
| 8 | 30 | 0.4 | 5.1 | 0.0 | 0.0 | 0.0 |
| 8 | 30 | 0.8 | 0.0 | 0.0 | 0.0 | 0.0 |
| 12 | 12 | 0.4, 0.8 | 11.9 | 11.9 | 11.9 | 11.9 |
| 12 | 30 | 0.4 | 9.4 | 6.3 | 0.0 | 0.0 |
| 12 | 30 | 0.8 | 7.0 | 0.0 | 0.0 | 0.0 |
| 24 | 30 | 0.4, 0.8 | 24.0 | 24.0 | 24.0 | 24.0 |

So a cloak of 2 mm at a voxel of 0.25 mm keeps 7.2 of its 8 voxels under
four passes of the opening brush at 0.8, and is gone under one pass of a
brush of 7.5 mm. Round six kept it at any size.

What a stamp costs: `docs/PERFORMANCE.md`. About half of round six's.

**Tests.** Gone with their rules: `a_flat_wall_is_not_worn_thin` (a table
now), `a_body_small_beside_the_brush_is_not_worn_away`,
`a_light_touch_of_a_big_brush_makes_a_coarse_copy`. New:
`a_stamps_strength_is_how_far_it_goes_and_not_where` (one stamp at two
strengths moves every voxel by the strengths' shares of one move, to a
ten-thousandth of a voxel). Changed to what the one blur does:
`a_smoothed_ball_comes_in_as_a_blur_takes_it` (under a blur and a quarter
a pass, and no dent), the plane's bound from 0.2 to 0.05, a plain ball by
frames from 0.1 to 0.25, the mirror twins from 0.06 to 0.12.

**Not done.**

- A ball comes in by about a blur's worth a pass, and a thin wall wears
  through under a brush more than about twice as wide as it is thick. By
  design now; `REACH` is the one number that says how much.
- The two sides of a mirrored stroke by frames come out 0.084 voxels
  apart after a pass at 0.8 (0.033 in round six, 0.0008 stamp by stamp):
  the one side's copy is made at the frame's first kept stamp and the
  twin's at the frame's end. Making the first stamp's twin whole did not
  mend it (0.092). Issue 271.
- How much a stroke takes depends on how many pointer events come to a
  frame: a bump under a brush of 30 at 0.4 came down 5.39 by frames of
  two stamps and 4.68 by frames of four or more. A copy serves several
  stamps, and with one blur its age shows. Issue 271.
- A studio brush with an amount of smoothing in it (Polish, half) takes
  the whole of the wider smoothing at that share of its weight, where its
  reach went with the amount before and was mostly under the least. Not
  measured.
- The residue a press leaves, and the button's strength not kept: as
  they were.
- Not seen on a screen.

**From the review of pull request 273** (one reviewer, its probes in
`hani-core` alone). Held: `write_four` against `write` on 325,868 voxels
of rough fields, none differing to the bit; 96 stamps on one place at 0.7
and 1.0 on a plane, a ball, an edge, a corner and plates, roughness
falling or holding; a change of radius and another body between, to the
bit a fresh scratch's; nothing outside a ball or under the mask by
frames; every read inside its snapshot. Mended:

- **A copy outlived its stroke.** Clicks of a brush of 15 on one place of
  a ball of 40 at full strength took 0.292, 0.001, 0, 0, 0 and 0.280
  voxels: a click served by the last click's copy found the surface where
  that copy put it. A copy is of the stroke the body has open now
  (`Volume::strokes_begun`, `ReachScratch::of_this_stroke`): 0.292, 0.217,
  0.177, 0.151, 0.145, 0.136 (`every_click_on_one_place_smooths`).
- Four comments that said what the code no longer does.

Not mended, and said here:

- **The band at a sharp edge or corner under a stroke at 0.4.** A cube's
  corner under three passes of a brush of 24 by frames: 291 of 2,807
  voxels near the surface with a gradient off one by more than 0.3, the
  flattest 0.36, where round six left none; a cube's edge after six
  passes 189 of 2,724 and growing. At full strength it is the other way
  (none, round six 360), and a ball is clean. The stroke at 0.4 takes the
  corner down 7.4 voxels where round six took 3.2, about what round six
  took at full strength, so some of this is how much is moved; the cause
  is not found. The surface is where it should be; the distances beside
  it are short, which is what a later Inflate or Draw reads. Issue 271,
  whose redistance after a stroke would mend it whatever the cause.
- **A kept stamp is not the one blend toward one target.** It is the six
  neighbours' blend, and the frame's end moves what the blends left. Both
  settle; they leave a rough surface differently rough (0.030 stamp by
  stamp and 0.0068 as one frame on a noisy plane). `reach/frame.rs` says
  so now.
