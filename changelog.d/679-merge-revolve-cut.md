### Changed: a merge, a cut and a revolve no longer hold the window still

On a large model each held the picture still for up to half a second. They are
worked out while you go on now, with how far they are and a *Stop* on the status
line. If you change a body before a merge or a cut is done, it is given up and
the status line says so. A revolve is not: its body is added beside whatever you
did meanwhile.
