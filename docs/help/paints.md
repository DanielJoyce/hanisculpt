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
chosen kind does.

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
*Loaded*.

The kinds of the paints in the index were read from their product lines and
names. Where one is wrong, change it on your rack in the paint card.

## Varnish

A varnish is clear. It changes how the surface under it shines and nothing
else: the colour, the metal of a metallic and its flakes stay as they were.

- **Matte**: no shine at all, flatter than paint with no varnish.
- **Satin**: a soft, wide sheen.
- **Gloss**: a tight bright highlight and a reflection of the sky, as wet
  paint, an eye or a gem has.

A matte varnish over a metallic dulls its reflection, as it does on a
model; a gloss one keeps it sharp.

A varnish goes on in either of two ways, and each lays the same thing, a
Varnish layer:

- **Over the whole body** from *COATS*, in Paint's settings: choose
  *Matte*, *Satin* or *Gloss* beside *Varnish* and press *Apply*. A new
  layer, "Varnish: Gloss" and so on, goes over the active one.
- **Brushed, sponged, sprayed or poured** like paint: take a varnish from
  the rack, or make one in the paint card with the kind *Varnish* and its
  finish. The active layer becomes a Varnish layer named for it (or one
  goes over it, if it has paint), and every touch then lays the varnish's
  finish where it goes. The colour in hand stays what it was. The finish
  is also *COATS*' varnish finish, so an *Apply* after it varnishes the
  whole body the same.

A varnish's picture on the rack is a slate grey ball varnished with it: a
gloss one glossy, a matte one flat.

A rack kept before varnishes were a kind of their own has each varnish from
the index as the white or grey paint the index called it. It is read as the
varnish it is, and written as one the next time the rack is kept. A paint
you made yourself and named a varnish stays what you made it: open it in
the paint card and choose *Varnish*. Paint already laid on a model by such a
"varnish" is white paint on its layer (usually a layer named for the
varnish); delete or hide that layer, and varnish again.

## Flattening layers

*Flatten* in the LAYERS block puts the stack together so that it looks as
it did. The colour of every shown layer goes onto one layer, "Paint". What
is not colour is kept over it: a layer is metal or not, so where there was
metal it is kept on a metal layer, "Metal", and chrome on a chrome one,
"Chrome", of the same colour; and the varnishes stay as they were. Where
paint lay over a varnish, the varnish is put together again on one or two
varnish layers that give each point the shine it had. A stack with no
metal flattens to the one layer and its varnishes, as it always has.

What a flatten does not keep: a wash's, a contrast's or a glaze's pooling.
They are put together as if the surface were flat, their colour and how
much of a metal under them they hide alike, as a merge does.
