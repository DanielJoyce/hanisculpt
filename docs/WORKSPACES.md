# Workspaces, and one kit of controls

The design for the window's panels, menus and controls, and for moving
between sculpting, placing and moving parts, painting and getting a print
ready. Written
from a review of the application as it stood on 2026-11-25: screenshots of
the running window under Xvfb and an inventory of `crates/hani-app/src`.

## Where everything is now (2026-12-11, after issue 270)

What the window holds today, read from the functions that build it:
`Hani::dock_blocks` (`app/workspace.rs`) and the four it calls,
`Hani::library` with `Hani::export_panels_in` (`app/export_panels.rs`) for the
Pick tab, `Hani::tool_tab` (`app/tool_tab.rs`), `Hani::model_tab`
(`app/model_tab.rs`) and `Hani::scene_tab` (`app/scene_tab.rs`);
`Workspace::rail` for the rail; `Hani::preferences_card_in`
(`app/preferences.rs`) for Preferences. The test
`every_block_of_the_dock_folds_in_every_workspace_and_tab` holds the
dock to these lists. Every section after this one is the record of how
it got there, dated, and says what was true on its date; where one of
its sentences has since stopped being true and could be read as today's,
a note in brackets says so.

Every workspace has four tabs but Print, which has no Tool tab; BODIES
is under the panels of every tab, and folds. A panel's heading folds it,
and each workspace remembers which of its panels are open. "Starts" is
how a panel is before it is first folded.

### The rail

| Workspace | Rail, top to bottom | With no button |
|---|---|---|
| Sculpt | Brush, Move, Mask, Cut, Measure | |
| Transform | Gizmo, Place, Part, Measure | |
| Paint | Mask, Measure | painting, which is what Paint does with neither up |
| Print | Measure | nothing in hand, where a drag turns the view |

### Sculpt

| Tab | Panel | What it holds | Drawn | Starts |
|---|---|---|---|---|
| Brushes | *+ Add a brush* (not a panel) | the name to keep the brush in hand under, and taking brush files in | always | |
| | SCULPT | the brushes that push, pull and smooth | always | open |
| | LINES AND STAMPS | the brushes that draw a line or press a stamp | always | open |
| | ADD BAKED IN | shapes and cables set down and joined into the body | always | open |
| | YOURS | the brushes you have kept | while there is one | open |
| | *Forget this brush* (not a panel) | | always | |
| Tool | Save, Save as new, Revert (not a panel) | | with any tool but the mask | |
| | SIZE | the radius, Strength, *scale with model*; the heading names the brush in hand, or Mask | always | open |
| | FALLOFF | the edge, drawn; for a brush on the field its profile and *Flat middle* | always | open |
| | EFFECT | the brush's amounts | for a brush on the field whose make-up is in hand, while no stamp is pressed | shut |
| | TIP | *Picture across the tip*, and which picture | as EFFECT | open |
| | STROKE | the line or the stamp, *Builds up* or *One layer*, *Set down every*, the lead | always | open |
| | SYMMETRY | the mirror planes and the radial copies | always | open |
| | PATTERN | the pattern the brush stencils | always | open |
| | MASK | the mask's controls, less *Show mask* | while the mask is in hand | open |
| | WORKBENCH | tries the brush in hand | always | open |
| Tool, with a part in hand | PLACE | how what is in hand meets the surface, and its keeping row | | open |
| | MODELS | an insert brush's models to choose from, and for one of yours, adding and taking out | while an insert brush is in hand | open |
| | WORKBENCH | as above | | open |
| Model | SOFT JOINS | the soft joins of a combining folder's rows | while its chip has asked | open |
| | STRUCTURE | add a body, delete, duplicate, merge down, split; *Group*, *Ungroup*, *Show all*; a body added keeps the tool in hand | always | shut |
| | COMBINE | add, cut and keep where they meet, with the body below | always | shut |
| | RESHAPE | bulk and detail gain, and *Deform* | always | shut |
| | HOLLOW AND EXTRACT | *Shell*, and *Extract* | always | shut |
| | RESOLUTION | the voxel, finer and coarser | always | shut |
| | SIZE AND FACING | *Print size*, and which way the model faces | always | shut |
| Scene | LIGHTING | presets, the lights, sky and ground, *Reset* (the lit preset's lights alone) | always | shut |
| | UNPAINTED MATERIAL | what a body with no paint is drawn as, *Reset* (the material alone) | always | shut |
| | REFERENCES | the pictures on the front, side and top planes, and the floor | always | shut |
| | DISPLAY | the View menu's switches: Paint, Creases, Overhangs, Mask, Pictures in the bodies list, Frame stats | always | shut |

### Transform

| Tab | Panel | What it holds | Drawn | Starts |
|---|---|---|---|---|
| Parts | *+ Add a brush* (not a panel) | as Sculpt's | always | |
| | SHAPES AND CABLES | shapes and cables set down as a body each | always | open |
| | YOURS | the brushes you have kept that add | while there is one | open |
| | *Forget this brush* (not a panel) | | always | |
| | A COPY OF A BODY | each body of the document, to set down as a shape | while there is a body | open |
| | DISPLACEMENT MAPS | the maps taken in | always | open |
| | A REVOLVED PROFILE | a body made by drawing its profile and turning it | always | open |
| Tool | PLACE | as Sculpt's | while a part is in hand | open |
| | MODELS | as Sculpt's | while an insert brush is in hand | open |
| | PART | the way (ring or line), *See-through*, *Split in two*, *Part with pegs*, *Drop*, *Flat* | while Part is in hand | open |
| | PARTING KEY | the key a parting cuts, and the fit test | while Part is in hand | open |
| | SYMMETRY | as Sculpt's | always | open |
| Model | SOFT JOINS | as Sculpt's | while its chip has asked | open |
| | STRUCTURE | add a body, delete, duplicate, merge down, split; *Group*, *Ungroup*, *Show all* | always | open |
| | COMBINE | as Sculpt's | always | open |
| | RESHAPE, HOLLOW AND EXTRACT, RESOLUTION, SIZE AND FACING | as Sculpt's | always | shut |
| Scene | as Sculpt's | | | |

### Paint

| Tab | Panel | What it holds | Drawn | Starts |
|---|---|---|---|---|
| Paints | RACK | the paints in the rack, and the find over the index of paints | always | open |
| Tool | Save, Save as new, Revert (not a panel) | | with any tool but the mask | |
| | PAINT IN HAND | the ways of painting, the colour in hand, *flat colour, no light*, *Coat the body* | always | open |
| | TOUCH | the touch buttons and the chosen touch's settings | with any tool but the mask | open |
| | SIZE | the radius, the brush sizes, Opacity (with the mask in hand its Strength, and Opacity for *Coat the body*) | always | open |
| | FALLOFF | the edge, drawn | always | open |
| | STROKE, SYMMETRY, PATTERN | as Sculpt's | always | open |
| | MASK | as Sculpt's | while the mask is in hand | open |
| Layers | SOFT JOINS | as Sculpt's | while its chip has asked | open |
| | LAYERS | the layers, the one a stroke goes to, a layer's metal and chrome | always | open |
| | FILM | Pooling, Pooling reach, Sparkle | always | open |
| | COATS | the one-click coats | always | shut |
| | VARNISH | the varnish coat | always | shut |
| Scene | as Sculpt's | | | |

### Print

| Tab | Panel | What it holds | Drawn | Starts |
|---|---|---|---|---|
| Export | FILES | *Detail*, and STL, OBJ, 3MF, PLY | always | open |
| | WITH THE PAINT | the size of the paint's picture, OBJ+PNG and GLB | always | open |
| | CHECK | *show overhangs* and *Leaning past upright by* | always | open |
| | SLICER AND PRINTER | Host, Port, Presets; *Check the printer*, *Open in OrcaSlicer* | not in the browser | open |
| | FILAMENTS | the filament slots, and *Sync filaments from printer* | always; its button not in the browser | shut |
| Model | SOFT JOINS | as Sculpt's | while its chip has asked | open |
| | STRUCTURE, COMBINE | as Transform's | always | shut |
| | HOLLOW AND EXTRACT, RESOLUTION | as Sculpt's | always | shut |
| | SIZE AND FACING | as Sculpt's | always | open |
| Scene | as Sculpt's | | | |

CHECK's switch is the one the View menu and Scene's DISPLAY have; the
three send the same message and read the same state. *Check the
printer* and *Open in OrcaSlicer* send what the File menu's items send,
and the menu keeps them.

### Preferences

Edit, Preferences. Five panels in two columns, each with a heading that
folds; all five start open. Which are open is kept while the application
runs, and not in a file.

| Panel | What it holds | Drawn |
|---|---|---|
| PEN | what the pen reads, *Pressure*, *Curve*, *Tilt steers stroke*, and *reset* for the hardest press | not in the browser |
| TABLET BUTTONS | what each of the pen's buttons and the tablet's does; a button pressed lights its row | not in the browser |
| SPACEMOUSE | the device, each axis's speed and direction, *Invert all*, *Reset*, *Mode*, *Deadzone*, *Still after*, the buttons | not in the browser |
| NAVIGATION | how fast a drag turns the view and the wheel zooms it, and which way | always |
| INTERFACE SIZE | *Size*, *Apply*, *Reset to auto*, and a preview | always |
| THIS APPLICATION | *Check for updates*, with *Offer it again* while a build is skipped; *Welcome screen on startup*; *Worker threads* and *Measure*; *Memory ceiling*; the autosave's two times | in the browser *Welcome screen on startup* and *Memory ceiling* alone |

Why each is left out of the browser is in `app/in_browser.rs`, one function, and in
[`WEB.md`](WEB.md).

### Settings kept in a file, and their controls

| File | Setting | Control | Where |
|---|---|---|---|
| `pen.conf` | whether pressure is read (`pressure.on`), its curve (`pressure.curve`), whether the lean steers a stroke (`tilt.on`) | *Pressure*, *Curve*, *Tilt steers stroke* | PEN, Preferences |
| `pen.conf` | what each of the pen's and the tablet's buttons does | a choice a button | TABLET BUTTONS, Preferences |
| `settings.conf` | whether to check for updates (`update.check`); the build skipped (`update.skip`) | *Check for updates*; *Offer it again* | THIS APPLICATION, Preferences; the tick is in the Help menu and on the welcome screen too |
| `settings.conf` | whether the welcome screen shows at startup (`welcome.show`) | *Welcome screen on startup* | THIS APPLICATION, Preferences; *Show this screen on startup* on the welcome screen |
| `settings.conf` | the worker threads (`cores.threads`) | *Worker threads*, *Measure* | THIS APPLICATION, Preferences |
| `settings.conf` | the interface's size (`interface.scale`) | *Size*, *Apply*, *Reset to auto* | INTERFACE SIZE, Preferences |
| `settings.conf` | the dock's width (`dock.width`) | the handle, dragged; a double press puts it back | between the viewport and the dock, in every workspace |
| `settings.conf` | the lens (`view.field_of_view`, `view.perspective`) and the key that switches it (`view.perspective_key`) | *Field of view*; *Perspective* and its key; *Perspective key* | the View menu |
| `settings.conf` | Pooling, Pooling reach, Sparkle (`film.*`) | three numbers | FILM, Paint's Layers tab |
| `settings.conf` | the printer's host and port (`printer.host`, `printer.port`) | *Host*, *Port* | SLICER AND PRINTER, Print's Export tab |
| `settings.conf` | the slicer's presets folder (`slicer.presets`) | *Presets* | SLICER AND PRINTER, Print's Export tab |
| `filaments.conf` | the filament slots | a name, a colour and a material a slot | FILAMENTS, Print's Export tab |
| `settings.conf` | the shape, Edit and Through of the cut, the mask and the revolve, and Edit of Part's Line and of the Stroke strip (`cut.*`, `mask.*`, `revolve.*`, `part.edit`, `stroke.edit`) | the strip and the switches | the bar, with that tool in hand |
| `spacemouse.conf` | the SpaceMouse's settings | SPACEMOUSE's controls | SPACEMOUSE, Preferences |
| `keys.conf` | the brush on each number key | a palette tile right-clicked, then a key, *Clear* or *Reset all* | the palette, Sculpt's Brushes tab and Transform's Parts tab |
| `lighting.conf` | the lit preset, the lights and global light of each preset changed, and the unpainted material | the presets, LIGHTING's other controls and its *Reset*; UNPAINTED MATERIAL's controls and its *Reset* | LIGHTING and UNPAINTED MATERIAL, the Scene tab; View, Lighting opens LIGHTING |
| `settings.conf` | which rack is in hand (`rack.in_hand`) | the rack's choice | RACK, Paint's Paints tab |
| `decal-slots.conf` | the colours given to the slots of the decals that come with the application | a slot's swatch, *Reset* | TOUCH with the Decal touch chosen, Paint's Tool tab |
| `recent` | the files opened lately | the cross on a row, and *Clear recent files* | the File menu |

That is every file the application writes to the settings directory.
What it writes to the data directory is the user's own work, each made
and unmade where it is used: the brushes (`brushes/`, the brush studio's
save and remove), the racks (`racks/`, RACK's *New rack*, *Delete rack*
and its name), the pictures and maps taken in (`library/`) and the decals
taken in (`decals/`, with their slots beside them, and `decals.taken`, the
list of which files there are its own copies). The state directory
holds what the application keeps for itself (the autosave, the update's
record, a crash report), which is no setting.

Which panels are open, in the dock or in Preferences, is not kept: it
lasts until the application closes.

## What was found

- One right-hand panel, 258 px wide, held every setting in eighteen blocks
  in one order, whatever was being done. While painting, the sculpt
  palette, FORM and PATTERN were still there above and below the paint.
- Five ways of laying out a slider: a label above at 11 px, a label above
  at 10 px, a label with a typed field (the tool menu), label,
  slider and value on one line (the colour), and a slider with an Apply
  button beside it.
- Two kinds of heading that looked alike: seven folded, nine did not.
  "What it does" folded with a text triangle.
- Three places to pick a brush: the strip of eight, the palette and the
  `b` popup. Falloff was five shapes and a flat middle in the panel and
  four shapes in the tool menu.
- No tooltips. Every icon-only button (the body verbs, the eye, solo, the
  pattern row of the tool menu, the window controls) was unnamed.
- Buttons in three text sizes, a dozen literal paddings beside the
  spacing scale, and a disabled button drawn exactly as an enabled one.
- Inter named as the font and not shipped, so the face was whatever the
  machine had.

## The design

Every workspace has the same six regions, and only what fills them
changes:

1. **Title bar**: menus (File, Edit, View, Help), the document's name,
   the workspace switcher, undo and redo, the window controls.
2. **Context bar** over the viewport: what is changed every few strokes
   for the tool in hand (radius, strength, falloff, pressure, mirror).
   The tool popup is the same controls in a floating card, built
   by the same function.
3. **Tool rail** on the left: the kinds of tool in this workspace, as
   icons named on hover. Brushes are not on it; they are in the library.
4. **Viewport**: the navigation cube, saved views, the scale bar, frame
   stats and the bug button.
5. **Dock** on the right: the workspace's library and its inspector (the
   full settings of what is chosen), with the bodies list at its foot in
   every workspace.
