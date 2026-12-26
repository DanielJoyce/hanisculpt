# Making a release

How a named release is made (issue 728). The maintainer, 2026-12-24, of the
proposal there: *"Yes lets do it that way, 0.1.0 first then 674."*

**A named release** is a commit that passed the whole suite on Linux, Windows
and macOS and that the maintainer chose to publish. It has a number, a page of
its own and three packages, and it stays as it is. There is no calendar: one is
made when the maintainer says so, for that version, in the conversation with
the agent that makes it. The rolling `beta` goes on beside it, a build
of every change to the code on `main`, to download by hand.

**Releases are one row:** 0.1.1, then 0.2.0, then the next. The maintainer,
2026-12-25: *"Let's just shoot for simple linear releases with linear upgrades.
No fancy stuff for supporting multiple versions with updates / patches to
each."* An installed copy, one of the rolling beta too, is offered the newest
release when that is newer than itself, and nothing else (a rollback apart): a
beta made after a release waits for the next one. A fault in a release is mended
on `main` and goes out in the next one: there is no release of mends for an
older version.

**Agents go as far as the draft. Only the maintainer publishes.** An agent
makes no release or tag, and never starts `release.yml` on a branch to try it.

## The number

`0.N.P`, in `Cargo.toml` and nowhere else.

| Where | Version | What moves it |
|---|---|---|
| `main` | `0.2.0` while 0.2.0 is being made | the pull request that makes 0.2.0's notes: to `0.3.0` |
| `release/0.2` | `0.2.0` | nothing: the branch is where 0.2.0 is tested and drafted, and is not used once it is out |

So the rolling beta has the number of the release it is on the way to, and the
build number tells them apart. The maintainer, 2026-12-25: *"If it's 0.2 there is
no reason to call it beta."*

CI refuses a version the branch may not have. It does not see that `main` was
left on the version that has just been released: step 1 is where that is done.
A change after which older files do not open goes into a new N, never into a P.

## The steps, for 0.1.0

### 1. The notes and the next version, by pull request into `main`

```
scripts/changelog.py release 0.1.0 2026-12-28
```

It puts every entry of `changelog.d/` into `CHANGELOG.md` under that heading
and removes the files. Then, in the same pull request:

- **Write the summary** under the heading, before the first entry. About 1,500
  characters, for someone deciding whether to download: what it is, *Older
  files* first if there is any, then **New**, **Better**, **Fixed** and **Know
  before you start**, in bold and not as headings, since a heading would end
  the summary there. It is the text of the release's page.
- **Move `main` on:** `version = "0.2.0"` in `Cargo.toml`, and
  `cargo update --workspace --offline` for `Cargo.lock`.
- `scripts/changelog.py check` has no fault.

### 2. The branch, from that merge

```
git switch -c release/0.1 <the merge commit>
# version = "0.1.0" in Cargo.toml, then cargo update --workspace --offline
git commit -am "0.1.0"
git push origin release/0.1
```

One push with the version in it: `main`'s is refused on this branch. CI then
runs everything on three platforms.

### 3. A fault that CI finds

Mended in `main` first, by a pull request like any other, and then taken over:
`git cherry-pick -x <commit>`. Mends only: nothing new, and no change of the
file format.

If the mend has a file in `changelog.d/`, 0.1.0 is not out yet and its section
is there already, so `changelog.py release` refuses. Move the entry's text into
the section by hand, below the summary, and remove the file, in a commit of its
own, and take that commit to `main` by pull request (`git cherry-pick -x`), so
that the next release does not list it as new.

### 4. The draft

When CI is green on the branch's last commit:

```
gh workflow run release.yml --ref release/0.1
```

or, where only the REST interface is served,
`gh api -X POST "repos/{owner}/{repo}/actions/workflows/release.yml/dispatches" -f ref=release/0.1`.

It asks first whether the commit may be released (`scripts/draft_release.py`
says what is asked), builds all three packages, and makes a draft that only
those who may write to the repository can see.

