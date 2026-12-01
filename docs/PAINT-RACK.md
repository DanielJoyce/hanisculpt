# The paint rack, and painting a figure

A design, asked for by the maintainer on 2026-11-25. Built so far, each
with an "as built" part where its design is: stage 1, layers (end of
section 1); stage 2, the index and racks (end of section 3); stage 3,
brush sizes and the airbrush (section 5); stage 4, the sponge and the
one-click coats (end of section 7); stage 5, stamps and decals (end of
section 6); and stage 6, varnish (end of section 8). It covers:

- a searchable index of real hobby paints, from the
  [miniature-paints](https://github.com/Arcturus5404/miniature-paints)
  tables;
- racks: sets of paints a user chooses, swaps between and adds colours
  of their own to;
- layers, from the start: every coat, decal and varnish on a layer the
  user orders, hides, blends and redoes;
- the tools for laying paint: brush sizes, an airbrush, a sponge that
  works the way a sponge does;
- stamps and decals, dabbed on and then painted over or washed;
- three one-click coats: a base coat, a zenithal, and a spongechop;
- varnish: gloss, satin and matte.

Each stage at the end is one pull request. The open questions are listed
last.

**Decided by the maintainer, 2026-11-25:** spongechop is the slapchop done
with a sponge; layers are built first, properly, and everything else goes
on them; stamps and decals are dabbed on and can then be painted over or
washed.

## What there is today

The Paint mode already has a colour field and a set of touches. This
design builds on them rather than beside them.

- **A colour per voxel.** `hani-core/src/paint/field.rs`: four bytes a
  voxel through the narrow band, sRGB red, green and blue and a coverage,
  beside the distance field. It is one layer.
- **Slot recipes.** `hani-core/src/paint.rs`: up to 63 paints, each a
  base colour, a wash (pigment, stain, flow into creases, run off edges),
  a highlight, a zenithal amount and a `Finish` (Matte, Satin, Gloss,
  Metallic; saved but "not drawn yet"). These paint the one-byte slot
  field, which is what a filament printer reads.
- **Touches.** `hani-core/src/paint/touch.rs`: Loaded, Drybrush (catch,
  streak, bristle, runs out), Sponge (density, speck size, more on edges),
  Wash and Fill. Modes Paint, Glaze, Erase. Coat the body, Pick from
  model, an opacity, a soft edge.
- **The surface's shape is known.** The cavity (how concave the surface
  is at a point) is computed for washes and for the creases view, and the
  normal for the overhang view. A one-click coat reads both.

## 1. Layers

Paint is in layers from the first stage, and everything else in this
design is laid on one: a coat, a stroke, a decal, a varnish.

### What a layer is

A body has a stack of layers, bottom to top. Each layer has:

- a **name** ("Zenithal", "Spongechop", "Contrast: Blood Angels Red",
  "Decal: Aquila");
- a **field**: four bytes a voxel through the narrow band, sRGB colour and
  coverage, exactly the field `paint/field.rs` holds now. A layer is that
  field, more than once;
- a **blend**, which says how it lies over what is under it (below);
- an **opacity**, 0 to 1, over the whole layer;
- **visible** and **locked**.

The **active layer** is where strokes and dabs go. A one-click coat makes
a new layer above the active one, named for the coat, so it can be redone
or hidden alone. A decal makes a decal layer.

### Blends, and why the paint's kind lives on the layer

The point of layers done properly is that a layer above reads what is
under it at the moment it is drawn, not when it was painted. Change the
spongechop and the contrast over it changes with it, as on a real model.
So the blends that depend on what is under them are worked out when the
stack is put together, not baked into the layer:

| Blend | What it does | Used by |
|---|---|---|
| Normal | Covers what is under it by its coverage | Paint, metallic, primer, base coat, the zenithal, the spongechop's colours, a decal |
| Multiply | Darkens what is under it by its colour | A wash's tint, shading |
| Wash | A film with nearly no body of its own: hardly there on a flat, most of two coats deep in a crease, and run off an edge | Washes |
| Contrast | A film a full coat thick on a flat, which over white is the paint's own colour and over any other undercoat is light through both, so the undercoat's light, dark and hue show through it; a little of itself over black; nearly two coats deep in a crease and under half on an edge, where the undercoat shows as a highlight | Contrast and speed paints |
| Glaze | A thin film, a third of a contrast's coat on a flat, with more body than a contrast: it tints every layer under it, darker in a crease and lighter on an edge. A black glaze over white is a grey | Stains, inks, glazes |
| Screen | Lightens | Glows, a highlight |

A paint's kind (section 4) picks the layer's blend when a coat is made or
a paint chosen, and the user can change it.

### Putting the stack together

The renderer and the exports keep reading one colour field, as they do
now: the **composite**, which is the stack put together, brick by brick.
A stroke or a change to a layer (its blend, opacity, visibility, order)
marks the bricks it touched, and only those are put together again. So
the renderer is unchanged, the frame cost of layers is the bricks a
stroke touches, and an export bakes the composite as it bakes the one
field today.

### What comes with them

- **Undo.** A stroke records the bricks of the layer it changed, as it
  records the paint field's bricks now, with the layer named. Adding,
  deleting, reordering, merging and a change of blend or opacity are
  undo entries of their own.
- **Sculpting under paint.** Every layer is carried as the paint field is
  now: Move and Bulk carry every layer with the surface; a field brush
  leaves every layer on its voxels. Issue 82 applies to all of them.
- **The file.** The project file holds the stack. A document from before
  opens with its paint as one layer, "Paint".
- **Merging.** Merge down, and flatten (the whole stack into one layer),
  which is also what makes a stack light again.
- **Memory.** A layer costs what the paint field costs now, four bytes a
  voxel in the band, only where it has paint. A figure with eight layers
  has eight of those at most. The stack is limited (16 a body to start,
  and a setting with the other limits of issue 74), and the panel says
  how much a layer holds.

### The layers panel

In Paint's settings tab, always open: the stack, top first, each with its
eye, its name (double click to rename), its blend and opacity, and a lock.
Drag to reorder. Under it: new layer, duplicate, delete, merge down,
flatten. Pressing a layer makes it active.

### Stage 1, as built (2026-11-25)

**The stack.** `hani-core/src/paint/layers.rs`. The active layer is the
volume's own paint field, so every tool, touch, stroke record and undo
that wrote the paint before writes the active layer now, unchanged. The
other layers sit beside it. A body with one plain layer (Normal, full
opacity, shown) is exactly what a body was before: no composite, no
extra bytes in the file, nothing extra in a frame. Sixteen layers a body.

**The composite.** Put together in `Volume::drain_dirty`, brick by brick,
in the bricks anything marked dirty, before they are meshed; the mesher
reads it. Arithmetic, on the shader's own `surface * (1 - a) + p` (sRGB,
as the field stores it): for each shown layer, bottom up, with `k` its
coverage times its opacity times, for a Wash or a Contrast, how much it
pools at that voxel, the colour under it is `CLAY * (1 - a) + p`, the
layer's blend turns its colour and that into a target, and then
`p = (1 - k) p + k target`, `a = a + k (1 - a)`. How much a voxel is a
crease is the field's Laplacian there, clamped to -1..=1, and is read
only where a shown layer's blend reads the shape. The clay is the
exports' (150, 140, 130).

**What carries every layer.** Move (each layer locked and dragged with
the material, one undo for all of them), Bulk, a shift, a warp, a turn, a
resample, a copy, a split (each half keeps its own share of each layer).
A merge of two bodies takes the other body's stack, flattened, into this
one's active layer: two stacks do not line up layer for layer.

**Undo.** A stroke records the bricks of each layer it changed, by the
layer's id. A change to the stack (add, duplicate, delete, move, merge,
flatten, a name, blend, opacity, eye or lock) is one entry holding the
whole stack before it. A drag of the opacity, or a name typed, is one
entry however many messages it is, by a revision count the history
keeps.

**The file.** A section of its own, `BRKLAYR1`, after the paint's
(`paint/layer_file.rs`), written only where a body has more than one
plain layer. The paint section before it holds each body's paint as it
is seen, so a reader from before layers opens a layered file looking as
it did, as one layer. An older file opens as one layer, "Paint".

**What reads which.** The renderer, the exports (PLY colours, the
texture bake, the 3MF filament choice) and Pick from model read what is
seen. A Fill runs by the likeness of the active layer's paint.

**The panel.** LAYERS, at the top of Paint's Settings tab, with a
heading that does not fold. The stack top first: an eye, the name (the
active layer's is a field to type in; another's is a button that makes
it active), its blend, and a lock. Under it: new, duplicate, up, down,
merge down, flatten, delete, then the active layer's blend and opacity.
A hidden or locked layer takes no paint, and the status line says so.

**Tested.** Properties: whatever sequence of adds, duplicates, deletes,
moves, merges, activations, opacities, paint and flattens, the stack
stays a stack (one to sixteen layers, the active one in it, each id
once) and putting back each state before a change in reverse gives back
the first; a stack whose blends do not read the shape, flattened, is
what was seen, and a layer moved up and back leaves it as it was; a
normal layer at full coverage hides what is under it; a multiply or wash
never lightens and a screen never darkens; a contrast is lighter over a
lighter undercoat; a wash pools deeper in a crease. Worked fixtures: a
stroke goes to the active layer and its undo comes off that layer only;
a stroke on every layer undoes on every layer; what is seen is the stack
put together, and hiding a layer shows what is under it; a shifted body
and both halves of a split keep every layer; a change to the stack
undoes and redoes through the history; a stack saves and opens, a file
cut before the section opens as the seen paint, and a flattened document
writes no section; a damaged section is refused at every length; Move
carries both layers of a two-layer body and one undo takes both back.
The application, by its messages: a coat goes on the active layer and
each undoes; a locked or hidden layer takes no paint; an opacity drag
and a typed name are one undo each; up, down, merge and flatten, and
their undos; a mask holds paint off a layer. On the screen: a red base,
a glazed blue layer over it, and the eye taking the blue off again.

**Not done in this stage.**

- Drag to reorder: Up and Down buttons instead.
- Double click to rename: the active layer's name is a field instead.
- Each row's own opacity: the active layer's is under the list.
- How much a layer holds, on the panel; and the limit of sixteen as a
  setting with the other limits of issue 74.
- A merge down or a flatten keeps a Wash or a Contrast at no crease: the
  pooling is lost, as merging a live effect in a painting program loses
  it.
- A merge of two bodies brings the other's stack flattened, not as
  layers.
- What the composite costs a frame is not measured: the build machine
  has no graphics card. By arithmetic it is a pass over the 32,768 voxels
  of each dirty brick for each shown layer with paint there.
- Painting by filament slot is not on layers (open question 8).

### Glazes, washes and contrasts as films, as built (2026-11-27)

Asked for by the maintainer: *"I want you to dig around the paint engine
and fix it. It's been a mess for a while. I don't know if we need to jump
to some PBR rendering to get the quality I want. Mostly I want contrast
paints and glazes to work properly tinting / covering paint underneath."*
And the same day: *"The contrast paints and glazes need to pool more
around details. The default AO level I think needs to be higher."*

**What was wrong.** The three blends that are seen through each had
arithmetic of its own, on sRGB values, and none of them was a film of
paint:

- A **wash** multiplied what was under it by its colour.
- A **contrast** laid its colour scaled by how *light* what was under it
  was, and never read its hue: a blue contrast over a yellow undercoat
  stayed blue.
- A **glaze** took only the hue of its colour (the colour over its
  brightest channel) and then gave back half the lightness it had taken,
  so a dark glaze over white came out pale: the charts' black, (30, 25,
  22), over white was (255, 240, 232), a peach, and a pure black (188,
  188, 188), lighter than a mid grey. Worked out with the old rule's
  arithmetic.
- And a glaze was also a **way of laying paint**, the *Glaze* button, that
  tinted only the paint already on the active layer, in place, and over a
  voxel that layer had nothing on laid half a coat of the clay so tinted.
  On a layer over a base coat, which is how anyone glazes, that half coat
  *covered* the base coat. That is the heart of "glazes do not tint what
  is underneath".

Seen first in pictures of the arithmetic, made by the ignored test
`charts_of_the_paints` (`app/paint_preview.rs`): eight paints as a glaze,
a wash and a contrast over ten undercoats, each across a cell from an
edge to a crease, and each kind of paint on the slapchopped ball. Before:
the glaze rows were flat, with no edge or crease at all, and pastel over
the light undercoats; over the black undercoat every glaze and contrast
was black; the Stain balls were bright, saturated and flat, the
slapchop's dark and light gone under them.

**The film.** One model for all three (`paint/layers.rs`, `Film`), in
linear light. A film of pigment over what is under it does two things:
it **tints**, light going down through it, off what is under it and back
up, by Beer and Lambert; and it **covers**, by the body of its pigment,
which sends some light back before it reaches what is under it. A coat
of thickness `t`, body `b` and colour `colour` (what one coat looks like
over white, which is what a pot of contrast paint is sold by), over
`under`:

```text
hidden = 1 - (1 - b) ^ t
seen   = (1 - hidden) * under * colour ^ t  +  hidden * colour
```

The thickness is the kind's own on a flat, more in a crease and less on
an edge, by the crease the occlusion gives (`crease` from -1, an edge, to
1, shut in):

| Film | On a flat | More in a full crease | Less on a full edge | Body |
|---|---|---|---|---|
| Glaze | 0.35 | 0.7 | 0.15 | 0.15 |
| Wash | 0.2 | 1.5 | 0.15 | 0.05 |
| Contrast | 1.0 | 0.9 | 0.55 | 0.12 |

A colour with nothing in a channel is taken to pass 0.002 of it, in
light, so that it still has a thickness to be thinner at on an edge.

Less than a full coat (a soft brush edge, half the opacity) is that share
of the way from what is under it to a full coat, as every other blend is
put together; at a full coat it is the film exactly.

Some of what that gives, worked out with this arithmetic and not
measured: the charts' black glaze over white is (126, 120, 116) on a
flat, (27, 22, 19) in a full crease and (171, 166, 164) on an edge, and a
pure black glaze (92, 92, 92). The charts' red contrast, (150, 20, 25),
over white is itself on a flat, (107, 5, 7) in a crease and (199, 90, 96)
on an edge, and over black (54, 3, 4): a little of itself, where the old
rule gave nearly black. The charts' blue contrast over their yellow
undercoat is (27, 40, 60), what both let through, where the old rule
gave (45, 57, 114), a blue.

