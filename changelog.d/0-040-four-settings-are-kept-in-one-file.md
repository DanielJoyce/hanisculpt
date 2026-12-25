### Changed: four settings are kept in one file, and start again at their defaults once

The number of worker threads, the interface's size, the width of the
panel on the right and the view's lens (the field of view, and
perspective or not) were kept in four files, `cores.conf`,
`interface.conf`, `dock.conf` and `view.conf`. They are now kept in one,
`settings.conf`, in the same folder. The four old files are not read, so
each of those settings is at its default the first time this build
starts; the old files can be deleted.

What else is different for them:

- The field of view is kept as it was set. An angle between two whole
  degrees came back rounded: 37.5 was 38 at the next start.
- The field of view is written when its number is let go or entered, at
  the next thing you do, or when the window closes, and no longer at
  every degree of a drag.
- The file is written beside itself and put in place when it is whole,
  as the application's other files are, so a crash in the middle of a
  write cannot leave it empty.
- A setting that could not be written says so on the status line in the
  same words whichever it was, *settings not kept*, with the reason, and
  is tried again at the next change and when the window closes. The
  words are taken off the status line when it is kept.
- A change to one setting changes that setting's line of the file and no
  other. A line this build does not read (a comment, a setting of a newer
  build) stays where it is, and so does a value beyond what this machine
  has: a thread count kept on a machine with more cores is used here as
  the most this one has, and is still in the file as it was written. A
  line added at the foot ends as the file's first line does, so a file
  with Windows line endings keeps them.
- A `settings.conf` from a newer version is not read and is never written
  over. The settings are at their defaults, a change holds until the
  window closes, and the status line says *settings not kept:
  settings.conf is from a newer version*. The version is the file's
  `format` line: the application writes it first, and it is read
  wherever it stands among the settings (the first, if there are
  several). One this build cannot place, a number after its own or
  something that is no whole number, is taken for a newer version's. A
  comment after the number changes nothing.
- A byte-order mark at the head of a file, which some editors put there,
  is read past: in `settings.conf`, and in every other file of
  `key = value` lines the application reads with the same reader. A
  write of `settings.conf` leaves the mark where it was.
- A `settings.conf` that cannot be read is not read in part and is never
  written over either: one that is not text (a single stray byte is
  enough), one you may not read, a folder of that name. The settings are
  at their defaults, a change holds until the window closes, and the
  status line says *settings not kept: settings.conf could not be read*,
  with the reason.
- A `settings.conf` with no `format` line at all is not read, and is
  replaced whole at the first change.
