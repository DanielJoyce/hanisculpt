#!/usr/bin/env python3
# SPDX-License-Identifier: AGPL-3.0-only
"""What the tests cost in processor time, and the caps CI holds it to
(issue 650).

    scripts/test_cost.py run BINARY ARGS...   run one test, or one listing of
                                              a binary's tests, and write
                                              down what it was
    scripts/test_cost.py hold                 hold what was written down to
                                              the caps below

`run` is a cargo runner. CI sets it for its test step, with the file to write
to and the yardstick, which it has built from `scripts/yardstick.rs`:

    CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUNNER="scripts/test_cost.py run"
    HANI_TEST_COST=/some/file
    HANI_YARDSTICK=/some/program

cargo-nextest (`.config/nextest.toml`) starts each test in a process of its
own through it, as `BINARY --exact NAME ...`, and each listing of a binary's
tests, as `BINARY --list ...`.

**Processor time, not the clock**: the user and system time of the test's
process, which waiting behind other work does not add to. A binary's is the
sum of its tests'. A test that keeps four processors busy for a second has
four.

**The caps go by how fast the runner is.** Processor time is a matter of the
processor too: one commit's tests took seven tenths more on one of GitHub's
runners than on another, and runners of one model differ by a third. So now and
then, before it starts a test, `run` times the yardstick, a small fixed piece of
work, and the caps are for a runner on which the middle of those times is
`USUAL`: one that takes twice as long over it has twice the cap (issue 881).
A model of processor has a least reading of its own, in `AT_LEAST`.
Nothing holds the caps on a desktop, which is shared with other work.

**A cap is a ratchet.** Tests got faster: lower it, in the same pull request.
Tests need more: raising it is a line in a pull request that says why.

**No test over a limit of its own**: each test's processor time is held to
`A_TEST`, or to its line in `LET_OVER`. A test is a process, so its time is
its own. (Under `cargo test` a test was timed by the clock among the others,
and run again alone when it took over half its limit.)

**The whole of each binary ran.** A listing says which tests a binary has and
which are ignored, and every test not ignored must have passed: a filter, or
a test that did not run, is a fault.
"""

import json
import math
import os
import re
import statistics
import subprocess
import sys
import time
from typing import NamedTuple

# The yardstick's milliseconds on the runner that the caps are written for:
# about the middle of what GitHub's take, 20 to 35.
USUAL = 25.0
# Seconds between one reading of the yardstick and the next, which keeps it
# under 5 s of a run, and the fewest readings the caps are held by. The middle of
# 20 is mostly within 2 in a hundred of the middle of them all; a run has 65 or
# more.
EVERY = 6.0
READINGS = 20
# The least reading the caps go by on each model of processor, whatever the
# yardstick says there: it does not fit every model alike. Of the first four it
# is what eight jobs read. The others were not among those jobs: theirs is what
# comes to no more than the caps they had, until a job there says what the
# yardstick reads. On a model that is not here the caps are half as much again,
# and CI shows a warning that asks for its row.
AT_LEAST = {
    "AMD EPYC 9V45 96-Core Processor": 20.4,
    "Intel(R) Xeon(R) 6973P-C": 26.1,
    "AMD EPYC 9V74 80-Core Processor": 28.4,
    "AMD EPYC 7763 64-Core Processor": 34.9,
    "Intel(R) Xeon(R) 6975P-C": 22.9,
    "INTEL(R) XEON(R) PLATINUM 8573C": 29.4,
    "Intel(R) Xeon(R) Platinum 8370C CPU @ 2.80GHz": 33.3,
}
NOT_KNOWN = 1.5


class Cap(NamedTuple):
    """Seconds of processor time where the yardstick takes USUAL, and how many
    of them do not go by it."""

    seconds: float
    fixed: float = 0.0

    def on(self, yardstick):
        return self.fixed + (self.seconds - self.fixed) * yardstick / USUAL


