#!/usr/bin/env python3
# SPDX-License-Identifier: AGPL-3.0-only
"""What the tests cost in processor time, and the caps CI holds it to
(issue 650).

    scripts/test_cost.py run BINARY ARGS...   run one test binary and write
                                              down what it cost
    scripts/test_cost.py hold                 hold what was written down to
                                              the caps below

`run` is a cargo runner. CI sets it for its test steps, with the file to write
to, and cargo then starts each test binary through it:

    CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUNNER="scripts/test_cost.py run"
    HANI_TEST_COST=/some/file

**Processor time, not the clock**: the user and system time of the test
binary, which waiting behind other work does not add to.

**The caps are for GitHub's runners alone.** Processor time is a matter of the
processor too: the same commit's engine tests took 544 to 588 s on one of
GitHub's models and 781 and 810 s on another. So a cap is written for `REFERENCE`, and
`MACHINES` has what each other model takes of it. Nothing holds the caps on a
desktop, whose processor is another again and is shared with other work.

**A cap is a ratchet.** Tests got faster: lower it, in the same pull request.
Tests need more: raising it is a line in a pull request that says why.

**No test over a limit of its own.** The test runner gives each test's time by
the clock, among the others. Those that took over half the limit `run` runs
again, each alone, and it is the processor time of that run which is held to the
limit. A test that keeps all four of a runner's processors busy can take twice
the limit and still end within half of it: that one is not looked at. One that
does not pass alone is a fault, and `hold` prints what it said: a property test
draws new cases, and the case that failed it is nowhere else.

The times come from the test runner's `--report-time`, which it gives a stable
compiler only with `RUSTC_BOOTSTRAP=1`. That is set for the test binary and
not for cargo, so nothing is compiled by it. A toolchain that no longer takes
it fails every test step, at once and saying so.

A program that a test starts writes to the same output, and what it writes can
land in the middle of a test's line, which the test runner writes in pieces. So
a time is looked for from the test's name on, over the lines that follow. One
that is not found is a warning with the test's name. Only when many are not
found is it a fault: see `UNREAD`.
"""

import json
import os
import re
import subprocess
import sys
import time
from typing import NamedTuple

# The one place for the numbers. Seconds of processor time on REFERENCE, a
# fifth over what was measured there (docs/PERFORMANCE.md, "A cap on what the
# tests cost"). The engine's was not measured there: its tests are about 340 s
# by their instructions, and some 35 more are left for the new Smooth of pull
# request 712, whose tests come under this cap: 375, and a fifth over that is
# 450. A runner has been 34 in a hundred slower than its factor. That is 456 of
# the 340, and with the 35 added a runner more than 20 in a hundred slower goes
# over. The application's is with room for the 34, over the 581 s of one job on
# REFERENCE, of pull request 771 (issue 631). A job on an EPYC 9V74 (a2049804)
# was 615 of the same seconds by that processor's factor, so arithmetic: the
# room is for such as that, and the cap is 30 in a hundred over it. Every binary
# named here must have run. One that is not named is held to OTHERS.
CAPS = {
    "hanisculpt": 800,
    "hani_core": 450,
    "offscreen": 122,
    "hostile_meshes": 24,
}
OTHERS = 5

# One test, alone, in the same seconds, and those let over it: the test, its own
# limit, and why. A test that is renamed or gone takes its line here with it.
A_TEST = 35
LET_OVER = {}

REFERENCE = "Intel(R) Xeon(R) 6975P-C"
# What a model takes for each second of the reference, by binary; ANY for those
# not named. On a model that is not here the caps are doubled, and CI shows a
# warning that asks for its row.
ANY = "any"
MACHINES = {
    REFERENCE: {ANY: 1.0},
    "AMD EPYC 9V74 80-Core Processor": {"hanisculpt": 1.02, "hani_core": 1.10, ANY: 1.27},
    "AMD EPYC 7763 64-Core Processor": {"hanisculpt": 1.22, "hani_core": 1.40, ANY: 1.44},
    "INTEL(R) XEON(R) PLATINUM 8573C": {"hanisculpt": 1.30, "hani_core": 1.30, ANY: 1.24},
    "Intel(R) Xeon(R) 6973P-C": {"hanisculpt": 1.22, "hani_core": 1.19, ANY: 1.25},
    "AMD EPYC 9V45 96-Core Processor": {"hanisculpt": 0.80, "hani_core": 0.82, ANY: 1.05},
    "Intel(R) Xeon(R) Platinum 8370C CPU @ 2.80GHz": {"hanisculpt": 1.45, "hani_core": 1.58, ANY: 1.38},
}
UNKNOWN = {ANY: 2.0}

