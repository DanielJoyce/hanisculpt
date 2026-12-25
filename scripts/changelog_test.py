#!/usr/bin/env python3
# SPDX-License-Identifier: AGPL-3.0-only
"""Tests of scripts/changelog.py, and its check of this checkout's own
entries. In CI and in scripts/gate.sh; nothing is built."""

import contextlib
import io
import os
import random
import sys
import tempfile
import unittest
from unittest import mock

sys.dont_write_bytecode = True
import changelog

HEAD = "# Changelog\n\nWhat it is.\n\n"
TOP = f"{HEAD}{changelog.UNRELEASED}\n\n{changelog.THE_LINE}\n"
OLD = "\n## 0.1.7 (2026-01-02)\n\n### Added: old\n\nOld text.\n"


def entry(what: str) -> str:
    return f"### Fixed: {what}\n\nThe text of {what}.\n"


class AChangelog(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory(prefix="changelog.")
        self.addCleanup(folder.cleanup)
        self.root = folder.name
        self.write(changelog.LOG, TOP + OLD)

    def write(self, path, text):
        path = os.path.join(self.root, path)
        os.makedirs(os.path.dirname(path), exist_ok=True)
        with open(path, "w", encoding="utf-8", newline="") as file:
            file.write(text)

    def entries(self, *names):
        for name in names:
            self.write(f"{changelog.FOLDER}/{name}.md", entry(name))

    def log(self):
        return changelog.read(os.path.join(self.root, changelog.LOG))

    def run_it(self, *arguments):
        """The exit status, and what was said on each of the two streams."""
        out, err = io.StringIO(), io.StringIO()
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            status = changelog.main(self.root, list(arguments))
        return status, out.getvalue(), err.getvalue()

    def test_the_highest_ticket_is_first_whatever_order_the_folder_is_read_in(self):
        wanted = ["720", "720-again", "99", "7", "0-001-old", "0-002-older"]
        self.entries(*wanted)
        listed = os.listdir(os.path.join(self.root, changelog.FOLDER))
        for seed in range(10):
            random.Random(seed).shuffle(listed)
            with mock.patch.object(os, "listdir", return_value=list(listed)):
                self.assertEqual(changelog.names(self.root), [f"{name}.md" for name in wanted])

    def test_the_notes_are_the_entries_with_a_blank_line_between(self):
        self.entries("7", "720")
        self.assertEqual(self.run_it("notes"), (0, f"{entry('720')}\n{entry('7')}", ""))

    def test_with_no_entry_the_notes_are_the_newest_named_section(self):
        self.assertEqual(self.run_it("notes")[1], "### Added: old\n\nOld text.\n")
        self.write(changelog.LOG, TOP)
        self.assertEqual(self.run_it("notes"), (0, "", ""))

    def test_an_entry_that_is_badly_made_still_gets_into_the_notes(self):
        self.write(f"{changelog.FOLDER}/new.md", "no heading\n")
        self.assertEqual(self.run_it("notes")[:2], (0, "no heading\n"))

    def test_a_release_puts_the_entries_in_and_removes_their_files(self):
        self.entries("7", "720")
        notes = self.run_it("notes")[1]
        self.assertEqual(self.run_it("release", "0.1.8", "2026-12-25")[0], 0)
        self.assertEqual(self.log(), f"{TOP}\n## 0.1.8 (2026-12-25)\n\n{notes}{OLD}")
        self.assertEqual(changelog.names(self.root), [])
        self.assertEqual(sorted(os.listdir(self.root)), [changelog.LOG, changelog.FOLDER])
        # The build that carries the release shows what the last one did, and
        # the next entry begins again.
        self.assertEqual(self.run_it("notes")[1], notes)
        self.assertEqual(self.run_it("check")[0], 0)
        self.entries("721")
        self.assertEqual(self.run_it("notes")[1], entry("721"))

    def test_a_release_that_is_refused_changes_nothing(self):
        self.assertEqual(self.run_it("release", "0.1.8", "2026-12-25")[0], 1, "with no entry")
        self.entries("720")
        for version, date in (("0.1.7", "2026-12-25"), ("next", "2026-12-25"), ("0.1.8", "2026-13-01")):
            self.assertNotEqual(self.run_it("release", version, date)[0], 0, (version, date))
        self.write(f"{changelog.FOLDER}/7.md", "no heading\n")
        self.assertEqual(self.run_it("release", "0.1.8", "2026-12-25")[0], 1, "with a fault")
        self.assertEqual(self.log(), TOP + OLD)
        self.assertEqual(changelog.names(self.root), ["720.md", "7.md"])

    def test_a_release_cut_short_has_lost_nothing(self):
        self.entries("7", "720")
        with mock.patch.object(os, "remove", side_effect=OSError), self.assertRaises(OSError):
            self.run_it("release", "0.1.8", "2026-12-25")
        self.assertIn(entry("7"), self.log())
        self.assertEqual(self.run_it("release", "0.1.8", "2026-12-25")[0], 1)

    def test_a_well_made_entry_has_no_fault(self):
        for text in (
            entry("it"),
            "### The first public build\n\nIt is out.\n\n#### Added\n\n- A thing.\n",
            "### Added: a command\n\n```\n# not a heading\n```\n",
        ):
            self.assertIsNone(changelog.fault_of("720.md", text), text)

    def test_each_fault_of_an_entry_is_found(self):
        for name in ("new.md", "720.txt", "720-Notes.md", "720_notes.md", "README.md"):
            self.assertIn("is not named", changelog.fault_of(name, entry("it")) or "", name)
        for text, wrong in (
            ("", "begin with a heading"),
            ("Fixed: it\n\nText.\n", "begin with a heading"),
            ("## Fixed: it\n\nText.\n", "begin with a heading"),
            ("### Fixed: it\n", "text under its heading"),
            ("### Fixed: it\nText.\n", "text under its heading"),
            (entry("it") + "\n" + entry("that"), "second heading"),
            ("### Fixed: it\n\nText.", "one plain end of line"),
            (entry("it") + "\n", "one plain end of line"),
            (entry("it").replace("\n", "\r\n"), "text under its heading"),
        ):
            self.assertIn(wrong, changelog.fault_of("720.md", text) or "no fault", text)

    def test_an_entry_written_to_the_changelog_itself_is_a_fault(self):
        self.assertEqual(self.run_it("check")[0], 0)
        self.write(changelog.LOG, f"{TOP}\n{entry('it')}{OLD}")
        status, _, said = self.run_it("check")
        self.assertEqual(status, 1)
        self.assertIn("changelog.d/<ticket>.md", said)

    def test_a_command_it_does_not_know_is_refused(self):
        for arguments in ((), ("cut",), ("check", "more"), ("release", "0.1.8")):
            self.assertEqual(self.run_it(*arguments)[0], 64, arguments)


class ThisCheckout(unittest.TestCase):
    def test_its_entries_and_its_changelog_have_no_fault(self):
        self.assertEqual(changelog.faults(changelog.ROOT), [])


if __name__ == "__main__":
    unittest.main()
