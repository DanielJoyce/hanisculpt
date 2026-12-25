#!/usr/bin/env python3
# SPDX-License-Identifier: AGPL-3.0-only
"""The changelog's entries, each a file of its own until a release (issue
720), the notes made of them, and the version they lead to (issue 728).

    scripts/changelog.py check      what is wrong with the entries, if anything
    scripts/changelog.py notes      what is new, as the rolling beta shows it
    scripts/changelog.py notes 0.N.P
                                    the summary of that release
    scripts/changelog.py release 0.N.P YYYY-MM-DD
                                    put the entries into CHANGELOG.md under
                                    that heading, and remove their files
    scripts/changelog.py version BRANCH
                                    whether the version in Cargo.toml is one
                                    that BRANCH may have

An entry is `changelog.d/<ticket>.md`: a heading, `### Fixed: what it was`, a
blank line and its text. A second entry of one ticket has words after the
number, `720-the-notes.md`. Two pull requests that are open at once so write
to two files, and neither waits for a merge of the other's prose.

**The order is the names' own**: the highest ticket first, and the entries of
one ticket by name. It asks neither the clock, nor git, nor the order in which
a folder is listed. The entries whose names begin with `0-` are those that
stood in CHANGELOG.md before this, numbered as they stood there. One kind goes
before all others, `### Older files: ...`: a change after which files saved
before it do not open.

**The beta shows a line an entry, its heading,** and the way to the whole.

**A release has a summary:** what stands in its section of CHANGELOG.md before
the first entry. `release` leaves its place empty, and `check` fails until it
is written.

**The version is in Cargo.toml and nowhere else.** `main` has the one that is
being made, `0.2.0-beta`; `release/0.2` has `0.2.` and a number.
"""

import datetime
import os
import re
import sys
import tomllib

ROOT = os.path.dirname(os.path.dirname(os.path.realpath(__file__)))
FOLDER = "changelog.d"
# No entry: it keeps the folder there when a release has taken every entry, since
# git has no empty folder, and a guide and links name this one.
KEEPER = ".gitkeep"
LOG = "CHANGELOG.md"
CARGO = "Cargo.toml"
UNRELEASED = "## Unreleased"

A_NAME = re.compile(r"([0-9]+)((?:-[a-z0-9]+)*)\.md")
# What an entry begins with, here and in a release's section.
A_HEADING = re.compile(r"### (Added|Changed|Fixed|Removed|Older files): \S.*")
A_RELEASE = re.compile(r"## (\d+\.\d+\.\d+) \((\d{4}-\d\d-\d\d)\)")
OLDER_FILES = "### Older files: "
IN_FULL = "https://github.com/DanielJoyce/hanisculpt/tree/main/changelog.d"
# The most characters of the beta's notes. GitHub refuses a release's text that
# is too long, and with it the build. Its reference names no limit; other tools
# cut at 125,000 characters. The page's own text, in release.yml, is
# some 3,300 (issue 727).
MOST = 100_000
# What stands under `## Unreleased`: where an entry goes, and no entry.
THE_LINE = "An entry goes in a file of its own, `changelog.d/<ticket>.md`: a `### ` heading and its text."


def read(path: str) -> str:
    with open(path, encoding="utf-8", newline="") as file:
        return file.read()


def names(root: str) -> list:
    """The entries' files, in the order they are put together in."""
    folder = os.path.join(root, FOLDER)
    found = os.listdir(folder) if os.path.isdir(folder) else []

    def place(name):
        parts = A_NAME.fullmatch(name)
        return (-int(parts[1]), parts[2], name) if parts else (1, "", name)

    return sorted((name for name in found if name != KEEPER), key=place)


def headings(text: str) -> list:
    """The headings of a text and the lines they are on, less what looks like
    one in a code block."""
    found = []
    fenced = False
    for at, line in enumerate(text.split("\n")):
        if line.lstrip().startswith("```"):
            fenced = not fenced
        elif not fenced and re.match(r"#{1,6} ", line):
            found.append((at, line))
    return found


def fault_of(name: str, text: str) -> str | None:
    if not A_NAME.fullmatch(name):
        return "is not named <ticket>.md, or <ticket>-<words>.md in small letters"
    first, _, rest = text.partition("\n")
    if not A_HEADING.fullmatch(first):
        return "does not begin with a heading, `### Fixed: what it was` (or Added, Changed, Removed, Older files)"
    if not rest.startswith("\n") or not rest.strip():
        return "has no blank line and text under its heading"
    if any(not line.startswith("####") for _, line in headings(rest)):
        return "has a second heading: another entry is another file"
    if "\r" in text or not text.endswith("\n") or text.endswith("\n\n"):
        return "does not end with one plain end of line, or has a carriage return"
    return None


def cut(text: str, mark: str) -> list:
    """A text cut before each heading that begins with `mark`: what stands
    before the first, and then a part for each."""
    # As `headings` counts them: `splitlines` ends a line at a form feed too.
    lines = re.findall(r"[^\n]*\n|[^\n]+", text)
    at = [0, *(at for at, line in headings(text) if line.startswith(mark)), len(lines)]
    return ["".join(lines[a:b]) for a, b in zip(at, at[1:])]


def sections(log: str) -> list:
    """The changelog's `## ` sections, each a heading and what is under it."""
    parts = [part.partition("\n") for part in cut(log, "## ")[1:]]
    return [(heading, text.strip("\n")) for heading, _, text in parts]


def releases(root: str) -> list:
    """The named releases, newest first: the version, and its summary."""
    there = [(A_RELEASE.fullmatch(heading), text) for heading, text in sections(read(os.path.join(root, LOG)))]
    return [(named[1], cut(text, "### ")[0].strip("\n")) for named, text in there if named]


