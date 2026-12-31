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
| Dry | Normal | the Drybrush | As Paint; caught only by what stands up |
| Effect | Normal | the touch in hand | As Paint |
| Varnish | Varnish | the touch in hand | No colour: a finish over what is under it. See below |
| Reference | Normal | the touch in hand | A Pantone or RAL colour, not a paint. Covers, as Paint does. Found only when the search's kind is Reference |

A wash's or a contrast's touch wants a layer of its own; taking up a paint
of another kind while one of those touches is in hand changes the touch to
*Loaded*. So does taking up a paint with *Smooth* in hand, which lays none.

The kinds of the paints in the index were read from their product lines and
names. Where one is wrong, change it on your rack in the paint card. Clear
coats sold under other names than varnish (Tamiya's X-22 Clear and XF-86
Flat Clear, Mr Hobby's Clear and Flat Clear, Mr Paint's Super Clears,
Reaper's sealers, Revell's Clear) are varnishes too. A search by nearest
colour leaves varnishes out, a varnish having no colour to be near, unless
the kind asked for is Varnish.

## Thin parts and edges

A stroke of paint stays on the side of the model it is pressed on: the back of
an ear, a cloak or a leaf keeps the paint it had, but for some by a rim, where
it is under about 2 mm thick. It goes round an edge, on to a rim, over a low
ridge and down its far side, or down the walls of a groove, as far as the brush
reaches. Of a cloak in folds it takes the side you paint and the crests; where
the folds are sharp, the far side of each wants a stroke of its own, and a
little can reach the lining. The far side of a tall ridge steeper than about 55
degrees wants its own stroke too. Which way a pen leans makes no difference to
that. A wall about one voxel thick can show some of the paint on its other side,
or stay partly covered on the side you paint. *finer*, in RESOLUTION, gives such
a part more voxels.

## What a drybrush or a sponge will catch

With the *Drybrush* or the *Sponge* picked, the surface under the ring is tinted
where a press would lay paint: the stronger the tint, the more. Where the bristles
or the specks will fall differs from one stroke to the next, so the tint shows
what they leave on average. Orange is paint that would be added. Where the same
colour is already whole there is nothing to add, so there is no tint. Blue is
paint that would come off, with *Erase* or an inverted stroke. With a mirror or a
radial symmetry on, every side is tinted. A layer that is locked or hidden takes
no paint, and shows none, and there is no tint while the eyedropper is armed. Varnish
over another finish is tinted for all that is laid, though one light press may
gather unseen and not turn it yet.

## Blending paint

The **Smooth** touch blends the paint that is there and lays none. In Paint,
**Shift** held, or a pen's button set to *Smooth while held*, does the same
with any other touch picked. The shape of the model is not changed.

- Each stamp of the brush takes the paint under it some of the way to the
  average of that paint, so an edge between two colours goes soft, and going
  over a place again and again brings all of it to one colour. A small brush
  along an edge softens the edge; a wide one evens out what it covers.
- *Strength* and *Falloff* are the touch's own, set with *Smooth* picked.
  Under Shift the size is that of the touch in hand (*Smooth*'s own under
  one that has no size). The pattern, the pen's pressure and the mirrors act
  as they do on any stroke of paint.
- Only the active layer is blended, whatever kind of layer it is. Where the
  brush reaches past the edge of the paint, the edge goes thin, and a little
  thin paint reaches on to the bare model beside it. On a layer with no
  paint on it nothing happens, and the status line says so.
- What the mask protects is neither changed nor mixed in.
- On a Varnish layer the amount of varnish is blended. A finish is one or
  another and cannot be mixed, so where two meet, a point goes over to the
  other finish only where more of it comes in than stays.

With *Smooth* picked, the ways of painting, the colour in hand and *Coat the
body* are greyed, as it uses none of them. With the paint brush taken up in
Sculpt, Shift smooths the shape, as it does with every brush there.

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

- **Over the whole body** from *VARNISH*, on Paint's Layers tab: choose
  *Matte*, *Satin* or *Gloss* beside *Varnish* and press *Apply*. A new
  layer, "Varnish: Gloss" and so on, goes over the active one.
- **Brushed, sponged, sprayed or poured** like paint: take a varnish from
  the rack, or make one in the paint card with the kind *Varnish* and its
  finish. The active layer becomes a Varnish layer, "Varnish" (or one
  goes over it, if it has paint), and every touch then lays the varnish's
  finish where it goes; the colour in hand shows the varnish while it
  does. The finish is also *VARNISH*'s finish, so an *Apply* after it
  varnishes the whole body the same. Choosing a colour after it (its hex,
  its channels, a swatch, *Pick from model*, or a paint of the rack) goes
  back to a paint layer. A varnish taken up while erasing changes no
  layer, as no paint taken up does, and is in hand when *Paint* is chosen.
  Choosing a Varnish layer in LAYERS puts its varnish in hand too.

Each point of a Varnish layer holds one finish. On bare surface, or over
the same finish, every touch lays the varnish and builds it up. Over
another finish it gathers, unseen, until there is more of it than is left
showing of the one under, and then that point turns to it: one touch of
half a coat over a whole coat does it, and so do several lighter ones. So
the soft edge of a stroke of gloss over matte is gloss or matte, never
satin, and a light spray of the airbrush held over another finish turns it
after a while. Erasing takes off what has gathered with the rest.

A fill of paint runs on while the colour and the coverage under it are
within *Runs over paint within* of what they are where it began. A fill of
a varnish runs over the finish it starts on and stops at another, however
faint, unless *Runs over paint within* is at its most, 255. Begun on bare
surface, it also covers a finish whose coverage is no more than *Runs over
paint within*.

With a varnish in hand on its Varnish layer, the *Decal* touch's stamps
stamp the varnish's finish in the stamp's shape on that layer, as a gloss
stencil goes on a matte model. While it is dragged it is drawn pale where
the varnish will show, which over another finish is less than its whole
shape where the stamp is grey. With a paint in hand, a stamp is that paint on a
decal layer of its own. A decal's picture goes on in its own colours, at the
opacity set, on a decal layer, whatever is in hand. Colours of a picture too
close to tell apart side by side can share one swatch, and are then laid as one
colour. A varnish is not taken up in the *Decal* touch, having no colour for a
decal's slot.

A varnish's picture on the rack is a slate grey ball varnished with it: a
gloss one glossy, a matte one flat.

A layer's *Blend* in LAYERS can be made Varnish, or a Varnish layer given
another blend, while there is nothing on the layer. With paint or varnish
on it the menu offers only the blends that keep what it is.

## Choosing a layer

A stroke goes onto the active layer, the row that is lit in the LAYERS
block on Paint's Layers tab. Press anywhere on a layer's row to make it
the active one. The active row's name is a field: type in it to rename
the layer. The eye and *Lock* on a row show, hide and lock that layer
and do not change which layer is active.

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

## Merging painted bodies

A body merged into another, or added to one by a bake, keeps the look of
its paint: the colour, the metal, the chrome and the varnish. Each goes on
a layer of the other body that is of that kind, shown, unlocked and at full
opacity, the active one first, and on a new one where none lies in the
right order: "Paint", "Metal", "Chrome", "Varnish". Where the body that comes in is
painted its look is the only one there, whatever layers the other has;
where it is bare the other's paint stays. A hidden layer does not come in.
A merge or a bake that may need more layers than a body holds is refused,
and the status line says so. Pooling is not kept, as it is not in a flatten.
