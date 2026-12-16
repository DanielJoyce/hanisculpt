# Design guides, a component each

What holds in one part of the code: what is so there, what is already
there to use, and which ticket holds what is not yet so. What holds
everywhere is under "Design principles" in [`CLAUDE.md`](../../CLAUDE.md).

Asked for by the maintainer on 2026-12-15, after the audit of issue 422
found the same thing written five and eighteen times over: *"cook up some
best practices / design guidelines for each major component and ensure
that gets injected via hooks when agents read a file in the given
directory."*

| Guide | Shown when a file is opened under |
|---|---|
| [`core.md`](core.md) | `crates/hani-core/` |
| [`brush.md`](brush.md) | the sculpt brushes and the mask: the engine's `brush/` and `mask/`, and the application's `app/strokes.rs` and `app/studio.rs` |
| [`paint.md`](paint.md) | `paint.rs`, `paint/`, `colour.rs`, and the application's paint tools |
| [`formats.md`](formats.md) | the engine's `io/` (the project file, import, export), and the application's opening and saving |
| [`app.md`](app.md) | `crates/hani-app/` |
| [`ui.md`](ui.md) | `ui.rs`, the panels, the tabs, Preferences, Help |
| [`settings.md`](settings.md) | every module that reads or writes a settings file, a brush, a rack or the library |
| [`input.md`](input.md) | `crates/hani-evdev/`, the application's `devices/` (the pen, the tablet, the SpaceMouse), touch |
| [`gpu.md`](gpu.md) | `crates/hani-gpu/`, `viewport.rs`, meshing |
| [`tests.md`](tests.md) | `tests/`, `benches/`, `*_tests.rs`, the shared test helpers, regression seeds |
| [`tooling.md`](tooling.md) | `scripts/`, `.github/`, `.claude/` |
| [`docs.md`](docs.md) | `docs/`, the README, the CHANGELOG |

## How a guide reaches a reader

`.claude/hooks/guide-on-read.py` is a hook on Read, Edit, Write and
NotebookEdit. When the lead or an agent first opens a file, the guides
whose `paths` the file falls under are put into its context, the most
particular first, once for that agent in that session and again after a
compaction. A file in a worktree is matched by its path inside the
worktree, against that worktree's own guides, since a guide's `paths` are
the layout of the tree beside it; a worktree cut before there were any
guides is shown the session's.

Claude Code's own path-scoped rules (`.claude/rules/` with `paths:`) were
looked at first and not used: its documents say they load for a sibling
worktree only when the session is started or moved there, and every fixer
and reviewer here works in one.

## Writing one

A guide is a markdown file here that begins:

```
---
title: the sculpt brush engine
paths:
  - crates/hani-core/src/brush.rs
  - crates/hani-core/src/brush/
---
```

A path ending in `/` is everything under that folder; any other is a file
by name or by glob, in which `*` crosses folders.

- **Under 4,500 characters.** A hook may add 10,000 characters, and a file
  is often under two guides. What does not fit is cut, so it is kept short
  enough not to be.
- **What is so, not what to feel.** Name the function, the file and the
  ticket. "Use `mask::free`" and not "avoid duplication".
- **Each rule has its reason from this code:** the fault it cost, with its
  issue number, or the maintainer's words with their date.
- **For what is not yet so, cite the ticket,** and rewrite the sentence when
  the ticket lands. A pull request that closes a ticket a guide cites
  changes the guide.
- **A rule that holds everywhere goes in `CLAUDE.md`,** not in twelve
  guides.
- **A long list of `paths` is a fault in the code, not in the guide.**
  Files that share a guide share an idea, and belong in one module named
  for it: then the guide has one path. The maintainer, 2026-12-15: "let's
  ensure related modules are nested together in a module that models
  their semantic grouping."

`.claude/hooks/guide-on-read.py --check` reads every guide and fails on one
that is too long, has no `paths`, has a path nothing falls under, or names
a file that is not in the repository. `--which <path>` says which guides a
path falls under.
