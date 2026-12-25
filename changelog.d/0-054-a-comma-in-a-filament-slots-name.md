### Fixed: a comma in a filament slot's name broke the slot at the next start

A comma typed in a filament slot's name or material split the slot when it
was read back: "Bone, white" came back as the name "Bone", with its colour lost
and a material of hex digits. A comma, a line break, `=` and `#` in those
fields are now kept as spaces, the fields show what was kept once Enter is
pressed, and a field left with nothing in it is refused with a status line.
What is typed in a slot, its colour included, is kept only by Enter: a sync
from the printer or an export before it uses what was kept.