# The one place for the numbers. The first two are 11 to 17 in a hundred over
# what the tests took, against the yardstick, in eight jobs of one commit on four
# models of processor, and the other two 14 or more (docs/PERFORMANCE.md, "A
# yardstick for the caps"). The offscreen tests are lavapipe's work, which differs
# less from runner to runner than the yardstick does. Every binary named here must
# have run. One that is not named is held to OTHERS.
CAPS = {
    "hanisculpt": Cap(1125),
    "hani_core": Cap(575),
    "offscreen": Cap(183, fixed=28),
    "hostile_meshes": Cap(25),
}
OTHERS = Cap(7)

# One test, in the same seconds, and those let over it: the test, its own
# limit as a Cap, and why. A test that is renamed or gone takes its line here with it.
A_TEST = Cap(28)
LET_OVER = {}

# A line of a terse listing: a test's name and what it is.
LISTED = re.compile(r"^(\S+): (?:test|benchmark)$")


class Suite(NamedTuple):
    """What a binary's tests cost, and which it has, from what `run` wrote
    down."""

    name: str
    processor: float
    passed: dict  # name: seconds of processor time, of each test that passed
    failed: list  # the names of those that did not
    listed: set | None  # every test the binary has, if it was listed
    ignored: set


def name_of(binary):
    """`hani_core` of `.../deps/hani_core-8d9629eb84791c44`."""
    return re.sub(r"-[0-9a-f]{16}$", "", os.path.basename(binary))


def written(kept_in, record):
    with open(kept_in, "a", encoding="utf-8") as file:
        file.write(json.dumps(record) + "\n")


def read_yardstick(yardstick, kept_in):
    """Times the yardstick, if it was not timed within EVERY, and writes down
    what it took. Tests that start together may each time it, which does no
    harm. One that fails is no fault of the test about to start: no reading is
    written, and `hold` says that there are too few."""
    last = kept_in + ".yardstick"
    if os.path.exists(last) and time.time() - os.path.getmtime(last) < EVERY:
        return
    with open(last, "w", encoding="utf-8"):
        pass
    try:
        done = subprocess.run([yardstick], stdout=subprocess.PIPE, check=True)
        reading = float(done.stdout)
    except (OSError, subprocess.CalledProcessError, ValueError) as fault:
        print(f"test_cost: no reading of the yardstick: {fault}", file=sys.stderr)
        return
    if math.isfinite(reading) and reading > 0:
        written(kept_in, {"yardstick": reading})


def run(binary, arguments, kept_in, yardstick=None):
    """Runs a listing or a test as nextest asked, its output as it is, and
    writes down what it was. The exit status is the binary's."""
    if "--list" in arguments:
        done = subprocess.run([binary, *arguments], stdout=subprocess.PIPE, check=False)
        sys.stdout.buffer.write(done.stdout)
        sys.stdout.buffer.flush()
        if done.returncode == 0:
            names = [found[1] for found in map(LISTED.match, done.stdout.decode("utf-8", "replace").splitlines()) if found]
            written(kept_in, {"listing": name_of(binary), "ignored": "--ignored" in arguments, "tests": names})
        return done.returncode
    if yardstick:
        read_yardstick(yardstick, kept_in)
    began = time.monotonic()
    child = subprocess.Popen([binary, *arguments])
    _, status, used = os.wait4(child.pid, 0)
    code = os.waitstatus_to_exitcode(status)
    test = arguments[arguments.index("--exact") + 1] if "--exact" in arguments[:-1] else None
    written(kept_in, {
        "test": test,
        "name": name_of(binary),
        "processor": used.ru_utime + used.ru_stime,
        "clock": time.monotonic() - began,
        "status": code,
    })
    return code if code >= 0 else 128 - code


def suites_of(records):
    """Each binary's Suite, from the lines `run` wrote."""
    found = {}

    def suite(name):
        return found.setdefault(name, {"passed": {}, "failed": [], "listed": None, "ignored": set()})

    for record in records:
        if "yardstick" in record:
            continue
        if "listing" in record:
            listed = suite(record["listing"])
            if record["ignored"]:
                listed["ignored"] |= set(record["tests"])
            else:
                listed["listed"] = (listed["listed"] or set()) | set(record["tests"])
        elif record["status"] == 0:
            suite(record["name"])["passed"][record["test"]] = record["processor"]
        else:
            suite(record["name"])["failed"].append(record["test"])
    return [
        Suite(name=name, processor=sum(fields["passed"].values()), **fields)
        for name, fields in found.items()
    ]


