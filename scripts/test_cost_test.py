#!/usr/bin/env python3
# SPDX-License-Identifier: AGPL-3.0-only
"""Tests of scripts/test_cost.py, the caps CI holds the tests' processor time
to. In CI and in scripts/gate.sh; nothing is built."""

import json
import os
import subprocess
import sys
import tempfile
import unittest
from unittest import mock

sys.dont_write_bytecode = True
import test_cost
from test_cost import Cap

HERE = os.path.dirname(os.path.abspath(__file__))

# A test binary that answers as libtest does when nextest starts it: a
# listing, or one test, which works for a moment and then ends as `ending`
# says.
BINARY = """#!{python}
import os, sys
arguments = sys.argv[1:]
if arguments[:3] == ["--list", "--format", "terse"]:
    names = ["a::left"] if "--ignored" in arguments else ["a::quick", "a::slow", "a::left"]
    print("\\n".join(f"{{name}}: test" for name in names))
    sys.exit(0)
assert arguments[0] == "--exact", arguments
sum(range(3_000_000))
print("said by", arguments[1])
{ending}
"""


def listing(name, tests, ignored=False):
    return {"listing": name, "ignored": ignored, "tests": tests}


def ran(name, test, processor, status=0):
    return {"test": test, "name": name, "processor": processor, "clock": processor, "status": status}


