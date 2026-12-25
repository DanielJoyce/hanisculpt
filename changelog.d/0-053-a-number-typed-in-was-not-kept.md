### Fixed: a number typed in was not kept, and a quick quit lost settings

A value typed into a number and entered now does what letting go of its slider
does. Pooling, Pooling reach, Sparkle and the SpaceMouse's numbers typed in are
kept for the next start, and a mask Amount, a Soft join or Radial copies typed
in is one step of undo. Closing the window, or restarting for an update, now
first keeps the lights changed in the last half second, the side bar's width
while its edge is still being dragged, and a slider still held. A value changed
by the Up and Down keys or by Ctrl and the wheel over a number is kept as soon as
you do something else, and at the close; before, it was not kept at all. A
key such as Shift or Caps Lock alone, an accent key, the SpaceMouse moving,
the pen hovering, the pointer over the turn picture or a download arriving is
not something done,
and does not split a slider's drag in two.
Opening or leaving the workbench, closing the window from it
included, first ends a mask Amount, Soft join or Radial copies change still in
progress on the side being left, so it is never a step of undo on the other.
