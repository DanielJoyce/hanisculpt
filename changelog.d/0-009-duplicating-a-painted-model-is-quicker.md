### Changed: duplicating a painted model is quicker

Duplicating a body copied all of its mask and paint, and on a large painted
model the window stopped for it. Now only the parts you change afterwards are
copied, when you change them, as was so already of the shape. Making the
duplicate's mesh takes as long as before, so on such a model the window still
stops, for about half the time.
