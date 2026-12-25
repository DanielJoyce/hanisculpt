### Changed: Part, in Transform; the ring leaves Sculpt, and Print cuts nothing

- **The ring has left Sculpt.** **C** in Sculpt now arms a carving cut:
  a line, a curve or a loop that takes material away, with Ctrl to mask.
  It never parts a body and never draws a ring.
- **Print opens with nothing in hand.** A left drag turns the view (with
  Shift, moves it) and never strokes, cuts or measures. Print's rail is
  Measure alone, which lights when pressed and goes out when put down.
- **Part** is a new tool on Transform's rail, between Place and Measure,
  taken up by its button or by **C** in Transform. It parts a body and
  takes nothing away: with **Ring**, the ring as it was (*Split in two*,
  *Part with pegs*, its handles, *See-through*, the bend, *Flat*); with
  **Line**, a straight line that parts the body in two with keys, which
  was Print's cut. Once it has parted, the gizmo comes back.
- **PART and PARTING KEY** are on Transform's Tool tab while Part is in
  hand. PARTING KEY is what PARTING KEYS was on Print's Export tab, with
  the fit test; the pegs' shape and size have left the bar over the view
  for it. The Export tab is FILES, WITH THE PAINT, FILAMENT. Sculpt has
  no CUT panel.
- Changing workspace with a ring proposed or a cut line half drawn now
  drops it, with nothing cut and nothing to undo. Putting Part down for
  another tool drops its ring, and so does a new or opened document.
- A drag of the cut or of Part does what was in hand when it began: a
  key that changes the tool before the release (W, C, M) no longer turns
  Part's line into a carve. Measure in Print keeps nothing in hand.
