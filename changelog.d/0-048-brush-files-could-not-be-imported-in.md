### Fixed: brush files could not be imported in a browser, and a dot-named decal was written over

*Import brushes* works in the web version, and the fit test is saved there as
a download. A brush's map or a model for an insert brush that is too large is
refused before it is read in the web version too, as on the desktop. A
picture is refused by its header if it is over 8192 pixels a side or would
take over 256 MB once decoded, so a small file that claims to be a huge
picture no longer takes the memory it claims. A picture taken in for a decal
whose name begins with a dot is now kept beside one of the same name, as any
other is, where before it was written over it. A long file name, or one with
a line break in it, is shown shortened and clean on the status line, and a
long path keeps its file's name whole and shortens its folders.