# The share of a suite's times that may go unread, and one may in any. A line is
# lost to a program that a test started, and of the 2,062 tests hardly any start
# one. A test runner that writes its times another way loses them all, and then
# no test is held to a limit.
UNREAD = 0.1

REPORT_TIME = ["-Z", "unstable-options", "--report-time"]
TEST = re.compile(r"test (\S+)(?: - should panic)? \.\.\. ")
ENDED = re.compile(r"<([0-9.]+)s>|ignored")
RESULT = re.compile(
    r"^test result: \w+\. (\d+) passed; \d+ failed; (\d+) ignored; \d+ measured; (\d+) filtered out"
)


class Suite(NamedTuple):
    """One run of a test binary, as `run` wrote it down."""

    name: str
    processor: float
    clock: float
    passed: int
    ignored: int
    filtered: int
    tests: dict  # name: seconds by the clock, among the others
    unread: list  # the names of those whose time was not found
    # name: the seconds of processor time of a run by itself, and the lines it
    # wrote if it did not pass; of each of `slow`
    alone: dict


def factor_of(suite, model):
    factors = MACHINES.get(model, UNKNOWN)
    return factors.get(suite, factors[ANY])


def slow(suite, tests, model):
    """The tests that took over half their limit by the clock, slowest first,
    each with its limit."""
    for test, clock in sorted(tests.items(), key=lambda test: -test[1]):
        limit = (LET_OVER[test][0] if test in LET_OVER else A_TEST) * factor_of(suite, model)
        if clock > limit / 2:
            yield test, limit


def spend(command, environment=None, shown=True):
    """Runs a command: its exit status, seconds of processor time, seconds by
    the clock, and the lines it wrote."""
    began = time.monotonic()
    child = subprocess.Popen(command, env=environment, stdout=subprocess.PIPE)
    lines = []
    for line in child.stdout:
        if shown:
            sys.stdout.buffer.write(line)
            sys.stdout.buffer.flush()
        lines.append(line.decode("utf-8", "replace").rstrip("\n"))
    child.stdout.close()
    _, status, used = os.wait4(child.pid, 0)
    child.returncode = os.waitstatus_to_exitcode(status)
    return child.returncode, used.ru_utime + used.ru_stime, time.monotonic() - began, lines


def with_times():
    return {**os.environ, "RUSTC_BOOTSTRAP": "1"}


def name_of(binary):
    """`hani_core` of `.../deps/hani_core-8d9629eb84791c44`."""
    return re.sub(r"-[0-9a-f]{16}$", "", os.path.basename(binary))


def times_of(lines):
    """The time of each test that ran, by its name, and the names of those that
    have none. Asked only of tests that all passed: a test has a time or was
    ignored."""
    tests, unread, waiting = {}, [], None
    for line in lines:
        rest = line
        if began := TEST.search(line):
            if waiting:
                unread.append(waiting)
            waiting, rest = began[1], line[began.end():]
        if waiting and (ended := ENDED.search(rest)):
            if ended[1]:
                tests[waiting] = float(ended[1])
            waiting = None
    return tests, unread + ([waiting] if waiting else [])


def run(binary, arguments, kept_in):
    status, processor, clock, lines = spend([binary, *arguments, *REPORT_TIME], with_times())
    results = [found for found in map(RESULT.match, lines) if found]
    # Tests that failed say so themselves, and nothing holds them to a cap.
    if results and status == 0:
        passed, ignored, filtered = (int(count) for count in results[-1].groups())
        name = name_of(binary)
        tests, unread = times_of(lines)
        suite = Suite(
            name=name,
            processor=processor,
            clock=clock,
            passed=passed,
            ignored=ignored,
            filtered=filtered,
            tests=tests,
            unread=unread,
            alone={test: alone(binary, test) for test, _ in slow(name, tests, model_of_processor())},
        )
        with open(kept_in, "a", encoding="utf-8") as file:
            file.write(json.dumps(suite._asdict()) + "\n")
    return status if status >= 0 else 128 - status


