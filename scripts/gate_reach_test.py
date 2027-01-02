#!/usr/bin/env python3
# SPDX-License-Identifier: AGPL-3.0-only
"""The gate's `reach` step: `gate_reach.py` answers as it should, its rows
name what the crates' sources read, `gate_names.py` reads the tests' names,
and `gate.sh` runs what the two answer.

    scripts/gate_reach_test.py

Builds nothing and takes no lock. The cases are asked of this workspace as it
is. What git is asked, and the gate itself, are run in small repositories of
their own, the gate with a `cargo` that only says it ran a test.

**What the scan of the sources sees** is a path as it is written: the argument
of an `include_str!` or its like, a `#[path]`, what is joined to
`CARGO_MANIFEST_DIR`, and any string with a `..` between its slashes that
leads out of the crate from the crate's folder or from its `src`. One that
leads to no file it can name (dots alone, a name put in by `format!`, a
made-up path) fails until a line of `BY_HAND` says what is read there.

**What it does not see** is a way out with no such string in it: `.parent()`
or `.ancestors()` of a folder that was joined first, `".."` as an item of a
list or under a name of its own, `file!()`, the current directory, and a
folder that git or another program answers with. Nor does it see a path from
some other folder that, read from the crate's or its `src`, stays inside.
"""

import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import time
import unittest

sys.dont_write_bytecode = True  # no scripts/__pycache__
sys.path.insert(0, os.path.dirname(os.path.realpath(__file__)))

import gate_names  # noqa: E402
import gate_reach  # noqa: E402

ROOT = os.path.dirname(os.path.dirname(os.path.realpath(__file__)))
FREE, BUILD = gate_reach.steps_of_the_gate(ROOT)
WHOLE = FREE + BUILD
APP = FREE + ["clippy", "wasm", "platforms", "docs", "app", "release"]
APP_AND_GPU = FREE + ["clippy", "wasm", "platforms", "docs", "gpu", "app", "release"]

# The files that differ, and the steps that run.
CASES = [
    ([], FREE),
    # Documents and the agents' tools.
    (["README.md", "docs/STUDIO-PLAN.md", "docs/images/hani-paint.jpg"], FREE),
    ([".claude/skills/land/SKILL.md", ".claude/hooks/guard-bash.py"], FREE),
    (["scripts/test_cost.py", "scripts/test_cost_test.py", "scripts/yardstick.rs"], FREE),
    (["scripts/float_ranges.py", "scripts/float_ranges_test.py"], FREE),
    (["scripts/instruments_test.py"], FREE),
    (["changelog.d/720.md", "scripts/changelog.py", "scripts/changelog_test.py"], FREE),
    (["scripts/draft_release.py", "scripts/draft_release_test.py"], FREE),
    # Read by the application from outside its crate.
    (["docs/help/paints.md"], APP),
    (["LICENSE"], APP),
    (["docs/help/paints.md", "README.md"], APP),
    (["assets/paints/index.tsv"], APP),
    (["scripts/paint_overrides.tsv"], APP),
    # The crates, and what depends on each.
    (["crates/hani-app/src/main.rs"], APP),
    (["crates/hani-app/proptest-regressions/x.txt"], APP),
    (["crates/hani-evdev/src/lib.rs"], APP),
    (["crates/hani-gpu/src/shaders/sculpt.wgsl"], APP_AND_GPU),
    (["crates/hani-gpu/src/lib.rs", "docs/WEB.md"], APP_AND_GPU),
    (["crates/hani-core/src/lib.rs"], WHOLE),
    (["crates/hani-core/tests/fixtures/README.md"], WHOLE),
    (["crates/hani-core/benches/import.rs", "crates/hani-app/src/main.rs"], WHOLE),
    # What every crate is built by, and the gate.
    (["Cargo.toml"], WHOLE),
    (["Cargo.lock"], WHOLE),
    (["crates/hani-app/Cargo.toml"], WHOLE),
    (["rust-toolchain.toml"], WHOLE),
    (["clippy.toml"], WHOLE),
    ([".cargo/config.toml"], WHOLE),
    ([".github/workflows/ci.yml"], WHOLE),
    (["scripts/gate.sh"], WHOLE),
    (["scripts/gate_reach.py"], WHOLE),
    (["scripts/gate_names.py"], WHOLE),
    (["scripts/cargo-serial.sh"], WHOLE),
    (["scripts/clippy-platforms.sh"], WHOLE),
    ([".config/nextest.toml"], WHOLE),
    # What no row names, beside something that one does.
    (["README.md", "scripts/trees.sh"], WHOLE),
    (["new-folder/x.md"], WHOLE),
    (["crates/hani-new/src/lib.rs"], WHOLE),
    (["crates/hani-app-two/src/lib.rs"], WHOLE),
    (["build.rs"], WHOLE),
]

# Lines with a way out of their crate that the scan below cannot follow, and
# what they read there. Most are names a test makes up to see them refused.
BY_HAND = {
    (
        "crates/hani-app/src/app/scratch_tests.rs",
        'let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent().expect("the crates folder");',
    ): ["crates/"],
    (
        "crates/hani-app/src/app/source_tests.rs",
        'Path::new(env!("CARGO_MANIFEST_DIR")).parent().expect("the crates folder")',
    ): ["crates/"],
    # The counts written down beside the test that holds the operations to them.
    (
        "crates/hani-core/src/testing/operations/counts_tests.rs",
        'let path = concat!(env!("CARGO_MANIFEST_DIR"), "/src/testing/operations/counts.txt");',
    ): ["crates/hani-core/src/testing/operations/counts.txt"],
    # An ignored test that writes the icons and their sheet, and reads nothing.
    (
        "crates/hani-app/src/icon.rs",
        'let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");',
    ): [],
    ("crates/hani-app/src/app/maps.rs", 'assert!(MapName::new(" ../ ").is_none());'): [],
    # A folder of the test's own, by another road.
    (
        "crates/hani-app/src/app/tool_own/between_runs_tests.rs",
        'let round = kept.folder.join("within").join("..").join("first.hani");',
    ): [],
    # A path that a test is refused, and nothing reads.
    ("crates/hani-app/src/outside.rs", 'let climbing = folder.join("../program");'): [],
    (
        "crates/hani-app/src/app/presets.rs",
        r'''for name in ["../../etc/passwd", "a\0b", "CON", "x".repeat(80).as_str(), "*?<>|\""] {''',
    ): [],
    (
        "crates/hani-app/src/links.rs",
        'assert!(!may_be_opened(&format!("{ISSUES}/../../x")));',
    ): [],
    (
        "crates/hani-app/src/links.rs",
        'assert!(!may_be_opened(&format!("{NEW_ISSUE}s/../../x")));',
    ): [],
    ("crates/hani-app/src/update.rs", '"../../etc/passwd",'): [],
    (
        "crates/hani-app/src/update.rs",
        '"linux-x86_64.name = ../../../home/someone/.bashrc",',
    ): [],
}

