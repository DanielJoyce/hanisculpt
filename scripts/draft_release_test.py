#!/usr/bin/env python3
# SPDX-License-Identifier: AGPL-3.0-only
"""Tests of scripts/draft_release.py, with a `gh` that answers from a table
and writes down what it was asked, and of what release.yml does on which
branch. In CI and in scripts/gate.sh; nothing is built."""

import contextlib
import io
import json
import os
import re
import subprocess
import sys
import tempfile
import textwrap
import unittest
from unittest import mock

sys.dont_write_bytecode = True
import changelog
import draft_release

COMMIT = "a" * 40
HERE = {"GITHUB_REPOSITORY": "someone/sculpt", "GITHUB_SHA": COMMIT, "GITHUB_REF": "refs/heads/release/0.1"}
LOG = f"# Changelog\n\n{changelog.UNRELEASED}\n\n{changelog.THE_LINE}\n\n## 0.1.0 (2026-12-26)\n\nClay.\n\n### Added: it\n\nText.\n"
GREEN = {"event": "push", "status": "completed", "conclusion": "success", "run_number": 7, "html_url": "a-run"}
DRAFT = {"id": 41, "tag_name": "v0.1.0", "draft": True}
WORKFLOWS = [{"path": ".github/workflows/ci.yml", "sha": "c1"}, {"path": ".github/workflows/release.yml", "sha": "r1"}]
BETA = {"id": 1, "tag_name": "beta", "draft": False}


