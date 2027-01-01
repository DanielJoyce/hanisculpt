# Working in this repository

Notes for Claude sessions on HaniSculpt (`DanielJoyce/hanisculpt`): a
voxel sculpting and painting application in Rust, for the desktop and the
browser. It began as a fork of `MakerViking/brokkrsculpt`; the maintainer
severed the two on 2026-11-26. The design, the state of each stage and
what was measured are in [`docs/STUDIO-PLAN.md`](docs/STUDIO-PLAN.md):
read its "Where it stands" table first.

In this file, in order: how to design a change (the principles, and the
guide each component has), what the maintainer permits, how work goes in,
the gate, how it is tested, and the house style.

## Design principles

Asked for by the maintainer on 2026-12-15, the first two in these words:
*"check if what you need exists first. Check if you can cleanly extend
existing functionality before adding something entirely new."* The audit
of issue 422 is what it costs not to: five writers of the sculpt field
that each honour a different set of features, eighteen hand-written
settings readers, 68 copies of one test helper. Each principle below is
there because of something in that audit.

1. **Check that what you need exists first.** Search for the idea, not
   for the name you would have given it: the component's guide, the
   module's neighbours, `crate::ui`, `app/test_support.rs`,
   `hani_core::testing`, `paths.rs`. Say in the pull request what you
   looked for and what you found.
2. **Extend what is there before adding something new.** If something
   near exists, extend it cleanly: a parameter, a variant, a row of its
   table. If it is the wrong shape to extend, reshape it first, in a pull
   request that moves and does not change. A second path beside the
   first needs a reason, said in the pull request, and a ticket to make
   the two one.
3. **Each rule has one home.** A formula, a range, a default, a list of
   cases is written once and asked for everywhere else. Where the
   compiler can be made to ask (an exhaustive match, a type), it is, in
   place of a list someone must remember to add to.
4. **A feature is whole, on every surface it touches, in one pull
   request.** Every brush path and paint tool, every workspace, undo,
   save and open, a preset, the kept setting with its control, the
   browser build, Help. Each honours it, or says that it does not and
   shows so (a control greyed, a line in the pull request). A control
   that is live and read by nothing is a fault.
5. **What is removed is removed whole.** With its data, its readers, its
   tests and its documents; no dead code kept in case. And nothing is
   kept for compatibility. The maintainer, 2026-12-15: *"we have no
   users, no customers, you own the code base, and its totally
   greenfield. So be thorough in your cleanup and refactoring."* No
   reader of an old file, no migration of an old key, no shim.
6. **A type before a convention.** A state that cannot happen cannot be
   written: an enum in place of several flags, a typed outcome or
   refusal in place of a string, one struct in place of fields that
   travel together.
7. **Every change to the document is recorded, and every file is written
   safely.** A body is changed through the door that records it for undo
   and marks it for the remesh; one gesture is one undo entry. A file is
   written whole and renamed into place, and only files this code wrote
   are ever deleted.
8. **Each layer knows only what is below it.** The engine (`hani-core`)
   knows nothing of the application, the interface or the words on a
   status line. The renderer (`hani-gpu`) knows no toolkit. The
   application has the words, the files and the platform, and what
   differs between the desktop and the browser sits behind a seam, not
   in a feature.
9. **The least that does it.** No option nobody asked for and no
   abstraction for a second user that has not come. When the second
   user does come, it uses what the first made and does not copy it.
10. **A test states a rule and can fail.** At the cheapest level that
    states it, with the shared helpers, and seen to fail with its mend
    taken out. Then it is looked at on a screen.
11. **Measure; do not guess.** A number is measured, and says with what,
    or is arithmetic, and says so. A feature that is right may land at
    up to 15 to 20 ms a stamp or a frame, and the rest of its cost is a
    ticket.
12. **Leave it better, and wrap it up.** The code is ours to
    restructure where that makes it better. The nits and edge cases met
    on the way are mended in the same pull request, and a ticket is the
    exception ("Wrap it up, do not ticket it", below). Every pull
    request ends with what is not done.

## A guide for each component

