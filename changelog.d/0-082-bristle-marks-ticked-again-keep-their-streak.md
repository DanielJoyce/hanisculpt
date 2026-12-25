### Fixed: bristle marks ticked again keep their streak

Unticking *bristle marks* under the Drybrush touch and ticking it again
set the streak to 0.5, whatever it had been. It now comes back at the
streak it had when the box was unticked. Taken to nothing by the Streaks
slider and ticked again, it comes back at the streak the box was last
unticked at, or at the Drybrush's own if it never was. The streak is kept
while the application runs, across a change of paint, of touch or of
workspace, and not in a file (issue 269).