def faults(root: str) -> list:
    found = []
    for name in names(root):
        path = os.path.join(root, FOLDER, name)
        wrong = fault_of(name, read(path)) if os.path.isfile(path) else "is not a file"
        if wrong:
            found.append(f"{FOLDER}/{name} {wrong}")
    there = sections(read(os.path.join(root, LOG)))
    if not there or there[0] != (UNRELEASED, THE_LINE):
        found.append(f"{LOG} is to begin with `{UNRELEASED}`, and under it only: {THE_LINE}")
    for heading, text in there[1:]:
        named = A_RELEASE.fullmatch(heading)
        if not named or not a_day(named[2]):
            found.append(f"{LOG} has a heading `{heading}`, which is not `## 0.N.P (YYYY-MM-DD)`")
        for _, line in headings(text):
            # It would end the summary that it was written in.
            if line.startswith("### ") and not A_HEADING.fullmatch(line):
                found.append(f"{LOG} has a heading `{line}`, which no entry has: a summary has none, but `**New**`")
    seen = set()
    for version, text in releases(root):
        if version in seen:
            found.append(f"{LOG} has two sections {version}")
        seen.add(version)
        if not text:
            found.append(f"{LOG} has no summary under {version}, before its first entry")
    return found


def entries(root: str) -> list:
    """The entries' texts, in the order they are shown in."""
    texts = [read(os.path.join(root, FOLDER, name)) for name in names(root)]
    return sorted(texts, key=lambda text: not text.startswith(OLDER_FILES))


def notes(root: str) -> str:
    """What the beta has that no release has, a line an entry."""
    lines = [f"- {text.partition(chr(10))[0].removeprefix('### ')}\n" for text in entries(root)]
    named = releases(root)
    since = f"since {named[0][0]}" if named else "so far"
    if not lines:
        return f"Nothing {since}.\n" if named else ""
    changes = "1 change" if len(lines) == 1 else f"{len(lines)} changes"
    text = f"{changes} {since} ([in full]({IN_FULL})):\n\n"
    every, left = len(lines), ""
    while lines and len(text) + sum(map(len, lines)) + len(left) > MOST:
        lines.pop()
        left = f"- and {every - len(lines)} more\n"
    return text + "".join(lines) + left


def summary(root: str, version: str) -> str:
    for name, text in releases(root):
        if name == version:
            if not text:
                raise ValueError(f"{version} has no summary in {LOG}")
            return text + "\n"
    raise ValueError(f"{LOG} has no release {version}")


def version_fault(version: str, branch: str) -> str | None:
    """A release branch is `release/0.N` and its versions are 0.N.P. Every
    other branch is on its way into `main`."""
    of = re.fullmatch(r"release/(\d+\.\d+)", branch)
    if of:
        wanted, example = re.escape(of[1]) + r"\.\d+", f"{of[1]}.0"
    elif branch.startswith("release/"):
        return f"{branch} is no release branch: its name is release/0.1"
    else:
        wanted, example = r"\d+\.\d+\.\d+-beta", "0.2.0-beta"
    if re.fullmatch(wanted, version):
        return None
    return f"the version in {CARGO} is {version}, and on {branch} it is to be like {example}"


def version_of(root: str) -> str:
    return tomllib.loads(read(os.path.join(root, CARGO)))["workspace"]["package"]["version"]


def release(root: str, version: str, date: str) -> str:
    """Puts the entries under a heading of their own. The changelog is written
    whole and renamed into place before a file is removed, so that a run cut
    short loses nothing, and the next one is refused by its heading."""
    path = os.path.join(root, LOG)
    log = read(path)
    if any(name == version for name, _ in releases(root)):
        raise ValueError(f"{LOG} has a section {version} already")
    put = names(root)
    if not put:
        raise ValueError(f"{FOLDER}/ has no entry to release")
    texts = "\n".join(entries(root))
    top = f"{UNRELEASED}\n\n{THE_LINE}\n"
    before, _, after = log.partition(top)
    beside = path + ".new"
    with open(beside, "w", encoding="utf-8", newline="") as file:
        file.write(f"{before}{top}\n## {version} ({date})\n\n{texts}{after}")
    os.replace(beside, path)
    for name in put:
        os.remove(os.path.join(root, FOLDER, name))
    return f"{len(put)} entries are in {LOG} under {version} ({date}). Its summary goes under that heading"


def a_day(text: str) -> bool:
    try:
        return datetime.date.fromisoformat(text).isoformat() == text
    except ValueError:
        return False


def main(root: str, arguments: list) -> int:
    match arguments:
        case ["check"] | ["notes"] | ["notes", _] | ["version", _]:
            pass
        case ["release", version, date] if re.fullmatch(r"\d+\.\d+\.\d+", version) and a_day(date):
            pass
        case _:
            print(__doc__, file=sys.stderr)
            return 64
    try:
        match arguments:
            case ["notes"]:
                # An entry that is badly made is shown and keeps no build back.
                sys.stdout.write(notes(root))
                return 0
            case ["notes", version]:
                sys.stdout.write(summary(root, version))
                return 0
            case ["version", branch]:
                version = version_of(root)
                if wrong := version_fault(version, branch):
                    raise ValueError(wrong)
                print(f"changelog: {version} is a version {branch} may have")
                return 0
        if wrong := faults(root):
            raise ValueError("\nchangelog: ".join(wrong))
        if arguments[0] == "check":
            print(f"changelog: {len(names(root))} entries, 0 faults")
        else:
            print(f"changelog: {release(root, *arguments[1:])}")
    except ValueError as refused:
        print(f"changelog: {refused}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main(ROOT, sys.argv[1:]))