6. **Status bar**: the result of an action, a prompt such as Measure's,
   a warning, and the voxel size, triangles and bodies.

| Workspace | Rail | Library | Inspector |
|---|---|---|---|
| Sculpt | Brush, Mask, Transform, Cut, Measure | The palette's sculpt brushes and lines and stamps, and the user's own | Brush, Falloff, Stroke, Tip, What it does, Pattern, Whole body |
| Transform | Place, Transform, Cut, Measure | Shapes, displacement maps, copies of bodies, meshes | Placement, Join, Cable, Transform |
| Paint | Brush, Pick colour, Mask, Fill, Measure | Touches, colours, the machine's filaments | Colour, the touch's settings, Falloff, Stroke, Pressure |
| Print | Inspect, Cut, Parting keys, Measure | Export formats, texture size, open in the slicer | Size, Overhangs, Parting keys and a fit test, Filament slots |

That was the first design. The dock as it is now is in "Where
everything is now" above.

A workspace changes what the panels offer and what a drag on the model
does. It does not change the document: the camera, the bodies, which is
chosen, the mask, the mirror planes and the one undo history carry over
every switch. Each workspace keeps its own last tool, open sections and
scroll position, so Sculpt, then Paint, then Sculpt again lands where it
was left. Ctrl and 1 to 4 pick a workspace, Tab goes back to the last.

## Decided by the maintainer, 2026-11-25

- **Four workspaces**: Sculpt, Transform (first called Kitbash), Paint and
  Print.
- **Print is a workspace**, not an export dialog.
- **Keys 1 to 8 pick the first eight of the open workspace's library**,
  numbered on its tiles. In Sculpt the order starts with today's eight.
- **No key hints in the status bar.** What a key or a held modifier does
  is in tooltips and in Help, Keyboard shortcuts (issue 69).
- **Paint under a sculpt stroke**: find out what the core does today,
  keep that, and write it up with a ticket if it wants changing.

## Stages

One pull request each.

| Stage | State | What it is |
|---|---|---|
| U1 The kit | **Done**, 2026-11-25 | `ui.rs`: a folding section, a number, a choice of a few, a button, a tooltip. Every panel block under a heading that folds; every slider a number; every icon-only button named on hover; Inter shipped |
| U2 Menus, status bar, Preferences | **Done**, 2026-11-25 | Edit and View menus, a status bar at the foot, a Preferences card (the pen, the SpaceMouse, updates), a Keyboard shortcuts card on `?`, and every grey caption out of the panel |
| U3 Context bar and one popup | **Done**, 2026-11-25 | The bar over the viewport and the tool card from the same functions; a rail of tool kinds; keys 1 to 8 pick the palette's first eight, numbered on their tiles |
| U4 Workspaces | **Done**, 2026-11-25 | The switcher in the title bar, Ctrl and 1 to 4, Tab back; for each workspace a rail, a bar, a library and settings; what each remembers |
| U5 Each workspace its own | **Part done**, 2026-11-25 | A drawn falloff (issue 78) and a drawn pressure curve (issue 76); what the core does to paint under a sculpt stroke, written up (issue 82). Transform's placement (issue 77) is not done |

### U1: the kit

`crates/hani-app/src/ui.rs` holds one function a kind of control.

- **`section` and `heading`**: a caret and a title in capitals, which
  folds. Every block of the panel is one now. BRUSHES, WORKBENCH, ADD,
  BRUSH, STROKE, FORM and HISTORY did not fold before; FORM starts shut,
  since it works on the whole body and is reached for now and then.
  `disclosure` is the smaller fold inside a block ("What it does").
- **`number`**: a label and a field that takes typing on one line, the
  slider under them. What is typed is a draft, held by a key the caller
  names, until enter; enter sends what the slider would have sent for
  that number, held to the slider's range, and a draft that is not a
  number is let go. Both the slider and enter send `FieldMessage::Set`,
  which `Hani::update` unwraps before anything else, so the guards that
  look at a message (the rename, the gizmo, the workbench, the welcome
  card) meet the message it carries and never the wrapper. Every slider
  in the panel is one of these; the tool menu's radius and
  strength fields are its own until U3 rebuilds that menu.
- **`segmented`**: two to five choices in a row, each given a share of
  the row by the length of its word. In equal shares "Smooth" and
  "Cylinder" ran past their buttons' edges, seen on the screen.
- **`button_secondary`, `toggle`**: one text size for
  every control's words (`theme::LABEL_SIZE`, 11 px) where there were
  three, and padding from named constants (`theme::PAD_*`).
- **`tip`**: what a control does not say on the screen, on hover. Every
  button that is only an icon has one: `icon_button` takes it, and a test
  reads every source file and fails on an icon drawn by anything else
  (`no_icon_is_drawn_outside_the_component`). Since
  issue 206 one with a word on it has a tip only where that says more than
  the word.

Theme: a disabled button is drawn dim (it was drawn exactly as an enabled
one, so Redo with nothing to redo looked live). Inter Regular and SemiBold 4.0 are
in `assets/fonts` with their licence (SIL Open Font License 1.1) and
bundled by `main.rs`.

Tests: `a_number_is_read_past_its_unit_and_its_label`,
`what_a_field_shows_reads_back` (a property: whatever a field shows,
with two places and a unit, reads back as that value),
`a_typed_number_is_what_the_slider_would_send`,
`a_draft_lasts_until_its_number_is_set` (through the application), and
`every_button_that_is_only_an_icon_is_named_on_hover`.

On a screen, under Xvfb at 1280 by 900: the panel scrolled top to bottom
with the Draw brush and with the Paint brush, and the tool menu
with Paint. That is where the clipped words were found.

Not done in U1:

- The grey captions that explain keys ("ctrl or alt drag removes", the
  cheat sheet at the foot of the panel, the export path) are still
  there. They go in U2, with Help, Keyboard shortcuts to take them.
- The tool menu's radius and strength still use their own typed
  fields; its falloff row is the kit's.
- Typing in a field cannot be seen working under Xvfb, which passes no
  keys; the draft and the submit are tested through messages.
- An icon in a disabled button keeps its colour: an icon is drawn at a
  colour fixed when it is built, and cannot follow the button's state.
- Nothing moved between blocks, and nothing was taken out.

### U2: menus, a status bar, Preferences

- **Edit**: Undo and Redo with their keys (greyed when there is nothing to
  do), Invert the mask, Clear the mask, Preferences.
- **View**: Paint, Creases, Overhangs, Mask, Pictures in the bodies list,
  Frame stats, as ticks; Frame the body. Show paint and show creases left
  FILAMENT, and the Thumbnails tick left BODIES, for this menu. The
  overhangs tick stays in EXPORT as well, where its angle is. (Since
  piece 5 of issue 270 the tick and the angle are CHECK's, on Print's
  Export tab.)
- **Help**: Keyboard shortcuts first.
- **The status bar**, at the foot of the window (`app/cards.rs`): what the
  last action did, in red when it failed, and three readings: the voxel
  size, the triangles drawn, the bodies. The status line left the title
  bar and the export block, where it was shown twice at once. While a
  gesture waits for its clicks the bar says what to do instead: Measure's
  two points, the insert in hand, the stamp in hand. Those were captions
  beside the Measure button and under ADD and STROKE.
- **Preferences** (Edit menu): the pen, the SpaceMouse, the update check
  and the welcome screen on startup. PEN and SPACEMOUSE left the panel.
  No key: Ctrl and comma already hides the active body. (It held the
  printer and the slicer for a time, which are Print's since piece 5 of
  issue 270; what it holds now is in "Where everything is now" above.)
- **Keyboard shortcuts** (Help menu): every key and held modifier
  on one card, in two columns. The cheat sheet at the foot of the panel
  went, and so did every caption that said what a key or a modifier does.
- **Captions out**, the rest of them: what ctrl does, S and U, the
  pattern's, the export path, the workbench's two, FORM's, the stamp's,
  the plane's sides, a brush of nothing, the wash's, the fill's, the
  overhang's, Parting keys' key, the timeline's, the SpaceMouse
  settings' file path. Where one said something a user needs, it is the
  control's tooltip: Radius and Strength name S and U, Picture across the
  tip says what bright means, FORM's Apply says it works on the whole
  body less the mask, Parting keys says Cut with Alt, the timeline says
  click, drag and right click.

Tests: `the_cards_of_the_menus_open_hold_the_keys_and_close` (each card
takes its menu away, holds the keys, and goes on Escape and on Close),
`question_mark_is_the_shortcuts_card`, `every_letter_on_the_card_is_a_key`
(every letter the card names decodes to a key, chords with Ctrl held),
`the_devices_are_not_in_the_panel`.

On a screen: the four menus, each under its word; the shortcuts card,
which a click outside does not close; the Preferences card; the status
bar; the panel top to bottom with no caption left in it.

Not done in U2:

- The settings system of issue 74 (limits as settings) is not built.
  Preferences is where it will go.
- Help has no page for what the shortcuts card cannot say (issue 69).
- A menu is placed under its word by a measured step, not by where iced
  lays the word out.
- The scale bar's "at the middle of the view" stays: it says what the
  reading is of, not how to use it.

### U3: the context bar, one popup, the rail

- **The context bar** (`app/context.rs`), over the viewport: the tool's
  name, its radius, its strength (or a colour's opacity), its falloff (a
  profile's five shapes for a brush on the field, upstream's four curves
  for the mask and for a colour, nothing for a filament slot), and the
  mirror planes. The cut and the gizmo show their name and the mirror
  planes only. A number on the bar is the kit's number laid on one line:
  label, a short slider, the field. The row wraps when the window is
  narrower than it.
- **The tool menu** is built from the same functions: the same
  radius and strength numbers (each with a draft of its own since issue
  348), the same falloff choice. Its own typed fields, which moved
  the value on every keystroke that parsed, are gone; like every number
  now, the value moves on enter. Before this the menu offered four
  falloffs where the panel offered five shapes and a flat middle.
- **The rail** (`app/rail.rs`) replaced the strip of brushes: Brush (the
  palette's brush in hand; its icon is that brush's kind), Move and Paint
  (upstream's two that are not brushes of the palette), Mask, Transform,
  Cut. Each keeps a word under its icon, and for the three modes it is a
  state, as on the strip: "armed", "blur", "free". Brush, after Move or
  Paint, brings back the palette's brush that was in hand (whole, with
  its part, since issue 296).
- **Keys 1 to 8** pick the palette's first eight, which carry their
  number in a corner of their picture. The palette's Sculpt group starts
  with upstream's six in upstream's order, so 1 to 6 pick what they
  always picked.

**Where this is not what was decided.** The decision was that the keys
pick the library's first eight and that in Sculpt the order starts with
today's eight. Today's seventh and eighth were Move and Paint, and
neither is a brush of the palette: the palette holds brushes on the
field, with a picture of a stroke and a profile, and Move and Paint are
neither. So 7 and 8 picked Gather and Spread, and Move and Paint are
on the rail. (On 2026-11-26 Gather became Pinch, taking 5 where
upstream's Pinch stood, Spread became Widen at 7, and 8 is Scrape.) Making Move a brush of the palette is a change to the
brush model and was not made.

Tests: `each_rail_button_lights_itself_and_brush_comes_back` (every pair
of rail buttons, and a mode pressed twice lights the brush under it);
`the_falloff_offered_follows_the_tool`;
`the_digits_select_the_first_eight_of_the_library`;
`keys_one_to_six_are_draw_clay_smooth_inflate_pinch_and_flatten`;
`a_typed_radius_arrives_on_enter_and_still_clamps`, which replaces the
menu's own field test. A test of the studio typed a strength through the
menu's field and now sends what the field sends.

On a screen: the bar with Draw, with the mask and with Paint; the rail;
the numbered tiles; the tool menu with Paint. The bar wrapped the
mirror planes onto a second line at 1280 wide, and was tightened until
it did not.

Not done in U3:

- The palette cannot be reordered, so the keys cannot be re-pointed.
- The WORKBENCH is not on the bar (the design had it there).
- The panel's BRUSH block still has the radius and strength as well as
  the bar; the inspector of U4 decides what stays.
- While shift is held the rail's Brush button says "smooth", but the
  palette does not light Smooth as the strip did.

### U4: the workspaces

`app/workspace.rs`. The switcher is in the middle of the title bar
(Sculpt, Transform, Paint, Print; Ctrl and 1 to 4; Tab goes back to the
one before). The right-hand panel is the dock now, 276 wide where it was
258 (and since issue 377 as wide as its handle is dragged, 276 to 640:
`app/dock_width.rs`): two tabs, the workspace's library (named for what is in it:
Brushes, Parts, Paints, Export) and its Settings, and the bodies list
at its foot in every workspace.

