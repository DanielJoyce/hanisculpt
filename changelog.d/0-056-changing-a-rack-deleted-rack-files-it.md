### Fixed: changing a rack deleted rack files it had not read

Any change to a rack wrote every rack and then deleted every rack file it had
not read itself: one another window had made since, one that did not read as a
rack, and one of two racks whose names come to one file name, such as `a/b`
and `a_b`. A change now writes the rack changed and nothing else, choosing a
rack writes only which one is in hand, and two such names are two files. A
rack file that does not read is left as it is, and is named in the log when
the application starts, and on the status line unless a recovered autosave or
a crash report is said there instead. A rack renamed to the name of another is
left as it was.

A brush kept again was taken out of its old file before its new one was
written, so a write that failed lost it; its new file is now written first. A
picture taken in for a decal took the place of another of the same name
without a word; it is now kept with a number after its name, and one that
could not be copied says so. Racks, brushes and pictures are each written
whole beside the old file and then put in its place, so that a crash leaves
the old file or the new one.
