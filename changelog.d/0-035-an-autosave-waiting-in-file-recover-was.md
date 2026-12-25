### Fixed: an autosave waiting in File > Recover was written over by the next session

An earlier build offered the autosave a crashed session left in **File >
Recover**, and two minutes into the next session's work, if it was not
recovered, wrote the new work over it. It is now kept until you choose:
**File > Recover** opens it, and saving what was recovered deletes it, or
the new **File > Discard autosave** puts it away unopened, kept as
`autosave-discarded.hani` until the next is discarded. Until then the new
session saves aside under the next free name, and a save of other work
leaves it, so it is offered again at the next start. Several waiting are
offered the newest first. With nine waiting nothing more is saved aside,
and the status line says the autosave is off, until a Recover or a
Discard frees a name. A quit on which you let the work go takes its
autosave with it. A restart into an update on which you let unsaved
work go keeps its last autosave, and the next start offers it (issue
558).