def yardstick_of(records):
    """The middle of the yardstick's readings, or None if they are too few to
    go by."""
    readings = [record["yardstick"] for record in records if "yardstick" in record]
    return statistics.median(readings) if len(readings) >= READINGS else None


def hold(suites, yardstick, model):
    """What to say of the suites, and what is wrong with them."""
    said = [f"processor: {model}"]
    wrong = []
    if yardstick is None:
        wrong.append(f"the yardstick was read fewer than {READINGS} times, so how fast this runner is is not known")
        yardstick = USUAL
    else:
        said.append(f"yardstick: {yardstick:.1f} ms, where the caps are written for {USUAL:.0f}")
    if model in AT_LEAST:
        yardstick = max(yardstick, AT_LEAST[model])
    else:
        said.append(
            f"::warning title=The caps on test time::no row of AT_LEAST in scripts/test_cost.py for"
            f" '{model}', so the caps were raised by half; its row is the yardstick's reading above"
        )
        yardstick *= NOT_KNOWN
    for name in CAPS:
        if not any(suite.name == name and suite.passed for suite in suites):
            wrong.append(f"{name}: its tests did not run")
    for test in LET_OVER:
        if not any(test in suite.passed for suite in suites):
            wrong.append(f"{test}: let over the limit in LET_OVER, and no test of that name ran")
    for suite in suites:
        if not suite.passed and not suite.failed and suite.name not in CAPS:
            continue
        cap = CAPS.get(suite.name, OTHERS).on(yardstick)
        said.append(
            f"{suite.name}: {suite.processor:.0f} s of processor time, cap {cap:.0f} s here"
            f" ({len(suite.passed)} passed, {len(suite.ignored)} ignored)"
        )
        if suite.failed:
            wrong.append(f"{suite.name}: {len(suite.failed)} did not pass: {', '.join(suite.failed[:20])}")
        if suite.listed is None:
            wrong.append(f"{suite.name}: its tests were not listed, so whether all of them ran is not known")
        else:
            missing = sorted(suite.listed - suite.ignored - set(suite.passed) - set(suite.failed))
            if missing:
                wrong.append(
                    f"{suite.name}: not the whole of its tests: {len(suite.passed)} passed,"
                    f" {len(missing)} did not run: {', '.join(missing[:20])}"
                )
        if suite.processor > cap:
            slowest = sorted(suite.passed.items(), key=lambda test: -test[1])
            over = suite.processor - cap
            wrong.append(
                f"{suite.name}: {suite.processor:.0f} s of processor time is {over:.0f} s"
                f" ({over / cap:.0%}) over its cap of {cap:.0f} s here; the dearest:"
            )
            wrong += [f"    {took:6.1f} s  {test}" for test, took in slowest[:20]]
        for test, took in sorted(suite.passed.items(), key=lambda test: -test[1]):
            limit = (LET_OVER[test][0] if test in LET_OVER else A_TEST).on(yardstick)
            if took > limit / 2:
                said.append(f"    {took:5.1f} s, limit {limit:.0f} s here  {test}")
            if took > limit:
                wrong.append(
                    f"{test}: {took:.1f} s of processor time, over the {limit:.0f} s a test may take here"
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
        sys.exit(run(arguments[1], arguments[2:], kept_in, os.environ.get("HANI_YARDSTICK")))
    if arguments != ["hold"]:
        sys.exit("test_cost: run BINARY ARGS..., or hold")
    with open(kept_in, encoding="utf-8") as file:
        records = [json.loads(line) for line in file]
    said, wrong = hold(suites_of(records), yardstick_of(records), model_of_processor())
    print("\n".join(said))
    if wrong:
        print("\nThe caps are in scripts/test_cost.py, which says what may be done about them.")
        print("\n".join(wrong))
        sys.exit(1)


if __name__ == "__main__":
    main(sys.argv[1:])
