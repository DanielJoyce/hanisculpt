### Fixed: a lighting preset forgot what you changed

Moving any slider in LIGHTING unlit the preset, and pressing the preset
again put its lights back as they came, so the change was lost. Now a
preset stays lit while you change it, and each preset remembers its
lights as you left them, through a restart. Pressing the lit preset
does nothing to its lights; pressing another shows that one as you last
left it. LIGHTING's *Reset* puts the lit preset alone back as it came,
and leaves the other presets and the material as they are. Lights kept
from an earlier version that were your own, with no preset lit, now
come back as Studio's.
