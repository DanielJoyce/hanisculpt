### Changed: a Move over a masked model and a big mask brush are quicker

Dragging a large Move over a model that is part masked took up to a third of
a second at each step on a finely detailed model. It now takes under a tenth,
and the whole drag about a quarter of the time. A Move over paint gains too,
and so does a large mask brush: a stamp of 10 mm takes about a sixth of the
time to mask or unmask, and a third to blur. What they make is the same,
but for a mask stroke whose key changed partway through, which is next.
