#!/usr/bin/env bash
# SPDX-License-Identifier: AGPL-3.0-only
#
# The gate before a merge (CLAUDE.md, "The gate before a merge"), in order,
# one cargo at a time, with the counts at the end.
#
#   scripts/gate.sh                 the whole gate
#   scripts/gate.sh fmt clippy      only the steps named
#
# Steps: guides fmt clippy wasm core gpu app release
#
# From its first step that builds to its end, the gate holds the machine's
# cargo lock (scripts/cargo-serial.sh), so nothing else that builds through
# it starts until the gate is done: a build of another worktree between two
# steps would make the next one build the workspace's crates again. The
# guides and fmt steps build nothing and do not take it, so
# `scripts/gate.sh guides fmt` never waits behind another worktree's build.
# Each step's output is kept in a folder printed at the start
# (`hani-gate.XXXXXX` in the temporary directory). The folder of a
# checkout's last gate is kept, passed or failed: the next gate of the same
# checkout removes it, and any gate removes those of checkouts that are
# gone, once their gate has ended (`run_folder_make` in cargo-serial.sh
# says how that is known). The whole gate takes about fifteen minutes on
# the maintainer's laptop. A step that fails does not stop the ones after
# it: the summary says which failed, and the exit status is the number of
# steps that did.
#
# At its end the gate says what the run left in the temporary directory,
# and fails if it left anything: the entries called `hani-*` that were not
# there when it took the build lock (or at its start, if no step of it
# builds), less the folders of cargo-serial.sh's runs, which
# remove themselves, and of gates (issue 528: the tests had left 8.4 GB
# there and filled its quota). A test run through cargo-serial.sh has a
# TMPDIR of its own that goes when the run ends, so what is counted is what
# a test writes to /tmp by name, not by `std::env::temp_dir()`.
#
# Every test runs with HANI_REQUIRE_ADAPTER=1, as on CI
# (`.github/workflows/ci.yml`): a test that needs a graphics adapter and
# finds none fails, saying so, where on a machine without the variable it
# skips (`hani_gpu::testing::no_adapter`, issue 483). Until then the gpu step
# ran with `--nocapture` and failed when a test printed "skipping the ...
# test", which covered the renderer's tests and not the application's. A
# test step (core, gpu, app) also fails when no test ran: cargo can exit 0
# having run nothing, a filter that matches nothing for one. And the gpu
# step fails when no test of `tests/offscreen.rs` ran: the library's tests
# passing say nothing of the render tests, which could be gone or all
# ignored.
#
# The guides step is `.claude/hooks/guide-on-read.py --check`: each guide
# under docs/guidelines/ is short enough to be shown whole, has paths that
# something falls under, and names only files that are there. It needs no
# cargo and takes well under a second.

set -uo pipefail

# A test that needs a graphics adapter fails without one: see the head.
export HANI_REQUIRE_ADAPTER=1

cd "$(git rev-parse --show-toplevel)" || exit 70
serial="$(pwd)/scripts/cargo-serial.sh"
common=$(git rev-parse --path-format=absolute --git-common-dir)

all_steps="guides fmt clippy wasm core gpu app release"
steps="${*:-$all_steps}"
for step in $steps; do
    case " $all_steps " in
        *" $step "*) ;;
        *)
            echo "gate: no step called '$step' (steps: $all_steps)" >&2
            exit 64
            ;;
    esac
done

# The logs of this checkout's last gate are kept, passed or failed, and those
# of its earlier gates and of checkouts that are gone are removed: see the
# head of this file. Sourced, cargo-serial.sh defines `run_folder_make` and
# `run_folders_ended` and runs nothing.
# shellcheck source=/dev/null
. "$serial"
here=$(pwd)
while IFS=$'\t' read -r ended checkout; do
    if [ "$checkout" = "$here" ] || [ ! -d "$checkout" ]; then
        rm -rf "$ended"
    fi
done < <(run_folders_ended hani-gate)
run_folder_make hani-gate "$here"
# shellcheck disable=SC2154 # set by run_folder_make
logs=$run_folder
echo "gate: $(git rev-parse --short HEAD) on $(git branch --show-current), output in $logs"

# The entries in the temporary directory of the shapes the tests make:
# anything called hani-*, less the folders of cargo-serial.sh's runs and of
# gates, which are not the tests'. Both the caller's TMPDIR and /tmp, for a
# test that names /tmp itself.
tests_folders() {
    printf '%s\n' "${TMPDIR:-/tmp}" /tmp | sort -u | while IFS= read -r directory; do
        find "$directory" -mindepth 1 -maxdepth 1 -name 'hani-*' \
            ! -name 'hani-test-home.*' ! -name 'hani-gate.*' -user "$(id -u)" 2>/dev/null
    done | sort
}
tests_folders >"$logs/temporary-before"

