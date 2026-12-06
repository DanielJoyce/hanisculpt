#!/usr/bin/env bash
# SPDX-License-Identifier: AGPL-3.0-only
#
# cargo, one at a time on this machine.
#
#   scripts/cargo-serial.sh test -p hani-core
#   RUSTFLAGS="-D warnings" scripts/cargo-serial.sh clippy --workspace --all-targets
#
# Every argument goes to cargo as it is. What this adds:
#
# * A lock shared by the main checkout and every worktree of it, so a second
#   cargo waits for the first instead of running beside it. The maintainer,
#   2026-11-30, after four builds at once took the laptop to a load of 57:
#   "serial 1 at a time for anything implementing/compiling".
# * CARGO_BUILD_JOBS and RUST_TEST_THREADS of 8, unless already set.
# * In a worktree, one build directory shared by all worktrees
#   (`target-agents/` beside the main checkout's own `target/`), unless
#   CARGO_TARGET_DIR is already set. The main checkout keeps `target/`, so
#   an editor's own checks there are not disturbed.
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

export CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-8}"
export RUST_TEST_THREADS="${RUST_TEST_THREADS:-8}"
if [ "$here" != "$main" ] && [ -z "${CARGO_TARGET_DIR:-}" ]; then
    export CARGO_TARGET_DIR="$main/target-agents"
fi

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
    exec 9>"$common/hani-cargo.lock"
    if ! flock --nonblock 9; then
        echo "cargo-serial: another cargo is running here or in a worktree; waiting for it" >&2
        flock 9
    fi
fi

status=0
cargo "$@" || status=$?
exit "$status"
