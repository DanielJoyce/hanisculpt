# Driving HaniSculpt

How to launch, drive and screenshot the running application, so that an
interaction can be verified end to end rather than only in the test suite.

Two facts to start from: **this project has shipped a green-but-dead
interaction twice**, and no test in the suite can catch a third, because both
3D handle picking and widget picking need a compositor. That is what this is
for. It is not a substitute for `cargo test`; it is the only way to answer
"does the handle actually grab".

Written against a KDE Wayland session, which is what the tooling below assumes.
The traps section is the part worth reading before you script anything: every
one of them has produced a confident wrong conclusion here.

## The three tools

| | |
|---|---|
| `scripts/drive.py` | virtual pointer, keyboard and pen over `/dev/uinput` |
| `scripts/shot.sh` | screenshot the window, refusing anything it cannot prove is ours |
| `scripts/drive.py --geometry` | where the window is right now |

## Always, in this order

**1. Build, then check the binary is the one you built.** A GUI fix means
nothing until the process is the one you just compiled, and the mistake is
silent: a stale process looks exactly like a failed fix. This has wasted a
session here before.

```bash
cargo build --release -p hani-app
ls -l --time-style=+%H:%M:%S target/release/hanisculpt; date +%H:%M:%S
pgrep -x hanisculpt || ./target/release/hanisculpt &
```

**2. Drive it.** Coordinates are WINDOW-LOCAL; `drive.py` reads the window
position from KWin every run, so nothing is hard-coded to where the window
happened to be.

```bash
cat > /tmp/t.txt <<'EOF'
move 420 418        # viewport centre of a 1024x768 window
key w               # arm the gizmo
sleep 700
EOF
scripts/drive.py /tmp/t.txt
```

**3. Screenshot, and LOOK at it.** A blank frame is a failure to launch, and a
screenshot you did not read is not evidence.

```bash
./scripts/shot.sh /tmp/out.png
```

## In a container

With no desktop, on a virtual screen: Xvfb, `xdotool` and ImageMagick, with
Mesa's software Vulkan (`mesa-vulkan-drivers`) and `libxkbcommon-x11-0`,
without which the window does not open. The three `XDG_` folders keep the run
out of your own settings.

```bash
DIR=$(mktemp -d)
export DISPLAY=:77 XDG_CONFIG_HOME=$DIR/config XDG_DATA_HOME=$DIR/data XDG_STATE_HOME=$DIR/state
Xvfb :77 -screen 0 1600x1000x24 &
target/debug/hanisculpt &
W=$(xdotool search --onlyvisible --name hanisculpt)
xdotool windowsize $W 1600 1000
xdotool windowfocus $W                  # or no key is heard: no window manager gives it the focus
xdotool mousemove 700 500 key space     # the Space card, at the pointer
import -window root $DIR/out.png
```

Seen on 2026-12-30: keys, the pointer and the tips all answer.

## A pen

The `pen` commands of `drive.py` make a second device, a tablet with one pen,
which the compositor hands to the window over the tablet protocol as it does
a real one. It is the only way to drive `src/devices/pen.rs`.

```bash
cat > /tmp/pen.txt <<'SCRIPT'
pentilt 0.5 -0.25                       # lean, each -1 to 1
pendrag 300 700 600 700 0.1 1.0 12      # a stroke, pressure 0.1 rising to 1
penbutton upper down                    # the middle button: orbits
pen 500 760
penbutton upper up
eraser on                               # the other end, from the next `pen`
pen 480 500 0.5
penout
SCRIPT
RUST_LOG=hanisculpt::pen=debug ./target/release/hanisculpt 2> /tmp/pen.log &
scripts/drive.py /tmp/pen.txt
grep 'pen:' /tmp/pen.log
```

The log says each step as the application took it: what it stood for, where
in the window's pixels, the pressure, the lean and which end. Seen on
2026-11-27: every place within half a pixel of where it was aimed.

**A tablet is laid over one output, not the desktop.** KWin lays it over the
output the active window is on, unless the tablet's settings say another,
and `drive.py` works the pen's coordinates out against that output. If the
pen lands elsewhere, look at what `hani-pen` is mapped to in System Settings.

**A pen that is still has not left.** libinput takes a pen quiet for 50 ms
to have gone, until the tablet has once said so itself. `drive.py` has the
pen leave once as it is made, so a `sleep` with the pen over a button is a
pen over a button.

**Somebody's real pen is the same pointer.** With a real tablet plugged in
and its pen in range, the two are taken for one pen and the last to move has
the pointer.

