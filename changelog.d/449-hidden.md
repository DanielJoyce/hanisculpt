### Fixed: undo stuck behind a cut of a body hidden meanwhile

A body hidden while a cut of it was worked out was cut all the same, and then
neither the cut nor anything before it could be undone. The cut is now left out,
and the status line says which body is hidden. A *Smooth* and a long cable are
no longer lost to a body being named, or hidden and shown again.