**A refusal stands.** It is mended at its cause, by the steps here, or it is
reported and the work stops. Never a draft made by hand, and never a change to
the scripts, the workflow or a check to get past it. Its errors say what to do,
and two want a word here:

- **"is not as on main"** of a workflow: GitHub lets a workflow make no release
  of a commit whose `.github/workflows` differs from the default branch's.
  `git fetch origin main`, then `git rm -rq .github/workflows` (so that a file
  `main` has removed goes too) and `git checkout origin/main -- .github/workflows`;
  commit, push, and wait for CI again. 0.1.1 needed this, since `release.yml`
  was changed after 0.1.0. Where `main`'s `ci.yml` calls a script the branch
  has not got, take over the commit that brought it.
- **"There may be two drafts":** start the run again. Publish neither.

### 5. Publishing, by the maintainer

- **Only a draft from a green run.** One that was cut short can leave a draft
  without all its packages.
- **It is of the branch's last commit:** the commit at the foot of its text is
  the last one of `release/0.1`. A mend pushed later is not in the draft.
- **The page has three files,** for Linux, Windows and macOS.
- **Read the draft's text to its end:** the summary, the downloads and the
  commit, and nothing below that. A code block that is never closed in the
  summary would bring the rest of the changelog with it.
- Start the Linux build: sculpt, save, open, export. Take it from the list of
  files below the text: the links in the text lead nowhere before Publish.
- Press **Publish**. GitHub makes the tag then, `v0.1.0`, on the draft's commit.
  It is never moved: a mend is in the next release.

A change to the text is made in `CHANGELOG.md` on the branch, and step 4 run
again: what is changed on GitHub is lost with the next draft. Take that commit
to `main` too, by pull request.

### 6. After Publish

**Look that the signing is green.** In Actions, *Sign a published release* has
two runs of the name *Sign v0.1.0*: a short one on the tag, which starts the
other on `main`. The one on `main` takes the three programs out of the
published packages, puts them on the `beta` page as `update-<build>-...`, and
signs `latest.conf` there, which is what every installed copy reads. Until it
is green no copy is offered the release, and nothing else is wrong: the page
and its downloads are out.

**When it is red,** its last lines say why. Nothing was signed, unless it says
so itself.

- **GitHub did not answer, or an upload died:** *Re-run failed jobs*. It
  finishes what is left to do.
- **There is no run on `main`,** or it was cancelled: *Run workflow* on that
  page, from `main`, with the tag.
- **"is out, and ... is below it":** a newer release is out, and that is the
  one to sign. This one stays unsigned.
- **"is on the page, and ... is build":** a payload newer than this release is
  there, so the release cannot go to every copy. It takes the next number.
- **"is not attested", "not of one build", "other bytes":** what is on the page
  is not what the release workflow made. Do not sign it by hand. Find out what
  put it there; if it was not the maintainer, take the release down.

After a rollback (`SECURITY.md`, *Stopping a bad build*) do not run the signing
of the bad release again: it would offer it once more. And edit the older
release's page, *Set as the latest release*: the README, and every copy that is
offered the rollback, lead to `releases/latest`.

No link has to be changed. The README (*Get it* and the links at the top), the
beta's own page (`notes.md` in `release.yml`) and `SECURITY.md` point at
`releases/latest`, which GitHub takes to the newest release: look that it does.

Two of them also say that the beta does not open a project saved in any 0.1
release: the README under *Get it*, and the top of the beta's page. That goes,
by pull request into `main`, once 0.2.0 is the newest release.

## What is not so yet

- **The signing has not run for real.** `scripts/test-sign-release.sh` goes the
  whole way on a toy release, from the packages to the signed manifest. The
  start by GitHub at a real Publish is seen first at 0.2.0.
- **0.1.0 and 0.1.1 cannot be signed this way:** their packages were made
  before the drafts were attested. Nobody is offered them.
- **The first signed release cannot be rolled back:** there is no signed one
  before it to go back to. Until there is a second, a bad release is stopped by
  taking its signature away, the first mechanism of `SECURITY.md`.