**A glaze is a layer's blend and nothing else.** The *Glaze* way of
laying paint is gone from the core (`Mode::Glaze`, its tint and its thin
coat over bare clay), and with it the *Keeps light* setting, which was
the glaze stroke's share and was never kept in a settings file. A stroke
lays as *Paint* or *Erase*. The three buttons stay, and **the layer
follows the brush**: *Paint* covers and wants a Normal layer; *Glaze*
tints and wants a Glaze layer; the *Wash* and *Contrast* touches want
their own; *Erase* takes paint off the active layer whatever it is, and
changes no layer. When a way of painting, a touch or a paint of the rack
is chosen, an empty unlocked active layer takes the blend wanted, and one
with paint on it gets a new layer over it that has it, one undo step; a
layer that has it already is left as it is, metal or not
(`suit_the_layer_to_the_brush`, `app/layers.rs`). A stain from the rack
puts the button to *Glaze*; any other paint puts a *Glaze* back to
*Paint*. *Glaze* chosen while a wash's or a contrast's touch is in hand
puts the touch back to *Loaded*, as a plain paint from the rack does, so
that the button pressed is the brush. (*Paint* did the same until
2026-11-28, and that was a fault: a contrast paint erased with and then
painted with again went on as a plain paint, its *Contrast* button
unlit, while its designer still said it goes on as a contrast. The
maintainer: "I don't think paint variety is setting the correct buttons
in the paint view". *Paint* now leaves the touch be.) And the touch lit
is what the paint in hand will do: *Loaded*, *Wash* and *Contrast* are
one way of touching told apart by the layer's blend, so of those three
the active layer says which is lit (`Hani::touch_in_hand`), whether the
layer was chosen by hand, put back by an undo, or is another body's. A
Varnish layer is
left as it is by *Paint* and by an ordinary touch, since a stroke on it
lays its finish; a paint taken up from the rack moves off it. The button lit follows a layer chosen by hand in LAYERS: *Glaze*
on a Glaze layer. This also mends a second trap: after a wash or a
contrast, choosing an ordinary touch went on painting on the wash's or
the contrast's layer, so paint came out as a film and did not cover.

One thing changes on purpose that was meant before: a drybrush chosen
after a contrast paint now goes on a Normal layer. A contrast
drybrushed is a layer set to Contrast by hand in LAYERS.

**Pooling.** A glaze pools now too, less than a contrast, as asked. The
default *Pooling* is 2.25, from 1.5 (`occlusion::POOLING`); a value the
user has set and kept in `paint.conf` is kept. A Glaze layer is now one
whose look reads the shape, so a merge down or a flatten keeps it at no
crease, as a wash's and a contrast's already were.

**Tried and dropped.**

- The glaze's history: first a plain multiply at full strength (a red
  over a mid grey was a dark brown; the maintainer: "just seems to make
  everything darker without the color taking effect"), then the lightness
  under it kept channel by channel (a dark blue over white went cyan),
  then a film of the hue alone giving back half the lightness (a black
  glaze over white pale peach). What was wrong with the first was its
  thickness, not the idea: a glaze is a *thin* film, a third of a coat,
  and has some body.
- A film with no body, Beer and Lambert alone: a contrast over black is
  then exactly black, and a glaze can only ever darken.
- Laying less than a full coat as a thinner film, which is the exact
  physics: the target then has to be extrapolated where the coverage is
  small, and leaves the gamut. Less coverage is instead that share of the
  way to the full coat, which is monotone and exact at a full coat.
- Glazes that do not pool: asked for otherwise by the maintainer the
  same day.

**Is a physically based renderer needed?** My finding, not the
maintainer's: no, not for this. What was wrong was the arithmetic by
which one paint lies over another, and that is worked out on the CPU, in
`composite_voxel`, before the renderer sees a colour. A physically based
renderer would have drawn the same wrong colours well. Where one would
earn its place is metallics, gloss and varnish, which today are a matcap
and a highlight in `hani-gpu/src/shaders/sculpt.wgsl`; that is a separate
piece of work, not started here.

**Tested.** In the core, worked fixtures: over white a full coat of a
contrast on a flat is its own colour to two levels; a contrast over a
yellow and over a blue as light as it differ by more than 30 levels in a
channel (the old rule made them the same); a black glaze over white is
below a mid grey and grey; a contrast over black is not black and less
than half as light as over white; a glaze, a wash and a contrast are
deeper in a crease than on a flat. Properties, over any colours: a film
never makes a channel lighter than both the undercoat and the paint are
in it, to two levels; over an undercoat lighter than the paint every film
is darker in a crease and lighter on an edge than on a flat, to a level a
channel; less coverage is less of the film, each channel between the
undercoat and the fuller coat. In the application, by its messages:
*Glaze* over a painted body makes a Glaze layer over it, a stroke there
leaves the layer under it the same to the byte and makes what is seen
bluer with the grey still showing; *Paint* after it makes a Normal layer
that covers; over an empty layer the layer itself takes the blend and
gives it back; each layer change is one undo step and undo takes them
back; after a wash or a contrast an ordinary touch covers; a stain from
the rack puts the mode to *Glaze*; *Erase* changes no layer whatever
touch is chosen and takes paint off the active layer only; the button
lit follows a layer chosen by hand. The pictures, after: the glazes
graduate from edge to crease; the black glaze over white is a grey; over
the black undercoat a contrast is a dark version of itself; the blue
contrast over the yellow goes from an olive, (90, 96, 52), at its edge to
a dark blue, (10, 21, 74), in the crease; the Stain balls show the
slapchop through a tint, deep in the creases. Read off the picture: over
the near-black undercoat a contrast is lighter in a crease than on an
edge, the red (72, 5, 7) against (38, 2, 3), because more of its body
lies there. Over an undercoat lighter than the paint, which is how a
contrast is used, the crease is the darker.

**Not done.**

- Seen only in the charts, not in the application's window: the desktop
  session was locked.
- A channel a paint has nearly none of (below about 16 levels) comes out
  up to 7 levels light over white, by the 0.002 the film is taken to
  pass: a pure black contrast over white is (7, 7, 7), worked out.
- What the occlusion costs for a Glaze layer, which now reads the shape,
  is not measured; it is the same pass a wash's costs.
- A glaze laid by the old *Glaze* stroke is in its layer's colour and
  stays as it was laid. A Glaze layer in an older document now pools, so
  it is darker in its creases than it was.
- Metallics, gloss and varnish under a physically based renderer: above.

## 2. The paint index

### The data

The miniature-paints repository is MIT licensed (copyright 2022 Rick
Fleuren), so it can be bundled with credit. It is one markdown table a
brand: name, a product code for some brands, the product line ("Set"),
and the colour as red, green, blue and hex.

Counted from a clone on 2026-11-25: **11,443 rows from 34 brands**, every
row with a readable colour. 1,534 of them are Pantone and RAL, which are
colour references and not paints; that leaves **9,909 hobby paints**.

The index is generated at build time from the tables into a compact file
shipped with the application (a script under `scripts/`, rerun when the
tables change; the tables are not fetched at run time). Each entry:
brand, line, name, code, sRGB, kind (below), and flags (airbrush ready,
spray, discontinued, triad role).

### Kinds

The user asked for washes, stains, regular paints, metallics and
contrast or speed paints. The tables do not say which is which; the
product line usually does, and the name the rest of the time. A first
pass of the rules, run over every row:

| Kind | How it is told | Count |
|---|---|---|
| Paint (opaque) | Everything not below | 7,049 |
| Air (opaque, thinned for an airbrush) | Line says Air, Model Air, Game Air, Airbrush | 911, and 65 metallic |
| Metallic | Line says Metal, Metallic, Alchemy, Liquid Gold, Pearl, Glitter, Chameleon; or the name says gold, silver, steel, iron, bronze, copper, brass, chrome, alloy, mithril, pewter and the like, less a list of exceptions (Steel Legion Drab, Ironjawz Yellow, Golden Yellow, Pearl Skin...) | 790 |
| Contrast / speed | Line says Contrast, Speedpaint, Xpress, Instant Colors, One-coat | 274 |
| Wash | Line says Wash, Shade, Quickshade, Tone, Dipping Ink, Wash FX; or the name says wash | 219 |
| Spray | Line says Spray, Aerosol | 216, and 46 metallic |
| Primer | Line says Primer, Undercoat | 110 |
| Stain (ink, glaze, transparent) | Line says Ink, Glaze, Transparent, Candy, Inktensity, Intensity, Clear | 106 |
| Effect | Technical, Weathering FX, Soil Works, Special FX, texture | 92 |
| Dry (for drybrushing) | Citadel's Dry line | 30, and 1 metallic |
| Reference | Pantone, RAL | 1,534 |

Two traps the first pass fell into, and the rules now avoid:

- **Foundry's "Shade" is not a wash.** The Foundry Paint System sells
  three opaque paints a colour: Shade, Base and Light. Read as washes, 114
  opaque paints were misfiled. The index keeps Foundry's triad role as a
  flag instead, which is useful: it is a ready-made dark, middle and light
  for a spongechop or a zenithal.
- **"(blue Shade)" is a pigment.** Golden's and Liquitex's "Phthalo Green
  (Blue Shade)" names a variant of the pigment, not a wash. Only "wash" in
  a name counts.

The rules are a heuristic and will be wrong somewhere. The index carries
an **override table** (brand, line, name, kind) for the cases found, and
the user can change a paint's kind in their own rack. The classifier is
`scripts/paint_index.py`, committed with this design.

### Search

- **By name, brand, line and code**, forgiving: words in any order,
  prefixes, small misspellings. "khorne" finds Khorne Red; "70.950" finds
  Vallejo Black.
- **By kind and brand**, as filters beside the search field.
- **By colour.** Pick a colour (a swatch, a hex code, or the eyedropper
  on the model) and the index lists the nearest paints by a perceptual
  distance (OKLab, or CIEDE2000; see the questions), with the distance
  shown. This is also "what do I own that is closest to this".
- **Equivalents.** From any paint, its nearest equivalents in the other
  brands.

## 3. Racks

A rack is a set of paints a user controls: a name, an ordered list of
paints, and which of them are on the keys 1 to 8.

- **Racks are the user's.** Create, rename, duplicate, delete. Several
  are kept ("My Citadel shelf", "Necron army", "Skin tones") and one is
  the **rack in hand**: P in Paint brings it up at the pointer, keys 1 to
  8 pick from it, and its swatches fill Paint's library.
- **Swap racks** from a list at the top of the library, or from the P
  palette, in one click.
- **Add paints** by searching the index and pressing add, or by dragging
  a result onto the rack. Reorder by dragging. Remove from the rack,
  which leaves the index alone.
- **Custom paints.** A colour of the user's own: a name, a colour (hue,
  saturation and value, hex, or picked off the model), a kind (the same
  kinds as the index), and a finish. Saved in the rack it was made in,
  and copyable to others. A custom paint can be made from an index paint
  ("like Retributor Armour, but warmer").
- **Kept as files**, one a rack, in the data directory beside the
  brushes, so a rack can be handed to someone. A document keeps the
  paints it used (the colour and the kind, with the name), so a model
  opens with its paints on a machine that has none of the racks.
- **The keys 1 to 8** pick the rack's first eight, or whichever the user
  put on them (`app/keys.rs`, extended to Paint).

The slot recipes stay for filament printing. A rack paint can be turned
into a recipe (base colour, and for a wash or contrast the wash
settings) when a model is to be printed in filaments.

### Stage 2, as built (2026-11-25)

**The index.** `assets/paints/index.tsv`, 11,443 lines and 660 KB,
generated by `scripts/paint_index.py` from commit `22791a6` of the
tables, with their MIT licence beside it and a README crediting them.
It is built into the application and read the first time it is asked
for (`crates/hani-app/src/paint_index.rs`). The override table is
`scripts/paint_overrides.tsv`; it starts with three Citadel metallics the
rules filed as paint because their names do not say metal: Retributor
Armour, Screaming Bell and Ironbreaker. An airbrush or spray metallic is
filed as Metallic with its `a` or `s` flag.

**Open questions 1 and 2, taken this way.** Pantone and RAL are in the
index as the kind Reference, searched only when that kind is chosen.
Colour distance is OKLab's: the reference, CIEDE2000, costs several times
as much a pair, for no change in which paint comes first that matters
here.

**Search.** By name: words in any order, each the start of a word of the
name, brand or line, or part of a code ("70.950" is Vallejo Black), or
from four letters a word one slip away (a letter wrong, missing, extra or
two swapped: "khrone" finds Khorne Red). An exact name first, then a name
that starts with what was typed, then all the words in the name, then the
rest. By colour: the paints nearest the colour in hand, with the distance
shown in hundredths. A kind and a brand narrow either. Equivalents in
other brands are the colour search after a paint is tried: there is no
separate list.

**Racks.** `crates/hani-app/src/app/rack.rs`. Made, renamed,
duplicated, deleted and swapped at the top of Paint's library, which is
now the rack: its swatches (the first eight with their key on the
tooltip), the chosen paint with Up, Down and take off, Add paints (the
search, each result tried by pressing its name and put on by its plus),
and New colour (the colour in hand, a name and a kind; since moved into
the paint designer, below). Each rack is a
file, `racks/<name>.rack` in the data directory; which is in hand is
`rack.conf` in the settings. A first run has a Starter rack of twelve
Citadel paints, a wash and a contrast among them. The fixed range of
swatches the colour brush had is gone; the rack is in its place.

**Keys and P.** In Paint, painting in colour, the keys 1 to 8 pick the
rack's first eight, and P brings up the rack over the touches. Painting
by filament slot, the keys are the touches as before.

**The kind chooses the blend.** Choosing a paint takes its colour, and
if its kind wants another blend than the active layer's (a wash, Wash; a
stain, Glaze; a contrast, Contrast; anything else, Normal), an empty
active layer takes that blend, and one with paint on it gets a new layer
of that blend over it, named for the paint. One undo entry.

**Tested.** Properties: a search for any paint's exact name finds a
paint of that name first; the nearest paint to any paint's colour is no
distance from it and each after is no nearer; distance is symmetric and
none from itself; any rack written to its file reads back as it was.
Worked: the whole index reads and has the design's counts; the design's
examples ("khorne", "70.950", "nuln oil", a slip, words out of order)
find their paints; references only when asked for; a kind and a brand
narrow; racks kept as files come back, a rename is one file, a delete
is gone; the starter rack is whole. The application by its messages:
key 3 picks the third paint; a wash makes an empty layer a wash and a
painted one gets a wash layer named for it, which is one undo; racks
made, filled, a paint on once, a colour of the user's own by its name,
ordered, emptied, swapped, duplicated and deleted down to one; a paint
tried is not put on. On the screen: the rack, the search by name and by
colour, and a wash's tooltip and the layer turning to Wash.

**Not done in this stage.**

- Dragging a result onto the rack, and dragging to reorder: buttons.
- A custom paint's finish, and making one from an index paint by
  changing it ("like Retributor Armour, but warmer"): the colour in hand
  is named instead, which can be an index paint's after trying it.
- Copying a custom paint to another rack, except by duplicating the rack.
- A document keeping the paints it used.
- The keys put on other paints than the rack's first eight.
- Turning a rack paint into a filament recipe.
- A user changing a paint's kind in their rack.

## 4. How each kind of paint lays

The kind is not only a label: it decides how a paint goes on, and which
blend its layer takes (section 1). The user can still change either.

| Kind | Coverage | Into recesses | Off edges | Finish |
|---|---|---|---|---|
| Paint, Air | Opaque, builds in one or two coats | No | No | Matte |
| Metallic | Opaque | No | No | Metallic |
| Wash | Thin over flats | Pools in creases, by the cavity | Runs off | Satin (most washes dry with a sheen) |
| Stain | A thin film of its colour over everything: what is under it shows through, tinted | Pools, less than a contrast | A little thinner | Gloss to satin |
| Contrast / speed | A film: its own colour over a white undercoat, the two together over a colour, a little of itself over black | Pools strongly | Thins on edges, so the undercoat shows as a highlight | Satin |
| Primer | Opaque, one coat | No | No | Matte |
| Effect | As paint, flagged | | | As made |

The contrast blend is what makes a spongechop or a zenithal under it
worth doing: light goes through its film and back off what is under it,
so the undercoat's light and dark, and its hue, show through.

## 5. Tools

The Paint mode's rail becomes: **Brush, Airbrush, Sponge, Decal, Fill,
Mask, Measure**, with Brush the default (painting is still what Paint
does when nothing else is chosen).

### Brush sizes

Named presets with real sizes, in millimetres on the model, which a
painter will know by their brush: **Detail** 0.3, **Fine** 0.6,
**Standard** 1.2, **Base** 2.5, **Large** 5. Each also keeps a falloff
and a flow; a user can change them and add their own, as Sculpt's brushes
are kept. The drybrush has its own three: small, medium, large.

### Airbrush

Paint sprayed rather than laid:

- **A cone from the view.** Each frame the button is held, paint lands
  on what the cone from the pointer reaches, more at the middle (a soft,
  Gaussian spot), less where the surface turns away from the spray.
- **Builds with time.** Holding it still darkens a spot; a quick pass
  barely tints. Flow per second, and pen pressure as flow.
- **Distance.** The spot's size follows how far the surface is from the
  camera's near plane, as moving an airbrush away widens its spray.
- **Overspray**, a faint wide halo, can be turned off.
- Respects the mask, so a stencil is the mask.

### Stage 3, as built (2026-11-25)

**Sizes.** A row under Radius in Paint's Brush section, and on the P
palette: Detail 0.3, Fine 0.6, Standard 1.2, Base 2.5 and Large 5, and
with the drybrush in hand its own Small 1.5, Medium 3 and Large 6. The
numbers are the brush's **radius** in millimetres, the number the Radius
control already shows, so a size and the slider agree. The one the radius
is, is lit. A size sets the radius and nothing else: the falloff and
flow kept with each, and sizes of the user's own, are not done.

**The airbrush** is a sixth touch, beside Loaded, Wash, Drybrush, Sponge
and Fill, in colour only (`crates/hani-core/src/paint/spray.rs`,
`crates/hani-app/src/app/airbrush.rs`). The rail is not changed in this
stage: the touches are where a way of laying paint is chosen today, and
moving them all onto the rail is one change, not six.

- Each frame the button is held, and at each move of the pointer, it
  sprays for the time since it last did, at the pointer, along the view:
  a Gaussian spot round the line from the camera through the pointer,
  less where the surface turns away, nothing on a surface behind the one
  it meets. So a spot held still fills in and a quick pass barely tints.
  Between two moves further apart than half a spot, the time is shared
  out along the way: sprayed only at each event, a quick sweep left a row
  of dots on the screen.
- **Flow**, in coats a second at the middle of the spot (0.1 to 4, 1 to
  start), times the pen's pressure.
- **Distance**: the spot is the brush's radius where the surface is as
  far from the camera as the point the camera turns about, and wider in
  proportion further away (a quarter to four times).
- **Overspray**, on to start: a halo a twentieth as strong reaching twice
  as far.
- The mask holds it off, so a stencil is the mask; a hidden or locked
  layer refuses it; the whole hold is one undo.

**Tested.** Properties: the spot is strongest at its middle and never
stronger further out. Worked: held still it lays more than a quick pass;
the far side of a ball takes nothing; the mask is a stencil; overspray
reaches further. The application by its messages: a press lays paint,
held it builds, let go it stops, and the hold is one undo; the middle of
a sweep wider than the spot takes paint; painting by slot has no
airbrush; a size sets the radius. On the screen: a spot held two and a
half seconds, a slow sweep, a quick one, and the size row.

**Not done in this stage.** The rail of tools (Brush, Airbrush, Sponge,
Decal, Fill); sizes of the user's own, with a falloff and a flow each;
the airbrush's own spot shape beyond the Gaussian; a measured cost of a
spray on a large spot (the build machine has no graphics card; by
arithmetic a spot of radius r looks at a box of (2.5 r / voxel)³ voxels
with overspray on, about 110,000 for a 3 mm spot at 0.25 mm voxels).

### Sponge, as a sponge works

Today's sponge lays specks over the brush's disc. A sponge on a figure
does more than that, and the technique this design follows is the
spongechop, which is the slapchop done with a sponge:

1. a dark undercoat everywhere;
2. a mid value dabbed on with a torn foam sponge, blotted nearly dry, so
   it catches the raised areas and the tops of forms and misses the
   recesses;
3. a light value dabbed the same way, on less of the surface: the
   highest, most upward facing parts;
4. a translucent contrast paint over all of it, which takes its light and
   dark from what is under it.

So the reworked sponge:

- **Prefers what stands up.** A speck lands with a chance that grows
  with how convex the surface is and how high it is above its
  surroundings, and falls in recesses (the cavity). A "reach" setting
  says how far into a recess it may go.
- **Prefers what faces the light**, optionally: a direction, as the
  zenithal has, so dabs land more on top faces.
- **Builds with dabs.** Each dab adds specks; the same spot dabbed again
  fills in, and the edge between covered and bare stays broken.
- **Speck size and density** as now, and a pattern: fine foam, coarse
  foam, torn edge.

## 6. Stamps and decals

A picture dabbed onto the model, as a waterslide decal or a stamp is on a
real one, and then painted over or washed like anything else.

- **Dabbed on.** Press where it goes, drag to size and turn it, as
  Sculpt's stamps are placed; it is projected along the view onto the
  surface, and wraps the surface it lands on. Each dab is one undo entry.
- **On a decal layer.** A dab goes on the active layer if it is a decal
  layer, or makes one ("Decal: Aquila") above the active layer. Layers
  above it paint over it; a wash layer above it runs into its recesses
  and stains it; a varnish over it hides its edge, as matte varnish over
  a glossy decal does.
- **Two kinds of picture:**
  - a **decal** keeps its own colours (a picture with transparency:
    insignia, numbers, freehand, eyes, tattoos);
  - a **stamp** is a stencil laid in the paint in hand: dark is paint,
    light is none, grey is part (hazard stripes, camouflage, runes,
    patterns).