| Workspace | Rail | Library | Settings |
|---|---|---|---|
| Sculpt | Brush, Move, Mask, Transform, Cut, Measure | The palette's Sculpt and Lines and stamps groups, and the user's own | BRUSH, STROKE, PATTERN, FORM, WORKBENCH, DETAIL |
| Transform | Place, Transform, Cut, Measure | The palette's Add group; a copy of a body; maps taken in | ADD (how what is in hand meets the surface), DETAIL |
| Paint | Paint, Mask, Measure | The paint: modes, touches, colour, the machine's filaments | BRUSH (size and edge), STROKE, FILAMENT |
| Print | Measure, Cut, Transform | Export: detail, overhangs, formats, textures, parting keys | DETAIL, FILAMENT |

(As U4 left it. The dock has had four tabs since piece 2 of issue 270:
see "Where everything is now" above.)

The bar follows the lit tool: a brush's size, weight and edge; for
Place, the soft join and how far the part is held off; for Measure, the
cut and the gizmo, the mirror planes alone.

A switch keeps the document as it was and each workspace as it was
left. On the way out, a workspace's lit tool, its tab, its open
sections and, for Transform, the part in hand are kept, and the part and
a measurement are put down so neither is armed under another
workspace's tools. On the way in, the workspace's tool is taken up
again: Brush and the palette's brush that was in hand, Place and the
part, Paint, or Measure, which is what Print opens with, so that a drag
in Print does not sculpt.

Since issue 296 (2026-12-10) the brush comes back whole, as it was left,
and not as the palette has it. Sculpt, Transform and
Print have one brush between them and Paint has its own. Sculpt keeps
its part in hand as Transform does, and the brush is back before the
tool is taken up over it. A part in hand is over the brush and does not
change it: put away, the brush under it comes back as it was. Revolve's
axis is put away on the way out of Transform (issues 296, 298 and 266).
How a part goes on (its blend, its lift, its ends, its sag and its turn)
is each of the two workspaces' own as well, since issue 332.

The keys 1 to 8 pick the open workspace's library: the Sculpt group's
first eight in Sculpt, the Add group's in Transform (numbered on their
tiles), the five touches in Paint, nothing in Print.

HISTORY and Reset sphere left the dock: undo and redo are the Edit menu
and their keys, and File, New is a fresh sphere. The palette's "At the
pointer" button went too, at the maintainer's word on 2026-11-25: it was
a second way to the `b` key.

