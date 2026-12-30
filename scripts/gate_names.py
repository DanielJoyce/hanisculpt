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
    scripts/gate_names.py --all LOG    whether a log of the whole workspace's
                                       tests has none that this did not read,
                                       and one at least of each crate that has
                                       tests: it fails for what it names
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
of the macro, so every word of its calls in that crate may be the name of one.
A module that no file is found for is passed over, and so is what `include!`
brings in: `gate_reach_test.py` fails for a file with a test that nothing here
was led to.

**A test it cannot read is found when it runs.** The gate fails when no test
of a NAME ran, whatever this said. Each step that tests a crate asks
`--unread` of its log, and CI, which runs every test, asks `--all`. One wrong
answer passes a gate: where a NAME is in a test that this reads and in one that
it does not, in a binary left out for it, the second is not run and nothing
there says so.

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

A_TEST = re.compile(r"^\s*(?!//)(?:.*\s)?#\[(?:cfg_attr\(.*,\s*(?:\w+::)*test\)|(?:\w+::)*test)\]")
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


def words_of_calls(macro: str, file: "File") -> set:
    """The words of each call of a macro in a file, each under the module the
    call is in: of its line, or if that does not close it, down to the bracket
    that stands as far in as the line."""
    words = set()
    ends = None
    for number, line in enumerate(file.lines):
        call = None
        if ends is None and macro in line:
            call = re.match(rf"(\s*)(?:\$?\w+::)*{macro}!\s*[({{\[]", line)
        if call:
            here = file.module_at(number)
            if not re.search(r"[)}\]];?\s*$", line):
                ends = call.group(1)
        if call or ends is not None:
            words |= {(*here, word) for word in re.findall(r"\w+", line)}
        if ends is not None and re.match(rf"{ends}[)}}\]]", line):
            ends = None
    return words


class File:
    """A source: the module it is, its lines, and the modules written in place
    in it, each with its first line and its last."""

    def __init__(self, module: tuple, lines: list):
        self.module = module
        self.lines = lines
        self.within = []

    def module_at(self, number: int) -> tuple:
        inside = [name for first, last, name in self.within if first <= number <= last]
        return self.module + tuple(inside)


class Target:
    """What is read of a crate's root and of its modules: the names of the
    tests, the macros that make tests of what they are given, and the files, in
    which to look for the calls of those."""

    def __init__(self, path: str):
        self.tests = set()
        self.makers = set()
        self.files = []
        self.read(path, (), os.path.dirname(path))

    def read(self, path: str, module: tuple, folder: str | None = None) -> None:
        """Reads a file and its modules. `folder` is where its modules have
        their files: beside a crate's root, and under the name of any other
        file."""
        beside = os.path.dirname(path)
        if folder is None:
            name = os.path.splitext(os.path.basename(path))[0]
            folder = beside if name == "mod" else os.path.join(beside, name)
        file = File(module, lines_of(path))
        self.files.append(file)
        inside = []  # the modules written in place that a line is in: indent, name, first line
        a_test = False
        at = None
        macro = ""
        for number, line in enumerate(file.lines):
            if inside and closes(line, inside[-1][0]):
                _, name, first = inside.pop()
                file.within.insert(0, (first, number, name))
                continue
            # A word of each pattern is looked for first, for few lines have one.
            if "path" in line and (named := A_PATH.match(line)):
                at = named.group(1)
            elif "mod" in line and (opened := A_MODULE.match(line)):
                indent, name, ends, rest = opened.groups()
                if ends == "{":
                    if "}" not in rest:
                        inside.append((indent, name, number))
                else:
                    here = tuple(name for _, name, _ in inside)
                    within = os.path.join(folder, *here)
                    if at is not None:
                        files = [os.path.join(within if inside else beside, at)]
                    else:
                        files = [os.path.join(within, name + ".rs"), os.path.join(within, name, "mod.rs")]
                    for found in filter(os.path.isfile, files):
                        # A file named by a path has its modules beside it.
                        own = os.path.dirname(found) if at is not None else None
                        self.read(found, (*module, *here, name), own)
                at = None
            elif "macro_rules" in line and (defined := A_MACRO.match(line)):
                macro = defined.group(1)
            a_test = a_test or ("test" in line and bool(A_TEST.match(line)))
            if a_test and (made := A_FUNCTION.match(line)):
                a_test = False
                if made.group(1).startswith("$"):
                    self.makers.add(macro)
                else:
                    here = tuple(name for _, name, _ in inside)
                    self.tests.add("::".join((*module, *here, made.group(1))))

    def names(self, makers: set) -> set:
        """The tests, with those that these macros may make here."""
        made = {
            "::".join(words)
            for macro in makers
            for file in self.files
            for words in words_of_calls(macro, file)
        }
        return self.tests | made


