### Fixed: a decal's colour could come in a few levels off

A picture of a few flat colours is read as slots, one a colour, and now
and then a slot was given a colour from the soft edge beside a flat colour
and not the flat colour itself: a green of `#00FF00` read as `#09FF09`, a
red of `#C81E20` as `#C82022`. The swatch showed that colour and the decal
was laid in it. A slot is now one of the file's flat colours exactly, not
a colour of the soft edge beside it.
Seven of 14,400 test pictures of up to eight bands were read that way
before, and none of 248,000 after.
