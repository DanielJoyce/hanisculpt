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
to:

    CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUNNER="scripts/test_cost.py run"
    HANI_TEST_COST=/some/file

cargo-nextest (`.config/nextest.toml`) starts each test in a process of its
own through it, as `BINARY --exact NAME ...`, and each listing of a binary's
tests, as `BINARY --list ...`.

**Processor time, not the clock**: the user and system time of the test's
process, which waiting behind other work does not add to. A binary's is the
sum of its tests'. A test that keeps four processors busy for a second has
four.

**The caps are for GitHub's runners alone.** Processor time is a matter of the
processor too: the same commit's engine tests took 544 to 588 s on one of
GitHub's models and 781 and 810 s on another. So a cap is written for `REFERENCE`, and
`MACHINES` has what each other model takes of it. Nothing holds the caps on a
desktop, whose processor is another again and is shared with other work.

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
#
# Those were measured under `cargo test`, a binary a process. Under nextest, a
# test a process (2026-12-29, docs/PERFORMANCE.md, "A process a test"), the
# same tests took on an EPYC 9V74 runner, one job each way (main's at 6bb739c
# and pull request 838's): the application 982 s for 587, 1.67 times, for each
# of its tests that starts an application meshes the starting ball in its own
# process, where the run had meshed it once; the offscreen tests 160 s for
# 132, 1.21 times; the engine 438 s for 403, 1.09 times; hostile_meshes 21 s
# for 18, 1.17 times. Each cap is its old one times its factor, so that each
# keeps the room it had (arithmetic): 800 to 1,340, 122 to 148, 450 to 490
# and 24 to 28. Then the starting ball's meshes were kept on disk (issue 840):
# the application's tests took 735 s of processor time for 800 on a four-core
# container, one run each way, so its cap was 1,340 times that (arithmetic),
# 1,230. Then a start was made to read less (issue 850): 706 s for 749 there,
# two runs each way, and 1,230 times that is 1,160 (arithmetic).
CAPS = {
    "hanisculpt": 1160,
    "hani_core": 490,
    "offscreen": 148,
    "hostile_meshes": 28,
}
OTHERS = 5

# One test, in the same seconds, and those let over it: the test, its own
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


def factor_of(suite, model):
    factors = MACHINES.get(model, UNKNOWN)
    return factors.get(suite, factors[ANY])


def name_of(binary):
    """`hani_core` of `.../deps/hani_core-8d9629eb84791c44`."""
    return re.sub(r"-[0-9a-f]{16}$", "", os.path.basename(binary))


def written(kept_in, record):
    with open(kept_in, "a", encoding="utf-8") as file:
        file.write(json.dumps(record) + "\n")


def run(binary, arguments, kept_in):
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
        if not any(suite.name == name and suite.passed for suite in suites):
            wrong.append(f"{name}: its tests did not run")
    for test in LET_OVER:
        if not any(test in suite.passed for suite in suites):
            wrong.append(f"{test}: let over the limit in LET_OVER, and no test of that name ran")
    for suite in suites:
        if not suite.passed and not suite.failed and suite.name not in CAPS:
            continue
        cap = CAPS.get(suite.name, OTHERS) * factor_of(suite.name, model)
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
            limit = (LET_OVER[test][0] if test in LET_OVER else A_TEST) * factor_of(suite.name, model)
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
        sys.exit(run(arguments[1], arguments[2:], kept_in))
    if arguments != ["hold"]:
        sys.exit("test_cost: run BINARY ARGS..., or hold")
    with open(kept_in, encoding="utf-8") as file:
        suites = suites_of(json.loads(line) for line in file)
    said, wrong = hold(suites, model_of_processor())
    print("\n".join(said))
    if wrong:
        print("\nThe caps are in scripts/test_cost.py, which says what may be done about them.")
        print("\n".join(wrong))
        sys.exit(1)


if __name__ == "__main__":
    main(sys.argv[1:])