- **Its edge**: hard, as a decal's film; or soft, faded over a share of
  its size.
- **A decal has a finish**: a fresh decal is glossy, as a real one is,
  until a varnish layer over it says otherwise.
- **Where pictures come from**: a set that comes with the application, a
  folder of the user's own, and any picture taken in, kept as the brushes
  are.
- **The mask** limits a dab, so a decal can be kept off a part.

### Stage 5, as built (2026-11-25)

A seventh touch, **Decal**, in colour only (`paint/decal.rs` in the core,
`app/decal.rs`). The touches are laid out three, two and two: four to a
row clipped "Wash", and three, three and one left Decal alone on a line.

- **Dabbed on.** Press where it goes; drag away to size it (the picture
  is twice as wide as the drag, at the depth of the point pressed) and
  round to turn it. It is dabbed again at every move, over the paint as
  it was before the stroke, and a voxel the last dab reached that this
  one does not is given that paint back, so the drag shows it as it will
  be and what is left is one dab. A click dabs it at the brush's size,
  unturned.
- **Projected along the view.** The picture lies square to the view
  through the point pressed and is carried onto the surface it meets,
  within half its width in front or behind, fading out as the surface
  turns from the view.
- **On a decal layer.** The active layer if its name starts "Decal", or
  a new one over it, "Decal: Star" and so on. The new layer and the dab
  are one undo entry (`LayersAdded` and the stroke in one `Entry`, which
  undoes in reverse).
- **Decal or stamp.** Any picture can go on as either: a decal in its
  own colours by its own alpha, a stamp as a stencil in the paint in
  hand, dark being paint. Choosing a built-in picture chooses which it is
  made for.
- **Its edge**: *Soft edge*, a share of its size, none to start.
- **Pictures**: six that come with the application, drawn in code: three
  decals (Star, Eye, Roundel) and three stamps (Hazard, Camo, Dots); and
  *Picture…*, which takes in any PNG or JPEG and keeps a copy in
  `decals/` in the data directory, read back at every start.
- **The mask** keeps a dab off, as it keeps a brush off.

**Tested.** Properties: a soft edge only ever fades, and a full turn
lands every point where it was. Worked: a decal lays its own colour on
the surface it meets and not on the back of the ball or outside the
picture; a stamp lays the paint in hand where the picture is dark; a
smaller dab in the same stroke gives back what a larger one took, and
the dab is one undo; the mask keeps a dab off; every built-in picture has
something in it, the stamps both dark and light; the star has five
points. The application by its messages: a dab makes "Decal: Star", a
longer drag covers more, the layer and the dab are one undo, and a
second dab goes on the same layer; a built-in stamp is chosen as a
stamp; a picture taken in is chosen; the edge is held to its range. On
the screen: a star dragged larger and turned, which showed four points
where five were drawn (the angle's fraction kept its sign; fixed, and
tested), and a hazard stamp in red.

**Not done in this stage.** A decal's own finish (glossy until varnish),
which waits for varnish; a decal layer as a kind of its own rather than
a name; the pictures shown as pictures on their buttons; removing a
picture taken in, except from the directory; turning by a second press
rather than the drag's direction.

### After use: a decal previewed while it is dragged (2026-11-25)

The maintainer found a decal slow as it grew, and asked whether it could
be drawn as a decal before it is pressed into the layer. It was dabbed
again at every move of the drag, and a dab asked every voxel of the cube
round the picture, solid and empty alike, with the trilinear gradient:
the cost grew with the cube of its size.

**Drawn, then laid.** While the button is down the dab is drawn over the
model and not laid: a grid of 48 by 48 over the picture, each corner cast
along the view onto the surface and lifted a voxel toward the eye, each
cell in the colour the dab would lay there (`Hani::decal_preview`).
When the button comes up it is laid once, on its decal layer, in the
stroke whose entry the layer joins (`Hani::set_the_decal_down`, called
from the end of a stroke).

**A dab a brick at a time.** `Volume::dab` passes over a brick that holds
no surface whole, works out the rest across every core, and takes the
normal by six lookups, as the airbrush does.

| A decal across | One move, before | One move, after | Laid on release, after |
|---|---|---|---|
| 4.5 mm | 3.4 ms | 2.8 ms | 4.9 ms |
| 11 mm | 15.0 ms | 7.3 ms | 9.1 ms |
| 21 mm | 57.6 ms | 10.8 ms | 12.9 ms |
| 41 mm | 261 ms | 15.5 ms | 27.4 ms |

Measured by `what_a_decal_costs` (application, release build, ignored),
on the build machine, which has no graphics card: what one adds to draw
the preview was not measured.

Tests: the dab and its layer are still one undo, and a dab dragged three
times as far is larger; a point of the picture put on the plane comes
back as the same point (a property, which the preview is laid out by).
On the screen: a star dragged out, drawn while the button was held and
laid when it came up, its points within a few pixels of the preview's.

Not done: the preview is drawn on the surface as it is, so it does not
show a soft edge's fade or what the mask holds off; it is coarser than
the dab, 48 cells across whatever its size.

### After use: what a drybrush would catch, shown under the brush (2026-11-25)

The maintainer asked for drybrushes to "show how high you are above a
surface so you can see what parts you are gonna hit", and then for an
indicator rather than a full preview if a preview cost too much.

A drybrush here is not held at a height: it catches what stands up into it
by as much as its *Catch* says, from the sharpest edges at the least to
every raised form at the most (`paint/touch.rs`, `Drybrush::amount`). A
ring drawn at a height would show a rule the brush does not follow. So
what is shown is its answer: with the Drybrush touch, the pointer over
the model and no button down, each point of the surface under the ring
that a stroke would leave paint on is tinted in the ring's orange, the
more it would take the stronger, asked as a stroke asks it with a full
load and no direction of travel (`Volume::drybrush_would_catch`,
`app/dry_preview.rs`). Moving *Catch* moves what is tinted.

It is not too dear for a pointer move: `what_the_catch_costs` (release,
ignored) on the edge of a box, 0.13 ms at a 2 mm brush, 1.1 ms at 5 mm,
5.7 ms at 10 mm, on the build machine, which has no graphics card.

Tests: on a cube the edge shows and the middle of a face does not, and
more catch never shows less; in the application, over a box's edge
something is tinted and more catch tints no less, over the middle of a
face nothing is, and with another touch nothing is. On the screen: a box
inserted on the ball, its top edge tinted under the ring and its faces
not.

Not done: the bristles' streaks and the side a stroke travels toward are
not in what is shown (it is the middle of both), and a smooth ball, which
stands up nowhere, shows nothing, as a drybrush catches nothing there.

### The sponge's, beside it (2026-11-28)

The Sponge touch is shown the same way. Each point under the ring is
tinted by the share of it the sponge would cover (`Sponge::share`, asked
by `Volume::sponge_would_catch`): its *Covers* on a flat facing the light,
more on an edge by as much as *More on edges* says, less in a recess, and
less on a face turned from the light by as much as *Toward the light*
says. Where each speck falls is drawn from a seed each stroke takes
afresh, so the specks themselves cannot be shown before the stroke, and
the share they will cover is.

A sponge tints the whole ring, where a drybrush tints a few edges, and on
a screen the drybrush's squares, a little wider than a voxel, stacked
their tint until every share looked the same. The sponge's squares tile,
and its tint ramps from a fainter floor (`app/dry_preview.rs`). On the
ball, with *Toward the light* at one and the light overhead, the tint fades
from top to bottom of the ring (its blue channel 45 below the clay at the
top, about 20 at the bottom, read off the screenshot) and ends short of
the ring's foot.

Tests: on a cube a flat shows its density, an edge shows more with *More on
edges* at one than at nought, and the face from the light shows nothing
when the sponge wants the light wholly; in the application, the lit face
of a box is tinted and the face from the light is not.

Not done: the preview of a smooth sponge is the same as of any other, its
share being the coat it lays.

### Ghosts, holes and the ring (2026-11-29, issue 240)

Found by the maintainer with the sponge's preview: squares "detected by
the sponge" in a sheet and a spike in mid air between soft-joined spikes,
where the model has nothing; "missing squares which should be hit" over a
dome; and "the brush cursor doesn't always project to the surface", the
ring in spikes and off the surface.

The mesher draws the surface only where the stored value changes sign
along a lattice edge, through each edge's **crossing** (where the line
between its two values is nought; a voxel holding exactly nought beside one
inside is a crossing too, as every voxel of a face on a lattice plane is),
with a vertex in each cell whose corners are not all on one side and a quad
round each crossed edge. The preview took for the surface every voxel whose
stored value was within half a voxel of nought, and drew a square a voxel
across a step of that value down the unit gradient, turned its own way.
Three faults came of it:

* **Ghosts.** A soft join lowers the field toward nought and not through
  it: in the gap between two shapes added (`BoolOp::apply_soft`: two
  surfaces `d` voxels away either side give `d - soft / 4`, so at the
  insert brush's default soft join of three voxels the middle of a gap a
  voxel and a half to two and a half wide reads under half a voxel;
  arithmetic), and in a thin skin left by a soft cut. Measured on two
  soft-joined rods (`surface.rs`): 56 of the half layer's squares more than
  a voxel from any crossing along 24 voxels of rod; in the application, 6
  from five balls set down close together on the ball and joined, and 7
  from eight strokes of Inflate at a 5 mm brush.
