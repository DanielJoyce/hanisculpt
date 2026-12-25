### Changed: a copy of a large body is made at once

Duplicating a body, or anything else that begins from a copy of one, no
longer copies all its voxels first. The copy shares them with the body it
came from, and each part gets voxels of its own when one of the two is
changed there. On an unpainted body of 577 MB the copying took a quarter of a
second and now takes 5 ms; its mesh takes as long as before.
