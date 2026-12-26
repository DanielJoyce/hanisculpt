#!/usr/bin/env python3
# SPDX-License-Identifier: AGPL-3.0-only
"""The draft of a named release, which `release.yml` makes on a branch
`release/0.N` (issue 728).

    scripts/draft_release.py check          whether this commit may be released
    scripts/draft_release.py make FOLDER    ask that again, and make the draft
                                            with the three packages of FOLDER

For the workflow alone: GitHub says there which repository, branch and commit
it is (GITHUB_REPOSITORY, GITHUB_REF, GITHUB_SHA), and `gh` has a token.

**A commit may be released** when it is the last of its branch, its version is
one the branch may have, the changelog has no fault, a summary for it and no
entry left over, its workflows are those of `main`, CI passed on this very
commit on this branch, which is where it runs on all three platforms, and the
version is not out: no tag and no published release of that name.

**The workflows,** because GitHub's reference for making a release says that a
commit which adds or modifies a file of `.github/workflows/` relative to the
default branch needs a token that may change workflows, a draft no less, and
that the token of a workflow never may. Asked before the build, and not found
out after it.

**The release is a draft,** seen by those who may write to the repository.
The tag is made when the maintainer presses Publish, and not here.

**Its name is `v` and the version, and nothing here names another.** The
rolling beta is the business of another job of the workflow, which runs on
`main` alone.

A draft of the same version is taken away once the new one is made, so that a
draft always has the packages of one run and its text is what the changelog
says, and one that cannot be made costs nothing that was there. A change to the
text is made in CHANGELOG.md, and not on GitHub.
"""

import json
import os
import subprocess
import sys
import tempfile

sys.dont_write_bytecode = True
import changelog

BRANCHES = "refs/heads/"
WORKFLOWS = ".github/workflows"
# The packages, by the names that `release.yml` gives them.
PACKAGES = {
    "HaniSculpt-Windows-x86_64.zip": "**Windows** (64-bit)",
    "HaniSculpt-macOS-arm64.zip": "**macOS** (Apple silicon)",
    "HaniSculpt-Linux-x86_64.tar.gz": "**Linux** (64-bit)",
}


class Refused(Exception):
    """Why there is no draft, in words for the log."""


def gh(*arguments: str) -> str:
    done = subprocess.run(["gh", *arguments], stdout=subprocess.PIPE, text=True)
    if done.returncode != 0:
        # Not to be told from "there is none" by a guess: whatever could not be
        # asked refuses the release.
        raise Refused(f"`gh {' '.join(arguments[:3])}` failed")
    return done.stdout


def asked(path: str, kind: type):
    """GitHub's answer, which is to be of that kind: `{}` or `null` is not
    "there is none"."""
    answer = json.loads(gh("api", path))
    if not isinstance(answer, kind):
        raise Refused(f"GitHub's answer to {path} is no {kind.__name__}")
    return answer


def release_version(root: str, branch: str) -> str:
    """The version this branch releases. Only a release branch has one."""
    version = changelog.version_of(root)
    if not branch.startswith("release/"):
        raise Refused(f"{branch} is no release branch")
    if wrong := changelog.version_fault(version, branch) or "; ".join(changelog.faults(root)):
        raise Refused(wrong)
    if left := changelog.names(root):
        raise Refused(f"{left[0]} and any beside it are in no release: scripts/changelog.py release {version}")
    return version


def ci_fault(repository: str, branch: str, commit: str) -> str | None:
    """CI's last run of this commit on this branch. A run for a pull request
    is not asked: it leaves Windows and macOS out."""
    path = f"repos/{repository}/actions/workflows/ci.yml/runs?head_sha={commit}&branch={branch}&per_page=100"
    runs = [run for run in asked(path, dict)["workflow_runs"] if run["event"] in ("push", "workflow_dispatch")]
    if not runs:
        return f"CI has not run on {commit} on {branch}"
    last = max(runs, key=lambda run: run["run_number"])
    if last["status"] != "completed":
        return f"CI is not done with {commit}: {last['html_url']}"
    if last["conclusion"] != "success":
        return f"CI did not pass on {commit}: {last['html_url']}"
    return None


def commit_fault(repository: str, branch: str, commit: str) -> str | None:
    """An old run that is started again has its old commit."""
    last = asked(f"repos/{repository}/git/ref/heads/{branch}", dict)["object"]["sha"]
    if last != commit:
        return f"{commit} is not the last commit of {branch}, which is {last}"
    ours, theirs = (
        {file["path"]: file["sha"] for file in asked(f"repos/{repository}/contents/{WORKFLOWS}?ref={at}", list)}
        for at in (commit, "main")
    )
    if other := sorted(path for path in ours | theirs if ours.get(path) != theirs.get(path)):
        return (
            f"{', '.join(other)} is not as on main, and GitHub makes no release of such a commit for a workflow: "
            f"bring {WORKFLOWS} of {branch} up to date with main's"
        )
    return None