* **Holes.** Where the field is steeper than a distance, a column of voxels
  steps over the half layer. Measured in the application, eight strokes at
  full strength on the ball and the census of the box round them
  (`app/ghost_tests.rs`), crossings with no square of the half layer within
  a voxel, at brushes of 0.5, 1, 2 and 5 mm: Draw 90, 912, 1,116 and 220;
  Clay 77, 575, 714 and 822; Inflate 173, 720, 672 and none; Move none,
  none, 9 and 63; Flatten 77 at 5 mm; Smooth and Pinch none. A ball's
  distance times 2.5, 3 and 4: 144, 288 and 576 (the reviewer's count).
* **Gaps and scales, on any field.** Seen on a screen by the lead on
  2026-11-30, on the opening ball (a true distance) and over three horns
  set down on it: the squares overlapped in zigzag rows with gaps between
  the rows, and on the horns stood off the surface like scales. A square a
  voxel across at a point of a tilted surface cannot tile it: the surface a
  column of voxels stands for is wider than a voxel by one over the cosine
  of the tilt (arithmetic), so rows open, and each square's own turn makes
  them overlap. Measured through the application against the mesh
  (`the_preview_is_the_mesh_under_the_ring`, seven points of each triangle
  wholly under the ring): on the opening ball 220 to 284 of 5,600 to 5,775
  points no square covers; on rods' tops 82 of 763; on balls at 2.5, 4 and
  8 times a distance 295 to 569 of 665 to 840; and squares 0.91 of a voxel
  off the mesh over a soft add's gap, 4.52 over a soft cut's skin, 3.50 over
  a ball at an eighth of a distance, 1.15 at the edge of a box on the
  lattice's planes. A first try (pull request 248, rounds one and two)
  moved the squares onto the crossings, which took away the ghosts and
  holes and left the gaps and scales.

**The preview is the drawn surface itself** (2026-11-30): the mesher's own
triangles under the ring, from the mesher itself a brick at a time
(`Volume::brick_surface`: the gates, the gather and the surface nets
`mesh_brick` runs, before any paint, mask or cut is put on, of only the
part of each brick under the ring), each corner tinted by what a stroke
would leave there. So there is no ghost, no hole and no gap by construction:
the triangles shown are the mesh's, to the bit, and every triangle of the
mesh under the ring is shown. What a corner shows is what one dab at the
pointer leaves, set down as a press sets down the first stamp of a stroke,
asked as the stroke asks it (`PaintStroke::stamp_symmetric`): voxel by voxel
at each voxel's step down the gradient, the brush's falloff and pressure
(`stroke::dab_reach`, the stroke's own sweep), the mask, the pattern, what
the ball catches and the paint's opacity; at the eight corners of the
vertex's cell, blended by where the vertex is in the cell as the mesh
blends paint (`PaintField::rgba_weighted_at_cells`). A sponge's specks fall
where a seed each stroke draws afresh puts them, so for a speckled sponge
what is shown is what they leave on average (`Sponge::expected`, worked out
over specks falling evenly, arithmetic). Until the third review of pull
request 248 the falloff and the opacity were left out, as they were on
main: the reviewer laid a dab after the preview and found a drybrush on a
box's edge showing 0.41 at the ring's rim where the dab left 0.03, and a
sponge a flat 0.48 over a ball where the dab left 0.66 falling to 0.12.
Held now (`the_preview_is_what_one_dab_lays`): a preview, then the dab, and
the mesh's paint at each vertex shown against what was shown, for a
drybrush without streaks and a smooth sponge over a box's edge, a ball and
a ball with three horns, at full opacity and at half: at worst 0.0039
apart (measured), and no vertex the dab painted left out. A speckled
sponge, a quarter of the radius at a time with 30 vertices or more: the
means within 0.08 (0.077 at the worst, over the ball). The asking is the most of the cost (on the edge of a
box at 0.25 mm, 0.37 ms a 2 mm brush with it and 0.19 without, 1.86 and
0.98 at 5 mm; measured), so each voxel is asked once across the bricks, and
on every core. Two cheaper questions were tried and dropped: asked once at
the vertex itself with the mesh's normal, it showed nothing on a box's edge,
since the mesher cuts the edge's corner and on the cut the ball finds
nothing raised, where the voxels' feet are on the edge the field holds;
and asked at the nearest corner of the cell, what an edge showed hung on
which of two corners as near as each other won. The tint is drawn by an
overlay pipeline of its own (`OverlayBatch::on_surface`) that takes the
ring's depth bias toward the viewer, so it lies on the surface and is not
z-fought into it, with no lift. For a time the whole translucent pipeline
took the bias, which pulled the floor, the mirror planes and the cut's fill
toward the viewer with it (the third review); they keep their depth.

Held, through the application, against the mesh the viewport is sent
(`app/ghost_tests.rs`): every triangle shown is one of the mesh's, and every
triangle of the mesh within the ring and two voxels in is shown, over a soft
add's gap, a soft cut's skin, a soft keep's rim, balls at an eighth and at
two and a half, four and eight times a distance, a box on the lattice's
planes and off them, and the opening ball, five places over each; after
eight strokes of every sculpting brush at 0.5, 1, 2 and 5 mm and Smooth
over them, at three places along the strokes; over balls set down and
joined softly; and after each deformer. Each case first shows its fault on
the old drawing (squares off the mesh, or points of the mesh no square
covers), measured as above. In the core
(`a_sponge_shows_the_drawn_surface_and_only_it`) the same over soft rods
at three gaps, a soft cut, a soft keep, balls at four scales, two boxes and
a ball tilted to the lattice.

The tint's opacity is 0.85 times the square root of what the dab leaves,
for both tools: it fades to nothing at the ring as the dab does, and the
root keeps a little paint from vanishing. Before, each tool had a ramp with
a floor (0.25 and 0.6 more for a full touch for the drybrush; 0.05 and 1.2
for the sponge, lowered in the third round from 0.1 and 1.6) over a share
with no falloff, and with the falloff in a floor would tint the rim where a
dab leaves next to nothing. Overlapping squares had doubled the tint where
they overlapped and the gaps had shown none. Judged on pictures from the
viewport's own renderer, offscreen (`app/preview_pictures.rs`, run with
`HANI_DUMP_PREVIEW` set to a folder): over the untouched ball the sponge's
tint is one smooth disc, strongest at the pointer and fading to nothing at
the ring, with no rows and no gaps; over a ball with three cones set down on
it, both tools tint the cones' raised edges most, fading toward the ring,
and leave the hollows between bare, and the tint lies on the surface with
no lift.

**The ring** walked each point down the gradient four times and drew it
wherever the walk stopped: on the soft join's sheet in the air, and where
the field is flat (off the model, over a gap) `gradient_world` falls back
to `+Y` and the walk drew a spike twelve voxels long. Now a point is placed
where the walk lands on the surface the mesher draws (the field changes
sign within half a voxel along the way it walked); else where the pick's
ray finds it, in along the walk's gradient while the walk is in the band,
then down the ring's axis; and where there is no surface under it, on the
ring's own flat circle, fainter and dashed. A point past the band skips the
walk, whose gradient there is nothing. The ring is always the brush's size.
Measured against the mesh (`cursor.rs`), every point of the ring on the
model, whether a segment beside it is drawn faint or not, and the middle of
every segment between two: over the soft rods, past their sides and off
their end, within 0.42 of a voxel (the walk alone drew points off the mesh
altogether where the rods end); wrapping over the edge of a box on the
lattice's planes and off them, within 0.75, where the mesher cuts the
corner the field holds.

Which way finds each point, over the fixtures of those tests (2,112 points,
`which_way_finds_the_ring`): the walk 1,684; the ray in along the walk's
gradient 16; down the ring's axis 64; nowhere 348. Until the second review
the ray along the gradient started where the walk ended, inside as often
as not, where the pick reports only that it started inside, and it never
landed from there. It now starts outside the band along the gradient. Of
its 16 points the ray down the axis finds the same one once (0.00 voxels
apart) and nothing 15 times: they are where the ring wraps over the edge
of the box on the lattice's planes, and taken out, that test drew 62
points on the model of 64 and two on the flat circle. So the measurements
favour keeping it, started from outside.

The faint stretches are dashed, two segments drawn and two not, at 0.3 of
the ring's alpha; the inner falloff ring under Add and Subtract is solid at
0.45. On the pictures (the ring at 4 mm over a ball of 3 mm under Add,
Subtract, Select and Mask, and at 2 mm on the ball under Select) the inner
ring on the ball first looked dashed too: a point of the ring is on the
field's surface, up to 0.42 voxel from the mesher's flat facets, and the
lines' depth bias is a few steps of the depth buffer, so the ring went
under the facets by turns. Each point on the model is now drawn half a
voxel out of the surface (`LIFT` in `cursor.rs`), along the way out its
finding already has (the walk's last gradient, or the ray's way back), or
the gradient where the ray down the axis landed: along the axis itself,
tried first, the ring still broke on the ball's slope. It is drawing only,
and the tests measure where the point is. In a browser, where lines take no depth bias, it is all that
holds the ring above the facets. On the pictures after, the inner ring is
whole and solid and the faint stretches are long, light dashes.

Readers, asked whether a ghost could mislead them:

* the preview: it was misled; it is now the mesh.
* the fill: misled. Its flood stood on any voxel within a voxel of nought
  and walked across a soft join's gap onto the other shape (4,887 voxels
  of the far rod). It now stands on no **ghost** (`surface::ghost`): a voxel
  that is a corner of no cell the mesher draws through, with no crossing
  within its stored value of it and half a voxel more. A corner of a drawn
  cell never is one, whatever its value, since the mesh shows its paint.
  On a true distance no voxel is one: the nearest crossing is never more
  than 0.404 of a voxel past the distance on twenty thousand planes at
  random, nor 0.452 on balls of 2.5 to 18 voxels (worked out in a script),
  and none on balls of 0.6 to 1.6 voxels. On shapes thinner or sharper than
  the lattice holds the mesher draws the surface with holes where it slips
  between the lattice points and blunts edges and tips, and a voxel past
  where it stops is a ghost: 10 on a plate half a voxel thick, 43 along
  each of wedges of 20 and 40 degrees, 6 at a cone's tip, none of them a
  corner of a cell the mesher draws, held against the mesher's own cells.
  The rule until the second review of pull request 248 was the slack
  alone, and it took corners of drawn cells for ghosts on such shapes
  (86 of 457 shell voxels on the reviewer's plate, where a fill painted
  9,172 voxels against 9,443). A fill on a distance is the fill it was,
  voxel for voxel (`a_fill_on_a_distance_is_the_fill_it_was`), on the
  slotted cube at 12 mm and at 12.13, poured with nothing to stop it,
  stopping at creases and edges, begun in the slot's corner and on its
  floor; on a ball; on the cube cut at a whole millimetre and on the mirror
  plane; and on a tilted plate half a voxel thick, balls of 0.6, 1 and 1.6
  voxels, wedges of 20 and 40 degrees and the tips of cones of 20 and 40.
  That is, the same on every vertex of the mesh and on every voxel but
  ghosts, which it leaves bare: a ghost is no corner of a drawn cell, so
  its paint is never shown (4 on the cut, 45 on the plate, 228 on each
  wedge, 50 and 28 at the cones' tips). Until the third review a ghost the
  flood could not stand on could still be painted from beside it, as a
  voxel off the shell is, and past a stop line it was: on a wedge of 20
  degrees at a quarter of a millimetre with its creases and edges stopping
  the fill, 772 voxels more than main's fill, every one a ghost and none
  drawn (the reviewer counted it as 1,584 voxels on the seeded face
  against 1,366). A fill now paints no ghost.

  A fill reaches what is joined to where it was poured by drawn surface,
  or across a gap of a voxel or so where every voxel it stands on is a
  corner of a drawn cell. A sheet thinner than a voxel is drawn with holes
  (on main too), and where a hole is wider than that the fill stops at it:
  on a plate a third of a voxel thick at a quarter of a millimetre, tilted
  to (0.05, 1, 0.9), drawn in five pieces, main's fill painted the seed's
  piece and 1,304 drawn vertices of the others (12,587 voxels) and this one
  paints the seed's piece whole and nothing else (2,905);
  at two other tilts the holes are narrow and both reach every piece
  (`a_fill_stops_at_a_hole_in_a_plate_thinner_than_a_voxel`). Said in the
  help (`docs/help/how-it-works.md`).
* the stamps (`paint/touch.rs`, `paint/stroke.rs`) and the pooling
  (`Volume::rolled_at`): they ask the relief at each voxel's step down the
  gradient, which now steps by the gradient's length where it is longer
  than one. On a true distance that is the step it was, to the bit. On a
  field steeper than a distance the stamps now lay more: on a ball at one
  and a half times a distance the sponge paints 2,093 voxels against 1,727
  and the drybrush 2,521 against 1,734 (the reviewer's measurement). By
  arithmetic, the old step of a voxel with value `d` went `d` voxels where
  the surface was `d / 1.5` away, a third of `d` past it: a third of a
  voxel at `d = 1`, a voxel at `d = 3`, into the air from inside and into
  the solid from outside, where the ball's reading is not the surface's.
  The extra voxels are those of the band away from the surface whose step
  now lands on it and takes its answer; which is what the band is for
  (`paint/touch.rs`: every voxel along a line through the band gets the
  answer its surface point gets).
* where paint on a ghost shows: a vertex of the mesh is coloured from the
  eight corners of its cell (`PaintField::rgba_weighted_at_cells`), and its
  slot from the cell's lowest corner (`ColourField::slots_at_cells`), so
  paint on a voxel shows only where the voxel is a corner of a cell the
  mesher draws through, which a ghost now never is. It can show later if a
  stroke brings the surface to it, as any paint in the band does, or by
  `paint/carry.rs`, which carries the nearest painted voxel along the
  normal to a voxel new to the band.
* the far field the rolling ball reads (`paint/far_field.rs`): not misled,
  measured. A seed has to land within a tenth of a voxel of nought, and
  over gaps from one voxel to three in twentieths no seed of the
  soft-joined rods is more than a voxel from a crossing
  (`no_seed_is_a_ghost_of_a_soft_join`).
* the spray, the decal and the removing of a paint: they lay or renumber
  through the band by position and read no surface point of their own.

What it costs, on the build machine with other agents building on it (load
36 to 38 on 12 threads), release builds, on the edge of a box, the least of
fifteen (`what_the_surface_test_costs_the_preview`). Main's walk and the
preview now timed in turn in one process; the squares of the second round
timed against main's walk the same way in their own build, run in turn with
this one; three rounds each, milliseconds:

| Voxel, brush | Main's walk | The squares (round two) | The mesh (now) |
|---|---|---|---|
| 0.25 mm, 2 mm | 0.17 to 0.24 | 0.29 to 0.31 | 0.35 to 0.40 |
| 0.25 mm, 5 mm | 1.62 to 1.73 | 1.96 to 2.06 | 1.93 (once 3.50) |
| 0.25 mm, 10 mm | 7.69 to 13.42 | 7.84 to 9.43 | 7.24 to 12.48 |
| 0.1 mm, 2 mm | 1.52 to 1.71 | 1.90 to 1.98 | 1.61 to 2.19 |
| 0.1 mm, 5 mm | 13.34 to 27.36 | 15.83 to 16.81 | 8.82 to 19.06 |
| 0.1 mm, 10 mm | 72.70 to 137.51 | 90.62 to 107.85 | 37.82 to 44.13 |

Round by round, the mesh is under main's walk at 10 mm but once at 0.25 mm
(8.92 against 8.18), and at 0.1 mm about half of it; under the squares at
5 mm but in the round it took 3.50 ms, and at 0.1 mm and 2 mm in two rounds
of three; and over them at 0.25 mm and 2 mm in every round, by 0.06 to
0.11 ms. The 10 mm case is cheaper because only the
part of each brick under the ring is gathered and meshed, where main's walk
snapshots and walks every voxel of the box round the ring. Meshing every
brick the ring touched whole, as a first version did, cost three to six
times main's at 2 mm and 0.25 mm. The voxels asked are asked on every core,
256 at least to a core.

With the falloff, the opacity and the mask in (the third review), the same
instrument again, three rounds at a load of 10 to 14, milliseconds, main's
walk, round two's squares and the mesh: 0.25 mm and 2 mm, 0.14 to 0.20,
0.26 to 0.30 and 0.29 to 0.44; 5 mm, 1.68 to 1.75, 2.09 to 2.30 and 2.01 to
2.23; 10 mm, 5.36 to 7.55, 8.52 to 9.42 and 6.26 to 7.31; 0.1 mm and 2 mm,
1.67 to 1.74, 1.97 to 2.10 and 1.81 to 1.98; 5 mm, 12.03 to 13.19, 10.97 to
15.69 and 8.12 to 11.02; 10 mm, 44.41 to 47.93, 57.12 to 70.02 and 26.12 to
34.78. Still over the squares at 0.25 mm and 2 mm; at 0.25 mm and 10 mm
over main's walk in one round of three (6.26 against 5.36).

The ring, before and after timed in turn in one process, both rings, the
least of ten (`what_the_ring_costs`):

| Ball, brush | Before | After |
|---|---|---|
| 3 mm, 2 mm | 0.59 to 0.73 | 1.20 to 1.23 |
| 3 mm, 5 mm | 1.21 to 1.33 | 1.68 to 1.78 |
| 3 mm, 10 mm | 0.98 to 1.05 | 0.86 to 0.92 |
| 30 mm, 2 mm | 0.15 to 0.23 | 0.21 to 0.32 |
| 30 mm, 5 mm | 0.34 to 0.47 | 0.42 to 0.59 |
| 30 mm, 10 mm | 0.62 to 0.74 | 1.11 to 1.24 |

Milliseconds, two runs, release, load about 30. At most 2.1 times what it
was, a 2 mm brush on the small ball; 1.4 at 2 mm on the large ball. Drawn
along each point's own gradient instead of the way its finding knew, the
pictures were as good and the ring cost 2.2 to 2.7 times what it was.

Not done: a voxel next to the surface whose step down the gradient does
not land on it (between two near surfaces, and at sharp creases and edges)
is still asked there by the stamps, and so by the preview: on the first
round's test of landing, 140 of about 4,600 such voxels on hard joined rods
and 221 to 358 on soft joined ones at the worst gaps; not measured again.
Moving them would move every crease's and edge's catch, which is the
drybrush's and sponge's own tuning. The producers are not changed: the
soft join is another agent's work; the engine's redistance
(`Volume::redistance`) is for the whole body, and the brushes would need
one for a stroke's region. The preview's tint was judged on pictures
rendered offscreen by the viewport's renderer, not in the running
application.

### After use: a decal in slots of colour (2026-11-28, issue 216)

Asked by the maintainer on 2026-11-28: "Decals should maybe support some
kind of indexed color system so they can be recolored as necessary?", and
then, to three questions: "Decals can stamp metallics, recolor before dab,
8 is a good place to start." This is stage 1 of issue 216: recoloured
before the dab.

**A picture is read as slots** (`paint/decal_slots.rs` in the core): up
to eight flat colours, and for each pixel which slot it is, how much of it
there is (the picture's alpha), and on a soft edge between two colours
which other slot it runs into and how far. So a soft edge stays soft
whatever its two sides are given. The slots are the most common colour of
the heaviest boxes of 8 levels a channel, taken one at a time, each the
one that leaves the picture nearest to being stood for; a colour is stood
for when a mix of two slots (or one alone) is within 0.05 of it in Oklab,
and a colour with patches of the picture in it (a pixel whose four
neighbours are its colour, 0.2% of the picture or more) must be within
0.02 of one slot alone. So a purple band between a red and a blue is a
slot of its own, and the soft edge between a red and a blue is a mix. A
picture of eight flat colours or fewer comes back as exactly those, and
the six that come with the application as drawn: the star white and
black, the eye's white, iris, lid line and pupil, the roundel's three, and
each stamp black and white.

**A picture eight colours cannot stand for** is not slotted, shows no
swatches, and is dabbed in its own colours as before. The measure is the
share of the picture, by alpha, that its slots do not stand for; the
threshold is 2.5%. Set from test pictures (`how_pictures_fit`, core,
ignored):

| Picture | Not stood for | Slots | Slotted |
|---|---|---|---|
| Each built-in, and eight flat bands with soft edges | 0% | 1 to 8 | yes |
| A roundel drawn smooth by ImageMagick, and as JPEG at 85 and 60 | 0%, 0.6%, 1.7% | 3 | yes |
| Text and a square, and as JPEG at 75 | 0%, 0.05% | 3 | yes |
| ImageMagick's logo; two of Fedora's wallpapers, shrunk | 0.2%; 0.07%, 1.9% | 6; 4, 5 | yes |
| ImageMagick's wizard (a cartoon shaded in gradients) | 2.6% | 4 | no |
| A third wallpaper; a fourth | 3.2%; 9.2% | 4; 3 | no |
| ImageMagick's rose (a photograph) | 5.4% | 8 | no |
| Four photographs made in the test (each channel its own wander, and a grain) | 4.3% to 36% | 4 to 8 | no |
| Plasma, and Netscape's palette | 56%, 91% | 8 | no |

**The swatches.** The Decal touch's settings show the slots as swatches
under Decal and Stamp, in their colours as set (a metal one with a sheen
across it), and *Reset*. A swatch pressed takes the paint in hand: its
colour, and its kind where that is metal. A rack paint is given by taking
it up and pressing the swatch; in the Decal touch a paint taken up keeps
the touch and the layer as they are (before, a wash or a contrast took the
touch away, and a metallic made a metal layer). A wash, a contrast or a
stain gives its colour and lays as plain colour, a decal being opaque
print. A stamp is as it was: a stencil in the paint in hand.

**The dab** lays each pixel in its slot's colour as set, and the preview
while it is dragged shows the same colours (`Dab::shows_slots`).

**Metal.** A slot given a metallic paint lays metal, and chrome lays
chrome. Metal is a layer's, so the dab lays a metal slot's pixels on a
layer over the decal's own, "Decal: Star, metallic" or "Decal: Star,
chrome", made when it is needed and laid on again by the next dab of the
same picture on the same decal layer while it is there, shown and
unlocked (`Volume::dab_slots`). The layers are laid bottom to top so the
stack put together is the picture: each takes its share over what the
layers above it leave, so at a soft edge between a plain slot and a metal
one the plain layer is whole under it and the metal over it is as much as
the edge is metal. The layers made and the dab are one undo entry. No
change to what a layer is was needed.

**Kept.** A picture taken in keeps its slots beside it in `decals/`
(`Banner.slots` for `Banner.png`, lines such as `2 = #D4AF37 metallic`),
and the six that come with the application keep theirs in
`decal-slots.conf` among the settings (`Star.2 = ...`). Only a slot that
is not the file's own colour is written, so an old `decals/` folder with
no slot files is every picture in its own colours, and *Reset* takes the
file away. In a browser there is no directory, and they are kept for the
session. The control for both files is the swatches and *Reset*.

**Tested.** Properties: a picture of N flat colours, N from 1 to 8, in
bands at any angle with soft edges up to 3 pixels and a soft rim or none,
comes back as exactly those N slots, laid as filed is the picture to 2
levels, and each pixel's coverage is the picture's alpha; the slots are
the same with the picture flipped or turned a quarter, which visits its
pixels in another order. Worked: the six built-in pictures; a grainy
picture of flat colours (as a JPEG is) still three slots; a photograph is
not slotted; a colour between two others is a slot of its own; a slot
recoloured changes its pixels and no others; a slotted dab laid as filed
is the dab of the picture to 2 levels a channel; a metal slot lays metal
there and not elsewhere, and one undo takes both layers' paint. The
application by its messages and the pointer: a slot given the paint in
hand is dabbed in it, and its preview is; *Reset*; a metallic rack paint
given to a slot keeps the Decal touch, lays metal where the slot is and
not on the outline, one undo takes the dab and both layers, a second dab
lays on the same two; chrome beside a metallic, each on its own layer; a
photograph is not slotted and dabs in its own colours; the slots of a
picture taken in and of a built-in one survive their files.

**Looked at** offscreen (`pictures_of_decal_slots`, `hani-gpu`, ignored):
the six built-in pictures in their own colours and with their slots given
others; a star with a metallic slot (flakes) and a roundel with a chrome
ring and a metallic middle; a picture whose red runs into white over a
quarter of it, close in, before and after the red is given a blue, the
ramp the same.

**What it costs.** `what_a_decal_costs` (application, release, ignored)
on the build machine, with the star in its slots as filed and with its
white given a metallic. Other sessions' builds and tests held the load
average near 40 on its twelve cores the whole time, so the old build and
the new were run in turn three times, and the middle of the three is
given; before the change, on the same machine nearly idle that morning,
a move was 2.3 to 5.1 ms and a release 4.1 to 33 ms.

| A decal across | A move, before | After | Release, before | After | After, a metallic slot |
|---|---|---|---|---|---|
| 4.5 mm | 25.5 ms | 26.3 ms | 23.8 ms | 21.2 ms | 21.3 ms |
| 11 mm | 25.5 ms | 28.5 ms | 38.7 ms | 28.6 ms | 47.0 ms |
| 21 mm | 30.9 ms | 26.9 ms | 51.8 ms | 45.8 ms | 55.1 ms |
| 41 mm | 49.7 ms | 35.9 ms | 110.4 ms | 97.8 ms | 169.9 ms |

Under that load no difference between before and after can be told from
the spread of the runs (a run differed from the next by up to three
times). A dab with a metallic slot walks the picture once a layer it lays
on, and is the dearer by about half at 41 mm. Reading a picture into
slots (`how_pictures_fit`, core, release, the same load): 0.3 to 0.8 ms
for each built-in picture, under 9 ms for the bands, 10 to 32 ms for a
64 pixel photograph, 69 ms for a roundel 1024 pixels square and 317 ms
for a photograph 1024 square. It is done once for each picture, as the
application starts and as a picture is taken in.

**Not done.** Stage 2 of issue 216: a decal kept live, so that it can be
recoloured, moved or resized after it is dabbed; today it is paint on a
layer once dabbed. An indexed PNG's own palette is not read as its slots
(its colours are gathered as any picture's are). A stamp in a metallic
paint lays plain colour, as before. A picture shaded in smooth gradients
is often slotted (its ramps are mixes of two slots), and recoloured its
ramps follow the slots; one with more is not, and is dabbed in its own
colours. The shared library of pictures (issue 215) is not started: a
picture and its slot file stay in `decals/`.

## 7. One-click coats

Each is a small card (its few settings and a live preview on the model)
with Apply, which is one undo entry. Each works on the active body, or on
the masked part of it, or on every visible body.

### Base coat

The body, all of it, in one paint: what Coat the body does now, given a
paint from the rack and the paint's kind (a primer is a primer), on a
new layer "Base coat" at the bottom of the stack unless one is chosen.

### Zenithal

A primer value from a light direction:

- **Where the light comes from.** A sun dragged on a small dome over the
  model, or "from above", or "from the view as it is now". Default:
  straight down, slightly toward the front of the model.
- **Two or three primers:** dark (default black) for what faces away,
  light (default white) for what faces the light, and an optional middle
  (grey) between.
- **How it spreads.** A spray cone angle (narrow: hard top light; wide:
  soft), and whether other parts of the model **shadow** each other (an
  arm over a chest leaves the chest darker under it), which is a ray
  toward the light from each surface point.

The value at a point is how much it faces the light, through the cone's
falloff, times the shadow, through the dark, middle and light stops. It
is laid as its own layer, "Zenithal", so it can be painted over or
redone, and a contrast layer over it reads its value.

### Spongechop

The four steps of the sponge above, in one press:

- **Three colours:** dark (recesses), middle and light (default black,
  grey, white; or a Foundry triad, or any three from the rack).
- **The weight at each point** is a mix of three things the engine
  knows: how high it stands over its surroundings, how much it faces the
  light (the zenithal's direction), and how far out of a recess it is
  (the cavity). Recesses stay dark; the higher, more upward parts get
  more of the light.
- **Sponged, not smooth.** The middle and light are laid as specks with
  the sponge's pattern, thresholded on the weight, so the gradient is
  broken the way a real sponge leaves it.
- **Then a contrast, optionally:** pick one from the rack and it goes on
  as the fourth step.
- **On layers:** the dark, the middle and the light are a layer each
  ("Spongechop: dark" and so on) and the contrast a layer of its own with
  the contrast blend, so changing the light afterwards brightens the
  contrast over it.

### Stage 4, as built (2026-11-25)

**The sponge** (`paint/touch.rs`) gained three settings beside covers,
speck and more on edges: **Into recesses** (how far into a crease it
reaches: at none a full crease takes nothing, at all a recess takes what
a flat does; a third to start), **Toward the light** (how much a face
turned from the light is passed over; none to start), and the **foam**:
Fine, Coarse (specks twice the size), Torn (the same noise read where
a coarser noise pushes it, so the share caught is unchanged and the
edges are ragged), or Smooth (no specks: every point takes the share it
is owed as a thinner coat, and the Speck slider goes; added 2026-11-27).
The drybrush's **bristle marks** switch, off, sets Streaks to none and
hides Streaks and Bristle: the paint goes on wherever the shape says. The light is the coats' light. Each dab is a new
seed, as before, so dabbing again fills in.

**The coats** (`paint/coats.rs`, `app/coats.rs`), in a COATS block under
LAYERS in Paint's settings. The light is set once for all of them:
*From above* (75 degrees up, toward the front), *From the view* (toward
the camera now), or by *Light round* and *Light up* in degrees. The
dragged sun on a dome is not done. Each coat's colours are swatches that
take the colour in hand when pressed, so they come from the rack.

- **Base coat**: the colour in hand over all of the body, on a new layer
  "Base coat" put at the bottom of the stack.
- **Zenithal**: a new layer "Zenithal" over the active one. A point's
  value is how squarely it faces the light, `(n . l + 1) / 2`, raised to
  `90 / cone` (a narrow cone is a hard top light), through the dark,
  optional middle and light primers. **Shadows** is a box, off to start
  (open question 3): a ray toward the light from each point, stepping by
  the field's own distance, and a point something stands in front of
  keeps a quarter of its light.
- **Spongechop**: four layers over the active one, "Spongechop: dark"
  (a full coat), "middle" and "light" (sponged), and "contrast" with the
  Contrast blend if the box is ticked. A point's weight is 0.45 of how
  much it faces the light, 0.3 of how high it stands along the light over
  the body's reach, and 0.25 of how far out of a crease it is (from the
  field's Laplacian). The middle covers a share rising over weights 0.3
  to 0.6, the light over 0.6 to 0.85, each thresholded on the sponge's
  own speck noise with a soft rim, so the gradient is broken as a sponge
  leaves it. The sponge in hand is the one used. Each press is a new
  speckle.

Every coat respects the mask, and is one undo.

**Undo, made smaller.** A coat over a whole figure adds layers covering
all of it, and stage 1's undo kept the whole stack for every change: on
the application's starting ball three coats outgrew the history's
budget and pushed the first off, which a test caught. Now a change that
only adds layers (a coat, a new layer, a duplicate, a paint's new layer)
keeps their ids (`Change::LayersAdded`; undone, their paint goes to the
redo side as `Change::LayersTaken`), and one that changes only settings
or order (eye, lock, blend, opacity, name, up, down) keeps the settings
(`Change::LayerSettings`), which also ended a clone of every layer's
paint at each step of an opacity drag. Merge down, delete and flatten,
which throw paint away, still keep the whole stack.

**Tested.** Properties: the sponge never takes less where the surface
stands up more or faces the light more, a recess takes what a flat does
at full reach and nothing at none, and every foam covers its density on
a flat; a zenithal is never darker facing the light more, nor with a
wider cone; a spongechop never earns a recess more light than the peak
beside it, and its light never covers more than its middle; layers
arranged and arranged back are as they were. Worked: a base coat at the
bottom covering the body; a zenithal light on top, dark below, held off
by the mask; shadows darken the top of a ball under another; a
spongechop's layers, dark everywhere, its light far more on top; layers
taken out and put back, and taking every real layer leaves the implicit
one. The application by its messages: each coat is its layers and one
undo; a coat's swatch takes the colour in hand; the light from the view
is toward the camera and the sponge takes it; a zenithal is seen light
on top and dark below. On the screen: the block, a zenithal (dark seen
from below), and a spongechop on the starting ball.

**Not done in this stage.** The sun dragged on a dome; a live preview
before Apply; a coat on every visible body at once (it is the active
body, and the mask for a part of it); a Foundry triad or three paints
picked for the spongechop in one go (each swatch takes the colour in
hand); the spongechop's height "over its surroundings" is height along
the light over the whole body, not over a neighbourhood; what a zenithal
with shadows costs on a large model is not measured (by arithmetic, a
ray of up to the body's length over the light, stepped by the field's
distance but at least a voxel, for each voxel of the band).

## 8. Varnish

A finish over paint: **gloss, satin or matte**, brushed on like paint or
coated over the whole body in one click.

- **A varnish layer** holds a finish per voxel and no colour: matte,
  satin or gloss. The finish of a point is the top visible varnish that
  covers it; under no varnish it is the paint's own (matte for most,
  metallic for a metallic, glossy for a fresh decal). A varnish layer can
  be brushed, or coated over the whole body in one click.
- **Drawn.** The viewport's shading takes a roughness from the finish (a
  wide, dim highlight for matte, a tight bright one for gloss) and a
  metalness for metallic. `Finish` is already saved on a slot recipe and
  "not drawn yet"; this is where it is drawn.
- **Exported.** The GLB and OBJ exports carry a roughness and metalness
  map beside the colour (the bake of stage S5 has the colour; this adds
  the rest), so a render elsewhere shows the varnish.
- Typical use, which the defaults follow: matte over everything, gloss on
  eyes, gems, wet things and blood.

### Stage 6, as built (2026-11-25)

**A varnish is a blend.** `Blend::Varnish`, the seventh, on any layer:
it lays no colour (the composite passes over it), and its paint's red is
a finish's code, `Finish::code`: 1 matte, 2 satin, 3 gloss, 4 metallic,
nought none. The stack puts a second field together beside the colour,
the finish: at each voxel, the top shown varnish with at least half a
coat there. A merge down refuses a pair with a varnish in it; a flatten
keeps every varnish as a layer over the paint put together. A reader
from before this stage refuses a layers section with a varnish in it and
opens the paint as it was seen.

**Laid.** COATS has *Varnish*: Matte, Satin or Gloss, and Apply, a new
layer "Varnish: Gloss" and so on over all of the body, one undo. On a
Varnish layer the brush and every touch lay the finish chosen there,
not the colour in hand, so a varnish is brushed on as paint is (gloss on
eyes and gems, matte over the rest).

**Drawn.** Each vertex carries the finish at its cell in byte 3 of the
attribute buffer, which was spare. The shader adds a highlight from a
light above and left of the camera, as tight and bright as the finish is
smooth (`Finish::roughness_and_metal`: 0.9, 0.5, 0.15 and 0.35 rough;
metallic is metal), and a metal's highlight in its own colour with less
of it lit flat. Drawn flat, a varnish changes nothing.

**Exported.** A GLB of a varnished body carries a second picture, its
roughness and metal as glTF packs them (green and blue), named by its
material as `metallicRoughnessTexture` with factors of one. A body with
no varnish is the matte non-metal it was. The bake is the base colour's
(`Unwrap::baked_by`), reading the finish at each texel's point.

**Tested.** A varnish coat lays a finish and no colour, hidden it is no
finish, and a flatten keeps it; a GLB with a roughness picture names it
and its bytes come back, and a body after it with none still reads back
whole; the application's GLB of a gloss-varnished ball has the gloss's
roughness over its texels (read with serde_json and the image crate);
the app's varnish coat is a layer and one undo, and a stroke on a
Varnish layer lays the finish; rendered on llvmpipe, a gloss varnish
puts a brighter highlight on the ball than the clay has, changes no
shape, and drawn flat changes nothing. On the screen: the ball before
and after a gloss coat.

**Not done in this stage.** A paint's own finish where no varnish is
(metallic for a metallic, glossy for a fresh decal); a slot paint's
saved finish drawn; the OBJ+PNG export's roughness (its MTL has no map
for it that every reader takes); a varnish hiding a decal's edge, which
needs the decal's own gloss first.

### After use: pooling, effects by kind, and metal (2026-11-25)

The maintainer used the six stages and found that washes and contrasts
did not pool, that a paint's kind should already choose how it goes on,
and that metallics did not look metallic.

**Pooling by occlusion** (`paint/occlusion.rs`). A Wash or Contrast layer
pooled by the field's Laplacian at a voxel, which sees a crease a voxel
or two wide. Now it pools by how shut in the surface is: six rays from
just off the surface across the hemisphere it faces, stepped out at 0.5,
1, 2 and 4 mm, a ray that meets solid counting the more the nearer. The
Laplacian is kept for an edge, which the occlusion cannot tell from a
flat. It is worked out only where a pooling layer has paint, when the
stack is put together. A test: a dark wash over a light coat on two balls
side by side is seen darker where they meet than on top.

**The touch is the effect.** A seventh way of putting paint on,
*Contrast*, beside *Wash*. Both lay paint where the brush goes; choosing
either gives the active layer that blend (an empty layer takes it, one
with paint gets a new layer over it), and the blend does the pooling, so
it is not done twice. Choosing a paint chooses its touch: a wash
*Wash*, a contrast *Contrast*, an air or spray paint the *Airbrush*, a
dry paint the *Drybrush*. Any touch can be chosen after: a contrast
drybrushed stays on its contrast layer. A plain paint keeps the touch in
hand, unless that was a wash's or a contrast's.

**Metal.** A layer can be *metal*, kept in the file as a flag. Its paint
has the metallic finish where it is the top paint with half a coat or
more; a plain coat over it takes the finish away and a varnish over that
gives its own. A metallic paint from the rack goes on a metal layer. The
shader draws metal as mostly reflection: dark where it faces away from
the light above, bright where it catches it, a hard highlight in its own
colour and a thin rim; a render test measures a metallic gold ball's
spread of light from its darkest to its brightest at more than half as
much again as the same gold as paint, with a highlight that is gold and
not white.

### After use: pooling as strong as you want it (2026-11-25)

The maintainer found the pooling too faint for a contrast or a speed
paint to work: they "pull in and around details", and a wash does not
cover high spots as well as a speed paint. Asked for: an occlusion
intensity slider for the paint engine.

**Pooling**, a number in the LAYERS block from 0 to 3, is how strongly a
Wash or Contrast layer pools by the occlusion: the occlusion is
multiplied by it before it is a crease (`occlusion::crease_of`). It is on
every body (`Volume::set_pooling`, which puts the pooling layers together
again), a body made later is given it on the next frame, and it is kept
as a setting, `paint.conf`, when the slider is let go
(`app/pooling.rs`). It was 1 before; it is 1.5 unless set.

**Pooling reach**, beside it since 2026-11-28, is how far round a recess
the occlusion looks: its rays' steps (0.5, 1, 2 and 4 mm) are multiplied
by it, from a quarter to four times, and the slider shows the longest
step. Held, kept and given to every body the same way, in `paint.conf` as
`reach`. Both are shown in LAYERS, in the Wash and Contrast touches'
settings, and in Preferences under PAINT.

**Deeper in a recess.** Pooled paint is more paint: a wash or a contrast
in a crease is now darker by up to seven tenths of a second coat of
itself, by how shut in it is, as well as covering more. A wash still
leaves about a third of itself on a flat and a contrast nine tenths.

The paint pictures follow the pooling in hand, to a tenth.

Tests: with more pooling a wash is darker along the line from the neck
between two balls to the top of one, at none only the edge of the top
tells them apart (`pooling_more_darkens_the_recess_more`); a wash and a
contrast are deeper in a crease and a plain paint is not; the slider sets
every body, and a body added after is given it on the next frame. On
the screen: *Pooling* under the layer's opacity; a strip of a wash and a
contrast at 0, 1.5 and 3.

Not done: the reach of the occlusion (four steps out to 4 mm) is not on
the slider; pooling is not kept in the project file, so a document
exported on two machines with different settings differs.

### After use: the rolling ball (2026-11-28)

The maintainer, of the paint pictures: "The pooling / wash effect still
doesn't work well. Maybe AO is not a good proxy and we need something
else? The dry brush barely works at all. And the larger the sponge the
less it should get into crevices." And a photograph of speedpaint on
bottle toppers: every ridge pale, every fold deep, the run between them
smooth.

Both shape signals are replaced by one, `paint/ball.rs`: a ball rolled
over the surface. A film lies as thick as a point lies deep under the
ball rolled over it (the closing of the solid by the ball) and as thin as
the surface is convex at the ball's size (round two; round one read how
far it stood out of the ball rolled inside). *Pooling reach* is
the ball's radius in millimetres (a `paint.conf` kept before reads as
the same number, now millimetres); *Pooling* how fast depth turns into
tone. The drybrush reads a ball half the brush's size, so a large brush
catches broad forms a small one does not; the sponge is that ball, and
*Into recesses* is how far its foam gives. The distances the ball needs,
further off the surface than the field holds them, come from a lattice
of nearest surface points (`paint/far_field.rs`), not from the form
pyramid, which was measured and does not answer the question. Section 15
of `STUDIO-PLAN.md` has the design, the measurements and the pictures;
`PERFORMANCE.md` the costs.

### After use: high ground (2026-11-30, issue 240)

The maintainer: "Drybrush and sponge can still be patchy even on high
areas where every part should be caught", with a picture of a drybrush's
preview over four round flat tops under a ring much larger than any of
them, each caught round its rim and bare in the middle; and "Pooling
Reach, right now leaves spots it doesn't reach almost entirely unpainted
even when under the sponge/brush when in fact it should use the normal
contrast/wash amount for high areas."

**Measured first** (`paint/high_ground_tests.rs`, `high_ground_tables`):
a plate with round flat tops 1, 2, 4, 6 and 8 mm across and 0.5 mm tall,
two domes (caps of balls of 10 and 6 mm, the second the high ground
chart's) and grooves 0.5, 1 and 2 mm wide and 1 mm deep, at 0.1 and 0.25
mm a voxel. What a drybrush lays is also measured for how rough it is: the
largest difference between neighbouring voxels' amounts, as a share of a
full touch, over a top's face more than the convexity's stencil in from
its rim and over a dome's top. The tables are in the pull request.

**The tops.** A drybrush and a sponge read what stands up by how convex
the surface is at the ball's size, by a stencil of half the ball's radius
(a quarter of the brush's). The middle of a flat top is convex at no size,
so a top was caught only where that stencil reached its rim from: at 0.1
mm a voxel, a 4 mm top under a 5 mm brush was caught over 78% of its rim
and none of its middle, an 8 mm top under a 10 mm brush 40% and none. The
sponge's *More on edges* read the same, so its specks were twice as thick
round the rim as in the middle. Now the reading also asks how much of a
**top** a point is (`far_field::stands_at`, `Rolled::stands`): along four
lines across the surface (its tangent plane at the point of the surface
under each voxel on it, since round four below; under each node of the
ball's lattice before), whether it steps down on both sides within the
brush's radius (and a fifth past it, over which a rim found fades), and
how far apart the two rims are; and of the four lines, the most
any one reads. A top up to the brush's radius across at its narrowest is a
whole top at every point of it, so a strap, a ridge or an oblong is as
much a top along its length as a round top as wide; a wider one less, in
a straight line with its width, to nothing at twice the brush's radius. A
whole top is raised four fifths as much as a full edge
(`touch::TOP_SHARE`), as much as the lightest catch still leaves alone, so
the rim is still caught most (at three quarters the chart's tops showed a
grey middle inside a pale rim). A side that falls into a gap and comes
back up within the reach has a rim at the gap by how wide the gap is
against the brush's radius (`far_field::TOP_FINE`, `TOP_GAP`): none under
a quarter of it, so that the panels between engraved lines are no tops
and the brush bridges the lines, and a whole one at the radius itself. The
curve a point is on is read two places out, from both sides where they
fall alike and as a curve does (a lean of the plane adds to one side what
it takes from the other), and from the flatter where one falls far more or
falls as past a rim, and is never a hollow's; and ground rising over the point between it and a fall makes
that fall no rim of it: the inside of a bowl, a crater or a cup is no
top. A face
beside a cube's edge falls on one side only and is no top; a dome, a ball
or a cylinder falls along its curve and is no top (the convexity reads
those as before); a fine line cut in a top falls and comes back and is no
rim.

The first version of this (in the same pull request, before review) read
four rings of half the ball's radius at the nearest node to each, and
counted each line all or nothing: it caught the tops' middles in blotches
a node across, which the review saw on the high ground chart. A second
read how much of the way out lay a step down: smooth, but uneven across a
top, by how far its far rim was from each point. Both are in
`stands_at`'s documentation with what was measured.

**Where the reading wobbled.** The review's other picture: the dome under
the larger drybrush laid in a plaid of caught and bare squares, on main
as well. The convexity is the Laplacian of the distance to the surface
closed by a small ball, and that distance was read from the nearest of the
small ball's centres by its tangent plane. On a convex form the plane
stands off the centres' curve by the square of how far across the centre
is over twice the form's radius, up to 0.05 mm on the dome, and the
stencil's six differences multiply it: the top of the dome under a 10 mm
brush read from 0.59 to 0.91 convex where one number is true. The depth
under the ball, read from the ball's own centres the same way, read up to
0.04 mm there where nought is true, and that let the convexity go by up to
a quarter. Both are mended: where the small ball resting on the surface
right over a node is not held off it (the distance at its centre, read
from the lattice, is its radius), the node's own distance is the closed
surface's and the centres' planes are not read (`far_field::build_chunks`);
and the convexity is let go only by what depth lies beyond what the
centres' planes can misread on a form the ball rests on, the node spacing
squared over twice the radius (`Relief::rolled`). The dome's top now reads
0.88 to 0.90 under the 10 mm brush, and the largest step between
neighbours there went from 0.42 to nought at 0.1 mm a voxel and from 0.79
to nought at 0.25. Round two took the depth itself to nought where the
large ball over a node rested free; the floor of a groove beside its wall
then read shallower, where the cell's upper nodes lay over the plate (a
crease of 0.437 where main read 0.577, at a reach of 4 mm), and round
three gave the depth back as main reads it.

**What a point under the ball took twice.** The convexity is let go where
the ball cannot reach (`Relief::rolled`), and `raised` let it go again by
the same depth. Once now.

**The pooling reach.** A glaze, a wash and a contrast thin on what is
convex at the reach's ball, and the convexity is the ball's radius over
the form's: a ball of 4 mm read the dome 0.70 convex where a ball of 1 mm
read it 0.12, and a wash on its top lay at 62% of a flat's thickness, a
contrast at 72%. The wash touch (`Catch::Recesses`) took a ridge's relief
off a flat's 30% outright and laid nothing there at all. Now a film thins
by the convexity as a ball no larger than 1 mm reads it (`Rolled::edge`,
`ball::FILM_EDGE_MM`), whatever the reach: past 1 mm, read from that
ball's own closing, which a film's relief holds beside the reach's
(`Volume::relief_for_film`). At 4 mm the dome's top takes 94% to 96% of a
flat's, as at 1 mm, every groove still pools, and a crest sharper than a
millimetre thins as at 1 mm (a ridge 0.5 mm wide, a crease of -0.716 at
every reach; round two read the reach's ball's convexity in proportion to
the ball, true of a broad form only, and that ridge read -0.095 at 4 mm).
The wash touch takes a ridge's relief off a flat's share, as on main: a
wash runs off a sharp edge (round two thinned an edge by three quarters
of a flat's share instead, and every sharp edge took 46% of a flat's wash
at the default reach where it had taken none). What a flat takes is each
paint's own and is not
changed: a wash a fifth of a coat (`Film::WASH`), a contrast a whole coat,
a glaze a third; the wash touch 30% (`WASH_FLAT`). A wash and a contrast
differ there on purpose. The application lays a wash and a contrast as
films on their layers and not by the wash touch, which only the core's
own strokes use.

**The sponge's bands.** The bands across the high ground chart's sponge
panels, on main as on this, are its strokes': on a plain flat, where what
a sponge reads of the shape is the same everywhere, strokes one radius
apart (as on the chart) left the coat varying by 13 levels of red in 255
across them, and strokes half a radius apart by one
(`a_sponges_bands_on_a_flat`).

**Kept brushes.** *Catches* reads what stands up as before, and a top as
well: a drybrush at a setting that caught a top's rim now catches its
middle too. Paint already laid is not changed.

**What it costs** (`PERFORMANCE.md`, "High ground: the top read beside
the convexity"; `shape_costs` against main's, sixteen rounds in turn on a
loaded machine). A drybrush's first stamp at a new size is laid as soon as
main's, paired round by round (0.99 and 1.04 of main's for 1 and 5 mm),
and a sixth later at most by the medians; memory is a tenth over main's,
a byte a node for the tops; each chunk takes a sixth to a fifth more of
the cores' time, so the chunks under a local sculpt stroke are ready as
soon as main's paired and a fifth later by the medians. Round one, before
review, laid the first stamp two to three times as late and took two
fifths more memory: it worked the whole closing out over a margin four
times as wide, where now only the distance to the surface reaches as far
as the tops are looked for.

**Round three of the review** found the reading wrong on shapes the first
two rounds had not tried, each now held by `high_ground_shapes_tests` at a
tenth and a quarter of a millimetre a voxel: the floor of a dish read a
whole top (a hollow's curve, carried past its lip, read the plate a step
below it); a long top read three quarters of one (the four lines were
averaged, and along its length there is no rim); round and square tops
dipped inside their rims (the lattice's gradient leans between face and
side a cell from a corner, and the nodes there read no top); panels
between lines 0.5 mm wide read as tops at one voxel size and not at the
other (a gap counted against the ball's radius, not the brush's); a crater
on the top of a ball read its floor a top (the ball fell away past the
crater's lip, and the lip rising over the floor between was not asked
about); a plain ball read tops round its pole once the lines were taken
by the most (the curve, read half a place out on the flatter side, was
within the distance's error, and the fine field's normal leans a degree
or two at a quarter of a millimetre, so the flatter side was the leaning
one). After those, the paint chart showed what the fixtures, all on the
lattice's axes, had not: an oblong 3.5 mm off them bare down its middle.
Nodes a third of a millimetre inside its rim read the rim's corner a little
way down on one side, took it for half a curve, and read no rim; a quarter
of a millimetre off, the lattice's normal leaned enough to take a third of
the top away. The side that falls more is now asked whether it falls as a
curve does, and the normal is the fine field's everywhere
(`a_long_top_off_the_lattice_is_caught_all_across`). The review's probe,
run on main and here, is in the pull request.

**Not done.** Where the small ball's convexity was read off the centres'
tangent planes, main read some convex forms higher at one voxel size than
at the other; read off the node's own distance it reads most of them
alike and sometimes lower: a ball 6 mm round 0.58 raised where main read
0.61 to 0.65, an oblong's end 0.75 where main read 1.00 at a quarter of a
millimetre and 0.86 at a tenth. A 2 mm boss on a ball under a 4 mm brush
is caught in its middle at a tenth of a millimetre (0.79) and not at a
quarter (main: a full edge at a tenth, nothing at a quarter). A square
top turned 30 degrees off the lattice's axes dips to 0.57 inside its rim
at a tenth, where its middle takes 0.75. On the high ground chart under a
4 mm drybrush the 4 mm top has two small notches inside its rim, and the
three close tops ragged grey notches on the sides that face each other,
where every one of the four lines meets a neighbour across a gap the
brush bridges. A panel's corner, near two lines, is caught by a 1 mm
brush as a narrow top; so is the plate between a bowl's lip and the
slab's edge, and a slab's corner, under a 4 mm one. Not seen on a
screen.

#### Round four: read where the surface is (2026-12-01)

The second review of pull request 256 moved round three's fixtures by a
fraction of a voxel and the faults came back. With the plate raised three
tenths of a voxel and nothing turned, an oblong 2 by 8 mm at a tenth of a
millimetre had two bare stripes down it (248 of 1125 places of its
interior under 0.5, the least 0.00); a ridge 3 mm wide at a quarter of a
millimetre 100 of 225; tilted or turned, squares, oblongs and ridges had
bare notches inside their rims in 3 to 15 of 15 frames; at a sixteenth
of a millimetre the square, the oblong and the ridge read 0.46, 0.58 and
0.48 on the axes themselves.

**The cause was in the design**, in two places, both traced on the
oblong.

- A top was read at the feet of the nodes of the ball's lattice and
  carried over the cell between them, as the convexity is. A cell is as
  large as a top is tall (0.4 mm under a 4 mm brush at a tenth of a
  millimetre). With the plate on a voxel plane the node 0.2 mm inside the
  rim has its foot 0.126 mm from the rim's corner and reads a whole top;
  raised 0.03 mm, its foot is 0.094 mm from the corner, under a voxel,
  the fine field's normal there leans 8.7 degrees toward the wall, it
  reads no top, and the cell carries that 0.4 mm into the top, where the
  convexity is a half: the stripe.
- The level along each line was the distance less a curve: a parabola
  through what the surface fell by two places out, carried to the end of
  what is read, 4.4 mm against 0.8, which multiplies whatever it is
  given by 30 (arithmetic: the square of 5.5). The lattice's interpolated
  distance two places out on a flat top, within a cell of the far rim,
  read 0.018 mm where nought is true; carried, 0.36 mm, nearly two whole
  steps on a top 0.5 mm tall, and a point with an exact foot and an
  exact normal read 0.645 of a top and took no paint.

**The reading now.** A top is read at each voxel on the surface, at that
voxel's own foot, with the normal a voxel out on the open side, and kept
a byte a voxel in blocks of 8 by 8 by 8 beside the chunk's nodes; a point
takes what the voxels round it hold. Along each line nothing is carried:
the level is the sum of the steps met on the way, and a step is a bump
in the slope from one place to the next that comes back to the ground's
slope within six places (`far_field::steps_in`: the slope opened over
three places either side, what stands over that, gated by how much it
holds and, for a fall, by how sharply it begins). The rims, the gap and
the hollow are read off that level as before. Three places are read past
the reach so that a rim at its end is told, a top is whole to a fifth
past the brush's radius (a tenth before), and at a sixteenth of a
millimetre a top is let go by the depth under the ball less three times
what the centres' planes can misread across a cell.

What a default drybrush of 4 mm lays over the interior of a top, 0.3 mm
in from its rim, the least over the places read (measured, the review's
own probe run on both trees, the debug profile):

| What | Round three | Round four |
|---|---|---|
| The plate raised by tenths of a voxel, ten phases, five tops, at 0.25 and 0.1 mm | oblong 2 by 8 at 0.1 mm 0.00 (248 of 1125 places under 0.5); ridge at 0.25 mm 100 of 225 under 0.5; round top 0.23 | 0.75 for every top at every phase, none under 0.5 |
| 15 frames tilted and turned, at 0.25 and 0.1 mm | 3 to 15 frames with a place under 0.5, to 0.00 | 0.74 at the least at 0.25 mm, 0.75 at 0.1 mm |
| The same at 0.0625 mm | 0.46 to 0.58 on the axes | 0.75 on the axes and in every frame |
| A dish's floor | 0.00 | 0.00 |

So "0.75 at their least" holds now off the lattice for these five tops
under a 4 mm brush, and "the same at either voxel size" holds for the
least and not for the mean, which the convexity at the rims moves (0.76
to 0.89).

**Held by tests that do not sit on the lattice**
(`paint/high_ground_motion_tests.rs`, seeds in `proptest-regressions`):
a round top, a square, an oblong, a ridge and a strap round a cylinder,
from 1 mm wide to the brush's radius, under any tilt up to 40 degrees
about any axis, any turn and any shift of a fraction of a voxel. At a
tenth and a sixteenth of a millimetre the least laid over the interior
is within a tenth of a whole top's 0.75 (measured over 460 motions at a
tenth: none short but one strap as wide as the radius, by 0.05). At a
quarter of a millimetre a tenth is not had: of 460 motions five fell
more than 0.05 short, the worst an oblong 1.7 mm wide under a 2.1 mm
brush at 0.58, and what is held there is 0.5, never bare. What limits
it: under a brush near 2 mm at a quarter of a millimetre the ball's
lattice is the voxels' own and a whole step is half a voxel. The bound is
under a whole top's and not under the reading on the axes where that is
more: a narrow top reads 1.00 on the axes and 0.75 turned, by the
convexity at its rims, as on main.

**The panels (the review's finding 3) are main's own reading.** The
middle of a panel between lines 0.5 mm wide, under a 4 mm brush at a
quarter of a millimetre, takes 0.13, 0.38, 0.51 and 0.58 with the plate
raised 0.6 to 0.9 of a voxel; main at 4fb814d takes 0.12, 0.34, 0.55 and
0.50 there, and up to 0.74 turned, where the branch takes 0.12 (the same
probe run on main). How much of a top the panel reads is 0.01 to 0.06 at
those phases, which by itself lays nothing
(`a_panels_middle_is_no_top_at_any_height_on_the_lattice`): what it
takes is the convexity's. It is not mended here.

**A detail the reach's ball cannot touch stays in the pool** (finding
4). A film's edge is let go by the depth under the reach's own ball as
well as under the 1 mm ball. A rivet on the floor of a trench 3 mm wide
and 1 mm deep at a reach of 4 mm: a crease of 0.10 to 0.15 in round
three, 0.78 to 0.84 now, where main's formula gives 0.82 to 0.86. A
sharp ridge 0.5 mm wide in the open still thins to -0.72 on the axes at
reaches of 1, 2 and 4 mm; tilted, to -0.36 at the least at 2 mm (main's
formula -0.48) and -0.64 at 4 mm.

**Tried and dropped in round four**: the level as the sum of what the
surface fell by sharply past the slope it had a place back (a rim
crossed at 45 degrees read 0.47 of a step where 2.5 is true); the
ground's slope allowed to lean back (the panels' rises dragged it and
panels read tops); the opening cut short at the ends of a line (a ball
read rims at the end of its reach); the sharpness asked of rises as of
falls (panels read 0.32 of a top); a fall counted for good by the least
it kept after (it bought nothing once it was right).

