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

# A test binary that says what the real ones say, and works for a moment. Asked
# for its slow test alone it ends as `alone` says.
BINARY = """#!{python}
import os, sys
sum(range(3_000_000))
ran = "test result: ok. %d passed; 0 failed; %d ignored; 0 measured; %d filtered out; finished in 0.01s"
if sys.argv[1:] == ["--exact", "a::slow"]:
    {alone}
    print(ran % (1, 0, 2))
    sys.exit(0)
assert os.environ["RUSTC_BOOTSTRAP"] == "1" and sys.argv[1:] == ["-q", "-Z", "unstable-options", "--report-time"]
print("test a::quick ... ok <0.001s>")
print("test a::slow - should panic ... ok <1000.500s>")
print("test a::left ... ignored")
print(ran % (2, 1, 0))
{ending}
"""


class TheCaps(unittest.TestCase):
    """`hold`, on one suite with a cap of 100 s and a limit of 10 s a test."""

    def setUp(self):
        for name, value in {
            "CAPS": {"suite": 100},
            "OTHERS": 5,
            "A_TEST": 10,
            "LET_OVER": {},
            "MACHINES": {
                test_cost.REFERENCE: {test_cost.ANY: 1.0},
                OTHER: {"suite": 1.5, test_cost.ANY: 1.2},
            },
        }.items():
            patch = mock.patch.object(test_cost, name, value)
            patch.start()
            self.addCleanup(patch.stop)

    def suite(self, processor=90.0, name="suite", **changed):
        fields = {
            "name": name, "processor": processor, "clock": 30.0, "passed": 2, "ignored": 0,
            "filtered": 0, "tests": {"one": 1.0, "two": 2.0}, "alone": {},
        }
        return test_cost.Suite(**fields | changed)

    def hold(self, *suites, model=test_cost.REFERENCE):
        return test_cost.hold(suites, model)

    def with_a_slow_one(self, test, took, failed=None):
        return self.suite(tests={"quick": 4.0, test: 40.0}, alone={test: (took, failed)})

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
        for less in ({"passed": 0}, {"filtered": 1}, {"tests": {}}, {"tests": {"one": 1.0}}):
            self.assertTrue(self.hold(self.suite(1.0, **less))[1], less)

    def test_a_binary_with_no_cap_of_its_own_has_the_small_one(self):
        self.assertEqual(self.hold(self.suite(), self.suite(4.0, "new"))[1], [])
        self.assertTrue(self.hold(self.suite(), self.suite(6.0, "new"))[1])
        empty = self.suite(0.0, "docs", passed=0, tests={})
        self.assertEqual(self.hold(self.suite(), empty)[1], [])

    def test_a_test_is_held_to_its_limit_by_a_run_of_its_own(self):
        self.assertEqual(self.hold(self.with_a_slow_one("slow", 9.0))[1], [])
        over = self.with_a_slow_one("slow", 11.0)
        self.assertIn("slow: 11.0 s", self.hold(over)[1][0])
        self.assertEqual(self.hold(over, model=OTHER)[1], [])

    def test_the_slow_ones_took_over_half_their_limit_by_the_clock(self):
        tests = {"under": 4.9, "over": 5.1, "most": 7.0}
        self.assertEqual(list(test_cost.slow("suite", tests, test_cost.REFERENCE)), [("most", 10), ("over", 10)])
        self.assertEqual(list(test_cost.slow("suite", tests, OTHER)), [])

    def test_a_test_let_over_has_a_limit_too_and_must_be_there(self):
        with mock.patch.object(test_cost, "LET_OVER", {"let": (30, "a reason")}):
            self.assertEqual(self.hold(self.with_a_slow_one("let", 29.0))[1], [])
            self.assertTrue(self.hold(self.with_a_slow_one("let", 31.0))[1])
            self.assertIn("let: ", self.hold(self.suite())[1][0])


