### Fixed: in the browser, work could be lost without being asked about

- A sculpt opened from *Sculpts in this browser* that arrived while you were
  on the workbench opened in the test piece's place, and was gone when you
  left it. It now takes you back to the model first, and asks about unsaved
  work there.
- A sculpt counted as saved while the browser was still storing it. *New*,
  *Open* and *Import* now wait until it is stored. If the browser refuses it,
  they do not go ahead, and the sculpt is still there, marked unsaved.
- *Save* in the question about unsaved work went on even if the sculpt had
  changed while it was being stored. It now asks again.
- Deleting the stored copy of the sculpt you have open now marks it unsaved,
  as you press *Delete it*. If you are saving it under another name just then,
  it stays unsaved until that is stored.
- A sculpt stored under a name with a slash in it, such as `1/2`, was called
  `2` by the title and the next *Save*. It now keeps its whole name.
- Saving under a name another stored sculpt has wrote over that one. It now
  asks whether to replace it, or go back to the name. Saving the sculpt you
  opened there, or last saved there, does not ask.