class ADraft(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory(prefix="draft.")
        self.addCleanup(folder.cleanup)
        self.root = folder.name
        self.write(changelog.LOG, LOG)
        self.write(changelog.CARGO, '[workspace.package]\nversion = "0.1.0"\n')
        for name in draft_release.PACKAGES:
            self.write(f"dist/{name}", name)
        self.write("dist/payload/update-1200-linux-x86_64", "")
        self.runs, self.tags, self.releases = [GREEN], [], [BETA]
        self.last, self.ours, self.mains = COMMIT, WORKFLOWS, WORKFLOWS
        # A release that is asked for by its number, where it is not what it was.
        self.since = {}
        self.odd = {}
        self.fails, self.asked, self.notes = "", [], None

    def write(self, path, text):
        path = os.path.join(self.root, path)
        os.makedirs(os.path.dirname(path), exist_ok=True)
        with open(path, "w", encoding="utf-8") as file:
            file.write(text)

    def gh(self, command, **_):
        self.assertEqual(command[0], "gh")
        self.asked.append(command[1:])
        what = " ".join(command[1:])
        said = ""
        if self.fails and self.fails in what:
            return subprocess.CompletedProcess(command, 1, "")
        for part, answer in self.odd.items():
            if part in what:
                return subprocess.CompletedProcess(command, 0, json.dumps(answer))
        if "/git/ref/heads/" in what:
            self.assertTrue(what.endswith("/git/ref/heads/release/0.1"), what)
            said = json.dumps({"object": {"sha": self.last}})
        elif "/contents/.github/workflows?ref=" in what:
            at = what.partition("?ref=")[2]
            said = json.dumps({COMMIT: self.ours, "main": self.mains}[at])
        elif command[2].startswith("repos/someone/sculpt/releases/"):
            number = int(command[2].rpartition("/")[2])
            there = {it["id"]: it for it in self.releases} | self.since
            said = json.dumps(there[number])
        elif "ci.yml/runs" in what:
            self.assertIn(f"head_sha={COMMIT}&branch=release/0.1&", what)
            said = json.dumps({"workflow_runs": self.runs})
        elif "matching-refs" in what:
            said = json.dumps([{"ref": f"refs/tags/{tag}"} for tag in self.tags])
        elif "releases?" in what:
            at = int(re.search(r"&page=(\d+)", what)[1])
            said = json.dumps(self.releases[(at - 1) * 100 : at * 100])
        elif command[1:3] == ["release", "create"]:
            with open(command[command.index("--notes-file") + 1], encoding="utf-8") as file:
                self.notes = file.read()
        return subprocess.CompletedProcess(command, 0, said)

    def run_it(self, *arguments, **here):
        self.asked = []
        out = io.StringIO()
        with (
            mock.patch.object(subprocess, "run", side_effect=self.gh),
            mock.patch.dict(os.environ, HERE | here),
            contextlib.redirect_stdout(out),
        ):
            status = draft_release.main(self.root, list(arguments))
        return status, out.getvalue()

    def make(self, **here):
        return self.run_it("make", os.path.join(self.root, "dist"), **here)

    def writes(self):
        """What was asked of `gh` that changes something."""
        return [it for it in self.asked if it[0] != "api" or "-X" in it]

    def refused(self, why, **here):
        for arguments in (("check",), ("make", os.path.join(self.root, "dist"))):
            status, said = self.run_it(*arguments, **here)
            self.assertEqual(status, 1, said)
            self.assertIn(why, said)
            self.assertEqual(self.writes(), [])

    def test_a_draft_has_the_three_packages_and_the_summary(self):
        self.assertEqual(self.run_it("check")[0], 0)
        self.assertEqual(self.writes(), [])
        self.assertEqual(self.make()[0], 0)
        (made,) = self.writes()
        self.assertEqual(made[:3], ["release", "create", "v0.1.0"])
        self.assertIn("--draft", made)
        self.assertEqual(made[made.index("--target") + 1], COMMIT)
        self.assertEqual(made[made.index("--repo") + 1], "someone/sculpt")
        packages = [os.path.basename(it) for it in made if it.startswith(self.root)]
        self.assertEqual(packages, list(draft_release.PACKAGES))
        self.assertTrue(self.notes.startswith("Clay.\n\n## Download\n"), self.notes)
        for name in packages:
            self.assertIn(f"/someone/sculpt/releases/download/v0.1.0/{name})", self.notes)
        self.assertNotIn("### Added", self.notes)

    def test_a_draft_that_is_there_is_replaced_and_nothing_else_is(self):
        # On the second page, behind a release of another name.
        self.releases = [BETA, {"id": 2, "tag_name": "v0.1.1", "draft": True}] + [BETA] * 100 + [DRAFT]
        self.assertEqual(self.make()[0], 0)
        made, taken = self.writes()
        self.assertEqual(made[1], "create")
        self.assertEqual(taken, ["api", "-X", "DELETE", "repos/someone/sculpt/releases/41"])

    def test_a_draft_that_cannot_be_made_costs_none_that_was_there(self):
        self.releases, self.fails = [DRAFT], "release create"
        status, said = self.make()
        self.assertEqual((status, "There may be two drafts of v0.1.0" in said), (1, True), said)
        self.assertEqual([it[:2] for it in self.writes()], [["release", "create"]])

    def test_a_draft_published_meanwhile_is_left(self):
        for now in ({"draft": False}, {"tag_name": "v0.1.1"}):
            self.releases, self.since = [DRAFT], {41: DRAFT | now}
            status, said = self.make()
            self.assertEqual((status, [it[1] for it in self.writes()]), (1, ["create"]), said)
            self.assertIn("has been published or renamed", said)

    def test_only_the_last_commit_of_the_branch_is_released(self):
        self.last = "b" * 40
        self.refused("is not the last commit of release/0.1")

    def test_the_workflows_are_those_of_main(self):
        changed = [WORKFLOWS[0], WORKFLOWS[1] | {"sha": "r2"}]
        for ours, mains in ((changed, WORKFLOWS), (WORKFLOWS, changed), (WORKFLOWS, WORKFLOWS[:1]), (WORKFLOWS[:1], WORKFLOWS)):
            self.ours, self.mains = ours, mains
            self.refused("::error::.github/workflows/release.yml is not as on main")

    def test_another_shape_of_answer_is_no_there_is_none(self):
        for part in ("releases?", "matching-refs", "/contents/", "ci.yml/runs", "/git/ref/heads/"):
            for answer in ({}, None, "", [None]):
                with self.subTest(part=part, answer=answer):
                    self.odd = {part: answer}
                    self.refused("::error::")

    def test_a_version_that_is_out_is_refused(self):
        self.tags = ["v0.1.0"]
        self.refused("v0.1.0 is out already")
        self.tags = ["v0.1.0-something"]
        self.assertEqual(self.run_it("check")[0], 0)
        self.releases = [DRAFT, DRAFT | {"draft": False}]
        self.refused("v0.1.0 is out already")

    def test_ci_must_have_passed_on_this_commit_and_branch(self):
        for runs, why in (
            ([], "CI has not run"),
            ([GREEN | {"event": "pull_request"}], "CI has not run"),
            ([GREEN, GREEN | {"run_number": 8, "status": "in_progress", "conclusion": None}], "CI is not done"),
            ([GREEN, GREEN | {"run_number": 8, "conclusion": "failure"}], "CI did not pass"),
            ([GREEN | {"conclusion": "cancelled"}], "CI did not pass"),
        ):
            self.runs = runs
            self.refused(why)
        self.runs = [GREEN | {"run_number": 6, "conclusion": "failure"}, GREEN]
        self.assertEqual(self.run_it("check")[0], 0)

    def test_a_question_that_failed_is_no_yes(self):
        for asked in ("ci.yml/runs", "matching-refs", "releases?", "/git/ref/heads/", "/contents/"):
            self.fails = asked
            self.refused("failed")

    def test_a_draft_that_could_not_be_taken_away_is_said(self):
        self.releases, self.fails = [DRAFT], "DELETE"
        status, said = self.make()
        self.assertEqual((status, "failed. There may be two drafts of v0.1.0" in said), (1, True), said)

    def test_a_draft_that_is_left_keeps_no_other_from_being_looked_at(self):
        self.releases = [DRAFT, DRAFT | {"id": 42}]
        self.since = {41: DRAFT | {"draft": False}}
        status, said = self.make()
        self.assertEqual((status, "the draft 41 of v0.1.0 has been published" in said), (1, True), said)
        self.assertEqual([it[-1] for it in self.writes()][1:], ["repos/someone/sculpt/releases/42"])
        self.since, self.odd = {}, {"releases/41": {}}
        status, said = self.make()
        self.assertEqual((status, "two drafts of v0.1.0" in said), (1, True), said)
        self.assertEqual(self.writes()[-1][-1], "repos/someone/sculpt/releases/42")

    def test_a_missing_platform_is_refused_before_a_draft_is_touched(self):
        self.releases = [DRAFT]
        os.remove(os.path.join(self.root, "dist", "HaniSculpt-macOS-arm64.zip"))
        status, said = self.make()
        self.assertEqual((status, self.writes()), (1, []))
        self.assertIn("HaniSculpt-macOS-arm64.zip", said)

    def test_only_a_release_branch_with_its_version_has_a_draft(self):
        for ref in ("refs/heads/main", "refs/heads/claude/work", "refs/heads/release/0.2", "refs/heads/release/0.1.0"):
            self.refused("release", GITHUB_REF=ref)
        for ref in ("refs/tags/release/0.1", "refs/pull/9/merge"):
            self.refused("is no branch", GITHUB_REF=ref)
        self.write(changelog.CARGO, '[workspace.package]\nversion = "0.1.0-beta"\n')
        self.refused("0.1.0-beta")

    def test_the_changelog_must_be_ready(self):
        self.write(changelog.LOG, LOG.replace("Clay.\n\n", ""))
        self.refused("no summary under 0.1.0")
        self.write(changelog.LOG, LOG.replace("0.1.0", "0.0.9"))
        self.refused("no release 0.1.0")
        self.write(changelog.LOG, LOG)
        self.write(f"{changelog.FOLDER}/7.md", "### Fixed: it\n\nText.\n")
        self.refused("7.md")


READS = "\n      contents: read"
WRITES = "\n      contents: write"
CI = "\n      actions: read"
# What each job may do, whole. A job that is added is to be thought about here.
MAY = {
    "plan": READS + CI,
    "build": READS,
    "draft": WRITES + CI,
    "publish": WRITES + "\n      id-token: write\n      attestations: write",
}

# The steps of `draft`.
DRAFTS = """
      - uses: actions/checkout@v5
        with:
          persist-credentials: false
      - uses: actions/download-artifact@v4
        with:
          path: dist
          merge-multiple: true
      - name: Make the draft
        env:
          GH_TOKEN: ${{ secrets.GITHUB_TOKEN }}
        run: python3 scripts/draft_release.py make dist"""


class TheWorkflow(unittest.TestCase):
    """release.yml read as text: there is no reader of YAML to count on."""

    def setUp(self):
        self.text = changelog.read(os.path.join(changelog.ROOT, ".github", "workflows", "release.yml"))

    def parts(self, text):
        """What stands before the jobs, and each job by its name: whatever
        stands two in is one, however it is written."""
        lines = [line for line in text.splitlines() if line.strip() and not line.lstrip().startswith("#")]
        head, jobs = "\n".join(lines).split("\njobs:\n")
        parts = re.split(r"^  (\S.*)$", jobs, flags=re.M)
        self.assertEqual(parts[1::2], [f"{name}:" for name in MAY])
        return head, dict(zip(MAY, parts[2::2]))

    def no_road_to_the_beta(self, text):
        head, jobs = self.parts(text)
        self.assertNotIn("permissions", head)
        self.assertIn("\nconcurrency:\n  group: release-${{ github.ref }}\n  cancel-in-progress: false\n", head)
        for name, job in jobs.items():
            with self.subTest(job=name):
                self.assertEqual(re.findall(r"permissions.*(?:\n {5,}.*)*", job), [f"permissions:{MAY[name]}"])
                if name != "publish":
                    self.assertNotRegex(job, r"\bgh |sign-release|environment|MINISIGN|\n  \S")
        releasing = "startsWith(github.ref, 'refs/heads/release/')"
        for name, condition in (("publish", "always() && github.ref == 'refs/heads/main'"), ("draft", releasing)):
            self.assertEqual(re.findall(r"\n    if: (.*)", jobs[name]), [condition])
        # It can write, and GitHub would not stop it: every line of what it does.
        self.assertEqual(jobs["draft"].partition("\n    steps:")[2].rstrip(), DRAFTS)
        self.assertTrue(
            jobs["plan"].rstrip().endswith(
                f"\n        if: {releasing}\n        env:\n          GH_TOKEN: ${{{{ secrets.GITHUB_TOKEN }}}}\n"
                "        run: python3 scripts/draft_release.py check"
            )
        )

    def test_the_beta_is_reached_on_main_alone(self):
        self.no_road_to_the_beta(self.text)
        with open(draft_release.__file__, encoding="utf-8") as file:
            code = file.read().split('"""', 2)[2]
        self.assertNotIn("beta", code)

    def test_a_road_to_the_beta_is_seen(self):
        """What the test above is to catch, put into the workflow by hand: the
        first seven were walked past until the reviews of #736."""
        self.assertTrue(self.passes(self.text))
        sweep = (
            "\n  {}:\n    if: always()\n    runs-on: ubuntu-latest\n    permissions:\n      contents: write\n"
            "    environment: release\n    steps:\n      - run: gh release delete beta --yes\n"
        )
        check = "        run: python3 scripts/draft_release.py check\n"
        for what, was, now in (
            ("a job with a hyphen", None, sweep.format("beta-sweep")),
            ("all of it at the head", "\njobs:\n", "\npermissions: write-all\n\njobs:\n"),
            ("all of it for a job", "    permissions:\n      contents: read\n    steps:", "    permissions: write-all\n    steps:"),
            ("one group for all", "group: release-${{ github.ref }}", "group: release"),
            ("a commit not asked about", check, ""),
            (
                "an action in the draft",
                "make dist\n",
                "make dist\n      - uses: softprops/action-gh-release@v2\n        with:\n"
                "          tag_name: beta\n          files: dist/*\n",
            ),
            ("a command on the next line", "make dist\n", "make dist\n      -\n        run: gh release delete beta\n"),
            ("a job", None, sweep.format("sweep")),
            ("a job in quotes", None, sweep.format('"sweep"')),
            ("one permission more", "      actions: read\n", "      actions: read\n      packages: write\n"),
            ("the beta from any branch", " && github.ref == 'refs/heads/main'", ""),
            ("another line in the draft", "make dist\n", "make dist\n      - run: gh release delete beta --yes\n"),
        ):
            with self.subTest(what=what):
                self.assertTrue(was is None or was in self.text, f"{was!r} is no longer there")
                changed = self.text + now if was is None else self.text.replace(was, now, 1)
                self.assertFalse(self.passes(changed))

    def passes(self, text):
        try:
            # Not `self`, which would write the failure down as its own.
            TheWorkflow().no_road_to_the_beta(text)
        except AssertionError:
            return False
        return True

    def test_what_is_packaged_on_each_branch(self):
        """The step itself, run."""
        step = self.parts(self.text)[1]["plan"].split("- id: pick\n")[1].split("run: |\n")[1]
        script = textwrap.dedent(step.split("\n      - ")[0])
        three = list(draft_release.PACKAGES)
        linux = ["HaniSculpt-Linux-x86_64.tar.gz"]
        for ref, every, wanted in (
            ("refs/heads/main", "false", linux),
            ("refs/heads/main", "true", three),
            ("refs/heads/release/0.1", "false", three),
            ("refs/heads/claude/work", "true", None),
            ("refs/heads/pages", "false", None),
            ("refs/tags/v0.1.0", "false", None),
            ("refs/tags/beta", "false", None),
            ("refs/pull/9/merge", "false", None),
        ):
            with self.subTest(ref=ref, every=every), tempfile.NamedTemporaryFile("r") as out:
                here = os.environ | {"GITHUB_REF": ref, "ALL": every, "GITHUB_OUTPUT": out.name}
                done = subprocess.run(["bash", "-c", script], env=here, capture_output=True, text=True)
                said = out.read()
                if wanted is None:
                    self.assertEqual((done.returncode, said), (1, ""), done.stderr)
                    continue
                self.assertEqual(done.returncode, 0, done.stderr)
                matrix = json.loads(said.removeprefix("matrix="))
                self.assertEqual(sorted(it["asset"] for it in matrix["include"]), sorted(wanted))


if __name__ == "__main__":
    unittest.main()