INCLUDE = re.compile(r"\binclude(?:_[a-z0-9_]+)?!\s*[(\[{]\s*(?:r?#*\"([^\"]*)\")?")
MODULE = re.compile(r"#!?\[[^\]]*\bpath\s*=\s*\"([^\"]*)\"")
FROM_THE_CRATE = re.compile(r"CARGO_MANIFEST_(?:DIR|PATH)(?:\"\)\s*\)?\s*\.join\(\s*\"([^\"]*)\")?")
# A module of tests written in place, to the brace under its `mod`, and by its
# name a file of tests: what these alone include is in no application.
TESTS_IN_PLACE = re.compile(
    r"^( *)#\[cfg\((?:test|all\(test\b[^\n]*)\)\]\n(?: *#\[[^\n]*\n|\n)*"
    r"\1(?:pub(?:\([^)]*\))? )?mod \w+ \{\n.*?^\1\}",
    re.M | re.S,
)
TESTS_BY_NAME = re.compile(r"(?:/|_)tests(?:\.rs$|/)")
# From any quote to the next, so that no string is missed for where another
# one ended.
STRING = re.compile(r"\"(?=([^\"]*)\")")
# `".."` alone is as often a name that is refused, so it counts where a path
# is made of it.
MAKES_A_PATH = re.compile(r"(?:join|push|new|from|read_dir)\(\s*$")


def reads(file: str, text: str, crate: str, files: set) -> list:
    """What a source file names that is outside its crate's folder: for each,
    the line and the path, or None if the scan cannot tell. A path ending in
    `/` is a folder. Whole-line comments are passed over. The head of this
    file says what is not seen."""
    code = "\n".join("" if line.lstrip().startswith("//") else line for line in text.split("\n"))
    found = []

    def there(path: str) -> str | None:
        if path in files:
            return path
        return path + "/" if any(name.startswith(path + "/") for name in files) else None

    def note(at: int, named: str | None, *folders: str, only_a_file: bool = True) -> None:
        """A path, from the folders it may be meant from."""
        line = code[code.rfind("\n", 0, at) + 1 :].split("\n", 1)[0].strip()
        paths = [os.path.normpath(os.path.join(folder, named or "")) for folder in folders]
        out = [path for path in paths if not path.startswith(crate + "/")]
        # Dots alone are the start of a path that is put together.
        if named is None or (out and set(named) <= {".", "/"}):
            found.append((line, None))
            return
        led = [there(path) for path in out if there(path)]
        if led and only_a_file and led[0].endswith("/"):
            found.append((line, None))
        elif led:
            found.extend((line, path) for path in led)
        elif out and not any(there(path) for path in paths):
            found.append((line, None))

    beside = os.path.dirname(file)
    included = set()
    for one in INCLUDE.finditer(code):
        included.add(one.start(1))
        note(one.start(), one.group(1), beside)
    for one in MODULE.finditer(code):
        included.add(one.start(1))
        note(one.start(), one.group(1), beside)
    for one in FROM_THE_CRATE.finditer(code):
        included.add(one.start(1))
        note(one.start(), one.group(1), crate)
    # A test and a build script run in their crate's folder, and a path is
    # often joined to its `src`. What stands before the first `..` with no
    # slash (`rerun-if-changed=`) is not of the path, and a name put in at the
    # head of a string is a folder that is not known: both are passed over.
    for one in STRING.finditer(code):
        if ".." not in one.group(1):
            continue
        named = re.sub(r"^\{[^}]*\}/", "", one.group(1))
        named = re.sub(r"^[^/]*\.\.(?=/)", "..", named)
        parts = named.split("/")
        if one.start(1) in included or ".." not in parts:
            continue
        if parts == [".."] and not MAKES_A_PATH.search(code, max(0, one.start() - 40), one.start()):
            continue
        note(one.start(), named, crate, crate + "/src", only_a_file=False)
    return found


def missed(path: str, crate: str, crates: dict, files: set) -> list:
    """The files at a path, or under it, that the rule does not say reach the
    crate: a new one there is asked of too."""
    under = [path]
    if path.endswith("/"):
        under = [name for name in files if name.startswith(path)] + [path + "a-new-file"]
    lost = []
    for name in under:
        what, _ = gate_reach.reached(name, crates)
        if what != gate_reach.EVERYTHING and crate not in what:
            lost.append(name)
    return sorted(lost)


class TheRule(unittest.TestCase):
    crates = gate_reach.workspace(ROOT)

    def test_the_cases(self):
        for paths, steps in CASES:
            with self.subTest(paths=paths):
                self.assertEqual(gate_reach.choose(paths, self.crates, FREE, BUILD).steps, steps)

    def test_what_is_left_out_is_named_with_its_reason(self):
        why = gate_reach.choose(["crates/hani-app/src/main.rs"], self.crates, FREE, BUILD).why
        self.assertEqual(why, "left out core, gpu: nothing that differs reaches hani-core or hani-gpu")
        why = gate_reach.choose(["README.md", "x.sh"], self.crates, FREE, BUILD).why
        self.assertEqual(why, "every step, for x.sh (no row of scripts/gate_reach.py names it)")

    def test_every_crate_a_row_names_is_there(self):
        for _, reaches, _ in gate_reach.ROWS:
            if reaches != gate_reach.EVERYTHING:
                self.assertLessEqual(set(reaches), self.crates.keys())

    def test_a_row_for_a_crate_that_is_gone_runs_everything(self):
        crates = {name: crate for name, crate in self.crates.items() if name != "hani-app"}
        self.assertEqual(gate_reach.choose(["assets/x"], crates, FREE, BUILD).steps, WHOLE)


    def test_a_step_runs_the_tests_of_every_crate_that_a_change_to_it_reaches(self):
        with open(os.path.join(ROOT, "scripts", "gate.sh"), encoding="utf-8") as file:
            table = re.search(r"^declare -A crates_of=\((.*?)^\)", file.read(), re.M | re.S).group(1)
        steps = {step: names.split() for step, names in re.findall(r'\[(\w+)\]="([^"]*)"', table)}
        self.assertEqual(sorted(sum(steps.values(), [])), sorted(self.crates))
        for step, names in steps.items():
            for name in names:
                changed = [self.crates[name].folder + "/src/lib.rs"]
                self.assertIn(step, gate_reach.choose(changed, self.crates, FREE, BUILD).steps, name)


