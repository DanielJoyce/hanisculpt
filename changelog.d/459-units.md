### Fixed: a typed percentage, and a number typed with another unit

"50%" typed into a field that shows a percentage set 100%, and a *Soft join* typed
in mm was taken for voxels: each sets what it says. A number typed with a unit that
is not the field's, "12 cm" in a field of mm, or with a decimal comma, is refused
and leaves the value as it was; it was read as 12, and "80,5" as 80.