## Converting a capture position into a drive coordinate

`shot.sh` captures at the output's scale factor, **1.5** on this desktop: a
1024x768 window comes back 1536x1152. So a feature you can see at image
`(ix, iy)` is driven at `(ix / 1.5, iy / 1.5)`.

Verified: the brush ring drawn at the pointer lands at exactly
`window_local * 1.5` in the capture, with no offset on either axis. Do not
assume that survives a change of scale or a second monitor; re-check it by
moving to a point over the model and confirming the ring is where you aimed.

## Controls worth knowing before you script anything

- **Left** press picks a gizmo handle, or sculpts.
- **Middle or right drag** orbits; **shift** with them pans. **Space**
  (`key space`, with the pointer over the model) opens the brush menu at the
  pointer; a right *click* opens nothing now (a right click on the cube opens
  the cube's menu).
- **Wheel** zooms about the surface under the cursor.
- `w` arms the transform gizmo, `1` to `8` pick a brush, `x`/`y`/`z` toggle a
  mirror plane, `m` masks, `esc` cancels a live drag, `ctrl+z` undoes.
- A **release with no motion is deliberately a no-op**: it will not re-bake.
  If you are testing a drag, move at least a few pixels.

## The traps, all of which have produced confident wrong conclusions here

**Focus.** Everything typed goes to whatever the compositor thinks is focused.
`drive.py` activates the window and **refuses to run** if it did not come
forward, because the alternative is typing into the user's terminal, and that is
how a capture once showed a brush changed and a mirror plane on that no code
had touched. If it refuses, something took focus back; do not work around it.

**Absolute, never relative.** libinput accelerates relative motion, so a delta
of 500 does not travel 500 pixels. The device is absolute over the logical
desktop union, read from `kscreen-doctor`: of the outputs that are on. One
that is off is listed too, with a place, and counting it put every
coordinate short of where it aimed.

**A locked session draws nothing.** A locked compositor sends a window no
frames, so the application sits on the frame it last drew, takes no click,
and a capture is of that frame: an application that has hung, to look at.
Both scripts ask the screen saver first and refuse.

**The compositor needs a moment to take up a new device**, and what is sent
before it has is lost: `drive.py` waits a second and a half after making the
pointer, where half a second was enough on the desktop it was written on.

**How KWin answers.** A KWin script cannot return anything. Its `print` goes
to the journal on some desktops and nowhere on others, where every question
came back empty and the application "was not running". `drive.py` has the
script call it back over the session bus instead, where Python has D-Bus,
and `shot.sh` asks through `drive.py --ask`. Qt's D-Bus tool is found by
either of its names, `qdbus6` or Fedora's `qdbus-qt6`.

**A drag is many small steps.** An application tells a drag from a click by
travel; one jump reads as neither. `drag` emits 24 steps by default.

**`shot.sh` may refuse, and that is it working.** It checks focus before *and*
after the grab and compares the image's aspect ratio to the window's, then
deletes anything it cannot prove is ours, because it once captured a media
player and a private browsing session instead of the application. Never work
around it with `spectacle -f`.

**Check for unsaved work before killing the app to rebuild.** The title bar
shows `*` for unsaved work. The autosave in `$XDG_STATE_HOME/hanisculpt/autosave.hani` is
only written every two minutes, and File > Recover is the way back.

## Reading the status line is most of the value

The status line names what actually happened, and it is usually a better oracle
than the picture. Real examples, each of which confirmed a whole code path:

- `moved 16.75 mm: exact, 14 ms, not one voxel recomputed` (the lossless
  `Bake::Exact` route).
- `resized to 100/45/100%: resampled in 122 ms` (a per-axis scale on the Y
  axis alone, and it names the cost).
- `cancelled the drag`: a gesture abandoned rather than committed.

If a gesture produced no status change at all, the press probably missed the
handle. Screenshot before assuming the feature is broken.

## Screenshotting a gesture MID-drag

`drive.py` releases the button when the script ENDS, because closing the uinput
device is a release as far as the compositor is concerned. So a drag always
commits, and a screenshot taken afterwards shows the result rather than the
gesture. To catch the middle of one, run the script in the background with a
long trailing `sleep` and take the shot during it:

```bash
(scripts/drive.py /tmp/drag.txt >/dev/null 2>&1 &)
sleep 4
./scripts/shot.sh /tmp/mid.png
```

This is the only way to see a live preview at all. Without it the cut tool's
preview looks like it does not exist, because every screenshot shows the
committed cut.

**A one-shot tool disarms after it fires.** The cut is armed with `c` and is
back to Sculpt after one drag, so a second drag in the same script is a sculpt
stroke on the model. That is easy to misread as the tool misbehaving. Re-arm
between gestures.

## Pictures without a window

Some of what is judged by eye is drawn by an ignored test and written to a
folder, with no window and no pointer. Those that draw a frame want a graphics
adapter, for which Mesa's software one does. Run one with

```bash
DIR=$(mktemp -d)
env VARIABLE=$DIR scripts/cargo-serial.sh nextest run -p hani-app --run-ignored only --no-capture NAME
```

with the variable the table gives in place of `VARIABLE`: without it most of them
pass and draw nothing. With another crate's test, that crate for `-p`.

| Test | Crate | Variable | What it draws |
|---|---|---|---|
| `pictures_of_models_to_look_at` | `hani-app` | `HANI_DUMP_FRAMES` | the insert brush's models in a row, and a gear set down on the ball, as a `.hani` file |
| `a_strip_of_every_kind` | `hani-app` | `HANI_DUMP_FRAMES` | the rack's pictures, a paint of every kind |
| `pictures_of_the_catch_preview` | `hani-app` | `HANI_DUMP_PREVIEW` | what the sponge and the drybrush say they will catch, on the ball and over horns |
| `pictures_of_the_ring` | `hani-app` | `HANI_DUMP_PREVIEW` | the brush's ring under each mood, partly off a small body |
| `pictures_of_a_blend` | `hani-app` | `HANI_DUMP_PREVIEW` | the Smooth touch over two colours, before, after one pass and after five |
| `charts_of_the_paints_on_folds` | `hani-app` | `HANI_PAINT_CHART` | the films and the touches on a panel of folds and tentacles |
| `charts_of_the_paints_on_thin_forms` | `hani-app` | `HANI_PAINT_CHART` | the same on thin forms |
| `charts_of_the_paints_on_what_was_missed` | `hani-app` | `HANI_PAINT_CHART` | the same on a dome, close tubes and fine lines |
| `the_contact_sheet_of_the_lights` | `hani-gpu` | `HANI_DUMP_FRAMES` | a bumpy ball in every surface under every rig, a frame a cell; ImageMagick's `montage` puts them together |
| `a_hani_file_to_look_at` | `hani-gpu` | `HANI_DUMP_FRAMES`, and `HANI_LOOK_AT` for the file | the active body of any `.hani` file, from three sides |
| `rough_ground_to_look_at` | `hani-core` | `HANI_DUMP_BODIES` | no picture: rough ground before and after Smooth, as `.hani` files for the one above |

Two more are read and not drawn, or drawn into the checkout:

- `every_tip_beside_its_label` (`hani-app`, no variable) prints each control's
  words, its tip and the screen it is on: for reading the tips over (issue 206).
- `write_the_svg_twins` (`hani-app`, no variable) writes the icons' SVG twins
  and their contact sheet, `docs/icons.html`, into the repository: after a
  change to a drawing, and then look at the sheet at the sizes it shows.

## Losing the graphics card on purpose

A debug build started with `HANI_LOSE_CARD` set destroys its graphics device
once, when it has drawn forty frames; draw a stroke or two to get there. No
other build reads it.

- `HANI_LOSE_CARD=between`: five seconds after that. Leave the window at
  rest until then: with a frame being drawn it can end as an ordinary crash,
  with nothing kept, since a device destroyed is said to be lost only after it
  has stopped working, where one truly lost is said to be so at once. It closes, opens again at the same size, and the status
  line says "the graphics card stopped and was started again". The stroke is
  there, and undo takes it back.
- `HANI_LOSE_CARD=frame`: while that frame is drawn. The process ends with
  the work in the crash net. Started a minute or more before, it starts again
  by itself, says so on the status line, and *File > Recover* has the work.

It writes the crash net and a report where the settings are, so give it a
`HOME` and `XDG_*` folders of its own.

## What has been driven this way, and worked

Arming the gizmo; dragging an axis arrow; dragging a per-axis scale box;
abandoning a live drag with a second button; scrolling while holding a handle;
orbiting; adding a primitive from the BODIES panel; `ctrl+z`; and the whole cut
tool, including its live preview, the depth-bounded lasso and the ctrl-drag
selection. Most of those are behaviours no test in the suite can reach.