**Not done.**

- Panels about as wide as the brush. Under a 2 mm brush the middle of a
  panel 2.5 mm wide between lines 0.5 mm wide takes up to 0.67 at a
  quarter of a millimetre (8 of 15 frames over 0.05) and 0.40 on the
  axes at a tenth; round three took 0.35 and 0.18, main 0.30 and 0.10.
  The line lies where the reading ends, its far side is not seen, and it
  reads as a rim. It is worse than round three by the top being whole to
  a fifth past the radius, which is what holds tops nine tenths of the
  radius wide off the axes: at a tenth past, 22 of 152 such tops laid
  under 0.7 somewhere inside. The two pull against each other, and which
  gives is the maintainer's to say.
- The level along a line is still read off the ball's lattice. A line a
  node wide, turned, reads wider than it is: lines 0.7 mm wide under a
  4 mm brush read up to 0.87 of a top between them in 2 of 17 motions at
  a quarter of a millimetre (main lays a full touch there by the
  convexity).
- The gap rule decides little. A line of the reading askew to a gap is
  longer in it and is still in it where the reading ends, so the rule's
  widths count along a line straight across a gap only;
  `a_gap_counts_by_its_width_from_above_and_from_below` holds the gap's
  width from both sides on a round top in a moat, and the fine line's
  from above only.
