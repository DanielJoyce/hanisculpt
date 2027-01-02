<!-- SPDX-License-Identifier: AGPL-3.0-only -->

# How it works

A broad view of what happens underneath. None of it needs knowing to sculpt,
but it explains why the tools behave as they do.

## The model is a field, not a mesh

The space round the model is divided into a fine grid of tiny cubes, *voxels*,
a quarter of a millimetre across to begin with. Each voxel holds one number:
how far it is from the surface, negative inside the material and positive
outside. The surface is where that number crosses zero. This is called a
*signed distance field*.

Only the voxels near the surface need a real distance; everything deep inside
is simply "inside" and everything far outside is "outside". So the grid is
stored in blocks of 32 by 32 by 32 voxels, *bricks*, and only the bricks the
surface passes through hold numbers at all. A brick wholly inside or outside is
one number, and empty space costs nothing. That is what lets a fine grid fit in
memory.

Because the model is solid, it cannot have a hole, a gap or a face turned
inside out. Whatever you do to it, it stays a closed, printable solid.

## A brush changes the field

A brush stroke is a run of *stamps* along the path of the pointer. Each stamp
changes the numbers in the voxels under it:

- **Draw** moves the surface out along its normal, by reading each voxel's
  value from a little further in.
- **Inflate** and **Deflate** shift every value up or down, so the surface
  swells or shrinks along its own normals.
