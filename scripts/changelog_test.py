#!/usr/bin/env python3
# SPDX-License-Identifier: AGPL-3.0-only
"""Tests of scripts/changelog.py, and its check of this checkout's own
entries. In CI and in scripts/gate.sh; nothing is built."""

import contextlib
import io
import os
import random
import shutil
import subprocess
import sys
import tempfile
import unittest
from unittest import mock

sys.dont_write_bytecode = True
import changelog

HEAD = "# Changelog\n\nWhat it is.\n\n"
TOP = f"{HEAD}{changelog.UNRELEASED}\n\n{changelog.THE_LINE}\n"
OLD = "\n## 0.1.7 (2026-01-02)\n\nWhat is good in it.\n\n**New**\n- Old.\n\n### Added: old\n\nOld text.\n"
FULL = f"([in full]({changelog.IN_FULL})):\n\n"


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

    def test_the_notes_are_a_line_an_entry(self):
        self.entries("7", "720")
        said = f"2 changes since 0.1.7 {FULL}- Fixed: 720\n- Fixed: 7\n"
        self.assertEqual(self.run_it("notes"), (0, said, ""))
        os.remove(os.path.join(self.root, changelog.FOLDER, "7.md"))
        self.assertEqual(self.run_it("notes")[1], f"1 change since 0.1.7 {FULL}- Fixed: 720\n")
        self.write(changelog.LOG, TOP)
        self.assertEqual(self.run_it("notes")[1], f"1 change so far {FULL}- Fixed: 720\n")

    def test_with_no_entry_there_is_nothing_since_the_release(self):
        self.assertEqual(self.run_it("notes"), (0, "Nothing since 0.1.7.\n", ""))
        self.write(changelog.LOG, TOP)
        self.assertEqual(self.run_it("notes"), (0, "", ""))

    def test_older_files_come_first_in_the_notes_and_in_a_release(self):
        self.entries("7", "720")
        older = "### Older files: these do not open\n\nWhich.\n"
        self.write(f"{changelog.FOLDER}/99.md", older)
        lines = self.run_it("notes")[1].splitlines()[2:]
        self.assertEqual(lines, ["- Older files: these do not open", "- Fixed: 720", "- Fixed: 7"])
        self.run_it("release", "0.1.8", "2026-12-25")
        self.assertIn(f"(2026-12-25)\n\n{older}\n{entry('720')}\n{entry('7')}", self.log())

    def test_the_notes_stop_at_a_whole_line_and_say_what_is_left(self):
        self.entries(*(str(at) for at in range(10, 40)))
        whole = self.run_it("notes")[1]
        head, lines = whole.split("\n\n")
        lines = lines.splitlines(keepends=True)
        with mock.patch.object(changelog, "MOST", len(whole)):
            self.assertEqual(self.run_it("notes")[1], whole)
        shown = set()
        for most in range(len(head) + 40, len(whole)):
            with mock.patch.object(changelog, "MOST", most):
                said = self.run_it("notes")[1]
            self.assertLessEqual(len(said), most)
            got = said.split("\n\n")[1].splitlines(keepends=True)
            self.assertEqual(got, [*lines[: len(got) - 1], f"- and {31 - len(got)} more\n"])
            shown.add(len(got))
        self.assertGreater(len(shown), 20)

    def test_an_entry_that_is_badly_made_still_gets_into_the_notes(self):
        self.write(f"{changelog.FOLDER}/new.md", "no heading\n")
        self.assertEqual(self.run_it("notes")[:2], (0, f"1 change since 0.1.7 {FULL}- no heading\n"))

    def test_a_release_puts_the_entries_in_and_removes_their_files(self):
        self.entries("7", "720")
        self.assertEqual(self.run_it("release", "0.1.8", "2026-12-25")[0], 0)
        put = f"## 0.1.8 (2026-12-25)\n\n{entry('720')}\n{entry('7')}"
        self.assertEqual(self.log(), f"{TOP}\n{put}{OLD}")
        self.assertEqual(changelog.names(self.root), [])
        self.assertEqual(sorted(os.listdir(self.root)), [changelog.LOG, changelog.FOLDER])
        self.assertEqual(self.run_it("notes")[1], "Nothing since 0.1.8.\n")
        self.entries("721")
        self.assertEqual(self.run_it("notes")[1], f"1 change since 0.1.8 {FULL}- Fixed: 721\n")

    def test_a_release_leaves_the_file_that_keeps_the_folder(self):
        self.entries("720")
        self.write(f"{changelog.FOLDER}/{changelog.KEEPER}", "")
        self.assertEqual(self.run_it("release", "0.1.8", "2026-02-03")[0], 0)
        self.assertEqual(os.listdir(os.path.join(self.root, changelog.FOLDER)), [changelog.KEEPER])
        self.assertEqual(changelog.notes(self.root), "Nothing since 0.1.8.\n")

    def test_a_release_wants_a_summary(self):
        self.entries("720")
        self.run_it("release", "0.1.8", "2026-12-25")
        status, _, said = self.run_it("check")
        self.assertEqual((status, "no summary under 0.1.8" in said), (1, True), said)
        self.assertEqual(self.run_it("notes", "0.1.8")[:2], (1, ""))
        day = "## 0.1.8 (2026-12-25)\n\n"
        self.write(changelog.LOG, self.log().replace(day, f"{day}Clay.\n\n**New**\n- More clay.\n\n"))
        self.assertEqual(self.run_it("check")[0], 0)
        self.assertEqual(self.run_it("notes", "0.1.8"), (0, "Clay.\n\n**New**\n- More clay.\n", ""))
        self.assertEqual(self.run_it("notes", "0.1.7")[1], "What is good in it.\n\n**New**\n- Old.\n")
        self.assertEqual(self.run_it("notes", "0.1")[:2], (1, ""))

    def test_a_heading_in_a_code_block_cuts_nothing(self):
        text = "Before.\n\n```\n## not a release\n### not an entry\n```\n"
        self.write(changelog.LOG, f"{TOP}\n## 0.1.8 (2026-12-25)\n\n{text}{OLD}")
        self.assertEqual(self.run_it("notes", "0.1.8"), (0, text, ""))
        self.assertEqual([name for name, _ in changelog.releases(self.root)], ["0.1.8", "0.1.7"])

        # The block quotes the very heading that comes after it.
        quoting = "Before.\n\n```\n### Added: old\n```\n"
        self.write(changelog.LOG, TOP + OLD.replace("What is good in it.\n\n**New**\n- Old.\n", quoting))
        self.assertEqual(self.run_it("notes", "0.1.7"), (0, quoting, ""))

    def test_a_version_has_one_section(self):
        self.write(changelog.LOG, TOP + OLD + OLD)
        status, _, said = self.run_it("check")
        self.assertEqual((status, "two sections 0.1.7" in said), (1, True), said)

    def test_only_an_end_of_line_ends_a_line(self):
        for odd in "\f\v\x1c\x85\u2028":
            self.write(changelog.LOG, f"{TOP}\n## 0.1.8 (2026-12-25)\n\nOne{odd}two{odd}three.\n{OLD}")
            self.assertEqual(self.run_it("check")[0], 0)
            self.assertEqual(self.run_it("notes", "0.1.8")[1], f"One{odd}two{odd}three.\n")
            self.assertEqual([name for name, _ in changelog.releases(self.root)], ["0.1.8", "0.1.7"])

    def test_a_heading_that_would_cut_a_summary_short_is_a_fault(self):
        for heading in ("### New", "## New", "## ", "## 0.1.8", "## v0.1.8 (2026-12-25)", "## 0.1.8 (2026-99-99)"):
            self.write(changelog.LOG, TOP + OLD.replace("**New**", heading))
            status, _, said = self.run_it("check")
            self.assertEqual((status, f"`{heading}`" in said), (1, True), said)
            # It keeps no build of the beta back.
            self.assertEqual(self.run_it("notes"), (0, "Nothing since 0.1.7.\n", ""), heading)

    def test_a_version_is_the_one_its_branch_may_have(self):
        for version, branch, may in (
            ("0.2.0-beta", "main", True),
            ("0.2.0-beta", "claude/some-work", True),
            ("0.2.0", "main", False),
            ("0.2-beta", "main", False),
            ("0.2.0-beta.1", "main", False),
            ("0.1.0", "release/0.1", True),
            ("0.1.12", "release/0.1", True),
            ("0.1.0-beta", "release/0.1", False),
            ("0.2.0", "release/0.1", False),
            ("0.11.0", "release/0.1", False),
            ("0.1.0", "release/0.1.0", False),
            ("0.1.0-beta", "release/next", False),
        ):
            self.write(changelog.CARGO, f'[workspace.package]\nversion = "{version}"\n')
            status, out, err = self.run_it("version", branch)
            self.assertEqual(status, 0 if may else 1, (version, branch))
            self.assertIn(branch, out if may else err)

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
        self.assertEqual(self.log().count("## 0.1.8"), 1)

    def test_a_well_made_entry_has_no_fault(self):
        for text in (
            entry("it"),
            "### Added: the first public build\n\nIt is out.\n\n#### Added\n\n- A thing.\n",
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
            ("### Older file: it\n\nText.\n", "begin with a heading"),
            ("### It\n\nText.\n", "begin with a heading"),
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
        for arguments in ((), ("cut",), ("check", "more"), ("release", "0.1.8"), ("version",)):
            self.assertEqual(self.run_it(*arguments)[0], 64, arguments)


class ThisCheckout(unittest.TestCase):
    def test_its_entries_and_its_changelog_have_no_fault(self):
        self.assertEqual(changelog.faults(changelog.ROOT), [])

    def test_its_version_is_one_that_is_being_made_or_one_that_is_released(self):
        self.assertRegex(changelog.version_of(changelog.ROOT), r"^\d+\.\d+\.\d+(-beta)?$")

    def test_a_release_leaves_nothing_that_the_guides_check_refuses(self):
        """That check asks git for the files, so the copy is a repository."""
        listed = ["git", "-C", changelog.ROOT, "ls-files", "-z", "--cached", "--others", "--exclude-standard"]
        files = subprocess.run(listed, capture_output=True, text=True, check=True).stdout.split("\0")
        with tempfile.TemporaryDirectory(prefix="changelog.") as root:
            for file in filter(None, files):
                there = os.path.join(changelog.ROOT, file)
                if os.path.isfile(there):
                    copy = os.path.join(root, file)
                    os.makedirs(os.path.dirname(copy), exist_ok=True)
                    shutil.copyfile(there, copy)
            if changelog.names(root):
                changelog.release(root, "999.0.0", "2026-02-03")
            subprocess.run(["git", "init", "-q", root], check=True)
            hook = os.path.join(root, ".claude/hooks/guide-on-read.py")
            asked = subprocess.run(
                [sys.executable, hook, "--check"],
                capture_output=True,
                text=True,
                cwd=root,
                env=os.environ | {"CLAUDE_PROJECT_DIR": root},
            )
            self.assertEqual(asked.returncode, 0, asked.stdout + asked.stderr)


if __name__ == "__main__":
    unittest.main()
