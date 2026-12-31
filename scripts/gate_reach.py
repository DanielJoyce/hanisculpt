#!/usr/bin/env python3
# SPDX-License-Identifier: AGPL-3.0-only
"""Which steps of the gate a change can reach (issue 611).

    scripts/gate_reach.py        what `scripts/gate.sh --changed` would run
                                 for this tree, and why; it runs none of it

The whole gate is 1095 s on a quiet machine, and a change to the
application alone pays 470 s of it for the tests of two crates it cannot
reach (measured 2026-12-22, issue 613). This answers, from the files that
differ from `main`, which steps could give another answer than they gave
there.

**The rule is `ROWS` and the workspace's own graph.** A file inside a crate
reaches that crate and every crate that depends on it, by any kind of
dependency, asked of `cargo metadata` and not written here. A file outside
the crates reaches what its rows say. **What no row names runs everything**,
and so does a file whose row says so and a question git or cargo cannot
answer. `scripts/gate_reach_test.py` (the gate's `reach` step) holds the rows
to the paths written in the crates' sources, so that a new `include_str!` of a
document fails until the document's row names the crate. It says there which
ways of reading a file it does not see.

**What differs** is the difference between two trees: that of the commit
compared with, and the working tree as it stands, with its uncommitted and
its untracked files (not the ignored ones). A deleted file is in it, and a
renamed one under both its names.

**The commit compared with** is the newest one of `origin/main`'s own line
(its first parents) that this branch has in it. For most branches that is
the merge base. It is not for a branch cut from another branch that has
since merged: the merge base is then a commit of that other branch, which
may never have passed anything. Nothing is fetched. A stale `origin/main`
gives an older commit of `main`, which passed too, so the answer is as
sound and only wider.

Prints lines of a key, a tab and a value, which `gate.sh` reads:

    steps    the steps to run, in the gate's order
    against  what was compared with what
    why      what is left out for what reason
    at       the commit, and how many files of the tree are not in it
    tree     the name git gives the working tree's content
    touched  when a file of that tree was last written or moved, or a folder
             of it moved, in nanoseconds, and which: a file edited and put
             back leaves `tree` as it was, and not this
"""

import fnmatch
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
from typing import NamedTuple

EVERYTHING = "everything"

# The one table. The paths, what they reach (EVERYTHING, or crates, or
# nothing beyond the steps that always run), and why. A path ending in `/`
# is all that is under it; any other is a file, where `*` does not cross a
# folder. A file that several rows name reaches what all of them say.
ROWS = [
    (
        ("Cargo.toml", "Cargo.lock", "crates/*/Cargo.toml", ".cargo/")
        + ("rust-toolchain.toml", "clippy.toml", "rustfmt.toml"),
        EVERYTHING,
        "every crate is built by it",
    ),
    (
        (".github/", "scripts/cargo-serial.sh", "scripts/gate.sh", ".config/nextest.toml")
        + ("scripts/gate_names.py", "scripts/gate_reach.py", "scripts/gate_reach_test.py"),
        EVERYTHING,
        "the gate itself, and how it runs the tests",
    ),
    (("*.md", "changelog.d/", "docs/", ".claude/"), (), "documents and the agents' tools"),
    (("scripts/changelog.py", "scripts/changelog_test.py"), (), "the changelog's script, with a step of its own"),
    (("scripts/draft_release.py", "scripts/draft_release_test.py"), (), "a release's draft, with a step of its own"),
    (("scripts/float_ranges.py", "scripts/float_ranges_test.py"), (), "the scan of the property tests' ranges, with a step of its own"),
    (("scripts/instruments_test.py",), (), "the scan for tests that no document names, with a step of its own"),
    (("scripts/web_store_test.py", "scripts/web_store_test.js"), (), "the browser's store, tested by a workflow of its own"),
    (("scripts/test_cost.py", "scripts/test_cost_test.py", "scripts/yardstick.rs"), (), "CI's caps on test time, with a step of their own"),
    (("docs/help/",), ("hani-app",), "the Help pages are compiled in"),
    (("LICENSE",), ("hani-app",), "the licence is compiled in, read from About"),
    (("assets/",), ("hani-app",), "fonts, marks and the paint index are compiled in"),
    (("scripts/paint_overrides.tsv",), ("hani-app",), "a test of the paint index reads it"),
]


