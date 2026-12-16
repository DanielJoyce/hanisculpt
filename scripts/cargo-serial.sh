#!/usr/bin/env bash
# SPDX-License-Identifier: AGPL-3.0-only
#
# cargo, one build at a time on this machine, and one check beside it.
#
#   scripts/cargo-serial.sh test -p hani-core
#   scripts/cargo-serial.sh check -p hani-core --tests
#   RUSTFLAGS="-D warnings" scripts/cargo-serial.sh clippy --workspace --all-targets
#
# Every argument goes to cargo as it is. What this adds:
#
# * A lock shared by the main checkout and every worktree of it, so a second
#   cargo waits for the first instead of running beside it. The maintainer,
#   2026-11-30, after four builds at once took the laptop to a load of 57:
#   "serial 1 at a time for anything implementing/compiling".
# * A second lock, for `check` and `clippy` alone. They generate no code,
#   link nothing and run nothing, and until 2026-12-15 one of them waited
#   behind another worktree's whole test run, which is minutes of running
#   tests and no compiling at all. The maintainer, that day, with six agents
#   queued behind one lock: "Now is that a full build lock or on checks too?
#   Because they only need full builds on tests." So: one build, test or
#   bench at a time as before, and beside it at most one check or clippy,
#   held to 4 jobs. Worked out, not measured: 8 threads of a test run and 4
#   of a check are the machine's 12.
# * CARGO_BUILD_JOBS and RUST_TEST_THREADS of 8 (4 jobs for a check that
#   runs beside a build), unless already set.
# * In a worktree, one build directory shared by all worktrees
#   (`target-agents/` beside the main checkout's own `target/`), unless
#   CARGO_TARGET_DIR is already set. The main checkout keeps `target/`, so
#   an editor's own checks there are not disturbed. A check or clippy from a
#   worktree has a shared directory of its own (`target-agents-check/`):
#   cargo locks a build directory for as long as it uses it, so in one
#   directory the check would wait for the test run all the same.
# * For `cargo test`, the state, data and configuration directories pointed
#   at a fresh temporary folder, so that no test reads or writes the real
#   ones (issue 194), unless the caller has pointed all three elsewhere.
#
# Set HANI_CARGO_NO_LOCK=1 to skip the lock (the gate takes it once for the
# whole run and calls cargo under it).

set -euo pipefail

common=$(git rev-parse --path-format=absolute --git-common-dir)
main=$(dirname "$common")
here=$(git rev-parse --path-format=absolute --show-toplevel)

# The subcommand is the first argument that is not a toolchain (`+nightly`)
# or a flag.
subcommand=""
for argument in "$@"; do
    case "$argument" in
        +* | -*) ;;
        *)
            subcommand="$argument"
            break
            ;;
    esac
done

# Which lock, and which shared build directory: see the head of this file.
lane="build"
case "$subcommand" in
    check | c | clippy) lane="check" ;;
esac

if [ "$lane" = check ] && [ -z "${HANI_CARGO_NO_LOCK:-}" ]; then
    export CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-4}"
fi
export CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-8}"
export RUST_TEST_THREADS="${RUST_TEST_THREADS:-8}"
if [ "$here" != "$main" ] && [ -z "${CARGO_TARGET_DIR:-}" ]; then
    if [ "$lane" = check ]; then
        export CARGO_TARGET_DIR="$main/target-agents-check"
    else
        export CARGO_TARGET_DIR="$main/target-agents"
    fi
fi

scratch=""
cleanup() {
    if [ -n "$scratch" ]; then
        rm -rf "$scratch"
    fi
}
trap cleanup EXIT

case "$subcommand" in
    test | t | nextest | bench)
        # Redirected already if none of the three is the user's own.
        real_state="${XDG_STATE_HOME:-$HOME/.local/state}"
        real_data="${XDG_DATA_HOME:-$HOME/.local/share}"
        real_config="${XDG_CONFIG_HOME:-$HOME/.config}"
        if [ "$real_state" = "$HOME/.local/state" ] ||
            [ "$real_data" = "$HOME/.local/share" ] ||
            [ "$real_config" = "$HOME/.config" ]; then
            scratch=$(mktemp -d "${TMPDIR:-/tmp}/hani-test-home.XXXXXX")
            mkdir -p "$scratch/state" "$scratch/data" "$scratch/config"
            export XDG_STATE_HOME="$scratch/state"
            export XDG_DATA_HOME="$scratch/data"
            export XDG_CONFIG_HOME="$scratch/config"
        fi
        ;;
esac

if [ -z "${HANI_CARGO_NO_LOCK:-}" ]; then
    if [ "$lane" = check ]; then
        exec 9>"$common/hani-cargo-check.lock"
        waiting="another check or clippy"
    else
        exec 9>"$common/hani-cargo.lock"
        waiting="another cargo"
    fi
    if ! flock --nonblock 9; then
        echo "cargo-serial: $waiting is running here or in a worktree; waiting for it" >&2
        flock 9
    fi
fi

status=0
cargo "$@" || status=$?
exit "$status"
