### Fixed: crease shading a brick away from an edit was left as it was

With Creases on, a stamp pressed with mirrors near the edge of one of the
blocks the model is remeshed in could leave the crease shading of the
block next to it as it was before, and so could any edit that ended two
voxels short of that edge. Every edit now marks for the remesh as far
round it as the crease shading reads.