- Curved ground, the review's probe, the least laid and the places under
  0.5, review then now: a 2 mm boss on a ball at 0.25 mm under a 4 mm
  brush 0.00 (1 place) then 0.31 (1); a strap round a cylinder there
  0.00 (32 of 175) then 0.29 (4); a ridge along a cylinder at 0.1 mm
  under a 2 mm brush 0.21 (549 of 915) then 0.45 (305). Not chased.
- Not seen on a screen. Look for: a strap or a long plate under a
  drybrush as wide, for stripes along it; a square tile turned on the
  model, for notches inside its rim; panel lines under a small drybrush,
  for the panels' faces taking paint.

### After use: the paint designer, and a picture of each paint (2026-11-25)

Asked for by the maintainer: a paint should be shown as a brush is, on a
textured ball slapchopped dark in its recesses and near white on its
highlights, and the colour's sliders, a mixer and the paint's effect
should be in a designer card, as a brush has its block.

**A paint's picture** (`app/paint_preview.rs`). The ball is a real body:
a sphere with twenty-two shallow bumps of varied size joined over the
face it shows, laid on a spiral so they are even. It is ray-marched once
a size, and each pixel keeps the way it faces and how shut in it is (the
same `crease_at` a Wash or Contrast layer pools by). Its undercoat is a
slapchop of those: a dark grey coat, and near white where the surface
faces up, faces the light and stands out of a recess. A paint's picture
is each pixel's undercoat with the paint laid over it by its kind's
blend, by the stack's own arithmetic (`layers::over_undercoat`), and lit;
a metal is lit as the viewport lights one. So a wash is seen pooling in
the recesses and leaving the highlights, a contrast taking its light from
what is under it, a metal reflecting. Each paint's picture is made the
first time it is drawn and kept. They are the rack's swatches, the chosen
paint's, and the designer's large one. Eight big bumps, the first ball,
read as a cluster of berries at the rack's size.

**Contrast, stronger on a flat.** A contrast layer laid three quarters
of a coat on a flat; over the near white of the picture's highlights that
read as a pastel. It is now nine tenths on a flat, a little more in a
recess and less on an edge.

**The designer** (`app/designer.rs`). A card over the window, opened by
*New paint* under the rack (from the colour in hand), by *Edit* on the
chosen paint, or by pressing the colour in hand's swatch. It holds the
picture and the touch the kind puts it on with; the paint's name and
kind; its colour as a swatch, a hex field and three channels; the
machine's filament colours to start from; and a mixer: one of the rack's
paints mixed in, in linear light, by as much as is set. *Save* puts the
paint on the rack, in place of the one it was opened on or at the end,
and takes it up, which chooses its touch and suits the layer. The panel
keeps what is used while painting: the rack, the touches, the colour in
hand with *Pick from model*, the opacity. The three channels and the
filaments that were on it are in the designer, and *New colour* under the
rack is gone into it.

Tests: a paint designed from the colour in hand goes on the rack by its
name, kind and colour and is taken up (a contrast with the Contrast
touch); one with no name is refused; a rack paint changed is changed in
its place; a mix lies between its two colours, for any two (a property);
the ball covers about a disc, has a dark recess and a near white
highlight; a wash's picture spreads more light than a paint's, and a
metal's more than the same colour as paint.

Not done: a finish (matte, satin, gloss) of a paint's own, which is
still a varnish layer's; mixing more than two; a paint made from an index
paint ("like this one, but warmer") other than by trying it and pressing
the swatch in hand; a hue and saturation picker.

### As built: finishes as surfaces, metallics and chrome (2026-11-27)

Issue 203, stage one. Asked for by the maintainer: "What about improving
the rendering of metallics? True chrome looking paints are rare ( some
kind of tick box ). Mini paint metallics look kinda matte because of the
fine metal particles." The design, the rig and the clay's materials are in
`crates/hani-gpu/src/lights.rs`; this is what it does to paint.

