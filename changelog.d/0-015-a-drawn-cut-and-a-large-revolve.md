### Changed: a drawn cut and a large Revolve are quicker

A cut along a curved or freehand line, or round a loop, and a Revolve of a
detailed line, compared every part of the model with every point of the
line. They now look only at the points near by. What they make is the same.
A freehand line full of small wiggles gains the most; one hatched back and
forth gains less and, where it is dense, still takes near half a second. A big
ring gains too, though it still takes a moment. A straight cut costs what it
did.

A curved cut that crosses a body and moves none of its surface now says that
it *found nothing to remove*, and leaves no step to undo.
