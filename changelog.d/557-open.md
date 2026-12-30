### Changed: opening a painted or masked sculpt takes less memory

A file's paint was held twice while it was read, once as it stands in the file. It is
now read a piece at a time, so opening a sculpt painted all over takes less than half
the memory it did.
