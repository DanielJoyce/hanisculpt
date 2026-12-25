### Fixed: a crash or a full disk in the middle of a write could leave a file empty or half written

Every file the application writes over, a saved sculpt, the autosave, an
export over a file you chose, the library, a decal's slots, the filament
palette, the recent list and the downloaded update, is now written beside
it and put in its place only when it is whole and on the disk. A write that
fails leaves the file you had as it was and nothing beside it. Saving over
a file that is a link writes the file it points to and leaves the link a
link, and on Linux and macOS a file keeps its read and write permissions. A
file you marked read-only is not written over, and a save or an export
needs a folder it can write in, since the new file is made there first:
the status line says which folder refused. What a crash left half written
in the application's own folders is cleared away at a start an hour or
more later. A save of a very large sculpt waits longer for the disk than
it did (up to a third of a second at 350 MB).