class TheCaps(unittest.TestCase):
    """`hold`, on one binary with a cap of 100 s and a limit of 10 s a test."""

    def setUp(self):
        for name, value in {
            "USUAL": 20.0,
            "CAPS": {"suite": Cap(100)},
            "OTHERS": Cap(5),
            "A_TEST": Cap(10),
            "LET_OVER": {},
            "AT_LEAST": {"a model": 1.0, "a slow model": 30.0},
        }.items():
            patch = mock.patch.object(test_cost, name, value)
            patch.start()
            self.addCleanup(patch.stop)

    def suite(self, name="suite", tests=None, listed=None, ignored=(), failed=()):
        """A binary whose tests passed at the times given, all of them listed
        unless `listed` says which were."""
        tests = {"one": 4.0, "two": 5.0} if tests is None else tests
        records = [listing(name, [*tests, *failed, *ignored] if listed is None else listed)]
        records += [listing(name, list(ignored), ignored=True)] if ignored else []
        records += [ran(name, test, took) for test, took in tests.items()]
        records += [ran(name, test, 1.0, 101) for test in failed]
        return records

    def hold(self, *records, yardstick=20.0, model="a model"):
        return test_cost.hold(test_cost.suites_of([line for lines in records for line in lines]), yardstick, model)

    def test_a_binary_is_held_to_its_cap_and_the_dearest_are_named_first(self):
        with mock.patch.object(test_cost, "A_TEST", Cap(100)):
            self.assertEqual(self.hold(self.suite(tests={"one": 40.0, "two": 60.0}))[1], [])
            wrong = self.hold(self.suite(tests={"one": 40.0, "two": 72.0}))[1]
        self.assertIn("112 s of processor time is 12 s (12%) over its cap of 100 s", wrong[0])
        self.assertEqual([line.split()[-1] for line in wrong[1:]], ["two", "one"])

    def test_a_cap_goes_by_how_fast_the_runner_is(self):
        with mock.patch.object(test_cost, "A_TEST", Cap(100)):
            for yardstick, cap in ((20.0, 100), (30.0, 150), (10.0, 50)):
                self.assertEqual(self.hold(self.suite(tests={"one": cap - 1.0}), yardstick=yardstick)[1], [])
                self.assertTrue(self.hold(self.suite(tests={"one": cap + 1.0}), yardstick=yardstick)[1])

    def test_a_model_is_never_held_to_less_than_its_row(self):
        with mock.patch.object(test_cost, "A_TEST", Cap(100)):
            for yardstick, cap in ((20.0, 150), (40.0, 200)):
                held = {"yardstick": yardstick, "model": "a slow model"}
                self.assertEqual(self.hold(self.suite(tests={"one": cap - 1.0}), **held)[1], [])
                self.assertTrue(self.hold(self.suite(tests={"one": cap + 1.0}), **held)[1])

    def test_a_model_not_known_is_said_and_has_half_as_much_again(self):
        with mock.patch.object(test_cost, "A_TEST", Cap(100)):
            said, wrong = self.hold(self.suite(tests={"one": 149.0}), model="new")
            self.assertEqual(wrong, [])
            self.assertTrue(any(line.startswith("::warning ") and "'new'" in line for line in said))
            self.assertTrue(self.hold(self.suite(tests={"one": 151.0}), model="new")[1])

    def test_what_is_fixed_of_a_cap_does_not_go_by_the_runner(self):
        self.assertEqual([Cap(100, fixed=40).on(yardstick) for yardstick in (10.0, 20.0, 30.0)], [70, 100, 130])

    def test_the_yardstick_is_the_middle_of_its_readings_and_a_few_are_not_enough(self):
        readings = [{"yardstick": 20.0}] * (test_cost.READINGS - 1)
        self.assertIsNone(test_cost.yardstick_of([*readings, ran("suite", "one", 1.0)]))
        self.assertEqual(test_cost.yardstick_of([*readings, {"yardstick": 900.0}]), 20.0)
        self.assertIn("the yardstick was read fewer than", self.hold(self.suite(), yardstick=None)[1][0])

    def test_every_test_that_was_listed_and_not_ignored_must_have_passed(self):
        self.assertEqual(self.hold(self.suite(tests={"one": 1.0}, ignored=["left"]))[1], [])
        (wrong,) = self.hold(self.suite(tests={"one": 1.0}, listed=["one", "two"]))[1]
        self.assertIn("1 did not run: two", wrong)
        (wrong,) = self.hold(self.suite(tests={"one": 1.0}, failed=["two"]))[1]
        self.assertIn("1 did not pass: two", wrong)

    def test_a_binary_whose_tests_were_not_listed_does_not_pass(self):
        records = [ran("suite", "one", 1.0)]
        (wrong,) = self.hold(records)[1]
        self.assertIn("suite: its tests were not listed", wrong)

    def test_a_binary_with_a_cap_must_have_run(self):
        self.assertEqual(self.hold([])[1], ["suite: its tests did not run"])
        self.assertIn("suite: its tests did not run", self.hold(self.suite(tests={}, failed=["one"]))[1])

    def test_a_binary_with_no_cap_of_its_own_has_the_small_one(self):
        self.assertEqual(self.hold(self.suite(), self.suite("new", {"one": 4.0}))[1], [])
        self.assertTrue(self.hold(self.suite(), self.suite("new", {"one": 6.0}))[1])
        self.assertEqual(self.hold(self.suite(), self.suite("docs", {}))[1], [])

    def test_a_test_is_held_to_its_own_limit_by_its_own_processor_time(self):
        self.assertEqual(self.hold(self.suite(tests={"one": 9.0}))[1], [])
        (wrong,) = self.hold(self.suite(tests={"one": 11.0}))[1]
        self.assertIn("one: 11.0 s of processor time, over the 10 s", wrong)
        self.assertEqual(self.hold(self.suite(tests={"one": 11.0}), yardstick=24.0)[1], [])

    def test_a_test_let_over_has_a_limit_too_and_must_be_there(self):
        with mock.patch.object(test_cost, "LET_OVER", {"let": (Cap(30), "a reason")}):
            self.assertEqual(self.hold(self.suite(tests={"let": 29.0}))[1], [])
            self.assertTrue(self.hold(self.suite(tests={"let": 31.0}))[1])
            self.assertIn("let: ", self.hold(self.suite(tests={"one": 1.0}))[1][0])


class TheNumbers(unittest.TestCase):
    """The caps as they are written."""

    def test_a_test_of_forty_seconds_is_over_on_a_runner_at_its_usual_speed(self):
        records = [listing("hani_core", ["one"]), ran("hani_core", "one", 40.0)]
        for model, least in test_cost.AT_LEAST.items():
            wrong = test_cost.hold(test_cost.suites_of(records), least, model)[1]
            self.assertTrue(any(line.startswith("one: 40.0 s of processor time, over") for line in wrong), wrong)


