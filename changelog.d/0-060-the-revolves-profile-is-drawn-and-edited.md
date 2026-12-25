### Changed: the revolve's profile is drawn and edited as the cut's line is

With *Draw a profile* on (A REVOLVED PROFILE, Transform's Parts tab), the
bar over the view offers **Line**, **Polyline**, **Curve** and
**Freehand**, and **Edit**. With Edit on, which it is to begin with, the
line stays up to be pulled into shape by its points, the view may be
turned meanwhile, and **Revolve** (or Enter) spins it into a new body;
**Drop** (or Escape) puts it away. With Edit off, letting go spins it as
before. A Freehand line is smoothed to within 6 px of what was drawn. A
closed line, or a Freehand line let go near where it began, is spun as it
is, with no caps to the axis: a loop beside the axis makes a doughnut.
One that crosses the axis is refused. An open line kept more than 4 px
from the axis makes the same body as before; nearer than that it is
taken as on the axis, as below.
The axis is sticky: what is drawn within 4 px of it, either side, is
taken as on it, so a loop drawn down the axis has no hole down its
middle. A Freehand line begun or ended at the axis stays open, however
near its ends, so a ball's outline drawn from the axis and back makes a
ball. With Edit on, a refused line stays up to be mended. The shape and
Edit are kept.