def closes(line: str, indent: str) -> bool:
    """Whether a line closes the module whose `mod` stands that far in. A
    comment may follow the brace."""
    if not line.startswith(indent + "}"):
        return False
    rest = line[len(indent) + 1 :].lstrip()
    return not rest or rest.startswith(("//", "/*"))


def tests_of(paths: dict) -> dict:
    """The names of the tests of each target of a crate, by its options, from
    the path of its root. A macro that makes tests may be called in any file of
    the crate."""
    targets = {option: Target(path) for option, path in paths.items()}
    makers = set().union(*(target.makers for target in targets.values()))
    return {option: target.names(makers) for option, target in targets.items()}


def binaries(only: set | None = None) -> dict:
    """The test binaries of each crate of the workspace, or of those named: the
    options that build one, and the names of its tests."""
    done = subprocess.run(CARGO_METADATA, cwd=ROOT, capture_output=True, check=True)
    crates = {}
    for package in json.loads(done.stdout)["packages"]:
        if only is not None and package["name"] not in only:
            continue
        paths = {}
        for target in package["targets"]:
            if target["test"]:
                kind = target["kind"][0]
                option = f"--{kind} {target['name']}" if kind in ("bin", "test") else "--lib"
                paths[option] = target["src_path"]
        crates[package["name"]] = tests_of(paths)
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


def amiss(log: str, crates: dict) -> list:
    """What is wrong with a log of every test of the workspace: each test that
    was not read, and each crate with tests of which it has none, which is each
    of them for a log with nothing in it."""
    tested = {crate_of(binary) for binary, _ in ran(log)}
    silent = [crate for crate, targets in crates.items() if any(targets.values()) and crate not in tested]
    return [f"scripts/gate_names.py did not read {test}" for test in unread(log, crates)] + [
        f"no test of {crate} is in the log" for crate in sorted(silent)
    ]


def log_at(path: str) -> str:
    """A log, or the end of this, with a sentence, if it cannot be read."""
    try:
        with open(path, encoding="utf-8", errors="replace") as file:
            return file.read()
    except OSError as error:
        sys.exit(f"gate_names: no log could be read at {path}: {error.strerror}")


def main() -> int:
    arguments = sys.argv[1:]
    if arguments[:1] == ["--ran"] and len(arguments) >= 2:
        ended = {}
        for path in arguments[1:]:
            for test, status in ran(log_at(path)).items():
                ended.setdefault(test, status)
        for (binary, name), status in ended.items():
            print(f"{status}\t{binary}\t{name}")
        return 0
    if arguments[:1] == ["--unread"] and len(arguments) == 2:
        log = log_at(arguments[1])
        named = {crate_of(binary) for binary, _ in ran(log)}
        print(*unread(log, binaries(named)), sep="\n", end="")
        return 0
    if arguments[:1] == ["--all"] and len(arguments) == 2:
        wrong = amiss(log_at(arguments[1]), binaries())
        print(*wrong, sep="\n", end="\n" if wrong else "")
        return 1 if wrong else 0
    if not arguments or arguments[0].startswith("-"):
        print(__doc__, file=sys.stderr)
        return 64
    for crate, options in where(arguments, binaries()).items():
        print(f"{crate}\t{options}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