What holds in one part of the code is in
[`docs/guidelines/`](docs/guidelines/README.md): what is so there, what
is already there to use, and which ticket holds what is not yet so.

| Guide | For |
|---|---|
| `core.md` | the engine, `crates/hani-core/` |
| `brush.md` | the sculpt brushes, strokes, the mask, symmetry |
| `paint.md` | paint: layers, the paint tools, finishes |
| `formats.md` | the project file, import and export |
| `app.md` | the application, `crates/hani-app/` |
| `ui.md` | panels and controls |
| `settings.md` | settings, brushes, racks, the library: what is kept between runs |
| `input.md` | the pen, the tablet, the SpaceMouse, touch |
| `gpu.md` | the renderer, `crates/hani-gpu/` |
| `tests.md` | tests, benches and their helpers |
| `tooling.md` | `scripts/`, CI and `.claude/` |
| `docs.md` | documents and prose |

A hook (`.claude/hooks/guide-on-read.py`) puts a guide into the context
of the lead or of an agent the first time it opens a file the guide
covers, so a guide need not be asked for. Read the guide for a component
before designing a change to it, and bring it up to date in the same
pull request when the change makes one of its sentences untrue.
`.claude/hooks/guide-on-read.py --check` says whether every guide still
names files that exist.

## Standing permission from the maintainer

Given by the maintainer (DanielJoyce) in conversation, first on 2026-11-23
and again on 2026-11-24, in these words: *"You have full remit to merge
PRs and continue."* Earlier: *"You have my permission to drive this to
completion. Create and merge prs yourself. You are the primary owner of
this code base right now."*

What that covers, as it has been used:

- Opening pull requests into **`main`** and merging them, without asking
  first, once the gate below has passed. Given by the maintainer on
  2026-11-26: *"You have my full permission to merge to main and publish
  on pages too."*, and then *"Let's switch to main trunk development.
  Studio branch can be retired going forward."* Until then pull requests
  went into `feature/studio`, which is retired: nothing more goes into it.
- Publishing to GitHub Pages by fast-forwarding the **`pages`** branch to
  `main`.
- Carrying on to the next stage of the plan without waiting for a reply.

## Run every task to completion

Said by the maintainer on 2026-11-26: when given tasks, run each one to
completion instead of pausing or stopping. In practice:

- A request with several tasks in it is worked through in order, each one
  built, gated, merged and written up, and then the next, in the same
  session, without stopping between them to report or to ask whether to
  go on.
- Do not stop to ask a question that a sensible default answers. Pick the
  default, say which in the pull request, and carry on.
- Report once, at the end, with what was built, what was measured and
  what is not done.
- Stop early only for what the standing permission above does not cover,
  or for a refusal from a tool or the environment that cannot be worked
  round in a permitted way. Say which, and finish everything else first.

## Wrap it up, do not ticket it

Said by the maintainer on 2026-12-29: *"when fixing tickets, fix nits or
edge cases as well, try to wrap everything up as opposed to filing
additional tickets. Only file a extra ticket if you encounter something
major outside the scope of the current work ( Wow, this should really be
fixed ), or if the work needed is more than just a nit or edge case but is
an actual extension of functionality."* In practice:

- A nit, an edge case, a missing test, a wrong comment or a stale sentence
  found while a ticket is worked, by its author or by its reviewer, is
  mended in that pull request, though it was on `main` before.
- Before a ticket is called done, the other roads to the same complaint are
  walked and mended with it, so that it closes whole.
- A new ticket is for two things only: something major outside the work in
  hand, or work that extends what the application does. The pull request
  says which of the two it is.
- What is neither mended nor worth a ticket is one line under "not done" in
  the pull request, and is left there.

What it does not cover, and still wants asking:

- Anything on `main` other than merging pull requests into it as above:
  no commits pushed to `main` itself, and no changes to its settings.
- Force pushes, history rewrites, deleting branches or files that are not
  this work's own.
- Removing a feature the maintainer has said to keep. (Filament painting
  was one, said on 2026-11-23; on 2026-11-25 the maintainer asked for it
  to be removed: *"Remove the filament painting, we don't need it."*)

## How the work goes in

