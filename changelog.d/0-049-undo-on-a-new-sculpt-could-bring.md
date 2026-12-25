### Fixed: Undo on a new sculpt could bring back the last one's mask, and the mask Amount compounded

Starting a new sculpt, opening one (from a file, the recent list, the autosave
or the browser's shelf) or importing a mesh while a mask Amount, Soft join or
Radial copies change was still in progress now ends that change on the sculpt
being left; before, Undo on the new sculpt could lay the old one's mask on it.
Dragging the mask Amount in the side bar is one step of undo again and filters
by what the slider reads; before, it made a step every frame, and each step
filtered what the last had left. The Up and Down keys or Ctrl and the wheel on
the mask Amount, a Soft join or Radial copies make one step of undo, when
something else is done, a button of the SpaceMouse included: its Undo takes
back the change in hand, as Ctrl+Z does. A SpaceMouse setting that cannot be saved says so on the status
line. The Close of Help, About, the shortcuts and the browser's shelf says
"Back to where you were".
