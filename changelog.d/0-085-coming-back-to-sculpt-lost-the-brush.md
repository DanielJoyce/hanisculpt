### Fixed: coming back to Sculpt lost the brush you had

Back from Paint, Sculpt took up the last brush of the palette you had
left it with, or Draw, and not the brush in hand: whatever you had
changed of it was gone, and a stamp with another picture picked came
back as Draw with Stamp off. And left with the mask up, putting the mask
down after a visit to Paint left the paint brush in hand, so a drag laid
paint. Now each workspace finds the brush you left it with, whole, under
the tool you left it with: its size, strength, falloff, everything you
changed, Stamp, the picture, the part in hand, and the brush it was taken
up as, so it still says *changed* and *Save* and *Revert* do what they
did. Sculpt, Transform and Print share one brush; Paint has its own. The
lead, size from pressure and falloff are now each brush's own rather than
one setting for all. A stroke still under way when you switch ends there.
Changing the working size, or importing a mesh, resizes the brush kept for
the other workspace as it does the one in hand. A part in hand, in
Transform or in Sculpt, no longer changes the brush under it: put away,
the brush comes back as it was, where before a stamp came back as Draw
with Stamp off. Paint's first brush is the Sculpt brush made the paint
brush, its size and falloff, as before. Kept for the session, not when
the application closes.