1. Commit on the session's branch.
2. Open a pull request into `main`.
3. Merge it with a merge commit (not squash, not rebase).
4. Fast-forward the session branch to `main` and push it.
5. Fast-forward `pages` to `main`
   (`git push origin origin/main:refs/heads/pages`), which builds and
   publishes the web version.

A merge into `main` that changes code also publishes the rolling `beta`
build (`.github/workflows/release.yml`), a download that no installed copy
is offered. One that changes only documents does not. Copies are offered
named releases only, and a merge never makes one: a release is cut when the
maintainer says so ([`docs/RELEASING.md`](docs/RELEASING.md)). A release is
cut from `main`, so a pull request into `main` is one finished piece of
work, gated, never a part of one.

One stage of the plan a pull request. Keep `docs/STUDIO-PLAN.md` and the
README current in the same pull request as the code.

## The gate before a merge

- `python3 .claude/hooks/guide-on-read.py --check` (every guide under
  `docs/guidelines/` still names files that exist)
- `cargo fmt --all -- --check`
- `RUSTFLAGS="-D warnings" cargo clippy --workspace --all-targets`
- `RUSTFLAGS="-D warnings $(scripts/web-flags.sh)" cargo clippy --workspace --target wasm32-unknown-unknown`
  (the browser build; `rustup target add wasm32-unknown-unknown` once)
- the gate's `instruments` step: `scripts/instruments_test.py` (each ignored
  test and each bench is named in a document)
- its `platforms` step: `scripts/clippy-platforms.sh` (clippy for Windows and
  for macOS, which links and runs nothing)
- its `docs` step: `cargo doc` of every crate, private items and all, where a
  warning fails, a broken link most of all
- `cargo nextest run -p hani-core` (the dev profile, where contracts and
  debug assertions are live)
- `cargo nextest run -p hani-gpu`, which fails if a render test finds no
  graphics adapter (`HANI_REQUIRE_ADAPTER=1`), or if no test of
  `tests/offscreen.rs` passed
- `cargo nextest run -p hani-app`

The tests run under cargo-nextest (`cargo install cargo-nextest --locked`),
each in a process of its own: `.config/nextest.toml`.

**No run fails fast.** Said by the maintainer on 2026-12-30: *"tests should
never fail fast."* Every test runs to its end whatever failed before it
(`fail-fast = false`), the gate runs every step and reports them together,
CI's checks each run whatever check failed before them (its `Ready` step),
and neither matrix stops a platform for another's failure.

`scripts/gate.sh` runs all of it in order, with a release check of the
tests besides, and prints the counts. A test step that ran no test at all
fails.

