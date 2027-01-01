<!-- SPDX-License-Identifier: AGPL-3.0-only -->

# Getting around

## The four workspaces

The switch in the middle of the title bar chooses what you are doing. Each
workspace keeps its own tools, panels and keys, and remembers how you left it.
**Ctrl** with **1** to **4** switches between them, and **Tab** goes back to the
last one.

- **Sculpt** is for shaping: the brushes, masking and cutting away.
- **Transform** is for parts: adding shapes as bodies of their own, the move,
  turn and scale gizmo, Part, which parts a body in two, and Revolve. A part follows the gizmo while you drag
  it, and is rebuilt where you let go. Revolve's axis is put away when you
  leave Transform.
- **Paint** is for colour: the rack of paints, the ways of putting paint on,
  the one-press coats, and layers. Sculpting over paint afterwards keeps it on
  the surface the brush makes.
- **Print** is for getting it out: export formats, overhangs, the
  printer and the slicer, and measuring.
  It opens with nothing in hand, and cuts nothing.

What is done to a whole body (Bulk and Detail gain, Deform, Smooth, Shell,
Extract, the voxel size, the print size) is on the Model tab of Sculpt,
Transform and Print, below; Print leaves out Bulk, Detail gain, Deform and
Smooth.

Smoothing a whole body, laying a spongechop, making the voxels finer or coarser,
merging two bodies, splitting one into its loose parts or along the mask, a cut,
a part, a ring's cut, a revolve and a very long or very softly joined cable are
worked out while you go on, one at a time: the status line says how far it is,
and **Stop** beside it gives it up and leaves the model as it was. Changing the
model before it is done, or while *Split* asks whether to go on, gives it up
too, and the status line says so. A name or an eye is no change. A revolve, and
a cable that hangs or is a body of its own, are given up only if the whole model
is replaced, turned or scaled: the new body comes beside whatever else you did
meanwhile. An export, the fit test's and *Open in OrcaSlicer* among them, is
written while you go on too, one at a time with the others. The file is of the
model as it was when you asked for it, whatever you change, open or begin
meanwhile. Nothing is put in place of an older file until every file of the
export is written, its pictures too: stopped before that, or with the disk full,
it leaves the older ones as they were. A line drawn for a cut, a revolve or a
cable that is given up is gone; one kept up by *Edit* stays while another work
has to end first. In the browser each is done at once, and there is no Stop.

Rest the pointer on a button to see what it does.

A number is dragged by its slider or typed in its field: **Enter** sets it, with
or without the unit the field shows, and **Escape** drops what you typed. Another
unit ("12 cm" in a field of mm) or a decimal comma is refused, and the value stays
as it was. A number typed and not entered is not in use yet.

## The window

- **The tool rail**, down the left, picks the kind of tool: a brush, Move,
  Mask, Cut, Part, Measure, depending on the workspace.
- **The context bar**, along the top of the viewport, holds the settings you
  change most for the tool in hand: radius, strength, falloff, mirroring.
- **The gap between the viewport and the panel** is a handle: drag it to
  make the panel wider or narrower. A double click on it puts the panel
  back to the width it came at. The width is kept for next time.
