# Making a release

How a named release is made (issue 728). The maintainer, 2026-12-24, of the
proposal there: *"Yes lets do it that way, 0.1.0 first then 674."*

**A named release** is a commit that passed the whole suite on Linux, Windows
and macOS and that the maintainer chose to publish. It has a number, a page of
its own and three packages, and it stays as it is. There is no calendar: one is
made when the maintainer says so, for that version, in the conversation with
the agent that makes it. The rolling `beta` goes on beside it, a build
of every change to the code on `main`.

**Agents go as far as the draft. Only the maintainer publishes.** An agent
makes no release or tag, and never starts `release.yml` on a branch to try it.

## The number

`0.N.P`, in `Cargo.toml` and nowhere else.

| Where | Version | What moves it |
|---|---|---|
| `main` | `0.2.0-beta` while 0.2.0 is being made | the pull request that makes 0.2.0's notes: to `0.3.0-beta` |
| `release/0.2` | `0.2.0`, then `0.2.1` | a release of mends moves the last number |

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
  the summary there. It is the text of the release's page. **Until the updater
  has a line for releases it must say,** under *Know before you start*, that
  this version is offered every beta that follows (*What is not so yet*).
- **Move `main` on:** `version = "0.2.0-beta"` in `Cargo.toml`, and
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
own, and take that commit to `main` by pull request, as in *A release of mends*.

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
  commit, push, and wait for CI again. 0.1.1 will need this, since step 6 of
  0.1.0 changes `release.yml`. Where `main`'s `ci.yml` calls a script the branch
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
  summary would bring the rest of the changelog with it. For 0.1.0, it says
  that this version is offered every beta.
- Start the Linux build: sculpt, save, open, export. Take it from the list of
  files below the text: the links in the text lead nowhere before Publish.
- Press **Publish**. GitHub makes the tag then, `v0.1.0`, on the draft's commit.
  It is never moved: a mend has the next number.

A change to the text is made in `CHANGELOG.md` on the branch, and step 4 run
again: what is changed on GitHub is lost with the next draft. Take that commit
to `main` too, by pull request.

### 6. After the first one

A pull request into `main` puts 0.1.0's packages above the beta's in the README
(*Get it* and the links at the top), as
`releases/latest/download/HaniSculpt-Linux-x86_64.tar.gz` and its fellows, which
GitHub points at the newest release, and the release above the beta on the
beta's own page (`notes.md` in `release.yml`). `SECURITY.md` says which versions are
supported, and has two then. Not before Publish: the links lead nowhere until it.

## A release of mends, 0.1.1

1. Each mend goes into `main` first, with its entry, and is then cherry-picked
   to `release/0.1` with that entry's file. Nothing else goes there.
2. On `release/0.1`, `scripts/changelog.py release 0.1.1 <day>` and the summary,
   **in a commit with nothing else in it.**
3. The version `0.1.1`, in a second commit. Push both, then steps 4 and 5.
4. **Once it is published, take the first of the two to `main`,** by pull
   request: `git cherry-pick -x <the commit of 2>`. It brings the section 0.1.1
   and removes the entries' files. Without it, the beta and 0.2.0 would list
   as new what went out in 0.1.1.

If 0.2.0 is out by then, 0.1.1's section goes below 0.2.0's, since the first
section is taken for the newest release, and the maintainer leaves *Set as the
latest release* unticked when publishing 0.1.1.

## What is not so yet

- **An installed copy of a release is offered every beta that follows.** The
  updater asks the `beta` for its manifest, whichever branch a copy was built
  on. A line for each is the last part of issue 728. Until then the summary of
  a release says so, under *Know before you start*.
- **A draft's packages are not signed for the updater,** and the environment
  `release`, which has the key, is limited to `main`.
- **Whether GitHub compares a commit's workflows with `main` as it is,** or with
  where the branch left it, is not known: its reference does not say. In the
  second case a branch that took `main`'s workflows over could still be refused
  a draft. The first run for 0.1.0 shows it.
- No release has been made this way. The commands of steps 1 to 3 and of a
  release of mends were tried on a copy of the repository; the draft was not.
