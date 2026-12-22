# How work is handed to agents here

Much of HaniSculpt is now built by a lead Claude session that hands tickets
to agents, has their pull requests attacked by other agents, and merges
what survives. `CLAUDE.md` says what the maintainer permits and what the
gate is. This says what the lead's workflow is made of, where each part
lives, and why it is there. Every rule below is here because of something
that went wrong.

## The parts

| What | Where | What it is for |
|---|---|---|
| `scripts/cargo-serial.sh` | script | cargo, one build at a time on the machine and one check beside it, with the build directories worktrees share and state folders of their own for tests |
| `scripts/gate.sh` | script | the whole gate of `CLAUDE.md`, in order, with the counts; with `--changed`, the steps a change can reach; with `--tests NAME...`, the lints and the tests named |
| `scripts/gate_reach.py` | script | which steps a change can reach, by one table and `cargo metadata`; run by itself it says so and runs nothing |
| `scripts/trees.sh` | script | what each worktree is, and removing the finished ones |
| `fixer` | `.claude/agents/` | one ticket, from a reproduction to a gated pull request it does not merge |
| `reviewer` | `.claude/agents/` | tries to break one pull request, and posts what it finds on it |
| `scout` | `.claude/agents/` | answers a question by reading; builds nothing |
| `guard-bash.py` | `.claude/hooks/` | before a shell command: refuses a waiting loop, cargo outside the serial script, a bare `git stash`, a capture of the whole screen; puts a forced push, a push to `main`, or a merge whose checks are not green to the person |
| `session-report.sh` | `.claude/hooks/` | at the start of a session: says so if finished worktrees are on disk, work has gone stale or the disk is filling |
| `agent-stop.py` | `.claude/hooks/` | when an agent starts: tells it where temporary files go; when it stops: sends it back once if it is leaving uncommitted files in its worktree, or files of its own in the temporary directory or the session's scratchpad |
| `guide-on-read.py` | `.claude/hooks/` | when a file is opened: shows the design guide of its component, once to each agent of a session, and again after a compaction |
| `docs/guidelines/` | documents | a guide for each component: what is so there, what is there to use, which ticket holds what is not yet so |
| `/pick` | `.claude/skills/` | finds tickets by number, title or subject, reports what each is and whether it is ready, suggests a queue, and starts `/fix-queue` on the maintainer's yes |
| `/fix-queue` | `.claude/skills/` | the lead's loop over a list of tickets |
| `/land` | `.claude/skills/` | the merge and everything after it |
| `/tidy` | `.claude/skills/` | clears what finished work left, and lists what is stale |
| `/park` | `.claude/skills/` | sets unfinished work aside so that another session can read it |
| issue 299 | GitHub | the one list of what was merged without being seen on a screen |

The hooks are named in `.claude/settings.json`. A session that was open
before that file existed does not see them until `/hooks` is opened once
or the session is started again.

The same file sets `subagentPromptCacheTtl` to `1h`. An agent waits on the
one build lock for longer than the five minutes a subagent's prompt cache
is kept by default, and then writes its whole context again. Measured on
2026-12-18 from the transcripts of six agents at work: every cache write
at five minutes before the setting, at one hour after it, on agents that
were already running. The lead's own cache is not this setting's.

## The loop

1. The maintainer names tickets. The lead reads them, groups the ones with
   one cause, and says the order. Or the maintainer asks which to take
   (`/pick`, with numbers, words of a title, a subject or nothing): the lead
   finds and reads them, reports what each is, whether it is still so and
   whether a fixer could start on it, and suggests a queue. That is the one
   place the lead waits for an answer, and the queue starts on a yes.
2. A `fixer` takes the first: a test that fails as the maintainer saw, the
   cause, the mend, the whole gate, a pull request.
3. A `reviewer` attacks the pull request with probes of its own and posts a
   report: what holds the merge, what is a ticket, what it could not break.
4. What holds the merge goes back to the same fixer as a second commit,
   gated by `scripts/gate.sh --changed`, and the same reviewer re-checks it.
   A third failed round goes to a Fable agent.
