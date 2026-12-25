### Fixed: deforming a very thin body no longer stops the application

A *Taper* of a body with almost no thickness along the chosen axis could run
for many minutes. A body left with a single layer of voxels along the axis is
now refused by every deform, and the status line says so; along its other axes
it deforms as any body does. Tapering a thin plate is also several times quicker.