- **Smooth** blends each value toward its neighbours, and, for a brush of
  about eight voxels' radius or more (2 mm on a voxel of 0.25 mm), toward a
  blurred copy of the surface that reaches a quarter of the brush's radius.
  Sharp edges and fine details under it go, the smallest first: at full
  strength a pass or two takes away a form about a third of the brush's
  width. The brush's size says how far the smoothing looks. The strength,
  and how hard the pen is pressed, say how much of it each stamp lays, and
  never how far. A lump that stands on ground under the brush comes down to
  that ground whole, its top with its sides, and a tall one faster than a low
  one. For that the brush moves what stands up to half its radius past its
  edge, when it is joined to the ground inside it. A shelf over that ground,
  an arm beside it and the gap under a plate are left alone, unless the gap
  is only a few voxels wide. A shelf held up by a thin post right under the
  stroke can be worn away with the post, unless it is masked. A loose piece in
  the air no wider than the brush's radius goes with the ground. It is a blur,
  and it rounds
  whatever is under it: a ball comes in a little with every pass, and so does
  a wall thinner than the brush's radius. One under about half the radius
  wears through in a pass or a few, as a ridge goes. One two thirds of the
  radius thick loses a little each pass, and goes on losing it. One as thick
  as the radius keeps its thickness. Thin things want a small brush. A brush
  under about eight voxels only blends.
  Shift, and a pen's button set to *Smooth while held*, smooth just as the
  brush does, at the Smooth brush's strength and falloff and the radius of
  the brush in hand (Smooth's own under a tool that has no size). In Paint
  they blend the paint instead, and leave the shape alone. With the
  mask in hand, Shift blurs the mask at the mask's own size, strength and
  falloff. Whether a stroke smooths or blurs is settled when the button
  goes down, and pressing or letting go of Shift after that does not
  change it.
- **Smooth** at the foot of RESHAPE, on the Model tab, smooths the whole body in
  hand once a click, at its *Strength*, less what the mask protects; click
  again for more. A click does to the whole body about what one pass of the
  Smooth brush as it opens (3 mm) does under its middle at the same
  strength: a thin horn or rod goes in a click or two at half strength.
  Each click is one undo. A large body takes a moment, which does not hold
  the window: see *finer* and *coarser*, next.
- **finer** and **coarser** in RESOLUTION, on the Model tab, make every body
  again at half or twice the voxel size, and clear undo. They and *Smooth*
  are done beside the window: look round, change a brush or save meanwhile,
  and the status line says how far they are. One runs at a time, and another
  asked for is refused until it is in place. Change any body before then
  (its shape, mask or paint, an undo too) and what was being made is thrown
  away, as the status line says. So it is if you open or begin another sculpt.
  One that finishes while a card is open or the workbench is
  up waits until you are back at the model. A save made meanwhile holds the
  model as it was before. A large model catches for a moment as they start
  and as they end. In a browser the page waits instead.
- **Clay**, **Flatten** and **Scrape** pull the surface toward a plane under
  the brush. With *Builds up* on, the strength and the pen's pressure set how
  far off the surface Clay's and Scrape's plane is held, and so how fast they
  build or cut: at full strength a pass is about as tall as one of Draw.
- **Pinch** and **Widen** read values from further from, or nearer to, the
  line of the stroke, so whatever is under it gets narrower or wider and keeps
  its height.
- **Move** takes a copy of the field when you press and drags that region with
  the pointer, so the shape travels without being rebuilt.

Brushes read values from shifted places rather than adding to them, so they
cannot invent detail that was not there or grow a rough crust as strokes pile
up. The *mask* is a second field of protection, one value a voxel, that scales
how much a brush changes each place.

## From the field to the screen

The field is turned into triangles brick by brick: wherever the distance
changes sign between neighbouring voxels, the surface is placed between them.
Only the bricks a stroke touched are remeshed, on every core of the processor,
and their triangles go to the graphics card, which draws them with lighting
and shading. That is why a stroke on a large model still draws at once.

## Paint lives in the voxels too

Paint is stored on the voxels at the surface, layer by layer, each layer with
its own blend and opacity. A glaze, a wash and a contrast paint are films:
what is under them is seen through them, as light through paint, so a glaze
tints every layer under it and a contrast over a light undercoat is its own
colour.

What a paint knows of the shape is a ball rolled over it. A film lies thick
where a ball the size of *Pooling reach* (a radius, in millimetres, in FILM
on Paint's Layers tab) cannot
reach, the deeper the darker, and thin where the surface is convex at the
ball's size: so a fold narrower than the ball fills, a fine line deeper
than it is wide goes as dark as a broad fold, a crest as round as the ball
or sharper is pale, and a flat between fine lines stays a flat. *Pooling*
is how fast the depth turns into tone. A drybrush is a ball half the
brush's size: it catches what is convex at that size where the ball can
reach, so a small brush catches the fine edges and a large one the crests
of broad forms as well, thin ones too, and *Catches* is how convex the
surface must be to take paint. A sponge is the same ball pressed on: what
it cannot reach is spared by as much as *Into recesses* says the foam does
not give, so a large sponge keeps out of crevices a small one gets into.
The ball is worked out where it is first read and kept, and worked out
again near a stroke that changed the shape when it ends. It is worked out
beside the window: on entering Paint for the whole body, and as it is
asked. Until it is, a film lies flat and fills its folds as the ball
arrives (one drawn already stays as it is when *Pooling* or *Pooling reach*
is moved, until its turn comes), and a drybrush or a sponge stroke is laid a moment late, as it
would have been at once; the status line says *reading the shape*
meanwhile. An undo, a save or anything else done while a stroke waits lays
it first. A model opened, or turned by a quarter, waits for the ball under
its films before it is drawn, for about a second at the most and not in the
browser, so that they are right when it is first seen; what is left of a
large one follows.

With a drybrush or a sponge in hand, no other tool over it, Shift not held
and no button down, the part of the
surface under the ring is tinted by what one dab there would leave: the
brush's falloff, the paint's opacity and what the ball catches, so the tint
fades to nothing at the ring as a dab does. Where a sponge's specks will
fall is drawn afresh each stroke, so what is shown is what they leave on
average.

A fill runs over the surface as it is drawn. It reaches what is joined to
where it was poured by drawn surface, and stops where its lines say. Where
the drawn surface is broken by more than a voxel or so it stops at the
break, even where the material looks joined: a sheet thinner than a voxel
is drawn with holes in it, and a fill poured on one side of a wide hole
does not reach the patches beyond it;
two shapes set down near each other and joined softly have a gap between
them that is drawn as nothing, and a fill does not cross it. A fill stops
where the mask is half or more, and lays lighter as the mask rises toward
it. A fill begun where the mask is half or more lays nothing, and the
status line says so. Dragged, a fill fills each place it is taken to once.

Because paint belongs to the material, it moves when the surface is moved and
is cut when the model is cut.

What each kind of paint does, how a varnish goes on, and what flattening the
layers keeps are in [Paints](help:paints).

## How the viewport is lit

The model is lit by a few lights, which follow the camera, and by a dim light
from all round. Every surface is lit the same way, by how rough it is and
whether it is a metal. A varnish is a clear coat as rough as its finish: matte
spreads the light into a wide, dim sheen, gloss gathers it into a small,
bright highlight and shows a little of the surroundings. A metallic paint is a
fairly rough metal, its colour all in what it reflects, with a fine sparkle
from its flakes that stays on the model as it turns: each flake catches the
lamps and reflects the sky and the ground at its own angle, so it sparkles
under the Sky preset too. A metallic marked
*Chrome* in the paint designer is nearly a mirror, and shows a sky, a horizon
and a ground. A glaze, a wash or a contrast over a metal is seen through: the
metal still shines and sparkles under it, tinted by it, and a varnish over a
metal keeps it metal, as rough as the varnish. A layer is made metal or
chrome by hand with *Metal* and *Chrome* in LAYERS. On a Varnish layer they
are unticked and greyed, a varnish's finish being its own; the layer given
another blend again, while nothing is on it, is as metal as it was. A decal's metal layer made plain
there loses ", metallic" or ", chrome" from its name. *Sparkle*, in FILM on
Paint's Layers tab, sets how big the flakes are, one size for every metallic; flakes
too small for the screen's pixels at the distance you are looking from fade
out into a smooth metal, so a fine sparkle is seen close in. Where any of these is feathered
into other paint, its shine fades out as its colour does. The bare clay is a warm grey that is a little cool where the
main light does not reach, as it has always been drawn.

## Getting it out

- **Exporting** meshes the whole field at full detail, then can thin the mesh
  for a smaller file while keeping the shape within a fraction of a voxel.
- **3MF** carries the colours a slicer can use. **OBJ with a picture** and
  **GLB** lay the mesh flat (*unwrapping*) and bake the paint into a texture,
  and GLB adds the recesses' shade, the varnish's shine and a map of the fine
  detail, so a thinned mesh is lit as the full one is.
- **Parting** cuts a body in two with a peg on one side and a socket in the
  other, sized by the clearance your printer needs.

## Undo and files

Before a stroke changes a brick, a copy of the brick as it was is kept, packed
small, so undoing puts back exactly the bricks a stroke touched. A hidden
body that an undo changes is shown with it. A `.hani` file
holds the bricks, the mask, the paint and its layers, and the reference
pictures. It does not hold the undo history, which ends with the session.

## In a browser

The same program also builds for the web and runs on WebGPU, on one core.
There a browser has no folders to write in, so the settings, your brushes
and your racks are kept inside the browser, and so is a sculpt you **Save**:
*Sculpts in this browser* lists those, and *Save to computer* and every export
download a file. **Open** and **Import** take a file from the computer as on the
desktop.