class WhatTheSourcesRead(unittest.TestCase):
    crates = gate_reach.workspace(ROOT)
    files = set(
        gate_reach.git(ROOT, "ls-files", "-z", "--cached", "--others", "--exclude-standard")
        .strip("\0")
        .split("\0")
    )

    def test_the_rule_names_every_file_a_crate_reads_outside_itself(self):
        read = set()
        by_hand = set()
        for name, crate in self.crates.items():
            for file in sorted(self.files):
                whole = os.path.join(ROOT, file)
                if not (file.startswith(crate.folder + "/") and file.endswith(".rs")):
                    continue
                if not os.path.exists(whole):
                    continue  # deleted, and not yet from the index
                with open(whole, encoding="utf-8") as source:
                    found = reads(file, source.read(), crate.folder, self.files)
                for line, path in found:
                    paths = [path]
                    if (file, line) in BY_HAND:
                        by_hand.add((file, line))
                        paths = BY_HAND[file, line]
                    for path in paths:
                        with self.subTest(file=file, line=line):
                            self.assertIsNotNone(path, "say in BY_HAND what this line reads")
                            lost = missed(path, name, self.crates, self.files)
                            self.assertEqual(lost, [], f"a row of gate_reach.py must name {name}")
                            read.add(path)
        self.assertEqual(BY_HAND.keys() - by_hand, set(), "lines of BY_HAND that are gone")
        # The scan sees what is known to be read, so it is not one of nothing.
        self.assertIn("docs/help/paints.md", read)
        self.assertIn("assets/paints/index.tsv", read)
        self.assertIn("scripts/paint_overrides.tsv", read)

    def test_what_the_application_compiles_in_is_what_its_stamp_is_made_of(self):
        app = self.crates["hani-app"]
        with open(os.path.join(ROOT, app.folder, "build.rs"), encoding="utf-8") as file:
            script = file.read()
        lists = {}
        for name in ["COMPILED_IN", "COMPILED_IN_ON_LINUX"]:
            listed = re.search(rf"^pub const {name}: \[&str; \d+\] = \[(.*?)\];", script, re.M | re.S)
            paths = STRING.findall(listed.group(1))[::2]
            lists[name] = [os.path.normpath(os.path.join(app.folder, path)) for path in paths]
            for path in lists[name]:
                self.assertTrue(os.path.exists(os.path.join(ROOT, path)), f"{path} is in {name}")
        # Another crate's own file says whether it is one for Linux alone.
        with open(os.path.join(ROOT, self.crates["hani-evdev"].folder, "src/lib.rs"), encoding="utf-8") as file:
            self.assertIn('#![cfg(target_os = "linux")]', file.read())
        seen = set()
        everything = set()
        for name in {"hani-app"} | app.needs:
            crate = self.crates[name]
            listed = lists["COMPILED_IN"]
            if name == "hani-evdev":
                listed = listed + lists["COMPILED_IN_ON_LINUX"]
            compiled = {file for file in self.files if file.startswith(crate.folder + "/src/")}
            into = {crate.folder + "/Cargo.toml", "Cargo.toml", "Cargo.lock", "rust-toolchain.toml"}
            into |= {crate.folder + "/build.rs"} & self.files
            for file in sorted(compiled):
                whole = os.path.join(ROOT, file)
                if not file.endswith(".rs") or TESTS_BY_NAME.search(file) or not os.path.exists(whole):
                    continue
                with open(whole, encoding="utf-8") as source:
                    code = TESTS_IN_PLACE.sub("", re.sub(r"(?m)^\s*//.*", "", source.read()))
                for one in [*INCLUDE.finditer(code), *MODULE.finditer(code)]:
                    into.add(os.path.normpath(os.path.join(os.path.dirname(file), one.group(1) or "")))
            lost = [
                file
                for file in sorted(into | compiled)
                if not any(file == path or file.startswith(path + "/") for path in listed)
            ]
            with self.subTest(crate=name):
                self.assertEqual(lost, [], "a list of crates/hani-app/build.rs must name them")
            seen |= into
            everything |= into | compiled
        self.assertIn("docs/help/paints.md", seen)
        # And nothing is listed that is in no application, as a file that a
        # test alone includes is not.
        for path in lists["COMPILED_IN"] + lists["COMPILED_IN_ON_LINUX"]:
            with self.subTest(listed=path):
                self.assertTrue(any(file == path or file.startswith(path + "/") for file in everything))

    def test_what_a_test_alone_includes_is_told_apart(self):
        for text, left in [
            ('a();\n#[cfg(test)]\nmod tests {\n    fn b() {}\n}\nc();', "a();\n\nc();"),
            ('#[cfg(test)]\n#[allow(dead_code)]\npub(super) mod t {\n    b!();\n}\n', "\n"),
            ('#[cfg(all(test, unix))]\nmod t {\n    b!();\n}\n', "\n"),
            ('mod a {\n    #[cfg(test)]\n    mod t {\n        b!();\n    }\n    c!();\n}', "mod a {\n\n    c!();\n}"),
            ('#[cfg(not(test))]\nmod t {\n    b!();\n}', None),
            ('#[cfg(test)]\nmod t;\nmod u {\n    b!();\n}', None),
            ('#[cfg(test)]\nuse a;\nmod u {\n    b!();\n}', None),
        ]:
            with self.subTest(text=text):
                self.assertEqual(TESTS_IN_PLACE.sub("", text), text if left is None else left)
        for file, tests in [
            ("crates/a/src/b/tests.rs", True),
            ("crates/a/src/b_tests.rs", True),
            ("crates/a/src/b/tests/c.rs", True),
            ("crates/a/src/contests.rs", False),
            ("crates/a/src/b.rs", False),
        ]:
            with self.subTest(file=file):
                self.assertEqual(bool(TESTS_BY_NAME.search(file)), tests)

    def test_the_scan_sees_each_way_out_of_a_crate(self):
        files = {"docs/WEB.md", "crates/a/src/b/c.rs", "crates/z/src/lib.rs"}
        for text, path in [
            ('include_str!("../../../../docs/WEB.md")', "docs/WEB.md"),
            ('include_bytes!(\n    "../../../../docs/WEB.md"\n)', "docs/WEB.md"),
            ('include_str!(r"../../../../docs/WEB.md")', "docs/WEB.md"),
            ('#![doc = include_str!("../../../../docs/WEB.md")]', "docs/WEB.md"),
            ('#[path = "../../../z/src/lib.rs"]', "crates/z/src/lib.rs"),
            ('#[cfg_attr(unix, path = "../../../z/src/lib.rs")]', "crates/z/src/lib.rs"),
            ('include_str!(concat!("a", "b"))', None),
            ('include_str!("../../../../not-there.txt")', None),
            ('read("../../docs/WEB.md")', "docs/WEB.md"),
            ('read_dir("../../docs")', "docs/"),
            ('read_dir("../..")', None),
            ('Path::new("src").join("..").join("..").join("docs")', None),
            ('Path::new("src").join("../../..").join("docs")', None),
            ('Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/WEB.md")', "docs/WEB.md"),
            ('Path::new(env!("CARGO_MANIFEST_DIR")).join("../z").join("src")', None),
            ('Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("../docs")', None),
            ('Path::new(env!("CARGO_MANIFEST_DIR")).parent()', None),
            ('source.join("../../../docs/WEB.md")', "docs/WEB.md"),
            ('format!("{}/new", env!("CARGO_MANIFEST_DIR"))', None),
            ('source.join("../../../docs/new.md")', None),
            ('format!("../../docs/{name}.md")', None),
            ('format!("{root}/../../docs/WEB.md")', "docs/WEB.md"),
            ('read("./../../docs/WEB.md")', "docs/WEB.md"),
            ('read("src/../../../docs/WEB.md")', "docs/WEB.md"),
            ('read("a", &x[1..], "../../docs/WEB.md")', "docs/WEB.md"),
            ('println!("cargo:rerun-if-changed=../../docs/WEB.md")', "docs/WEB.md"),
            ('PathBuf::from("..").join("docs")', None),
            ('refuse("../../etc/passwd")', None),
        ]:
            with self.subTest(text=text):
                found = reads("crates/a/src/b/c.rs", text, "crates/a", files)
                self.assertEqual({path for _, path in found}, {path})
        for text in [
            'include_str!("c.rs")',
            'Path::new(env!("CARGO_MANIFEST_DIR")).join("src")',
            'read("../src/b/c.rs")',
            'read("src/../src/b")',
            'say("wait.. /..x")',
            'name != ".."',
            '// include_str!("../../../../docs/WEB.md")',
        ]:
            with self.subTest(text=text):
                files_too = files | {"crates/a/src/b/c.rs"}
                self.assertEqual(reads("crates/a/src/b/c.rs", text, "crates/a", files_too), [])


