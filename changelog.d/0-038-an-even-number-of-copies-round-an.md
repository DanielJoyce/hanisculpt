### Fixed: an even number of copies round an axis, with both mirrors through it, laid every stroke twice

With symmetry set to an even number of copies round an axis and both
mirrors through that axis on (6 round Y with X and Z on, say), each place
round the axis was reached twice. A sculpting stroke went down twice
over, Move carried the surface further than the pointer, paint went on
heavier, the mask's Blur blurred twice, and each took twice the time.
Each place is now reached once (issue 287).

So a stroke there now does about half what it did with the same
settings: raise the strength if a brush was set lower to make up for it.
A displacement map can be dragged larger there, since the most a map may
be is shared among the places: with sixteen copies and all three mirrors
there are 64 places where there were 128, so a map is held at about 78
voxels across where it was 62 (62 as measured, 78 by arithmetic).