class TheStep(unittest.TestCase):
    """`hold` as CI starts it, on a file of what every test cost."""

    def step(self, took=0.1):
        """Each binary with a cap, its tests one and those let over, the first
        of them at `took` each."""
        names = ["one", *test_cost.LET_OVER]
        with tempfile.NamedTemporaryFile("w", encoding="utf-8") as kept:
            kept.write((json.dumps({"yardstick": test_cost.USUAL}) + "\n") * test_cost.READINGS)
            for name in test_cost.CAPS:
                kept.write(json.dumps(listing(name, names)) + "\n")
                for test in names:
                    kept.write(json.dumps(ran(name, test, took)) + "\n")
                took = 0.1
            kept.flush()
            return subprocess.run(
                [os.path.join(HERE, "test_cost.py"), "hold"],
                env={**os.environ, "HANI_TEST_COST": kept.name},
                capture_output=True,
                text=True,
                timeout=60,
            )

    def test_it_passes_what_is_within_the_caps(self):
        done = self.step()
        self.assertEqual(done.returncode, 0, done.stdout + done.stderr)

    def test_it_fails_for_a_binary_over_its_cap(self):
        done = self.step(took=1e6)
        self.assertEqual(done.returncode, 1, done.stdout + done.stderr)
        self.assertIn("over its cap", done.stdout)


class TheRun(unittest.TestCase):
    """`run`, as nextest calls it through cargo, on a binary that is a
    script."""

    def run_of(self, *arguments, ending="sys.exit(0)", times=1, yardstick_does="echo 21.5"):
        with tempfile.TemporaryDirectory() as folder:
            binary = os.path.join(folder, "suite-0123456789abcdef")
            with open(binary, "w", encoding="utf-8") as file:
                file.write(BINARY.format(python=sys.executable, ending=ending))
            os.chmod(binary, 0o755)
            kept_in = os.path.join(folder, "cost")
            yardstick = os.path.join(folder, "yardstick")
            if yardstick_does is not None:
                with open(yardstick, "w", encoding="utf-8") as file:
                    file.write(f"#!/bin/sh\n{yardstick_does}\n")
                os.chmod(yardstick, 0o755)
            for _ in range(times):
                done = subprocess.run(
                    [os.path.join(HERE, "test_cost.py"), "run", binary, *arguments],
                    env={**os.environ, "HANI_TEST_COST": kept_in, "HANI_YARDSTICK": yardstick},
                    capture_output=True,
                    text=True,
                    timeout=60,
                )
            if not os.path.exists(kept_in):
                return done, []
            with open(kept_in, encoding="utf-8") as file:
                return done, [json.loads(line) for line in file]

    def test_a_listing_is_passed_on_as_it_is_and_written_down(self):
        done, (kept,) = self.run_of("--list", "--format", "terse")
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertEqual(done.stdout, "a::quick: test\na::slow: test\na::left: test\n")
        self.assertEqual(kept, listing("suite", ["a::quick", "a::slow", "a::left"]))
        _, (kept,) = self.run_of("--list", "--format", "terse", "--ignored")
        self.assertEqual(kept, listing("suite", ["a::left"], ignored=True))

    def test_a_test_says_what_it_said_and_is_written_down_with_what_it_cost(self):
        done, (read, kept) = self.run_of("--exact", "a::quick", "--nocapture")
        self.assertEqual(read, {"yardstick": 21.5})
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertEqual(done.stdout, "said by a::quick\n")
        self.assertEqual((kept["test"], kept["name"], kept["status"]), ("a::quick", "suite", 0))
        self.assertGreater(kept["processor"], 0.0)

    def test_a_test_that_fails_or_is_killed_is_written_down_and_its_status_passed_on(self):
        for ending, status, kept_status in (
            ("sys.exit(101)", 101, 101),
            ("sys.stdout.flush(); os.kill(os.getpid(), 11)", 139, -11),
        ):
            done, (_, kept) = self.run_of("--exact", "a::slow", ending=ending)
            self.assertEqual(done.returncode, status)
            self.assertEqual(kept["status"], kept_status)
            suite = test_cost.suites_of([listing("suite", ["a::slow"]), kept])[0]
            self.assertEqual(suite.failed, ["a::slow"])

    def test_a_yardstick_that_is_missing_or_fails_or_says_nonsense_is_no_fault_of_the_test(self):
        for does in ("exit 1", "echo", "echo nan", "echo inf", "echo 0", "echo -3", None):
            done, (kept,) = self.run_of("--exact", "a::quick", yardstick_does=does)
            self.assertEqual((done.returncode, done.stdout), (0, "said by a::quick\n"), does)
            self.assertEqual(kept["test"], "a::quick", does)

    def test_the_yardstick_is_not_read_again_at_once(self):
        _, kept = self.run_of("--exact", "a::quick", times=2)
        self.assertEqual(["yardstick" in record for record in kept], [True, False, False])


if __name__ == "__main__":
    unittest.main()