# A cargo that builds nothing: it says what crates there are, says that it
# finished (the gate fails a step whose cargo did not), and "runs" under
# nextest the one test each crate it is asked for has if a name given is in
# its name, the renderer's in its binary `offscreen`.
CARGO = """#!/usr/bin/env python3
import os, sys
arguments = sys.argv[1:]
with open(os.environ["FAKE_LOG"], "a") as log:
    log.write(" ".join(arguments) + "\\n")
if arguments[0] == "metadata":
    print(open(os.environ["FAKE_METADATA"]).read())
else:
    print("    Finished `dev` profile in 0s", file=sys.stderr)
if arguments[:2] == ["nextest", "run"]:
    if os.environ.get("FAKE_EDIT"):
        was = open(os.environ["FAKE_EDIT"]).read()
        when = os.stat(os.environ["FAKE_EDIT"])
        open(os.environ["FAKE_EDIT"], "a").write("edited\\n")
        if os.environ.get("FAKE_BACK"):
            open(os.environ["FAKE_EDIT"], "w").write(was)
            # And the time it was written, which a tool can put back.
            os.utime(os.environ["FAKE_EDIT"], ns=(when.st_atime_ns, when.st_mtime_ns))
    if folder := os.environ.get("FAKE_SWAP"):
        # Another folder stands in its place for a while.
        os.rename(folder, folder + ".away")
        os.makedirs(folder)
        os.rmdir(folder)
        os.rename(folder + ".away", folder)
    if folder := os.environ.get("FAKE_BESIDE"):
        # What a build, an editor and a formatter leave or take away again.
        os.makedirs("target/debug", exist_ok=True)
        os.makedirs(folder + "/target", exist_ok=True)
        open(folder + "/src/.lib.rs.swp", "w").close()
        os.remove(folder + "/src/.lib.rs.swp")
    names = arguments[arguments.index("--") + 1:] if "--" in arguments else []
    count = 0
    for crate in (after for option, after in zip(arguments, arguments[1:]) if option == "-p"):
        test = crate.replace("-", "_") + "::only"
        binary = "hani-gpu::offscreen" if crate == "hani-gpu" else crate
        if os.environ.get("FAKE_UNREAD") == crate:
            print(f"        PASS [   0.001s] (1/2) {crate} hidden::one")
        if os.environ.get("FAKE_NONE") != crate and (not names or any(name in test for name in names)):
            count += 1
            print(f"        PASS [   0.001s] (1/1) {binary} {test}")
    print(f"     Summary [   0.002s] {count} tests run: {count} passed, 0 skipped")
"""


# The source of a crate, with the test that the fake cargo runs of it.
SOURCE = "mod {name} {{\n    #[test]\n    fn only() {{}}\n}}\n"