def releases_named(repository: str, tag: str) -> list:
    """The releases of that name, drafts too where the token may see them."""
    found, page = [], 1
    while there := asked(f"repos/{repository}/releases?per_page=100&page={page}", list):
        found += [release for release in there if release["tag_name"] == tag]
        page += 1
    return found


def drafts_to_replace(repository: str, tag: str) -> list:
    tags = asked(f"repos/{repository}/git/matching-refs/tags/{tag}", list)
    there = releases_named(repository, tag)
    if any(ref["ref"] == f"refs/tags/{tag}" for ref in tags) or any(not it["draft"] for it in there):
        raise Refused(f"{tag} is out already: a mend is in the next release")
    return [release["id"] for release in there]


def perhaps_two(why: Exception, tag: str) -> str:
    """`gh` leaves a draft whose packages did not all go up."""
    return f"{why}. There may be two drafts of {tag}: start this run again, and publish neither"


def take_away(repository: str, tag: str, draft: int) -> str | None:
    """By its number, and asked for again just before: the maintainer may have
    published it since. Says why it is left, if it is."""
    path = f"repos/{repository}/releases/{draft}"
    try:
        now = asked(path, dict)
        if not now["draft"] or now["tag_name"] != tag:
            return f"the draft {draft} of {tag} has been published or renamed: it is left, beside the new draft"
        gh("api", "-X", "DELETE", path)
    except (Refused, ValueError, KeyError) as why:
        return perhaps_two(why, tag)
    print(f"draft_release: took away the draft {draft} of {tag} that was there before")
    return None


def page(root: str, repository: str, version: str, commit: str) -> str:
    """The summary, the downloads, and the commit."""
    at = f"https://github.com/{repository}/releases/download/v{version}"
    rows = "".join(f"| {what} | [{name}]({at}/{name}) |\n" for name, what in PACKAGES.items())
    return (
        f"{changelog.summary(root, version)}\n"
        f"## Download\n\n| | |\n|---|---|\n{rows}\n"
        f"---\nBuilt from `{commit}`.\n"
    )


def main(root: str, arguments: list) -> int:
    match arguments:
        case ["check"]:
            folder = None
        case ["make", folder]:
            pass
        case _:
            print(__doc__, file=sys.stderr)
            return 64
    repository, commit = os.environ["GITHUB_REPOSITORY"], os.environ["GITHUB_SHA"]
    ref = os.environ["GITHUB_REF"]
    try:
        if not ref.startswith(BRANCHES):
            raise Refused(f"{ref} is no branch")
        branch = ref.removeprefix(BRANCHES)
        version = release_version(root, branch)
        tag = f"v{version}"
        text = page(root, repository, version, commit)
        if wrong := commit_fault(repository, branch, commit) or ci_fault(repository, branch, commit):
            raise Refused(wrong)
        drafts = drafts_to_replace(repository, tag)
        if folder is None:
            print(f"draft_release: {commit} may be released as {tag}")
            return 0
        packages = [os.path.join(folder, name) for name in PACKAGES]
        if missing := [path for path in packages if not os.path.isfile(path)]:
            raise Refused(f"not every platform was packaged: no {', '.join(missing)}")
        with tempfile.NamedTemporaryFile("w", encoding="utf-8", suffix=".md") as notes:
            notes.write(text)
            notes.flush()
            try:
                said = gh(
                    *("release", "create", tag, "--repo", repository, "--draft", "--target", commit),
                    *("--title", f"HaniSculpt {version}", "--notes-file", notes.name, *packages),
                )
            except Refused as why:
                raise Refused(perhaps_two(why, tag)) from why
        print(f"draft_release: a draft of {tag}, for the maintainer to publish: {said.strip()}")
        # Each is looked at, whatever became of the one before it.
        left = [why for why in [take_away(repository, tag, draft) for draft in drafts] if why]
        for why in left:
            print(f"::error::{why}")
        if left:
            return 1
    except (Refused, ValueError) as refused:
        print(f"::error::{refused}")
        return 1
    except (KeyError, TypeError) as odd:
        print(f"::error::an answer of GitHub's is not as it was: {odd!r}")
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main(changelog.ROOT, sys.argv[1:]))
