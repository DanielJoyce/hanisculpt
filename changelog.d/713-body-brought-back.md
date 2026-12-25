### Fixed: a body deleted and at once brought back could be missing on screen

Undo pressed before the screen had caught up with a delete put the body back
in the list and could leave it out of the view until something redrew it.