**One model.** The viewport no longer draws a matcap, paint by the
matcap's brightness, and a finish as one highlight from a fixed
direction. Every pixel is a surface lit by a rig of lights and a global
light: a diffuse term and a GGX highlight by a roughness and a metalness,
and a reflection of the surrounding. With the default rig, bare clay and
paint with no finish are the picture they were: rendered both ways on a
GTX 1650 Ti, the largest difference on a bumpy ball is 4 levels of 255,
on fewer than one pixel in a hundred (the offscreen test
`the_default_rig_draws_todays_picture`). Paint keeps its colour under the
default fill, as it always has; the clay's cool shadow is the clay's own,
a second diffuse colour under every light but the first.

**Varnish.** Each finish is its roughness under the model
(`Finish::roughness_and_metal`): matte 0.9, a wide dim sheen; satin 0.5;
gloss 0.15, a tight bright highlight and a reflection of the global light,
strongest toward the edges. A varnish is a clear coat: it replaces the
paint's own soft shine with its own, so a matte varnish over paint is
flatter than the paint was, as it is on a model. Measured on a grey ball:
the gloss's brightest pixel is 255 over 336 pixels above half way, the
matte's 109 over 19,235.

**Metallics.** A metallic is a metal (its colour is what it reflects,
nothing of it diffuse) at roughness 0.5, judged on the contact sheet of
the offscreen tests: 0.35, the number before, read as polished. Fine
flakes, each a cell of the model 0.2 mm across leant its own way by a
hash of where it is, catch the lights each at its own angle, so a
metallic sparkles finely in its highlights. The flakes are fixed to the
model: moved sideways, a close-up keeps 97% of its points within 8 levels
of the colour they were (the rest are at flake edges, where a pixel
samples the next flake). Where a flake is smaller than a pixel it fades
out, rather than shimmer.

**Chrome.** `Finish::Chrome`, code 5, roughness 0.05: nearly a mirror.
What it reflects is worked out in the shader with no image: the sky above
a sharp horizon, lighter toward the top, the ground below, and each light
both as a soft bright patch and as the glow it casts on the room round
the model. Under the global light alone, a chrome ball steps 73 levels
from one row to the next at its horizon, and a metallic 2.

Chrome is carried wherever metal was:

- a layer: `LayerMeta::chrome`, beside `metal`, and meaning nothing
  without it; the finish composite gives a chrome layer's paint code 5;
- the layer file: bit 8 of a layer's flags, written only beside metal's
  4, so a file from before reads as it always did, and a copy of
  HaniSculpt from before reads a chrome layer as the metallic it
  otherwise is;
- the rack: a metallic that is chrome has `<TAB>chrome` after its name,
  where an older copy does not look;
- the designer: a **Chrome** box, shown for a paint of kind Metallic,
  kept with the paint, and a chrome paint goes on a chrome layer;
- the paint's picture: a metal is drawn by the viewport's model in Rust
  (`hani_gpu::lights::shade`, held to the shader pixel by pixel by
  `the_rust_model_is_the_shaders`), metallic or chrome;
- the GLB export: chrome's roughness and metal, by the same
  `Finish::roughness_and_metal`.

Seen in offscreen renders on this machine, not in the window (the desktop
session was locked).

**Not done.** Lights that can be moved, the clay's material chosen, and
their controls: stage two of issue 203. A slot paint's saved finish is
still not drawn. The paint's picture draws no flakes. The paint index
does not tell chrome paints from other metallics; a chrome paint is made
in the designer.

### After use: finishes that blend (2026-11-28)

Found by the maintainer: "The metallics looks fantastic. The only problem
I see is when laying transparent glazes or contrast over a metal it loses
its sparkle. Also where different kinds of paint overlap and feather into
each other there is a jagged edge."

**What it was.** A voxel's finish was one code (matte, satin, gloss,
metallic, chrome or none), decided from the top of the stack down by the
first shown layer with half a coat or more there. A varnish gave its code
and a metal layer its metal; any other layer gave none. So a glaze, a wash
or a contrast over a metallic took the metal away wherever it had half a
coat, though the colour under it was composited as a film that is seen
through. And the code reached the mesh from the nearest voxel and the
shader as a flat integer, while the colour beside it was blended over each
cell's eight corners: where a metallic feathered into matte paint, or a
gloss varnish into bare paint, the colour faded and the finish switched
along a staircase of whole triangles. Both are plain in the pictures of
`pictures_of_finishes_feathering` (below).

**Amounts, not a code** (`paint/finish.rs`, `FinishAmounts`). Four numbers
a voxel, a byte each in the derived finish field: how much of the surface
is metal, how much of it a metallic paint's flakes (the rest of the metal
is chrome), how much is under a varnish's clear coat, and how rough that
coat is. Put together up the stack bottom to top by each layer's coverage
times its opacity, `k`, as the colour is:

| Layer | Metal and flake | Clear coat |
|---|---|---|
| Normal, not metal | covered by `k` | covered by `k` |
| Metal (any blend but Varnish) | toward a whole metal by `k`; its flakes toward one (a metallic) or none (chrome) | covered by `k` |
| Glaze, Wash, Contrast | let through, less `k` times the share the film hides, `1 - (1 - body)^thickness`, as thick as the crease makes it | the same |
| Multiply, Screen | let through whole (the default chosen: neither lays pigment that hides) | let through whole |
| Varnish | let through whole | toward a whole coat of its roughness by `k` |

A varnish is clear: under it a metal stays metal, its reflection as rough
as the coat, so a matte varnish dulls a metallic as it does on a model.
Until now a varnish over a metal made it plain paint. A metal between a
metallic and chrome is between their roughnesses by how much of it is
flakes, which is what chrome feathered into a metallic is.

**Blended to the mesh, interpolated by the shader.** Each vertex takes
the finish of its cell's eight voxels weighed by where the vertex is in
the cell, and the colour now the same way (`rgba_weighted_at_cells`; the
eight alike was the paint at the cell's middle, and a soft edge drawn
from it wandered about where it was laid by up to half a voxel, a scallop
a voxel long, seen in the close-ups beside the staircase). The four bytes
are a third `Unorm8x4` of the vertex's attributes, twelve bytes where
there were eight (byte 3, the old code, is spare again), interpolated
across each triangle, the coat's roughness multiplied by the coat first.
The shader mixes the surface by them (`finished` in `sculpt.wgsl`,
`Surface::finished` in `hani_gpu::lights` its twin): the clear coat over
what is not metal and over the metal's reflection, then the metal by its
share, keeping the diffuse colour under it, so a surface half metal is
half metal. The flakes catch the light by the flake amount. The finish
field is derived and is not in the project file; no file changed.

**Exported.** The GLB's roughness and metal picture is baked from the
amounts, blended between voxels (`Volume::finish_sampled`), over the matte
non-metal it was.

**Tested.** Properties (`paint/finish.rs`): a film at any coverage over
any finish leaves at least what it does not hide of each amount; a whole
Normal coat hides any finish; less coverage of any layer never moves the
finish further than more does; a hidden layer, or one with no paint
there, changes nothing; bytes round trip. Worked fixtures: a whole coat
of each finish is that finish and reads back as
`Finish::roughness_and_metal`; a contrast over a metallic keeps seven
eighths of its metal and flakes on a flat and less in a crease; chrome
half over a metallic is half flakes and half way between the roughnesses;
a varnish leaves a metal metal. On the mesh, a metal feathered over eight
voxels gives part-metal vertices and no triangle whose corners differ by
more than the ramp climbs across one. Offscreen: the shader's mix is the
Rust twin's on a ball of half chrome, and of half chrome under gloss, 97%
of pixels within 3 levels; the close-ups of a gloss and of chrome
feathered into matte step at most 1.0 and 3.4 levels from a pixel to a
neighbour, where they stepped 28.4 and 37.9 before; a contrast feathered
across a light paint is drawn along a smooth curve to 0.41 pixels (root
mean square, at most 1.34), where it wandered 1.29 (at most 6.28) by the
cell's middle. `the_default_rig_draws_todays_picture` holds.

**Not done.** The rack's paint pictures still draw no flakes. A slot
paint's saved finish is still not drawn. A film over a varnish lets the
varnish through by what the film does not hide, though a film's own
surface is paint; nothing lays a film over a varnish today. The chrome
horizon's reflection is stepped where the mesh's normals turn from one
triangle to the next, seen in the close-ups: a matter of the mesh's
normals, not of paint, and not touched here.

### After use: the sparkle's size (2026-11-28)

Asked for by the maintainer: "Oh and maybe a slider to adjust sparkle size
in metallic paints. Just a global is fine for now."

**Sparkle**, in millimetres, beside *Pooling* in LAYERS and in Preferences
under PAINT: how big each of a metallic paint's flakes is drawn, from
0.05 mm to 1 mm, 0.2 mm (the size the shader had as a constant) unless set.
One size for every metallic in every body. It is kept in `paint.conf` as
`sparkle`, beside `pooling` and `reach`, when the number is let go; a
`paint.conf` from before reads 0.2 (`app/pooling.rs`). The shader is
handed it each frame in a new word of its uniforms,
`hani_gpu::Uniforms::sparkle` (16 bytes; the block was 208 bytes before
the arrays and is 224), so a change is a write of the uniforms and no
remesh. It changes no paint and nothing exported: the paint's pictures on
the rack draw no flakes, and an export carries no flakes.

**Fading.** A flake fades out as it shrinks below a pixel (the shader's
`shown`, by the flake's size over what a pixel spans), so a smaller flake
fades out nearer the eye. Measured on a metallic ball with
`pictures_of_sparkle_sizes`: at 0.05 mm the flakes are a fine grain 6 mm
and 20 mm off the surface and gone, a smooth metal, from the whole ball's
distance; at 1 mm a coarse glitter at every distance. Whether a size
shimmers was measured by moving the camera sideways a little and counting
the points of the ball that keep their colour within 8 levels: 0.2 mm
keeps 91.3% to 96.9%, 0.05 mm 83.0% to 88.1% where it is shown, 1 mm
97.1% to 99.3%. The share lost is, at every size and distance, about 0.43
of the share of neighbouring pixels that lie across a flake edge: a finer
sparkle has more edges, and no size loses more at an edge than another.
So the fade was not retuned.

**Tested.** The setting is clamped (a NaN is the usual size) and handed to
the viewport; the file's text reads back as written, one without
`sparkle` reads 0.2, and one out of range is brought into it
(`app/pooling.rs`). Offscreen: close in, the share of neighbouring pixels
across a flake edge is 0.26 at 0.05 mm, 0.069 at 0.2 mm and 0.014 at 1 mm,
falling about as a flake's edge over its area does; 0.2 mm is the picture
drawn by default, to the byte; `the_default_rig_draws_todays_picture`
holds.

**Not done.** A paint's own sparkle size (it is one for every metallic, as
asked for now); flakes in the rack's paint pictures; a flake's tilt (how
much each flake leans, 0.35) as a setting.

### After use: varnish that goes on clear, and a flatten that keeps the metal (2026-11-29, issue 240)

Found by the maintainer: "Applying varnish via settings should go on clear
and not have milky or white coloring ( the modern varnishes for minis are
quite good )"; "Varnish selected and applied from the paint rack seems to
go on as white without affecting surface finish, it doesn't show up as
gloss"; the paint card showed a gloss varnish as Kind *Paint*, colour
E5E5E5, on a white ball, with no Varnish in its list and nothing to say
what a kind does; and "Flatten layers removes most of the metallic effect".

**Four causes, and none of them the same.**

- *The coat was a haze.* COATS' *Apply* made a Varnish layer as it should,
  and the colour put together under it was untouched. The haze was in the
  shading: every coat, whatever its roughness, reflected 0.04 of the
  surrounding, the room the lights light included, and a rough coat
  spreads that over the whole surface. Over near black (20 20 22) on the
  GTX 1650 Ti, a matte coat took the ball's mean lightness from 16.1 to
  35.6 levels and gloss to 42.4; over a dark red (120 20 20) a matte coat
  took its colourfulness from 88.3 to 71.1. Paint with no varnish reflects
  nothing of the surrounding in this model, so every coat added a white
  veil.
- *The rack had no varnish.* The index filed each varnish by its product
  line: AK's "Gloss Varnish" was a *paint*, Army Painter's "Anti-Shine Matt
  Varnish" a *wash* and a *primer*, Vallejo's airbrush ones *air*, its
  "Gloss Metal Varnish" a *metallic*, Citadel's 'Ardcoat and Stormshield
  *effect*, with the white or grey the tables give them. Taken up, a varnish
  was that colour on a Normal layer: white paint, and no finish.
- *The card listed no Varnish*, the kind not existing, and said nothing of
  what a kind does.
- *A flatten dropped the metal.* A layer's metal is a flag on the layer,
  not in its paint; a flatten put every colour on one plain layer, so a
  metallic became plain paint of its colour.

**A coat is clear** (`hani_gpu::lights`, `Surface::finished`, and the
shader's `finished` line for line). It leaves the colour under it alone,
and in place of the paint's own sheen lays a white reflection of the lights
and the sky, as much of it seen as the coat is smooth: `clarity`, the
square of one less the roughness, 0.72 for gloss, a quarter for satin, a
hundredth for matte. A rough coat's scattered light is not drawn. And a
coat over paint reflects none of the room the lights light (`Surface::room`,
a new share, 1 for every material and metal), which over dark paint was a
haze over the whole of what faced the eye. A metal keeps all of it.
Measured on the GTX 1650 Ti, over the same near black: matte 16.1 to 15.7,
satin to 19.1, gloss to 26.0 (its highlight and the sky in its upper
half); over the dark red, matte keeps colourfulness 86.7 of 88.3, gloss
78.8. A gloss's highlight on a grey ball now peaks at 255 over 219 pixels,
satin at 106 over 12,799 and matte at 102 over 20,006. What was tried and
dropped: the coat's reflection made smaller by the roughness alone, with
the room left in (gloss over near black still went to 33); the coat's
surrounding cut by a higher power of its smoothness (the room was most of
it, and 29 at best). Both were drawn on the CPU by the Rust twin and looked
at side by side.

**A varnish is a kind** (`paint_index::Kind::Varnish`, code `varnish`). The
classifier (`scripts/paint_index.py`) files a paint whose name has the word
*varnish* as one, whatever its line (an airbrush or spray one keeps its
`a` or `s`), and gives it the finish its name says as a flag, `g` gloss,
`t` satin, `m` matte, satin where the name says neither (Munitorum Varnish);
the overrides add Citadel's 'Ardcoat (gloss), Stormshield (satin) and
Lahmian Medium (matte). "Varnished Wood" is a colour and stays a paint.
The index has 32 varnishes, regenerated from the same commit of the tables.
A rack paint keeps a finish, written after its name as `<TAB>gloss` and so
on; a copy from before does not know the kind and leaves that line out.

**Taken up**, a varnish leaves the colour in hand alone, gives COATS'
varnish its finish, and suits the active layer: an empty one becomes a
Varnish layer, one with paint gets a Varnish layer over it, "Varnish"
(named for the varnish until review: a second varnish taken up lays its
own finish on the same layer). Every touch then lays its finish, as strokes on a Varnish layer
always did: brushed, sponged, sprayed or poured. A wash's or a contrast's
touch in hand goes back to *Loaded*; in the Decal touch a varnish is not
taken up, having no colour for a slot.

**Seen as what it is.** A varnish's picture, on the rack and in the card,
is the slapchopped ball's shape painted a mid slate (70 78 92) and
varnished, lit by the viewport's model in Rust: a gloss shows its tight
highlights and the sky, a matte none. Slate because a clear coat over
white, the varnish's index colour, cannot be seen at all. In the card a
varnish has *Finish* (Matte, Satin, Gloss) in place of the colour's hex,
channels, filaments and mixer; a paint made a varnish there takes the
finish its name says. The *Kind* list, in the card and in the index search,
says on hover what the chosen kind does to the engine (the layer it goes
on, the touch it is taken up with), and the help page *Paints* has every
kind in full.

**Racks kept before.** A paint with a brand came from the index as it was,
since the designer keeps what it saves with no brand. So a rack paint whose
brand, name and colour are a varnish of the index now, kept as another
kind, is read as that varnish; the file is not written on reading, and is
written as a varnish the next time the racks are kept. A paint the user
made and named a varnish stays what it was made as. **Documents** saved
with a "varnish" laid by the old fault hold white paint on a Normal layer
(named for the varnish when it was given a new one): nothing marks it as
a varnish, so it opens as that white paint, and is the user's to delete
or hide.

**A flatten keeps what is seen** (`paint/flatten.rs`). The colour is put
together as before; the finish too, as the four amounts the shader draws
by, and laid back on as few layers as hold it: *Paint*, plain; *Metal*, a
metal layer of flakes, and *Chrome*, a chrome one, of the same colour, the
coverage shared out so that the three over each other are that colour at
that coverage, with the metal and the flakes it had (chrome at `M - F`
over flakes at `F / (1 - (M - F))`); and the varnishes as they were. Where
paint lay over a varnish, keeping the varnish over the flattened paint
would have shown it there, so the coat is put together again on two
varnish layers, the finishes either side of each voxel's roughness by
their shares: the shown varnish layers the user made, their names and
opacities, are then not kept, two new ones in their place (a hidden one
is kept). A stack with no metal and no paint over a shown varnish
flattens to one layer and its varnishes, as it did. What is not kept: pooling, as a merge never kept
it (a film is put together as on a flat, its colour and how much of a
metal under it it hides alike); two metals blended in a voxel are kept as
what the shader draws (the share of flakes and of chrome), their colour
the blended colour, as before; a varnish laid with a metal's code over
bare clay, which no tool lays, loses its metal.

**Tested.** The renderer: the Rust twin over five paints at every way a
surface faces the eye, a matte coat lighter at no point by more than a
level and the middle of how far each point moves at most 1, 3 and 10
levels for matte, satin and gloss (19 for matte over near black before);
offscreen on the GPU, a whole coat and half of one over four paints change
the mean lightness and colourfulness by at most 2, 5 and 11 levels (the
matte coat over near black moved it 19.5 before); the shader's mix is still
the Rust twin's, and the gloss is still tighter and brighter than the
matte. The index: every paint named a varnish is one, with the finish its
name says, and Varnished Wood is not. The rack: a varnish's finish reads
back from its file, for any rack (a property); an old rack's index varnish
reads as a varnish, one of the user's own does not. The application, by
its messages and pointer events: a gloss varnish taken from the rack keeps
the colour in hand, makes a Varnish layer named for it, and a stroke lays
the gloss code and no colour, the colour seen unchanged and a gloss coat
over it; the airbrush and the fill lay it the same; a paint after it goes
on a Normal layer of its own; the card opens it as a Varnish with its
finish and keeps a finish changed. The flatten: any stack of plain layers,
metal, chrome or neither, and varnishes, flattened, looks as it did at
every cell of the surface to a level of colour and two and a half of each
amount (a property, 32 stacks a run); the maintainer's horn (gold under a
multiplied shade under gloss) flattens to Paint, Metal and the gloss;
chrome over a metallic under paint over two varnishes flattens to Paint,
Metal, Chrome and two varnishes, looking as it did. Each new test fails
with its fix taken out.

