#!/usr/bin/env python3
# SPDX-License-Identifier: AGPL-3.0-only
"""The draft of a named release, which `release.yml` makes on a branch
`release/0.N` (issue 728).

    scripts/draft_release.py check          whether this commit may be released
    scripts/draft_release.py make FOLDER    ask that again, and make the draft
                                            with the three packages of FOLDER

For the workflow alone: GitHub says there which repository, branch and commit
it is (GITHUB_REPOSITORY, GITHUB_REF, GITHUB_SHA), and `gh` has a token.

**A commit may be released** when its version is one the branch may have, the
changelog has no fault, a summary for it and no entry left over, CI passed on this very commit on
this branch, which is where it runs on all three platforms, and the version is
not out: no tag and no published release of that name.

**The release is a draft,** seen by those who may write to the repository.
The tag is made when the maintainer presses Publish, and not here.

**Its name is `v` and the version, and nothing here names another.** The
rolling beta is the business of another job of the workflow, which runs on
`main` alone.

A draft of the same version is taken away first, so that a draft always has
the packages of one run and its text is what the changelog says. A change to
the text is made in CHANGELOG.md, and not on GitHub.
"""

import json
import os
import subprocess
import sys
import tempfile

sys.dont_write_bytecode = True
import changelog

BRANCHES = "refs/heads/"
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
    asked = f"repos/{repository}/actions/workflows/ci.yml/runs?head_sha={commit}&branch={branch}&per_page=100"
    runs = [
        run
        for run in json.loads(gh("api", asked))["workflow_runs"]
        if run["event"] in ("push", "workflow_dispatch")
    ]
    if not runs:
        return f"CI has not run on {commit} on {branch}"
    last = max(runs, key=lambda run: run["run_number"])
    if last["status"] != "completed":
        return f"CI is not done with {commit}: {last['html_url']}"
    if last["conclusion"] != "success":
        return f"CI did not pass on {commit}: {last['html_url']}"
    return None


def releases_named(repository: str, tag: str) -> list:
    """The releases of that name, drafts too where the token may see them."""
    found, page = [], 1
    while there := json.loads(gh("api", f"repos/{repository}/releases?per_page=100&page={page}")):
        found += [release for release in there if release["tag_name"] == tag]
        page += 1
    return found


def drafts_to_replace(repository: str, tag: str) -> list:
    tags = json.loads(gh("api", f"repos/{repository}/git/matching-refs/tags/{tag}"))
    there = releases_named(repository, tag)
    if any(ref["ref"] == f"refs/tags/{tag}" for ref in tags) or any(not it["draft"] for it in there):
        raise Refused(f"{tag} is out already: a mend has the next number")
    return [release["id"] for release in there]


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
        if wrong := ci_fault(repository, branch, commit):
            raise Refused(wrong)
        drafts = drafts_to_replace(repository, tag)
        if folder is None:
            print(f"draft_release: {commit} may be released as {tag}")
            return 0
        packages = [os.path.join(folder, name) for name in PACKAGES]
        if missing := [path for path in packages if not os.path.isfile(path)]:
            raise Refused(f"not every platform was packaged: no {', '.join(missing)}")
        for draft in drafts:
            gh("api", "-X", "DELETE", f"repos/{repository}/releases/{draft}")
            print(f"draft_release: took away the draft of {tag} that was there")
        with tempfile.NamedTemporaryFile("w", encoding="utf-8", suffix=".md") as notes:
            notes.write(text)
            notes.flush()
            said = gh(
                *("release", "create", tag, "--repo", repository, "--draft", "--target", commit),
                *("--title", f"HaniSculpt {version}", "--notes-file", notes.name, *packages),
            )
        print(f"draft_release: a draft of {tag}, for the maintainer to publish: {said.strip()}")
    except (Refused, ValueError) as refused:
        print(f"::error::{refused}")
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main(changelog.ROOT, sys.argv[1:]))
