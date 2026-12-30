<!-- SPDX-License-Identifier: AGPL-3.0-only -->

# Contributing to HaniSculpt

Thanks for your interest in HaniSculpt! A few ground rules keep the project
healthy and its licensing clean.

## License of your contributions

HaniSculpt is released under **AGPL-3.0-only** (see [`LICENSE`](LICENSE)). By
submitting a contribution (a pull request, patch, or any code or content), you
agree that:

1. Your contribution is licensed to the project and its users under
   **AGPL-3.0-only**; and
2. You grant the project maintainer (the copyright holder) a perpetual,
   irrevocable, worldwide, royalty-free right to **relicense your contribution
   under other terms**, including a commercial license.

This dual-licensing grant is what lets HaniSculpt stay fully open-source under
the AGPL while the maintainer can also offer a commercial license to
organizations that can't use AGPL software, the revenue that keeps the project
maintained. It's the same inbound-relicensable model used by projects like
GitLab and Qt. Its sibling, [SindriCAD](https://tinkeratlas.com/sindricad), uses
the same one.

You confirm you have the right to grant this (the work is yours, or your
employer has authorized it).

> This is a lightweight contributor agreement, not legal advice; a formal
> CLA/DCO document may replace this note later.

Every source file carries an `SPDX-License-Identifier: AGPL-3.0-only` header.
Add one to any new file.

## Development

Linux with a Vulkan driver is where it is developed (a software one, lavapipe,
runs the tests); Windows and macOS build too. The Rust toolchain is the one
`rust-toolchain.toml` pins, which `rustup` fetches by itself. See the
**Building** section of [`README.md`](README.md) to get started.

Then [`docs/`](docs/), for what the code does not say of itself:

- [`guidelines/`](docs/guidelines/README.md): what holds in each part of
  the code, what is already there to use, and the ticket for what is not.
- [`STUDIO-PLAN.md`](docs/STUDIO-PLAN.md): where each stage stands, what is
  still open, and the decisions, in the maintainer's words.
- [`PERFORMANCE.md`](docs/PERFORMANCE.md): the instruments, and a before and
  an after for each change made for speed.
- [`DRIVING-THE-APP.md`](docs/DRIVING-THE-APP.md): launching, driving and
  screenshotting the running application, and the traps in doing so.

Before opening a PR, `scripts/gate.sh` runs the whole gate, the browser's
clippy included. Its parts, and what it does not run:

- `cargo fmt --all -- --check`: clean.
- `cargo clippy --workspace --all-targets`: **zero** warnings. CI adds
  `-D warnings`, so a warning is a failed build there.
- `cargo nextest run --workspace`: all green. The tests run under
  cargo-nextest, each in a process of its own (`cargo install cargo-nextest
  --locked`).
- `env HANI_TEST_UINPUT=1 cargo nextest run --workspace a_virtual_` if you touched the
  pen or the puck. No test makes a device unless asked: the three that make
  a virtual pen or puck on your desktop through `/dev/uinput` skip without
  `HANI_TEST_UINPUT=1`, and say so, and still count as passed.
- `cargo bench -p hani-core` if you touched the sculpt loop. It is a **gate,
  not a report**: it exits non-zero when a frame-time budget is blown. Close
  HaniSculpt and any other GPU or CPU hog first: the fast-drag case sits at
  roughly 7.7 ms of its 8 ms budget and a busy desktop alone can fail it.

**If you changed anything you can see or click, drive it.** The tests
send the application its messages and pointer events, and none of them goes
through a compositor or looks at the whole window. This project
has shipped a green-but-dead interaction twice.
[`docs/DRIVING-THE-APP.md`](docs/DRIVING-THE-APP.md) is how to launch, drive
and screenshot the running application, and the traps section is worth reading
before you script anything.

## Things that will get a PR sent back

These are not style preferences. Each one cost real debugging time, and each is
documented where it lives:

- **`hani-core` must stay free of UI, windowing and GPU dependencies.** CI
  fails the build if `iced`, `winit`, `wgpu`, `egui`, `tauri` or
  `raw-window-handle` appear in its tree. That is what keeps the toolkit choice
  reversible.
- **Meshing goes through `Volume::mesh_brick`.** A brick needs a one-voxel halo
  from its 26 neighbours; any path that meshes without it puts a crack at every
  brick boundary. There is deliberately no public route from a `Brick` to a mesh.
- **Nothing allocates in the per-frame path**, and nothing remeshes a brick that
  was not marked dirty. Work scales with what the brush touched, never with the
  size of the model.
- **A dialog, a sculpt read or a long write goes through an iced `Task`.** The
  event loop is the thread that draws, and it is frozen by anything that
  blocks. A settings file, a few lines long, is written where it changes.
- **Anything that parses bytes from disk gets a mutation fuzz, and every fuzz
  ships a control** proving the mutants actually reached the parser rather than
  bouncing off a magic-number check.
- **Measure before you optimise, and put the number in the commit message.**
  Several plausible optimisations in this codebase were implemented, measured,
  and reverted for making things worse; they are recorded so nobody spends the
  day again.

## Reporting bugs

Every road leads to one place, this repository's
[issue tracker](https://github.com/DanielJoyce/hanisculpt/issues). The bug
button in the corner of the viewport, or **Help > Report a bug**, shows you
the whole report first, then opens a new issue in your browser with it filled
in and puts the body on the clipboard; nothing is sent until you press
GitHub's own button. **Help > Snip and report** does the same with a picture
of part of the window, and **Help > Open the issue tracker** opens the list.
For anything security-sensitive, see [`SECURITY.md`](SECURITY.md) instead.

**On Windows or macOS, include the `tablet:` and `spacemouse:` lines of
the diagnostics.**
Those backends are written and compiled but have never met hardware, so a
report saying which of "listening" or "reading" they show is the most useful
thing anyone with a tablet or a SpaceMouse can send.