class TheNames(unittest.TestCase):
    """What `gate_names.py` reads of the sources, and what it answers."""

    def read(self, root, files, *others):
        """The tests of a crate's root, of these files. `others` are roots of
        the same crate, whose macros it may call."""
        with tempfile.TemporaryDirectory(prefix="gate-reach-test.") as folder:
            for path, text in files.items():
                os.makedirs(os.path.dirname(os.path.join(folder, path)), exist_ok=True)
                with open(os.path.join(folder, path), "w", encoding="utf-8") as file:
                    file.write(text)
            return gate_names.tests_of({path: os.path.join(folder, path) for path in (root, *others)})[root]

    def test_each_way_to_write_a_test_is_read(self):
        one = "#[test]\nfn one() {}\n"
        self.assertEqual(self.read("src/lib.rs", {"src/lib.rs": one}), {"one"})
        for lines in (
            "#[test]\n#[ignore = \"slow\"]\n#[should_panic]\nfn one() {}\n",
            "#[test]\n// fn two() {}\npub(crate) fn one() {}\n",
            "proptest! {\n    #[test]\n    fn one(a in 0..4u32) {}\n}\n",
            "#[cfg(test)]\nfn two() {}\n// #[test]\nfn three() {}\n" + one,
            "#[cfg_attr(not(windows), test)]\nfn one() {}\n",
            "#[cfg_attr(any(a, test), derive(Debug))]\nstruct A;\nfn two() {}\n" + one,
        ):
            self.assertEqual(self.read("src/lib.rs", {"src/lib.rs": lines}), {"one"}, lines)

    def test_a_module_is_followed_to_where_it_is(self):
        one = "#[test]\nfn one() {}\n"
        within = "mod a {\n    #[test]\n    fn one() {}\n    fn f() {\n    }\n}\n#[test]\nfn two() {}\n"
        self.assertEqual(self.read("src/lib.rs", {"src/lib.rs": within}), {"a::one", "two"})
        for closed in ("} // mod a\n#", "} /* mod a */\n#"):
            commented = within.replace("}\n#", closed)
            self.assertNotEqual(commented, within)
            self.assertEqual(self.read("src/lib.rs", {"src/lib.rs": commented}), {"a::one", "two"})
        for files in (
            {"src/lib.rs": "pub mod a;\n", "src/a.rs": "mod b;\n", "src/a/b.rs": one},
            {"src/lib.rs": "mod a;\n", "src/a/mod.rs": "mod b;\n", "src/a/b/mod.rs": one},
            {"src/lib.rs": "mod a {\n    mod b;\n}\n", "src/a/b.rs": one},
            {"src/lib.rs": "mod a;\n", "src/a.rs": '#[path = "b_tests.rs"]\nmod b;\n', "src/b_tests.rs": one},
            {"src/lib.rs": '#[path = "x/y.rs"]\nmod a;\n', "src/x/y.rs": "mod b;\n", "src/x/b.rs": one},
            # Inside a module written in place, a path is from that module's folder.
            {"src/lib.rs": 'mod a {\n    #[path = "c.rs"]\n    mod b;\n}\n', "src/a/c.rs": one, "src/c.rs": ""},
        ):
            self.assertEqual(self.read("src/lib.rs", files), {"a::b::one"}, files)
        # Which in a file that is not a root is under the file's own name.
        files = {
            "src/lib.rs": "mod x;\n",
            "src/x.rs": 'mod a {\n    #[path = "c.rs"]\n    mod b;\n}\n',
            "src/x/a/c.rs": one,
            "src/a/c.rs": "",
        }
        self.assertEqual(self.read("src/lib.rs", files), {"x::a::b::one"})
        # A file of `tests/` has its modules beside it.
        self.assertEqual(self.read("tests/t.rs", {"tests/t.rs": "mod a;\n", "tests/a.rs": one}), {"a::one"})

    def test_a_test_that_a_macro_makes_may_have_any_word_of_its_calls(self):
        macro = "macro_rules! made {\n    ($name:ident) => {\n        #[test]\n        fn $name() {}\n    };\n}\n"
        calls = "made!(one);\nfn other() {}\nmade!(\n    two,\n    three\n);\nfn last() {}\n"
        self.assertEqual(self.read("src/lib.rs", {"src/lib.rs": macro + calls}), {"made", "one", "two", "three"})
        # Each under the module that the call is in, whichever file that is.
        files = {
            "src/lib.rs": macro + "mod a;\nmod b {\n    made!(one);\n    mod c {\n        super::made!(two);\n    }\n}\n",
            "src/a.rs": "crate::made! {\n    three\n}\nunmade!(four);\n",
            "tests/t.rs": "a::made!(five);\n",
        }
        self.assertEqual(
            {name for name in self.read("src/lib.rs", files) if not name.endswith(("made", "super", "crate"))},
            {"b::one", "b::c::two", "a::three"},
        )
        self.assertIn("five", self.read("tests/t.rs", files, "src/lib.rs"))

    def test_a_name_answers_with_the_binaries_it_is_in(self):
        crates = {
            "a": {"--lib": {"volume::one", "mesh::two"}, "--test seams": {"volume_seam"}},
            "b": {"--bin b": {"panel::one"}},
        }
        for names, answer in (
            (["volume::"], {"a": "--lib"}),
            (["volume"], {"a": "--lib --test seams"}),
            (["seam", "one"], {"a": "--lib --test seams", "b": "--bin b"}),
            (["three"], {}),
        ):
            self.assertEqual(gate_names.where(names, crates), answer, names)

    def test_a_log_names_what_was_not_read(self):
        log = "        PASS [   0.010s] (1/4) a x::a\n        PASS [   0.020s] (2/4) a b\n"
        log += "        SLOW [> 60.000s] a::bin/a slow\n     SIGSEGV [   1.000s] (3/4) a::t c\n"
        log += "        FAIL [   0.100s] (4/4) a::t d\n     Summary [   1.000s] 4 tests run: 2 passed\n"
        log += "        FAIL [   0.100s] (4/4) a::t d\n"
        # As CI writes it, with CARGO_TERM_COLOR=always.
        log += "\x1b[32;1m        PASS\x1b[0m [   2.739s] (5/5) \x1b[35;1ma::t\x1b[0m \x1b[34;1me\x1b[0m\n"
        self.assertEqual(gate_names.unread(log, {"a": {"--lib": {"x::a"}, "--test t": {"d"}}}), ["b", "c", "e"])
        # A test of the name in another crate is not this one's.
        self.assertEqual(gate_names.unread(log, {"a": {"--test t": {"d"}}, "b": {"--lib": {"b"}}}), ["b", "c", "e", "x::a"])
        self.assertEqual(
            gate_names.ran(log),
            {
                ("a", "x::a"): "PASS",
                ("a", "b"): "PASS",
                ("a::t", "c"): "SIGSEGV",
                ("a::t", "d"): "FAIL",
                ("a::t", "e"): "PASS",
            },
        )

    def test_a_log_of_every_test_has_each_crate_and_nothing_unread(self):
        crates = {"a": {"--lib": {"x::a"}, "--test t": {"d"}}, "b": {"--lib": {"e"}}, "none": {"--lib": set()}}
        whole = "        PASS [   0.010s] (1/2) a x::a\n        FAIL [   0.020s] (2/2) b e\n"
        self.assertEqual(gate_names.amiss(whole, crates), [])
        self.assertEqual(
            gate_names.amiss(whole.replace(" e\n", " f\n"), crates),
            ["scripts/gate_names.py did not read f"],
        )
        self.assertEqual(gate_names.amiss(whole.replace(" b e", " a d"), crates), ["no test of b is in the log"])
        # Nor does a log with nothing in it pass, or one that nextest wrote no
        # test in.
        for empty in ("", "error: could not compile `a`\n"):
            self.assertEqual(
                gate_names.amiss(empty, crates), ["no test of a is in the log", "no test of b is in the log"]
            )

    def test_the_log_is_asked_of_this_tree_and_what_is_amiss_fails(self):
        with tempfile.TemporaryDirectory(prefix="gate-reach-test.") as folder:
            log = os.path.join(folder, "log")

            def asked(text):
                with open(log, "w", encoding="utf-8") as file:
                    file.write(text)
                command = [sys.executable, os.path.join(ROOT, "scripts", "gate_names.py"), "--all", log]
                done = subprocess.run(command, capture_output=True, text=True)
                return done.returncode, done.stdout.splitlines()

            silent = sorted(f"no test of {crate} is in the log" for crate in gate_reach.workspace(ROOT))
            self.assertEqual(asked(""), (1, silent))
            tests = {crate: next(iter(sorted(set().union(*found.values())))) for crate, found in gate_names.binaries().items()}
            whole = "".join(f"        PASS [   0.001s] (1/9) {crate} {test}\n" for crate, test in tests.items())
            self.assertEqual(asked(whole), (0, []))
            for asks in ("--all", "--unread", "--ran"):
                command = [sys.executable, os.path.join(ROOT, "scripts", "gate_names.py"), asks, log + "-gone"]
                done = subprocess.run(command, capture_output=True, text=True)
                said = f"gate_names: no log could be read at {log}-gone: No such file or directory\n"
                self.assertEqual((done.returncode, done.stdout, done.stderr), (1, "", said), asks)

    def test_every_file_of_the_crates_with_a_test_is_read(self):
        seen = set()
        lines_of = gate_names.lines_of

        def noted(path):
            seen.add(os.path.realpath(path))
            return lines_of(path)

        gate_names.lines_of = noted
        self.addCleanup(setattr, gate_names, "lines_of", lines_of)
        gate_names.binaries()
        self.assertTrue(seen)
        for folder, _, names in os.walk(os.path.join(ROOT, "crates")):
            for path in (os.path.join(folder, name) for name in names if name.endswith(".rs")):
                if any(gate_names.A_TEST.match(line) for line in lines_of(path)):
                    self.assertIn(os.path.realpath(path), seen)


