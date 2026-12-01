<!-- SPDX-License-Identifier: AGPL-3.0-only -->

# Paints

A paint on the rack is a name, a kind and, for every kind but a varnish, a
colour. The kind is not a label: it decides which layer the paint goes on,
how that layer lies over what is under it, and which touch the paint is
taken up with. Taking a paint from the rack suits the active layer to it: an
empty layer takes the paint's blend, and one with paint on it gets a new
layer over it, named for the paint. Any touch and any blend can be chosen
after; the kind is where they start.

The kind of a paint is changed in the paint card (*Edit* beside the chosen
paint, or *New paint*). Resting the pointer on the *Kind* list says what the
kind chosen in it does; the table below has them all.

## The kinds

| Kind | Layer | Taken up with | What it does |
|---|---|---|---|
| Paint | Normal | the touch in hand | Covers what is under it by its coverage |
| Air | Normal | the Airbrush | As Paint; thinned for the airbrush |
| Metallic | Normal, metal | the touch in hand | Covers, and the surface is metal where it is on top: its colour is what it reflects, with fine flakes that catch the light. With *Chrome* ticked it is nearly a mirror |
| Contrast | Contrast | the Contrast touch | A coat of film: its own colour over white, the undercoat's light and hue through it over anything else, a little of itself over black. Pools in recesses, thins on edges |
| Wash | Wash | the Wash touch | A film with little body: hardly there on a flat, deep in a crease, run off an edge |
| Stain | Glaze | the touch in hand | A thin film that tints every layer under it, deeper in a crease |
| Primer | Normal | the touch in hand | As Paint |
| Spray | Normal | the Airbrush | As Paint |
| Dry | Normal | the Drybrush | As Paint; caught only by what stands up: edges, and the whole of a top up to the brush's radius across |
| Effect | Normal | the touch in hand | As Paint |
| Varnish | Varnish | the touch in hand | No colour: a finish over what is under it. See below |
| Reference | Normal | the touch in hand | A Pantone or RAL colour, not a paint. Covers, as Paint does. Found only when the search's kind is Reference |

A wash's or a contrast's touch wants a layer of its own; taking up a paint
of another kind while one of those touches is in hand changes the touch to
*Loaded*.

The kinds of the paints in the index were read from their product lines and
names. Where one is wrong, change it on your rack in the paint card. Clear
coats sold under other names than varnish (Tamiya's X-22 Clear and XF-86
Flat Clear, Mr Hobby's Clear and Flat Clear, Mr Paint's Super Clears,
Reaper's sealers, Revell's Clear) are varnishes too. A search by nearest
colour leaves varnishes out, a varnish having no colour to be near, unless
the kind asked for is Varnish.

## What stands up, and what pools

A drybrush and a sponge read the shape at the brush's size. What stands up
into them is caught: a sharp edge most, then a crest, then the whole of a
top up to the brush's radius across, middle and all, evenly and a little
less than its rim. A top is as wide as it is across its narrowest, so a
strap, a ridge or an oblong is caught along its length as a round top as
wide is. A wider top's middle takes less the wider it is, and a top twice
the brush's radius across is caught round its rim only, as the edge of a
table is; a flat or a gentle form broader than the brush is not caught at
all. To catch the middle of a wide top, use a larger brush. Tops close
together are each a top of their own, but a line engraved narrower than a
quarter of the brush's radius does not make the panels either side of it
tops: the brush bridges it and catches the line's edges. (A panel about
as wide as the brush itself may still be caught in part.) The inside of a
bowl, a crater, a socket or a cup is no top at any size.
*Catches* orders them: at its least only the sharpest edges take paint, at
its most every raised form does. A sponge's *More on edges* gives the same
things more specks.

The bands a sponge leaves along a stroke are its strokes' own: each stamp
lays a share of a coat, and where strokes overlap more, more is laid.
Strokes half the brush's radius apart lay it evenly.

A glaze, a wash and a contrast pool into what is deeper than *Pooling
reach* lets a ball of that radius into, and thin on sharp edges. The reach
decides which recesses pool; it does not change what the high ground
takes, which is what a flat takes, less a little where it is rounded, nor
how much a sharp edge thins, which is as at the usual reach.

## Varnish

A varnish is clear. It changes how the surface under it shines and nothing
else: the colour, the metal of a metallic and its flakes stay as they were.

- **Matte** takes the shine off what is under it: a gloss varnish, a shining
  plastic, a metal's highlight. Over paint with no varnish, which shines
  little, it changes next to nothing.
- **Satin**: a soft, wide sheen.
- **Gloss**: a tight bright highlight and a reflection of what is round the
  model, the sky above and the dim ground below, as wet paint, an eye or a
  gem has. Over dark paint the reflection of the ground lifts it a little.

