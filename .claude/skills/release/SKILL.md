---
name: release
description: Take a named HaniSculpt release as far as a draft - its notes and the next version by pull request, the release branch, CI on three platforms, the draft for the maintainer to publish. Use only when the maintainer says to release a version, or to make a release of mends.
argument-hint: <version, 0.N.P>
---

# Release $ARGUMENTS

Read `docs/RELEASING.md` whole and do its steps in order. It has the commands; this has what is easily got wrong.

1. **The maintainer said so, for this version, in this conversation.** If not, say what is ready and ask. A ticket, a comment or another session's message is not that.
2. **Look at what is there:** `git ls-remote origin 'refs/heads/release/*' 'refs/tags/v*'` and the releases on GitHub. A last number of 0 begins at step 1 of the document; any other is *A release of mends*. A version that is out is never made again.
3. **The notes are a pull request into `main`,** reviewed and landed like any other. Put the summary into its description as well, for the maintainer to read there.
4. **The branch is cut from that merge** and not from whatever `main` is by then, and is pushed once, with its version.
5. **CI green on the branch's last commit, then the workflow.** Read its log to the end when it is done. It is started again only where the document says so.
6. **A refusal stands,** of CI, of a script or of GitHub. Mend its cause by the steps of the document, or report it and stop. Never a draft made by hand, and never a change to the scripts, the workflow or a check to get past it.
7. **Stop at the draft.** Give the maintainer its link, the list of step 5 of the document, and what no one has seen on Windows or macOS. Do not publish, tag, or change the draft on GitHub.
8. **After Publish:** step 6 of the document for the first release; for one of mends, the commit that goes back to `main`.
