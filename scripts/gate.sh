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
# Each step's output is kept in a folder printed at the start, which is
# removed when every step has passed. The whole gate takes about fifteen
# minutes on the maintainer's laptop. A step that fails does not stop the
# ones after it: the summary says which failed, and the
# exit status is the number of steps that did.
#
# `cargo test -p hani-gpu` now and then ends in SIGSEGV in the graphics
# driver (issue 247). It is run once more when it does, and the summary
# says so.
#
# The gpu step runs as CI's does (`.github/workflows/ci.yml`, issue 427):
# with `--nocapture`, and failed when a test printed "skipping the ... test",
# which a render test does when it finds no graphics adapter and so checked
# nothing. A test step (core, gpu, app) also fails when no test ran: cargo
# can exit 0 having run nothing, a filter that matches nothing for one. And
# the gpu step fails when no test of `tests/offscreen.rs` ran: the library's
# tests passing say nothing of the render tests, which could be gone or all
# ignored.
#
# The guides step is `.claude/hooks/guide-on-read.py --check`: each guide
# under docs/guidelines/ is short enough to be shown whole, has paths that
# something falls under, and names only files that are there. It needs no
# cargo and takes well under a second.

set -uo pipefail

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

logs=$(mktemp -d "${TMPDIR:-/tmp}/hani-gate.XXXXXX")
echo "gate: $(git rev-parse --short HEAD) on $(git branch --show-current), output in $logs"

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
    if [ "$step" = gpu ] && [ "$status" -ne 0 ] && grep -q "SIGSEGV" "$log"; then
        echo "gate: gpu ended in SIGSEGV (issue 247), once more"
        mv "$log" "$logs/$step.first.log"
        status=0
        "$@" >"$log" 2>&1 || status=$?
        note=" (second run, the first ended in SIGSEGV: issue 247)"
    fi
    if [ "$step" = gpu ] && [ "$status" -eq 0 ] && grep -qE "skipping the .* test" "$log"; then
        status=1
        note="$note (a render test found no graphics adapter and skipped)"
    fi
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
        gpu) run gpu "$serial" test -p hani-gpu -- --nocapture ;;
        app) run app "$serial" test -p hani-app ;;
        release) RUSTFLAGS="-D warnings" run release "$serial" check --release --workspace --tests ;;
    esac
done

echo
echo "gate: $(git rev-parse --short HEAD), load average $(cut -d' ' -f1-3 /proc/loadavg)"
printf '  %s\n' "${summary[@]}"
if [ "$failed" -eq 0 ]; then
    echo "gate: passed"
    rm -rf "$logs"
else
    echo "gate: $failed step(s) FAILED"
    grep -h -E "^test .* FAILED$|panicked at|^error|skipping the .* test" "$logs"/*.log | sort -u | head -20
fi
exit "$failed"