- **The panel**, on the right, has four tabs, and the list of bodies at
  the foot of each:
  - the first is named for what the workspace offers to pick from:
    **Brushes** in Sculpt, **Parts** in Transform, **Paints** in Paint,
    **Export** in Print. Print's holds FILES (*Detail* and the formats),
    WITH THE PAINT (the formats that carry the paint as a picture), CHECK
    (*show overhangs* and how far past upright a face may lean),
    SLICER AND PRINTER (the printer's *Host* and *Port*, the slicer's
    *Presets*, *Check the printer* and *Open in OrcaSlicer*) and
    FILAMENTS (the filament slots, *Add slot*, *Remove last* and *Sync
    filaments from printer*);
  - **Tool** holds the settings of what is in hand. In Sculpt and Paint:
    *Save*, *Save as new...* and *Revert* over the panels for any tool but
    the mask, *Save* and *Revert* pressable once the brush has changed;
    in Paint, PAINT IN HAND (the ways of painting, the colour in hand,
    *flat colour, no light* and *Coat the body*), with the mask in hand
    too, and with the paint brush TOUCH (the touches and the chosen
    touch's settings);
    then SIZE and FALLOFF; in Sculpt, EFFECT and TIP (the brush's amounts
    and its picture, for a brush that shapes the surface and is not
    pressing a stamp); STROKE, SYMMETRY and PATTERN; MASK while the mask
    is in hand, with what the Space card has for it but *Show mask*, which
    is in DISPLAY; in Sculpt, WORKBENCH last. With a shape to bake
    in as Sculpt's brush, PLACE, MODELS and WORKBENCH. In Transform,
    PLACE and MODELS while a part is in hand, PART and PARTING KEY while
    Part is in hand, and SYMMETRY. PLACE is how
    the part goes on: *Save*, *Save as new...* and *Revert*, which way up
    it goes, *Soft join*, *Held off*, a cable's ends and a hung cable's
    sag. MODELS, for a model of an insert brush, is the row of its models
    (see Insert brushes below). Print has no Tool tab;
  - **Model** holds what is done to the bodies themselves:
    STRUCTURE, COMBINE, RESHAPE, HOLLOW AND EXTRACT, RESOLUTION and SIZE
    AND FACING in Sculpt and in Transform; STRUCTURE, COMBINE,
    HOLLOW AND EXTRACT, RESOLUTION and SIZE AND FACING in Print. STRUCTURE
    adds, deletes, duplicates, merges, splits and groups bodies and shows
    them all. A body added in Sculpt leaves the tool in hand as it was:
    switch to Transform to move it. RESHAPE holds bulk, gain, Deform
    and Smooth.
    In Paint the tab is
    **Layers**, with LAYERS (with each layer's *Metal* and *Chrome*),
    FILM (*Pooling*, *Pooling reach* and *Sparkle*), COATS and VARNISH;
  - **Scene** holds LIGHTING, UNPAINTED MATERIAL, REFERENCES and DISPLAY,
    the same in every workspace.

  Each workspace starts on its first tab. Everything in a tab is in
  blocks that fold: press a block's heading to shut it to one line or
  open it again. Each workspace remembers which tab was forward and which
  of its blocks you left open until the application closes. A block shut
  only hides what it holds: a brush in a shut group is still picked by
  its key and on the palette at the pointer.
  Adding something opens the block it lands in: a body opens BODIES, a
  layer LAYERS, a brush of your own YOURS, a map DISPLACEMENT MAPS, a
  paint put on the rack RACK. A shape set down in Sculpt, a file opened
  and a new sculpt open nothing, and an undo or a redo opens and shuts
  nothing.
- **The status bar**, along the bottom, says what the last action did.
  With an insert, a stamp or measuring in hand it shows what a press will
  do, but for what an action has just said: that stays until the next
  press on the model or the view with the left button, an undo or a redo,
  or a change of the tool, the part, the brush or the workspace. Turning
  or sliding the view leaves it, and so does something finishing by
  itself (a download, a printer's answer, a picture read in) unless it
  has something to say, which is then shown in its place.
- **Help, About HaniSculpt** says which version and build this is, where it
  runs, which graphics adapter it draws with and what it was built with:
  what to give in a bug report. The licence is read from it, and
  **Third-party notices** opens the page of the repository that says what
  else is in the program and under which licences.

## Moving round the model

- **Middle or right drag** turns the view, the same with **Shift** held pans
  it, and the **wheel** zooms about the surface under the pointer. In
  Print, with nothing in hand, a **left drag** does the same.
- **On a touch screen**, one finger on the model is the tool and one finger
  off it turns the view; two fingers slide the view as they move and zoom it
  as they spread or pinch. A tap is a click.
- **With a pen**, the tip is the left button, and to start with the lower
  button on the barrel is the right and the upper the middle: hold either and
  move to turn the view. Pressing harder presses the brush harder, and the
  other end of the pen turns the brush round, as **Ctrl** does. Leaning the
  pen leans the way a brush pushes; a brush that levels, such as Clay or
  Flatten, takes no notice of the lean. To move the window or change its
  size, use the mouse.
- **What the pen's buttons do** is set in **Edit, Preferences**, under
  TABLET BUTTONS:
  a row for each button, and for each of the tablet's own buttons that the
  system reports. Each can be the right or the middle button, nothing, Undo,
  Redo, Frame model, Reset view or Toggle symmetry, *The tool's menu* (the
  settings of the tool in hand, at the pen, as **Space** brings them up), or
  *Smooth while held*
  (as **Shift**) or *Carve or erase while held* (as **Ctrl**). The tablet's
  buttons start as nothing. With Preferences open, pressing a button lights
  its row, so you can see which is which, and does nothing else (with
  TABLET BUTTONS shut, it still does nothing else). A pen with a
  third button shows its row once that button is pressed there. This works
  where the pen is read from the compositor, under Wayland; elsewhere the
  pen's buttons are the system's, and a pen's lower button, a right click
  there, no longer opens the tool's settings: press **Space** with the
  pointer over the 3D view.
- The **cube** in the corner shows which way you are looking. Click a face to
  look straight at it. Right click a face to turn the model so that face
  looks another way; *Face* and *to* in SIZE AND FACING, on the Model tab,
  do the same with *Turn*, which then waits for a new choice. A turn
  clears Undo: turning it back is the undo.
- **F** frames the active body.
- **Field of view**, in the **View** menu, is how wide the view looks from
  top to bottom, 10 to 90 degrees, 45 to start with. A wider angle makes
  what is near loom larger than what is far; a narrower one flattens it.
  Changing it moves the camera in or out to match, so what is at the
  centre of the view stays the same size. The angle is kept for the next
  time the application opens, and is not saved in a project.
- **Perspective**, above it, and the key **O** unless you chose another: off, the view is
  orthographic, and everything is drawn the same size however far away it
  is, as in a technical drawing. What is at the centre of the view keeps
  its size, and turning it back on gives back the view you left. The field
  of view is greyed while it is off. A stroke under way when it is
  switched is finished, and a line of the cut or of Part half drawn is
  dropped. Kept for the next time, as the angle is.
- **Perspective key**, under it, is that key: O, or any letter no other
  shortcut has. Kept for the next time.

## Sculpting

- **Left drag** on the model makes a stroke with the brush in hand.
- **1** to **8** pick the first eight brushes of the palette, and **P** brings
  the whole palette up under the pointer.
- **Shift** held smooths, with the Smooth brush's strength and falloff and
  the radius of the tool in hand (Smooth's own under a tool that has no
  size): choose Smooth and set its strength and falloff to change how
  Shift smooths. It smooths with an insert, a cable or the stamp in hand
  too, in place of setting it down; in Transform's Place, Shift does not
  smooth, nor show Smooth on the bar, and a drag sets the part down. A
  stroke stays what it was when the button went down, whatever Shift or
  the pen's Smooth button does after, with every brush, the mask and the
  paint brush, and so does a line drawn on the Stroke strip or the mask's
  strip that is used as its button comes up: the ring and the bar show
  what the stroke is doing until the button comes up. **Ctrl** or **Alt**
  held carves instead of adding, and with the mask in hand unmasks. Which
  way a stroke goes is as it was when the button went down too, for all of
  these.
- **In Paint, Shift blends the paint** and never changes the shape,
  whichever touch is picked: see *Blending paint*, in *Paints*.
- **Each tool keeps its own size, strength and falloff**: each sculpt
  brush, Move, the mask, each paint tool, a row of stamps (the size of its
  stamps) and a cable (its thickness). A sculpt brush is one tool wherever
  it is. In Paint, Shift blends with the strength and falloff of the
  *Smooth* touch, and not with those of Sculpt's Smooth. The
  paint brush taken up in Sculpt keeps numbers apart from the one in
  Paint. A tool you have not used yet starts at the size and falloff in
  hand when you first pick it: what the ring shows, which is the mask's
  while the mask is up. The mask's falloff is its own, Round and the flat
  middle with it, and choosing one with the mask in hand leaves the
  brush's alone. A brush of the palette sets the size and falloff of the
  tool it becomes, and no other's. Amounts in EFFECT that make the brush
  another family's (Clay's turned to Draw's) bring out that family's
  size, falloff and strength, and change no tool's.
- **The next start brings each tool back as you left it**: its size, falloff
  and strength, though you only picked it and worked with what it had. The
  falloff and the strength stay whichever sculpt you go on to. A size is in
  millimetres and goes with the sculpt it was set on: open that sculpt first
  after a start, and the sizes are there. The sizes of one sculpt are kept, the
  last one you worked on: once you open another, or set a size on the ball a
  start begins with, the first one's are gone. Opening another, beginning one,
  importing a mesh or recovering one after a crash starts the size of every
  tool afresh, as one not used yet: at the size in hand, which for a sculpt
  opened or recovered is the one it was saved with. Opening again the sculpt
  that is open leaves every size as it is.
- **What you set with a brush of the palette in hand is for *Save* to keep**
  with that brush. A start begins with Draw, not with the brush you had in
  hand. If the brush is still in hand when you quit, the tool of its kind is
  as it was before you took the brush up; if you went on to that tool, it is
  as you left it. The palette's Draw, Clay and others with a tool's own name
  are that tool. One is shown as changed where it is not at the numbers it
  was kept with, and *Revert* puts them back.
- **[** and **]** change the brush size, and dragging with **S** or **U** held
  changes the size or the weight the bar shows: the strength, the mask's
  strength with the mask in hand, or the opacity in Paint. Each works
  only where the bar shows its number and it is not greyed (below): under
  Cut, Part, Measure, Look and the gizmo, and with a sketched mask up,
  **S**, **[**, **]** and **U** do nothing; with a stamp pressed once
  **S**, **[** and **]** do nothing; and **U** does nothing where the
  strength is greyed. A press with the key held then does what the tool
  does. Held through a change of brush, the drag goes on from the new
  brush's own number; with both held, the first has the pointer, and
  letting go of one leaves the other. With a cable in hand on Transform's Place, **S**, **[** and **]**
  set its thickness, which the bar and the Space card show.
- **What the tool in hand does not use is greyed**, on the bar over the
  view, on the Space card and in the Tool tab alike, says why when the
  pointer rests on it, and keeps its value for the next tool that uses
  it. Where *Stamp* or *TIP* is on and greyed, what is under it is
  greyed with it. What is greyed:
  - Move: the pattern, *Lazy*, *Size from pressure* and *Stamp*.
  - The mask: *Lazy*, *Size from pressure* and *Stamp*.
  - Fill: the size, the falloff, the pattern, *Size from pressure* and
    the mirror planes.
  - The airbrush: the falloff and the pattern.
  - A decal: the falloff, the pattern and *Size from pressure*.
  - A stamp pressed once: it is its picture's own size, so the size,
    strength, falloff, pattern, *Lazy* and *Size from pressure*. Pressed
    along the stroke, the strength, falloff, pattern and *Size from
    pressure*.
  - A stroke laid along a sketched line: *Lazy* and *Size from pressure*.
  - Cut: all of the brush's controls but the mirror planes. Measure: all
    of them.
  - *Pick from model*, until the press that takes the colour: all of the
    brush's controls, and not the touch's own. That press paints nothing.
  - *Feature size* and *Depth*, while the pattern is None.

  A brush that levels to a plane takes no tilt from the pen: Flatten, Clay,
  and any of your own with *Level* above zero in EFFECT. Under the mask the
  tilt turns the pattern, so it does nothing while the pattern is None.

  In Transform and Print the brush's controls are not shown at all.
- **X**, **Y** and **Z** mirror strokes across a plane. Symmetry is each
  body's own: the mirrors and the radial copies shown are the chosen
  body's, choosing another shows its own, and a new body starts with none.
  Turning one on or off, or changing the radial copies, is undone with
  **Ctrl+Z**; a drag of the copies is one step.
- **Radial copies**, under Symmetry in the Tool tab, lays a stroke
  again at each even turn round the axis chosen beside it, X, Y or Z,
  through the middle of the room, or wherever the body has since been
  moved. Two to sixteen copies, with the mirror
  planes as well if they are on.
- The planes and the axis belong to the body: moved or turned with the
  Transform tool, they go with it, while the handle is still held. A new
  shape's planes go through its own middle, and a copy, a shell or an
  extract keeps the symmetry of the body it came from, settings and all. **Recentre**, under
  Symmetry, puts the body's back through the middle of the room, unturned.
- Radial copies round an axis that misses the body are refused, as a
  mirror plane that misses it is.
- **M** picks the mask: masked parts are protected from brushes, and a softly
  painted mask protects softly. The line across a soft edge, where the
  tint steps, is where the mask is half: a *Fill* stops there, and
  *Extract* and *Split off* cut there. *Split off* gives small specks to the
  other body: a stray dab of mask, or a spot missed inside the mask, of 64
  voxels or fewer is not a loose piece of its own.
- **Masking both sides of a thin part, or one.** With the mask's **Brush**,
  **Through** on the bar is on to begin with: a stroke masks an ear, a wing
  or a cloak on both sides at once. Off, it masks the side the brush is on,
  round an edge and into a groove but not the back, so the back can be
  sculpted while the front stays. Unmasking and Shift's softening go by it
  too, and so does each side of a mirror. A stroke keeps what it began with.
  A wall thinner than two voxels has too few to tell its sides apart: part
  of the side masked may move, and some of the other is held. *Finer*, in
  RESOLUTION, gives it more.
- **Masking with a shape.** With the mask in hand, in Sculpt or Paint, the
  bar over the view offers **Brush**, **Line**, **Polyline**, **Curve**
  and **Freehand**. Brush paints the mask. The others are drawn
  as the cut is (see *Drawing a line*, below) and mask what the cut would
  take: an open line the whole of its left, and a closed shape what it
  circles, all the way through, or as deep as the model it circles with
  **Through** turned off. **Flip** masks the other side, and
  **Edit** keeps the line up until **Apply**. **Feather** is how far the
  mask fades either side of the line, in voxels: wider than the shape
  itself, and no part of it is wholly masked. The shading shows the part of
  the surface the shape works on, whatever it does there: masks it, or, with
  the keys below, unmasks it or softens its edges.
  - Held when the line is used: **Ctrl** or **Alt** unmasks; **Shift**
    softens the mask's edges inside the region, one pass of the mask's
    *Blur*. The pen's eraser and its Invert and Smooth buttons
    do the same. A line used as its button comes up goes by what was held
    when that drag began; one used by **Apply**, **Enter** or the click
    that finishes it, by what is held at that press.
  - The brush's radius, strength, falloff and pattern are greyed while a
    shape is chosen, and the pen's pressure and tilt go by. With a mirror
    on, the mirror's side is masked too.
  - Each use is one step to undo, and the mask stays in hand.
- **A stroke along a line.** With a brush in hand, in Sculpt or Paint,
  **Stroke** on the bar over the view offers **Drawn**, **Line**,
  **Polyline** and **Curve**. Drawn is the brush as always. With one of
  the others a press draws a line instead (see *Drawing a line*, below),
  and when it is finished the brush is laid along it as one stroke, the
  same stroke as dragging the brush along that line would lay: at full
  pressure, with no lean of the pen and no *Lazy*. Where the line runs
  off the model nothing is stamped, and the stroke goes on when it comes
  back, as a drawn one does. A closed line is stroked round and ends
  where it began.
  - Held when the line is used: **Shift** smooths, as the brush drawn
    by hand does, and in Paint blends the paint;
    **Ctrl** or **Alt**, or the pen's eraser, carves instead of adding,
    or with the paint brush takes paint off. A line used as its button
    comes up (a Line with Edit off) smooths if Shift or the pen's Smooth
    button was held when that drag began; one used by **Apply**,
    **Enter** or the click that finishes it, if it is held at that
    press. On *Place* in Transform none of them does anything.
  - **Edit** keeps the line up until **Apply** (or **Enter**); **Drop**
    (or **Escape**) puts it away with nothing laid. Edit is off to begin
    with.
  - The line is laid on the body in hand, wherever it begins. A click
    on another body with Line chosen, or Freehand with a cable, takes
    that body up, as it does with Drawn; with Polyline or Curve a click is a point.
  - Stroke is greyed for a brush that a line means nothing to: Move, a
    picture pressed once as a stamp (a row of them, with *Along*, is
    laid along the line), a part being added, and the paint brush's
    Fill, Decal and Airbrush, or while it picks a colour.
  - Each use is one step to undo. Choosing Drawn, another shape, a brush
    the strip is greyed for, another tool or another workspace puts away a
    line that is up. Stroke is Drawn each time the application starts.
- **A cable along a line.** With a cable in hand (*Cable* or *Hung
  cable*, in Sculpt, or on *Place* in Transform), Stroke offers
  **Freehand** as well, and with a shape chosen the line is the cable's
  path. While the line is up the cable is drawn along it, at the cable's
  own thickness, with its ends, and it follows a knot as you drag it and
  the view as you turn it. **Apply** (or **Enter**) adds it: one step to
  undo, mirrored as the symmetry says. **Drop** (or **Escape**) adds
  nothing. In Sculpt, with **Shift** held (or a pen's button set to
  smooth), no cable is drawn, and Apply smooths along the line at the
  cable's thickness instead, adding nothing.
  - *Cable* lies on the model under the line, held off it by *Held
    off*; where the line leaves the model the cable goes straight
    across to where it comes back. A line that begins or ends off the
    model has its cable carried on through the air to that end.
  - *Hung cable*, with a Line or a Polyline, hangs from knot to knot
    with its *Sag*, and every knot must be on the model. With a Curve or
    Freehand it goes through the air along the line, at the depth of the
    model under it, without sag. In Sculpt with **Shift** held the
    smoothing is laid on the model under the line, and not where the
    cable would hang.
  - A closed line makes a loop, with no ends.
  - On *Place* in Transform the cable is added as a body of its own and
    the model stays as it was, whatever key is held. There is no Stroke
    there for a part that is not a cable.
  - What is drawn is what **Apply** adds, in Sculpt with the *Soft join*
    where it meets the model. In Sculpt, where the model is masked the
    whole cable is drawn, and Apply adds what the mask lets through; on
    *Place* a mask holds nothing back. Copies of a long thin cable, by a
    mirror or radial symmetry, are each drawn whole, in Sculpt without
    the join, which Apply makes; where there are very many, not all of
    them are drawn, and Apply adds them all. With the invert key held in
    Sculpt it is the cable that is taken away, in red, without the join.
  - In Sculpt a hung cable that you have just added can still be moved.
    Beginning the next line joins it to the model.
- **Space** brings up the tool's own settings where the pointer is, over the 3D view, as in ZBrush; Space again, Escape or a click elsewhere, on the 3D view or on a control, puts them away, and the control does what it does. A right click on the 3D view does nothing now: a right drag still turns the view, a right click on the navigation cube opens the cube's own menu, and a right click on a brush in the palette offers the keys to put it on. A button of the pen can be set to open the settings, in Preferences. Space typed in a field is a space. Space does nothing with Shift, Ctrl, Alt or the logo key held, while a stroke, a drag or a cut is under way, or under a card that is asking something; holding it down does not open and shut the settings.
- A brush changed from the one on the palette says so beside its name,
  which goes on being the name of the brush *Save* writes over: Draw with
  *Stamp* turned on is *Draw, changed*. *Save* keeps the change in it,
  *Save as new…* keeps it under a new name, and *Revert* puts the brush
  back as it was kept. A brush's pattern is its own, and a brush with none is taken up with none. Most brushes that come
  with the application say nothing of their size or strength, and take up
  the ones in hand. Change either after taking such a brush up and it is a
  change like any other: *Save* gives the brush that size or strength as its
  own, and *Revert* puts back the one it was taken up at. The application
  starts with Draw as it was last saved. A new brush needs a
  name no brush has, in capitals or not: with one that is taken nothing
  is kept, and the name stays to be changed. *Save* never turns a
  brush into another kind (one that shapes the surface, sets down a part,
  lays a cable or presses a map): a part taken up by *Place* in Transform
  is not Draw changed, so *Save* is greyed for it and *Save as new…* keeps
  it under the part's own name. *Revert* takes Draw back up.
  A brush that came with the application and was saved over comes back
  as it came with *Restore the one that came with it*, under the palette.
- *Import*, under *+ Add a brush*, takes in brush files and writes over no
  brush of yours. A brush you already have, the same in every setting, is
  passed over. One that has the name of another brush and differs from it
  comes in under the name with a number, *Clay 2*, and the status line says
  how many were renamed. A file that is no brush file, or one from a newer
  version, is named on the status line and not read; one among your own
  brushes is named as the application starts, and is left as it is.
- Brushes you keep under names of their own are under *Yours* on the
  palette. One saved over a brush that came with the application stays
  in that brush's place, its name marked `*`. In Transform *Yours* shows
  your brushes that add, a part kept there among them; your sculpting
  brushes are under it in Sculpt, and *+ Add a brush* is greyed in
  Transform until a part is in hand.
- A brush can lay a picture across its tip, or press one as a stamp. *Add a
  picture…* takes in a PNG or JPEG of your own, up to 64 MB, 8192
  pixels a side and 256 MB once decoded: bright is high. It is kept and listed with the others from then on, and a brush
  you keep with it in hand takes it up again when you choose the brush.
  The picture in hand is the brush's, and picking one in Paint leaves
  Sculpt's as it was. *Stamp* is in Sculpt only: the paint brush never
  presses one, and STROKE in Paint has *Lazy* and *Size from pressure*.
- **Each workspace finds the brush you left it with**, whole: the brush,
  its size, strength and falloff, what you changed of it, Stamp, the
  picture and whether it is across the tip, the part in hand, and the
  brush it was taken up as, so it still says *changed* and *Save* and
  *Revert* mean what they did. Sculpt, Transform and Print share one
  brush: a brush taken up or changed in Transform is Sculpt's when you go
  back. Paint has its own, which the first time is the Sculpt brush made
  the paint brush, at the size and falloff in hand and the paint brush's
  strength. The
  tool comes back too, over the brush: Sculpt left with the mask up comes
  back to the mask, and putting it down leaves the brush you had. A stroke
  still under way when you switch ends there. None of this is kept when
  the application closes.
- **A stroke interrupted is kept.** Another button pressed, another brush
  or tool taken up, a falloff or a spacing changed, or a card such as
  Preferences opened while you are still drawing ends the stroke where it is: what you drew stays, and one
  undo takes it back. Undo pressed in the middle of a stroke takes back
  that stroke. A shape or a cable still being dragged out is dropped
  instead, and undo pressed then drops it and takes back nothing else. A
  drag of the gizmo's handle is given up if another button is pressed. A
  line still being drawn goes with its tool or its shape, and nothing is
  cut, masked or laid.
- **A drag goes on outside the window** and ends where you let go. If the
  window stops hearing the pointer out there, the drag waits where it was
  last seen, and has ended there when the pointer comes back.
- **A part in hand does not change the brush under it.** Put the part
  away and the brush you had comes back as it was. A shape shares the
  brush's size; a cable has a thickness of its own. A part goes on whole,
  with no strength and no falloff:
  in Sculpt the two are greyed while it is in hand, and dragging with
  **U** held does nothing. In Transform nothing reads a strength: the two
  are not shown, whatever is in hand, and **U** does nothing there.
  Nor does **S**, as the bar there shows no size, but for a cable on
  Place: **S**, **[** and **]** set its thickness, shown on the bar and the Space card.

## Cutting away and parting

- **Cut**, in Sculpt (**C**), takes material away along a line you draw
  (see *Drawing a line*, below). Choose its shape on the bar over the
  view: **Line**, **Polyline**, **Curve** or **Freehand**.
  - An **open** line cuts all the way through. It is carried on past
    each end along the straight line through its two ends, so a line
    that stops short of the edge of the model still cuts across it, and
    it takes what is on the left of that straight line, from the end you
    began at to the end you let go: a Line drawn left to right takes the
    top. Between its ends it follows what you drew: a bow drawn away
    from the side that goes takes what lies between it and the straight
    line as well, and a bow drawn into that side leaves what lies
    between them.
    A line that crosses itself takes alternate regions, and the shading
    shows which. What the mask protects is not shaded.
  - A **closed** shape takes what it circles, all the way through, as a
    cylinder straight along the view. With **Through** turned off it goes
    as deep as the model it circles and no deeper, so a wall behind a
    lump is left alone; if there is not room behind to stop short of the
    wall, it goes all the way through and the status line says so.
    While you draw, the shading is on what will go: the surface you can
    see that the cut will take, with Flip and Through as they are. In a
    perspective view that is not quite the shape you drew, since the
    cut goes straight along the view and not out from your eye. The far
    side, what is hidden behind the model, and what the mask protects
    are not shaded. While you turn, pan or zoom the view the shape is
    drawn without its shading, which comes back once the view rests: in
    well under a second on most screens, and in a few seconds on a 4K
    screen with a finely detailed model, or in the browser.
  - **Flip** takes the other side: the right of an open line, or the
    outside of a closed shape, which always goes through. Flip is off
    each time the cut is taken up.
  - With a mirror on, a faint line shows the mirror of your line where
    it lies on the surface, dotted where the model hides it. What the
    mirror of a closed shape takes is shaded too; that of an open line is
    the faint line alone.
  - With **Ctrl** held when the line is finished, it masks instead of
    cutting. It never parts a body in two.
  - The status line says the shape, how many bricks were cut and how
    deep, and how many loose pieces the cut left. A crumb the cut leaves
    by itself, of 64 voxels or fewer, goes with it and is not counted,
    unless a part of it is masked. What was small before the cut, a rivet
    or a bead of 512 voxels or fewer, leaves no crumbs: what the cut
    does not take of it stays.
- **Part**, in Transform (**C**, or its button on the rail), parts a body
  and takes nothing away but such crumbs, on either side, and none with a
  key in it. Choose **Ring** or **Line** on the bar over the view or in
  PART:
  - with **Ring**, drag a ring round an arm, a head or a spur; a cut is
    fitted at its narrowest place and drawn as a band on the surface.
    Drag its handles to slide and tilt it, and the points on the band to
    bend it; *See-through* sets how much of the rest is screened. Then
    *Split in two*, *Part with pegs*, or *Drop* (or Escape);
  - with **Line**, draw a straight line across the body, and it is parted
    in two along it, with keys where the cut is wide enough for one.
- **PARTING KEY**, on the Tool tab with Part in hand, is the key a
  parting uses: a peg, a hole for a pin or a pocket for a magnet, round
  or square, its size, depth and clearance, and *Print a fit test…*, a
  plate of sockets at six clearances to try on your printer.
- Part is put down once it has parted, and the gizmo comes back. Leaving
  the workspace with a ring proposed or a line drawn drops it. Taking up
  another tool, or starting or opening a document, drops a ring or a
  line.

### Drawing a line

The cut, the mask's shapes, Part's Line, the revolve's profile and a
brush's stroke are drawn the same way.

- **Line**: drag from one end to the other. Hold **Shift** to keep its
  angle to steps of 15 degrees; not with the mask, where Shift softens,
  nor for a brush's stroke, where Shift smooths.
- **Polyline**: click for each corner. **Curve**: click for each point,
  and a smooth curve is drawn through them. Either ends open with a
  double click or **Enter**, or closed with a click on its first point.
  **Backspace** takes the last point back.
- **Freehand**: drag, and the line follows the pointer. Let go near where
  you began to close it, however small the loop; the first point lights
  while you are near it.
- **Edit**, on the bar, keeps a finished line up instead of using it at
  once. Drag a point to move it; press on the line to add one there;
  double click a point to round or sharpen the line through it; drop a
  point onto its neighbour, or press **Backspace** with the pointer on it,
  to take it out. Then **Apply** (or **Enter**) to use the line, or
  **Drop** to put it away. The line stays where it was drawn on the
  screen: turning or zooming the view changes what it cuts, or what it
  spins.
- **Escape** puts away the line being drawn, and a second Escape puts the
  tool down. Undo leaves a line that is up where it is.
- The cut's shape, its Edit and its Through, the mask's and its Feather,
  Part's Edit, the revolve's shape and Edit, and a brush's Edit, are kept
  for the next time. Flip is not, nor a brush's Stroke.

### Revolving a line

- *Draw a profile*, in A REVOLVED PROFILE on Transform's Parts tab, puts
  an upright dashed axis through the middle of the view. Draw a line
  beside it (see *Drawing a line*, above); its mirror across the axis is
  drawn faintly. The bar offers the four shapes and **Edit**; Freehand,
  with Edit on, to begin with.
- With Edit on, the line stays up to be pulled into shape by its points,
  and the view may be turned meanwhile. **Revolve** (or **Enter**) spins
  it round the axis as the view has it then, into a new body; **Drop**
  (or **Escape**) puts it away. With Edit off, letting go spins it.
- An **open** line may be drawn either side of the axis or across it: it
  is folded onto one side and closed to the axis, so a single stroke
  makes a vase.
- A **closed** line is spun as it is, with no caps to the axis, into a
  ring: a loop beside the axis makes a doughnut. A closed line that
  crosses the axis is refused, and so is one too thin to make a solid.
- The axis is **sticky**: whatever of the line is drawn within four
  pixels of it on the screen, on either side, is taken as on it. That is
  more of the model zoomed out, and less zoomed in: zoom in to leave a
  narrow hole down the middle. A loop drawn down the
  axis and out round one side spins into a solid with no hole down its
  middle, though the hand wandered a little either side of the axis.
  Further across than that, a closed line crosses the axis.
- A Freehand line begun or ended at the axis stays **open**, however near
  its two ends come: the axis closes it. Draw a ball's outline from the
  top of the axis round to its foot, and it spins into a ball. Away from
  the axis, a loop closes when it comes back near where it began. A small
  ball's outline drawn a little off the axis stays open, and the axis
  closes it.
- With Edit on, a line refused stays up, with the reason on the status
  line: drag its points to mend it and press **Revolve** again. With Edit
  off it goes.
- The new body is one undo. Escape puts away the line, and a second
  Escape the axis. Taking up another tool, or leaving Transform, puts the
  axis away, and so does taking up measuring; putting the axis up puts
  away another tool's line, which the status line says, and a part in hand,
  which Place takes up again. Starting or
  opening a document drops the line and leaves the axis up.

## Bodies

The list at the foot of the panel holds every body in the document. Click a
row to make it the active body, which is the one tools work on. The eye hides
and shows a row, and rows can be dragged into folders. On the BODIES heading,
*Explode* spreads the parts apart so a small one can be picked, and the button
beside it shows only the active body; they are there with the list shut.

### Boolean groups

A folder can **combine** its rows into one solid: press the **∪** chip on
its row. Read the rows top to bottom. The first is the base; each row
after it is **added** (**+**), **cut** (**−**) or **kept** where it
meets what is above (**∩**), by the chip on its row, which a press turns
through the three. The order matters: a row moved up or down changes the
result at once. A folder inside a combining folder is a bracket, standing
for its own result. Hover the **∪** chip to see the whole fold written out,
as `((Body 1 − Hole) + Boss)`.

The chip beside it, a rounded corner, brings up **Soft joins** at the top of
the Model tab (Layers in Paint), opened if you had shut it: a number for
each row that joins, which rounds where it meets the rows above, from none
to three voxels. Rows nearer each other than that are drawn together whether they
touch or not. Press the chip again to put them away.

With the Transform tool up, press a folder's row to move, turn or scale
everything in it at once with the gizmo; press a body's row to go back to
moving that body alone.

A drag of the gizmo goes in steps: a move in whole voxels, a turn in quarter
turns, and a scale in twentieths of the size. Hold **Shift** to go freely. Moves
and turns in steps keep the surface exactly as it is, unless the body has been
scaled, or moved or turned freely, since the gizmo was taken up. The status
line says *exact*, or *will resample*, as you drag.

**+**, **−** and **∩** in COMBINE, on the Model tab of Sculpt, Transform
and Print, put the active body and
the body below it into a new combining folder. While you work on a row of
one, the rows that cut or keep are drawn see-through so you can see and
sculpt them. A hidden row is left out. **Bake** collapses the folder into
one body that holds the result exactly as it was drawn, soft joins and
all, less the crumbs that **−** and **∩** leave, which go as those of a cut
do; Undo puts it all back. See `docs/BOOLEANS.md`.

## Reference pictures and the floor

REFERENCES, on the Scene tab of every workspace, holds a picture for each of the front,
side and top planes. Choose the plane, then *Load picture…* (PNG or JPEG,
up to 64 MB, 8192 pixels a side and 256 MB once decoded).
It arrives as tall as the model, centred on it and standing behind it as
that view sees it. Opacity, width, across, up and depth move it; *Flip*
mirrors it; *Shown* hides it without losing it. The model is always drawn
over the pictures, wherever they stand. Give the model another working size
and the pictures grow or shrink with it. *Floor* draws a grid under the
lowest point of the model, a line every round number of millimetres.

## Insert brushes

An insert brush is a set of models with one of them in hand. *Simple
shapes* comes with HaniSculpt and holds the ball, box, cylinder, cone and
ring. With an insert brush in hand, MODELS shows its models as a row of
pictures, and so does the palette under the pointer (**b**): press one to
have it in hand, and drag on the model to set it down.

To make your own, open *+ Add a brush* on the palette, type a name such as
"Gears", and press *New insert brush*. Then, with it in hand:

- *Add body* keeps the shape of the active body as a model, without its
  paint or its mask.
- *Add file…* keeps an OBJ, STL, 3MF or HaniSculpt file as a model.
- *Remove* takes the model in hand out of the brush. It stays in your
  library, where another brush may use it.
- The name under the row is the model in hand's: type a new one and press
  Enter.

A model goes on standing as it stood: its up out of the surface and its
front the way you drag. A gear modelled lying flat on the print bed goes on
flat against the model, and a bolt modelled standing stands out of it. The
axis buttons under its picture turn it from there.

A model is kept exactly as it came: the file itself, or for a body, its
shape as a HaniSculpt file. Each time it is set down it is made from that,
at the size you drag it to, so it never wears. A mesh file bigger than 64 MB,
or a body bigger than 256 MB, is refused, and the status line says how big
it was. A large mesh takes a moment to make ready the first time it is
used, and again each time it is set down at a new size. You can go on
working meanwhile: the shape stays drawn where you let it go until it is
there, and *Stop* beside the status line gives it up. The next one can be
dragged out once it is there. In a browser the page waits instead. Your insert brushes are
brush files like the others, and their models are in the library beside
your pictures, so a brush works in every sculpt. In a browser the models
last until the page is closed, and the brushes are kept.

## Inserts: which way up, and how deep

With a shape or a body in hand to add, PLACE shows it on the surface it will
go into: up the picture is out of the surface, and the orange plane is the
surface. Drag the picture to turn it, right drag to look round it. *+X* to
*-Z* stand that axis of it straight out of the surface, and *Reset* puts it
back. *Held off* moves it up out of the surface or down into it; what is
under the plane will be inside the model.

In Sculpt, a shape you drag out is **placed**: it sits beside the body in a
folder that combines them (see Boolean groups above). It is joined into the
body when you set down the next one or choose another brush, or with Bake. Undo
after that puts it back to placed. A folder you have added a row to, or taken
one out of, is yours: only Bake joins it. With Ctrl or Alt held the shape is cut
out of the body instead, and that is done at once. *Soft join* rounds
where the shape meets the body, one voxel unless you set it, and draws
together shapes nearer each other than its width, touching or not: at one
voxel, only shapes under half a voxel apart.

## Displacement maps and stamps

A displacement map is a brush that sets down a shape which can lean over
itself: *Stud*, *Horn* and *Shingle* come with HaniSculpt, and *Take in a
map…* reads an OpenEXR file. Press where it goes and drag to size and turn
it. It is draped on the surface under it, and where the map does nothing
the model is left exactly as it was. Ctrl or Alt turns it inside out, so
that what it raised is dug.

Where the model ends under a map, what the map raises stands out past the
edge as if the surface went on level there. What is not joined to the model
is not set down: a bump or a grain of a map that lies wholly past the edge is
left out. A step down that is within half the map's width is still surface, and
the map is draped down it.

- **How big.** A map can be dragged out only so far: how far turns on the
  map, on the surface under it and on the symmetry that is on. Past that it
  stays at its largest as you go on dragging, and the status line says *At
  its largest*. Drag back in to make it smaller. With mirrors or copies
  round an axis the largest is smaller, since all of them together are held
  to what one may be: half the size with three mirrors or eight copies. A
  picture pressed as a stamp (a rivet, a star) is held at its largest the
  same way, and so is each stamp of a row laid with a brush larger than a
  stamp may be: a smaller brush lays smaller stamps.
- **In Sculpt** the map is part of the body it is dragged on, in one undo.
- **In Transform** it is a body of its own: what the map *adds* to the
  surface it was dragged on, with that surface's own curve for its
  underside, and nothing where the map does nothing. Move it away and the
  model under it is as it was; put it back, or join the two, and it is
  what the drag showed. What a map *lowers* is not in that body, since a
  body beside another can add to it and cannot dig it.
- **In Transform with Ctrl or Alt held** it is the other half: what the
  map takes away, as a body to cut with. What it raises is not in it. Put
  it in a folder that combines with the model and set it to cut (see
  Boolean groups above).
- A relief that nowhere raises the surface by a voxel at the size you
  dragged leaves no body: drag it out further. A map none of whose
  heights is above zero only lowers the surface, and leaves none however
  far it is dragged, nor with Ctrl or Alt
  held, which turns it inside out to raise it. A part of a map that does
  rise by one is in the body wherever the surface under it lies, unless it
  is a crumb of up to three voxels beside a larger part.

## Preferences

Edit, *Preferences…*. Six blocks that fold, all open to start with:
PEN (what the pen reads, *Pressure*, *Curve*, *Tilt steers stroke*),
TABLET BUTTONS (above), SPACEMOUSE, NAVIGATION, INTERFACE SIZE (below) and THIS
APPLICATION (*Check for updates*, *Welcome screen on startup*,
*Worker threads*, with *Measure* to find the fastest count, *Memory
ceiling*, below, and when your work is saved aside). Which are
open is remembered until the application closes. In a browser only
NAVIGATION, INTERFACE SIZE, *Welcome screen on startup* and *Memory ceiling*
are there: the rest would do nothing in a page.

**NAVIGATION** is how fast a drag turns the view and the wheel zooms it,
from a quarter to four times the speed they come at, and *Reverse orbit* and
*Reverse zoom* turn each the other way round. A finger that turns the view
and two that pinch it go by the same; the SpaceMouse has speeds of its own.

**Autosave every** is how long passes from one saving aside to the next, 120
seconds to start with, and **After a pause of** how long the pointer has to
be still before one begins, 3 seconds.

The window comes up at the next start where you left it, as large, and
maximised if it was; the file dialogs start in the folder you last opened
from or saved to; and *scale with model* and LIGHTING are as you left them.
On Wayland the system puts a window where it likes.

What you set is kept as you set it, and a number you step with the arrow keys,
or a brush you size with **[** and **]**, once you have let it rest for half a
second, so a crash after that does not lose it. While a setting cannot be
kept, on a full disk say, the foot of the window says so and why; it is tried
again, and the words go once it is kept. The brushes, the racks, the
filaments, the number keys and the decals' slots have files of their own, and
one that cannot be kept is said on the status line. If the settings could not
be read, the status line says so when HaniSculpt starts, and why, and the file
is left as it is. A settings file with no `format` line is kept beside the new
one under another name, which the status line gives.

In a browser the settings, the brushes, the racks, the filaments, the number
keys, the lights and the slots of the decals that come with HaniSculpt are kept
too, in the browser itself, for the next time you open the page in it. With
two tabs open, a rack, the filaments, the number keys, the lights and those
slots are as the last tab to change them left them. The pictures, maps and models you take
in, for a brush or a decal, last until the page is closed, and so do the slots
of such a decal: a brush kept with one says that it
is not there until you take it in again under the same name. A browser that
lets the page keep nothing, or has no room, is told of at the foot of the window
like a full disk. Clearing the site's data in the browser clears all of these,
and the sculpts kept there.

## Interface size

Edit, *Preferences…*, INTERFACE SIZE. *Auto* makes everything larger on a
screen with many lines, by the monitor the window is on. Or untick it, drag
*Size*, look at the *Preview*, and press *Apply*. *Reset to auto* goes back.

## Undo, saving and files

- **Ctrl+Z** undoes a whole stroke or action at a time, and **Ctrl+Shift+Z**
  redoes it. The status line says what was undone or redone. If the action put
  another body in hand, as a *Delete* or a *Merge down* does, the undo puts
  the one from before it back in hand, and the status line names it. A folder
  in hand is then put down, as when you pick a body.
- An undo that changes a body you have hidden shows it, with the folders it is
  in, and the status line says so. The redo hides them again. Solo stays on, and
  the status line says if it still hides the body.
- A sculpt is saved as one `.hani` file holding everything: the bodies, the
  mask, the paint and its layers, and the reference pictures. A file made
  by an older build does not open, and nor does a file damaged in any part:
  none of it opens, and the status line says why.
- Your work is saved aside now and then while you sculpt, so a crash costs
  little. At the next start the status line says so, and **File > Recover**
  brings it back, or **File > Discard autosave** puts it away unopened.
  Until you choose one, it is kept: the new session saves aside under the
  next free name (`autosave-2.hani` and on), and a save of other work
  leaves it to be offered again. Several waiting are offered the newest
  first. It is written in the background, about every two minutes, begun
  when your hand has been still for three seconds; you can go on working,
  and what you do after it began goes in the next one. The exception is
  what you do when the memory ceiling (below) has no room for the sculpt
  and the copy being written, which a sculpt of more than half the ceiling
  never has: it stops the saving aside, which then begins again when you
  next pause. If the saving aside fails, on a full disk say or because its
  folder is gone, the status line says so once, and it is tried again every
  two minutes or so and goes through once the disk or the folder is back.
  It does not say so over a save of yours that failed: that stays on the
  status line until something you do is said there. With nine
  waiting nothing more is saved aside, and the status line says the autosave
  is off until you recover or discard one. Quitting
  without saving, when you choose to let the work go, leaves no autosave
  of that session. A restart into an update on which you let unsaved work
  go keeps its last autosave, and the next start offers it.
- You can go on working while an update installs. When it is in place you
  are asked about what you have done since, as when you quit. *Cancel*
  stays in the build you are in with nothing lost: the next start uses the
  new one, and *Restart into* it on the welcome screen or in the Help menu
  asks again. If a question is up already when the update is in place, that
  one stays, and you restart from there when you like. Quitting while it
  installs only quits: the next start uses the new build.
- HaniSculpt keeps what the last update was in the file `update.state`, and
  takes no older one after it. If that file is damaged it says so when it
  starts, and looks for no updates until you delete it, with HaniSculpt
  closed. It is in
  `~/.local/state/hanisculpt` on Linux,
  `~/Library/Application Support/hanisculpt/State` on macOS and
  `%LOCALAPPDATA%\hanisculpt` on Windows, or in `hanisculpt` under the folder
  that `XDG_STATE_HOME` names, where that is set.
- Two HaniSculpts can be open at once. Each saves aside under a name of its
  own, and neither offers, moves or takes away the copy the other is
  writing. If one of them crashes, the next start offers its work. A folder
  that cannot hold a lock, as on some network drives, gives no such
  protection.
- If the graphics card stops, as it does when its driver is updated or
  resets itself, your work is saved aside first. Mostly the window closes
  and opens again as it was, undo included, and the status line says so.
  Where it cannot, HaniSculpt starts again, and **File > Recover** brings
  the work back; if the card had stopped less than a minute after the
  start, HaniSculpt closes, and you start it yourself. Not in a browser.
- The copy discarded last is kept as `autosave-discarded.hani`, one
  autosave's size on disk, until the next is discarded, in
  `~/.local/state/hanisculpt` on Linux,
  `~/Library/Application Support/hanisculpt/State` on macOS and
  `%LOCALAPPDATA%\hanisculpt` on Windows. Where another file has that name,
  one from an earlier version too, it is left alone, and the copy is kept as
  `autosave-discarded-2.hani`, which stays if you move the other file away.
- A copy saved aside that this build cannot read, or a link put where it
  goes, is renamed `autosave-unreadable-1.hani` (the next free number) in
  its folder, where nothing writes over it. One that cannot be renamed, or
  a folder at its name, is left as it is, and the work is saved aside under
  the next free name instead, which the status line names. In a folder that
  cannot be written nothing is saved aside, and the status line says the
  autosave is off. A copy there is no memory to open is not one of these: it
  keeps its name, and **File > Recover** goes on offering it, after the
  others where there are several.
- The cross on a recent file takes that one off the list; the file stays.
  *Clear recent files* empties the list.
- A recent file that is gone leaves the list when you press it. One this
  build cannot read is greyed until the next start or until it opens, with
  the reason in its tooltip.
- A save is written in the background, and you can go on working. The file
  holds the sculpt as it was when you pressed Save. The status line says
  *saving* until it is down, and the `*` in the title, which marks work in
  no file, goes only then, and stays if you have changed something since.
  Quitting, *New*, *Open*, *Import* and a restart into an update wait for
  the save; if it fails, they do not go ahead. Quitting and that restart wait
  for an export as well, and the card below can end that: *Close without
  waiting* stops it and leaves the older file as it was, unless the new one is
  being put in its place just then, which is let finish.
- **A disk that does not answer.** If a save has kept one of those waiting
  for five seconds, a card names what is not written, and you can *Keep
  waiting* or go on without it. *Close without waiting* leaves the last
  autosave, if there is one, to be offered at the next start. *Go on without
  waiting*, for *New*, *Open*, *Recover* and *Import*, puts the other sculpt
  in place and leaves the save to itself: if the disk comes back the file is
  written, unless something newer is there by then, and the status line says
  so, as it does if it cannot be written. What you save next does not wait for
  it, unless it goes to the same file and the disk is only slow. A file of the
  same name takes about two seconds longer, to save or to open, while the disk
  that does not answer cannot say which file it has. *Open* of the file that is not written waits until it is,
  and is not offered to go on, since what is there until then is the older
  one. In a browser it is offered for a download, not for a sculpt being kept
  in the browser.
- While a sculpt of more than half the memory ceiling (below) is being
  written, your first change to it waits until the writing has read all of
  the sculpt. It does not wait for the disk to finish, unless what is to be
  written does not fit under the ceiling beside the sculpt.
- *Open* and *Import* ask about work not saved before you choose a file,
  and again when it comes in if you have changed something since.
- A save is written beside the file and put in its place only when it is
  whole, so a save that fails, or a crash in the middle of one, leaves the
  file you had as it was. So a save or an export needs a folder it can
  write in, even over a file it could write, and a file you marked
  read-only is left as it is.
- **The memory ceiling.** A sculpt may come to at most the *Memory
  ceiling* in memory, bodies, paint and reference pictures together: 6 GB
  to start with, or what the computer has where that is less, set in Edit,
  *Preferences…*, THIS APPLICATION, in whole gigabytes from 1 to what the
  computer has. Paint is what takes a sculpt toward it while you work: each
  paint layer laid all over a fine body is a copy of the surface's colours.
  What would take the sculpt past it is refused as you do it, and the status
  line says how much the sculpt would come to and what the ceiling is: a new
  or copied layer, a layer's blend or metal changed where that would put the
  layers together, a coat, a Fill, a decal's own layer and a reference
  picture. A change that adds nothing is never refused. A spongechop is asked
  as if all four of its layers covered the sculpt, so it is refused a little
  early, by about a quarter of what it adds.
- A finer working size that would come to more than the ceiling is made at the
  finest size that fits, and the status line says which. A copy of a body, a
  mask made or filtered over the whole body, an import, and an insert whose
  mirrored copies together would pass the ceiling are refused, with the sculpt
  and its undo as they were. *Transform* makes a body no larger than fits.
- A stroke, of paint or of a sculpting brush, is asked when it begins. A
  stroke begun under the ceiling is finished, so one stroke can take a
  sculpt over it. Past the ceiling no stroke is taken, the eraser and
  Smooth too, until the sculpt is smaller or the ceiling raised. Undo,
  deleting or merging a layer, and a layer's opacity, showing and blend
  still work.
- A sculpt past the ceiling is not saved, nor saved aside, and the status
  line says how much it comes to and what to do: remove or merge paint
  layers, or, where the computer has the memory for it, raise the ceiling in
  Preferences, which lets the next Save through at once (of the saving aside
  it says so once, until the sculpt has been saved again or another is
  opened). A file or a model that comes to more than the ceiling is not
  opened, and the status line says both numbers. The reference pictures are
  not counted here: a sculpt is saved and opened whatever they come to.
- **What the computer can spare.** A file or a model that comes to more than
  the memory the computer has free as you open it is not opened either: the
  status line says how much is free, and closing other programs makes room.
  One that comes to about 1 GB or less is opened however little is free. The
  sculpt you have stays as it is, and so does the file. A mesh you import is
  made into a sculpt no finer than the same memory holds.
- Setting the ceiling under the sculpt you have loses nothing: the status
  line says so, and the sculpt stays as it is, with what adds to it, a
  stroke and Save refused until it is smaller or the ceiling higher. In a
  browser the ceiling starts at 4 GB, the most a page can hold.
- In a browser, **Save** keeps the sculpt in the browser, and *Save to
  computer* downloads it. The browser asks before you leave with work not
  saved. **Save** asks before it replaces another sculpt of the same name.

**?** on the keyboard opens this help, as the **?** in the title bar does.
**Help > Keyboard shortcuts** shows every key on one card.

**Ctrl ?**, which a browser does not have, snips a part of the window to report: drag across it, draw on it,
say what should be different, and open an issue on GitHub with the picture on
the clipboard to paste in.
