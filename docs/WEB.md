<!-- SPDX-License-Identifier: AGPL-3.0-only -->

# The web version

Asked for by the maintainer on 2026-11-26: *"See if you can get a wasm build
working and get this thing hosted on a GitHub page. Some kind of branch that
when it's merged to it builds and publishes a gh page."*

The web version is the same application, compiled for `wasm32-unknown-unknown`
and drawn through WebGPU. The field, the brushes, the meshing, the renderer
and the panels are the same code as on the desktop.

## Publishing it

The `pages` branch is the trigger. Whatever is merged or pushed into it is
built by `.github/workflows/pages.yml` and published to the repository's
GitHub Pages site. To publish what is on `main`, fast-forward `pages` to
it (`git push origin origin/main:refs/heads/pages`), or open a pull
request from `main` into `pages` and merge it.

**One setting, once, by someone with admin rights on the repository:**
Settings, Pages, *Build and deployment*, Source: **GitHub Actions**. Until
that is set the build succeeds and the publish step fails, saying Pages is
not enabled. The workflow cannot turn it on itself: the token a workflow
runs with is not allowed to.

## Building it by hand

```bash
rustup target add wasm32-unknown-unknown
```

```bash
cargo install wasm-bindgen-cli --version 0.2.127 --locked
```

```bash
scripts/web-build.sh site
```

```bash
python3 -m http.server -d site 8080
```

`scripts/web-build.sh` reads the `wasm-bindgen` version out of `Cargo.lock`
and refuses a tool that does not match it, because a mismatch builds and
then fails in the browser. The page is `web/index.html`; it says so plainly
when the browser has no WebGPU.

It is built with WebAssembly's vector instructions (`simd128`), which
`scripts/web-flags.sh` says for the build and for the lint, and a plain
`cargo build` for `wasm32` does not. A browser without them could not load the
page, and there is none it is meant for: Chrome has had them since 91, Firefox
since 89 and Safari since 16.4, and WebGPU came later in all three. What they
give is in `docs/PERFORMANCE.md`.

## What it needed

- **No sockets and no executables in a browser.** The updater, the bug
  report's request and the printer's request are native only: the updater's
  crate (`minisign-verify`) is a dependency only off `wasm32`, and
  each function that used them has a browser twin that refuses with a reason.
  The updater reads as inert, as it does on any build that is not a release.
- **No folders.** `dir_spec` does not build for a browser. There `paths.rs`
  gives paths under `/page` for the settings and for what the user made, which
  are names in the page's storage ("What is kept between visits", below), and
  no folder for the crash net.
