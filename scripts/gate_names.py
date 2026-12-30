#!/usr/bin/env python3
# SPDX-License-Identifier: AGPL-3.0-only
"""In which crates, and which test binaries of each, a test can have a name
(issue 642).

    scripts/gate_names.py NAME...      for each crate with a test whose name
                                       holds a NAME, the crate, a tab and the
                                       options of `cargo nextest run` that
                                       build only the binaries it is in
    scripts/gate_names.py --unread LOG the tests that a log of `cargo nextest
                                       run` says ran and that this did not
                                       read in their crate
    scripts/gate_names.py --ran LOG... each test that the logs say ran, once:
                                       how it ended, its binary and its name,
                                       with tabs between

`scripts/gate.sh --tests` builds what this names. Building the rest is time
for nothing: clippy with `--all-targets` has type-checked it.

The names are read from the sources, for asking a binary would be building
it: the modules from the crate's root down, as `mod` and `#[path]` lead to
their files, and in each the `fn` that follows a `#[test]`. The gate's fmt
step holds the sources to rustfmt's layout, so a module written in place ends
at the brace under its `mod`. A test that a macro makes has its name in a call
of the macro, so every word of its calls in that file may be the name of one.
A module that no file is found for is passed over.

**A name it cannot read is not taken for run.** The gate fails when no test
of a NAME ran, whatever this said. And each step that tests a crate asks
`--unread` of its log, so a test this does not see fails the first gate that
runs it.

**How a log says a test ran is read here and nowhere else** (`RAN`): nextest
writes a line for each test as it ends, its status (PASS, FAIL, a signal such
as SIGSEGV, TIMEOUT), its time, its place in the run, its binary (`hani-core`
for a library, `hani-gpu::offscreen` for `tests/offscreen.rs`,
`hani-app::bin/hanisculpt` for the application) and its name. A failure is
written again at the end of the run; it is counted once.
"""

import json
import os
import re
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.realpath(__file__)))
CARGO_METADATA = ["cargo", "metadata", "--no-deps", "--format-version", "1"]

A_TEST = re.compile(r"^\s*(?!//)(?:.*\s)?#\[(?:\w+::)*test\]")
A_FUNCTION = re.compile(r"^\s*(?!//)(?:.*\s)?fn\s+(\$?\w+)")
A_MODULE = re.compile(r"^(\s*)(?:pub(?:\([^)]*\))?\s+)?mod\s+(\w+)\s*([;{])(.*)")
A_MACRO = re.compile(r"^\s*macro_rules!\s*(\w+)")
A_PATH = re.compile(r"^\s*#\[path\s*=\s*\"([^\"]*)\"\]")
# A line of nextest's for a test that ended: its status, then its time in
# brackets (a SLOW line has `>` there and is not one), its place in the run,
# its binary and its name. Read with its colours taken off (`COLOUR`): CI
# sets CARGO_TERM_COLOR=always, and nextest colours each part.
RAN = re.compile(
    r"^\s+(?:TRY \d+ )?([A-Z][A-Z-]*) \[\s*[0-9.]+s\]\s+(?:\(\s*\d+/\d+\)\s+)?(\S+)\s+(\S+)\s*$",
    re.M,
)
COLOUR = re.compile(r"\x1b\[[0-9;]*m")


def lines_of(path: str) -> list:
    with open(path, encoding="utf-8") as file:
        return file.read().splitlines()


def words_of_calls(macro: str, lines: list) -> set:
    """The words of each call of a macro: of its line, or if that does not
    close it, down to the bracket that stands as far in as the line."""
    words = set()
    ends = None
    for line in lines:
        call = re.match(rf"(\s*){macro}!\s*[({{\[]", line) if ends is None else None
        if call and not re.search(r"[)}\]];?\s*$", line):
            ends = call.group(1)
        if call or ends is not None:
            words |= set(re.findall(r"\w+", line))
        if ends is not None and re.match(rf"{ends}[)}}\]]", line):
            ends = None
    return words


