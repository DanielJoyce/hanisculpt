### Fixed: a mirrored stroke laid the pattern unmirrored

With a pattern chosen and a mirror or copies round an axis on, each copy
of a stroke laid the pattern as it lies at the copy's own place, so the
two sides of a model did not match. On a test ball with the X mirror, a
sculpted Weave was off its mirror image by as much as 1.47 voxels for a
short stroke clear of the plane, and 2.66 for one laid on it. Now no
pattern is off by more than 0.001 voxels clear of the plane, or 0.1 on
it. Each copy now lays the mirror image, or the
turned image, of the pattern under the stroke, whether the brush
sculpts, masks or paints.
