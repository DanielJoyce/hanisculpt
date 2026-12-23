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

HERE = os.path.dirname(os.path.abspath(__file__))
OTHER = "AMD EPYC"

# A test binary that says what the real ones say, and works for a moment.
BINARY = """#!{python}
import os, sys
assert os.environ["RUSTC_BOOTSTRAP"] == "1" and sys.argv[1:] == ["-q", "-Z", "unstable-options", "--report-time"]
sum(range(3_000_000))
print("test a::quick ... ok <0.001s>")
print("test a::slow - should panic ... ok <12.500s>")
print("test a::left ... ignored")
print("test result: {result}. 2 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 0.01s")
sys.exit({status})
"""


class TheCaps(unittest.TestCase):
    """`hold`, on one suite with a cap of 100 s and a limit of 10 s a test."""

    def setUp(self):
        for name, value in {
            "CAPS": {"suite": 100},
            "OTHERS": 5,
            "A_TEST": 10,
            "LET_OVER": {"let": (30, "a reason")},
            "MACHINES": {
                test_cost.REFERENCE: {test_cost.ANY: 1.0},
                OTHER: {"suite": 1.5, test_cost.ANY: 1.2},
            },
        }.items():
            patch = mock.patch.object(test_cost, name, value)
            patch.start()
            self.addCleanup(patch.stop)
        self.asked = []

    def suite(self, processor=90.0, name="suite", **changed):
        fields = {
            "name": name, "binary": "", "folder": "", "environment": {}, "processor": processor,
            "clock": 30.0, "passed": 2, "ignored": 0, "filtered": 0, "tests": {"one": 1.0, "two": 2.0},
        }
        return test_cost.Suite(**fields | changed)

    def hold(self, *suites, model=test_cost.REFERENCE, alone=0.0):
        def ask(_, test):
            self.asked.append(test)
            return alone

        return test_cost.hold(suites, model, ask)

    def test_a_suite_is_held_to_its_cap_and_the_slowest_are_named_first(self):
        self.assertEqual(self.hold(self.suite(100.0))[1], [])
        wrong = self.hold(self.suite(112.0))[1]
        self.assertIn("112 s of processor time is 12 s (12%) over its cap of 100 s", wrong[0])
        self.assertEqual([line.split()[-1] for line in wrong[1:]], ["two", "one"])

    def test_a_cap_is_what_the_processor_at_hand_makes_of_it(self):
        self.assertEqual(self.hold(self.suite(149.0), model=OTHER)[1], [])
        self.assertTrue(self.hold(self.suite(151.0), model=OTHER)[1])

    def test_a_processor_not_known_is_said_and_held_to_twice_the_cap(self):
        said, wrong = self.hold(self.suite(199.0), model="new")
        self.assertEqual(wrong, [])
        self.assertTrue(any(line.startswith("::warning ") and "'new'" in line for line in said))
        self.assertTrue(self.hold(self.suite(201.0), model="new")[1])

    def test_a_suite_that_ran_less_than_all_its_tests_does_not_pass(self):
        self.assertEqual(self.hold()[1], ["suite: its tests did not run"])
        for less in ({"passed": 0}, {"filtered": 1}, {"tests": {}}):
            self.assertTrue(self.hold(self.suite(1.0, **less))[1], less)

    def test_a_binary_with_no_cap_of_its_own_has_the_small_one(self):
        self.assertEqual(self.hold(self.suite(), self.suite(4.0, "new"))[1], [])
        self.assertTrue(self.hold(self.suite(), self.suite(6.0, "new"))[1])
        empty = self.suite(0.0, "docs", passed=0, tests={})
        self.assertEqual(self.hold(self.suite(), empty)[1], [])

    def test_a_test_is_held_to_its_limit_by_a_run_of_its_own(self):
        slow = self.suite(tests={"quick": 4.0, "slow": 40.0})
        self.assertEqual(self.hold(slow, alone=9.0)[1], [])
        self.assertIn("slow: 11.0 s", self.hold(slow, alone=11.0)[1][0])
        self.assertEqual(self.hold(slow, alone=11.0, model=OTHER)[1], [])
        self.assertEqual(set(self.asked), {"slow"})
        self.assertEqual(self.hold(slow, alone=None)[1], ["slow: failed when run alone"])

    def test_a_test_let_over_has_a_limit_too(self):
        let = self.suite(tests={"let": 40.0})
        self.assertEqual(self.hold(let, alone=29.0)[1], [])
        self.assertTrue(self.hold(let, alone=31.0)[1])


class TheRun(unittest.TestCase):
    """`run`, as cargo calls it, on a binary that is a script."""

    def run_of(self, result, status):
        with tempfile.TemporaryDirectory() as folder:
            binary = os.path.join(folder, "suite-0123456789abcdef")
            with open(binary, "w", encoding="utf-8") as file:
                file.write(BINARY.format(python=sys.executable, result=result, status=status))
            os.chmod(binary, 0o755)
            kept_in = os.path.join(folder, "cost")
            done = subprocess.run(
                [os.path.join(HERE, "test_cost.py"), "run", binary, "-q"],
                env={**os.environ, "HANI_TEST_COST": kept_in},
                capture_output=True,
                text=True,
                timeout=60,
            )
            with open(kept_in, encoding="utf-8") as file:
                return done, [json.loads(line) for line in file]

    def test_it_shows_what_the_tests_said_and_writes_down_what_they_cost(self):
        done, (kept,) = self.run_of("ok", 0)
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertIn("test a::left ... ignored\n", done.stdout)
        self.assertEqual(kept["name"], "suite")
        self.assertEqual((kept["passed"], kept["ignored"], kept["filtered"]), (2, 1, 0))
        self.assertEqual(kept["tests"], {"a::quick": 0.001, "a::slow": 12.5})
        self.assertGreater(kept["processor"], 0.0)

    def test_tests_that_fail_still_fail(self):
        self.assertEqual(self.run_of("FAILED", 101)[0].returncode, 101)


if __name__ == "__main__":
    unittest.main()
