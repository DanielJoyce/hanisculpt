### Fixed: a straight cut that removes nothing is not an undo step

A straight cut made twice in the same place left a second step in undo that
undid nothing. The second cut now says that it found nothing to remove and
leaves undo as it was, as a drawn cut does.