class Crate(NamedTuple):
    folder: str
    needs: frozenset


class Choice(NamedTuple):
    steps: list
    why: str


def matches(pattern: str, path: str) -> bool:
    if pattern.endswith("/"):
        return path.startswith(pattern)
    return pattern.count("/") == path.count("/") and fnmatch.fnmatchcase(path, pattern)


def and_what_needs_them(names: set, crates: dict) -> set:
    """The crates named and every crate that depends on one, at any depth."""
    found = set(names)
    while True:
        more = {name for name, crate in crates.items() if crate.needs & found} - found
        if not more:
            return found
        found |= more


def reached(path: str, crates: dict):
    """What one file reaches: a set of crates, or EVERYTHING, and why."""
    rows = [row for row in ROWS if any(matches(pattern, path) for pattern in row[0])]
    for _, reaches, why in rows:
        if reaches == EVERYTHING:
            return EVERYTHING, why
    names = {name for _, reaches, _ in rows for name in reaches}
    names |= {name for name, crate in crates.items() if path.startswith(crate.folder + "/")}
    if not names <= crates.keys():
        return EVERYTHING, "its row names a crate that is not there"
    if not rows and not names:
        return EVERYTHING, "no row of scripts/gate_reach.py names it"
    return and_what_needs_them(names, crates), ""


def choose(paths: list, crates: dict, free: list, build: list) -> Choice:
    """The steps for the files that differ. The `free` steps always run. A
    step called X is the tests of the crate `hani-X`, if there is one, with
    those of what only it uses (`crates_of` in gate.sh); any other of the
    `build` steps is the whole workspace's."""
    got = set()
    whole = []
    for path in paths:
        what, why = reached(path, crates)
        if what == EVERYTHING:
            whole.append((path, why))
        else:
            got |= what
    if whole:
        path, why = whole[0]
        others = f", and {len(whole) - 1} more such" if len(whole) > 1 else ""
        return Choice(free + build, f"every step, for {shown(path)} ({why}){others}")
    if not got:
        return Choice(free, f"left out {', '.join(build)}: nothing that differs reaches a crate")
    steps = [step for step in build if f"hani-{step}" not in crates or f"hani-{step}" in got]
    out = [step for step in build if step not in steps]
    if not out:
        return Choice(free + build, f"every step, for it reaches {', '.join(sorted(got))}")
    unreached = " or ".join(f"hani-{step}" for step in out)
    return Choice(
        free + steps, f"left out {', '.join(out)}: nothing that differs reaches {unreached}"
    )


def shown(path: str) -> str:
    return "".join(letter if letter.isprintable() else "?" for letter in path)


def git(root: str, *arguments: str, index: str | None = None) -> str:
    environment = dict(os.environ)
    if index:
        environment["GIT_INDEX_FILE"] = index
    done = subprocess.run(
        ["git", "-C", root, *arguments], capture_output=True, env=environment, check=True
    )
    return os.fsdecode(done.stdout)


def working_tree(root: str) -> str:
    """The tree git would commit if everything here were added, by an index
    of its own, so that the checkout's is not touched."""
    index = git(root, "rev-parse", "--path-format=absolute", "--git-path", "index").rstrip("\n")
    with tempfile.TemporaryDirectory(prefix="gate-reach.") as folder:
        own = os.path.join(folder, "index")
        if os.path.exists(index):
            shutil.copy2(index, own)
        git(root, "add", "--all", index=own)
        return git(root, "write-tree", index=own).strip()


def differing(root: str, before: str, after: str) -> list:
    """The files that differ between two trees, a renamed one twice."""
    names = git(root, "diff", "--name-only", "--no-renames", "-z", before, after)
    return [name for name in names.split("\0") if name]


