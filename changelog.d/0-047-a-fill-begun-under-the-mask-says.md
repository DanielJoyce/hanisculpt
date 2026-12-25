### Changed: a Fill begun under the mask says so

A Fill stops where the mask is half or more, and lays lighter as the mask
rises toward it. A Fill begun where the mask is half or more lays nothing,
as before, and now the status line says the mask is why.

The mask's share is now worked out in one place for every brush and paint
tool, and a few results move by less than a millionth of a voxel: under an
inverted mask, every sculpt brush moves up to 9,668 voxels of a stroke by
at most 0.0000046 of a voxel, and Move 76 voxels by at most 0.00000048. The
loaded paint brush lays one voxel in a stroke one level of 255 differently.
