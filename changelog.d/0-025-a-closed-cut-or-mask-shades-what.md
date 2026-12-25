### Fixed: a closed cut or mask shades what it will take

While a closed shape is drawn for the cut or the mask, the shading now
lies on the surface the cut or the mask will take, with Flip and Through
as they are. Before, it was the shape on the screen, which in a
perspective view is not what a cut straight along the view takes: near
the edge of the model, on a part that stands in front of another, and
with Through off, shading lay on surface that stayed. Nothing is shaded
where the loop circles empty space, nor on the far side of the model, nor,
for the cut, where the mask protects the surface. While the view turns,
pans or zooms under a closed shape, the shape is drawn without its
shading, which comes back a moment after the view rests.