def tests_of(path: str, module: tuple = (), folder: str | None = None) -> set:
    """The names of the tests of a file and of its modules. `folder` is where
    its modules have their files: beside a crate's root, and under the name of
    any other file."""
    beside = os.path.dirname(path)
    if folder is None:
        name = os.path.splitext(os.path.basename(path))[0]
        folder = beside if name == "mod" else os.path.join(beside, name)
    lines = lines_of(path)
    found = set()
    inside = []  # the modules written in place that a line is in, by indent
    a_test = False
    at = None
    macro = ""
    for line in lines:
        if inside and line == inside[-1][0] + "}":
            inside.pop()
            continue
        here = module + tuple(name for _, name in inside)
        if named := A_PATH.match(line):
            at = named.group(1)
        elif opened := A_MODULE.match(line):
            indent, name, ends, rest = opened.groups()
            if ends == "{":
                if "}" not in rest:
                    inside.append((indent, name))
            else:
                within = os.path.join(folder, *(name for _, name in inside))
                if at is not None:
                    files = [os.path.join(within if inside else beside, at)]
                else:
                    files = [os.path.join(within, name + ".rs"), os.path.join(within, name, "mod.rs")]
                for file in filter(os.path.isfile, files):
                    # A file named by a path has its modules beside it.
                    own = os.path.dirname(file) if at is not None else None
                    found |= tests_of(file, here + (name,), own)
            at = None
        elif defined := A_MACRO.match(line):
            macro = defined.group(1)
        a_test = a_test or ("test]" in line and bool(A_TEST.match(line)))
        if a_test and (made := A_FUNCTION.match(line)):
            a_test = False
            names = {made.group(1)}
            if made.group(1).startswith("$"):
                names = words_of_calls(macro, lines)
            found |= {"::".join((*here, name)) for name in names}
    return found


def binaries(only: set | None = None) -> dict:
    """The test binaries of each crate of the workspace, or of those named: the
    options that build one, and the names of its tests."""
    done = subprocess.run(CARGO_METADATA, cwd=ROOT, capture_output=True, check=True)
    crates = {}
    for package in json.loads(done.stdout)["packages"]:
        if only is not None and package["name"] not in only:
            continue
        crates[package["name"]] = found = {}
        for target in package["targets"]:
            if target["test"]:
                kind = target["kind"][0]
                option = f"--{kind} {target['name']}" if kind in ("bin", "test") else "--lib"
                path = target["src_path"]
                found[option] = tests_of(path, folder=os.path.dirname(path))
    return crates


def where(names: list, crates: dict) -> dict:
    """The options of each crate with a test whose name holds one of `names`."""
    chosen = {}
    for crate, targets in crates.items():
        options = [
            option
            for option, tests in targets.items()
            if any(name in test for name in names for test in tests)
        ]
        if options:
            chosen[crate] = " ".join(options)
    return chosen


def ran(log: str) -> dict:
    """Each test that a log says ended, by its binary and name: how it ended,
    the first time it is written."""
    ended = {}
    for status, binary, name in RAN.findall(COLOUR.sub("", log)):
        ended.setdefault((binary, name), status)
    return ended


def crate_of(binary: str) -> str:
    return binary.split("::")[0]


def unread(log: str, crates: dict) -> list:
    """The tests that a log names and that are in no target of their crate."""
    read = {(crate, test) for crate, targets in crates.items() for tests in targets.values() for test in tests}
    return sorted({name for binary, name in ran(log) if (crate_of(binary), name) not in read})


def main() -> int:
    arguments = sys.argv[1:]
    if arguments[:1] == ["--ran"] and len(arguments) >= 2:
        ended = {}
        for path in arguments[1:]:
            with open(path, encoding="utf-8", errors="replace") as file:
                for test, status in ran(file.read()).items():
                    ended.setdefault(test, status)
        for (binary, name), status in ended.items():
            print(f"{status}\t{binary}\t{name}")
        return 0
    if arguments[:1] == ["--unread"] and len(arguments) == 2:
        with open(arguments[1], encoding="utf-8", errors="replace") as file:
            log = file.read()
        named = {crate_of(binary) for binary, _ in ran(log)}
        print(*unread(log, binaries(named)), sep="\n", end="")
        return 0
    if not arguments or arguments[0].startswith("-"):
        print(__doc__, file=sys.stderr)
        return 64
    for crate, options in where(arguments, binaries()).items():
        print(f"{crate}\t{options}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
