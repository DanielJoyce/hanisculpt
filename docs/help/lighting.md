<!-- SPDX-License-Identifier: AGPL-3.0-only -->

# Lighting and materials

How the model is lit on screen, and what it looks made of where it is not
painted. None of this changes the model or its paint: it is how you look at
it, the same for every body, in every workspace.

**View > Lighting** opens the *LIGHTING* section, at the top of the dock's
Scene tab; the same menu entry shuts it. Its heading folds it like any
other. Everything in it is kept between sessions.

## The presets

One is always lit, and the lights shown are its lights. Change any number
and the preset stays lit, with the change in it: each preset remembers its
lights as you left them, through a restart.

- Pressing the lit preset again changes nothing.
- Pressing another shows that one's lights as you last left them, or as
  they came if you have never changed them. The lights you leave stay with
  the preset you leave.
- *Reset* puts the lit preset alone back as it came (see Reset below).

- **Studio** is the light the viewport has always had: a key from the upper
  left and a soft fill from the lower right, both with the camera, so the
  model looks the same however you turn it. The one to sculpt by.
- **Lightbox** is a light tent: a key high on the front left, a soft fill
  low on the right and a rim from behind, all fixed round the model. Turn
  the view and the highlights slide over the surface, which is what shows a
  gloss from a matte, and where a surface is smooth or lumpy.
- **Overhead** is one strong light from nearly straight above and a cool
  sky over a dark ground. The tops of forms are bright and the undersides
  in shade: the light a miniature is usually painted for, and the one to
  judge a zenithal or edge highlights by.
- **Sky** is no light at all, only the sky above and the ground below.
  Soft and even, with no highlights from a lamp; a gloss shows the horizon
  in it, and a metallic's flakes sparkle where the sky meets the ground.

## A light

Up to four. The numbered buttons pick which light's settings are shown;
*Add* puts in another, *Remove* takes the shown one out.

- **On** turns it off without losing where it was.
- **With the camera**: ticked, the light is fixed to your view, as if
  mounted on the camera, and turning round the model never moves its
  highlight on the screen. Unticked, it is fixed in place round the model,
  like a lamp on the desk: turn the view and you see the model from the
  lit side or the dark side, and the highlights move over it.
- **Round** is where it is round the model in degrees: 0 in front, 90 to
  the right, 180 behind, 270 to the left. For a light with the camera,
  "in front" is toward you; for a fixed one it is the side the camera
  starts on.
- **Up** is how high it is: 0 level, 90 straight above, -90 straight
  below.
- **Strength**: 1 is a full light.
- **Colour**: the swatch opens its red, green and blue; or type a hex
  colour.
- **Shape**, folded, has three more. *Wrap* lets the light reach past
  side-on, as a large soft light does. *Falloff* is how fast it fades
  toward side-on, higher fading sooner. *Highlight* is how much shine it
  puts on a surface: 0 lights the form and leaves no highlight, as a fill
  light should.

## The global light

The light from all round: the **Sky** colour lights what faces up, the
**Ground** colour what faces down, and half of each what faces sideways.
**Strength** sets how much of it there is. A gloss, a metal and chrome
reflect it, so a brighter sky makes them brighter.

## The unpainted material

What every body looks made of where it is bare. Paint covers it. It is
chosen in *UNPAINTED MATERIAL*, under LIGHTING on the Scene tab, whose
own *Reset* puts it back to clay.

- **Clay**: the warm grey the viewport has always had, a little cool in the
  shade. The default.
- **Polystyrene**: the plastic of a kit, smooth with a soft broad shine. A
  mid grey until you set another colour.
- **Green stuff**: mixed epoxy putty, blue-green, nearly matte and a little
  waxy. Its colour is its own.
- **Pewter**: a dull warm grey metal, fairly rough, so its form reads by
  what it reflects more than by shade. Its colour is its own.
- **Resin**: a printed or cast resin that lets a little light in, so its
  shadows are soft and its thin edges glow when lit from behind. Milky white
  until you set another colour; the three swatches under it are milky
  white, grey and a light tan, the usual resins.

Polystyrene and resin each keep their own colour.

A glaze, a wash or a contrast laid on bare surface is seen over the
material's colour, and a PLY, an OBJ or a GLB with the paint in it gives the
bare surface that colour. Change the material and both follow. A flattened or
merged layer keeps the colour it was put together over.

## Reset

Each panel has a *Reset* of its own, and neither touches the other's.

- LIGHTING's *Reset* puts the lit preset's lights back as they came: the
  lamps, the sky, the ground and the strength of the light from all round.
  The other presets keep their changes, and the material stays as it is.
- UNPAINTED MATERIAL's *Reset* puts back the clay, and polystyrene's and
  resin's colours to their own. The lights stay as they are.

## Where it is kept

In `lighting.conf`, in the settings folder (on Linux `~/.config/hanisculpt`).
A file that cannot be read is taken as the defaults. In a browser it is
kept in the browser itself, and is there when you open the page again.

The file keeps the lit preset by its name, and the lights of each preset
you have changed. A preset you have not changed, or have reset, is kept by
its name alone, so a later version that changes what it holds changes it
for you too. To have a preset you have changed follow the version again,
reset it: putting its numbers back by hand does not, in general, since the
numbers shown are rounded.

A file from a version before presets remembered their lights still reads:
one that named a preset gives that preset as it came, and one whose lights
were your own (no preset lit) gives Studio with those lights.

The paint's picture in the paint designer and on the rack is lit by its own
light, not by these.