5. `/land`: CI green on the pull request's head, a merge commit, the session's branch and `pages`
   brought forward, the on-screen checks added to issue 299, the agents
   shut down, the worktrees removed.
6. The next ticket.

State is kept on GitHub and nowhere else: the brief as a comment on the
ticket, the review as a comment on the pull request, a parked branch's
standing as a comment on either. A new session can pick up from there.

## What runs when

| When | What |
|---|---|
| while working | `scripts/cargo-serial.sh check`, a test by name |
| before a pull request opens | `scripts/gate.sh`, the whole gate, on the tree as committed |
| on a further commit | `scripts/gate.sh --changed` |
| on a further commit, where `--changed` is still the whole gate and the review touched little | `scripts/gate.sh --tests NAME...`, which says of itself that it is not the gate before a merge |
| at the merge | CI, green on the commit that is the pull request's head |

Each gate prints which it was, on a line to quote: what it was compared
with, what it left out and why. Whoever reads a pull request reads that line
and not "gate passed".

`--changed` answers for the whole branch and not for its last commit: it
compares the files as they stand with the newest commit of `main` that the
branch has in it. It fetches nothing. A `main` that has moved on since is
not in it, and is CI's to test, which builds the branch merged into `main`.
What a file that differs makes run is `ROWS` in `scripts/gate_reach.py`, the
one table of it, and for a crate `cargo metadata`'s answer to which others
need it. What no row names runs every step. Run by itself the script says
what it answers for the files as they stand, and runs nothing.

The gate's `reach` step holds that table to the crates' sources: it fails
when a path written in one leads to a file outside the crate that no row
gives to the crate, or when it cannot tell where such a path leads and no
line of `BY_HAND` says. The head of `scripts/gate_reach_test.py` says which
paths it sees, and which ways of reading a file it does not.

A gate with `--changed` or `--tests` fails if a file was written while it
ran, though it was put back; the whole gate says so and does not fail. A
file made and taken away again meanwhile is not seen by either.

## Why each rule

- **One build at a time.** On 2026-11-30 four agents and the lead compiled
  at once and took the maintainer's laptop to a load average of 57 on 12
  threads: "serial 1 at a time for anything implementing/compiling ... My
  poor laptop." It was held by a sentence in each brief, and agents still
  started builds beside one another. `cargo-serial.sh` takes a lock that
  every worktree shares, and the hook refuses cargo that does not go
  through it. Up to four agents may run at once if they only read.
- **One check beside the one build.** Until 2026-12-15 a `cargo check` or a
  clippy waited behind the same lock as everything else, and so behind
  another worktree's whole test run: minutes in which tests run and nothing
  compiles. That day six fixers were queued behind it and the maintainer
  asked: "Now is that a full build lock or on checks too? Because they only
  need full builds on tests." `check` and `clippy` now take a second lock of
  their own, at 4 jobs, and from a worktree use a second shared directory
  (`target-agents-check/`), because cargo locks a build directory for as long
  as it uses it. So an agent finds out whether its change compiles with a
  check, and takes the build lock only to run tests. Worked out, not
  measured: the 8 threads of a test run and the 4 of a check are the
  machine's 12. The first check in the new directory compiles every
  dependency's metadata once.
- **A gate runs what the change can reach.** Measured on 2026-12-22 on a
  quiet machine (issue 613): the whole gate is 1095 s, of which the core's
  tests are 375 s, the application's 561 s, the renderer's 94 s, and the
  lints, the release check and the rest the other 65 s. A change to the
  application alone paid 469 s of that for the tests of two crates it does
  not reach, on every round, holding the machine's one build lock. The table
  lets through only what it knows, and the scan of the sources is there
  because a document can be compiled into a crate: every page of
  `docs/help/` is.
- **No waiting loops.** `pgrep -f "cargo test"` matches the shell that runs
  the loop, so `while pgrep ...; do sleep` never ends. On 2026-11-30 over
  twenty were found, some eleven hours old.
