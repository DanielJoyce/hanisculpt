### Fixed: a small project file could ask for far more memory than it held

A project's paint and paint layers are now counted against the same limit
as its sculpt, 6 GiB, when it is opened, recovered from an autosave or
saved. A file that would need more is refused whole, and the status line
says what its paint or its layers come to in GB, against the limit, and that removing or merging paint layers brings it under. A
sculpt whose paint passes the limit while you work is not saved aside,
and the status line says so once, not at every try. Before, a file of
about a megabyte could take a quarter of a gigabyte to open.