- **No paths for picked files.** `rfd`'s dialogs work in a browser, but a file
  picked there has no path. Every dialog of the application is in
  `files.rs`, below. A sculpt to open or a mesh to import is held there
  under its name. Every other file picked to be read (a picture for a
  reference plane, a brush or a decal, a model for an insert brush, a
  brush's map, brush files) comes by `files::pick` or `files::pick_several`
  as its name and its bytes, on every target: its size is asked before it
  is read, one over its kind's most is refused unread, and what is read
  is held once (issues 433, 498). Exports, the snip's picture and the fit test are downloads, named
  by `files::pick_save`. A reader that asked a picked file for its path
  would not build for the browser.
- **No clock in `std`.** `std::time::Instant::now()` panics on
  `wasm32-unknown-unknown`. Every `Instant` in the three crates is now
  `web_time::Instant`, which is the standard library's own on every other
  target, so the desktop build is unchanged. The three `SystemTime::now()`
  stamps the same.
- **No threads.** Rayon's global pool falls back to the calling thread when a
  browser refuses to make one, so every parallel loop runs, on one core.
  Every thread the application starts itself already handles being refused.

## What a browser does not show

The controls in this table are not drawn in a browser, where they would
do nothing, and a panel left with nothing in it is not drawn either. One
function, `in_browser::drawn` (`crates/hani-app/src/app/in_browser.rs`),
says it for each, and a desktop test asks it both ways (issue 270, piece
5).

| Not drawn in a browser | Why |
|---|---|
| Preferences' PEN and TABLET BUTTONS | the pen is read from the compositor or the operating system, which the browser build does not reach, and a pointer brings no pressure, tilt or button |
| Preferences' SPACEMOUSE | the same: the browser build has no reader for it |
| *Check for updates* and *Offer it again*, in Preferences, the Help menu and on the welcome screen, and the Help menu's offer of a build | the updater is inert there, as above |
| The Help menu's *Snip and report...*, and its key on the shortcuts card | WebGPU gives iced no screenshot to mark up |
| *Worker threads* and *Measure* | one core |
| *Autosave every* and *After a pause of* | no autosave |
| Print's SLICER AND PRINTER, and the File menu's *Open in OrcaSlicer* and *Check the printer* | no socket to ask the printer, no slicer to open |
| FILAMENTS' *Sync filaments from printer* | no socket |

Drawn: Preferences' NAVIGATION and INTERFACE SIZE, and of THIS APPLICATION
*Welcome screen on startup* and *Memory ceiling*, which goes from 1 GB to the 4
a page can hold and comes at 4; FILAMENTS' slots, which go into the 3MF a
browser downloads; CHECK, as on the desktop.

## What is kept between visits

What you set is (issue 453): everything on the settings store
(`crates/hani-app/src/settings.rs`), which is the interface's size, the dock's
width, the lens, the navigation, the welcome tick, the memory ceiling, the
sketch's and the film's numbers, the numbers each tool was left at and the rest
of the registry's rows that a browser has a control for. So is what has a file
of its own on the desktop: the brushes, the racks, the filaments, the number
keys, the lights and the slots of the six decals that come with the
application.

- **Where.** In the page's `localStorage`, a text for each of the desktop's
  files, with the lines that file has, under `hanisculpt/` and its name:
  `hanisculpt/settings.conf`, `hanisculpt/keys.conf`,
  `hanisculpt/brushes/crease.brush`, `hanisculpt/racks/Inks.rack`. `localStorage` and not
  the IndexedDB the sculpts are in: it is a few kilobytes of text, and it is
  read before the first picture and written before the page goes, both without
  waiting. The storage is the site's, and other pages on it have it too, hence
  the `hanisculpt/`.
- **When.** By the desktop's rule: as a change is finished, half a second after
  one that says no end, and when the page is hidden or left.
- **Two tabs** are two copies of the application, as two on the desktop are, and
  each shows what the other kept at its next start. Of the settings a tab writes
  the lines of what was set in it and no other. Every other file is
  written whole, and the last tab to change one has it: a brush, a rack, the
  number keys, the filaments, the lights, the decals' slots. A brush and a rack
  have a file each, so what one tab keeps leaves the other's brushes and racks
  alone, unless both change the same one.
- **A sculpt kept in the browser** is known again by its name there, so a tool's
  sizes, which go with the sculpt they were set on, are back when it is the
  first thing opened, as with a file on the desktop.
- **Not the pictures, maps and models taken in,** nor the slots of a decal of
  one's own. They last until the page is closed. The storage is small, for the
  whole site: Chromium 159 took 5,242,879 characters, measured with one text. A
  few pictures in it would leave no room for a setting. A brush kept with such a
  picture is kept, and says when it is taken up that there is no picture of the
  name.
- **Refused**, the foot of the window says so and why, as for a full disk, for
  as long as it is so: *the browser lets this page keep nothing* where storage
  is blocked, which the start says too, and *the browser has no room for it*
  where it is full. A private window keeps the settings until it is closed.
- Clearing the site's data in the browser clears all of this, and the sculpts
  too.

The settings' backend is `InPage` in `settings/backend.rs`; the other files go
by `files/kept.rs`, where a path under `/page` is a name in the storage. Both
are over one seam (`PageStorage`) whose browser side is `web.rs` and `web.js`.
What they do is
tested on the desktop over a stand-in that can refuse and be full, and `web.js`
in a browser by `scripts/web_store_test.py`.

Seen in headless Chromium 159 on 2026-12-31, the site from
`scripts/web-build.sh`: the welcome tick, a brush's size and the dock's width as
they were left, after a reload; the size stepped with `[` and the page reloaded
or its tab closed at once, inside the half second, kept each of six times;
the dock dragged in a second tab, and the size changed in the first after it,
both kept; and the two refusals at the foot of the window, with the storage made
to throw what Chrome throws. That Chromium's screenshots leave a WebGPU canvas
out, so the pictures were read back from the canvas (`toDataURL` after each
`GPUQueue.submit`).

Seen the same way on 2027-01-01: a brush kept under YOURS, a brush put on the key
1, a rack made and in hand, a fifth filament, a slot of the star given the paint in
hand, and the lights set to *Overhead* with the page reloaded at once, each there
when the page was opened again; a brush kept in each of two tabs, both there; with
the storage blocked, "Mine not kept: mine.brush: the browser lets this page keep
nothing", and with it full, "the racks not kept: Rack.rack: the browser has no room
for it".

## Seen running

On 2026-11-26, the site from `scripts/web-build.sh` served locally and
opened in the headless Chromium this container has, with WebGPU on
SwiftShader (`--enable-unsafe-webgpu --use-angle=vulkan
--enable-features=Vulkan`; with `--use-webgpu-adapter=swiftshader` instead,
iced's own staging buffer failed to map, which is that adapter's and was not
pursued; `--enable-unsafe-webgpu` alone fails the same way, "getMappedRange
failed" after "A valid external Instance reference no longer exists", which
on 2026-11-27 sent a bisect after a fault that was the flags'):

- The welcome screen, the panels and the starting ball drew, with nothing in
  the console.
- A Draw stroke across the ball raised a ridge, and the title went to
  `untitled*`.
- The wasm file is 13 MB, unoptimised (`wasm-opt` is not run).

Three things the build needed that only showed in a browser: `env_logger`
stamps its lines with the standard clock and panicked on the first log line,
so it is not started there; a panic printed only "unreachable" until `web.rs`
sent its message to the console; and the overlay's line pipeline had a depth
bias, which WebGPU refuses on lines, so it has none there.

## Opening and saving

Asked for by the maintainer on 2026-11-26: *"we need to figure out load and
save so people can save their work to their computer. Initially it could
just be to the browser storage but letting them load and save from their PC
is critical too."* Both are there.

- **From the computer.** *Open…* and *Import and replace…* open the
  browser's own file chooser (rfd clicks a hidden file input while the press
  that asked still counts as the user's, and shows its own small card when
  it no longer does). The picked file's size is asked first, and one over
  the most a sculpt or a mesh may be is refused unread. Its bytes, or why
  there are none, are held under its name in `files.rs`, and the name goes on
  as the path, so `open_project` and the import read them as they read a file
  on disk. A mesh is read by `hani_core::import::read_named`, which is
  `read_path` without the disk.
- **To the computer.** *Save to computer* in the File menu, and *Download*
  on a kept sculpt, hand the `.hani` bytes to the browser as a download. So
  does every export: the one writer, `files::Replacement`, is in a browser a
  writer that collects the bytes and downloads them under the file's name
  when it is finished. An OBJ with a texture is three downloads, the OBJ,
  its material file and its picture.
- **In the browser.** *Save* keeps the sculpt in the browser's IndexedDB
  under its name, and *Save As…* and *Sculpts in this browser…* bring up a
  card that names it and lists what is kept, newest first, with its date and
  size, to Open, Download or Delete (a second press deletes). IndexedDB and
  not `localStorage`, which holds a few megabytes of text: the starting ball
  is 40 MB. Names and sizes are in one object store and the bytes in
  another, so the list does not read the bytes. The JavaScript is compiled
  into the module (`web.js`, by `web.rs`), so the page needs nothing of its own.
  `scripts/web_store_test.py` runs that file in a Chrome or Chromium that is
  on the machine, against its own IndexedDB, two tabs at once among the cases;
  `web-store.yml` does in CI, where the file, `web.rs` or the test changed.
  The application itself is not started there.
- **The unsaved-work prompt's Save** keeps the sculpt in the browser, under
  the date and time if it has no name yet, and goes on to what was asked
  only when the browser says it has the bytes, and only if nothing has
  changed since the press. A refusal (a full disk, a private window) leaves
  the work unsaved and the prompt up.
- **A sculpt being kept is unsaved until the browser says it has it** (issue
  660). A save in a browser is one of the application's saves
  (`app/saving.rs`), kept one after another; New, Open, Import, a sculpt off
  the shelf and Close wait for it, and do not go ahead if it is refused. A
  kept sculpt that arrives goes in by the door a chosen file does
  (`app/let_go.rs`): it leaves the workbench and asks about work done since.
  Deleting the kept copy of the sculpt on the screen makes that sculpt
  unsaved, from the second press on and not from the browser's answer, and it
  stays so if the browser cannot delete it. With a store of it under another
  name out, that store is what has it: refused, the sculpt is unsaved.
- **A kept sculpt goes by its name, which is not a path**
  (`ShelfState::kept`). A slash in it is part of it: "1/2" is "1/2" in the
  title, in the card, at the next *Save* and at a deletion. Spaces at its
  ends and `.hani` are taken off; `a` and `A` are two names.
- **A name that is taken is asked about** (issue 696). A save goes unasked
  only over the kept sculpt this one was opened from or last kept as; a file
  opened from the computer is kept as nothing yet, and one whose copy was
  deleted no longer is. Under any other name the browser is told to write
  only if the name is free, and looks in the same transaction as it writes,
  so another tab cannot come between. If it is taken, a card asks: *Replace*,
  or *Cancel*, which goes back to the name and drops what waited for the
  save. What waits for the save waits for the answer too, and two names that
  are taken are asked about one after the other.
- **Which sculpt has a name is told by its stamp** (`web::Stamp`, issue 710):
  the entry's `saved`, always later than that of what it replaced. A document
  keeps the stamp of the one it was read from or stored as, and the store
  writes over that one and no other: one another tab has kept under the name
  since is asked about.
- **A copy is the stored sculpt only while the store has it** (issue 710). A
  fetch notes how often its name had changed in the store
  (`ShelfState::changes`): a save that went through, a deletion asked for. If
  that has moved on when the copy is opened, it opens unsaved. A change made
  by another tab is not known until the next *Save*, so the sculpt may be
  marked saved here though that tab replaced or deleted it.
- **Leaving the page** with work not saved, or a stroke still being laid, makes
  the browser ask first. A page that is hidden finishes such a stroke, as it
  gets no frames to do it in (`Hani::page_hidden`, issue 669).

Seen in headless Chromium on 2026-11-26, the site from
`scripts/web-build.sh`: the starting ball kept (41,948,819 bytes in
IndexedDB), listed, opened again, downloaded from the list and by *Save to
computer* (the same 41,948,819 bytes), exported as an STL (27,127,884
bytes, "watertight"), that `.hani` opened through *Open…* and that STL
imported through *Import and replace…* (542,556 triangles, 5.6 s on one
core), and the browser asking before the page was left after a stroke and
not before it.

Seen in headless Chromium on 2026-12-24, a build of the dev profile: a
sculpt saved under the name of another, the question, Escape back to the
name with the other's bytes as they were, and *Replace*. The question fits a
window of 480 and of 320 pixels with a name of 120 letters and no space.

## The window's buttons, and a page in a webview

In a browser tab the title bar has no Minimise, Maximise or Close: the
tab is the window and has its own, and the leave warning (above) covers
unsaved work. They were there until 2026-11-27, when the maintainer found
that Close, then Discard, left the page drawing nothing: it had closed
the drawing surface inside the page, which is not a window that can be
closed.

A page hosted in a webview (a desktop shell around the web build, with no
tab) wants them, and asks:

- `?window-buttons=1` in the page's address, or
- `window.hanisculpt = { windowButtons: true }` set by the host before
  the module loads (a script the webview injects at document start).

Then the three buttons are drawn, and pressing one tells the host and
leaves the page as it is. Close asks about unsaved work first, as on the
desktop, and tells the host only once it has been saved or let go (the
leave warning is taken down at the same moment, so the host can close
the page without the browser asking again). If the page stays open, the
warning comes back with the next change. The message is
`{ source: "hanisculpt", action }`, `action` being `close`, `minimise` or
`maximise`, sent every way a webview listens:

| Host | How it hears |
|---|---|
| Any | `window.hanisculpt.onWindow(action)`, if the host set that function |
| WebView2 (Windows) | `window.chrome.webview.postMessage(message)` |
| WKWebView (macOS, iOS) | `window.webkit.messageHandlers.hanisculpt.postMessage(message)` |
| A parent page (iframe) | `window.parent.postMessage(message, "*")` |
| Any | a `hanisculpt-window` event on `window`, `detail` the action |

What the host does with it is the host's: close its window, minimise it,
maximise it. Dragging the title bar to move the window is not sent.

## Fonts

A browser has no system fonts: there are only the faces the application
bundles. Shaping text in a family or a style with no face in it panics in
cosmic-text ("no default font found"), which is how switching Help to a
page with an italic in it stopped the web version (reported by the
maintainer on 2026-11-26; seen in headless Chromium, and found by cutting
the page down until it stopped). The help pages now draw in Inter
throughout, Inter Italic is bundled for their emphasis, and in a browser
`theme::MONO` is Inter, which also brought back the scale bar's label.

## A browser with WebGPU and no adapter

Reported by the maintainer on 2026-11-26 from the published page: Chrome
had `navigator.gpu` and no adapter for it ("No available adapters"; Chrome
turns WebGPU off and on by itself on some systems). iced then fell back to
its software renderer, which failed on the same canvas: *"A canvas context
other than `CanvasRenderingContext2d` was already created"*. The page now
asks for an adapter itself before it starts the application, and with none
it says so and says what to turn on, with Haniko. Seen in headless Chromium
both ways: with WebGPU turned off the message, with it on the application.
The maintainer then had it running in Firefox once `dom.webgpu.enabled` was
on in `about:config`, which the message now says too.

## Lint

The browser build compiles paths the desktop does not, so it is linted on
its own: `cargo clippy --workspace --target wasm32-unknown-unknown` under
`-D warnings` and the page's own flags (`scripts/web-flags.sh`), in CI and in the gate, and the Pages and release builds run
with `-D warnings`. In a browser the updater's machinery is unreachable (its
entry points refuse there), so `update.rs` and `update/apply.rs` allow dead
code on that target only; natively every item in them is used.

## Not done

- **The pictures, maps and models taken in are not kept** in a browser, nor the
  slots of a decal of one's own ("What is kept between visits", above). They
  want IndexedDB, which answers later than the start asks.
- **A sculpt opened or a mesh imported** is held twice for a moment in a
  browser: the bytes picked, and what is read from them.
- **No autosave** in a browser. The warning on leaving is what there is.
- **One core.** Threads in a browser need `SharedArrayBuffer`, which needs
  the page served with cross-origin isolation headers, which GitHub Pages
  cannot set, and a nightly compiler for the atomics. Strokes on a large
  model will be slower than on the desktop.
- **WebGPU only.** There is no WebGL fallback: the renderer's storage buffers
  and limits are WebGPU's.
- **Numbers in a browser are in Inter**, not monospace, so a changing
  column of them can shift by a pixel.
- **Lines on the surface have no depth bias** in a browser (see above), so a
  ring lying exactly on the surface may break into dashes.
- **Not tried on a real graphics card**, nor in Firefox or Safari.
