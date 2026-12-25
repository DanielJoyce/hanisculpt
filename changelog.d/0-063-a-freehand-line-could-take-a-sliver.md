### Fixed: a Freehand line could take a sliver it had not shaded

The end of a Freehand line lagged the pointer by up to 2 px while it was
drawn and caught up when it was let go, which on a short line could turn
the side it takes enough for the cut to take a sliver past the shading.
The line now ends at the pointer while it is drawn.
