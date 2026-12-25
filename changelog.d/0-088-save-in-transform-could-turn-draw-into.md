### Fixed: Save in Transform could turn Draw into a ball

With a part in hand in Transform, *Save* was offered and wrote it over
Draw, or over whichever brush was taken up last, and that brush set down
balls from then on, in every session after. *Save* now never turns a
brush into another kind: a part taken up over a sculpting brush, a cable
over a brush that sets down shapes, or a sculpting brush where an insert
brush was taken up, greys *Save*, and *Save as new…* keeps it under a name
of its own, the part's own name suggested. *Revert* still takes back up
the brush it was taken up over. An insert brush changed and saved is
written over as before. A brush that came with the application and was already saved
over comes back with *Restore the one that came with it*, under the
palette.
