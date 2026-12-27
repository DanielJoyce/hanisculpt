# Changelog

What changed in each HaniSculpt build, newest first. What the next rolling beta
has that no named release has is not here yet: it is in
[`changelog.d/`](changelog.d/), a file for each entry, and the notes of the
[beta release](https://github.com/DanielJoyce/hanisculpt/releases/tag/beta)
are put together from those files.

Every green `main` produces a build, so entries stay there until a release is
made. `scripts/changelog.py release 0.N.P YYYY-MM-DD` draws that line: it puts
them here under that heading, a change after which older files do not open
first and then the highest ticket, and removes their files. A summary of the
release is then written under the heading, before the first of them: it is the
text of that release's own page. The steps are in
[`docs/RELEASING.md`](docs/RELEASING.md).

Written for someone deciding whether to download, not for someone reading the
diff. A change nobody can notice does not belong here; a change that alters
what the application does to your model does, even when it is a fix.

This file starts on 2026-08-29, the day of the first public build. For anything
before it, see the
[commit history](https://github.com/DanielJoyce/hanisculpt/commits/main).

## Unreleased

An entry goes in a file of its own, `changelog.d/<ticket>.md`: a `### ` heading and its text.

## 0.2.0 (2026-12-26)

Much smaller project files, decals that follow symmetry, and a quicker *Move*. It has everything that was mended in 0.1.1.

**Older files: a project saved in 0.1.0 or 0.1.1 does not open here.** Before you take this version, open each sculpt you want to keep in the one you have and export it as a mesh. That keeps its shape, and not its layers of paint or its mask. Nothing is changed or deleted: 0.1.1 still opens the file, and [can be downloaded again](https://github.com/DanielJoyce/hanisculpt/releases/tag/v0.1.1).

**New**

- With symmetry on, decals and stamps are laid on every side, mirrored and radial.

**Better**

- A project takes from about a tenth to under a half of the space it did, and saves and opens in less time. The same memory holds more undo steps.
- *Move* with a large brush takes between a half and a seventh of the time.
- You are offered releases, and no longer every beta in between.

**Fixed**

- If a save holds up closing and you choose *Keep waiting*, the card no longer comes back when you ask for *New* or *Open*.

**Know before you start**

- Linux is where it is made and used. Windows and macOS pass the same tests, and have hardly been used by hand. Neither Microsoft nor Apple has signed it: Windows warns you, and macOS says it is damaged, which it is not. [What to do about each](https://github.com/DanielJoyce/hanisculpt#what-works-on-which-platform).

### Older files: a `.hani` saved by an earlier build does not open

A `.hani` saved by an earlier build will not open in this one: the message
says that an older build made it, and the file stays as it is. Three kinds of
file are meant:

- **Your sculpts.** To carry one over, export it as a mesh from the earlier
  build before you update. That keeps its shape, and not its layers, its mask
  or its bodies' names.
- **The copy an earlier build kept against a crash.** It is not offered by
  **File > Recover**. It is renamed `autosave-unreadable-1.hani` (the next free
  number) in its folder, and the status line says where. The earlier build
  opens it.
- **Models kept with *Add body*,** and any added from a HaniSculpt file. They
  have to be added again. Models added from an OBJ, an STL or a 3MF are not
  touched.

In a browser you cannot export first, since the page always loads the newest
build. A sculpt kept there is not lost: *Download* it from *Sculpts in this
browser*, and open it in an earlier build on the desktop, which can export it.

What it is for: a sculpt's file wrote every part of the surface out in full,
though most of what it wrote was empty space or solid. It is packed now, and
comes back exactly as it was. The sculpts measured take from about a tenth of
the space they did, for a plain one, to under a half, for one painted all
over, and save and open in less time. Undo keeps its steps packed the same way,
so the same memory holds more of them.

### Changed: an update is named by its version

The update on offer is called by its version and its build,
*0.2.0 (build 1252)*, and so is the beta on its download page.

### Fixed: a card you put away stays away

If a save holds up closing and you choose *Keep waiting*, asking for *New* or
*Open* no longer brings the card back. Asking to close again does.

### Changed: updates are releases

An installed copy is offered the next release, and no longer every beta in
between. A copy of the beta is offered the first release made after it, and not
one that is older; a newer beta is downloaded by hand. The link beside an offer
opens the newest release's page.

### Changed: Move is quicker with a large brush

Dragging the surface with a large *Move* brush takes between a half and a
seventh of the time it did, over a mask as well.

### Added: decals and stamps are mirrored

With symmetry on, the *Decal* touch draws and presses its picture on every
side, mirrors and radial copies alike. Across a mirror the picture is its own
mirror image, so lettering reads backwards there. One undo takes them all back.

## 0.1.1 (2026-12-25)

Mends for 0.1.0, most of them for working with *Perspective* off (the key **O**), where some tools did not do what the screen showed. Nothing new is in it. What comes next is in the beta.

**Older files:** projects saved in 0.1.0 open here, and what is saved here opens in 0.1.0.

**Fixed**

- With Perspective off, a decal or a stamp is laid as it is drawn while you drag it. It was tilted, and laid askew.
- With Perspective off, the airbrush sprays the size you set at any zoom, and the floor, reference pictures and the gizmo's rings are drawn whole.
- The brush's ring stays under the pointer when you switch Perspective or change the field of view.
- Gizmo rings that are seen edge on no longer take a press and do nothing.

**Know before you start**

- Linux is where it is made and used. Windows and macOS pass the same tests, and have hardly been used by hand. Neither Microsoft nor Apple has signed it: Windows warns you, and macOS says it is damaged, which it is not. [What to do about each](https://github.com/DanielJoyce/hanisculpt#what-works-on-which-platform).
- **This version is offered every beta that follows,** until releases have updates of their own. *Check for updates* in the Help menu turns that off.
- **The betas have a new project file:** they do not open a project saved here, and this version does not open one saved in them. Finish or export what you have before you take one.

### Fixed: decals with *Perspective* off

A decal or a stamp of the *Decal* touch went on flipped, skewed or squashed
to a line when *Perspective* was off in the View menu. It now goes on as it is
dragged, in either view.

### Fixed: gizmo rings that did nothing

A ring of the gizmo seen edge on, as from a face of the navigation cube, could be pressed and did not turn, and covered the handles behind it. It is not shown from there, and those handles can be reached.

### Fixed: the brush's ring after the view changes

Switching Perspective or changing the field of view leaves the brush's ring under the pointer. It stayed behind until the pointer moved.

### Fixed: the floor and reference pictures cut off with Perspective off

With Perspective off, parts of the floor, of a reference picture and of the gizmo's rings could be missing. They are drawn whole.

### Fixed: the airbrush with Perspective off

With Perspective off, the airbrush's spot is the size you set, at any zoom. It was drawn narrower or wider than the brush's ring as you zoomed.

## 0.1.0 (2026-12-25)

The first named release of HaniSculpt: a free, open-source sculpting and painting application for people who print what they make. It works in solid material, so a sculpt has no shell to tear, and a cut closes itself.

**Older files:** a project saved by an earlier beta may not open. It is refused and left as it is.

**New**

- Brush strokes, cables, cuts and masks drawn as a line, a polyline or a curve.
- Lights you can set, an orthographic view, and varnishes and metallics that look like what they are.
- Paint in layers from racks of hobby paints. It stays on its side of a thin wall, and a mask can too.

**Better**

- The Smooth brush brings a lump down whole, without needles or small loose pieces.
- The window no longer stands still while a project is saved, a model is made finer or coarser, or bodies are merged, cut or revolved. You can stop any of these but a save. Changing the model gives up all but a save and a revolve.
- Large models wait less: strokes, masks, moves, cuts, merges and undo.
- Each tool keeps its own size and falloff until you close the application.

**Fixed**

- Many ways to lose work: a crash in the middle of a write, a graphics card that stops, *Open* or *Import* over unsaved work.
- The macOS viewport tore models apart.

**Know before you start**

- Linux is where it is made and used. Windows and macOS pass the same tests, and have hardly been used by hand; a pen and a SpaceMouse are untried there. Neither Microsoft nor Apple has signed it: Windows warns you, and macOS says it is damaged, which it is not. [What to do about each](https://github.com/DanielJoyce/hanisculpt#what-works-on-which-platform).
- **This version is offered every beta that follows,** until releases have updates of their own. *Check for updates* in the Help menu turns that off.
- **The project file changes in the next version,** and the coming betas have that change: they will not open a project saved here. Finish or export what you have before you take one.

### Older files: a project saved by an older build no longer opens

The project file has a new version, and this build reads that one alone.
A `.hani` saved by an earlier build is refused, the status line says it
was made by an older build, and the file stays where it is. An autosave
from an earlier build is renamed `autosave-unreadable-1.hani` (the next
free number) in its folder at start-up, and the status line says it could
not be read and where it was kept, after the crash's line when the last
session ended in a crash. An autosave that is there and will not open is
kept the same way, and so is a link at its name, which is never written
through. One that cannot be renamed (every number to 99 taken, a folder
that cannot be written) is left as it is and never written over: the
autosave goes under the next free name instead (`autosave-2.hani` and
on), which the status line names and the next start offers in **File >
Recover**. In a
folder that cannot be written the status line says the autosave is off
(issue 535). Nothing is deleted.

A file damaged in one part is now refused whole: where an earlier build
opened the bodies of a file whose paint, layers, references, combine or
symmetry could not be read, and left that part out, this build opens none
of it. A symmetry setting kept on a folder in place of a body is refused
the same way, where an earlier build passed over it, and so is paint
placed further out than a model can reach, which an earlier build read
and then misplaced or stopped on. An autosave that
**File > Recover** refuses is renamed, or left and written beside, as
above at once, so that the next autosave cannot write over it.

Settings kept by earlier builds are no longer carried over either: the
printer's address in a file named `printer` (it is `printer.conf`), the
brushes in one `brushes.conf`, the folders and autosave of a BrokkrSculpt
build, the lighting file from before each preset kept a rig of its own, a
rack's varnishes kept as the index's white and grey paints, and a key put
on one of the shape buttons from before *Simple shapes*. None of those
files is changed or removed.

### Fixed: two autosaves that would not open are both kept, on Windows

On Windows, an autosave that could not be read and held just what an earlier one
did was left at its own name, and the autosave went to another. It is now kept
under a name of its own, as on Linux. Nothing was lost or written over before.

Where a folder has the name of the file a save writes first, the save goes on
under another name on Windows too. It used to say that the folder you save in
could not be written.

### Fixed: undo after a new working size put a model back at its old size

After a new working size was set, undoing something from before it, such as a
delete or a move, brought the model back at the size it had been, beside others
at the new one. Undo and redo now put everything back at the size the project
has. A model's symmetry planes also stay with it when the size changes, as does
what you have measured. A cut ring that was up goes away.

### Fixed: Move no longer wears bare specks into the paint

Many large drags of *Move* over one place left specks of bare clay in its paint.
What a drag brings to the surface now takes the paint beside it when the drag
ends, as it does under the other brushes. Where paint ends, it still ends where
you left it.

### Fixed: a disk that does not answer no longer keeps the window open

Closing while a save was being written waited for it without end if the disk or
network folder had stopped answering. After five seconds a card now names what
is not written, and you can keep waiting or close without it. An autosave held
up by such a disk froze the window as you closed it; it now closes after five
seconds. Pressing Save with such a disk no longer freezes the window either.

### Fixed: a mask on a thin part was drawn with bare spots

A mask on one side of a thin wall, a wing or an ear was drawn with bare spots
where the wall stood at an angle, and with spots of mask on the side you had
not touched, though the mask itself was whole. It is drawn now where it is, on
walls of two voxels and up. The edge of any mask is drawn a little softer.

### Fixed: work lost when the graphics card stopped

A graphics driver that was updated or that reset itself froze the window for
good, or ended HaniSculpt with your unsaved work. Your work is now saved aside
at once, and the window opens again as it was. Where that cannot be done,
HaniSculpt starts again and has the work under File > Recover.

### Changed: the window does not wait for a sleeping graphics card

When a cut or another long work was done, the window could stand still while a
graphics card that had gone to sleep in the meantime woke up. It no longer
waits for the card.

### Changed: making a model a little coarser is quicker

*coarser*, and a working size a little below the one in hand, take about a
quarter less time on a large model without paint. What they make is the same.

### Changed: the version is 0.1.0-beta

**Help > About**, a bug report and a crash report name the version being made,
`0.1.0-beta`, where every build said `0.0.1`. The build number beside it still
says which build it is, and is what an update goes by.

### Changed: a shorter hitch when much of a model changes at once

Merging, cutting and setting down a large shape hand the graphics card their
new surface in about half the time, and a change of resolution in about a
fifth, so the wait at the end of each is shorter. Brush strokes gain a little
too. The browser version is as it was.

### Changed: deleting or merging a small body no longer redraws the large one

On a detailed model, deleting a body, merging a small one into it, or undoing
a body you added held the window while every other body was drawn again. Only
what changed is drawn again now.

### Fixed: a body deleted and at once brought back could be missing on screen

Undo pressed before the screen had caught up with a delete put the body back
in the list and could leave it out of the view until something redrew it.

### Fixed: in the browser, one stored sculpt could be written over another

- A stored sculpt that was saved over or deleted while it was being opened
  opened as if it were the stored one, and the next *Save* wrote the older
  over the newer. It now opens marked unsaved, and *Save* asks first.
- With one stored sculpt open in two tabs, the later *Save* wrote over the
  earlier. It now asks first.
- *New* or *Open* pressed while a sculpt was being stored was dropped if its
  name turned out taken. It now waits for the answer, and goes ahead after
  *Replace*.

### Changed: *New* and *Open* say when they wait for a save

Pressed while a save is being written, they wait for it, and the status line
now says *waiting for* and the name.

### Fixed: work done while a save is written could take more memory than the ceiling allows

The room for the copy a save or the autosave is written from was asked for once,
as the write began. A finer working size, a body added or a coat of paint made
while it was written could take the two of them past the memory ceiling. Now
such a change stops the autosave, which begins again at the next pause, or waits
for your save to be down.

### Fixed: a failed save stays on the status line

An autosave that failed soon after it took the place of the words that said why
your own save had failed. They now stay until you do something else or a save
goes through.

### Fixed: the autosave comes back when its folder does

If the autosave's folder was gone, or could not be written any more, while the
application ran, the autosave went off until the next start and nothing said so.
The status line now says it once, and the autosave tries again every two minutes
or so.

### Fixed: on a slow disk, stopping the autosave no longer holds the window

A change to a large sculpt that stopped the autosave waited for the disk to take
what was being written. It goes on at once.

### Fixed: with a mirror on, both sides take the same paint

On a model that is the same on both sides, *Drybrush* and *Sponge* could
leave more paint on one side of a mirror than on the other, most of all near
its plane, and *Smooth* could differ by a shade where the two sides meet.
Every touch laid by the brush now leaves the same paint on both sides.

### Added: the mask's brush on one side of a thin part, or through it

With the mask's *Brush* in hand the bar has *Through*. On, as it was, a
stroke masks both sides of a wing, an ear or a cloak at once. Off, it masks
only the side the brush is on, so the other side can be sculpted while this
one stays put. Unmasking and softening the mask with the brush go by it too.

### Fixed: a body made coarser kept its inside in full, and did not hollow

- After *Resample* to a larger voxel, *Hollow* could leave lumps of solid
  standing inside the body, and more than 3 times coarser its wall came out
  much too thick. The lumps are gone; past 3 times the wall can still be up to
  a voxel thicker than asked.
- A plate extracted from a body made 1.5 to 2 times coarser was up to twice as
  thick as asked. It is as thick as asked up to twice, and closer to it past
  that.
- A body made coarser held its solid inside voxel by voxel. A ball 60 mm across
  made 1.11 times coarser now takes 105 MB less, and smoothing all of it takes
  a third to a half less time. The resample itself takes longer.
- The tools that work on the form of a body, and *Deform*, misread how deep the
  inside of such a body is and how far it reaches.
- With *Pooling* or *Pooling reach* set by you, a painted body that had just been
  deformed, resampled, turned, split or extracted was drawn for a moment with
  the usual pooling.

What is drawn of a body made coarser once is the same as before.

### Changed: a long smoothing or resample can be stopped

*Smooth* of a whole body, and making the voxels finer or coarser, now have a
*Stop* beside their progress on the status line. The model is left as it was.
If you change the model before one is done it is given up there and then, and
you can begin another at once: it used to run on to its end, and refuse the
next until then.

### Fixed: the window held still as a resample was put in place

On a large model the picture stood still for a third of a second when a finer or
coarser model took the old one's place. It no longer does, unless the model has
a folder whose bodies are combined.

### Changed: a merge, a cut and a revolve no longer hold the window still

On a large model each held the picture still for up to half a second. They are
worked out while you go on now, with how far they are and a *Stop* on the status
line. If you change a body before a merge or a cut is done, it is given up and
the status line says so. A revolve is not: its body is added beside whatever you
did meanwhile.

### Fixed: work that stopped was called a crash

If a smoothing or resample failed and HaniSculpt went on, the next start said
that the last session had crashed. It now says that a long work stopped.

### Fixed: a folder that combines was drawn at the wrong size

After *Finer* or *Coarser*, or a new working size, what a combining folder
shows was drawn at the size of the voxels before: twice, or half, as large as
the model. The same went for a shape set down that was not joined yet. Turning
the whole model could leave parts of where it stood in what the folder shows.
The model itself was right, and so was a file saved from it.

### Changed: setting a shape down on a large model is quicker

While a shape set down waits to be joined, the parts of the model it does not
touch are no longer made ready for the screen a second time. The same goes for
a folder that combines, when it is made, opened or changed. A model with a mask
or a varnish on it gains less.

### Fixed: a folder that combines was not drawn with Creases on

With *Creases* on, what a combining folder shows went from the screen, and so
did a model with a shape set down on it that was not joined yet. It is drawn
now, creases and all.

### Changed: a large model waits less when you mask or let go of the brush

On a large detailed model with a mask or paint, each move of a mask stroke or
of a masked *Move* counted the whole mask for the per cent on the mask card, and
each release looked through all of the mask and the paint. Both now look only at
what the stroke changed. With overhangs shown, the release is quicker as well,
but for a thin flat body.

### Changed: your work is saved aside while you go on working

The copy kept against a crash was given up at whatever you did while it was
being written, a move of the pointer over the model among them, and begun again
at your next pause. On a large model, whose copy takes a second or two, one who
paused only briefly could go a long time with none newer. It is now written
from the sculpt as it was when it began, beside whatever you do next, and
beginning it no longer makes a large model miss frames.

A sculpt that takes more than half the memory ceiling is the exception: there
is no room for a second copy of it, so what you do can still stop the saving
aside, which then begins again at your next pause.

### Fixed: paint no longer goes through a thin wall

A stamp of paint reached everything within the brush, so on an ear, a cloak
or a leaf it painted the far side as well. It now stays on the side it is
pressed on, with every touch that lays paint by the brush, *Smooth* and the
eraser among them, and the preview of a drybrush and a sponge shows the
same. Paint still goes round an edge, on to a rim and down into a groove as
before, whichever way a pen leans; it fades out just past the point where the
surface turns away from the brush. A wall about one voxel thick has its two
sides drawn from the same voxels, so it can show some of the paint behind, or
be only partly covered in front, and a thin sheet in sharp folds can still
take some paint on its back.

### Fixed: paint keeps up with small moves

Many small drags of *Move* could take the surface away from under its paint: a
drag of less than half a voxel moved the shape and left the colour where it was,
and pulling outward that way could leave bare clay. The paint now goes with the
shape, mostly to within a voxel, however many small drags it takes. Where a
part is squeezed together and pulled out again, fine detail in the paint is
still lost.

### Changed: Smooth brings a lump down whole

A lump taller than the brush could be cut thin by *Smooth*: its sides went, its
top stayed, and a needle or a blade was left standing, or a piece of it hung
loose in the air. Now what stands on the ground under the brush comes down to
that ground, its top with its sides, and a tall lump faster than a low one, so
rough ground goes even. The brush reaches half its radius past its edge to do
it, but only for what is joined to the ground inside it: a shelf over that
ground, an arm beside it and the gap under a plate are left alone, unless the
gap is only a few voxels wide. A shelf held up by a thin post right under the
stroke can still be worn away with the post. A loose piece in the air no wider
than the brush's radius goes with the ground.

The first pass over a narrow lump takes off less than it did. Under a strong
brush a lump 6 to 14 voxels high can be left two to five times as high by it as
before this change, and by the third pass there is little between them. A wall
about two thirds as thick as the brush's radius wears faster under a strong
brush than it did. Where a mask is partly on, *Smooth* moves somewhat more than
the mask's share.

It holds for the *Smooth* brush, for Shift and a pen's button, for a line laid
along a sketch, and for a brush of your own that only smooths. *Smooth* of the
whole body, and a brush that smooths and does something else as well, are as they
were. It takes more work than before, which a very wide brush may show.

### Changed: updates are signed with this project's own keys

HaniSculpt installs an update only when it is signed, and until now it trusted
keys that were not this project's, so no copy could ever be offered one. It
trusts this project's keys now, of a kind that a quantum computer is not
expected to break.

A copy from before this change does not know the new keys and will never be
offered an update. On Linux, download HaniSculpt once more, by hand. The Windows
and macOS packages were not rebuilt with this change, and those there now are
such copies: they have to be downloaded again once newer ones are published.

### Fixed: a straight cut that removes nothing is not an undo step

A straight cut made twice in the same place left a second step in undo that
undid nothing. The second cut now says that it found nothing to remove and
leaves undo as it was, as a drawn cut does.

### Changed: large brushes redraw less

A stroke redraws the parts of a model it changed, not all that the brush
reaches. A wide Draw or Smooth on a detailed model is a little quicker for it.

### Fixed: the only paint layer lost its lock and its name

On a body with one layer of paint, locking the layer, undoing and redoing
left it unlocked. Saving and opening lost its lock too, and any name you had
given it.

### Fixed: in the browser, work could be lost without being asked about

- A sculpt opened from *Sculpts in this browser* that arrived while you were
  on the workbench opened in the test piece's place, and was gone when you
  left it. It now takes you back to the model first, and asks about unsaved
  work there.
- A sculpt counted as saved while the browser was still storing it. *New*,
  *Open* and *Import* now wait until it is stored. If the browser refuses it,
  they do not go ahead, and the sculpt is still there, marked unsaved.
- *Save* in the question about unsaved work went on even if the sculpt had
  changed while it was being stored. It now asks again.
- Deleting the stored copy of the sculpt you have open now marks it unsaved,
  as you press *Delete it*. If you are saving it under another name just then,
  it stays unsaved until that is stored.
- A sculpt stored under a name with a slash in it, such as `1/2`, was called
  `2` by the title and the next *Save*. It now keeps its whole name.
- Saving under a name another stored sculpt has wrote over that one. It now
  asks whether to replace it, or go back to the name. Saving the sculpt you
  opened there, or last saved there, does not ask.

### Fixed: deforming a very thin body no longer stops the application

A *Taper* of a body with almost no thickness along the chosen axis could run
for many minutes. A body left with a single layer of voxels along the axis is
now refused by every deform, and the status line says so; along its other axes
it deforms as any body does. Tapering a thin plate is also several times quicker.

### Fixed: a hard twist could leave pieces out of a wide thin body

A *Twist* of half a turn or more along a short side of a plate, a blade or a
long bar could leave holes and missing pieces in it. All of the body is there
now. A twist is also quicker, by a third to a half on a large model.

### Fixed: the same Fill could give two slightly different paints

A Fill of a sculpted surface could take a few spots just under or over the
surface one time and not the next. It now takes the same area every time.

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

### Changed: duplicating a painted model is quicker

Duplicating a body copied all of its mask and paint, and on a large painted
model the window stopped for it. Now only the parts you change afterwards are
copied, when you change them, as was so already of the shape. Making the
duplicate's mesh takes as long as before, so on such a model the window still
stops, for about half the time.

### Changed: turning, scaling and bending a model are quicker

Turning a model is quicker, and so are scaling, twisting, bending and tapering
one. A model with paint or a mask gains the most: a large painted one scales in
about a quarter of the time, and turns in about two thirds of it. A quarter turn
is quicker only for such a model. What they make is the same.

### Changed: letting go of a turned or stretched model holds the window less

After a turn, an uneven scale, a twist, a bend or an inflate the distances round
the surface are put right again, and on a large model that held the window for up
to two seconds. It now takes about a tenth of a second there. The rest of
letting go takes as long as it did, but for an inflate, where it is quicker too:
1.8 seconds in place of 2.8 on such a model. What comes out is the same.

### Changed: a Move over a masked model and a big mask brush are quicker

Dragging a large Move over a model that is part masked took up to a third of
a second at each step on a finely detailed model. It now takes under a tenth,
and the whole drag about a quarter of the time. A Move over paint gains too,
and so does a large mask brush: a stamp of 10 mm takes about a sixth of the
time to mask or unmask, and a third to blur. What they make is the same,
but for a mask stroke whose key changed partway through, which is next.

### Fixed: Ctrl pressed or let go partway through a mask stroke turned it

A stroke of the mask now masks or unmasks as Ctrl, Alt, the pen's Invert
button or its eraser end had it when the button went down, and keeps to it
until the button comes up, as a stroke of a sculpt brush does and as Shift
already did. Until now the rest of the stroke went the other way, and could
leave a hard step, from free to fully masked, where it turned. A mask stroke
pressed beside the model and dragged onto it is now a stroke of its own too.
Until now it was held back by what the stroke before it had given, and could
do nothing at all.

### Changed: merging a painted body, and sculpting on one, are quicker

Merging a large painted body into another held the window for seconds. It now
takes about a ninth of that. A Draw or a Smooth over paint costs about two
thirds of what it did. What they leave is the same.

### Changed: a drawn cut and a large Revolve are quicker

A cut along a curved or freehand line, or round a loop, and a Revolve of a
detailed line, compared every part of the model with every point of the
line. They now look only at the points near by. What they make is the same.
A freehand line full of small wiggles gains the most; one hatched back and
forth gains less and, where it is dense, still takes near half a second. A big
ring gains too, though it still takes a moment. A straight cut costs what it
did.

A curved cut that crosses a body and moves none of its surface now says that
it *found nothing to remove*, and leaves no step to undo.

### Changed: a large displacement map keeps up with the pointer

*Stud*, *Horn*, *Shingle* and the maps you take in lagged a quarter of a
second and more behind the pointer when dragged out large, and more with
mirrors or copies round an axis. At its largest a map now takes a sixth
of the time a move or less, and a third or less with mirrors or copies.
The copy of the model it made, up to 256 MB and kept until HaniSculpt was
closed, is no longer made.

On a small part, or on thin or uneven ground, a map about as wide as what
it was set on could be set down with square pieces of it missing. It no
longer is. Elsewhere what is set down is the same as before.

### Fixed: a displacement map over the edge of a model is whole

Set down where the model ends under it, a map was draped down a cliff that
is not there: part of its shape stood by itself further down, and the side of
the model was left marked, or hollow close under it. *Stud*, *Horn*, *Shingle*
and maps of your own now stand out past the edge in one piece, as if the
surface went on level.

### Fixed: a displacement map that leans past its square is solid there

A map of your own whose shape leans out past the edge of its square, and is
more than a few voxels thick there, was set down with a hollow in it. It is
solid through now, and where the model ends short of the map no thin sheet
is left beside it. *Stud*, *Horn* and *Shingle* do not lean that far, and
are as they were.

### Changed: a stroke along a sketched line is laid as you watch

A long line stroked with Apply held the window until the whole of it was
laid. It is now laid over the frames that follow, drawn as it goes, with
*laying the stroke* on the status line, and is still one step to undo. A
Smooth laid along a line now smooths as one drawn by hand does.

A fast flick of a stamp that is still being laid no longer lands all at once
because Shift, Ctrl or Alt is held or a finger moves.

### Changed: you can go on working while a project is saved

*Save* and *Save as* held the window still until the file was on the disk,
however slow the disk. The file is now written in the background, and holds
the sculpt as it was when you pressed Save, whatever you do to it
meanwhile. The status line says *saving* until the file is safely down, then
*saved*, and the `*` in the title goes only then, and stays if you have
changed something since. Quitting, *New*, *Open*,
*Import* and a restart into an update wait for the save, and if it fails
they do not go ahead: your work is still there, the file you had is as it
was, and the status line says why. A sculpt that takes more than half the
memory ceiling is still saved with the window held, since the copy to write
from might not fit. In the browser nothing has changed.

The autosave is now read back and checked before it takes the place of the
one before, as a save always was.

### Fixed: *Open* and *Import* could replace work without asking

They ask about unsaved work before the file chooser is up. What you did
while it was up, or while a model was being read, went when the file came
in, with no question. That is now asked about before anything is replaced,
and you are not asked twice about the same work. If you let your work go
and then choose no file, it is still marked as not saved.

### Fixed: an autosave that failed was tried again without a pause

On a full disk it began again as soon as it had failed, for as long as the
window was open, and said nothing. It is now tried again two minutes later
at the soonest, and the status line says once that it failed.

### Changed: a copy of a large body is made at once

Duplicating a body, or anything else that begins from a copy of one, no
longer copies all its voxels first. The copy shares them with the body it
came from, and each part gets voxels of its own when one of the two is
changed there. On an unpainted body of 577 MB the copying took a quarter of a
second and now takes 5 ms; its mesh takes as long as before.

### Changed: Shift in Paint blends the paint, and never touches the shape

A stroke with Shift held in Paint, or with a pen's Smooth button,
smoothed the shape of the model under the paint. It now blends the paint
of the active layer together, so an edge between two colours goes soft,
and leaves the shape as it was, whichever touch is picked and whatever was left
on in Sculpt. It is also a touch of its own, *Smooth*, with its own
strength and falloff, so it can be used without a keyboard. What the mask
protects is neither changed nor mixed in, the mirrors and the pattern are
honoured, and a stroke is one step to undo. In Sculpt, Shift smooths the
shape as before, with the paint brush too.

### Fixed: a closed cut or mask shades what it will take

While a closed shape is drawn for the cut or the mask, the shading now
lies on the surface the cut or the mask will take, with Flip and Through
as they are. Before, it was the shape on the screen, which in a
perspective view is not what a cut straight along the view takes: near
the edge of the model, on a part that stands in front of another, and
with Through off, shading lay on surface that stayed. Nothing is shaded
where the loop circles empty space, nor on the far side of the model, nor,
for the cut, where the mask protects the surface. While the view turns,
pans or zooms under a closed shape, the shape is drawn without its
shading, which comes back a moment after the view rests.

### Fixed: a stroke interrupted before you let go could not be undone

A stroke now ends whole when something interrupts it before you let the
button go: another mouse button or the pen's barrel button, a number key,
another brush or tool, undo, Preferences or another card opened, or a new
sculpt. It stays on the model as it was drawn so far, and one undo takes
it back. That goes for the sculpt brushes, the mask, paint, the stamp, and
a smoothing with Shift. Until now the work of a stroke interrupted by
another button stayed on the model with no undo of its own, one
interrupted by a number key went on with the other brush, and one
interrupted by Preferences never ended.

A shape or a cable still being dragged out when any of these happens is
dropped, and its outline goes with it. Until now the outline could stay on
the screen, or the shape could be set down by the tool you changed to. A
line of the cut half drawn when a card opens is dropped too, and a second
button pressed while a ring of Part is drawn does nothing, as with a line.
Undo or redo with a shape or a cable in hand drops that and does nothing
more: until now undo took back the stroke before it as well.

Undo and redo by a button of the SpaceMouse or of the pen do what the keys
do while a body is being moved in Transform. Until now they left the move
out of the history, and the stroke before it could not be taken back.

A key held down is one press. Only **[** and **]**, undo and redo, and
Backspace go on while they are held. Until now a number key, for one, took
its brush up again at every repeat.

### Fixed: Shift pressed or let go partway through a stroke changed it

A stroke now smooths, or does not, as Shift or a pen's Smooth button was
when the button went down, and keeps to it until the button comes up,
with every sculpt brush, Move, the mask and the paint brush, and so does
a line drawn on the Stroke strip or the mask's strip that is used as its
button comes up. Until now Shift pressed partway through a stroke of
Draw, of Move or of paint smoothed the rest of it, and with the mask in
hand blurred the rest of the stroke; let go partway through a smoothing,
the rest was laid by the brush in hand. A Smooth stroke changed a little
when Shift or the pen's Smooth button went down or came up between two
moves of the pointer. The ring, the bar
and the brush's name show what the stroke is doing until the button
comes up, and then what a press would do. In Transform's Place, where a
drag sets the part down whatever is held, Shift no longer shows Smooth.

### Fixed: a mirrored stroke laid the pattern unmirrored

With a pattern chosen and a mirror or copies round an axis on, each copy
of a stroke laid the pattern as it lies at the copy's own place, so the
two sides of a model did not match. On a test ball with the X mirror, a
sculpted Weave was off its mirror image by as much as 1.47 voxels for a
short stroke clear of the plane, and 2.66 for one laid on it. Now no
pattern is off by more than 0.001 voxels clear of the plane, or 0.1 on
it. Each copy now lays the mirror image, or the
turned image, of the pattern under the stroke, whether the brush
sculpts, masks or paints.

### Added: the memory ceiling, set in Preferences

What a sculpt may take, bodies and paint together, was a fixed 6 GB that
paint could pass without a word until Save refused it. It is now
*Memory ceiling* in Preferences, 6 GB to begin with (or what the machine
has, where that is less), from 1 GB up to what the machine has. A new
paint layer, a coat, a Fill or a decal that would take the sculpt past it
is refused at once, with the sculpt's size and the ceiling on the status
line, and nothing is changed or added to undo; a change that adds nothing
is never refused. A spongechop is asked a little early, by up to about a
quarter of what it adds. Past the ceiling no stroke is taken, of any brush,
until the sculpt is smaller or the ceiling raised; undo, deleting or
merging a layer and a layer's switches still work. A project or a library
model too big for the ceiling is refused with both numbers. Set the
ceiling under a sculpt already open and nothing is lost, and Save names
the Preference to raise: raised, the next Save goes through. In a browser
the ceiling is 4 GB and cannot be set.

### Fixed: a drybrush's tint was shown with the mask in hand

In Paint, with a Drybrush or a Sponge touch chosen, the surface under the
ring was tinted with what a dab would leave even while the mask or
Measure was in hand, where a press lays no paint, and in Transform and
Print after the paint brush's button was pressed there. The tint is now
shown only where a press would paint.

### Added: a cable laid along a drawn line, shown before it is added

With *Cable* or *Hung cable* in hand, the Stroke strip in Sculpt now
offers Line, Polyline, Curve and Freehand, and the cable
follows the line drawn instead of a single drag. While the line is up
the cable itself is drawn along it, at its own thickness and with its
ends, and it moves as a knot is dragged or the view turns. Apply adds
it as one step to undo, mirrored with the symmetry; Escape adds
nothing. A laid cable lies on the model under the line; a hung one
hangs with its sag from knot to knot of a Line or a Polyline, and
follows a Curve or Freehand through the air. A closed line makes a
loop. Before this, the strip was greyed with a cable in hand. A hung
cable dragged out with no line is drawn the same way, swept along its
hang, in place of the coarse shape it was drawn as before. With Shift
held no cable is drawn, and Apply smooths along the line instead.

### Fixed: a brush that smooths and inflates pulled back what it had just built

A brush of your own that mixes Smooth with another action (Inflate, Draw,
Pinch, Gather, Clay or Flatten), with build-up on, smoothed each stamp
toward a copy of the model taken before its last stamp, so part of what the
stroke built was taken away again: on a test ball the surface came out up
to 0.66 voxels from where it belonged. Such a brush now smooths toward the
model as it is.

### Changed: each tool keeps its own size and falloff

Each sculpt brush, Move, the mask, each paint tool, a row of stamps and a
cable now keep their own size and falloff, as they kept their own
strength: setting Draw large no longer makes Smooth large, and a falloff
chosen with the mask in hand no longer takes the brush's Round shape
away. A tool not yet used this run starts at the size and falloff in hand
when it is first picked, from whatever workspace: the paint brush first
taken up in Sculpt starts at Sculpt's, not Paint's. A brush given another
family's actions (the Clay brush with Draw's, say) takes that family's
size, falloff and strength, and leaves every tool's as they were left.
Shift smooths at the size of the tool in hand
(the Smooth brush's own where that tool has none, as a Fill or a single
stamp has not) with the Smooth brush's own falloff and strength, in
Paint too; with the
mask in hand it blurs the mask at the mask's own. *Scale with model*
scales every tool's size. A brush of the palette sets only the tool it
becomes. None of it is kept when the application closes.

### Fixed: Shift did not smooth with an insert, a cable or the stamp in hand

In Sculpt, Shift held, or a pen's button set to smooth, now smooths with
an insert brush, a cable or pipe, or the stamp in hand, as it does with
every other brush: with the Smooth brush's own falloff and strength, at
the size of the insert, the cable or the row of stamps in hand, and at
the Smooth brush's own size with a single stamp, whose size is its
picture's. Until now a Shift drag set the insert, the cable or the
stamp down, or did nothing, and smoothed nothing. A drag stays what it
began as: Shift pressed partway through does not turn an insert into a
smoothing, and Shift let go partway through a smoothing does not set the
insert down. While Shift is held the bar shows the Smooth brush's
controls; the Tool tab stays the insert's, as it stays Draw's with Draw in
hand. In Transform's Place, a drag sets the part down whatever is held, as
before.

An insert's or a cable's drag that a right or middle press takes over, or
that a change of workspace ends, now sets nothing down, and its preview
goes. Until now the preview stayed drawn and the press was kept for the
next drag. A Shift drag sets nothing down whatever an earlier drag left
behind, however that drag ended (a number key, a new sculpt or an opened
project, a card opened over it), and the preview it left goes.

### Fixed: an autosave waiting in File > Recover was written over by the next session

An earlier build offered the autosave a crashed session left in **File >
Recover**, and two minutes into the next session's work, if it was not
recovered, wrote the new work over it. It is now kept until you choose:
**File > Recover** opens it, and saving what was recovered deletes it, or
the new **File > Discard autosave** puts it away unopened, kept as
`autosave-discarded.hani` until the next is discarded. Until then the new
session saves aside under the next free name, and a save of other work
leaves it, so it is offered again at the next start. Several waiting are
offered the newest first. With nine waiting nothing more is saved aside,
and the status line says the autosave is off, until a Recover or a
Discard frees a name. A quit on which you let the work go takes its
autosave with it. A restart into an update on which you let unsaved
work go keeps its last autosave, and the next start offers it (issue
558).

### Fixed: "Rebuild view" was not heard while a tool was in hand

Pressing **Rebuild view** on the mesh pool's banner now shows "rebuilt the
view; the pool is packed again" in place of the tool's prompt, as any other
button's line is shown. Before, the line was written under the prompt and
not seen. The press also finishes a run of arrow-key or wheel steps on a
slider, keeping it or making it one undo, as any other button does.

### Fixed: a small project file could ask for far more memory than it held

A project's paint and paint layers are now counted against the same limit
as its sculpt, 6 GiB, when it is opened, recovered from an autosave or
saved. A file that would need more is refused whole, and the status line
says what its paint or its layers come to in GB, against the limit, and that removing or merging paint layers brings it under. A
sculpt whose paint passes the limit while you work is not saved aside,
and the status line says so once, not at every try. Before, a file of
about a megabyte could take a quarter of a gigabyte to open.

### Fixed: an even number of copies round an axis, with both mirrors through it, laid every stroke twice

With symmetry set to an even number of copies round an axis and both
mirrors through that axis on (6 round Y with X and Z on, say), each place
round the axis was reached twice. A sculpting stroke went down twice
over, Move carried the surface further than the pointer, paint went on
heavier, the mask's Blur blurred twice, and each took twice the time.
Each place is now reached once (issue 287).

So a stroke there now does about half what it did with the same
settings: raise the strength if a brush was set lower to make up for it.
A displacement map can be dragged larger there, since the most a map may
be is shared among the places: with sixteen copies and all three mirrors
there are 64 places where there were 128, so a map is held at about 78
voxels across where it was 62 (62 as measured, 78 by arithmetic).

### Fixed: a levelling brush with build-up off could reach where it should not under a tilting pen

With build-up off, a brush that only levels (Flatten, or Clay) lays a
stroke as one layer, which takes at each point the most any dab of the
stroke gives it. When the pen's tilt or pressure changed during the
stroke, a lighter dab with its plane tilted could level or cut places
that the firmer dabs before it had passed over, beyond where the stroke
should have reached. It now reaches only where it should (issue 438).

It costs some speed with a large brush: a stamp of such a stroke at a
radius of 48 voxels takes about 12 ms where it took 7.5 to 9.5 (measured
with `what_a_layer_costs`). At 24 voxels and under it is under 0.1 ms
more, and every other brush is as fast as before.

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

### Fixed: a control the tool in hand does not use is greyed

The bar over the view, the Space card and the Tool tab now grey every
control the tool in hand passes by, on all three alike, and keep its
value: the pattern, *Lazy*, *Size from pressure* and *Stamp* for Move;
*Lazy*, *Size from pressure* and *Stamp* for the mask; the falloff, the
pattern, *Size from pressure* and the mirror planes for the airbrush, a
decal and a Fill, and the size too for a Fill; the size, the strength,
the falloff and the pattern for a stamp set down once; the pattern for a
sketched mask. A greyed control takes no press, and its key or drag
does nothing. Each says why when the pointer rests on it. What is under
*Stamp* or *TIP* left on is greyed with it where it is greyed: Stamp's
*Height* and *One every* are no longer shown live under Measure. Move and the mask never press a stamp, whatever
*Stamp* was left at. With no pattern chosen, *Feature size* and *Depth*
are greyed.

### Fixed: the S and U drags and the brackets move only what the bar shows

Dragging with **U** held in Paint changes the opacity, which is what the
bar shows there, and no longer the sculpt strength out of sight. Each
drag and key now works only where the bar shows its number and it is
not greyed. Under Cut, Part, Measure, Look and the gizmo, and with a
sketched mask up, **S**, **[**, **]** and **U** do nothing, a press
with **S** or **U** held there does what the tool does, and Space opens
the card. One more place
takes the size: with a cable in hand on Transform's Place, **S**, **[**
and **]** set its thickness, which the Space card shows.

### Fixed: About names the adapter the window is drawn with

Help, About HaniSculpt named the graphics adapter by asking for one again,
the way the window had, so on a machine with two it could name the other.
It now names the one the window is drawn with, and opening it no longer
starts a second graphics instance.

### Fixed: crease shading a brick away from an edit was left as it was

With Creases on, a stamp pressed with mirrors near the edge of one of the
blocks the model is remeshed in could leave the crease shading of the
block next to it as it was before, and so could any edit that ended two
voxels short of that edge. Every edit now marks for the remesh as far
round it as the crease shading reads.

### Changed: a Fill begun under the mask says so

A Fill stops where the mask is half or more, and lays lighter as the mask
rises toward it. A Fill begun where the mask is half or more lays nothing,
as before, and now the status line says the mask is why.

The mask's share is now worked out in one place for every brush and paint
tool, and a few results move by less than a millionth of a voxel: under an
inverted mask, every sculpt brush moves up to 9,668 voxels of a stroke by
at most 0.0000046 of a voxel, and Move 76 voxels by at most 0.00000048. The
loaded paint brush lays one voxel in a stroke one level of 255 differently.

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

### Fixed: Undo on a new sculpt could bring back the last one's mask, and the mask Amount compounded

Starting a new sculpt, opening one (from a file, the recent list, the autosave
or the browser's shelf) or importing a mesh while a mask Amount, Soft join or
Radial copies change was still in progress now ends that change on the sculpt
being left; before, Undo on the new sculpt could lay the old one's mask on it.
Dragging the mask Amount in the side bar is one step of undo again and filters
by what the slider reads; before, it made a step every frame, and each step
filtered what the last had left. The Up and Down keys or Ctrl and the wheel on
the mask Amount, a Soft join or Radial copies make one step of undo, when
something else is done, a button of the SpaceMouse included: its Undo takes
back the change in hand, as Ctrl+Z does. A SpaceMouse setting that cannot be saved says so on the status
line. The Close of Help, About, the shortcuts and the browser's shelf says
"Back to where you were".

### Fixed: the soft edge of a varnish made a third finish

A stroke of gloss varnish feathered over matte left a band of satin along
its edge, and over a metal's finish read from a file, a band of metallic:
the finish was mixed as if it were a colour. Each point of a Varnish layer
now holds one of the finishes laid there: a touch over another finish takes
a point only where it lays more than is left of the one under. So a light
spray of one finish over a whole coat of another now changes nothing,
however long it is held, where on a slow frame it could make the third;
a finish that builds up under the airbrush is issue 509. A fill of a varnish ran
over every other finish as if it were alike; it now stops at a finish that
is not its own, however faint, short of the most *Runs over paint within*.

### Fixed: undoing a Move left the mask where the Move had carried it

Undo after a Move under a mask now puts the mask back with the shape, and
redo carries it again. Undoing a merge of two bodies now puts back the mask
of the body merged into.

### Fixed: Help's issue tracker opened nothing, and a decal could not be picked in a browser

*Help > Open the issue tracker* opens it in your browser and says its address,
a picture for a decal can be picked in the web version, and a picture over
64 MB is refused before it is read, wherever it is picked.

### Fixed: a number typed in was not kept, and a quick quit lost settings

A value typed into a number and entered now does what letting go of its slider
does. Pooling, Pooling reach, Sparkle and the SpaceMouse's numbers typed in are
kept for the next start, and a mask Amount, a Soft join or Radial copies typed
in is one step of undo. Closing the window, or restarting for an update, now
first keeps the lights changed in the last half second, the side bar's width
while its edge is still being dragged, and a slider still held. A value changed
by the Up and Down keys or by Ctrl and the wheel over a number is kept as soon as
you do something else, and at the close; before, it was not kept at all. A
key such as Shift or Caps Lock alone, an accent key, the SpaceMouse moving,
the pen hovering, the pointer over the turn picture or a download arriving is
not something done,
and does not split a slider's drag in two.
Opening or leaving the workbench, closing the window from it
included, first ends a mask Amount, Soft join or Radial copies change still in
progress on the side being left, so it is never a step of undo on the other.

### Fixed: a comma in a filament slot's name broke the slot at the next start

A comma typed in a filament slot's name or material split the slot when it
was read back: "Bone, white" came back as the name "Bone", with its colour lost
and a material of hex digits. A comma, a line break, `=` and `#` in those
fields are now kept as spaces, the fields show what was kept once Enter is
pressed, and a field left with nothing in it is refused with a status line.
What is typed in a slot, its colour included, is kept only by Enter: a sync
from the printer or an export before it uses what was kept.

### Fixed: with the workbench out, some commands acted on the test piece

While the workbench was out, some commands took its test piece for the
sculpt:

- On the desktop, Install the update and restart restarted without asking,
  and the sculpt's unsaved work was lost.
- On the desktop, Recover autosave put the recovered work in place of the
  test piece, not the sculpt.
- In the browser, saving from the shelf saved the test piece under the
  sculpt's name and marked the sculpt's own work saved, and saving to the
  computer did the same.
- In the browser, opening a kept sculpt from the shelf did not ask about the
  sculpt's unsaved work.

Each of these now puts the sculpt back on the view first, as Save does.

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

### Changed: a document painted by filament slot opens without the slots

Painting by filament slot went on 2026-11-25. For a while a document saved
before that opened with its colour paint and its layers, and without the
slot paint. In 0.1.0 it does not open: see *a project saved by an older
build no longer opens*.

### Added: the view's field of view, and an orthographic view

**Field of view**, in the **View** menu, sets how wide the view looks, from
10 to 90 degrees; it was always 45. The camera moves in or out to match, so
what you are looking at keeps its size and only how much the near looms over
the far changes. The angle is kept between sessions and is not part of a
project, so a file opens the same size whatever angle it is opened under.

**Perspective**, above it, turns the perspective off: the view is then
orthographic, everything drawn the same size however far away it is, and
what is at the centre of the view keeps its size. **O** does the same.
The tools take their sight lines and sizes from the view either way; what
tests drive in both is the cut and the mask by a line drawn across the
model, and a sight line landing on its pixel. A stroke under way when it
is switched is finished, and a line of the cut or of Part half drawn is
dropped. The choice is kept between sessions.

The ring cut's handles and a decal are now sized by how deep they are in
the view, as the gizmo always was, and not by how far they are from the
eye. Near a corner of a wide view they are a little smaller than before.

### Added: a brush stroke laid along a line

In Sculpt and Paint, with a brush in hand, the bar over the view offers
**Stroke**: **Drawn**, the brush as always, or **Line**, **Polyline** and
**Curve**. With a shape chosen, a press draws a line as the cut's is
drawn, and when it is finished the brush is laid along it: the same
stroke as dragging the brush along that line, at full pressure, as one
undo. Shift held then smooths, as one quick pass of the brush would, which
is a little different from a slow one. Ctrl, Alt or the pen's eraser
carves, or with the paint brush takes paint off.
Off the model nothing is stamped, and a closed line is stroked all the
way round. **Edit** keeps the line up to be moved by its points until
**Apply** (or Enter); it is off to begin with, and kept. Stroke is Drawn
each time the application starts, and is greyed for Move, a stamp
pressed once, and the paint brush's Fill, Decal and Airbrush.

### Changed: the revolve's profile is drawn and edited as the cut's line is

With *Draw a profile* on (A REVOLVED PROFILE, Transform's Parts tab), the
bar over the view offers **Line**, **Polyline**, **Curve** and
**Freehand**, and **Edit**. With Edit on, which it is to begin with, the
line stays up to be pulled into shape by its points, the view may be
turned meanwhile, and **Revolve** (or Enter) spins it into a new body;
**Drop** (or Escape) puts it away. With Edit off, letting go spins it as
before. A Freehand line is smoothed to within 6 px of what was drawn. A
closed line, or a Freehand line let go near where it began, is spun as it
is, with no caps to the axis: a loop beside the axis makes a doughnut.
One that crosses the axis is refused. An open line kept more than 4 px
from the axis makes the same body as before; nearer than that it is
taken as on the axis, as below.
The axis is sticky: what is drawn within 4 px of it, either side, is
taken as on it, so a loop drawn down the axis has no hole down its
middle. A Freehand line begun or ended at the axis stays open, however
near its ends, so a ball's outline drawn from the axis and back makes a
ball. With Edit on, a refused line stays up to be mended. The shape and
Edit are kept.

### Added: the mask drawn as a line, a polyline, a curve or freehand

With the mask in hand, the bar over the view offers **Brush**, **Line**,
**Polyline**, **Curve** and **Freehand**. Brush paints the mask as it
always has. The others are drawn as the cut is and mask what the cut
would take: the whole of one side of an open line, or the inside of a
closed shape, all the way through or, with **Through** off, to the
depth the cut would stop at. **Flip** masks the other side and **Edit**
keeps the line up to move its points first. Hold **Ctrl** or **Alt** to
unmask instead, or **Shift** to soften the mask's edges inside what is drawn. With a mirror
on, the other side is masked too. Each is one step to undo. The shape,
Edit and Through are kept. While the mask is in hand, Shift does not hold
a Line to steps of 15 degrees, since it softens.

### Changed: a closed cut goes all the way through unless Through is off

Asked for by the maintainer: "A closed shape should be a "cylinder" that
punches through. Same with a line ( curved or straight ). It should be a
"infinite" surface that cuts through." **Through** is now on unless you
turn it off, for the cut and for the mask, so a closed shape takes
everything inside it straight along the view. Turned off, it stops behind
what it circles, as it did. If you changed anything on the cut's bar, or
Edit on Part's Line, before this update, Through was kept off then and
stays off until you turn it on. An open line already went all the way through.

### Fixed: a Freehand line could take a sliver it had not shaded

The end of a Freehand line lagged the pointer by up to 2 px while it was
drawn and caught up when it was let go, which on a short line could turn
the side it takes enough for the cut to take a sliver past the shading.
The line now ends at the pointer while it is drawn.

### Changed: the cut is drawn as a line, a polyline, a curve or freehand

The cut no longer guesses from the drag whether you meant a straight line,
a curve or a loop. Choose **Line**, **Polyline**, **Curve** or
**Freehand** on the bar over the view, and draw it: a line that is left
open cuts all the way through everything on the left of the straight line
through its ends, with what was drawn between them, and one that is closed
takes what it circles. **Flip** takes the other side, **Through**
takes a closed shape all the way through (it was Shift held), and **Edit**
keeps the line up to move its points before **Apply**. Part's Line is
drawn the same way. The shape, Edit and Through are kept. A Freehand line
let go with its ends near each other is closed, however small. With a
mirror on, the twin is a faint line, the mirror of the line drawn where
it lies on the surface, and no shading.

### Fixed: a curved cut left pieces behind and changed sides mid-drag

A cut drawn with a bow in it, on the ball a new document opens with, left
slivers of the ball behind past the ends of the line, and the side shaded
to go flipped back and forth as the bow grew. An open line now cuts the
whole of its side, carried on past its ends along the straight line
through them, the side does not change while it is drawn, and what is
shaded is what goes. A closed shape is exact at the surface it was drawn
on, and a little off from what is shaded in front of that surface and
behind it.

### Fixed: Smooth did nothing to see on a brush that lays one layer

With *One layer* chosen in place of *Build up*, the *Smooth* amount in
EFFECT seemed to do nothing, on *Clay strips* above all: the strip was
the same faceted strip wherever the slider was. Now the layer is
smoothed as the last thing the brush does. A strip of clay is laid and
then smoothed, as much as the slider says; a layer that pushes is smooth
over what was rough under it; and a layer of Smooth alone takes a bump
away instead of a ninth of it. Scrubbing over the same ground still lays
one layer and smooths it no further.

Every brush now smooths last, with *Build up* on as well: a brush that
both levels and smooths, *Polish* among them, levels and then smooths
what that left, where it smoothed first.

A brush that smooths and lays one layer is slower than it was, most of
all a large one.

### Added: the side bar's width can be dragged

The panel down the right was one width. Now the gap between the
viewport and the panel is a handle: drag it left to widen the panel, up
to 640, and right to narrow it again, no narrower than it came. A
double click on the handle puts it back. The width is kept between
runs. In a browser it lasts until the page is left.

### Fixed: a layer's row did not choose the layer

In LAYERS, on Paint's Layers tab, only a layer's name took a press, and
it was drawn as a box to type in, so a press on the row seemed to do
nothing: the row did not light and the next stroke went to the layer
that was active before. Now a press anywhere on a layer's row makes it
the active layer, as a press on a body's row chooses the body. The eye
and *Lock* on a row do what they did and change no layer. The active
row's name is still a field, to rename it.

### Fixed: a lighting preset forgot what you changed

Moving any slider in LIGHTING unlit the preset, and pressing the preset
again put its lights back as they came, so the change was lost. Now a
preset stays lit while you change it, and each preset remembers its
lights as you left them, through a restart. Pressing the lit preset
does nothing to its lights; pressing another shows that one as you last
left it. LIGHTING's *Reset* puts the lit preset alone back as it came,
and leaves the other presets and the material as they are. Lights kept
from an earlier version that were your own, with no preset lit, now
come back as Studio's.

### Fixed: a metallic paint's flakes under the Sky

Under the Sky lighting preset, or any lights with no *Highlight*, a
metallic paint showed no flakes, and *Sparkle* changed nothing. Each
flake now reflects the sky and the ground at its own angle, as it
already caught a lamp, so the sparkle shows under every light and
*Sparkle* sets its size there too. Under the Studio lights a metallic's
flakes now stand out more than they did. Nothing else is drawn
differently.

### Changed: a Reset each for the lights and the material; STRUCTURE in Sculpt

LIGHTING's *Reset* put the unpainted material back to clay as well as
the lights back to Studio's. It now puts back the lights alone, and
UNPAINTED MATERIAL has a *Reset* of its own, which puts back the clay
and polystyrene's and resin's colours and leaves the lights alone.

STRUCTURE, which adds, deletes, duplicates, merges, splits and groups
bodies, is on Sculpt's Model tab as well, shut until you open it. A body
added there leaves the tool you had in hand: switch to Transform to move
it.

### Fixed: an undo or a redo opened a block of the panel

An undo that brought a body back, or a redo that added a layer again,
opened BODIES or LAYERS if you had shut it: so did the second undo
after two shapes set down in Sculpt. An undo or a redo now opens no
block and shuts none, from the Edit menu, the keys or a pen's button.

### Changed: Print's Export tab, and Preferences in panels

- Print's Export tab is **FILES, WITH THE PAINT, CHECK, SLICER AND
  PRINTER, FILAMENTS**. **CHECK** has *show overhangs* and its angle,
  which have left FILES. **SLICER AND PRINTER** has the printer's *Host*
  and *Port* and the slicer's *Presets*, which have left Preferences,
  with *Check the printer* and *Open in OrcaSlicer* beside them; the
  File menu keeps its two. **FILAMENTS** (was FILAMENT) is last, and
  starts shut.
- **Preferences** is five panels that fold, all open to start with:
  PEN, **TABLET BUTTONS** (the pen's buttons, out of PEN), SPACEMOUSE,
  INTERFACE SIZE, and **THIS APPLICATION** (*Check for updates* with
  *Offer it again*, *Welcome screen on startup*, *Worker threads* with
  *Measure*). Which are open lasts until the application closes. A
  shut panel does no work: the pen's readout and the lit rows of the
  pen's, the tablet's and the SpaceMouse's buttons are not kept up
  while their panel is shut.
- In a browser, these controls, which would do nothing there, are not
  drawn:
  Preferences is INTERFACE SIZE alone; Print has no SLICER AND
  PRINTER and no *Sync filaments from printer*; the welcome screen has
  no *Show this screen on startup* or *Check for updates*, nor the Help
  menu its *Check for updates*.
- With no printer set, *Check the printer* and *Sync filaments from
  printer* say that the Host is in SLICER AND PRINTER, not which file
  to edit.

### Changed: Paint's tabs, and a layer's metal by hand

- **PAINT IN HAND** is first on Paint's Tool tab, with the brush and
  with the mask: the ways of painting, the colour in hand and *Pick from
  model* (greyed with the mask), *flat colour, no light* and *Coat the
  body*, which keeps off what is masked. The Paints tab is the rack.
- **TOUCH**, under it, has the touches and the chosen touch's settings,
  with the paint brush in hand.
- **Opacity** is in SIZE alone on the Tool tab. The Space card keeps its
  own.
- Paint's Layers tab is **LAYERS, FILM, COATS, VARNISH**. **FILM** holds
  *Pooling*, *Pooling reach* and *Sparkle*, and is the one place they
  are shown: they have left LAYERS, the Wash and Contrast touches and
  Preferences, which has no PAINT heading now. **VARNISH** is what was
  COATS' varnish: *Apply*, and Matte, Satin or Gloss.
- **Metal** and **Chrome** in LAYERS set the chosen layer's metal by
  hand, each an undo, kept in the project file. Chrome is pressable with
  Metal on. A paint taken up from the rack onto an empty layer gives the
  layer its own metal, or none; onto a layer with paint it makes a new
  layer and leaves the metal you set. On a Varnish layer both are
  unticked and greyed, and the layer given another blend is metal again.
- **A change to the layers marks the work unsaved**: a blend, an
  opacity, a name, the eye, the lock, metal and chrome, and a layer
  added, moved, merged or deleted. Until now they did not, so quitting
  after one alone did not ask.

### Changed: Part, in Transform; the ring leaves Sculpt, and Print cuts nothing

- **The ring has left Sculpt.** **C** in Sculpt now arms a carving cut:
  a line, a curve or a loop that takes material away, with Ctrl to mask.
  It never parts a body and never draws a ring.
- **Print opens with nothing in hand.** A left drag turns the view (with
  Shift, moves it) and never strokes, cuts or measures. Print's rail is
  Measure alone, which lights when pressed and goes out when put down.
- **Part** is a new tool on Transform's rail, between Place and Measure,
  taken up by its button or by **C** in Transform. It parts a body and
  takes nothing away: with **Ring**, the ring as it was (*Split in two*,
  *Part with pegs*, its handles, *See-through*, the bend, *Flat*); with
  **Line**, a straight line that parts the body in two with keys, which
  was Print's cut. Once it has parted, the gizmo comes back.
- **PART and PARTING KEY** are on Transform's Tool tab while Part is in
  hand. PARTING KEY is what PARTING KEYS was on Print's Export tab, with
  the fit test; the pegs' shape and size have left the bar over the view
  for it. The Export tab is FILES, WITH THE PAINT, FILAMENT. Sculpt has
  no CUT panel.
- Changing workspace with a ring proposed or a cut line half drawn now
  drops it, with nothing cut and nothing to undo. Putting Part down for
  another tool drops its ring, and so does a new or opened document.
- A drag of the cut or of Part does what was in hand when it began: a
  key that changes the tool before the release (W, C, M) no longer turns
  Part's line into a carve. Measure in Print keeps nothing in hand.

### Changed: PLACE and MODELS in Transform and Sculpt, and Revolve on the Parts tab

ADD is now two panels, shown only while a part is in hand, in Transform
and as Sculpt's shape to bake in:

- **PLACE**, how the part goes on: *Save*, *Save as new...* and *Revert*,
  which way up it goes, *Soft join*, *Held off*, a cable's ends and a
  hung cable's sag.
- **MODELS**, for a model of an insert brush: the row of its models, and
  for one of your own *Add body*, *Add file…*, *Remove* and the model's
  name.

*Soft join* and *Held off* are no longer on the bar over the view in
Transform: PLACE is their one place. Transform's Tool tab ends with
SYMMETRY. The revolve has moved to the Parts tab, as **A REVOLVED
PROFILE**, last.

### Fixed: no strength or falloff for a part in hand

A part goes on whole and reads neither. In Sculpt, with a part in hand,
Strength and the falloff's shapes are shown greyed on the bar and the
Space card and take no press, and dragging with **U** held does nothing;
the size is still the part's size. In Transform, where nothing reads a
strength, they are not shown on the bar or the Space card, with a part in
hand or not, and dragging with **U** held does nothing; it changed the
Sculpt brush's strength out of sight under the gizmo and under Measure.

### Changed: BRUSH split on the Tool tab, and the mask and the cut there

On the Tool tab of Sculpt and Paint, BRUSH is now several panels, each
folding on its own:

- **SIZE**: the radius, the strength (opacity while painting), the
  paint brush's sizes and *scale with model*. Its heading names the brush in
  hand, as BRUSH's did.
- **FALLOFF**: the edge drawn and the shapes of the falloff or the
  profile.
- **EFFECT**: what was *What it does*, the brush's amounts. It starts
  shut, as *What it does* did.
- **TIP**: *Picture across the tip* and its picture. It starts open.

EFFECT and TIP are in Sculpt alone, for a brush on the field that is not
pressing a stamp, as what they were made from was.
- *Builds up*, *One layer* and *Set down every* are in **STROKE**.

*Save*, *Save as new...* and *Revert* stand over the panels for any tool
but the mask, *Save* and *Revert* greyed until the brush has changed, as
in BRUSH, and are no longer hidden by shutting BRUSH. A shape to bake in
taken up and then the mask or the cut gives the mask's or the cut's
panels, not ADD's. With the mask in hand,
a **MASK** panel has what the Space card has for the mask (Clear, Invert,
Mask all, Blur, Sharpen, Grow, Shrink, the amount, Split off, the tint and
the masks made from the surface) but *Show mask*, which is in DISPLAY on
the Scene tab. With the cut in hand in Sculpt, a **CUT** panel has what
the bar over the view offers for the cut. WORKBENCH has moved from
Sculpt's Model tab to the foot of its Tool tab. Paint's Tool tab has
PATTERN, which stencils what the brush lays, but for the Airbrush, a
Fill and a decal.

### Changed: four tabs in the panel, Tool, Model and Scene

The right-hand panel has four tabs where it had two (Library and
Settings):

- **Brushes**, **Parts**, **Paints** or **Export**, named for what the
  workspace offers to pick from, as the Library was. FILAMENT is at the
  foot of Print's Export tab.
- **Tool**, the settings of what is in hand: the brush, the stroke,
  symmetry and pattern; the shape to add and Revolve in Transform. Print
  has no Tool tab.
- **Model**, what is done to the bodies themselves, in Sculpt, Transform
  and Print: STRUCTURE (add, delete, duplicate, merge and split a body,
  which were under the bodies list in Transform, and new buttons to group,
  ungroup and show every body), COMBINE (the add, cut and keep buttons,
  now in Sculpt and Print as well), RESHAPE (FORM's bulk and gain, and
  Deform), HOLLOW AND EXTRACT (Shell and Extract), RESOLUTION (the voxel)
  and SIZE AND FACING (the print size, and a new *Face ... to ... Turn*
  that turns the model as the cube's right click does). STRUCTURE is in
  Transform and Print, and RESHAPE in Sculpt and Transform. In Paint
  this tab is **Layers**, with LAYERS and COATS.
- **Scene**, the same in every workspace: LIGHTING, UNPAINTED MATERIAL
  (the material, out of LIGHTING), REFERENCES (now in Paint and Print
  too) and DISPLAY, which has the View menu's switches for paint,
  creases, overhangs, the mask, the pictures in the bodies list and the
  frame stats. The menu keeps them.

Each workspace starts on its first tab and goes back to the tab you left
it on until the application closes. The bodies list is under every tab.
FORM is RESHAPE, and DETAIL is RESOLUTION and SIZE AND FACING. View >
Lighting brings the Scene tab forward, and a folder's joins chip the
Model tab (Layers in Paint).

### Changed: every block of the panel folds

Every block on the right-hand panel now has a heading that folds, as the
settings had: the groups of brushes, YOURS, the parts, the maps, the
rack, the paint in hand, the export blocks, LAYERS and the bodies list.
Press a heading to shut a block to one line. Each workspace remembers
which blocks you left open until the application closes; COATS starts
shut. A shut block hides only what it holds on the panel: its brushes
still answer their keys and are still on the palette at the pointer.
Adding a body, a layer, a brush of your own, a map or a paint to the rack
opens the block it goes into; a shape set down in Sculpt, opening a file
or a new sculpt opens nothing. The folder's joins chip opens SOFT JOINS
if you had shut it.

No control changed its tab or its panel. Explode, Solo and See-through,
which were above the bodies list, are on the BODIES heading, so that they
are there with the list shut. Some headings are new or changed:

- RACK, PAINT IN HAND, FILES and WITH THE PAINT had no heading.
- Sculpt's *Add, baked in* is ADD BAKED IN, and Transform's *Add* is
  SHAPES AND CABLES. The palette at the pointer keeps the old names.
- *A displacement map* is DISPLACEMENT MAPS.
- *Sculpt*, *Lines and stamps*, *Yours*, *A copy of a body* and *Parting
  keys* were small labels over their blocks and are headings in capitals.

### Changed: no Filaments row on the Change paint card

The paint designer had a row headed *Filaments* with the machine's
filament colours, to start a colour from. Painting by filament was taken
out on 2026-11-25, and the maintainer said on 2026-12-10 to drop the row
(issue 244). The colour is set by hex, by its three channels, or by a
rack paint mixed in.

### Fixed: bristle marks ticked again keep their streak

Unticking *bristle marks* under the Drybrush touch and ticking it again
set the streak to 0.5, whatever it had been. It now comes back at the
streak it had when the box was unticked. Taken to nothing by the Streaks
slider and ticked again, it comes back at the streak the box was last
unticked at, or at the Drybrush's own if it never was. The streak is kept
while the application runs, across a change of paint, of touch or of
workspace, and not in a file (issue 269).

### Fixed: tips and the shortcuts card that said what the application does not do

*Coat the body* said it lays the touch; it lays the colour, the mode and
the opacity where the mask leaves the body free, and no touch, and on a
Varnish layer it lays the varnish's finish at full strength. In Erase it
takes paint off by the opacity, and on a Varnish layer it takes the
varnish off at full strength. Its tip now says each. The Cut button said
Alt parts the body; its tip now follows the way in hand. The Ring places
a ring and then Split in two or Part with pegs. The Line in Sculpt cuts
away what it cuts off, or masks it with Ctrl; in Print it parts the body
in two, Alt or not, with keys where the cut is wide enough for one.
The shortcuts card
said 1 to 8 pick a brush; it now says a brush in Sculpt, a shape to add
in Transform, and a rack's paint in Paint. The Transform tool's hint
lost an em-dash (issue 269).

### Fixed: what a drag said was hidden under the prompt

With a part, a stamp or measuring in hand, the status bar showed what a
press does and never what the last action said: a small map released in
Transform left nothing and simply vanished, a measurement taken over a
part in hand was not shown, nor a click off the model while measuring.
Now what an action says is shown over the prompt until the next press on
the model or the view with the left button, an undo or a redo, or a
change of the tool, the part, the brush or the workspace (another brush
of the same kind included); then the prompt is back. Moving the pointer,
and turning or sliding the view, do not bring it back, and a press no
longer empties the status line it covers. A drag held at its largest still says so while it is held. A map
none of whose heights is above zero only lowers the surface, sets
nothing down in Transform however far it is dragged, and now says so
instead of *drag further*. In
Sculpt, a shape placed says it is joined when you are done, and the
prompt no longer sends you to a Transform tool that Sculpt does not have.

### Fixed: coming back to Sculpt lost the brush you had

Back from Paint, Sculpt took up the last brush of the palette you had
left it with, or Draw, and not the brush in hand: whatever you had
changed of it was gone, and a stamp with another picture picked came
back as Draw with Stamp off. And left with the mask up, putting the mask
down after a visit to Paint left the paint brush in hand, so a drag laid
paint. Now each workspace finds the brush you left it with, whole, under
the tool you left it with: its size, strength, falloff, everything you
changed, Stamp, the picture, the part in hand, and the brush it was taken
up as, so it still says *changed* and *Save* and *Revert* do what they
did. Sculpt, Transform and Print share one brush; Paint has its own. The
lead, size from pressure and falloff are now each brush's own rather than
one setting for all. A stroke still under way when you switch ends there.
Changing the working size, or importing a mesh, resizes the brush kept for
the other workspace as it does the one in hand. A part in hand, in
Transform or in Sculpt, no longer changes the brush under it: put away,
the brush comes back as it was, where before a stamp came back as Draw
with Stamp off. Paint's first brush is the Sculpt brush made the paint
brush, its size and falloff, as before. Kept for the session, not when
the application closes.

### Fixed: Revolve stayed armed in another workspace

Revolve's axis, put up in Transform, stayed up after a switch to another
workspace, where the next drag drew a profile and spun it into a body.
It is put away on the way out of Transform, half-drawn line and all.

### Fixed: brushes you made were not offered in Transform

Transform's palette, on the *Parts* tab and under the pointer (**P**), left
out every brush of your own, so a part kept there with *Save as new…* or
*Keep* was saved and then not shown where it was made. Your brushes that
add are now offered there under *Yours*; your sculpting brushes stay in
Sculpt, and with none that adds there is no *Yours* heading in Transform.
The palette under the pointer is also placed by the rows Transform
draws, where it was placed as if it held every group of Sculpt's.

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

### Fixed: a map a little over a voxel high could leave no body in Transform

A displacement map released in Transform is a body of its own, and one
that nowhere raises the surface by a voxel leaves none (though over a
surface already shaped with a brush, one under a voxel can still leave a
thin body). A map whose top rose just over a voxel, between two rows of voxels, could be read as
under a voxel and leave nothing, where the drag had shown it. It is now
read where its surface is as well, and leaves its body. At the opening
ball's voxel size that is a relief about a quarter of a millimetre high.

### Fixed: a decal's colour could come in a few levels off

A picture of a few flat colours is read as slots, one a colour, and now
and then a slot was given a colour from the soft edge beside a flat colour
and not the flat colour itself: a green of `#00FF00` read as `#09FF09`, a
red of `#C81E20` as `#C82022`. The swatch showed that colour and the decal
was laid in it. A slot is now one of the file's flat colours exactly, not
a colour of the soft edge beside it.
Seven of 14,400 test pictures of up to eight bands were read that way
before, and none of 248,000 after.

### Fixed: a drag in Paint could change the model, and a sculpting brush's picture showed in Paint

In Paint, the STROKE section offered *Stamp*, with the picture picked for a
sculpting brush under it, and with Stamp on a drag pressed that picture into
the model and laid no paint, with every paint tool. Stamp is now in Sculpt
only: the paint brush never presses a stamp, and STROKE in Paint has *Lazy*
and *Size from pressure*.

A sculpting brush could also be left in hand in Paint: after leaving Paint
with the mask up and coming back, putting the mask down left the brush from
Sculpt in hand, and a drag sculpted. Paint now always has the paint brush in
hand when the mask and Measure are down. Holding Shift still smooths, as
with any brush.

The picture picked for a sculpting brush, to stamp or to lay across its
tip, is now Sculpt's own, and nothing done in Paint changes it. Coming back
from Paint, by whichever workspaces, the picture you picked is still in
hand, and still across the tip if it was; the tip used to come back off.
As before, the brush you come back to is not always the one you left with:
it can be an earlier one from the palette, and it comes back without the
other changes you had made to it (issue 296).

### Fixed: displacement brushes dragged large, and the square base under one set down as a part

A Stud, a Horn or any other displacement brush dragged out very large closed
the application. It now stays at the largest size it can be set down at as
you go on dragging, and the status line says *At its largest*. With mirrors
or copies round an axis the largest is smaller, about half the size with
three mirrors or eight copies, so that dragging one stays quick. A picture
stamp, such as a rivet, dragged out too large used to vanish; it stays at
its largest too, and a row of them laid with a very large brush, which used
to lay nothing, is laid at the largest a stamp can be.

In Transform, where a displacement brush sets down a part of its own, the
part came with a square base under it. It is now what the brush adds to the
surface you dragged it on and nothing else, with that surface's curve for
its underside. Held with Ctrl or Alt it is what the brush takes away, as a
part to cut with. What a brush lowers is not in the part it adds, and
neither is a relief that nowhere raises the surface by a voxel.

### Changed: varnish, metallics and chrome look like what they are

The viewport is now lit by lights, and a finish is a surface rather than one
highlight. Bare clay and paint with no varnish look as they did: the largest
difference anywhere is 4 levels of 255, measured on a test ball.

- **Varnish.** Matte is a wide, dim sheen, and flatter than the paint's own
  shine, as a matte varnish is. Satin is softer. Gloss is a tight, bright
  highlight with a faint reflection of the surroundings, strongest toward the
  edges.
- **Metallic paints** look like a miniature paint's metal: a fairly rough
  metal, its colour all in what it reflects, with a fine sparkle from the
  flakes in its highlights. The sparkle stays on the model as you turn it.
- **Chrome.** A metallic paint has a *Chrome* box in the paint designer. Tick
  it for the rare true chrome paints: nearly a mirror, showing a sky, a
  horizon and a ground. It is kept with the paint on the rack, and a file
  with a chrome layer opened in an older copy shows that layer as an
  ordinary metallic.

### Added: lights you can set, and what the bare model is made of

*View > Lighting* opens a LIGHTING section at the top of the dock's second
tab, in every workspace, so you can set the light while looking at the
model.

- **Presets**, one press each. *Studio* is the light you have always had.
  *Lightbox* puts a key, a fill and a rim round the model, fixed, so that
  turning the view slides the highlights over it: the way to see a gloss
  varnish from a matte one, or a smooth surface from a lumpy one.
  *Overhead* is one strong light from above, bright on top and dark
  underneath, as a miniature is usually painted. *Sky* is soft light from
  all round and nothing else.
- **Your own lights**, up to four: each on or off, moving with the camera
  or staying put round the model, its direction in degrees round and up,
  its strength and colour. And the light from all round: a sky colour, a
  ground colour and how strong.
- **The bare model's material**: clay (as before), grey polystyrene or
  resin in a colour you choose (milky white, grey and light tan are a press
  away), green stuff or pewter. Paint goes over it as before.
- **Reset** puts back Studio and the clay. All of it is remembered between
  sessions. A new help page, *Lighting*, says what each one is for.

### Fixed: glazes and contrast paints now tint what is under them

A glaze, a wash and a contrast paint now behave as thin coats of paint you
see the layers under through. A contrast over a white undercoat is the
colour on the pot; over a yellow, a blue contrast comes out darker and
greener than over white, as it would on a model; over black a little of
its colour still shows. A glaze tints every layer under it, and a black
glaze darkens white instead of turning it pale. All three run thin off the edges and gather deeper in
the recesses, glazes included, and the recesses pull them in harder than
before (*Pooling* now starts higher; a value you had set is kept).

*Glaze* puts you on a Glaze layer of its own over your paint, *Paint* on a
plain layer that covers, and choosing a wash or a contrast does the same
for theirs, so the paint under a glaze is never painted over by mistake.
Going back to an ordinary brush after a contrast now covers again. The
*Keeps light* setting is gone. A drybrush after a contrast now goes on a
plain layer; to drybrush a contrast, set the layer to *Contrast* in
LAYERS. Glaze layers in a saved project now gather in the recesses too,
so they may look deeper there than they did.

### Changed: the strength sets how fast clay builds up

With *Builds up* on, Clay, Clay strips and the brushes made like them
(Scrape among them) built far faster than their strength said, and from a
strength of about a half could shoot off the model in one pass, with a mouse
as with a pen. The strength, and the pen's pressure, now set how fast they
build: a pass rises smoothly with the strength, and at full strength is about
as tall as a pass of Draw (a millimetre with a 3 mm brush). A low strength
builds slowly: at Clay's own 0.15 a pass is a tenth of a millimetre, where it
was six tenths, so turn the strength up for the old speed. *One layer* is
unchanged.

### Fixed: clay under a leaning pen

With a pen, Clay strips and the other brushes that level were grainy where a
mouse left them smooth, and with *Builds up* on could climb their own work
and shoot off the model. A pen is never held upright, and its lean was
tipping the brush's plane at every step of the stroke. Those brushes now
take no notice of the lean: a pen lays the layer a mouse does. Brushes that
push, such as Draw, are still steered by it.

How fast *Builds up* builds is the entry above.

### Fixed: the pen under Wayland

On a Wayland desktop a pen had no pressure unless you had added yourself to
the `input` group, and under GNOME it did nothing over the window at all. The
pen is now read from the compositor, which needs no group and no setting:
pressure, tilt and the eraser end work as soon as the tablet does anywhere
else, and the pen works every button, slider and menu as the mouse does. The
lower button on the barrel is the right button and the upper is the middle.
Strokes are also truer: every sample the pen sends presses its own part of
the stroke, where several used to share one pressure.

Seen working with a Wacom Intuos on KDE. Not yet tried on GNOME. With a pen
you cannot yet drag the window by its title bar or resize it by its edge;
use the mouse for those. Under X11, and on Windows and macOS, nothing has
changed.

### Fixed: models tore apart in the macOS viewport

On a Mac, a model of more than about 65,000 vertices -- which is nearly every
real one -- drew parts of itself as spikes pointing at its own centre, and
painting or masking tore more of it the same way. The cause was how the
viewport asked Metal to draw: each part of the model was handed over as an
offset into one big buffer, and past the 65,536th vertex Metal read that
offset's vertices as zero. The model itself was never wrong, so nothing you
exported was affected; only the picture of it was. The masking display that
was listed as wrong on macOS was the same fault, and is fixed with it.
Verified on GitHub's macOS runner, whose GPU is virtual; not yet on a
physical Mac.

### Added: the first public build

*This entry describes that first build. Some of what it lists has since been
removed or mended, as other entries of 0.1.0 say.*

HaniSculpt is now downloadable for **Linux, Windows and macOS**. Nothing is
signed yet, so both Windows and macOS will warn you about the download, and the
release notes quote each warning and say what to do about it.

The three are not equally finished, and
[the README says specifically what is unproven on each](https://github.com/DanielJoyce/hanisculpt#what-works-on-which-platform).
Linux is where this is built and used every day. Windows and macOS compile from
the same commit and pass the same suite, but have had far less time in front of
real hardware.

#### Added

- **Your own filaments in the exported 3MF.** A new **FILAMENT** section in the
  properties panel shows what is loaded in each of the printer's slots, and
  **Sync filaments from printer** reads it straight off a Snapmaker U1 over the
  network: colour, material and vendor per tool head. Exporting a 3MF now
  declares those filaments, so the file opens in OrcaSlicer showing what is
  actually in your machine instead of four built-in colours nobody chose.

  A slot with nothing loaded is left alone rather than blanked, and the status
  line says which ones were skipped. The palette is kept in `filaments.conf`
  beside your printer settings and can be edited by hand.

- **Paint, in filament slots.** Brush **8** paints the surface under the
  stroke with one of your printer's slots (pick which on the swatch row that
  replaces the strength slider while the brush is live), and **ctrl** or
  **alt** drag erases. What you paint is a slot NUMBER, never a colour: the
  viewport shows it in whatever that slot's filament is today, the FILAMENT
  panel's **show paint** hides it without changing anything, and the exported
  3MF assigns each painted triangle to that slot, so OrcaSlicer opens it ready
  to print in those filaments. Paint is saved with the model, undone a stroke
  at a time, mirrored with the mirror planes, and stencilled by the surface
  patterns. It has no strength or falloff, because a slot has no half.

  Paint travels with the material: through the transform gizmo, a turn, a
  resample, a merge, a split, a duplicate and under the Move brush. A cut
  face is unpainted, because it is new surface; paint it if you want it in
  another filament. The edge of a painted region is cut through the
  triangles it crosses rather than stepping a whole triangle at a time, in
  the viewport and in the exported file alike, so a curve painted across a
  form comes out as a curve.

#### Fixed

- **Windows said "no tablet found" to everyone.** The PEN panel and the bug
  report read a device list that only the Linux scanner ever filled, so on
  Windows the line was a default rather than a finding, whether or not a pen
  was reporting. Windows now enumerates its HID devices at startup, names the
  pen with its pressure range, tilt and eraser, and listens for a pen whichever
  of the two top-level usages its driver presents. `hanisculpt.exe --tablets
  > tablets.txt` lists every HID device and says why each is or is not a
  stylus, including the mouse-mode case, which is the one to check first: a
  tablet whose driver has Windows Ink switched off is a mouse to every
  application. A tablet plugged in after launch is not seen until a relaunch.

- **Vendor forks and every packaging format are found, not just OrcaSlicer.**
  Snapmaker ships its own OrcaSlicer fork, BambuStudio is the same lineage again,
  and any of them can arrive as a native package, an AppImage, a flatpak or a
  snap. Rather than a list of names times a list of install locations (a table
  that is wrong the day somebody forks again), a preset directory is now
  recognised by its shape, and the slicer's config file is read by its own name
  instead of always `OrcaSlicer.conf`. Where several are installed, the one you
  used most recently wins.

  If yours still is not found, put `datadir = /path/to/it` in `slicer.conf`
  beside your other settings and it is used before anything is probed.

- **Opening an exported 3MF no longer changes your printer in OrcaSlicer.** The
  file named no machine, so Orca invented a printer, a process and four filaments
  all called `(yourfile.3mf)`, and wrote that invented printer into its own
  settings, so the machine you had selected was displaced by opening a model. An
  export now names the presets your slicer already has.

  **Your printer's address and credentials are deliberately left out of the
  file.** A machine preset holds `print_host`, `printhost_apikey` and
  `printhost_password`; an exported model is something you hand to other people,
  so those keys are stripped on the way in. Binding matches on the preset name,
  which is not a secret.

  If your presets cannot be read, the export still works and the status line says
  so rather than leaving you to find out in the slicer.

- **An exported 3MF now sits on the bed instead of half under it.** A 3MF opened
  as a *project* is placed exactly where the file says, unlike an STL, which the
  slicer drops onto the bed for you, and the file said the origin, so the model
  arrived on the plate's front-left corner with half of it below the bed. It now
  carries a transform that rests it on the bed and, when your OrcaSlicer machine
  preset can be read, centres it on your actual plate. Only 3MF was affected;
  STL and OBJ never carried a transform and are unchanged.

- **"Check printer" reads the config file it tells you to write.** It looked for
  `printer` while every other setting in the application is a `.conf` file, so a
  perfectly good `printer.conf` was ignored and the application reported no
  printer at all. Both names are read now, and a missing file names the `.conf`
  one.

- **Sign in to TinkerAtlas, optionally.** It exists for one reason: an
  anonymous bug report cannot be answered. Signed out, a report carries no
  account and no credential; signed in, it goes under your name, and the line
  above the Send button says which before you press it.
- **A bug button in the corner of the viewport**, so reporting something does
  not require finding a menu.
- **Updates, checked and applied.** The application asks GitHub which build is
  published, and can download and install it for you. Three things are worth
  knowing before you decide whether you want that.

  It is **on by default and there is a tick to turn it off**: on the welcome
  screen, and in the Help menu so it stays reachable once you have turned the
  welcome screen off. Turning it off stops the check as well as the offer;
  nothing phones home to display nothing.

  Every update is **signed**, and the signature is checked before anything is
  written. What is signed is a manifest carrying the length and the SHA-256 of
  each download, so the bytes are bound to the release they claim to belong to
  rather than merely being someone's bytes. The public key is compiled into the
  application; the private half has never been on a build server.

  **Linux is the only platform where the swap itself has been run.** Windows and
  macOS use the same verified download and the same checks, and their
  replacement step has been tested against everything except real hardware,
  which, on those two, is the part that can go wrong. Each keeps a copy of the
  build it replaced and writes a `RECOVER-HANISCULPT.txt` beside the
  application saying how to put it back. Set `HANI_NO_SELF_UPDATE=1` and the
  update is downloaded and verified but never installed, which is what macOS did
  before this and what to fall back to if the swap ever misbehaves.
- **Stylus and SpaceMouse on Windows and macOS.** Written, compiled on each
  platform, and never yet connected to hardware by anyone involved. The PEN and
  PUCK panels say which state they are in (listening, or actually reading), so
  a single screenshot from someone with a tablet settles it. If it never starts
  reading, strokes run at full pressure exactly as a mouse does.

#### Changed

- **An imported model now arrives at a size you can work with.** A generative
  export carries no units and lands about two millimetres across, which is far
  too small to sculpt and was being taken at face value. It is now recognised
  and brought in at a real size.
- **An import chooses its own resolution from the mesh** rather than inheriting
  whatever the last thing on screen was built at. The same file imported twice
  used to give two different results depending on what you had open before.
- **The brush follows the model.** A 3 mm brush is a brush on a 60 mm figure and
  a pin on a 200 mm one; the radius is now a proportion of what you are working
  on rather than a fixed number.
- **Undo holds about four times as many steps** in the same memory. Nothing
  about undo behaves differently: there is simply more of it.

#### Fixed

- **Selecting with the cut tool now tells you where the button actually is.**
  Ctrl and a cut gesture protects what you circled instead of removing it, and
  the message afterwards sent you to the BODIES panel, which has no such
  button. The mask card in the corner now carries a **split off** verb beside
  invert and clear, and the message names it. The same message also named
  whichever body happened to be selected rather than the one you had just
  masked.
- **A failed update now says why, somewhere you can read it.** The install
  button on the welcome screen reported its outcome into the status line
  behind that screen, so a refused install left nothing on screen at all.
  Refusals appear on the welcome screen itself, and every update outcome is
  written to `update-log.txt` beside the crash report and included in
  Help > Report a bug. On Windows there is no console, so until now a failed
  update left no trace anywhere once the window was closed.
- **A newly installed build that will not start is retried** for a couple of
  seconds before giving up, and the message says how many attempts it took.
  Windows antivirus can hold a file it has just seen appear.
- **The "mesh pool full" warning now has a button instead of bad advice.**
  After a lot of cutting the pool can be fragmented rather than actually
  full: there is room, it is just stranded. The warning used to tell you to
  reopen the file, which meant closing a sculpt to fix a display problem.
  It now offers **Rebuild view**, which packs the pool in place. It is a
  button and not something a cut decides for you: it is a full remesh, and
  a few seconds of one arriving uninvited mid-stroke is worse than the
  warning it silences.
- **A mask no longer hangs in the air waiting to catch moving material.**
  Dragging an unmasked part of a model towards a masked one made the moving
  part arrive masked, and stretched it on the way in. Protection now travels
  with the material it protects.
- **The tool strip stopped clipping its own labels** once it grew a scrollbar.

#### Known problems

- **Masking renders wrong on macOS.** The tint spreads past the mask and shows a
  seam between bricks. The mask itself is correct, so brushes stop where they
  should and exports are unaffected, but you cannot trust the blue to tell you
  where it is. Linux and Windows are unaffected.
- **Nothing is signed** on Windows or macOS, which is a cost rather than an
  oversight and is what the beta is partly for.