def touched(root: str, tree: str) -> str:
    """The latest change time of the files of a working tree, and whose. No
    tool can put that time back, as it can the time a file was written.

    And of its folders that were moved, for a folder moved away and back leaves
    the times of what is in it as they were. What is made in a folder, or taken
    out of it, sets both of the folder's times to one moment, and moving the
    folder sets its change time alone. So a folder counts only while its change
    time is the later: a build folder made beside the sources, or an editor's
    file that came and went, is not taken for a move."""
    names = [name for name in git(root, "ls-tree", "-r", "-z", "--name-only", tree).split("\0") if name]
    times = [(os.lstat(os.path.join(root, name)).st_ctime_ns, name) for name in names]
    folders = set()
    for name in names:
        while name and (name := os.path.dirname(name)) not in folders:
            folders.add(name)
    for name in folders:
        folder = os.lstat(os.path.join(root, name))
        if folder.st_ctime_ns > folder.st_mtime_ns:
            times.append((folder.st_ctime_ns, (name or ".") + "/"))
    at, name = max(times, default=(0, "no file"))
    return f"{at} {shown(name)}"


def compared_with(root: str) -> str | None:
    """The newest commit of origin/main's own line that HEAD has in it."""
    try:
        main = git(root, "rev-parse", "--verify", "refs/remotes/origin/main^{commit}").strip()
        since = git(root, "rev-list", "--first-parent", f"HEAD..{main}").split()
        base = git(root, "rev-parse", "--verify", f"{since[-1]}^1").strip() if since else main
        git(root, "merge-base", "--is-ancestor", base, "HEAD")
        return base
    except subprocess.CalledProcessError:
        return None


def workspace(root: str) -> dict:
    """The workspace's crates by name: where each is and what it needs."""
    asked = ["cargo", "metadata", "--no-deps", "--format-version", "1"]
    done = subprocess.run(asked, cwd=root, capture_output=True, check=True)
    packages = json.loads(done.stdout)["packages"]
    top = os.path.realpath(root)
    folders = {
        os.path.realpath(os.path.dirname(package["manifest_path"])): package["name"]
        for package in packages
    }
    crates = {}
    for folder, name in folders.items():
        package = next(package for package in packages if package["name"] == name)
        paths = [need["path"] for need in package["dependencies"] if need.get("path")]
        needs = {folders.get(os.path.realpath(path)) for path in paths} - {None}
        crates[name] = Crate(os.path.relpath(folder, top), frozenset(needs))
    return crates


def steps_of_the_gate(root: str) -> tuple:
    """The gate's steps, from the two lines of gate.sh that list them."""
    with open(os.path.join(root, "scripts", "gate.sh"), encoding="utf-8") as file:
        text = file.read()
    lists = [re.search(rf'^{name}="([a-z ]+)"$', text, re.M) for name in ("free_steps", "build_steps")]
    return tuple(found.group(1).split() for found in lists)


def answer(root: str) -> dict:
    free, build = steps_of_the_gate(root)
    tree = working_tree(root)
    loose = len(differing(root, "HEAD^{tree}", tree))
    at = git(root, "rev-parse", "--short", "HEAD").strip()
    if loose:
        at += f" and {loose} uncommitted file{'' if loose == 1 else 's'}"

    base = compared_with(root)
    if base is None:
        against = "no commit of origin/main to compare with"
        choice = Choice(free + build, "every step")
    else:
        paths = differing(root, base, tree)
        against = f"against main at {git(root, 'rev-parse', '--short', base).strip()}, "
        against += f"{len(paths)} file{' differs' if len(paths) == 1 else 's differ'}"
        try:
            choice = choose(paths, workspace(root), free, build)
        except (OSError, ValueError, KeyError, subprocess.CalledProcessError):
            choice = Choice(free + build, "every step: cargo metadata gave no answer")
    return {
        "steps": " ".join(choice.steps),
        "against": against,
        "why": choice.why,
        "at": at,
        "tree": tree,
        "touched": touched(root, tree),
    }


def main() -> int:
    if len(sys.argv) > 1:
        print(__doc__, file=sys.stderr)
        return 64
    root = os.path.dirname(os.path.dirname(os.path.realpath(__file__)))
    for key, value in answer(root).items():
        print(f"{key}\t{value}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
