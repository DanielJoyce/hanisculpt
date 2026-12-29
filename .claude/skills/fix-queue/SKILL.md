---
name: fix-queue
description: Work a list of HaniSculpt tickets through to merged, one at a time - a fixer agent, an adversarial reviewer, a second round, then the land skill. Use when the maintainer asks for several tickets or faults to be fixed.
argument-hint: <issue numbers, in the order to take them>
---

# Fix a queue of tickets, one at a time

The tickets: $ARGUMENTS

You are the lead. You do not write the fix. You decide what is in scope, brief a `fixer`, have its pull request attacked by a `reviewer`, send what holds the merge back, land it with the `land` skill, and start the next. `docs/AGENT-WORKFLOW.md` says why each rule is there.

## Before the first one

1. `scripts/trees.sh` and `gh pr list`. Something left from an earlier queue (an open pull request, a parked worktree, an idle agent) is finished or parked first, not worked round.
2. Read every ticket, with its comments: `gh issue view <n> --comments`. Put tickets with one cause in one pull request. Say the order and the grouping to the maintainer in a few lines and start; do not wait for an answer unless a ticket cannot be done without one.

If the queue came from the `pick` skill in this session, both steps are done: the tickets were read there, and the maintainer said yes to the order and the grouping. Do not read them again or say the order again. Take the maintainer's answers to its questions as decisions for the briefs, and begin at the first brief.

## For each ticket (or group), in order

**The machine builds three things at once** (`scripts/cargo-serial.sh`: its processors by four). So no more than three agents that build, fixers and reviewers counted together: a fourth only waits. With one build at a time and four agents, on 2026-12-22, a fixer waited 240 of its 300 minutes for the lock. Tickets on the same files go one after the other. Up to four `scout` agents may read beside them. `scripts/lock-log.sh` says who waited.

1. **Brief the fixer.** Start an agent of type `fixer` with `model: "opus"` and `isolation: "worktree"` **on the call itself**, and a name to send messages to. The definition names both too, and that is not enough: the first fixer started under it (2026-12-05, issue 301) was given a name and neither of the two on the call, was started as a teammate of the session, ran on the lead's model and was given no worktree. If the type is not found (a session that was open before `.claude/agents/` existed does not know it), start a `general-purpose` agent the same way whose prompt begins by telling it to read `.claude/agents/fixer.md` and take it as its instructions. Then look: `git worktree list` shows a worktree of its own, and the main checkout is still on your branch. Its standing rules are its own, so the brief is only what is particular:
   - the ticket numbers, and the maintainer's own words on them, quoted;
   - the branch name (`claude/<two or three words>`);
   - your decisions: what is in scope, what is not and why, which way to go where the ticket leaves a choice;
   - what a reviewer would attack first, if you can see it;
   - the attribution lines of this session for its commits and pull request.
   Post the brief as a comment on the first ticket before you start the agent, so that it outlives this session.
2. **When it reports**, read its pull request's description and skim the diff. Then start an agent of type `reviewer` (again with `model: "opus"` and `isolation: "worktree"` on the call, and by `general-purpose` reading `.claude/agents/reviewer.md` if the type is not found) with the pull request's number, the places you would push, and the attribution lines. Tell the maintainer in a few lines what the fixer says it did, marked as not yet verified.
3. **When the review is posted**, sort it:
   - what holds the merge goes back to the same fixer (SendMessage to it by name) as a second commit: the findings, the reviewer's probes, and what is NOT for this round;
   - nits and edge cases go back with it, though nothing holds the merge: they are mended in this pull request, not ticketed ("Wrap it up, do not ticket it" in `CLAUDE.md`);
   - only what is major and outside this work, or extends what the application does, is a ticket: `gh issue create`, with how it was shown;
   - a wording fault in something a user reads, you may mend yourself in a commit of words only.
4. **Second round:** send the new commit to the same reviewer (SendMessage) for a re-check limited to what changed. The second commit is gated by `scripts/gate.sh --tests NAME...`, as the first; the fixer's report quotes the line that says what was left out.
5. **A third round that still fails review** goes to a `fixer-hard` agent, not back to the same fixer: Opus at xhigh effort, started with `model: "opus"` and `isolation: "worktree"` on the call like any other, on the same branch, with the whole history of findings. A ticket whose design is the work may start with one. (The maintainer, 2026-12-24: "You might try a task with opus 5.6 xhigh instead for really hard tasks.") If that is stuck too, a Fable agent: a `fixer` with `model: "fable"` on the call. (The maintainer, 2026-11-30: "If an opus agent seems stuck then feel free to hand off to a fable instance. Especially after 3 tries.")
6. **When the verdict is merge and CI is green,** run the `land` skill on the pull request. Then the next ticket.

## What it costs

Nearly all of the tokens this loop uses are context read again: every turn of an agent reads the whole of what it has gathered so far. Measured over 2026-12-04 and 05 from the transcripts: the lead read 60 million tokens of its own context in 238 turns (about 250 thousand a turn), eleven agents read 382 million between them, and all of them together wrote under 2 million. Three fixers that ran on the lead's model by mistake, at 310 to 390 thousand a turn, were 263 million of it. So:

- The model and the size of the context are what count, not how much is written. Agents on Opus, with the window their definitions set.
- A second round goes back to the same fixer when the mend is small. When the review asks for a different design, start a fresh fixer with the findings: it reads what it needs and no more.
- Do not answer a notification that repeats one you have acted on, and do not stop to say that nothing has changed: each turn of yours reads your whole context.
- One queue, one lead session. Everything in flight is on GitHub, so the next queue starts in a new session with an empty context.

## When something stops

- **A usage limit cut an agent off:** its worktree and its transcript are kept. Look at what it left (`git status`, `git log -1` in its worktree), then SendMessage to it to carry on from there. Do not start a second agent on the same branch.
- **An agent is waiting on its own background command** for more than a few minutes after that command ended: SendMessage to it to carry on.
- **A fix turns out not to be small** (it would add a rule the maintainer ruled out, or needs a design decision): the fixer builds nothing, writes what it measured and what it would propose on the ticket, and you put the decision to the maintainer at the end. That is a good outcome, not a failed one.
- **You are at the end of your context or the session is ending:** everything in flight is already on GitHub (the brief on the ticket, the review on the pull request). Park what is not finished with the `park` skill.

## At the end

One report: what merged, what was measured, what was ticketed, what is not done and needs the maintainer's decision, and that the list of things to look at on a screen is in issue 299. Then `scripts/trees.sh` once more: nothing finished is left on disk, and no agent is left idle.
