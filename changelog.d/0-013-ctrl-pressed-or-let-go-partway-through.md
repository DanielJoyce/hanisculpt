### Fixed: Ctrl pressed or let go partway through a mask stroke turned it

A stroke of the mask now masks or unmasks as Ctrl, Alt, the pen's Invert
button or its eraser end had it when the button went down, and keeps to it
until the button comes up, as a stroke of a sculpt brush does and as Shift
already did. Until now the rest of the stroke went the other way, and could
leave a hard step, from free to fully masked, where it turned. A mask stroke
pressed beside the model and dragged onto it is now a stroke of its own too.
Until now it was held back by what the stroke before it had given, and could
do nothing at all.
