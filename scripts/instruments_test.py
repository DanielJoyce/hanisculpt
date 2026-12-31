#!/usr/bin/env python3
# SPDX-License-Identifier: AGPL-3.0-only
"""Every ignored test, and every bench, is named in a document (issue 465).

An ignored test is run by hand or not at all, so one that no document names
is one that nobody knows to run: thirteen were found so. Each is to be named
in a file under `docs/`, with what it is for and how it is run: what prints a
cost in `docs/PERFORMANCE.md`, what makes a picture to look at in
`docs/DRIVING-THE-APP.md`. A bench is a file of a crate's `benches/`, and is
named as `benches/NAME.rs`.

The sources are read and nothing is built. What it cannot see: an `#[ignore]`
that a macro writes. Whether the line beside the name is still true is for a
reader.
"""

import os
import re
import subprocess
import tempfile
import unittest

ROOT = os.path.dirname(os.path.dirname(os.path.realpath(__file__)))

# The attribute, with no comment or string before it on its line, and the first
# `fn` after it.
IGNORED = re.compile(r"^(?:(?!//)[^\n\"])*?#\[\s*(?:ignore\b|cfg_attr\([^\]]*?\bignore\b)", re.M)
A_FUNCTION = re.compile(r"^[ \t]*(?:pub(?:\([^)]*\))?\s+)?(?:async\s+)?fn\s+(\w+)", re.M)


def files(root, *patterns):
    """The files git has or would take, by name."""
    said = subprocess.run(
        ["git", "ls-files", "-z", "-co", "--exclude-standard", "--", *patterns],
        cwd=root, check=True, capture_output=True, text=True,
    ).stdout
    return sorted({name for name in said.split("\0") if name and os.path.exists(os.path.join(root, name))})


def read(root, name):
    with open(os.path.join(root, name), encoding="utf-8") as file:
        return file.read()


def instruments(root):
    """Each ignored test and each bench: what a document calls it, and where
    it is."""
    found = []
    for name in files(root, "*.rs"):
        if os.path.basename(os.path.dirname(name)) == "benches":
            found.append((f"benches/{os.path.basename(name)}", name))
        text = read(root, name)
        for at in IGNORED.finditer(text):
            function = A_FUNCTION.search(text, at.end())
            line = text.count("\n", 0, at.start()) + 1
            found.append((function[1] if function else "a test with no name", f"{name}:{line}"))
    return found


def named_nowhere(root):
    said = "\n".join(read(root, name) for name in files(root, "docs/*.md"))
    return [
        f"{where}: {called}"
        for called, where in instruments(root)
        if not re.search(rf"(?<!\w){re.escape(called)}(?!\w)", said)
    ]


class Instruments(unittest.TestCase):
    def test_each_is_named_in_a_document(self):
        self.assertGreater(len(instruments(ROOT)), 50, "the scan reads nothing")
        unnamed = named_nowhere(ROOT)
        self.assertEqual(unnamed, [], "\nnamed in no document (see the head of this script):\n" + "\n".join(unnamed))

    def planted(self, document):
        with tempfile.TemporaryDirectory(prefix="hani-instruments-") as root:
            subprocess.run(["git", "init", "-q", root], check=True)
            for name, text in {
                "docs/X.md": document,
                "crates/a/benches/speed.rs": "fn main() {}\n",
                "crates/a/src/lib.rs": "#[test]\n#[ignore = \"by hand\"]\nfn what_it_costs() {}\n"
                "    #[test]\n    #[ignore]\n    #[should_panic]\n    fn a_picture() {}\n"
                "#[test] #[ignore]\nfn beside_it() {}\n"
                "#[test]\n#[cfg_attr(\n    not(unix),\n    ignore = \"unix\"\n)]\nfn on_unix() {}\n"
                "// #[ignore]\n#[test]\nfn a_check() {}\n",
            }.items():
                os.makedirs(os.path.dirname(os.path.join(root, name)), exist_ok=True)
                with open(os.path.join(root, name), "w", encoding="utf-8") as file:
                    file.write(text)
            return [line.rsplit(" ", 1)[1] for line in named_nowhere(root)]

    def test_one_that_is_named_nowhere_is_found(self):
        self.assertEqual(
            self.planted("nothing\n"),
            ["benches/speed.rs", "what_it_costs", "a_picture", "beside_it", "on_unix"],
        )

    def test_a_longer_name_is_not_its_name(self):
        self.assertEqual(
            self.planted("`benches/speed.rs`, `what_it_costs_now`, `a_picture`, beside_it, on_unix\n"), ["what_it_costs"]
        )


if __name__ == "__main__":
    unittest.main()