class TheStep(unittest.TestCase):
    """`hold` as CI starts it, on a file of what every binary cost."""

    def step(self, **changed):
        """Each binary with a cap, its tests those let over; the first of them
        with `changed`."""
        names = [*test_cost.LET_OVER]
        with tempfile.NamedTemporaryFile("w", encoding="utf-8") as kept:
            for name in test_cost.CAPS:
                suite = test_cost.Suite(
                    name=name, processor=1.0, clock=1.0, passed=len(names), ignored=0, filtered=0,
                    tests=dict.fromkeys(names, 0.1), alone={},
                )
                kept.write(json.dumps(suite._asdict() | changed) + "\n")
                changed = {}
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

    def test_it_fails_for_a_suite_over_its_cap(self):
        done = self.step(processor=1e6)
        self.assertEqual(done.returncode, 1, done.stdout + done.stderr)
        self.assertIn("over its cap", done.stdout)

    def test_it_fails_for_a_test_that_fails_alone_and_says_what_that_said(self):
        failed = ["minimal failing input: seed = 1234", "exit status 101"]
        done = self.step(passed=1, tests={"drawn": 1e6}, alone={"drawn": [1.0, failed]})
        self.assertEqual(done.returncode, 1, done.stdout + done.stderr)
        self.assertIn("drawn: passed among the others, and not when run alone", done.stdout)
        self.assertIn("minimal failing input: seed = 1234", done.stdout)


class TheRun(unittest.TestCase):
    """`run`, as cargo calls it, on a binary that is a script."""

    def run_of(self, ending="sys.exit(0)", alone="pass"):
        with tempfile.TemporaryDirectory() as folder:
            binary = os.path.join(folder, "suite-0123456789abcdef")
            with open(binary, "w", encoding="utf-8") as file:
                file.write(BINARY.format(python=sys.executable, ending=ending, alone=alone))
            os.chmod(binary, 0o755)
            kept_in = os.path.join(folder, "cost")
            done = subprocess.run(
                [os.path.join(HERE, "test_cost.py"), "run", binary, "-q"],
                env={**os.environ, "HANI_TEST_COST": kept_in},
                capture_output=True,
                text=True,
                timeout=60,
            )
            if not os.path.exists(kept_in):
                return done, []
            with open(kept_in, encoding="utf-8") as file:
                return done, [json.loads(line) for line in file]

    def test_it_shows_what_the_tests_said_and_writes_down_what_they_cost(self):
        done, (kept,) = self.run_of()
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertIn("test a::left ... ignored\n", done.stdout)
        self.assertEqual(kept["name"], "suite")
        self.assertEqual((kept["passed"], kept["ignored"], kept["filtered"]), (2, 1, 0))
        self.assertEqual(kept["tests"], {"a::quick": 0.001, "a::slow": 1000.5})
        self.assertGreater(kept["processor"], 0.0)

    def test_a_slow_test_is_run_again_by_itself(self):
        _, (kept,) = self.run_of()
        self.assertEqual([*kept["alone"]], ["a::slow"])
        took, failed = kept["alone"]["a::slow"]
        self.assertGreater(took, 0.0)
        self.assertIsNone(failed)

    def test_a_test_that_does_not_pass_alone_is_kept_with_what_it_said(self):
        for ending, status in (("sys.exit(101)", 101), ("os.abort()", -6)):
            done, (kept,) = self.run_of(alone=f'print("seed = 1234", flush=True); {ending}')
            self.assertEqual(done.returncode, 0, done.stderr)
            self.assertEqual(kept["alone"]["a::slow"][1], ["seed = 1234", f"exit status {status}"])
        # Nor is it a pass to run no test, or to die after the last of them.
        for ending in ("print(ran % (0, 0, 3)); sys.exit(0)", "print(ran % (1, 0, 2)); sys.exit(101)"):
            _, (kept,) = self.run_of(alone=ending)
            self.assertTrue(kept["alone"]["a::slow"][1])

    def test_tests_that_fail_or_are_killed_fail_the_step(self):
        for ending, status in (("sys.exit(101)", 101), ("sys.stdout.flush(); os.kill(os.getpid(), 9)", 137)):
            done, kept = self.run_of(ending)
            self.assertEqual((done.returncode, kept), (status, []))


if __name__ == "__main__":
    unittest.main()