- **One build directory for all worktrees** (`target-agents/`, beside the
  main checkout's own `target/`). Each worktree used to have its own, 10 to
  24 GB apiece: on 2026-12-05 thirty-one worktrees held about 390 GB and the
  disk was 96 in a hundred full. Measured that day on the maintainer's
  i7-10850H with `cargo test --workspace --no-run`: a second fresh worktree
  built in 171 s at a load average of 5, compiling the four crates of the
  workspace and nothing else, and took 18 MB of disk; the shared directory
  grew by about 2 GB. The main checkout keeps `target/`, so an editor's own
  checks there are not disturbed.
- **A shared build directory is one checkout's at a time.** The paragraph
  above used to end "the crates of the workspace are still built once for
  each worktree's path". With cargo 1.98 they are not: cargo names what it
  builds of the workspace after the crate's place in the workspace, and
  calls it fresh when no source file is newer than it. On 2026-12-15, with
  six agents taking turns in one directory, the fixer of issue 197 found its
  test run executing a test binary built from another worktree, so that
  every fault it planted seemed to go unnoticed. Shown the same day in a toy
  workspace of two worktrees: a worktree edited before the other one's build
  ran the other's code, and its `check` passed on code that did not compile.
  A gate run in that state says nothing about the branch it was run on; CI
  on the pull request was the only run that could be believed. So
  `cargo-serial.sh` now writes into each build directory which checkout
  built there last, under a lock of the directory's own, and a different
  checkout first removes the fingerprints of the workspace's own crates, so
  that cargo builds them again from its own files. The dependencies' output
  is kept, which is what the shared directory is for. What it costs: every
  change of checkout builds the workspace's crates again, which until then
  happened only when it happened to.
- **A reviewer has a worktree of its own.** While a worktree cost 20 GB and
  twenty minutes, reviewers borrowed the author's and had to leave it as
  they found it.
- **A worktree lives until its pull request merges or closes,** and `/land`
  removes it. Work that is set aside keeps its branch on origin and loses
  its folder (`/park`). Nothing removes a worktree with uncommitted files or
  with commits that are not on origin.
- **The model and the worktree are passed on the call that starts the
  agent**, as well as named in its definition. An agent started with no
  model named runs on the lead's: on 2026-12-05 six agents meant for Opus
  ran on Fable that way, and the five-hour usage limit was hit three times.
  The definitions were written to end that, and the first fixer started
  under them still ran on Fable, in no worktree of the harness's making:
  it had been given a name, was started as a teammate of the session, and
  a teammate takes neither its model nor its isolation from the
  definition (found from its transcript, and by its own report that it
  had begun in the main checkout and made a worktree for itself). With
  `model` and `isolation` on the call it is so. A session that was open
  before `.claude/agents/` existed does not know the types at all, and
  starts a `general-purpose` agent told to read the definition.
- **An agent's context is kept small.** Measured from the transcripts of
  2026-12-04 and 05: the lead and eleven agents read 442 million tokens of
  their own context again, turn by turn, and wrote under 2 million. Two
  thirds of what filled a fixer's context was whole source files read once
  (715 thousand of 1.31 million characters of tool results in one, 864
  thousand of 1.29 million in another); cargo's output was a tenth or
  less. The definitions set a window of 200 thousand tokens before an
  agent's context is summed up (the maintainer's own setting is 700
  thousand, and those fixers averaged 310 to 390 thousand a turn), and
  say to read the part of a file and not the file.
- **The rules are in the agent's definition, and the brief on the ticket.**
  Both used to be files in a temporary folder that a reboot takes. A branch
  parked on 2026-12-01 lost its brief that way.
- **The reviewer posts its own report.** Relayed through the lead it was cut
  short, and the pull request held only the lead's summary of it.
- **Take each mend out and see its test fail.** In each of the three pull
  requests of 2026-12-05 the first review found tests that passed with the
  mend removed.
- **Tests get state folders of their own.** The application's tests could
  read and delete the maintainer's real crash report and rename a real
  autosave (issue 194). `cargo-serial.sh` points the three XDG directories
  at a temporary folder for `cargo test`.
