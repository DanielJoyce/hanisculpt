### Changed: each tool keeps its own size and falloff

Each sculpt brush, Move, the mask, each paint tool, a row of stamps and a
cable now keep their own size and falloff, as they kept their own
strength: setting Draw large no longer makes Smooth large, and a falloff
chosen with the mask in hand no longer takes the brush's Round shape
away. A tool not yet used this run starts at the size and falloff in hand
when it is first picked, from whatever workspace: the paint brush first
taken up in Sculpt starts at Sculpt's, not Paint's. A brush given another
family's actions (the Clay brush with Draw's, say) takes that family's
size, falloff and strength, and leaves every tool's as they were left.
Shift smooths at the size of the tool in hand
(the Smooth brush's own where that tool has none, as a Fill or a single
stamp has not) with the Smooth brush's own falloff and strength, in
Paint too; with the
mask in hand it blurs the mask at the mask's own. *Scale with model*
scales every tool's size. A brush of the palette sets only the tool it
becomes. None of it is kept when the application closes.
