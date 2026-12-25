# Changelog

What changed in each HaniSculpt build, newest first. What the next rolling beta
has that no named release has is not here yet: it is in
[`changelog.d/`](changelog.d/), a file for each entry, and the notes of the
[beta release](https://github.com/DanielJoyce/hanisculpt/releases/tag/beta)
are put together from those files.

Every green `main` produces a build, so entries stay there until a release is
made. `scripts/changelog.py release 0.N.P YYYY-MM-DD` draws that line: it puts
them here under that heading, a change after which older files do not open
first and then the highest ticket, and removes their files. A summary of the
release is then written under the heading, before the first of them: it is the
text of that release's own page. The steps are in
[`docs/RELEASING.md`](docs/RELEASING.md).

Written for someone deciding whether to download, not for someone reading the
diff. A change nobody can notice does not belong here; a change that alters
what the application does to your model does, even when it is a fix.

This file starts on 2026-08-29, the day of the first public build. For anything
before it, see the
[commit history](https://github.com/DanielJoyce/hanisculpt/commits/main).

## Unreleased

An entry goes in a file of its own, `changelog.d/<ticket>.md`: a `### ` heading and its text.
