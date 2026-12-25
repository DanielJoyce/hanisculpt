### Fixed: a drag in Paint could change the model, and a sculpting brush's picture showed in Paint

In Paint, the STROKE section offered *Stamp*, with the picture picked for a
sculpting brush under it, and with Stamp on a drag pressed that picture into
the model and laid no paint, with every paint tool. Stamp is now in Sculpt
only: the paint brush never presses a stamp, and STROKE in Paint has *Lazy*
and *Size from pressure*.

A sculpting brush could also be left in hand in Paint: after leaving Paint
with the mask up and coming back, putting the mask down left the brush from
Sculpt in hand, and a drag sculpted. Paint now always has the paint brush in
hand when the mask and Measure are down. Holding Shift still smooths, as
with any brush.

The picture picked for a sculpting brush, to stamp or to lay across its
tip, is now Sculpt's own, and nothing done in Paint changes it. Coming back
from Paint, by whichever workspaces, the picture you picked is still in
hand, and still across the tip if it was; the tip used to come back off.
As before, the brush you come back to is not always the one you left with:
it can be an earlier one from the palette, and it comes back without the
other changes you had made to it (issue 296).