Who runs what, approved by the maintainer on 2026-12-23: here, what is cheap
and the tests of the modules a change touches; on GitHub, everything. So
before a pull request, and on each further commit, it is
`scripts/gate.sh --tests NAME...`, with the modules touched for names: the
formatting, the guides, clippy on the whole workspace and for the browser,
and those tests. The gate before a merge is CI, green on the very commit
that is merged. A change to how things are built or to the gate itself
(`Cargo.toml`, the toolchain, `.github/`, the gate's scripts), and one with
no test to name, takes `scripts/gate.sh --changed`: the steps of this list
that the files which differ from `main` can reach, and all of them for
anything it does not know.

In a Claude session a push waits for the formatting, the dashes and the
guides, which a hook checks in about three seconds. There cargo builds and
tests go through `scripts/cargo-serial.sh` (the same arguments), which lets
a few builds run at once, each with a share of the machine, with one check
or clippy beside them; a hook refuses them otherwise. How work
is handed to agents, reviewed, landed and tidied away is in
[`docs/AGENT-WORKFLOW.md`](docs/AGENT-WORKFLOW.md).

One `update::apply` test in the application
(`a_read_only_directory_is_refused_with_something_a_user_can_act_on`)
fails when the tests are run as root, which a cloud container does. It is
not this work's.

CI runs Linux only on a pull request and on `main`. Said by the maintainer
on 2026-11-30: *"We are probably running out of mac runner minutes. Same
with windows they eat up our minutes at 10x and 5x respectively. Kill them
both for now. We will switch to trunk based development with release
branches where we run the full suite."* So the macOS and Windows jobs of
`.github/workflows/ci.yml` run on a push to `release/**` and when the
workflow is started by hand, and the rolling `beta` packages Linux alone
unless `release.yml` is started by hand with all platforms ticked. A fault
only those two platforms show is found at the release branch: say in a
pull request what of it was not run there.

## How it is tested

Decided by the maintainer on 2026-11-23: **no mutation testing.**

- Contracts, with the `contracts` crate (`debug_requires`,
  `debug_ensures`), on what a function needs and promises.
- Property tests, with `proptest`, where a rule holds for any input.
  Regression seeds under `proptest-regressions/` are committed.
- Integration tests that drive the application by its messages and
  pointer events.
- Unit tests on worked fixtures where they say something.

Then look at it on a screen. Several faults in the plan were found only
that way. `docs/DRIVING-THE-APP.md` says how; in a container, Xvfb and
`xdotool` move the pointer and the wheel, and pass keys once the window has
the focus.

## Performance work

Tracked in issue 62 and written up in
[`docs/PERFORMANCE.md`](docs/PERFORMANCE.md): the instruments, the machine
the numbers are from, and a before and an after for each change. A change
made for speed quotes both, from `what_a_stroke_costs` or a bench, and says
when the build machine could not measure it (it has no graphics card).

**The engine first, then the operation.** Asked for by the maintainer on
2026-12-23: *"When trying to optimize a brush/operation, examine if engine
improvements first would benefit everyone"*. So before a brush or an
operation is made quicker:

1. Find where its time goes, by measuring: copying, visiting voxels that do
   not change, remeshing bricks that did not, holding the drawing thread, or
   its own arithmetic.
2. If it is one of the first four, other operations very likely pay it too.
   Look for them, and mend it where they share it, with this operation as
   its first user. Issue 667 holds that work, its order and what is already
   shared.
3. If it is the operation's own arithmetic, mend it there.
4. Say in the pull request which it was and what showed it. A mend made in
   one operation for a cause that others share needs a reason, and a ticket
   to share it.

## House style

- **The interface is controls, not prose.** Said by the maintainer on
  2026-11-24, of a block that explained its own rows and said where its
  files are kept: *"Remove the extra text telling me where brushes or
  stored or anything like that in the UI. Keep ui clean. If we need this
  info then let's add a help/doc ticket."* No captions that explain a
  control, no paths, no "this is kept in". A label, a placeholder and a
  status line after an action are what a panel says. What a user may
  need to know beyond that goes in the documents, with a ticket.

- **No extraneous text in the UI.** Said by the maintainer on 2026-11-28:
  explanations of what a field is or does go either in a tooltip or in
  Help. On screen, a control has its label, its value and its unit, and a
  panel has a heading and a status line after an action; nothing more. A
  sentence that explains, a hint under a field, a note of where something
  is kept: a tooltip (`crate::ui::tip`, or a number's `.tip`), or a page of
  `docs/help/`.

- **Every setting kept in a file is editable in the UI.** Said by the
  maintainer on 2026-11-28. Whatever the application writes to a settings
  file under the configuration or data directory has a control that
  changes it: in Preferences, or beside the tool it belongs to, or both.
  A new setting that is kept comes with its control in the same pull
  request, and one that is not kept says so in the pull request.

- No em-dashes in prose, comments, documents or commit messages.
- An `SPDX-License-Identifier: AGPL-3.0-only` header on every new source
  file.
- New features go in modules of their own. Decision D6 of the plan
  ("add, do not modify") also kept upstream's files from being
  restructured, for the sake of merging from upstream. The fork was
  severed on 2026-11-26, and the maintainer retired that half on
  2026-11-27: *"retire d6 and break up app."* The code is ours:
  restructure it where that makes it better, in a pull request that
  moves and does not change, and make a change for speed in whichever
  file it belongs.
- A number is either measured, and says with what, or is arithmetic, and
  says so. Do not write "measured" for something worked out.
- Commit messages are long and say what was tried and dropped, what a
  test or a screen found, and what is not done.
- Say what is not done. Each stage in the plan ends with it.