class ARepository(unittest.TestCase):
    """A small repository with the four crates, and a branch of `main`."""

    def setUp(self):
        folder = tempfile.TemporaryDirectory(prefix="gate-reach-test.")
        self.addCleanup(folder.cleanup)
        self.top = os.path.realpath(folder.name)
        self.root = os.path.join(self.top, "tree")
        kept = {key: value for key, value in os.environ.items() if key in ("PATH", "HOME", "LANG")}
        os.makedirs(os.path.join(self.top, "temporary"))
        self.environment = kept | {
            "GIT_CONFIG_GLOBAL": "/dev/null",
            "GIT_CONFIG_SYSTEM": "/dev/null",
            "GIT_AUTHOR_NAME": "a",
            "GIT_AUTHOR_EMAIL": "a@example.com",
            "GIT_COMMITTER_NAME": "a",
            "GIT_COMMITTER_EMAIL": "a@example.com",
            "TMPDIR": os.path.join(self.top, "temporary"),
        }
        os.makedirs(self.root)
        self.git("init", "--quiet", "--initial-branch=main")
        self.write("README.md", "one\n")
        for crate in ("hani-core", "hani-gpu", "hani-app", "hani-evdev"):
            self.write(f"crates/{crate}/src/lib.rs", f"// {crate}\n" * 9 + SOURCE.format(name=crate.replace("-", "_")))
        self.base = self.commit("the first")
        self.main_is(self.base)
        self.git("checkout", "--quiet", "-b", "claude/x")

    def git(self, *arguments):
        done = subprocess.run(
            ["git", *arguments], cwd=self.root, env=self.environment, capture_output=True, text=True
        )
        self.assertEqual(done.returncode, 0, done.stderr)
        return done.stdout.strip()

    def write(self, path, text):
        whole = os.path.join(self.root, path)
        os.makedirs(os.path.dirname(whole), exist_ok=True)
        with open(whole, "w", encoding="utf-8") as file:
            file.write(text)

    def commit(self, message):
        self.git("add", "--all")
        self.git("commit", "--quiet", "--allow-empty", "-m", message)
        return self.git("rev-parse", "HEAD")

    def main_is(self, commit):
        self.git("update-ref", "refs/remotes/origin/main", commit)


class WhatDiffers(ARepository):
    """What git is asked."""

    def differing(self):
        base = gate_reach.compared_with(self.root)
        return gate_reach.differing(self.root, base, gate_reach.working_tree(self.root))

    def test_a_rename_counts_both_names(self):
        self.git("mv", "crates/hani-core/src/lib.rs", "docs.md")
        self.commit("moved")
        self.assertEqual(self.differing(), ["crates/hani-core/src/lib.rs", "docs.md"])

    def test_a_deleted_file_counts_committed_or_not(self):
        os.remove(os.path.join(self.root, "crates/hani-core/src/lib.rs"))
        self.assertEqual(self.differing(), ["crates/hani-core/src/lib.rs"])
        self.commit("gone")
        self.assertEqual(self.differing(), ["crates/hani-core/src/lib.rs"])

    def test_what_is_not_committed_counts_and_the_index_is_left_alone(self):
        self.write(".gitignore", "ignored\n")
        self.commit("ignore")
        self.write("README.md", "staged\n")
        self.git("add", "README.md")
        self.write("crates/hani-gpu/src/lib.rs", "changed\n")
        self.write("new \u00e9\n.txt", "untracked\n")
        self.write("ignored", "ignored\n")
        before = self.git("status", "--porcelain")
        self.assertEqual(
            self.differing(),
            [".gitignore", "README.md", "crates/hani-gpu/src/lib.rs", "new \u00e9\n.txt"],
        )
        self.assertEqual(self.git("status", "--porcelain"), before)

    def test_a_folder_that_was_moved_counts_and_one_that_was_written_in_does_not(self):
        def touched():
            when, what = gate_reach.touched(self.root, "HEAD").split(" ", 1)
            return int(when), what

        first, _ = touched()
        for folder in ("crates", "crates/hani-core", "crates/hani-core/src", "."):
            # A file system's clock moves by the kernel's tick, 10 ms at the
            # longest: two folders moved within one have the same time, and
            # neither is the later.
            time.sleep(0.02)
            whole = os.path.normpath(os.path.join(self.root, folder))
            os.rename(whole, whole + ".away")
            os.rename(whole + ".away", whole)
            when, what = touched()
            self.assertEqual(what, folder + "/")
            self.assertGreaterEqual(when, first)
            first = when
        for folder in ("crates/hani-core/src", "crates", "."):
            made = os.path.join(self.root, folder, "target")
            os.makedirs(made)
            self.assertLessEqual(touched()[0], first, folder)
            os.rmdir(made)
            self.assertLessEqual(touched()[0], first, folder)

    def test_a_branch_with_main_merged_into_it_counts_its_own_files(self):
        self.write("README.md", "mine\n")
        self.commit("mine")
        self.git("checkout", "--quiet", "--detach", self.base)
        self.write("crates/hani-core/src/lib.rs", "main's\n")
        newer = self.commit("main's")
        self.git("checkout", "--quiet", "claude/x")
        self.git("merge", "--quiet", "--no-edit", newer)
        # A stale origin/main: main's own files count too.
        self.assertEqual(self.differing(), ["README.md", "crates/hani-core/src/lib.rs"])
        self.main_is(newer)
        self.assertEqual(self.differing(), ["README.md"])

    def test_a_branch_cut_from_another_that_merged_is_compared_with_main(self):
        self.write("crates/hani-core/src/lib.rs", "half done\n")
        half = self.commit("WIP: another branch's")
        self.write("README.md", "mine\n")
        self.commit("mine")
        # The other branch goes on, and merges.
        self.git("checkout", "--quiet", "--detach", half)
        self.write("crates/hani-core/src/lib.rs", "whole\n")
        whole = self.commit("whole")
        self.git("checkout", "--quiet", "--detach", self.base)
        self.git("merge", "--quiet", "--no-ff", "--no-edit", whole)
        self.main_is(self.git("rev-parse", "HEAD"))
        self.git("checkout", "--quiet", "claude/x")
        self.assertEqual(self.git("merge-base", "HEAD", "origin/main"), half)
        self.assertEqual(gate_reach.compared_with(self.root), self.base)
        self.assertEqual(self.differing(), ["README.md", "crates/hani-core/src/lib.rs"])

    def test_no_main_and_an_unrelated_main_have_no_answer(self):
        self.git("checkout", "--quiet", "--orphan", "other")
        other = self.commit("unrelated")
        self.git("checkout", "--quiet", "claude/x")
        self.main_is(other)
        self.assertIsNone(gate_reach.compared_with(self.root))
        self.git("update-ref", "-d", "refs/remotes/origin/main")
        self.assertIsNone(gate_reach.compared_with(self.root))


