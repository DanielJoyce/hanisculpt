---
name: park
description: Set unfinished HaniSculpt work aside so that another session can pick it up - checkpoint commit, push, a note of where it stands on its pull request or ticket, then remove the worktree. Use when work must stop before it is done, or when the maintainer says to park a branch.
argument-hint: <branch or worktree>
---

# Park $ARGUMENTS

Parked work must be findable and readable by a session that has none of this one's memory. On 2026-12-01 a branch was parked as a commit nobody had read, with its brief in a temporary folder that a reboot took; four days later it was cheaper to start again than to find out what it was.

1. **Find it:** `scripts/trees.sh` for the worktree and its state. If its agent is still running, ask it by SendMessage to stop at a sensible place and report where it is; wait for that.
2. **Commit what is there.** In the worktree, if anything is uncommitted: `git add -A` and a commit whose first line begins `WIP:`, saying what is done, what is half done, whether it builds, and what the next step would be. Do not tidy it into looking finished. If you did not write it, say that you have not read it. Push the branch.
3. **Write where it stands,** on its pull request if it has one and on its ticket if not (`gh pr comment` / `gh issue comment`):
   - what it was for, with the maintainer's words;
   - what is done and what is not;
   - any decision it is waiting on, and from whom;
   - how far behind `main` it is today (`git rev-list --count <branch>..origin/main`);
   - the brief it was given, in full, if that is not already on the ticket.
4. **Remove the worktree:** `scripts/trees.sh --remove <path>`. The branch stays on origin and the pull request stays open.
5. Shut down its agent if it is idle.

Say to the maintainer in two lines what was parked and what it is waiting on.