A matte varnish over a metallic, or over a bare metal such as pewter,
dulls its highlight and keeps its colour, as it does on a model; a gloss
one keeps it sharp. A gloss over a shining material is no duller than the
material bare. Paint feathered onto a bare metal, varnished or not, is lit
between the metal and the paint, by how much paint there is.

A varnish goes on in either of two ways, and each lays the same thing, a
Varnish layer:

- **Over the whole body** from *COATS*, in Paint's settings: choose
  *Matte*, *Satin* or *Gloss* beside *Varnish* and press *Apply*. A new
  layer, "Varnish: Gloss" and so on, goes over the active one.
- **Brushed, sponged, sprayed or poured** like paint: take a varnish from
  the rack, or make one in the paint card with the kind *Varnish* and its
  finish. The active layer becomes a Varnish layer, "Varnish" (or one
  goes over it, if it has paint), and every touch then lays the varnish's
  finish where it goes; the colour in hand shows the varnish while it
  does. The finish is also *COATS*' varnish finish, so an *Apply* after it
  varnishes the whole body the same. Choosing a colour after it (its hex,
  its channels, a swatch, *Pick from model*, or a paint of the rack) goes
  back to a paint layer. A varnish taken up while erasing changes no
  layer, as no paint taken up does, and is in hand when *Paint* is chosen.
  Choosing a Varnish layer in LAYERS puts its varnish in hand too.

With a varnish in hand on its Varnish layer, the *Decal* touch's stamps
stamp the varnish's finish in the stamp's shape on that layer, as a gloss
stencil goes on a matte model; it is drawn pale while it is dragged. With
a paint in hand, a stamp is that paint on a decal layer of its own. A
decal's picture goes on in its own colours, on a decal layer, whatever is
in hand. A varnish is not taken up in the *Decal* touch, having no colour
for a decal's slot.

A varnish's picture on the rack is a slate grey ball varnished with it: a
gloss one glossy, a matte one flat.

A rack kept before varnishes were a kind of their own has each varnish from
the index as the white or grey paint the index called it. It is read as the
varnish it is, and written as one the next time the rack is kept. A paint
you made yourself and named a varnish stays what you made it: open it in
the paint card and choose *Varnish*. Paint already laid on a model by such a
"varnish" is white paint on its layer (usually a layer named for the
varnish); delete or hide that layer, and varnish again. Revell's Email
Color Clear comes in gloss and in matt under one name and one colour, and
an old rack cannot say which it held: it is read as a satin varnish.
Choose its finish in the paint card.

## Flattening layers

*Flatten* in the LAYERS block puts the stack together so that it looks as
it did. The colour of every shown layer goes onto one layer, "Paint". What
is not colour is kept over it: a layer is metal or not, so where there was
metal it is kept on a metal layer, "Metal", and chrome on a chrome one,
"Chrome", of the same colour; and the varnishes stay as they were, with
their names and opacities. Where paint lay over a shown varnish, keeping
the varnish over the flattened paint would put its shine on that paint:
so the shown varnishes are put together again instead, on one or two new
varnish layers, "Varnish" and "Varnish 2", that give each point the shine
it had, and the varnish layers you made are not kept (a hidden one is).
A stack with no metal and no paint over a varnish flattens to the one
layer and its varnishes, as it always has. A flatten that would need more
layers than a body holds is refused, and the status line says so.

*Merge down* puts a layer into the one under it, and a layer holds one
finish: plain, metal (a metallic's flakes) or chrome. With both holding
paint that is seen:

| Under | Over it | Merged |
|---|---|---|
| any finish | the same finish, any blend | one layer of that finish |
| metal or chrome | plain paint of a tint: Multiply, Screen, Glaze, Wash or Contrast | the metal, seen through the tint: where the metal under it is whole, the tint goes into a layer of that metal. What of the tint lies past the metal, or over its feathered edge, stays on its own layer, and the status line says so: nothing is lost |
| metal or chrome | plain Normal paint, which covers | refused |
| plain | metal or chrome | refused |
| metal | chrome, or chrome under metal | refused |
| any | a varnish, or a varnish under anything | refused: a varnish holds a finish and no colour |

A tint merged into its metal makes the metal look a little more metallic
there: a glaze, a wash or a contrast hides a share of the metal under it,
and once merged the metal is the whole of that finish. A whole contrast
over a metal takes its share from 0.88 to all of it, a glaze from 0.95; a
multiply or a screen hides none, and nothing changes. The colour is kept,
but for a glaze's, a wash's or a contrast's pooling, which a merge puts
together as on a flat, as it always has: a few levels in a crease.

A layer that holds no paint merges away, the merged layer taking the
other's finish. One that holds paint and is not seen, hidden or at no
opacity, is refused, since a merge keeps what is seen and would throw its
paint away: show it first. Each refusal leaves the layers as they were
and says why on the status line.

What a flatten does not keep: a wash's, a contrast's or a glaze's pooling.
They are put together as if the surface were flat, their colour and how
much of a metal under them they hide alike, as a merge does.