def alone(binary, test):
    """The processor time of one test run by itself, and what it wrote if it
    did not pass."""
    status, processor, _, lines = spend([binary, "--exact", test], shown=False)
    results = [found for found in map(RESULT.match, lines) if found]
    passed = status == 0 and results and results[-1][1] == "1"
    return processor, None if passed else [*lines, f"exit status {status}"]


def hold(suites, model):
    """What to say of the suites, and what is wrong with them."""
    said = [f"processor: {model}"]
    wrong = []
    if model not in MACHINES:
        said.append(
            f"::warning title=The caps on test time::no row of MACHINES in scripts/test_cost.py for"
            f" '{model}', so the caps were doubled; its row is each figure below over the one measured"
            f" on {REFERENCE}"
        )
    for name in CAPS:
        if not any(suite.name == name for suite in suites):
            wrong.append(f"{name}: its tests did not run")
    for test in LET_OVER:
        if not any(test in suite.tests or test in suite.unread for suite in suites):
            wrong.append(f"{test}: let over the limit in LET_OVER, and no test of that name ran")
    for suite in suites:
        if suite.passed == 0 and suite.name not in CAPS:
            continue
        cap = CAPS.get(suite.name, OTHERS) * factor_of(suite.name, model)
        said.append(
            f"{suite.name}: {suite.processor:.0f} s of processor time, cap {cap:.0f} s here"
            f" ({suite.clock:.0f} s by the clock, {suite.passed} passed, {suite.ignored} ignored)"
        )
        if suite.filtered or not suite.passed:
            wrong.append(
                f"{suite.name}: not the whole of its tests:"
                f" {suite.passed} passed, {suite.filtered} left out"
            )
        if len(suite.tests) != suite.passed:
            missing = abs(suite.passed - len(suite.tests))
            text = (
                f"{suite.name}: {suite.passed} passed, {len(suite.tests)} timed; no time was read of"
                f" {', '.join(suite.unread[:20]) or 'any that it named'}"
            )
            if missing > max(1, UNREAD * suite.passed):
                wrong.append(text)
            else:
                said.append(f"::warning title=The caps on test time::{text}")
        if suite.processor > cap:
            slowest = sorted(suite.tests.items(), key=lambda test: -test[1])
            over = suite.processor - cap
            wrong.append(
                f"{suite.name}: {suite.processor:.0f} s of processor time is {over:.0f} s"
                f" ({over / cap:.0%}) over its cap of {cap:.0f} s here; the slowest by the clock:"
            )
            wrong += [f"    {clock:6.1f} s  {test}" for test, clock in slowest[:20]]
        for test, limit in slow(suite.name, suite.tests, model):
            took, failed = suite.alone[test]
            if failed:
                wrong.append(f"{test}: passed among the others, and not when run alone, which said:")
                wrong += [f"    {line}" for line in failed]
                continue
            said.append(f"    alone {took:5.1f} s, limit {limit:.0f} s here  {test}")
            if took > limit:
                wrong.append(
                    f"{test}: {took:.1f} s of processor time alone, over the {limit:.0f} s a test may take here"
                )
    return said, wrong


def model_of_processor():
    with open("/proc/cpuinfo", encoding="utf-8") as file:
        for line in file:
            if line.startswith("model name"):
                return line.split(":", 1)[1].strip()
    return "unknown"


def main(arguments):
    kept_in = os.environ.get("HANI_TEST_COST")
    if not kept_in:
        sys.exit("test_cost: HANI_TEST_COST names no file")
    if len(arguments) >= 2 and arguments[0] == "run":
        sys.exit(run(arguments[1], arguments[2:], kept_in))
    if arguments != ["hold"]:
        sys.exit("test_cost: run BINARY ARGS..., or hold")
    with open(kept_in, encoding="utf-8") as file:
        suites = [Suite(**json.loads(line)) for line in file]
    said, wrong = hold(suites, model_of_processor())
    print("\n".join(said))
    if wrong:
        print("\nThe caps are in scripts/test_cost.py, which says what may be done about them.")
        print("\n".join(wrong))
        sys.exit(1)


if __name__ == "__main__":
    main(sys.argv[1:])