**Not seen in the window**: the desktop is the maintainer's. Seen in
offscreen renders and the Rust twin's pictures. What to look for: a matte
coat from COATS over dark paint leaves it as dark as it was; a gloss shows
a small bright highlight and the sky over the top of a form, and no haze
elsewhere; a varnish on the rack is a slate ball, glossy or flat; the card
of a varnish says Varnish and has Matte, Satin and Gloss; a gold horn
flattened keeps its sparkle.

**Not done.** A merge of bodies (`Volume::flattened_paint`) brings the
colour and not the metal. The finish of a paint of the other kinds (a
wash's sheen, a contrast's satin) is not drawn: only a varnish lays a
finish. (Merge down was in this list; see the review below.)

**After review (2026-11-29).** An adversarial review of the pull request
found these, each put right on the same branch:

- *A varnish over a bare metal went black.* A coat set the reflectance
  and the reflection of whatever it lay on to its own, and a bare metal
  material (pewter) has all its colour in its reflection and no diffuse.
  On main a matte coat over bare pewter took its mean from 106 to 26; on
  the first round of this branch, to 0. Now over a surface that is itself
  metal a coat changes only how rough it is, and a coat smoother than the
  surface under it keeps the more of the two reflections, so a gloss over
  a shining plastic is no duller (`Surface::finished`, `finished` in the
  shader). The Rust twin, under the default rig, mean lightness bare,
  matte, satin and gloss: clay 153.1, 151.3, 151.7, 153.0; polystyrene
  138.2, 133.9, 134.4, 138.7 (gloss was 136.0); green stuff 117.7, 114.0,
  118.7, 119.5; pewter 106.1, 105.3, 106.1, 102.1, its brightest 250
  bare, 142 under matte and 255 under gloss; resin 222.0, 219.6, 219.8,
  222.1. Offscreen on the GTX 1650 Ti, the shader draws each bare material
  under each finish as the twin does (97% of pixels within 3 levels; in
  fact all but at most 88 of 66,737), and bare pewter reads 124.7, matte
  114.0, satin 124.6, gloss 120.6.
- *A gloss over the dark red*: its colourfulness 88.3 to 78.8 is its
  highlight and its reflection, and partly a reflection of the ground. On
  the ball's lower half, which faces the ground and away from the
  highlight and the sky, a gloss lifts the dark red's lightness from 28.2
  to 31.7 and near black from 12.0 to 16.3; matte and satin move it by at
  most 1.2. That is a mirror showing a dim floor, smaller than the haze
  the maintainer saw, and is what a gloss coat does; it is said in the
  help.
- *A varnish taken up while erasing* made an empty Varnish layer for the
  eraser to work on. Erasing, a varnish now changes no layer, as no paint
  taken up does.
- *After a varnish, a colour chosen* by its hex, a swatch, its channels or
  the eyedropper left the brush on the Varnish layer, laying the varnish
  while the colour in hand showed a colour. Each road now leaves it for a
  layer the brush suits (`colour_taken`). A touch chosen keeps the
  varnish (a varnish is sprayed, sponged and poured as well as brushed),
  and the colour in hand shows the varnish, its picture and its finish,
  whenever a stroke would lay one. The layer a varnish of the rack makes
  is named "Varnish": a second varnish lays its own finish on it.
- *Clear coats not named varnish* went on as white paint. Added by the
  overrides, by product, never by the word "clear" (Clear Red and the like
  are colours), with a fifth column for a finish the name does not say:
  Tamiya's X-22, X-35 and XF-86, LP-9, LP-23 and LP-24, TS-13, TS-79 and
  TS-80; Mr Hobby's Aqueous H20 and H30, Acrysion N20 and N30, Mr Color 46,
  181 and 182, GX100, and the sprays SP30 and SP46; Mr Paint's four Super
  Clears; Reaper's Gloss Sealer and Brush-on Sealer (satin, its name
  saying no finish); Revell's two Email Clears. 59 varnishes in all.
  Looked at and left: Italeri's three "Clear Acryl" (4636AP to 4638AP),
  which the tables name alike, so that an override by name cannot tell
  gloss from flat; Mr Hobby's GX114 Super Smooth Clear and "Super Clear
  Gray Tone", whose finishes I could not be sure of; the mediums (AK's
  Gloss and Matte Medium, Mission Models' Transparent Medium), Vallejo's
  Clear Base, Mission Models' Clear Primer and Tamiya's Lacquer thinner,
  which are not coats. A semi-gloss or semi-matt name is now a satin; it
  was read as a gloss. A search by nearest colour leaves varnishes out
  unless the kind asked for is Varnish.
- *Merge down after a flatten lost the metal*: the Metal merged onto the
  Paint went plain, the Chrome onto the Metal turned to flakes. A layer
  holds one finish; two layers of different finishes, both with paint,
  are refused with a status line, as a varnish was (silently, before;
  now it says so too). Merging them rightly would need the flatten's
  layers again, and a merge is asked for one layer. One of the two empty,
  the merged layer takes the finish of the one with paint. This refuses
  what main merged by taking the lower layer's flag: a contrast or a
  glaze merged down onto a metallic, which main made all metal.
- *Hidden varnishes past the layer limit were dropped* by a flatten. It is
  refused instead, the stack left as it was, and the status line says how
  many layers it would need.
- *The cost.* Measured in release with `what_a_flatten_costs`, on the
  application's default body (a ball of 30 mm radius at 0.25 mm, 320
  bricks of paint) and on a stand-in for a 30 mm figure at 0.1 mm (a ball
  30 mm across, 440 bricks), each with a red coat, a gold metal, half a
  glaze and a gloss over all; the median of five, the machine shared with
  other builds (load average 20 to 24 on 12 threads). The first round:
  default body 1,690 ms against main's 850, the figure 2,250 against
  1,548. Each brick is now worked out on its own across every core, and a
  voxel no shown layer has paint at (most of each brick) is left bare
  without working it out: default body 299 ms against main's 670, the
  figure 471 against main's 994, in one run. Still over a quarter of a
  second on the figure on this loaded machine: what is left is the
  colour and the finish put together for every voxel of the band, once.

**After the second review (2026-11-29).** Five more, put right:

- *A decal stamp after a varnish laid near-black paint.* The stamp took
  its pigment on the press from what a stroke on the active layer lays,
  which on a Varnish layer is the finish's code, and laid it as a colour
  on a new Normal layer "Decal: Hazard" (2,398 voxels of `[3, 0, 0]`, the
  reviewer's run). Older than this work, but the rack is now the ordinary
  road onto a Varnish layer. Chosen: with a varnish in hand on its Varnish
  layer, a stamp lays the finish in its shape on that layer, a gloss
  stencil on a matte model, and makes no layer; it is drawn pale while
  dragged. With a paint in hand a stamp is that paint on a decal layer, as
  before. A Varnish layer is never taken as a decal layer. Looked through
  for any other road that laid a finish's code as a colour: a stroke, a
  fill, the airbrush and a coat of the body each read the pigment as they
  lay and lay on the active layer, so on a Varnish layer they lay the
  finish there; the eyedropper reads what is seen, which a varnish leaves
  as it was; a decal's slots take their paints from the rack, and a
  varnish is not taken up in the Decal touch. The stamp was the one.
- *Paint feathered onto bare pewter under a varnish was darker than
  either side.* The surface was blended field by field before it was lit,
  and the coat then cut the metal's reflection by the paint's share as
  well as its own. Now each part is finished on its own, and over a
  material that reflects or is metal the two parts are lit apart and the
  light mixed (`painted_shade`, in the shader and the Rust twin line for
  line); over the clay and the others that reflect nothing the fields
  still blend, which lights the same at one shading. Red over pewter, the
  Rust twin, mean lightness at coverage 0, 0.3, 0.8 and 1: no coat 106.1,
  93.2, 61.4, 32.6 (was 106.2, 80.2, 42.7, 32.6); matte 105.2, 92.3,
  60.5, 32.2 (was 105.3, 56.3, 27.9, 32.1); satin 106.1, 93.4, 62.2, 35.2;
  gloss 102.1, 91.2, 64.2, 42.5. Offscreen on the GTX 1650 Ti every pixel
  is the twin's within 3 levels but at most 144 of 66,737 under gloss, and
  pewter at 0, 77, 204 and 255 of coverage reads 114.0, 99.8, 65.2, 34.0
  under matte. A property over coverage, colour, material and finish
  holds the mean light to its ends and its order to a twentieth of a
  level; the mean lightness of sRGB colours is not held, since from grey
  clay to a saturated green with no finish at all it steps past an end by
  two levels, as it did before (that path did not change). The cost: a
  pixel partly painted over pewter, polystyrene, green stuff or resin is
  shaded twice; worked out, not measured.
- *A varnish taken up while erasing was dropped* when Paint was chosen.
  The varnish in hand is now kept (`PaintingState::varnish`): set by a
  varnish of the rack, by COATS' varnish and by choosing a Varnish layer;
  left by any colour chosen, a paint of the rack, a glaze, a wash's or a
  contrast's touch, or another layer made active. Paint with it in hand
  makes a Varnish layer; a colour chosen while erasing on a Varnish layer
  goes on a paint layer when Paint is chosen.
- *Merge down refused what main merged rightly.* A plain tint (Multiply,
  Screen, Glaze, Wash, Contrast) over a metal or a chrome merges into that
  metal, as on main: the metal seen through a tint. Refused where the tint
  lies past the metal, which would make plain paint metal there. Covering
  paint over a metal, a metal over plain, chrome over a metal and a metal
  over chrome, both with paint seen, are refused. A layer empty or at no
  opacity holds nothing seen, and the merged layer takes the other's
  finish. A hidden layer is refused: a merge keeps what is seen, and on
  main threw a hidden layer's paint away. A test over every pair of blend
  and finish: 168 merge, 193 are refused, each as the rule written apart
  in the test says.
- *The finish by a varnish's name.* The application's rule had no
  semi-gloss rule ("Semi-gloss Varnish" gloss, where the script gave
  satin; "Semimatt" matte against satin). One rule now, the script's in
  its order, tested on a table of names worked out by running the script,
  and on every varnish of the index whose finish no override sets.
  Revell's two Email Color Clears share a brand, a name and a colour, one
  gloss and one matt, so an old rack's line cannot tell them apart: such a
  paint is read as a varnish of the finish its name gives (satin), not the
  first found, and the help page says to choose its finish.

**After the third review (2026-11-29).** Five small things:

- *A tint one voxel past its metal refused the merge.* Every real glaze or
  wash strays past the metal it is over, so the merge restored in the
  second review was refused nearly always. Now nothing is refused and
  nothing lost: the tint goes into the metal where the metal under it is
  whole (all its coverage, its layer at full opacity), and what lies past
  it or over its feathered edge stays on the tint's own layer
  (`Merged::TintKept`), with a status line saying so. All of it over whole
  metal, the tint's layer goes, as before.
- *A layer not seen was treated two ways*: a hidden one refused even when
  empty, one at no opacity merged and its paint lost. One rule: a layer
  that holds paint and is not seen (hidden, or at no opacity) is refused
  (`MergeRefused::Unseen`); one that holds none merges away.
- *An undo left the varnish in hand* after taking away the Varnish layer it
  had made, so Paint made a new one. Undo and redo now put it right as
  every change of the layers does (`varnish_follows_the_layer`): another
  layer where a stroke goes, or that layer made or unmade a Varnish layer,
  and the varnish is in hand on a Varnish layer and not on any other.
- *The merge test held the code to itself.* A test now asks what a merge
  is for: over every pair of finish and blend that merges, on layers of
  uneven coverage with the upper straying past the lower, what is seen at
  each cell of the surface after is what was seen before. Measured: the
  colour to a level, and a glaze's, a wash's or a contrast's pooling,
  which a merge puts together as on a flat as it always has, by at most
  3; the flakes and the chrome to two and a half levels; the metal too,
  but for a tint merged into its metal, which only gains, by at most 0.102
  of the finish, what the tint hid. The help page says so.
- *A seam could hide in the shader.* It lit a part painted pixel apart
  over a material that reflects or is metal and blended it otherwise; a
  made-up material reflecting nothing at 0.2 roughness, against the same
  reflecting a millionth, was 51 levels apart at half coverage. Now it is
  lit apart at every part painted pixel. Over the clay the two ways give
  the same light (measured in the Rust twin: no difference to a
  thousandth of a level at nine coverages under none, matte, gloss and a
  metallic), and the made-up pair are equal to a hundredth. The cost was
  measured by the coordinator: 3.1 ms a frame at 1920 by 1080 on the GTX
  1650 Ti either way. The coverage property is now held on the mean light
  before the display clips it, which a mix of two lights moves through in
  order; the mean of each pixel's clipped sRGB lightness can step past an
  end by a twentieth of a level (pewter under satin, from a green), the
  case proptest found and keeps.


## 9. Where it goes in the window

- **Paint's library tab** is the rack: the rack's name and a list to swap
  racks, its swatches (each a picture of the paint on a slapchopped
  ball, with the keys 1 to 8 on them), Add paints (which opens the index
  search), and New paint, which opens the paint designer.
- **P** brings the rack in hand up at the pointer.
- **Paint's settings tab**: the layers panel (section 1), always open at
  the top; then the tool in hand's settings (size preset, flow, sponge
  pattern, airbrush spray) and the paint in hand (kind, finish).
- **The one-click coats** are buttons in a COATS section of the settings
  tab, and in a Paint menu: Base coat, Zenithal, Spongechop, Varnish.
- **The rail**: Brush, Airbrush, Sponge, Decal, Fill, Mask, Measure.

## 10. Stages

1. **Layers.** The stack on every body (name, blend, opacity, visible,
   locked, active), the composite brick by brick, undo per layer, the file
   (an old document opens as one layer), Move and Bulk carrying every
   layer, the layers panel, merge down and flatten. Today's paint and
   touches paint the active layer.
2. **Index and racks.** The generated index (with the classifier and the
   override table), search by name and colour, racks (make, swap, add,
   reorder, files), custom paints, keys 1 to 8 on the rack, the kind
   choosing the blend.
3. **Brush sizes and the airbrush.**
4. **The sponge reworked, and the one-click coats**: base coat, zenithal,
   spongechop, each on its own layers.
5. **Stamps and decals**, on decal layers.
6. **Varnish**: varnish layers, the finish drawn, and the exports'
   roughness and metalness.

How each is tested, as the rest of the studio is: properties where a
rule holds for any input (a zenithal never makes a surface facing the
light darker than one facing away; a spongechop never puts more of the
light in a recess than on the peak next to it; a search for a paint's
exact name finds it first; the nearest paint to a paint's own colour is
itself; a contrast layer over a lighter layer comes out lighter; moving
a layer up and down and back leaves the composite as it was; a stack
flattened is the composite), the application driven by its messages, and
a look on the screen.

## Open questions

1. **Pantone and RAL**: in the index as colour references (searchable,
   not paints), or left out?
2. **Colour distance for search**: OKLab (cheap, good) or CIEDE2000 (the
   reference, heavier)?
3. **Zenithal shadowing**: a ray toward the light from every surface
   point costs time on a big model; on by default, or a box to tick?
4. **Contrast paints**: is "tints by the value under it, pools in
   recesses, thins on edges" close enough, or should a contrast's
   behaviour be measured from swatches of real ones?
5. **Racks and filaments**: should a rack also say which filament each
   paint prints in, for a printer that prints colour?
6. **Decals that come with it**: which pictures?
7. **Layers across bodies**: is a layer one body's, or can a layer
   ("Varnish: matte") cover several bodies at once?
8. **The slot recipes**: answered by the maintainer on 2026-11-25:
   painting by filament slot is removed. An old document's slots are laid
   into its colour paint when it opens (`paint/old_slots.rs`).

## Sources

- The paint tables: [Arcturus5404/miniature-paints](https://github.com/Arcturus5404/miniature-paints), MIT.
- Sponging on miniatures: [Goonhammer, Hobby 101: Sponge Painting](https://goonhammer.com/hobby-101-sponge-painting), [FineScale, chip paint with a sponge and microcell foam](https://finescale.com/how-to/articles/2022/05/chip-paint-with-a-sponge-and-microcell-foam/), [Age of Miniatures, stippling](https://ageofminiatures.com/stippling-technique-for-miniatures/).
- Slapchop: [Loot Studios](https://blog.lootstudios.com/paint/slapchop-and-how-to-paint-an-army-of-minis-really-fast/), [Empire of Minis](https://empireofminis.com/blogs/miniature-painting-and-basing/slapchop-painting-technique-the-fastest-way-to-get-your-miniatures-table-ready), [Goonhammer, one-coat painting](https://www.goonhammer.com/hobby-101-one-coat-painting-speed-paints-contrast-and-more).
- Zenithal: [Composite Paint, zenithal priming explained](https://compositepaint.com/learn/zenithal-priming-explained/), [Age of Miniatures, zenithal highlights](https://ageofminiatures.com/zenithal-highlight-techniques-for-miniatures/).
- Varnish: [Goonhammer, how to use varnish](https://goonhammer.com/hobby-101-how-to-use-varnish-with-miniatures), [Age of Miniatures, matte, gloss and satin compared](https://ageofminiatures.com/best-varnish-for-miniatures/).
