#!/usr/bin/env bash
# SPDX-License-Identifier: AGPL-3.0-only
#
# The gate before a merge (CLAUDE.md, "The gate before a merge"), in order,
# one cargo at a time, with the counts at the end.
#
#   scripts/gate.sh                 the whole gate
#   scripts/gate.sh fmt clippy      only the steps named
#
# Steps: dashes guides fmt clippy wasm core gpu app release
#
# From its first step that builds to its end, the gate holds the machine's
# cargo lock (scripts/cargo-serial.sh), so nothing else that builds through
# it starts until the gate is done: a build of another worktree between two
# steps would make the next one build the workspace's crates again. The
# dashes, guides and fmt steps build nothing and do not take it, so
# `scripts/gate.sh dashes guides fmt` never waits behind another worktree's
# build.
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
# At its end the gate says, on a line called `temporary`, what was left in
# the temporary directory (issue 528: the tests had left 8.4 GB there and
# filled its quota).
# * What its runs' tests left: what each run's own TMPDIR still held when
#   the run ended, which cargo-serial.sh appends to `temporary-left` here
#   before it removes the run's folder. This is the gate's alone, and fails
#   it, with the names: every test keeps its files in a
#   `hani_core::testing::Scratch`, which removes them however the test ends.
# * What appeared in the temporary directory outside the runs' folders:
#   entries called `hani-*` there and in /tmp that were not there when the
#   gate took the build lock, in `temporary-seen`. Holding the lock, no other
#   test run starts, but another process may still write there, so this is
#   what was seen during the gate, not what the gate left, and a note only.
#   A gate that takes no lock (no step of it builds) does not count it.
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
#
# The dashes step is `scripts/no-dashes.sh`: no text file of the checkout
# outside `assets/` holds an em-dash or an en-dash, or an HTML entity that
# draws one (issue 530). It needs no cargo either.

set -uo pipefail

# A test that needs a graphics adapter fails without one: see the head.
export HANI_REQUIRE_ADAPTER=1

cd "$(git rev-parse --show-toplevel)" || exit 70
serial="$(pwd)/scripts/cargo-serial.sh"
common=$(git rev-parse --path-format=absolute --git-common-dir)

all_steps="dashes guides fmt clippy wasm core gpu app release"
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
# head of this file. Sourced, cargo-serial.sh defines the run_folder_*
# functions and runs nothing. A folder whose checkout reads as empty is left.
# shellcheck source=/dev/null
. "$serial"
here=$(pwd)
parent=$(run_folder_parent) || parent=""
while IFS= read -r -d '' ended && IFS= read -r -d '' checkout; do
    if [ -n "$checkout" ] && { [ "$checkout" = "$here" ] || [ ! -d "$checkout" ]; }; then
        run_folder_remove hani-gate "$ended" "$parent"
    fi
done < <(run_folders_ended hani-gate)
run_folder_make hani-gate "$here"
# shellcheck disable=SC2154 # set by run_folder_make
logs=$run_folder
echo "gate: $(git rev-parse --short HEAD) on $(git branch --show-current), output in $logs"

# What each run's tests left: see the head of this file.
export HANI_RUN_LEFT="$logs/temporary-left"
: >"$HANI_RUN_LEFT"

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
    # Counted from here: what other checkouts' runs left while this gate
    # waited is theirs. Holding the lock, no other test run starts.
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
        dashes | guides | fmt) ;;
        *) take_the_lock ;;
    esac
    case "$step" in
        dashes) run dashes scripts/no-dashes.sh ;;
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

# What was left in the temporary directory: see the head of this file. An
# entry of `temporary-left` is ended by a NUL; a newline in a name is shown
# as `?`.
left=$(tr '\n\0' '?\n' <"$logs/temporary-left")
entries=$(printf '%s' "$left" | grep -c '^' || true)
bytes=$(printf '%s\n' "$left" | awk -F'\t' '{ bytes += $1 } END { print bytes + 0 }')
names=$(printf '%s\n' "$left" | sort -t$'\t' -k1,1nr | cut -f2- | head -10 | paste -sd' ')
if [ -n "$locked" ]; then
    tests_folders | comm -13 "$logs/temporary-before" - >"$logs/temporary-seen"
    seen="; $(wc -l <"$logs/temporary-seen") seen beside them during the gate (a note)"
else
    seen="; nothing counted beside them (no step took the build lock)"
fi
if [ "$entries" -eq 0 ]; then
    summary+=("ok      temporary  nothing left by its tests$seen")
else
    failed=$((failed + 1))
    noun=entries
    [ "$entries" -eq 1 ] && noun=entry
    summary+=("FAILED  temporary  left by its tests: $entries $noun, $(numfmt --to=iec "$bytes"): $names$seen  see $logs/temporary-*")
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