Tests: `no_switch_changes_the_document` (a property: any run of
switches and Tabs keeps the camera, the mirror planes, the active body,
the body count, the undo history and the field at four points, and
lights only a tool the open workspace's rail has),
`a_workspace_is_found_as_it_was_left`,
`transform_holds_its_part_and_only_there`,
`the_number_keys_follow_the_workspace`, `ctrl_and_a_digit_is_a_workspace`,
`tab_goes_back_and_a_card_holds_it`. `the_falloff_offered_follows_the_tool`
covers Measure and Place.

On a screen: each workspace's rail, bar and library; Settings; the
switcher. The bar in Print first showed the paint brush's numbers, left
from Paint, and in Transform the brush's; it follows the lit tool now.

Not done in U4:

- The user's own brushes are shown in Sculpt only, adding ones too.
- The `b` palette at the pointer shows the open workspace's groups; in
  Paint and Print it shows Sculpt's.
- Each workspace's scroll position is not kept.
- Tab was not seen working on a screen; it is tested through the key
  message.

### U5: drawn curves, and paint under a sculpt stroke

- **The falloff, drawn** (`curve.rs`), in BRUSH's settings: a
  cross-section from rim to rim, the weight a stamp gives at each
  distance from its middle, worked out by `Profile::weight`, the
  function the brush itself uses. It follows the five shapes and the
  flat middle as they are changed. For the mask and for a colour it is
  upstream's curve. This is the second of issue 78's three asks; the
  first (a cross-section of a surface before and after a stamp, which is
  what tells Clay from Draw) and the third (a curve that can be edited)
  are not done.
- **The pressure curve, drawn**, in Preferences under the pen: pressure
  along, the strength a stroke is given up, by `tablet::shape`, the
  pen's own function. The first of issue 76's asks is a curve that can
  be drawn; this one can only be looked at, and it is still one curve
  for every brush.
- **A map's caption** in Transform's settings is the status bar's prompt
  now, like the shapes'.

Tests: `a_cross_section_is_the_same_either_side` (a property over the
five shapes and any flat middle: the drawing is symmetric, full in the
middle and nothing at the rims) and `a_pressure_curve_is_the_pens` (a
property: what is drawn at each pressure is what the pen gives).

**Paint under a sculpt stroke**, the question the maintainer left to be
found out (decision 5 above). Both kinds of paint are stored per voxel,
through the narrow band. A field brush, an insert and detail gain leave
the paint on its voxels; Move and Bulk carry it with the surface. So a
surface that moves less than about three voxels keeps its colour,
surface grown further out is bare, paint carved away stays buried and
shows again if the surface comes back to it, and undo restores paint
with the field. That is kept as it is, and issue 82 has the details,
the file and line of each, and what wants changing (new surface taking
the paint it grew from, buried paint not coming back).

Not done in U5, and so not done in this design:

- Transform's placement (issue 77): a height set during the drag, a
  preview, a lent mesh seated by its underside, the lift in millimetres.
  Seating by the underside needs a decision on which way is down for a
  body that is copied and turned.
- An editable falloff curve and a per-brush pressure curve (issues 78
  and 76), and the before-and-after cross-section of 78.
- A status bar warning when a stroke grows bare surface on a painted
  body (issue 82).
- The palette cannot be reordered; scroll positions are not kept per
  workspace; the `b` palette in Paint and Print shows Sculpt's groups.

## R1: four modes, each its own (2026-11-25)

The maintainer looked at U4 and changed the design: the modes are to be
separated more fully, with a palette each and shortcuts that change by
mode. Decided in conversation on 2026-11-25:

- **Sculpt, Transform, Paint, Print** (Ctrl and 1 to 4). Kitbash is
  Transform: the bodies, the hierarchy and the parts, and moving them.
- **P** brings up the open mode's palette at the pointer: Sculpt's
  brushes, Transform's parts, Paint's touches; Print has none. It was
  `b` for the one palette there was.
- **Shapes split by result**: a shape added in Sculpt is joined into the
  body (since 2026-11-28 placed first, and joined when done: see
  `app/placed.rs`) and is a brush of Sculpt's palette (its group is "Add,
  baked in");
  the same shape in Transform is a part, a body of its own. The mode
  says which, whichever way it was chosen, and the Baked in / Its own
  body toggle is gone.
- **The cut splits**: the Line cut in Sculpt cuts material away, and
  never parts; in Print it parts the body in two, Alt or not, with keys
  where the cut is wide enough for one.
  The Ring cut, where the Cut tool opens, does the same in both: the body
  in two at the ring, split or parted with pegs. (Since piece 3c of issue
  270 Sculpt's cut only carves, Print cuts nothing, and the ring and the
  parting line are Transform's Part: see "Part" below.)
- **The bodies list always shows**, at the foot of every mode's dock,
  with no fold, so which part a stroke, a coat, a move or a cut goes to
  is chosen in any mode. Adding, deleting, duplicating, merging and
  splitting bodies are Transform's. (Since 2026-12-11 BODIES folds to its
  heading, with its view buttons on it: see "Everything folds" below.
  Since piece 2 of issue 270 those verbs are STRUCTURE's, on the Model
  tab of Transform and Print: see "The tabs" below.)
- **Move stays on Sculpt's rail. Paint has no Paint button**: painting
  is what Paint does when neither the mask nor a measurement is up.
- **Keys by mode**: M masks in Sculpt and Paint; C cuts in Sculpt and
  parts in Print; W is Transform's gizmo; Ctrl G groups in Transform. A
  key that means nothing in the open mode does nothing. (Since piece 3c
  of issue 270 C carves in Sculpt, takes up Part in Transform, and does
  nothing in Paint or Print.)

| Mode | Rail | Palette and library (the Pick tab) | Tool tab |
|---|---|---|---|
| Sculpt | Brush, Move, Mask, Cut, Measure | Sculpt, Lines and stamps, Add (baked in), the user's own | BRUSH, STROKE, SYMMETRY, PATTERN; with a shape in hand, ADD |
| Transform | Gizmo, Place, Part (since piece 3c of issue 270), Measure | Parts: the Add group, a copy of a body, maps taken in, and the user's own that add (since 2026-12-10, issue 267) | ADD, REVOLVE |
| Paint | Mask, Measure | The rack in hand, then the paint: modes, touches, colour, opacity, *Coat the body* | BRUSH, STROKE, SYMMETRY |
| Print | Measure (Cut, Measure until piece 3c of issue 270) | Export, FILAMENT (parting keys and the fit test moved to Transform's PARTING KEY in piece 3c) | none |

In every mode SOFT JOINS stands first on the Model tab (Layers in Paint)
while a combining folder's chip has asked for it (`app/booleans.rs`).
The table was put right against `Hani::inspector` on 2026-12-10 (issue
269, item 11), and against `Hani::tool_tab` for piece 2 of issue 270,
and is the record of then: the tabs as they are now are in "Where
everything is now" above.

Transform opens on the gizmo, and Place takes up the part last in hand
(a ball the first time). A part taken up from the palette or by a key
puts the gizmo down so the drag sets it down; the gizmo puts the part
down and Place takes the same one up again. In Transform and Print a
drag never strokes the field: when their tool puts itself down (a cut is
one shot, the gizmo can be refused) the mode's first tool is taken up,
or measuring. Since 2026-12-05 Paint is held the same way, to the paint
brush (below, "The picture in hand is a workspace's own").

Tests: `transform_holds_its_part_and_only_there`,
`the_mode_says_baked_in_or_its_own_body`, `keys_and_the_cut_follow_the_mode`,
and the property `no_switch_changes_the_document` now holds the lit tool
to the mode's tools. The three parting tests run in Print. The palette
test presses P. A kept brush that adds, taken up in Sculpt, is baked in
whatever it was kept as, and its test says so.

Not done in R1: the paint rack (to be designed); dragging rows of the
bodies list is not limited to Transform, only its verb row is.

**The picture in hand is a workspace's own, and Stamp is not Paint's**
(2026-12-05, issues 275 and 265; `app/picture_in_hand.rs`). The picture
a brush presses as a stamp or lays across its tip, its name, and whether
it is across the tip are held once for the brushes that shape the model
(Sculpt, Transform and Print) and once for Paint's, each starting with
the rivet and not across the tip. A change of workspace changes
neither: what is in hand is kept before the rail takes its tool up, and
after it has, changed over where the workspace opened has the other
kind of brush and put back where it has the same, so that a picture
picked and a tip turned on in Sculpt are found there after a visit to
Paint by whichever workspaces the way back goes. Stamp is the shaping
brushes': Paint's STROKE does not offer it, a message for it there is
passed over, and no drag in Paint is a stamp. **Paint is held to its
tools** (painting, the mask, measuring) as Transform and Print are to
theirs: the mask put down in Paint left Sculpt's brush in hand there,
and a drag sculpted. Shift over the paint brush still smooths, as over
any brush. Lazy, size from pressure and the falloff are the one setting
in every workspace, as they were. None of it is kept in a file. Not
done: the brush itself comes back as the palette's brush last lit, and
Sculpt is not held to its tools (issues 275 and 265); both were mended on
2026-12-10 (issues 296, 298 and 266).

## R2: the keys 1 to 8 are the user's (2026-11-25)

`app/keys.rs`. Right click a tile of Sculpt's or Transform's palette and
a row comes up over it: "Put Clay strips on a key", the keys 1 to 8 (the
one it is on lit) and a way out. Press a key and the brush is on it, in
that mode only; the tile shows the number. A brush is on one key at
most: one already on a key and put on another swaps with the brush that
was there; one on no key takes the key from the one there, which stays
on the palette. A key nobody has set picks the palette's own place, so
nothing changes until someone sets one.

A key names its brush rather than its place, so a brush added before it
on the palette does not move a key. The keys are kept in `keys.conf` in
the settings directory, a line a key: `sculpt.2 = Clay strips`. A line
that cannot be read is left out and its key is the palette's.

Tests: `unset_keys_are_the_palettes_places`; the property
`a_brush_is_on_one_key_and_the_keys_keep` (any run of puts leaves each
brush on one key at most and the last put on each key, and the file
reads back as written); `a_bad_line_is_left_out`; and through the
application `a_brush_put_on_a_key_is_picked_by_it` (the key picks it,
two keyed brushes swap, Transform's keys are its own).

On a screen: the row over the palette on a right click, a brush put on
2, its badge and the status line, and `keys.conf` as written.

Not done: Paint's keys are its five touches and cannot be set; a brush
of the user's renamed or forgotten leaves its key to the palette's
place.

## R3: Explode and show only the active body (2026-11-26)

Asked for by the maintainer: *"the three d hierarchy needs a "explode"
button which seperates all the parts temporarily to make it easier to pick
on ( unexplode on pick ) and a quick button to hide / show all parts but
the current active one."*

`app/explode.rs`, and `hani_gpu::spread`. Two buttons over the bodies
list, in every mode, each lit while on.

**Explode** draws every drawn body apart. The largest, by the volume of
its box, stays where it is; every other is moved along the line from the
largest's middle through its own, to twice its distance or to where the
two boxes' half-widths and a gap clear each other, whichever is further.
A part centred on the largest has no line of its own and is sent across
the view as it was when the button was pressed, each such part a
different way round, so none hides behind the largest. Nothing moves but
the picture: each body's offset is a per-instance vertex attribute the
sculpt shader adds to where it draws the vertex, read from a small buffer
by the instance number the body's draws are issued with (entry 0 is zero,
and is what a body not apart and every thumbnail use). The frustum test
shifts the brick's box by the same offset. The pick marches each body
with the ray moved back by its offset, so what is pressed is what is
drawn. A left press on a part chooses it and brings everything back; a
press on nothing does nothing; escape and the button bring them back too.
While apart there is no brush ring and no gizmo (both would be drawn
where the body is, not where it is drawn); a move in hand when the button
is pressed is kept, as choosing another tool keeps it, and the gizmo
comes back on whatever is picked.

**Show only the active body** is solo on the active body, from the
header rather than the row: pressed again, or escape, everything is
shown as it was.

Tests: `a_spread_body_is_drawn_moved_by_its_offset` (offscreen: another
body's offset moves nothing, this body's moves its picture across the
screen, and none puts it back exactly);
`explode_draws_the_parts_apart_and_moves_no_field` (the largest stays,
the other is clear of it along the line between them, no undo entry);
`a_press_on_a_part_apart_selects_it_and_brings_them_back` (and carves
nothing); `a_part_inside_the_anchor_is_sent_across_the_view_and_clear_of_it`;
`the_gizmo_goes_while_apart_and_comes_back_on_the_part_picked`;
`one_body_does_not_explode`; `solo_active_shows_the_active_body_alone`.

On a screen: a ball, a cube and a cylinder side by side in Transform,
opened out along the row; the gizmo gone while apart; a click on the cube
where it was drawn chose it, brought the three back and put the gizmo on
the cube. Show only the active body drew the cube alone, SOLO in the
header, and again drew all three.

Each body's box is measured from its bricks when Explode is pressed, not
read from the document's cache: the cache only grows, and a piece just
split off a ball kept the whole ball's box, was taken for the largest part,
and pushed the ball away (seen on the screen;
`explode_after_a_split_moves_the_piece_and_not_the_body`).

Apart, the view is framed to hold every part, facing the way it faced and
only ever moving out, and together again it is put back as it was
(`apart_every_part_is_in_view_and_the_view_comes_back`): a model the view
held whole had opened past its edges.

Not done: a part's offset is worked out from its box, so two parts on
the same side of the largest at the same distance can still overlap each
other; folders are not exploded as a group.

### Travelling, and the others see-through (2026-11-26)

Asked for by the maintainer: *"Animate the explode, when clicking on a part
in explode view that unexplodes the view and selects that part. Add a
button next to hide all other parts to make them translucent and
unselectable instead. And when its on, selecting a part in the hierarchy
then makes that part active and all others translucent."* A click on a
part already chose it and brought the parts back; what was missing was
the travel.

**The parts travel** apart and back over 320 ms, eased, and the view with
them between where it was and the view framing them apart (both chosen
on a screen, not measured). The layout is worked out whole and drawn
scaled by how far the travel has got, so the pick, which marches each
body moved back by its drawn offset, still hits what is drawn. On the
way back nothing is where it ends up, so a press then is taken and does
nothing; the gizmo comes back once they are together. Pressed again on
the way back, they turn round where they are, the same way.

**The others see-through** is a third button. Every body but the active
one is screened by the ring cut's 4x4 dither, 70 per cent of its pixels
discarded (chosen on a screen), so what is behind shows with no sorting
and the depth buffer still right; the share rides in the fourth float of
the body's entry in the Explode buffer, which was padding. The pick
leaves those bodies out (`Hani::pick_mask`), so they cannot be chosen,
hovered or carved through the viewport, and a ray passes through them to
what is behind. Choosing another row makes that one solid and the rest
see-through, since the rule is "all but the active one". Solo hides what
this shows through, so turning either on turns the other off; escape
leaves it.

Tests: `the_parts_travel_apart_and_a_press_on_the_way_back_does_nothing`
(the bead part of the way out, further, then all the way, and a press on it
on the way back selects nothing);
`the_others_see_through_cannot_be_picked_and_follow_the_active_body`
(screened and not picked, following the row, one or the other with
solo, escape); offscreen in `hani-gpu`, a body three quarters screened
draws 0.25 of its pixels within 0.05 (llvmpipe). The tests above settle
the travel before they look.

On a screen, under Xvfb: a ball added on the starting body in Transform;
see-through on drew the ball as glass over the solid body; choosing the
ball's row made it solid and the body glass; Explode moved the ball out
and pulled the view back, and pressed again brought it in over a run of
frames. Llvmpipe draws a frame in about a fifth of a second, so the
travel took longer there than it says.

## The tool menu is Space's, at the pointer (2026-11-30, issue 240)

Said by the maintainer: "Right clicking brings up menu, icons inside don't
respond to ui scale size. popup window always appears towards top of
screen, not under mouse pointer. Lets swap right click for context menu and
use space bar like zbrush does to bring it up."

- **Space** brings the tool's card up at the pointer, over the 3D view;
  Space again, Escape or a press elsewhere puts it away. A right click opens
  nothing: a right drag still turns the view, and a right click on the
  navigation cube opens the cube's own menu, and a right click on a palette
  tile still offers the keys to put it on. Space is inert with the pointer
  off the view, under a card that is asking something, with any modifier held
  (Shift, Ctrl, Alt or the logo key, on every platform), while a stroke, a
  drag, a size or a cut is under way, on a repeat of a held key (a held Space
  would otherwise open and shut it), and in a text field, which takes it as
  a space (the field
  captures the key and a captured key never reaches the application's key
  handler). The key is not kept in a file: `keys.conf` is which brush each
  number picks and the other keys are fixed, so there is no setting to give a
  control to. A button of the pen can be set to *The tool's menu*
  (Preferences, PEN), which opens it at the pen.
- **Where it came up.** The card was kept inside the view by a guess of its
  height, 660, sized for the mask's block: `top = y.min((height - 660).max(0))`.
  A view is about 620 high in a 1024 by 768 window, so the sum is negative,
  `.max(0)` makes it 0, and the card's top was the view's top at every
  pointer; its x was the pointer's. The height of a card is not known until
  it is laid out, so `app/at_pointer.rs` is a widget that lays its content
  out and then places it by the size it came out at (`corner`): the corner at
  the pointer, turned about the pointer at the right and the bottom edge. A
  property test holds that for any pointer, window and card that fit, the
  card is inside the window and touches the pointer. The cube's card had the
  same sum with 250 and uses the widget too.
- **Why its icons were small.** The six pattern buttons were a drawing in a
  button with iced's own padding (10 each side), in a row of 186 with five
  gaps of 4: (186 - 20) / 6, about 27.7 wide
  each, leaving about 7.7 for a drawing of 14. See
  `ui::icon_button`. The falloff's *Smooth* ran past its button for another
  reason: the card was 210 wide, the falloff choice is laid for 236 on the
  bar, and the card is now that and its padding.
- **A card taller than the view scrolls.** The mask's card is about 660
  high, a view 620, and at interface size 2 in a 1024-wide window the view is
  about 140 logical pixels wide. A column laid out in a bounded height squeezes
  its last children until they cannot be pressed, so the card's content is in
  a scroll pane held to the view's height and width (`at_pointer::card`), and
  every control is reachable and none is crushed. A press on the card keeps
  it up; a press in the view outside it puts it away and does nothing else; a
  press on the dock or the bars is not the view's and leaves it up.

## One component for an icon in a button (2026-11-30, issue 240)

Asked for by the maintainer: "Since we keep having icon buttons with icon
scaling issues we likely need our own components that will listen to our
prefs or investigate what ice does."

**What iced does.** It multiplies the whole interface by one factor
(`Hani::interface_scale`, over the system's), so a size in logical pixels
follows the interface's size with nothing to do. Text and `canvas` drawings,
which is every icon, are laid out and drawn at the scaled size and are sharp
at any of them. An `image` made from pixels of our own is sized in logical
pixels and so follows, but its texture is made once at a fixed pixel count
and iced stretches it, so each is made at the pixels the screen has and again
when the factor changes ("The pixels a picture is made at", below). The
viewport's bounds and pointer are in logical pixels. The head of `ui.rs` says
it at length.

**So the component does not apply the factor.** An icon in the wrong size
was never a size asked for in the wrong unit; it was a drawing given too
little room, by a button that kept iced's own padding (10 each side) in a
width the layout chose. Three times: the hierarchy's buttons, the
Preferences preview, this card. `ui::icon_button` is where an icon goes into
a button, with the drawing's size by name (`Drawing`), the shape (a square, a
row's share, as wide as it is given, the drawing and a padding, with a word
beside or under), the look, the ink, the hit area and the tip, none of which
a site can get wrong; `ui::picture_button` is the same for a picture. The
factor reaches it only for the preview of another size, and then every
measure takes it (`what_an_icon_button_asks_for_follows_the_factor_in_every_shape`).
`no_icon_is_drawn_outside_the_component` reads the source and fails an
`icon::icon(` anywhere but `ui.rs` and `icon.rs`, and a `button(` of an
image, a canvas or an svg; what it cannot see is in its comment.

**The pixels a picture is made at.** iced multiplies the interface's factor
by the system's, so a picture made at the interface's alone is soft wherever
the system's is not 1. `Hani::picture_pixels(logical)` is the product (the
system's is asked of the window when the monitor is, `window::scale_factor`,
and heard again when the window is rescaled, `window::Event::Rescaled`; 1
until then), and the pictures kept (`app/paint_preview.rs`) are let go when
it changes, so choosing a size over and over does not keep a set of every
paint for each: the 104 KB a paint a size, up to 23 sizes, was arithmetic of
a slider dragged and applied step by step. The palette's tiles, the insert
brushes' models and the paint designer's picture were left at one size until
issue 258: a tile keeps the slab its brush was run on and only looks at it
again (`app/swatch.rs` has the measures), a model keeps the one picture at the
size last asked for, and the designer keeps its last picture alone. A window
moved to a screen of another density is heard by `Rescaled`; nothing else was
done for it.

**What a test holds, and what it does not.**
`what_an_icon_button_asks_for_follows_the_factor_in_every_shape` holds
`IconButton::measures` (the drawing, the side, the padding, the word's size
and the gap, for every shape), which the button is built from; it does not
lay the built button out, which needs iced's real renderer. The builder can be
called in any order and names a contradictory pair
(`the_builder_is_the_same_in_any_order_and_names_a_contradiction`). The scans
read the whole of every file but the bodies of test modules, with comments
stripped in the same pass that knows strings and characters (a `//` in
`"https://.."` is not a comment, a `}` in a comment is not a bracket), a test
module being any `mod` after a `#[cfg(..)]` that holds `test`, whatever its
visibility and other attributes (they stopped at the first `#[cfg(test)]\nmod
` before, which in `app.rs` is `mod paint_charts;` at line 65: about 4,000
lines of it were read by neither scan), and a test holds that for every
file there is no `#[test]` in what is read;
catch `Button::new`, and a picture, a canvas, an svg or an icon anywhere in a
button's content; they read 129 files and see 145 buttons, and found nothing
untipped in what had not been read. An import under another name is not
caught.

**The audit** (every place an icon or a small picture is put in a button, by
what road it asks for its size, and whether it follows the interface's):

| Where | What | Asked for | Road | Follows |
|---|---|---|---|---|
| panel: title bar | minimise, maximise, close | 14 | `icon_button`, chrome, fitted | yes |
| panel: stats, bug report | info, bug | 14 | `icon_button`, chrome, fitted | yes |
| panel: bodies verbs | add, delete, duplicate, merge, split | 11 | `icon_button`, inline, fitted | yes |
| panel: a body's rows | fold, delete a folder, solo, eye | 11 | `icon_button`, inline, quiet | yes |
| panel: leave solo | close | 11 | `icon_button`, inline, quiet | yes |
| panel: pattern panel | six patterns with a word | 14 | `icon_button`, chrome, label | yes |
| panel: the tool card | six patterns | 14 | `icon_button`, across | yes |
| explode: hierarchy view buttons | explode, solo, see-through | 14 | `icon_button`, square | yes |
| ui_scale: Preferences preview | the same three, scaled | 14 times the preview's factor | `icon_button`, scale | yes |
| rail | the tools, with a word under | 18 | `icon_button`, tool, caption | yes |
| layers | eye; new, duplicate, merge down, delete | 11 | `icon_button`, inline | yes |
| rack | new, duplicate, delete a rack; remove, put on | 11 | `icon_button`, inline | yes |
| booleans | the soft joins chip | 11 | `icon_button`, inline, quiet | yes |
| studio | leave the keys | 11 | `icon_button`, inline, quiet | yes |
| rack: a swatch of a paint | 22 square picture | 22 | `picture_button`, made at `Hani::picture_pixels` (22 times the interface's factor times the system's) | yes, and sharp |
| studio: palette tiles | a picture of a stroke and a name | width of a third of the dock by 24 | `image` inside a tile, not an icon button, made at `picture_pixels(24)` high | yes, and sharp |
| insert brushes: models | a picture of a model | 52 by 40 | `image` inside a tile, made at `picture_pixels` of each | yes, and sharp |
| painting: the colour in hand, "New paint from this colour" | a patch of colour, or on a Varnish layer a picture of the finish | 28 by 18 | `swatch_button` / `picture_button`, the picture made at `picture_pixels(18)` | yes, and sharp |
| rack: the chosen paint's picture in its editor row (not in a button) | a picture | 22 square | `image`, made at `picture_pixels(22)` | yes, and sharp |
| designer: the paint's picture (not in a button) | a picture | 160 square | `image`, made at `picture_pixels(160)` | yes, and sharp |
| headings, disclosure (`ui.rs`) | a caret beside a title | 11 | `icon::icon` in `ui.rs` | yes |
| curve, revolve, measure, snip | canvases, none in a button | logical | `canvas` | yes |

## Everything folds (2026-12-11, issue 270, piece 1)

`app/folds.rs`. The first rule of the proposal on issue 270: every block
of the dock is a panel with a heading that folds, drawn by
`Hani::section_with` as the Inspector's sections were, and each workspace
remembers which are open. No control changed its tab or its panel, and
each is in the order it was, but for BODIES' three view buttons, which
were above the list and are on its heading. Some headings are new or
changed; the later pieces of the issue move and rename more:

- RACK, PAINT IN HAND, FILES and WITH THE PAINT had no heading.
- Sculpt's group *Add, baked in* is ADD BAKED IN, and Transform's *Add*
  is SHAPES AND CABLES.
- *A displacement map*, a label over the maps, is DISPLACEMENT MAPS.
- *Sculpt*, *Lines and stamps*, *Yours*, *A copy of a body* and *Parting
  keys* were small labels and are headings in capitals.
- LAYERS and SOFT JOINS were headings that did not fold, and COATS had a
  fold of its own.

| Workspace | Library | Inspector |
|---|---|---|
| Sculpt | *+ Add a brush*, SCULPT, LINES AND STAMPS, ADD BAKED IN, YOURS, *Forget this brush* | LIGHTING, BRUSH, STROKE, SYMMETRY, PATTERN, FORM, EXTRACT, WORKBENCH, REFERENCES, DETAIL |
| Transform | *+ Add a brush*, SHAPES AND CABLES, YOURS, *Forget this brush*, A COPY OF A BODY, DISPLACEMENT MAPS | LIGHTING, ADD, DEFORM, REVOLVE, REFERENCES, DETAIL |
| Paint | RACK, PAINT IN HAND | LIGHTING, LAYERS, COATS, BRUSH, STROKE, SYMMETRY |
| Print | FILES, WITH THE PAINT, PARTING KEYS | LIGHTING, DETAIL, FILAMENT |

(As piece 1 left it. Piece 2 put four tabs in place of these two: see
"The tabs" below.)

SOFT JOINS stands first in the Inspector while a folder's chip has asked
for it, and BODIES is under both tabs in every workspace. YOURS is drawn
while there is a brush of the user's to put in it (in Transform, one that
adds), and A COPY OF A BODY while the document has a body. The two in
italics are controls no panel holds yet; MANAGE takes them in a later
piece. The palette at the pointer does not fold, and its groups keep
their old names there ("Add" where the dock says SHAPES AND CABLES).

- **What starts open.** Everything that was drawn open before is open
  the first time; FORM, EXTRACT, REFERENCES, DETAIL, FILAMENT and LIGHTING
  start shut as they did; COATS, which had its own fold, starts shut.
- **Each workspace its own.** `Hani::expanded`, a flag a section, is
  saved into the workspace left and the one entered is read back
  (`workspace::Memory`). DETAIL shut in Sculpt is open in Transform if it
  was left so there. It is held for the session and **not kept in a
  file**: a new start has every workspace as above.
- **A shut panel hides only what the dock draws.** What it holds is still
  in hand, still answers its key (1 to 8 pick from a shut SCULPT), and is
  still on the palette at the pointer, the Space card and the bar, none of
  which fold. BODIES shut is its heading with the SOLO badge and the view
  buttons (Explode, Solo, See-through) on it, so they are at hand shut.
- **One rule opens a shut panel from elsewhere: an action whose point is
  to put a row in front of you opens the panel that holds it, in the open
  workspace.** That is a row added: a body or a folder (BODIES, by a
  verb, a part set down, a split or a group), a layer (LAYERS), a brush of yours
  kept or taken in (YOURS), a map taken in (DISPLACEMENT MAPS), a paint
  put on the rack (RACK); and the folder chip, which asks for SOFT JOINS
  and opens it shut. Choosing a row opens nothing: every press on the
  model chooses a body, and BODIES would never stay shut. The rule is
  counted, not wired into each control: the rows of those five lists are
  counted before a message and after it (`Hani::rows`), and a list that
  grew, the same list (the same body's layers, the same rack), opens its
  panel. The frame and the pointer's moves are not counted. A brush kept
  under the name of one that came with the application goes into that
  one's group and opens nothing. A shape set down in Sculpt is placed, a
  folder round the body with the shape in it until it is joined
  (`app/placed.rs`): those rows are left out of the count, or every press
  with such a brush would open BODIES. A document put in place of another
  (a new sculpt, a file opened or recovered, an import, the workbench up
  or put away) opens and shuts nothing: what it holds was not added, and
  its ids start again, so its rows cannot be set against the last one's
  (`Hani::documents`). An undo or a redo opens and shuts nothing, whatever
  rows it puts back or takes away, by any road: the Edit menu, Ctrl Z and
  Ctrl Shift Z, a pen's button or the SpaceMouse's (issue 343; the
  maintainer, 2026-12-11: *"Undo/redo shouldn't trigger trigger
  shutter/open."*). A message that steps the history is left out of the
  count whole (`Hani::history_steps`), so a key handed on to the undo is
  left out as the menu's entry is. The five panels above open, then, on
  a message of the user's own that adds a row to them, and on a press on
  the heading.
- **The joins chip does more than it did.** Pressed, it opens SOFT JOINS
  if it was shut, and counts the joins as in view only while that panel
  is open: the chip's point is to put the joins in front of you. It is the
  one control that changed what it does.
- **Where the rack's find is.** The one search in the dock, the rack's
  index of paints, is inside RACK, so what it finds is under the field it
  was typed in. The proposal's FIND PAINTS panel is a later piece.

Not like the proposal yet, and left to its later pieces: MANAGE is not a
panel; there is no A REVOLVED PROFILE (the revolve is REVOLVE, in the
Inspector); FIND PAINTS is inside RACK; PAINT IN HAND is still on Paint's
Library; CHECK, SLICER AND PRINTER and FILAMENTS are not Print's Library
panels (the overhang check is in FILES, beside the formats, and FILAMENT
is in the Inspector); SOFT JOINS folds, which the proposal does not name.
Piece 2 has since put REVOLVE on the Tool tab and FILAMENT last on
Print's Export tab; piece 3b made REVOLVE A REVOLVED PROFILE, on
Transform's Pick tab; piece 4 put PAINT IN HAND on Paint's Tool tab; and
piece 5 put CHECK, with the overhangs out of FILES, and SLICER AND
PRINTER on Print's Export tab, and named FILAMENT FILAMENTS.

The three sections that were never drawn, BRUSHES, HISTORY and EXPORT,
are gone with their titles and tips.

Tests, in `app/folds/tests.rs`: `every_block_of_the_dock_folds_in_every_workspace_and_tab`
walks the eight tabs, with a body cut from another and a brush of the
user's kept, and holds each to its list of panels in order, each as it
starts, with no loose control but the two named, and every section drawn
somewhere; the property `each_workspace_keeps_its_own_open_panels` presses
headings drawn on whatever tab of whatever workspace and holds what every
workspace draws to a model of each workspace's own; `a_shut_panel_draws_its_heading_alone`
holds that a shut panel does not build what it holds; and one test a list
for the rule above, with choosing a body and a key on a shut SCULPT;
`choosing_a_longer_list_opens_nothing`, `a_shape_set_down_opens_bodies_in_transform_and_not_in_sculpt`
and `a_document_put_in_place_of_another_opens_and_shuts_nothing` for
what it leaves out.

## The tabs: Scene and Model (2026-12-11, issue 270, piece 2)

`app/workspace.rs` (`Hani::dock`, `dock_blocks`, `tool_tab`),
`app/model_tab.rs`, `app/scene_tab.rs`, `app/facing.rs`. The dock has
four tabs where it had two, Library and Inspector (named Settings on
screen). Print has three. BODIES is under every tab, with its view
buttons on its heading.

| Workspace | Pick | Tool | Model | Scene |
|---|---|---|---|---|
| Sculpt | **Brushes**: *+ Add a brush*, SCULPT, LINES AND STAMPS, ADD BAKED IN, YOURS, *Forget this brush* | BRUSH, STROKE, SYMMETRY, PATTERN; with a shape in hand, ADD | COMBINE, RESHAPE, HOLLOW AND EXTRACT, RESOLUTION, SIZE AND FACING, WORKBENCH | LIGHTING, UNPAINTED MATERIAL, REFERENCES, DISPLAY |
| Transform | **Parts**: *+ Add a brush*, SHAPES AND CABLES, YOURS, *Forget this brush*, A COPY OF A BODY, DISPLACEMENT MAPS | ADD, REVOLVE | STRUCTURE, COMBINE, RESHAPE, HOLLOW AND EXTRACT, RESOLUTION, SIZE AND FACING | the same |
| Paint | **Paints**: RACK, PAINT IN HAND | BRUSH, STROKE, SYMMETRY | **Layers**: LAYERS, COATS | the same |
| Print | **Export**: FILES, WITH THE PAINT, PARTING KEYS, FILAMENT | none | STRUCTURE, COMBINE, HOLLOW AND EXTRACT, RESOLUTION, SIZE AND FACING | the same |

(As piece 2 left it. Piece 3a split BRUSH and moved WORKBENCH to the
Tool tab: see "The Tool tab in Sculpt and Paint" below. Piece 3c moved
PARTING KEYS to Transform's Tool tab as PARTING KEY: see "Part" below.
Piece 4 moved PAINT IN HAND to Paint's Tool tab with TOUCH, and made
Paint's Layers tab LAYERS, FILM, COATS, VARNISH: see "Paint's tabs"
below. Piece 5 put CHECK and SLICER AND PRINTER on Print's Export tab,
before FILAMENT, which it named FILAMENTS: see "Print and Preferences"
below.)

SOFT JOINS stands first on the Model tab (Layers in Paint) while a
folder's chip has asked for it.

What moved where. Every control is in one place; the tests below walk
every tab of every workspace and hold each to its list.

| Was | Is |
|---|---|
| BODIES' foot: add a body (with its menu of shapes), delete, duplicate, merge down, split; Transform only | STRUCTURE, Model tab, Transform and Print |
| No button: group (Ctrl G), ungroup (Ctrl Shift G), show every body (Ctrl Alt ,) | STRUCTURE: *Group*, *Ungroup*, *Show all*, each sending its key's message |
| BODIES' foot: **+**, **−**, **∩** with the body below; Transform only | COMBINE, Model tab, Sculpt, Transform and Print |
| FORM: bulk and detail gain (Sculpt) | RESHAPE, Model tab, Sculpt and Transform |
| DEFORM (Transform) | RESHAPE, under *Deform*, Sculpt and Transform |
| FORM: *Shell* (Sculpt) | HOLLOW AND EXTRACT, Model tab, Sculpt, Transform and Print |
| EXTRACT (Sculpt) | HOLLOW AND EXTRACT, under *Extract* |
| DETAIL: the voxel, finer and coarser (Sculpt, Transform, Print) | RESOLUTION, Model tab, the same three |
| DETAIL: *Print size* and its advice (Sculpt, Transform, Print) | SIZE AND FACING, Model tab, the same three |
| The facing: only the cube's right click | SIZE AND FACING: *Face*, *to*, *Turn* (new); the cube keeps its right click |
| WORKBENCH, Inspector (Sculpt) | WORKBENCH, Model tab (Sculpt) |
| LIGHTING: presets, lights, sky and ground, *Reset* | LIGHTING, Scene tab, every workspace |
| LIGHTING: the unpainted material and its colours | UNPAINTED MATERIAL, Scene tab, every workspace (with a *Reset* of its own since issue 345, and LIGHTING's no longer reaching it) |
| REFERENCES, Inspector (Sculpt, Transform) | REFERENCES, Scene tab, every workspace |
| View menu: Paint, Creases, Overhangs, Mask, Pictures in the bodies list, Frame stats | DISPLAY, Scene tab; the menu keeps them |
| FILAMENT, Print's Inspector | Print's Export tab, last (FILAMENTS since piece 5) |
| BRUSH, STROKE, SYMMETRY, PATTERN, ADD, REVOLVE, Inspector | Tool tab, in the same workspaces |
| LAYERS, COATS, Paint's Inspector | Paint's Layers tab |

- **Left out where they would not do what they do elsewhere.** STRUCTURE
  is not in Sculpt: *Add a body* arms the gizmo and lights the Transform
  tool when the tool in hand is Sculpt's (`PrimitiveAdded`), and Sculpt's
  rail has no Transform. RESHAPE is not in Print, where neither FORM nor
  DEFORM was. WORKBENCH is in Sculpt alone, as it was: it tries the brush
  in hand. Paint has its Layers tab in place of Model, so none of the
  seven is in Paint. The keys Ctrl G and Ctrl Shift G stay Transform's
  (`Workspace::allows`); the buttons work in Print. (Issue 345 put
  STRUCTURE in Sculpt too, shut, and a body added there keeps the tool in
  hand.)
- **WORKBENCH belongs on the Tool tab**, beside the brush it tries; it is
  left on Model, last, as the brief says, for a later piece to move.
  (Piece 3a moved it.)
- **What starts open.** STRUCTURE and COMBINE are open in Transform, where
  they were drawn open under the list, and shut in Sculpt and Print. SIZE
  AND FACING is open in Print and shut elsewhere. A panel made from one
  that started shut starts shut: RESHAPE (FORM), HOLLOW AND EXTRACT (FORM,
  EXTRACT), RESOLUTION (DETAIL). UNPAINTED MATERIAL and DISPLAY start
  shut. `PanelSection::open_by_default` takes the workspace.
- **The tab is each workspace's.** Each starts on its Pick tab and goes
  back to the tab it was left on (`workspace::Memory::tab`), for the
  session, not kept in a file. A tab a workspace has not got is refused:
  `WorkspaceMessage::TabChosen(Tool)` in Print changes nothing.
- **What takes the user to a tab**, all of it: the joins chip, to the
  Model tab (Layers in Paint); View > Lighting, to the Scene tab; and a
  press on a tab. A row added opens the panel that holds it and leaves the
  tab as it was, so a body added in Transform opens BODIES, under every
  tab, and a layer added opens LAYERS on Paint's Layers tab whether it is
  forward or not.
- **The facing** (`app/facing.rs`): *Face* chooses a face of the model by
  the cube's names, *to* where it is to look, and *Turn*, greyed while
  the two are the same, does what the cube's card does for that face
  (`Hani::orient`): the same turn, the undo history cleared, turning back
  the undo. The two choices are held for the session and **not kept in a
  file**, and start Top to Top so that *Turn* starts greyed. A choice
  once turned is spent: *Turn* is greyed again until either list changes,
  as the cube's card is gone once a face is chosen on it.
- **DISPLAY** has the View menu's switches but *Lighting*, which opens
  LIGHTING on the tab beside it.
- **The four tabs fit the dock.** Arithmetic, with the advances of Inter
  Regular at 11 px read from the font's `hmtx` table (no kerning, which
  only narrows): Brushes 42.4, Parts 26.7, Paints 31.8, Export 33.7, Tool
  23.0, Model 32.3, Layers 34.9, Scene 32.7. A tab is its label and 6 + 6
  of padding, with 4 between tabs. The dock is 276 wide less 16 + 16 of
  padding, 244 inside. Sculpt's row is 42.4 + 23.0 + 32.3 + 32.7 + 4 × 12
  + 3 × 4 = 190.4; Paint's 182.4; Transform's 174.7; Print's 142.7. The
  widest leaves 53.6 to spare.

Not done, and left to the later pieces of issue 270: MANAGE and FIND
PAINTS are not panels; ADD and EFFECT keep their names; the dock's tabs
and open panels are not kept in a file.

Tests: `every_block_of_the_dock_folds_in_every_workspace_and_tab` walks
all four tabs of every workspace, and holds Print to refusing a Tool tab;
`each_workspace_keeps_its_own_open_panels` chooses any of the four tabs
and holds each workspace to its own tab forward and its own panels, from
its own defaults; `each_workspace_has_its_model_panels_in_order`,
`group_ungroup_and_show_all_act_in_print`,
`a_body_added_in_print_keeps_prints_rail` (`app/model_tab.rs`);
`every_workspace_has_the_same_scene` (`app/scene_tab.rs`);
`the_dock_turns_the_model_as_the_cube_does`,
`a_turn_is_spent_until_the_choice_changes` and
`a_face_to_itself_turns_nothing` (`app/facing.rs`).

## The Tool tab in Sculpt and Paint (2026-12-11, issue 270, piece 3a)

`app/tool_tab.rs`, with the mask's controls in `app/mask_panel.rs`
(`Hani::mask_controls`), the cut's in `app/ring_cut.rs`
(`Hani::ring_cut_controls`), and EFFECT, TIP and STROKE's half from BRUSH
in `app/studio.rs`. BRUSH did five jobs in one panel. It is split, and
each of its controls has one home:

| In BRUSH | Now |
|---|---|
| *Save*, *Save as new...*, *Revert*, or the name to keep a new brush under | The head row, loose over the panels, by the same rule (`Hani::keeping_bar`: any tool but the mask) |
| The brush's name, or *Mask*, on the heading | SIZE's heading |
| Radius | SIZE |
| The brush sizes (Paint, the paint brush) | SIZE |
| Strength, or Opacity while painting (both with Paint's mask in hand) | SIZE |
| *scale with model* | SIZE |
| The edge drawn | FALLOFF |
| *Profile*'s shapes and *Flat middle* (a brush on the field) | FALLOFF |
| The falloff's shapes and their label *Falloff* (any other) | FALLOFF, without the label, which the heading says |
| *What it does* and its amounts | EFFECT, a panel where it was a disclosure |
| *Picture across the tip*, and its picture | TIP |
| *Builds up* or *One layer*, *Set down every* | STROKE, under the stamp and over the lead |

EFFECT, TIP and STROKE's half are drawn for what they were drawn for in
BRUSH: a brush on the field, whose make-up is in hand, not pressing a
stamp (`Hani::made_of_in_hand`). While a stamp is pressed its picture is
chosen in STROKE with the stamp, so no control is in two panels.

| Workspace | Tool tab |
|---|---|
| Sculpt | the head row; SIZE, FALLOFF, EFFECT, TIP, STROKE, SYMMETRY, PATTERN; MASK while the mask is in hand; CUT while the cut is; WORKBENCH. With a shape to bake in as the brush: ADD, WORKBENCH. A shape held and then the mask or the cut taken up stays held, and the tab is the mask's or the cut's |
| Paint | the head row; SIZE, FALLOFF, STROKE, SYMMETRY, PATTERN; MASK while the mask is in hand (since piece 4, PAINT IN HAND under the head row, and TOUCH under it while the paint brush is in hand) |
| Transform | ADD, REVOLVE, as before |
| Print | none |

- **MASK** has what the Space card has for the mask, built by the card's
  own function, so the two cannot differ in a message, a value or a
  greying: *Clear*, *Invert*, *Mask all*, *Blur*, *Sharpen*, *Grow*,
  *Shrink*, *Amount*, *Split off*, *Tint*, and *Cavity*, *Smooth*, *Thin*,
  *Feature* and *Thinner than* under *Make one from the shape*. Not *Show
  mask*, whose home in the dock is DISPLAY on the Scene tab, which is
  there whatever is in hand. The card is as it was.
- **CUT** has what the bar over the view offers for the cut, built by the
  bar's own function: *Ring* or *Line*; with a cut proposed *See-through*,
  *Split in two*, the key's shapes, *Peg*, *Part with pegs* and *Drop*;
  *Flat* while the cut is lifted. The bar is as it was. The pegs' kind,
  depth and clearance stay in Print's PARTING KEYS. (Since piece 3c
  these are Transform's PART and PARTING KEY, and Sculpt has no CUT
  panel: see "Part" below.)
- **PATTERN is in Paint**: it stencils what the paint brush lays
  (`paint/stroke.rs`, and the drybrush and the sponge in `paint/catch.rs`).
  The Airbrush, a Fill and a decal pass it by, as Move does in Sculpt, and
  the panel stays, as it does for Move.
- **CUT is not in Paint or Print.** Paint's rail has no cut. Print's cut
  is the cut, but Print has no Tool tab, and its keys are in PARTING KEYS.
  (Since piece 3c Print cuts nothing: see "Part" below.)
- **WORKBENCH** is last on Sculpt's Tool tab, and there with a shape to
  bake in too, as it was on the Model tab whatever was in hand.
- **What starts open.** SIZE and FALLOFF start open, as BRUSH did.
  EFFECT starts shut, as *What it does*, the disclosure it was, did; the
  disclosure's flag (`studio.open`, never kept in a file) is gone. TIP
  starts open: *Picture across the tip* sat in the open BRUSH, and TIP
  shut put it a press further away. The second round of pull request 347
  started TIP shut, and its review sent that back (mended in piece 3b).
  MASK and CUT start open. The others start as before.
- **The head row** was inside BRUSH and went with it when BRUSH was shut.
  It is not a panel and does not fold, so a brush changed says so with
  every panel shut. It is there for any tool but the mask, as it was in
  BRUSH, *Save* and *Revert* greyed until the brush has changed; with a
  shape to bake in as the brush it is inside ADD, as before.
- SIZE and FALLOFF stay with the cut in hand, as BRUSH did.

Not done: the key and *Try it* in the head row. The key row is on the
Pick tab, and *Try it* was never a control (WORKBENCH's *Try on a ball*
is the nearest). No test looks inside a panel's body: there is no
renderer for an `Element` in the tests (issue 345). MASK and CUT are
built by `Hani::section_of`, which lays out a list of controls and says
how many (`Panel::listed`), and the tests hold that count to the card's
and the bar's; what each control is, and that the two lists hold the
same ones, rests on their being one function. The dock's tabs and open
panels are still not kept in a file.

Tests: `the_tool_tab_follows_what_is_in_hand` takes up each kind of thing
that can be in hand in Sculpt and Paint (a brush on the field, a line, a
row of rivets, a stamp, Move, the mask, the cut, a shape to bake in, a
shape held and then the mask, a shape held and then the cut, the paint
brush, Paint's mask) and holds the tab to its panels, in order, each open
as it starts, and to one head row exactly when `keeping_bar` gives one
and no shape to bake in is the brush; `every_block_of_the_dock_folds_in_every_workspace_and_tab` walks the
tab with each of them in hand, so MASK and CUT are walked too; the
proptest of `each_workspace_keeps_its_own_open_panels` picks tools off the
rail as well as tabs and workspaces, and `mask_shut_stays_shut_over_another_tool`
says it of one sequence (MASK shut, Draw, the mask again): with MASK
made to open afresh on taking up the mask it failed, and the proptest,
in the one run of its 24 cases tried, did not; `what_brush_was_starts_as_it_was` holds SIZE and
FALLOFF open, EFFECT shut and TIP open; `the_dock_s_mask_is_the_card_s_but_show_mask`
holds the count MASK lays out to the card's less one, and *Show mask* to
DISPLAY; and the ring cut's tests hold the count CUT lays out to the
bar's with a cut proposed (`the_dock_s_cut_is_the_bar_s`).

## The Tool tab in Transform (2026-12-11, issue 270, piece 3b, and issue 333)

`app/place.rs`. ADD did two jobs in one panel, in Transform and as
Sculpt's shape to bake in. It is split, drawn only while a part is in
hand, and each of its controls has one home:

| In ADD | Now |
|---|---|
| *Save*, *Save as new...*, *Revert*, or the name to keep a new brush under | PLACE, first, as it was first in ADD |
| The models' row; for one of the user's own *Add body*, *Add file…*, *Remove* and the model's name | MODELS, while the part is a model of an insert brush (`InsertState::group_in_hand`), as that block was drawn inside ADD |
| The turn's picture, *+X* to *-Z*, *Reset* | PLACE |
| *Soft join*, *Held off* (not for a map) | PLACE, built by `Hani::placing_numbers`, the function that built them on the bar over the view |
| *Where it starts*, *Where it ends* (a cable) | PLACE |
| *Sag* (a hung cable) | PLACE |

For a map PLACE has the keeping row alone, as ADD had. The keeping row is
always there for a part (`Hani::keeping_bar`), so PLACE is always drawn
with one in hand.

| Workspace | Tool tab |
|---|---|
| Sculpt | as in piece 3a; with a shape to bake in as the brush, PLACE, MODELS for a model of an insert brush, WORKBENCH |
| Transform | PLACE and MODELS while a part is in hand, by the same rule; SYMMETRY, always, last |
| Paint | as in piece 3a |
| Print | none |

- **The bar over the view in Transform** has the part's name and the
  mirror planes with Place in hand. *Soft join* and *Held off* were on it
  as well as in ADD, so each was drawn twice; PLACE is their one place.
- **No GIZMO panel.** The gizmo keeps nothing in state: its snap is the
  default, a quarter turn for a rotation and steps of 0.05 for a scale
  (`gizmo::ROTATION_SNAP`, `gizmo::SCALE_SNAP`), and **Shift** held
  frees it, since the snapped gesture is the lossless one
  (`Hani::transform_to`). A panel with nothing in it is not drawn.
- **No REVOLVE on the Tool tab.** The revolve has no settings: the state
  it keeps is whether its axis is up (`RevolveState::armed`). Its button
  is **A REVOLVED PROFILE**, the last group of Transform's Parts tab.
- **SYMMETRY** is on Transform's Tool tab whatever is in hand, last. The
  mirror planes and the radial copies are a body's own, and Transform
  moves bodies. In Transform the mirror's tooltip says it repeats a part set
  down, which is what both repeat there, and not a stroke.
- **What starts open.** PLACE, MODELS and A REVOLVED PROFILE start open,
  as ADD and REVOLVE did.

### A part has no strength or falloff (issue 333)

A part is set down whole, and reads neither the brush's strength nor its
falloff. In Sculpt with a part in hand, Strength and the falloff's five
shapes are drawn greyed on the bar over the view and on the Space card,
and take no press. The size stays live: it is the part's size.

In Transform nothing reads a strength: not Place, not the gizmo, not
Measure. Neither the strength nor the falloff is on the bar or on the
Space card there, whatever is lit: `Hani::takes` has the brush's
controls only in Sculpt and Paint. (Keyed on Place being lit, Measure
taken up over a part had them back on the card, greyed: the review of
pull request 349.)

**U** moves no strength with a part in hand or in Transform. Since issue
442 that is asked of what the tool in hand takes (`Hani::takes`), where
the weight is not live on the bar: the drag does not start there
(`Hani::sizing_started`, `app/sizing.rs`), and a drag already under way
moves nothing while it is refused (`Hani::apply_sizing`): a part taken
up with U held, or Transform chosen with it held. Under the gizmo and
under Measure it changed the Sculpt brush's strength out of sight, as it
did on main. While it moves nothing the drag is anchored afresh at each
move, so that with the part put away it goes on from where the pointer
is: counted from where U went down, the first move after the part moved
the strength by all the travel made with the part in hand, 0.144 in one
move in the review's probe. **S** follows the same rule since issue
442: it sizes where the bar shows the radius live, so not under the
gizmo, Cut, Part, Measure or Look; and a cable on Place, whose
thickness is the radius, which the bar and the Space card show there
(`Hani::placing_a_cable`). A press with a refused key held is the
tool's, and so are the moves after it, and Space opens the card
(`Hani::sizing_heeded`). A greyed number is its label in the
muted colour, its value with no field to type in, and a rail in place of the slider
(`crate::ui::Number::greyed`); greyed shapes are buttons with no press,
the chosen one a dimmed accent (`crate::ui::segmented_greyed`,
`theme::tool_button_lit_greyed`), since the lit style drawn without a
press looks live. The pattern is greyed too: a part reads none.

### Each surface asks what the tool reads (issue 443)

The bar, the Space card and the Tool tab draw the brush's controls as
`Hani::takes` says, each control live, greyed or not drawn, by the rule
above: greyed where another tool in this workspace reads it, not drawn
where the workspace never has it. What each tool reads is
`ToolInHand::reads` (`app/takes.rs`), read off what each passes to the
engine; Help (`docs/help/getting-around.md`, Sculpting) lists it for
the user. A greyed control, a number or a choice, says on hover why it
is greyed, from one table, `Hani::why_greyed`: its own reason (a
pattern's is that the tool lays no pattern), or the tool's where there
is one (a shape, a part in hand, a Fill, a stamp set down once). What
belongs to a greyed toggle that is on, Stamp's picture, Height, *Along
the stroke* and *One every*, and TIP's picker, is drawn greyed with
it; what belongs to one that is off stays hidden. A value greyed is
kept, and is live again with the next tool that reads it. The pattern's
*Feature size* and *Depth* are greyed while the pattern is None, each
drawn under one draft key on the card and in the dock
(`app/pattern_controls.rs`). EFFECT, TIP and how a stroke builds are
greyed for a tool that lays no stroke of the brush in hand (Measure
over it in Sculpt), and *Lazy* and *Size from pressure* while a stroke
is laid along a sketched line, which takes no pen. Under a sketched
mask the pattern is greyed, and the pen's pressure and tilt go by: a
shape masks what it takes. Flatten and Clay take no tilt, which a
levelling brush does not lean by (`Hani::stroke_lean`). A key that would
change a greyed number (S, U, the brackets, the mirror keys) is
refused, by the rule of issue 442.

Not done: the gizmo's snap has no control of its own (issue 350).
Where a tool ought to read a parameter and does not, it is greyed and
not mended: a Fill is not mirrored (issue 448). Move and the mask take the
whole profile, the Round shape and the flat middle too (issue 440).
`BrushMessage::Strength` and `BrushMessage::Falloff` are still taken with a part
in hand: no control sends them, and the tests of pull request 331 that
send them say so. The tests of `app/takes_tests.rs` record what each
surface draws (each number's key and whether it is greyed, each tip, and
the tips of greyed controls) for every tool in every workspace, hold it
to `Hani::takes`, and press the radius, the weight and each choice found
by a tip on a renderer in the test. Those of `app/takes_reads_tests.rs`
show a greyed control unread to the bit: Move with a pattern, Fill with a
radius, a stamp pressed once with a strength and a radius, Move with *Stamp* on; and a preset chosen under
Measure is kept greyed and live again after.

Tests: `each_of_add_s_controls_has_one_home` takes up each sort of part
(a shape, a cable, a hung cable, a map, a map changed, a copy of a body,
a brush of the user's own, a model taken in) in Transform and in Sculpt
and holds PLACE to what `place_controls` lays out and MODELS to a part
of an insert brush; `soft_join_and_held_off_are_place_s_alone` holds the
two numbers to any part but a map and the bar to the name and the mirror
planes; `strength_and_falloff_are_greyed_over_a_part_in_sculpt`,
`the_u_drag_does_nothing_over_a_part` (by the key's message and the
pointer's moves), `a_part_taken_up_under_the_u_drag_is_not_weighed`,
`a_part_put_away_under_the_u_drag_goes_on_from_where_it_was`,
`the_space_card_has_no_strength_in_transform` and
`the_u_drag_moves_no_strength_in_transform` (Place, Measure over a part,
Measure, the gizmo, and Transform chosen with U held) are issue 333's. `the_tool_tab_follows_what_is_in_hand` has Transform's
rows (the gizmo, the revolve's axis, each sort of part) and the
proptest of `each_workspace_keeps_its_own_open_panels` takes up brushes
and parts by the library's keys as well as tools off the rail.

## Part, and the cut that carves (2026-12-11, issue 270, piece 3c)

`app/part_tool.rs`. The cut did two jobs, told apart by the workspace and
by Alt: in Sculpt it carved, or proposed a ring; in Print it parted along
a line with keys. Each job has one tool now.

| Workspace | Rail | What C does | A drag on the body with the workspace's first tool |
|---|---|---|---|
| Sculpt | Brush, Move, Mask, Cut, Measure | takes up Cut | strokes |
| Transform | Gizmo, Place, **Part**, Measure | takes up Part, putting a part in hand down for Place to take up again | picks a body to move |
| Paint | Mask, Measure (as before) | nothing | paints |
| Print | **Measure** | nothing | turns the view; with Shift, moves it |

- **Cut is Sculpt's, and only carves**: the line, the curve or the loop
  that takes material away, Ctrl to mask. It never parts and never reads
  a drag as a ring.
- **Part is Transform's**: the ring (*Split in two*, *Part with pegs*,
  its handles, *See-through*, the bend, *Flat*) or the straight line that
  parts with keys. It is one shot, as the cut is: done, the gizmo is lit
  again, and the status line keeps what the parting said.
- **Print opens with nothing in hand.** Its rail is Measure alone. A left
  drag turns the view, with Shift moves it, as the right drag does, over
  the body or off it; it never strokes, cuts or measures. Measure lights
  when pressed and goes out when pressed again or put down by Escape;
  Print does not fall back to it. Nothing in hand is a tool with no rail
  button (`Tool::Look`, `Rail::Look`), so that the rule that keeps a
  workspace to its own tools (`keep_to_the_mode`) needs no exception.
  Measure in Print keeps nothing in hand under it, as Measure in another
  workspace puts the brush in hand: the brush came back to Print with
  Measure, and the Space card said DRAW.
- **The workspace is asked once**, when a tool is taken up
  (`Workspace::holds`): Cut only in Sculpt, Part only in Transform,
  nothing in hand only in Print, whatever sends for it (a key, the rail,
  the tool menu under the pointer). A workspace's memory brings back only
  a rail button of its own. `parting_cut()`, which asked
  the workspace and Alt at the release, is gone with its Alt arm; the
  tool in hand at the press says what a drag does, and the drag carries
  it (`part_tool::CutDrag`): a key that changes the tool before the
  release (W, C, M) does not change what the release does. Asked at the
  release, Part's line with W pressed during it carved the body in
  Transform. The cut, or Part, is put down after it only if it is still
  in hand, so what the key took up stays.
- **The way, Ring or Line, is Part's alone.** `RingMessage::Way` is taken
  only with Part in hand, so Sculpt's cut cannot change it, and it is kept
  from one taking up of Part to the next.
- **A ring proposed, or a line half drawn, is dropped by a change of
  workspace**: nothing cut or parted, at the change or at the release
  after it, nothing written to the history, nothing left drawn. A ring,
  proposed or being dragged, is dropped too when Part is put down for
  another tool, by any road, and when the document is replaced (new,
  open, import). A line being drawn is not: Part put down during it, it
  still parts at the release, as its press began.

| What was | Now |
|---|---|
| The ring, Sculpt's cut's *Ring* way | Part's, in Transform |
| Parting along a line, Print's cut (and Alt with the cut, which no road reached) | Part's *Line* way, in Transform |
| CUT on Sculpt's Tool tab | gone: the carving cut has no settings |
| *Round* or *Square* and *Peg* on the cut's bar | PARTING KEY alone |
| PARTING KEYS on Print's Export tab, with the fit test | PARTING KEY on Transform's Tool tab, with Part in hand |
| Print's rail: Cut, Measure | Measure |

| Workspace | Tool tab |
|---|---|
| Sculpt | as before, without CUT |
| Transform | with Part in hand PART and PARTING KEY, then SYMMETRY; otherwise as in piece 3b |
| Paint | as before |
| Print | none; the Export tab is FILES, WITH THE PAINT, FILAMENT (and CHECK and SLICER AND PRINTER before it since piece 5) |

- **Buttons on the bar, numbers in the panel.** With Part in hand the bar
  over the view has the way, *See-through*, *Split in two*, *Part with
  pegs*, *Drop* and *Flat*, built by the function that builds PART. The
  key's numbers, which keep a typed draft, are in PARTING KEY alone.
  *See-through* is in both, and a number typed on the bar is not shown in
  PART as well, as no number on the bar is (issue 348).
- **What starts open.** PART and PARTING KEY start open.
- Nothing kept in a file changed: the rail, a workspace's memory and the
  ring's state are held in memory alone.

Not done: undo does not bring back the tool a parting was made with,
as it did not before. The ring is not drawn in Sculpt for a cut that
would carve along it. Not seen on a screen.

Tests: `each_cut_is_held_to_its_workspace` sends each tool's message in
each workspace; `keys_and_the_cut_follow_the_mode` presses C in each,
with Alt and without; `print_opens_with_nothing_in_hand_and_measuring_put_down_leaves_it`
and `print_s_drag_turns_the_view_and_changes_nothing` are Print's;
`a_change_of_workspace_drops_a_ring_proposed` and
`a_change_of_workspace_drops_a_line_under_way` are the fifth decision's;
`the_way_is_part_s_alone`, `part_s_bar_has_no_number_of_the_key_s`,
`c_with_a_part_in_hand_takes_up_part` and
`part_s_panels_come_and_go_with_part` are Part's; the parting tests of
`cut_tests` take Part up in Transform where they took the cut up in Print
with Alt held.

## Paint's tabs (2026-12-11, issue 270, piece 4)

`app/painting.rs` (`Hani::paint_in_hand`), `app/paints.rs`
(`Hani::touch_block`), `app/pooling.rs` (`Hani::film_block`),
`app/coats.rs` (`Hani::varnish_block`), and the metal and chrome in
`app/layers.rs`. What the brush lays went to the Tool tab, with the rest
of the brush; what a layer is went to the Layers tab.

| Workspace | Pick | Tool | Layers |
|---|---|---|---|
| Paint | RACK | the head row; PAINT IN HAND; TOUCH while the paint brush is in hand; SIZE, FALLOFF, STROKE, SYMMETRY, PATTERN; MASK while the mask is in hand | LAYERS, FILM, COATS, VARNISH (SOFT JOINS first while a chip asks for it) |

What moved where, from `main` before this piece:

| Was | Message | Draft key | Is |
|---|---|---|---|
| PAINT IN HAND (Pick tab): *Paint*, *Glaze*, *Erase* | `PaintingMessage::Mode` | none | PAINT IN HAND, Tool tab |
| PAINT IN HAND: the swatch, its readout, *Pick from model* | `DesignerMessage::New`, `PaintingMessage::PickArmed` | none | PAINT IN HAND |
| PAINT IN HAND: *flat colour, no light* | `ViewMessage::FlatPaintToggled` | none | PAINT IN HAND |
| PAINT IN HAND: *Coat the body* | `PaintingMessage::Coated` | none | PAINT IN HAND |
| PAINT IN HAND: the touch buttons | `PaintTouchMessage::Chosen` | none | TOUCH, Tool tab |
| PAINT IN HAND: the chosen touch's settings | `PaintTouchMessage::Changed`, the airbrush's and the decal's own | `paints.*`, the airbrush's and the decal's | TOUCH |
| PAINT IN HAND: Opacity | `PaintingMessage::Opacity` | `paint.opacity` | SIZE alone, which drew it already |
| The Wash and Contrast touches' Pooling and Pooling reach | `PaintingMessage::Pooling`, `PoolingReach` | `paint.pooling`, `paint.pooling_reach` | FILM alone; the two touches have no settings |
| LAYERS: Pooling, Pooling reach, Sparkle | the same, and `PaintingMessage::Sparkle` | the same, and `paint.sparkle` | FILM, Layers tab |
| Preferences: the PAINT heading, Pooling, Pooling reach, Sparkle | the same | the same | FILM; the heading is gone |
| COATS: *Varnish*, *Apply*, *Matte*, *Satin*, *Gloss* | `CoatsMessage::VarnishCoat`, `CoatsMessage::Varnish` | none | VARNISH, Layers tab |
| none | `LayersMessage::Metal`, `LayersMessage::Chrome` | none | LAYERS: *Metal* and *Chrome* (new) |

The Space card and the PAINTS menu at the pointer draw what they drew:
the card the ways of painting, the touch buttons, the colour in hand and
Opacity; the menu the rack's swatches, the touch buttons and the sizes.

- **No number twice on a tab.** PAINT IN HAND's Opacity and SIZE's are
  one draft key; on one tab they would type into each other (issue 348),
  so PAINT IN HAND has none. Pooling and Pooling reach were drawn in
  LAYERS and in a Wash's or a Contrast's TOUCH under one key; they are
  FILM's alone, and the functions that draw them are private to
  `app/pooling.rs`, so nothing else can draw them.
- **VARNISH reads nothing of COATS.** Its finish is the varnish in
  hand's (`Coats::varnish`), and its *Apply* coats with it; COATS' light
  is the zenithal's and the spongechop's alone.
- **Metal and chrome.** *Metal* and *Chrome* under the chosen layer's
  opacity set its flags the way its blend and opacity are set: one undo
  entry each, the bricks put together again, and no refusal on a locked
  layer, since a lock holds back strokes and not settings. *Chrome* is
  greyed while *Metal* is off, and *Metal* off takes *Chrome* with it, as
  a saved file keeps chrome only with metal. On a Varnish layer both are
  unticked, greyed and refused: its finish is its strokes', and the flag
  does nothing there. The flags stay under the boxes, so the layer given
  another blend is metal again (`MetalBoxes::of`). A paint taken up from the rack afterwards: onto an empty
  layer that is not locked, its own metal (none for a plain paint) is
  written over what was ticked; onto a layer with paint, or a locked one,
  it makes a layer of its own over it and leaves the ticks be; with its
  blend and metal the layer's already, nothing changes. A touch or a way
  of painting chosen keeps the ticks. A decal's metal layer unticked by
  hand loses ", metallic" or ", chrome" from its name, in the same undo
  entry, and is not the decal's metal layer any more: the next dab with
  it chosen takes it as the decal's own and makes a metal layer over it.
  Without the rename the list ended with two "Decal: Star, metallic",
  one plain and one metal (the review of pull request 354). *Chrome*
  unticked alone leaves the name be: the layer is still metal.
- **PAINT IN HAND with the mask.** It is drawn with the mask in hand
  too, since *Coat the body* keeps off what is masked; TOUCH is the
  brush's alone. *Pick from model* is greyed there and its message
  refused, a mask stroke never asking the eyedropper.
- **A change to the layers marks the document.** Every edit of the
  layers goes through `push_layers_entry`, coats and the layer a paint
  taken up makes with them, and that sets `unsaved`. The layer chosen
  does not: it is where the brush goes, as the body chosen is. The eye
  and the lock do, being kept in the file. None did before, on `main`
  too.
- **What starts open.** PAINT IN HAND, TOUCH, LAYERS and FILM start
  open; COATS and VARNISH start shut.
- **Nothing new is kept in a file.** The touch settings are the
  session's, as they were. Pooling, Pooling reach and Sparkle are kept
  as before, and FILM is their control. A layer's metal and
  chrome are kept in the document, as they were.
- **The engine's own numbers are not offered.** How thick each film lies
  on a flat, in a crease and on an edge, and how much it hides, are
  constants of `hani_core::paint::layers` (`Film::GLAZE`, `Film::WASH`,
  `Film::CONTRAST`), and stay so.

Tests: `paint_tabs_tests` records the draft key of every number made and
the words of every tip (in a test build only), and holds Paint's tabs to
no number twice for every way of painting, every touch and the mask;
Pooling, Pooling reach and Sparkle to FILM alone in every workspace and
tab, Preferences, the Space card and the PAINTS menu; the Space card and
the menu to what they drew; TOUCH to the chosen touch's settings; and
the Layers tab to one *Apply*. `metal_and_chrome_are_set_by_hand_and_undo`,
`metal_and_chrome_set_by_hand_are_kept_in_the_file` and
`a_paint_taken_up_after_metal_is_set_by_hand` are the metal's, with
`a_decal_metal_layer_turned_plain_by_hand_stays_plain` for a decal's
(the user's way since the review, the layer chosen first) and
`a_varnish_layer_shows_no_metal` for what the row is given. From the
review: `a_change_to_the_layers_marks_the_document` walks every edit of
the layers and the layer chosen; `the_eyedropper_is_not_armed_with_the_mask_in_hand`;
and the two recorder tests now fail when the recorder hears nothing.

Not done: PATTERN is still on Paint's Tool tab, which the brief left
for later. Not seen on a screen.

## Print and Preferences (2026-12-11, issue 270, piece 5)

`app/preferences.rs`, `app/in_browser.rs`, `app/kept_settings.rs`,
`Hani::export_panels_in` in `app/export_panels.rs`. The last piece of the
proposal: Print's Export tab in five panels, Preferences in five that
fold, and what a browser cannot do left out there. The tables at the
head of this document, "Where everything is now", were made for it.

| Was | Is |
|---|---|
| FILES: *show overhangs*, *Leaning past upright by* | CHECK, Print's Export tab, after WITH THE PAINT |
| Preferences, PRINTER: *Host*, *Port* | SLICER AND PRINTER, Print's Export tab, after CHECK |
| Preferences, SLICER: *Presets* | SLICER AND PRINTER, under *Port* |
| File menu only: *Check the printer*, *Open in OrcaSlicer* | the menu, and two buttons in SLICER AND PRINTER that send the same messages |
| FILAMENT | FILAMENTS, last, shut |
| PEN, a heading over the pen's reading and the buttons' block | PEN, the reading alone; TABLET BUTTONS, the buttons; each a panel that folds |
| SPACEMOUSE, a heading | SPACEMOUSE, a panel that folds |
| THIS APPLICATION, a heading over *Check for updates*, *Welcome screen on startup* and *Worker threads* | THIS APPLICATION, a panel that folds |
| *Offer it again*, under SLICER | THIS APPLICATION, under *Check for updates* |
| INTERFACE SIZE, a heading inside THIS APPLICATION's column | INTERFACE SIZE, a panel that folds |

- **Preferences' panels are their own**, not panels of the dock: a
  heading of the kit's (`crate::ui::heading`) that folds, all five open
  at first, which are open kept while the application runs and not in a
  file. Closing the card and opening it again keeps them as they were.
- **A shut panel asks for nothing.** With PEN shut no frame is asked for
  its reading and the window does not listen for the pen; with TABLET
  BUTTONS shut a button's row going out sets nothing on the clock, nor a
  SpaceMouse row with SPACEMOUSE shut. A button pressed with Preferences
  up still lights its row, drawn or not, and does nothing else, as before.
- **A Host typed and not entered** stays in its field across tabs and
  workspaces, as it stayed across closing Preferences; *Check the
  printer* asks the printer kept, not the draft.
- **With no printer kept**, *Check the printer* and *Sync filaments from
  printer* say where it is set, Print's SLICER AND PRINTER, where they
  named the file to write before it had a control.
- **The browser.** One function, `in_browser::drawn`, says for each
  control whether the browser draws it, and is asked both ways by a
  desktop test. Left out there: PEN, TABLET BUTTONS and SPACEMOUSE, which
  have no device to read; THIS APPLICATION, whose three settings are not
  kept in a browser or are read only at the next start, and whose update
  check is inert there; SLICER AND PRINTER, which a page cannot reach;
  and FILAMENTS' *Sync filaments from printer*, for the same reason. Nor
  are the same controls where they are drawn off Preferences and Print:
  the welcome screen's two ticks, the Help menu's *Check for updates* and
  the File menu's *Open in OrcaSlicer* and *Check the printer*, which
  were left out by a `cfg` and are now by the same function. The
  slots stay, as they go into the 3MF a browser downloads. A panel with
  nothing drawn is not drawn, so a browser's Preferences is INTERFACE
  SIZE alone.

Tests: in `app/preferences/tests.rs`, `all_five_start_open_and_each_folds_alone`,
`a_panel_shut_stays_shut_when_the_card_is_closed_and_opened`,
`the_card_draws_each_control_once_and_none_of_a_shut_panel` (by the tips
drawn), `the_browser_s_card_is_the_interface_size_alone`,
`the_printer_and_the_slicer_are_on_the_export_tab_once` (on both builds,
by the tips drawn on every tab of every workspace),
`the_overhangs_are_check_s_and_not_files` (by the number's draft key),
`check_and_the_printer_start_open_and_the_filaments_shut`,
`a_host_typed_and_not_entered_is_kept_through_tabs_and_workspaces` and
`a_pen_button_with_its_panel_shut_does_nothing_and_sets_no_clock`; in
`app/redraw_tests.rs`, `a_shut_pen_panel_asks_no_frames_for_the_readout`
and `a_lit_row_of_a_shut_spacemouse_panel_sets_no_clock`;
`the_welcome_screen_and_the_menus_draw_nothing_inert_in_the_browser` (both
ways, by the tips drawn; a menu item's tip, `ui::side_tip`, is counted
now as `ui::tip`'s is);
`the_browser_draws_only_what_does_something_there` in `app/in_browser.rs`;
`no_printer_says_where_it_is_set` in `app/kept_settings.rs` (by the status
line after each of the two messages). The folds
test holds Print's Export tab to its five panels, and
`the_devices_are_not_in_the_panel` to no Preferences heading among the
dock's.

Not done: CHECK holds only the overhangs, which is all the application
checks; a new check was not in the brief. The browser still draws two
kinds of control that do nothing there, which this piece did not go
looking for: the Help menu's *Snip and report...*, greyed, and the
pickers for pictures, brush files, maps and the fit test, which give no
bytes (`docs/WEB.md`, "Not done"). Not seen on a screen.

## STRUCTURE in Sculpt, and a Reset each (2026-12-11, issue 345)

Said by the maintainer on 2026-12-11, of the two Resets: *"345 each gets
its own"*; and of STRUCTURE: *"Structure in sculpt too with add as well
but they will need to switch to transform to move it around."*

- **A Reset each.** LIGHTING's *Reset* puts back Studio's lights (the
  lit preset's since issue 372, below; the lamps, the sky, the ground and the strength of the global light) and
  leaves the unpainted material alone. UNPAINTED MATERIAL has a *Reset*
  of its own, last in it, which puts back the clay and polystyrene's and
  resin's colours and leaves the lights alone. A colour being edited in
  the other panel stays open. `Setting::reset_lights` and
  `Setting::reset_material` in `app/lighting.rs`.
- **STRUCTURE in Sculpt**, first on the Model tab, every verb with it,
  *Add a body* and its menu of shapes included. It starts shut there, as
  in Print. A body added in Sculpt leaves the tool in hand as it was (the
  brush, the mask or the cut), lights nothing new on the rail and arms no
  gizmo; BODIES opens to show it, as on any add. It is moved in
  Transform. In Transform an add comes under the gizmo as before.
- **Found on the way.** `PrimitiveAdded` tries to arm the gizmo on a new
  body when Sculpt's tool is in hand. With no folder in hand it is
  refused in every workspace ("that body is hidden"): `shown`, which
  `arm_gizmo` asks, is published after the message (`update_once`) and
  is one entry short at that point. So a primitive added with the brush
  in hand and no folder in hand has not come under the gizmo in
  Transform or Print either; in Transform with the gizmo up it does, by
  the re-arm after every message. With a folder in hand the arm goes
  through, onto the folder's gizmo, which asks no such thing. The add
  in Sculpt is kept from it by a condition of its own, and with a folder
  in hand that condition is what keeps the brush in hand (found by the
  review of pull request 362).

### A press on what a view draws

`app/pressing.rs`, for tests: `Screen::of(view)` lays out an `Element`
off screen with the application's renderer (iced's wgpu one, made with
no window, which wants a graphics adapter as `hani-gpu`'s offscreen
tests do) and presses a control as a user
would, by the pointer's move, press and release through iced's
`UserInterface`, and gives back the messages that came out. A control is
found by the words it draws (`press`, `shows`, `count`) or, for an icon,
by its tooltip (`press_tip`, `has_tip`): `crate::ui::tip` and
`side_tip` wrap the control in `ui::named::Named`, which tells a walk of
the widgets its tip and is otherwise the control itself. Words or a tip
found other than once are refused, so a test never presses by position.
A greyed control sends nothing. Words clipped to nothing or scrolled out
of their pane are refused, since a press there reaches nothing; words
under an opaque layer or an overlay are not told apart, so a test that
asserts a press sends nothing first presses a live control on the same
screen. On a machine with no graphics adapter a test that presses
stands down and says so, as `hani-gpu`'s do; on CI it fails instead.

The tests that press: each of STRUCTURE's verbs and each primitive in
its menu, in Sculpt, Transform and Print
(`each_of_structures_verbs_sends_its_own`); each of DISPLAY's switches
in every workspace (`each_of_displays_switches_sends_its_own`); the
falloff's shapes on the bar and on the Space card, live with a brush and
sending nothing over a part (`the_falloff_pressed_over_a_part_sends_nothing`);
Strength and Falloff on the Space card as drawn, in Sculpt and under
everything Transform can light
(`the_space_card_as_drawn_weighs_only_outside_transform`); each Reset,
pressed by its tip, and what it holds in hand and writes to the file
(`lightings_reset_leaves_the_material_alone`,
`the_materials_reset_leaves_the_lights_alone`); and an add in Sculpt
with the brush, the mask and the cut in hand, each with and without a
folder in hand, and with a shape to bake in
(`a_body_added_in_sculpt_keeps_the_tool_in_hand`), and in Transform
(`a_body_added_in_transform_comes_under_the_gizmo`).

The revolve's axis over a part in hand was not done there. Since
2026-12-29 (issue 363) the axis put up puts the part down, as Part does,
and Place takes it up again and puts the axis away
(`the_axis_and_a_part_are_not_in_hand_together`).

## A preset keeps its changes (2026-12-12, issue 372)

Said by the maintainer: *"Adjusting sliders in lighting causes lighting
button to become deselected. Selecting the lighting button again causes
the changes to be forgotten"*.

The cause was three things in `app/lighting.rs`. `Setting::preset` was an
`Option`, and the foot of `lighting_changed` set it to `None` when any
lamp, the global light, the sky or the ground changed, so no preset was
lit. A press on a preset called `Setting::take`, which put that preset's
rig in as shipped whatever had been changed. And `from_text` gave the
shipped rig as soon as the file named a preset, so a change was kept only
with no preset lit.

Now:

- **A preset is always lit.** `Setting::preset` is a `Preset`. The lamps,
  the global light, the sky and the ground in `Setting` are the lit
  preset's, as they are; `Setting::others` holds each other preset's
  lights as left (`Lights`), or nothing for one as shipped.
- **A press** on the lit preset changes nothing; on another
  (`Setting::choose`) puts the lit one's lights away and shows the other's
  as left, or as shipped, with the first light shown. What is typed into
  a field of the lights and not entered (the global light's strength, a
  light's numbers, a colour's hex or channels) is dropped with the preset
  it was typed in, and a colour of the lights that is open is shut, since
  it may be a light the new preset has not
  (`forget_what_the_lights_had_open`). The material's colour, open or
  typed, stays. The status line is as it was, "*Preset* lights".
- **LIGHTING's *Reset*** (`Setting::reset_lights`) puts the lit preset's
  lights back as shipped. The other presets and the material stay. What
  was typed or open for the lights is dropped as on a press. Its status
  line names the preset: "*Preset* lights reset".
- **The file** keeps `preset =` the lit preset's name, the material as
  before, and for each preset whose lights differ from shipped a block of
  keys prefixed with its name (`overhead.global`, `overhead.lights`,
  `overhead.light1.strength`, ...). A preset as shipped has no block and
  follows the build. *Reset* is how a changed preset follows the build
  again. One set back by hand keeps a block unless it equals the shipped
  one to the bit, which the rounded numbers shown do not in general reach
  (Studio's angles, 335.27267 degrees shown as 335; the presets' colours,
  shown in levels of 255). A file from before reads: `preset = sky` and the like with no block give that
  preset as shipped; lights with no preset, or `preset = own`, give Studio
  with those lights. A block whose count cannot be read, or is over four,
  is that preset as shipped; a value in a block that cannot be read is
  the shipped preset's at the same place.

No control was added and no words went on the panel; every number the
file keeps is one LIGHTING already shows for the lit preset.

The tests: every kind of change on Overhead, which stays lit, is the same
with Overhead pressed again and after Sky and back, and is what the
renderer holds (`a_preset_changed_stays_lit_and_remembers`); through a
restart, and what is written (`a_preset_changed_is_remembered_through_a_restart`);
a preset pressed by its tip on the dock as drawn
(`the_preset_pressed_on_the_dock_forgets_nothing`); Reset on the lit
preset alone (`reset_puts_back_the_lit_preset_alone`); old files, `own`,
five lights and nonsense in a block (`a_file_from_before_still_reads`);
what was typed (`what_was_typed_stays_with_its_preset`); a number typed
and not entered, across a press and across Reset, Enter then changing
nothing (`a_number_typed_and_not_entered_stays_with_its_preset`); a
colour of the lights open, shut by a press, and the light shown one the
preset has, the material's colour staying open
(`a_switch_shuts_the_lights_colour_and_shows_a_light_the_preset_has`);
the last two found in review of pull request 373; and two property
tests, any setting read back from its file
(`any_setting_is_read_back_from_its_file`) and, over any run of up to 39
LIGHTING messages, no message changing a preset that is not lit, a press
changing no preset's lights, Reset putting the lit one alone back as
shipped, and what is left read back from its file
(`only_the_lit_preset_changes_and_only_reset_unmakes_it`).

Not done: the lights are written half a second after the last change
(`STILL_FOR`), and nothing writes them when the application shuts within
that half second; that was so before, and is issue 374. No mark shows which presets are
changed. Not seen on a screen.
