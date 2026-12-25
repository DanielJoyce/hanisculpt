### Changed: you can go on working while a project is saved

*Save* and *Save as* held the window still until the file was on the disk,
however slow the disk. The file is now written in the background, and holds
the sculpt as it was when you pressed Save, whatever you do to it
meanwhile. The status line says *saving* until the file is safely down, then
*saved*, and the `*` in the title goes only then, and stays if you have
changed something since. Quitting, *New*, *Open*,
*Import* and a restart into an update wait for the save, and if it fails
they do not go ahead: your work is still there, the file you had is as it
was, and the status line says why. A sculpt that takes more than half the
memory ceiling is still saved with the window held, since the copy to write
from might not fit. In the browser nothing has changed.

The autosave is now read back and checked before it takes the place of the
one before, as a save always was.
