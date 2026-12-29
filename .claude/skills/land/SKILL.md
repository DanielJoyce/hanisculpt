---
name: land
description: Land one reviewed HaniSculpt pull request - check CI, merge with a merge commit, fast-forward, publish pages, add its on-screen checks to the running list, shut down its agents and remove its worktree. Use when a pull request's review says merge.
argument-hint: <pull request number>
---

# Land pull request $ARGUMENTS

Landing is the merge AND the tidying after it. A pull request is not landed while its worktree is on disk or its reviewer is still idle.

## Before the merge

1. **The review says merge**, for the commit that is now the head: `gh pr view $ARGUMENTS --json headRefOid,comments`. A commit pushed after the review (other than words only) wants a re-check first.
2. **CI is green on that commit:** `gh pr checks $ARGUMENTS`, run on its own and not through a pipe, so that its exit status is the checks' own: 0 is green, 8 is still running, 1 is red. The merge is on CI's green for the head, whatever the last local gate left out. (On 2026-12-05 pull request 300 was merged on a red check: the lead had watched the run through `| tail` and read `tail`'s exit status. A hook now asks the person before any merge whose checks are not green.) If "Format, lint and test" failed, read why (`gh run view <id> --log-failed`). A failure in a test the pull request does not touch may be run once more (`gh run rerun <id> --failed`); say on the pull request which test it was, and add the sighting to its ticket or open one. A second failure is a fault to find, not to run again.
3. **Everything found is dealt with:** the review's nits and edge cases are mended in this pull request, each of its few tickets is filed ("Wrap it up, do not ticket it" in `CLAUDE.md`), and every "not done" of the description is said to the maintainer.
4. A merge into `main` that changes code publishes the rolling `beta` to every installed copy. If the pull request is one finished piece of work, go on. If it is not, it does not merge.

## The merge

```
gh pr comment $ARGUMENTS --body-file <a short note: the verdict, what was ticketed, what was not run (macOS, Windows), that no one has seen it on a screen>
gh pr merge $ARGUMENTS --merge
git fetch origin
git merge --ff-only origin/main        # on the session's branch, in the main checkout
git push origin <the session's branch>
git push origin origin/main:refs/heads/pages
```

A merge commit, not a squash and not a rebase. End the comment with this session's attribution lines.

## After the merge

1. **The list of things to look at on a screen** is issue 299. Add a section for this pull request: one `- [ ]` line for each thing the maintainer should do and see, taken from the description's "not seen on a screen" and from the review, each a thing to do and what should happen, with the ticket number where one covers it. Edit the issue's body (`gh issue view 299 --json body -q .body`, add the section at the end, `gh issue edit 299 --body-file`). Do not put it in a comment: the body is the one list.
2. **Shut down the agents of this pull request** that are still idle (a `shutdown_request` by SendMessage to the fixer and the reviewer by name). They are not needed once it has merged.
3. **Remove its worktrees:** `scripts/trees.sh --remove <path>` for the fixer's and the reviewer's (`git worktree list` shows them). It refuses a tree with uncommitted files or unpushed commits: look at what is there before anything else.
4. **Check `main`:** the run of CI on the merge commit (`gh run list --branch main --limit 3`). If it is red, say so to the maintainer and find out why before the next pull request lands on top.
5. `scripts/trees.sh --no-fetch --brief` prints nothing when all is tidy.

Say to the maintainer, in a few lines: what merged, what to look for on a screen, what was ticketed.
