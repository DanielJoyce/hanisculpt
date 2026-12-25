### Fixed: a stroke interrupted before you let go could not be undone

A stroke now ends whole when something interrupts it before you let the
button go: another mouse button or the pen's barrel button, a number key,
another brush or tool, undo, Preferences or another card opened, or a new
sculpt. It stays on the model as it was drawn so far, and one undo takes
it back. That goes for the sculpt brushes, the mask, paint, the stamp, and
a smoothing with Shift. Until now the work of a stroke interrupted by
another button stayed on the model with no undo of its own, one
interrupted by a number key went on with the other brush, and one
interrupted by Preferences never ended.

A shape or a cable still being dragged out when any of these happens is
dropped, and its outline goes with it. Until now the outline could stay on
the screen, or the shape could be set down by the tool you changed to. A
line of the cut half drawn when a card opens is dropped too, and a second
button pressed while a ring of Part is drawn does nothing, as with a line.
Undo or redo with a shape or a cable in hand drops that and does nothing
more: until now undo took back the stroke before it as well.

Undo and redo by a button of the SpaceMouse or of the pen do what the keys
do while a body is being moved in Transform. Until now they left the move
out of the history, and the stroke before it could not be taken back.

A key held down is one press. Only **[** and **]**, undo and redo, and
Backspace go on while they are held. Until now a number key, for one, took
its brush up again at every repeat.
