### Older files: a project saved by an older build no longer opens

The project file has a new version, and this build reads that one alone.
A `.hani` saved by an earlier build is refused, the status line says it
was made by an older build, and the file stays where it is. An autosave
from an earlier build is renamed `autosave-unreadable-1.hani` (the next
free number) in its folder at start-up, and the status line says it could
not be read and where it was kept, after the crash's line when the last
session ended in a crash. An autosave that is there and will not open is
kept the same way, and so is a link at its name, which is never written
through. One that cannot be renamed (every number to 99 taken, a folder
that cannot be written) is left as it is and never written over: the
autosave goes under the next free name instead (`autosave-2.hani` and
on), which the status line names and the next start offers in **File >
Recover**. In a
folder that cannot be written the status line says the autosave is off
(issue 535). Nothing is deleted.

A file damaged in one part is now refused whole: where an earlier build
opened the bodies of a file whose paint, layers, references, combine or
symmetry could not be read, and left that part out, this build opens none
of it. A symmetry setting kept on a folder in place of a body is refused
the same way, where an earlier build passed over it, and so is paint
placed further out than a model can reach, which an earlier build read
and then misplaced or stopped on. An autosave that
**File > Recover** refuses is renamed, or left and written beside, as
above at once, so that the next autosave cannot write over it.

Settings kept by earlier builds are no longer carried over either: the
printer's address in a file named `printer` (it is `printer.conf`), the
brushes in one `brushes.conf`, the folders and autosave of a BrokkrSculpt
build, the lighting file from before each preset kept a rig of its own, a
rack's varnishes kept as the index's white and grey paints, and a key put
on one of the shape buttons from before *Simple shapes*. None of those
files is changed or removed.