# One lock for the rest of the gate, taken before its first step that builds.
locked=""
take_the_lock() {
    [ -n "$locked" ] && return
    exec 9>"$common/hani-cargo.lock"
    if ! flock --nonblock 9; then
        echo "gate: another cargo is running here or in a worktree; waiting for it" >&2
        flock 9
    fi
    export HANI_CARGO_NO_LOCK=1
    locked=yes
    # Counted again from here: what other checkouts' runs left while this
    # gate waited is theirs. Holding the lock, no other test run starts.
    tests_folders >"$logs/temporary-before"
}

summary=()
failed=0

# The passed, failed and ignored counts of every "test result:" line of a log.
counts() {
    awk '/^test result:/ { passed += $4; failed += $6; ignored += $8; suites += 1 }
         END { if (suites) printf "%d passed, %d failed, %d ignored in %d suites", passed, failed, ignored, suites }' "$1"
}

# Whether the suite that follows cargo's "Running tests/offscreen.rs" line in a
# log passed at least one test.
ran_offscreen() {
    awk '/Running.* tests\/offscreen\.rs / { following = 1 }
         /^test result:/ { if (following && $4 > 0) ran = 1; following = 0 }
         END { exit !ran }' "$1"
}

run() {
    local step=$1
    shift
    local log="$logs/$step.log"
    local started=$SECONDS
    echo "gate: $step"
    local status=0
    "$@" >"$log" 2>&1 || status=$?
    local note=""
    if [ "$step" = gpu ] && [ "$status" -eq 0 ] && ! ran_offscreen "$log"; then
        status=1
        note="$note (no test of tests/offscreen.rs ran)"
    fi
    case "$step" in
        core | gpu | app)
            if [ "$status" -eq 0 ] && ! awk '/^test result:/ && $4 > 0 { ran = 1 } END { exit !ran }' "$log"; then
                status=1
                note="$note (no test ran)"
            fi
            ;;
    esac
    local took=$((SECONDS - started))
    local tests
    tests=$(counts "$log")
    if [ "$status" -eq 0 ]; then
        summary+=("ok      $step  ${tests:-clean}  ${took}s$note")
    else
        failed=$((failed + 1))
        summary+=("FAILED  $step  ${tests:-exit $status}  ${took}s$note  see $log")
    fi
}

for step in $steps; do
    case "$step" in
        guides | fmt) ;;
        *) take_the_lock ;;
    esac
    case "$step" in
        guides) run guides python3 .claude/hooks/guide-on-read.py --check ;;
        fmt) run fmt cargo fmt --all -- --check ;;
        clippy) RUSTFLAGS="-D warnings" run clippy "$serial" clippy --workspace --all-targets ;;
        wasm) RUSTFLAGS="-D warnings" run wasm "$serial" clippy --workspace --target wasm32-unknown-unknown ;;
        core) run core "$serial" test -p hani-core ;;
        gpu) run gpu "$serial" test -p hani-gpu ;;
        app) run app "$serial" test -p hani-app ;;
        release) RUSTFLAGS="-D warnings" run release "$serial" check --release --workspace --tests ;;
    esac
done

# What the run left in the temporary directory: see the head of this file.
tests_folders | comm -13 "$logs/temporary-before" - >"$logs/temporary-left"
if [ -s "$logs/temporary-left" ]; then
    failed=$((failed + 1))
    left=$(wc -l <"$logs/temporary-left")
    size=$(xargs -d '\n' du -sch -- <"$logs/temporary-left" 2>/dev/null | tail -1 | cut -f1)
    summary+=("FAILED  temporary  $left left, ${size:-?}: $(head -3 "$logs/temporary-left" | xargs -d '\n' -n1 basename | paste -sd' ')  see $logs/temporary-left")
else
    summary+=("ok      temporary  nothing left")
fi

echo
echo "gate: $(git rev-parse --short HEAD), load average $(cut -d' ' -f1-3 /proc/loadavg)"
printf '  %s\n' "${summary[@]}"
if [ "$failed" -eq 0 ]; then
    echo "gate: passed"
else
    echo "gate: $failed step(s) FAILED"
    grep -h -E "^test .* FAILED$|panicked at|^error" "$logs"/*.log | sort -u | head -20
fi
exit "$failed"