class TheGate(ARepository):
    """gate.sh itself, with a cargo that builds nothing."""

    def setUp(self):
        super().setUp()
        for script in ("gate.sh", "gate_names.py", "gate_reach.py", "cargo-serial.sh", "web-flags.sh", "clippy-platforms.sh"):
            os.makedirs(os.path.join(self.root, "scripts"), exist_ok=True)
            shutil.copy2(os.path.join(ROOT, "scripts", script), os.path.join(self.root, "scripts"))
        for free in ("scripts/no-dashes.sh", ".claude/hooks/guide-on-read.py"):
            self.write(free, "")
            os.chmod(os.path.join(self.root, free), 0o755)
        self.write("scripts/gate_reach_test.py", "")
        self.write("scripts/float_ranges_test.py", "")
        self.write("scripts/instruments_test.py", "")
        self.write("scripts/test_cost_test.py", "")
        self.write("scripts/changelog_test.py", "")
        self.write("scripts/draft_release_test.py", "")
        self.write(".gitignore", "target\n")
        self.main_is(self.commit("the gate"))

        needs = {
            "hani-core": [],
            "hani-gpu": ["hani-core"],
            "hani-app": ["hani-core", "hani-gpu", "hani-evdev"],
            "hani-evdev": [],
        }
        folder = {name: os.path.join(self.root, "crates", name) for name in needs}
        packages = [
            {
                "name": name,
                "manifest_path": os.path.join(folder[name], "Cargo.toml"),
                "dependencies": [{"path": folder[need]} for need in needs[name]],
                "targets": [
                    {
                        "name": name.replace("-", "_"),
                        "kind": ["lib"],
                        "src_path": os.path.join(folder[name], "src/lib.rs"),
                        "test": True,
                    }
                ],
            }
            for name in needs
        ]
        tools = os.path.join(self.top, "tools")
        os.makedirs(tools)
        with open(os.path.join(tools, "cargo"), "w", encoding="utf-8") as file:
            file.write(CARGO)
        os.chmod(os.path.join(tools, "cargo"), 0o755)
        # Asked which targets it has, and never to fetch one.
        with open(os.path.join(tools, "rustup"), "w", encoding="utf-8") as file:
            file.write('#!/bin/sh\n[ "$2" = list ] && echo x86_64-pc-windows-msvc && echo aarch64-apple-darwin\n')
        os.chmod(os.path.join(tools, "rustup"), 0o755)
        with open(os.path.join(self.top, "metadata"), "w", encoding="utf-8") as file:
            json.dump({"packages": packages}, file)
        self.environment |= {
            "PATH": tools + os.pathsep + self.environment["PATH"],
            "FAKE_LOG": os.path.join(self.top, "log"),
            "FAKE_METADATA": os.path.join(self.top, "metadata"),
        }

    def change(self, crate):
        with open(os.path.join(self.root, "crates", crate, "src/lib.rs"), "a") as file:
            file.write("// changed\n")

    def gate(self, *arguments, **environment):
        """The exit status, what it printed, and the crates it tested."""
        log = self.environment["FAKE_LOG"]
        open(log, "w", encoding="utf-8").close()
        done = subprocess.run(
            ["bash", "scripts/gate.sh", *arguments],
            cwd=self.root,
            env=self.environment | environment,
            capture_output=True,
            text=True,
            timeout=60,
        )
        with open(log, encoding="utf-8") as file:
            asked = file.read().splitlines()
        return done.returncode, done.stdout + done.stderr, [
            line.removeprefix("nextest run ") for line in asked if line.startswith("nextest run ")
        ]

    def test_with_no_argument_it_is_the_whole_gate(self):
        status, said, tested = self.gate()
        self.assertEqual((status, len(tested)), (0, 3), said)
        self.assertIn("gate: the whole gate\n", said)
        for step in WHOLE:
            self.assertIn(f"  ok      {step}  ", said)

    def test_changed_runs_what_is_reached_and_names_what_it_stood_on(self):
        self.change("hani-app")
        status, said, tested = self.gate("--changed")
        self.assertEqual((status, tested), (0, ["-p hani-app -p hani-evdev"]), said)
        at = self.git("rev-parse", "--short", "HEAD")
        self.assertIn(f"gate: {at} and 1 uncommitted file, load", said)
        line = f"gate: --changed, against main at {at}, 1 file differs: left out core, gpu: "
        self.assertEqual(said.count(line), 2, said)
        self.commit("changed")
        self.assertIn(f"gate: {self.git('rev-parse', '--short', 'HEAD')}, load", self.gate("--changed")[1])

    def test_changed_without_a_main_runs_every_step(self):
        self.git("update-ref", "-d", "refs/remotes/origin/main")
        status, said, tested = self.gate("--changed")
        self.assertEqual((status, len(tested)), (0, 3), said)
        self.assertIn("gate: --changed, no commit of origin/main to compare with: every step\n", said)

    def test_a_rule_that_fails_runs_every_step_and_fails_a_chosen_gate(self):
        self.write("scripts/gate_reach.py", "raise SystemExit(1)\n")
        self.commit("a rule that fails")
        status, said, tested = self.gate("--changed")
        self.assertEqual((status, len(tested)), (1, 3), said)
        self.assertIn("gate: --changed, scripts/gate_reach.py gave no answer: every step\n", said)
        for step in WHOLE:
            self.assertIn(f"  ok      {step}  ", said)
        self.assertIn("FAILED  tree  the files changed while the gate ran, or git could not say", said)

    def test_a_tree_that_changes_while_the_gate_runs_fails_a_chosen_gate(self):
        self.change("hani-app")
        edit = os.path.join(self.root, "crates/hani-core/src/lib.rs")
        status, said, _ = self.gate("--changed", FAKE_EDIT=edit)
        self.assertEqual(status, 1, said)
        self.assertIn("FAILED  tree  the files changed", said)
        # The line at the end names what the steps began on, though two files
        # differ by then.
        self.assertIn(f"gate: {self.git('rev-parse', '--short', 'HEAD')} and 1 uncommitted file, load", said)

    def test_a_file_edited_and_put_back_while_the_gate_runs_fails_it_too(self):
        self.change("hani-app")
        edit = os.path.join(self.root, "crates/hani-core/src/lib.rs")
        status, said, _ = self.gate("--changed", FAKE_EDIT=edit, FAKE_BACK="yes")
        self.assertEqual(status, 1, said)
        line = "FAILED  tree  written or moved while the gate ran, though now as it was: crates/hani-core/src/lib.rs\n"
        self.assertIn(line, said)
        # The whole gate says so, and does not fail for it.
        status, said, _ = self.gate(FAKE_EDIT=edit, FAKE_BACK="yes")
        self.assertEqual(status, 0, said)
        self.assertIn("note    tree  written or moved while the gate ran", said)

    def test_a_folder_moved_away_and_back_while_the_gate_runs_fails_it_too(self):
        # The times of what is in it say nothing.
        self.change("hani-app")
        status, said, _ = self.gate("--changed", FAKE_SWAP=os.path.join(self.root, "crates/hani-core"))
        self.assertEqual(status, 1, said)
        self.assertIn("written or moved while the gate ran, though now as it was: crates/hani-core/\n", said)

    def test_what_comes_and_goes_beside_the_sources_does_not_fail_it(self):
        self.change("hani-app")
        # The folder was moved before the gate, and what is made in it then
        # takes away the sign of that, which is no move either.
        core = os.path.join(self.root, "crates/hani-core")
        os.rename(core, core + ".away")
        os.rename(core + ".away", core)
        status, said, _ = self.gate("--changed", FAKE_BESIDE=core)
        self.assertEqual(status, 0, said)
        self.assertNotIn("  tree  ", said)

    def test_the_tests_named_run_in_the_crates_reached(self):
        self.change("hani-gpu")
        status, said, tested = self.gate("--tests", "app::only")
        self.assertEqual(status, 0, said)
        self.assertEqual(tested, ["-p hani-app --lib -- app::only"])
        self.assertIn("  ok      tests  app::only: 1 ran", said)
        self.assertNotIn("ok      release", said)
        self.assertIn(
            ", 1 file differs: of the tests only those named, in hani-app --lib; left out release,"
            " and what nothing that differs reaches: core,"
            " and what has no test of those names: gpu\n",
            said,
        )
        # Where every step is reached, the line does not say that they all ran.
        self.change("hani-core")
        status, said, tested = self.gate("--tests", "app::only", "gpu", "core")
        self.assertEqual((status, len(tested)), (0, 3), said)
        binaries = "hani-core --lib, hani-gpu --lib, hani-app --lib"
        self.assertIn(f": of the tests only those named, in {binaries}; left out release\n", said)
        self.assertNotIn("every step", said)

    def test_the_small_crate_only_the_application_uses_is_run_by_its_step(self):
        self.change("hani-evdev")
        status, said, tested = self.gate("--changed")
        self.assertEqual((status, tested), (0, ["-p hani-app -p hani-evdev"]), said)
        for names, asked, binaries in (
            (["evdev::only"], "-p hani-evdev --lib -- evdev::only", "hani-evdev --lib"),
            (["app::only"], "-p hani-app --lib -- app::only", "hani-app --lib"),
            (["only"], "-p hani-app --lib -p hani-evdev --lib -- only", "hani-app --lib, hani-evdev --lib"),
        ):
            status, said, tested = self.gate("--tests", *names)
            self.assertEqual((status, tested), (0, [asked]), said)
            self.assertIn(f"of the tests only those named, in {binaries}; left out", said)
            self.assertIn(f"  ok      tests  {names[0]}: ", said)
        # The application's tests passing say nothing of this crate's.
        status, said, _ = self.gate("--changed", FAKE_NONE="hani-evdev")
        self.assertEqual(status, 1, said)
        self.assertIn("(no test of hani-evdev passed)", said)
        status, said, _ = self.gate("--changed", FAKE_UNREAD="hani-evdev")
        self.assertEqual(status, 1, said)
        self.assertIn("(scripts/gate_names.py did not read hidden::one)", said)

    def test_without_the_names_what_is_reached_is_built_whole(self):
        self.change("hani-gpu")
        self.write("scripts/gate_names.py", "raise SystemExit(1)\n")
        self.commit("a reader that fails")
        status, said, tested = self.gate("--tests", "app::only")
        self.assertNotEqual(status, 0, said)
        whole = ("-p hani-core", "-p hani-gpu", "-p hani-app -p hani-evdev")
        self.assertEqual(tested, [f"{packages} -- app::only" for packages in whole])
        # Nor is a step passed whose log it could not be asked of.
        self.assertIn("(scripts/gate_names.py did not read its log)", said)

    def test_a_name_that_is_read_wrongly_does_not_pass(self):
        # Its binary is built, and the runner says that no such test is there.
        self.write("crates/hani-app/src/lib.rs", SOURCE.format(name="imagined"))
        status, said, tested = self.gate("--tests", "imagined")
        self.assertEqual((status, tested), (1, ["-p hani-app --lib -- imagined"]), said)
        self.assertIn("FAILED  tests  imagined: no test of that name ran", said)

    def test_a_test_that_ran_and_was_not_read_fails_its_step(self):
        for arguments in ((), ("--tests", "core::only")):
            self.change("hani-core")
            status, said, _ = self.gate(*arguments, FAKE_UNREAD="hani-core")
            self.assertEqual(status, 1, said)
            self.assertIn("(scripts/gate_names.py did not read hidden::one)", said)

    def test_a_name_that_no_test_has_fails(self):
        self.change("hani-gpu")
        status, said, _ = self.gate("--tests", "app::only", "nothing")
        self.assertEqual(status, 1, said)
        self.assertIn("FAILED  tests  nothing: no test of that name ran", said)
        # The core's is not reached, so it is not run, and that is said.
        self.assertEqual(self.gate("--tests", "core::only")[0], 1)
        # What the test runner writes after a name is not in the name.
        self.change("hani-core")
        status, said, _ = self.gate("--tests", "core::only", "panic")
        self.assertEqual(status, 1, said)
        self.assertIn("  ok      tests  core::only: 1 ran", said)
        self.assertIn("FAILED  tests  panic: no test of that name ran", said)

    def test_a_platform_that_is_there_is_not_fetched_however_slowly_it_is_said(self):
        with open(os.path.join(self.top, "tools", "rustup"), "w", encoding="utf-8") as file:
            file.write(
                '#!/bin/sh\n[ "$2" = list ] || exit 1\n'
                "echo x86_64-pc-windows-msvc\nsleep 0.2\necho aarch64-apple-darwin\n"
            )
        status, said, _ = self.gate("platforms")
        self.assertEqual(status, 0, said)

    def test_no_flags_for_the_browser_fail_its_step_and_no_other_is_kept_from_running(self):
        self.write("scripts/web-flags.sh", "#!/bin/sh\nexit 3\n")
        os.chmod(os.path.join(self.root, "scripts/web-flags.sh"), 0o755)
        status, said, tested = self.gate("wasm", "app")
        self.assertEqual((status, len(tested)), (1, 1), said)
        self.assertIn("FAILED  wasm  exit 3", said)
        self.assertRegex(said, r"  ok      app ")

    def test_what_it_does_not_take_is_refused(self):
        for arguments in (["--tests"], ["--tests", ""], ["--tests", "--ignored"]):
            self.assertEqual(self.gate(*arguments)[0], 64, arguments)
        for arguments in (["--changed", "core"], ["--other"], ["nothing"], [" "]):
            self.assertEqual(self.gate(*arguments)[0], 64, arguments)


if __name__ == "__main__":
    unittest.main()