- **A run leaves nothing in the temporary directory.** On 2026-12-17 the
  tests' own folders, 2,234 of them and 8.4 GB, filled the temporary
  volume's quota, and every shell of every session failed (issue 528).
  `cargo-serial.sh` now points a run's `TMPDIR` into that same folder. The
  run's trap removes it when nothing of the run holds it any longer, and the
  next call removes the folders of runs that were killed or outlived their
  trap, knowing them by a lock their processes hold and never by age. So a
  run leaves nothing there wherever its trap or a later call runs. The
  gate's `temporary` line fails on what its runs' tests left in their
  `TMPDIR`, and notes what else appeared there during the gate. Every test
  keeps its files in a `hani_core::testing::Scratch`, removed however the
  test ends; a scan of the sources refuses any other.
- **An agent clears its own temporary files.** On 2026-12-22 the session's
  scratchpad held 5.2 GB, in memory: eight copies of test binaries that
  agents had set aside to run again, and their probe folders. The rule (use
  `.claude/scratch/` of your worktree) was in the fixer's and the reviewer's
  definitions, but Claude Code's own instructions tell every agent to always
  use the scratchpad, and nobody looked. `agent-stop.py` now gives every
  agent the rule at its start, saying which of the two holds, and at its stop
  lists what its own commands made there. It never deletes: which agent made
  a file is worked out from the commands, and can be wrong.
- **A merge is asked of the checks themselves.** On 2026-12-05 the lead
  merged pull request 300 while its "Format, lint and test" was red: it had
  watched the run through a pipe that ended in `tail` and read `tail`'s exit
  status as the run's. The failure was a property test of `main`'s own
  (issue 301) and the pull request changed no code, but that was luck. The
  hook now runs `gh pr checks` before every `gh pr merge` and puts the merge
  to the person when they are not green.
- **A ticket is read against `main` before it is picked.** A ticket here
  is often left open after the fault in its title was mended (277 stayed
  open after pull request 280 merged), and many were read from the code as
  it stood weeks before. Nearly none carries a label: of 108 open on
  2026-12-10, 19 did. So `/pick` reads what a ticket is from its title and
  body, and looks in the history and the code for whether it is still so.
  Past six tickets the reading goes to scouts, and their lines come back in
  place of the tickets: the lead's context is read again on every turn of
  the queue that follows.
- **A component's rules are shown to whoever opens its files.** The audit of
  2026-12-15 (issue 422) found the same thing written many times over: five
  writers of the sculpt field, eighteen settings readers, 68 copies of one
  test helper, most of them added by agents that each read a brief and never
  the code beside their own. The maintainer: "cook up some best practices /
  design guidelines for each major component and ensure that gets injected
  via hooks when agents read a file in the given directory", and of the
  principles, "check if what you need exists first. Check if you can cleanly
  extend existing functionality before adding something entirely new." A
  rule in a brief reaches one agent once. A guide beside the code reaches the
  lead and every agent at the moment a file there is opened, in the main
  checkout or a worktree, and is checked against the repository
  (`guide-on-read.py --check`) so that it cannot name a file that has gone.
  Claude Code's own path-scoped rules were not used: its documents say they
  load for a sibling worktree only when the session is started or moved
  there. Measured on the maintainer's machine with `time`: the hook answers
  in about 50 ms. What it adds to a context is at most 10,000 characters a
  file opened, once for each guide.
- **One list of what has not been seen on a screen.** Agents do not launch
  the application: the desktop is the maintainer's. Each pull request said
  what to look for, in its own description, and after three merges there
  were a dozen things to look at in three places.

## What it does not do

- It does not judge how a thing looks or feels. That is seen on a screen, by
  the maintainer.
- The hook is a guard against habit, not against intent: `bash -c "cargo
  test"` goes through it.
- A guide is shown, not enforced. Nothing refuses a sixth writer of the
  field: the reviewer's ninth point is what looks for one. And a file read
  with `cat` or `grep` in a shell command, not with the Read tool, shows no
  guide.
- A usage limit still cuts an agent off in the middle. Its worktree and its
  transcript are kept, and the lead sends it on when the limit has reset.
- macOS and Windows are not built by any of it (see `CLAUDE.md`).
