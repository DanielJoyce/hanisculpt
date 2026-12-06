---
name: tidy
description: Clear away what finished work left behind in the HaniSculpt checkout - merged worktrees, their local branches, old build output, idle agents - and list unmerged work that has gone stale for the maintainer to decide. Use when asked to clean up, when the session-start report mentions worktrees or disk, or at the end of a queue.
---

# Tidy the checkout

1. **See what there is:** `scripts/trees.sh`. It gives each worktree a state:
   - `finished`: its commit is in `origin/main`, nothing uncommitted, untouched for an hour. It can go.
   - `fresh`: the same, but touched within the hour. An agent may have just been given it. Leave it.
   - `parked`: its commits are on origin under its own branch and not in `main`. The work is safe; only the folder would go.
   - `dirty`: uncommitted or untracked files. Look before anything else.
   - `unpushed`: commits that are nowhere but here. Look before anything else.
2. **Remove what is finished:** `scripts/trees.sh --prune`. It removes finished worktrees, deletes their local branches where all of the branch is in `origin/main`, and sweeps week-old build output from the shared build directory. It never touches the main checkout, a branch on origin, or a tree that is dirty, unpushed, parked or fresh.
3. **Agents:** ListAgents. A fixer or reviewer left idle whose pull request has merged or closed is shut down (a `shutdown_request` by SendMessage). One whose pull request is open is left.
4. **What is stale** is the maintainer's to decide, not yours. For each `parked` worktree whose last commit is three days old or more, and each `dirty` or `unpushed` one, say in a line or two: the branch, its pull request if it has one, how far behind `main` it is (`git rev-list --count <branch>..origin/main`), and what is left to do on it (the pull request's "not done", or the last commit message). Then ask once, for all of them together, which to keep, which to park (the `park` skill: the folder goes, the branch stays) and which to close.
5. Do not delete a branch on origin, close a pull request or discard uncommitted work unless the maintainer says so for that one.

End with one line: how many removed, how much disk is free, and what is waiting on the maintainer.
