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
GitHub's models and 781 s on another. So a cap is written for `REFERENCE`, and
`MACHINES` has what each other model takes of it. Nothing holds the caps on a
desktop, whose processor is another again and is shared with other work.

**A cap is a ratchet.** Tests got faster: lower it, in the same pull request.
Tests need more: raising it is a line in a pull request that says why.

**No test over a limit of its own.** The test runner gives each test's time by
the clock, among the others. Those that took over half the limit are run again,
each alone, and it is the processor time of that run which is held to the
limit. A test that keeps all four of a runner's processors busy can take twice
the limit and still end within half of it: that one is not looked at.

The times come from the test runner's `--report-time`, which it gives a stable
compiler only with `RUSTC_BOOTSTRAP=1`. That is set for the test binary and
not for cargo, so nothing is compiled by it. A toolchain that no longer takes
it fails every test step, at once and saying so.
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
# tests cost"). Every binary named here must have run. One that is not named is
# held to OTHERS.
CAPS = {
    "hanisculpt": 1360,
    "hani_core": 680,
    "offscreen": 122,
    "hostile_meshes": 24,
}
OTHERS = 5

# One test, alone, in the same seconds, and those let over it: the test, its own
# limit, and why.
A_TEST = 35
LET_OVER = {
    "brush::stamp::tests::passing_over_bricks_changes_nothing_of_a_press": (
        160,
        "its drags are drawn at random, 32 of them; 73 to 116 s were measured (issue 650)",
    ),
    "brush::stamp::tests::a_drag_mirrored_twice_passes_over_the_bricks_it_cannot_change": (
        45,
        "four drags across a 20 mm ball, twice each (issue 650)",
    ),
}

REFERENCE = "Intel(R) Xeon(R) 6975P-C"
# What a model takes for each second of the reference, by binary; ANY for those
# not named. On a model that is not here the caps are doubled, and CI shows a
# warning that asks for its row.
ANY = "any"
MACHINES = {
    REFERENCE: {ANY: 1.0},
    "AMD EPYC 9V74 80-Core Processor": {"hanisculpt": 1.02, "hani_core": 1.10, ANY: 1.27},
    "AMD EPYC 7763 64-Core Processor": {"hanisculpt": 1.22, "hani_core": 1.40, ANY: 1.44},
    "INTEL(R) XEON(R) PLATINUM 8573C": {"hanisculpt": 1.25, "hani_core": 1.21, ANY: 1.24},
    "Intel(R) Xeon(R) 6973P-C": {"hanisculpt": 1.22, "hani_core": 1.19, ANY: 1.25},
    "AMD EPYC 9V45 96-Core Processor": {"hanisculpt": 0.80, "hani_core": 0.82, ANY: 1.05},
}
UNKNOWN = {ANY: 2.0}

REPORT_TIME = ["-Z", "unstable-options", "--report-time"]
TEST = re.compile(r"^test (\S+)(?: - should panic)? \.\.\. ok <([0-9.]+)s>$")
RESULT = re.compile(
    r"^test result: \w+\. (\d+) passed; \d+ failed; (\d+) ignored; \d+ measured; (\d+) filtered out"
)


class Suite(NamedTuple):
    """One run of a test binary, as `run` wrote it down."""

    name: str
    binary: str
    folder: str
    environment: dict
    processor: float
    clock: float
    passed: int
    ignored: int
    filtered: int
    tests: dict  # name: seconds by the clock, among the others


def spend(command, folder=None, environment=None, shown=True):
    """Runs a command: its exit status, seconds of processor time, seconds by
    the clock, and the lines it wrote."""
    began = time.monotonic()
    child = subprocess.Popen(command, cwd=folder, env=environment, stdout=subprocess.PIPE)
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


def run(binary, arguments, kept_in):
    status, processor, clock, lines = spend([binary, *arguments, *REPORT_TIME], None, with_times())
    results = [found for found in map(RESULT.match, lines) if found]
    if results:
        passed, ignored, filtered = (int(count) for count in results[-1].groups())
        suite = Suite(
            name=name_of(binary),
            binary=os.path.abspath(binary),
            folder=os.getcwd(),
            # What cargo tells a test, for a run of one test without cargo.
            environment={
                name: value
                for name, value in os.environ.items()
                if name.startswith("CARGO") or name == "LD_LIBRARY_PATH"
            },
            processor=processor,
            clock=clock,
            passed=passed,
            ignored=ignored,
            filtered=filtered,
            tests={found[1]: float(found[2]) for found in map(TEST.match, lines) if found},
        )
        with open(kept_in, "a", encoding="utf-8") as file:
            file.write(json.dumps(suite._asdict()) + "\n")
    return status if status >= 0 else 128 - status


def alone(suite, test):
    """The processor time of one test run by itself, or None if it failed."""
    status, processor, _, lines = spend(
        [suite.binary, "--exact", test], suite.folder, {**os.environ, **suite.environment}, False
    )
    results = [found for found in map(RESULT.match, lines) if found]
    return processor if status == 0 and results and results[-1][1] == "1" else None


def hold(suites, model, alone):
    """What to say of the suites, and what is wrong with them.

    `alone(suite, test)` is asked for the time of a test by itself."""
    factors = MACHINES.get(model, UNKNOWN)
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
    for suite in suites:
        if suite.passed == 0 and suite.name not in CAPS:
            continue
        factor = factors.get(suite.name, factors[ANY])
        cap = CAPS.get(suite.name, OTHERS) * factor
        said.append(
            f"{suite.name}: {suite.processor:.0f} s of processor time, cap {cap:.0f} s here"
            f" ({suite.clock:.0f} s by the clock, {suite.passed} passed, {suite.ignored} ignored)"
        )
        if suite.filtered or not suite.passed or not suite.tests:
            wrong.append(
                f"{suite.name}: not the whole of its tests, or their times were not read:"
                f" {suite.passed} passed, {suite.filtered} left out, {len(suite.tests)} timed"
            )
        slowest = sorted(suite.tests.items(), key=lambda test: -test[1])
        if suite.processor > cap:
            over = suite.processor - cap
            wrong.append(
                f"{suite.name}: {suite.processor:.0f} s of processor time is {over:.0f} s"
                f" ({over / cap:.0%}) over its cap of {cap:.0f} s here; the slowest by the clock:"
            )
            wrong += [f"    {clock:6.1f} s  {test}" for test, clock in slowest[:20]]
        for test, clock in slowest:
            limit = (LET_OVER[test][0] if test in LET_OVER else A_TEST) * factor
            if clock <= limit / 2:
                continue
            took = alone(suite, test)
            if took is None:
                wrong.append(f"{test}: failed when run alone")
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
    said, wrong = hold(suites, model_of_processor(), alone)
    print("\n".join(said))
    if wrong:
        print("\nThe caps are in scripts/test_cost.py, which says what may be done about them.")
        print("\n".join(wrong))
        sys.exit(1)


if __name__ == "__main__":
    main(sys.argv[1:])
