#!/usr/bin/env python3
# SPDX-License-Identifier: AGPL-3.0-only
"""The changelog's entries, each a file of its own until a release (issue 720).

    scripts/changelog.py check      what is wrong with the entries, if anything
    scripts/changelog.py notes      what is new, as the rolling beta shows it
    scripts/changelog.py release 0.1.NN YYYY-MM-DD
                                    put the entries into CHANGELOG.md under
                                    that heading, and remove their files

An entry is `changelog.d/<ticket>.md`: a heading, `### Fixed: what it was`, a
blank line and its text. A second entry of one ticket has words after the
number, `720-the-notes.md`. Two pull requests that are open at once so write
to two files, and neither waits for a merge of the other's prose.

**The order is the names' own**: the highest ticket first, and the entries of
one ticket by name. It asks neither the clock, nor git, nor the order in which
a folder is listed. The entries whose names begin with `0-` are those that
stood in CHANGELOG.md before this, numbered as they stood there.

With no entry at all, which is so on the build that carries a release,
`notes` gives the newest named section of CHANGELOG.md: without that, a
release would replace real notes with none.
"""

import datetime
import os
import re
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.realpath(__file__)))
FOLDER = "changelog.d"
LOG = "CHANGELOG.md"
UNRELEASED = "## Unreleased"

A_NAME = re.compile(r"([0-9]+)((?:-[a-z0-9]+)*)\.md")
# What stands under `## Unreleased`: where an entry goes, and no entry.
THE_LINE = "An entry goes in a file of its own, `changelog.d/<ticket>.md`: a `### ` heading and its text."


def read(path: str) -> str:
    with open(path, encoding="utf-8", newline="") as file:
        return file.read()


def names(root: str) -> list:
    """The files of the folder, in the order they are put together in."""
    folder = os.path.join(root, FOLDER)
    found = os.listdir(folder) if os.path.isdir(folder) else []

    def place(name):
        parts = A_NAME.fullmatch(name)
        return (-int(parts[1]), parts[2], name) if parts else (1, "", name)

    return sorted(found, key=place)


def headings(text: str) -> list:
    """The headings of a text, less what looks like one in a code block."""
    found = []
    fenced = False
    for line in text.split("\n"):
        if line.lstrip().startswith("```"):
            fenced = not fenced
        elif not fenced and re.match(r"#{1,6} ", line):
            found.append(line)
    return found


def fault_of(name: str, text: str) -> str | None:
    if not A_NAME.fullmatch(name):
        return "is not named <ticket>.md, or <ticket>-<words>.md in small letters"
    first, _, rest = text.partition("\n")
    if not re.match(r"### \S", first):
        return "does not begin with a heading, `### Fixed: what it was`"
    if not rest.startswith("\n") or not rest.strip():
        return "has no blank line and text under its heading"
    if any(not line.startswith("####") for line in headings(rest)):
        return "has a second heading: another entry is another file"
    if "\r" in text or not text.endswith("\n") or text.endswith("\n\n"):
        return "does not end with one plain end of line, or has a carriage return"
    return None


def sections(log: str) -> list:
    """The changelog's `## ` sections, each a heading and what is under it."""
    parts = re.split(r"^(## .*)\n", log, flags=re.M)
    return [(parts[at], parts[at + 1].strip("\n")) for at in range(1, len(parts), 2)]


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
    return found


def entries(root: str) -> str:
    texts = [read(os.path.join(root, FOLDER, name)) for name in names(root)]
    return "\n".join(texts)


def notes(root: str) -> str:
    """What is new: the entries, or with none the newest named section."""
    new = entries(root)
    if new:
        return new
    for heading, text in sections(read(os.path.join(root, LOG))):
        if heading != UNRELEASED:
            return text + "\n"
    return ""


def release(root: str, version: str, date: str) -> str:
    """Puts the entries under a heading of their own. The changelog is written
    whole and renamed into place before a file is removed, so that a run cut
    short loses nothing, and the next one is refused by its heading."""
    path = os.path.join(root, LOG)
    log = read(path)
    if any(heading.split()[1] == version for heading, _ in sections(log)):
        raise ValueError(f"{LOG} has a section {version} already")
    put = names(root)
    if not put:
        raise ValueError(f"{FOLDER}/ has no entry to release")
    top = f"{UNRELEASED}\n\n{THE_LINE}\n"
    before, _, after = log.partition(top)
    beside = path + ".new"
    with open(beside, "w", encoding="utf-8", newline="") as file:
        file.write(f"{before}{top}\n## {version} ({date})\n\n{entries(root)}{after}")
    os.replace(beside, path)
    for name in put:
        os.remove(os.path.join(root, FOLDER, name))
    return f"{len(put)} entries are in {LOG} under {version} ({date})"


def a_day(text: str) -> bool:
    try:
        return datetime.date.fromisoformat(text).isoformat() == text
    except ValueError:
        return False


def main(root: str, arguments: list) -> int:
    match arguments:
        case ["check"] | ["notes"]:
            pass
        case ["release", version, date] if re.fullmatch(r"\d+\.\d+\.\d+", version) and a_day(date):
            pass
        case _:
            print(__doc__, file=sys.stderr)
            return 64
    if arguments[0] == "notes":
        # An entry that is badly made is shown and keeps no build back.
        sys.stdout.write(notes(root))
        return 0
    if wrong := faults(root):
        print("\n".join(f"changelog: {line}" for line in wrong), file=sys.stderr)
        return 1
    if arguments[0] == "check":
        print(f"changelog: {len(names(root))} entries, 0 faults")
        return 0
    try:
        print(f"changelog: {release(root, *arguments[1:])}")
    except ValueError as refused:
        print(f"changelog: {refused}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main(ROOT, sys.argv[1:]))
