### Changed: Shift in Paint blends the paint, and never touches the shape

A stroke with Shift held in Paint, or with a pen's Smooth button,
smoothed the shape of the model under the paint. It now blends the paint
of the active layer together, so an edge between two colours goes soft,
and leaves the shape as it was, whichever touch is picked and whatever was left
on in Sculpt. It is also a touch of its own, *Smooth*, with its own
strength and falloff, so it can be used without a keyboard. What the mask
protects is neither changed nor mixed in, the mirrors and the pattern are
honoured, and a stroke is one step to undo. In Sculpt, Shift smooths the
shape as before, with the paint brush too.
