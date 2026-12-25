### Fixed: a map a little over a voxel high could leave no body in Transform

A displacement map released in Transform is a body of its own, and one
that nowhere raises the surface by a voxel leaves none (though over a
surface already shaped with a brush, one under a voxel can still leave a
thin body). A map whose top rose just over a voxel, between two rows of voxels, could be read as
under a voxel and leave nothing, where the drag had shown it. It is now
read where its surface is as well, and leaves its body. At the opening
ball's voxel size that is a relief about a quarter of a millimetre high.
