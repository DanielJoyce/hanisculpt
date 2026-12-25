### Changed: finer and coarser are quicker, and no longer hold the window

The *finer* and *coarser* buttons of RESOLUTION stopped the window until
every body was made again, which on a large painted model took seconds. *finer*
now takes about a tenth of that time there, and both work beside the window: look
round, change a brush or save while the status line says how far they are.
What they make is the same, and it still clears undo. A large model still
catches for a moment when they are done.

Change the model before they are done and what they were making is thrown
away, and the status line says *not resampled*. One such work runs at a time,
a *Smooth* of a whole body among them; a second is refused. One that
finishes while a card is open, *Split*'s for one, or while you are on the
workbench, waits until you are back at the model, and until then another is
still refused. While one runs or waits it takes more memory than it did, for
what it has made. In the browser it still holds the page.

*Smooth* of a whole body is now also thrown away if you change its mask or
its paint, or the working size, before it is done, and leaves in hand a paint
layer you chose meanwhile.
