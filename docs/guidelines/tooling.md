---
title: scripts, CI and the agents' tools
paths:
  - scripts/
  - .github/
  - .claude/
  - docs/AGENT-WORKFLOW.md
  - docs/guidelines/README.md
---
# Scripts, CI and the agents' tools

- **One build at a time on the machine, with one check beside it.** Cargo goes through `scripts/cargo-serial.sh`, which holds a lock across every worktree; `check` and `clippy` have their own. `.claude/hooks/guard-bash.py` refuses any other way. `scripts/lock-log.sh`: who waited.
- **A build folder belongs to one checkout** and goes with it: `target/`, and `check` inside it for a worktree's checks. A `CARGO_TARGET_DIR` that is another's is refused: cargo would run its code. A worktree's gets clones of what the main checkout built from cargo's home (`scripts/seed-target.sh`): none is ours.
- **The wrapper's test** is not in the gate: `scripts/test-cargo-serial.sh`.
- **A run leaves nothing in the temporary directory, where its trap or a later sweep runs.** `cargo-serial.sh` gives a test or bench run a folder there, with the run's `TMPDIR` inside it. The run's trap removes it if nothing of the run still holds it; else, and for a run killed outright, the next call's sweep does (`run_folder_make` says how a dead run is known). The gate keeps the logs of a checkout's last gate. Its `temporary` line fails on what its own runs' tests left in their `TMPDIR`, with the names, and notes the `hani-*` entries seen beside them during the gate, which may be another worktree's (issue 528). A folder with no `owner`, of the wrapper before pull request 538, is never swept: nothing says its run has ended. CI does not count: its runner is thrown away.
- **An agent removes what it put in the temporary directory or the session's scratchpad.** `agent-stop.py` tells it so at its start (`RULE`, the rule's one home) and at its stop lists what its own commands made there. It never deletes.
- **The gate is one script and CI says the same.** `scripts/gate.sh` is run before a merge, `.github/workflows/ci.yml` by GitHub. A step added to one is added to the other in the same pull request. `gate.sh --changed` runs what `gate_reach.py` says a change reaches; `docs/AGENT-WORKFLOW.md` says when.
- **A merge into `main` that changes code, or a Help page, publishes the rolling `beta`** to every installed copy (`release.yml`): the pages of `docs/help/` are compiled in. So a pull request is one finished piece of work.
- **CI is Linux on a pull request.** macOS and Windows run on `release/**` and by hand (the maintainer, 2026-11-30: they cost 10 and 5 times the minutes). A step that would only fail there is not assumed green.
- **A check that can skip says so and is caught.** A test that needs a graphics adapter skips without one, saying so, and fails instead where `HANI_REQUIRE_ADAPTER=1`, which `ci.yml` sets for every job and `scripts/gate.sh` for every step (issue 483); a test that makes a virtual input device skips unless `HANI_TEST_UINPUT=1`, which CI sets. A step also fails when no test ran, and the renderer's when no test of `tests/offscreen.rs` ran. A new step that can pass by doing nothing gets the same.
- **A merge reads `gh pr checks <n>` on its own,** never through a pipe: on 2026-12-05 a pull request was merged on a red check because a pipeline's exit status was `tail`'s.
- **A hook is a guard against habit, and it fails open.** Each rule in `guard-bash.py` names the day and the fault that made it. If a hook throws, the command goes through: a broken guard must not stop all work. Hooks are Python with the standard library only, and answer in well under a second.
- **Waiting is not a loop.** No `sleep` or `pgrep` loops: a background command notifies when it ends.
- **The stash is shared by every worktree:** no bare `git stash`. Uncommitted work in a worktree is invisible to everyone else; `agent-stop.py` sends an agent back once to commit it.
- **The screen is the maintainer's:** no whole-screen capture.
- **What an agent is told lives in three places, each said once:** `CLAUDE.md` (what holds everywhere), `docs/guidelines/` (what holds in one component, shown by `.claude/hooks/guide-on-read.py` when a file there is first opened), and `.claude/agents/` and `.claude/skills/` (how a role works). `docs/AGENT-WORKFLOW.md` says why each part is there. A rule added to one is not repeated in another.
- **A guide is checked:** `.claude/hooks/guide-on-read.py --check` fails on a guide too long to be shown whole, with no `paths`, or naming a file that is not there. Run it after editing a guide or moving a file one names.
- **Scripts are bash with `set -euo pipefail`** (`gate.sh` leaves out `-e`, to run every step and count), and a wrapper takes the arguments of what it wraps.
