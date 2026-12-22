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
# * A build directory used by one checkout at a time, and forgotten by the
#   next. cargo names what it builds of the workspace after the crate's place
#   in the workspace, not after where the workspace is, and calls it fresh
#   when no source file is newer than it. So in a shared directory a worktree
#   whose files were last edited before another worktree's build ran that
#   other worktree's code, and a check passed on code that does not compile
#   (found by the fixer of issue 197 on 2026-12-15; shown that day in a toy
#   workspace of two worktrees). Now each build directory records which
#   checkout built in it last, and a different checkout first removes the
#   fingerprints of the workspace's own crates there, so cargo builds them
#   again from this checkout's files. What the dependencies built is kept.
# * For a test or bench run, a folder of its own in the temporary directory
#   (`hani-test-home.XXXXXX` under ${TMPDIR:-/tmp}), removed when the run
#   ends. The run's TMPDIR is a folder inside it, so whatever a test makes
#   with `std::env::temp_dir()` goes with it (issue 528: the tests had left
#   8.4 GB there and filled its quota). The state, data and configuration
#   directories are pointed into it too, so that no test reads or writes the
#   real ones (issue 194), unless the caller has pointed all three elsewhere.
#   The trap removes the folder only when nothing of the run still holds it:
#   a signal to this script alone (SIGTERM, SIGHUP: how the harness ends an
#   agent's background build) leaves cargo and the tests running in it. A run
#   killed with SIGKILL runs no trap at all. So every call first removes the
#   folders of runs that have ended. How one is known is below, at
#   `run_folder_make`; never by its age, and nothing else is ever taken.
#   With HANI_RUN_LEFT set to a file (the gate sets it), the trap first
#   appends to it what the run's TMPDIR still held: the bytes and the name of
#   each entry, each ended by a NUL (a name may hold a newline). That is what
#   the tests did not tidy.
#
# Set HANI_CARGO_NO_LOCK=1 to skip the lock (the gate takes it once, before
# its first step that builds, holds it to the end and calls cargo under it).
#
# Sourced (`. scripts/cargo-serial.sh`, as gate.sh does for its logs), it
# defines the run_folder_* functions and does nothing else.

# A folder of a run's own in the temporary directory: makes
# ${TMPDIR:-/tmp}/PREFIX.XXXXXX and sets run_folder to it, an absolute path.
#
#   run_folder_make PREFIX CHECKOUT
#
# How a folder is known to be a dead run's:
#
# * The maker opens the folder and takes a lock (flock) on that descriptor.
#   Every process the run starts inherits it: cargo, rustc, each test binary
#   and what a test starts. The lock is let go when the last of them has
#   ended, however it ended, so a test binary still running after its wrapper
#   was killed keeps its folder.
# * Only then is `owner` written in it (the process and the checkout), so a
#   folder with no `owner` is either just made or not this code's, and is
#   never taken.
# * A folder is a dead run's when its name has the prefix, it is this
#   user's, it has an `owner`, and its lock can be taken.
run_folder=""
run_folder_make() {
    run_folder=$(mktemp -d "${TMPDIR:-/tmp}/$1.XXXXXX")
    run_folder=$(cd -P "$run_folder" && pwd -P)
    exec {run_folder_lock}<"$run_folder"
    flock --nonblock "$run_folder_lock"
    printf '%s\t%s\n' "$$" "$2" >"$run_folder/owner"
}

# Whether nothing holds FOLDER's lock. The folder is opened first and the
# descriptor locked, so a folder another sweep has just removed is not made
# again as an empty file (flock given a path creates it).
run_folder_free() {
    { flock --nonblock 3; } 2>/dev/null 3<"$1"
}

# The temporary directory these functions list, as an absolute path with no
# link in it: `mktemp` resolves `..` through a link, and a parent that did
# not would refuse every folder it made.
run_folder_parent() {
    (cd -P "${TMPDIR:-/tmp}" 2>/dev/null && pwd -P)
}

# The folders of PREFIX in the temporary directory whose run has ended: for
# each, the folder and then the checkout that made it, each ended by a NUL,
# so that no character of a path can split a record.
#
#   run_folders_ended PREFIX
run_folders_ended() {
    local parent folder checkout
    parent=$(run_folder_parent) || return 0
    while IFS= read -r -d '' folder; do
        IFS=$'\t' read -r _ checkout 2>/dev/null <"$folder/owner" || continue
        run_folder_free "$folder" || continue
        printf '%s\0%s\0' "$folder" "$checkout"
    done < <(find "$parent" -mindepth 1 -maxdepth 1 -type d \
        -name "$1.??????" -user "$(id -u)" -print0 2>/dev/null)
}

# Removes FOLDER only if it is what this code makes: a directory, not a
# link, this user's, directly inside PARENT, named PREFIX and six letters or
# digits, of the ASCII ones alone (in another locale a range of bash's
# collates, and takes accented letters too). Anything else is left, and said
# on standard error.
#
#   run_folder_remove PREFIX FOLDER PARENT
run_folder_remove() {
    local LC_ALL=C
    local prefix=$1 folder=$2 parent=$3 name
    name=${folder##*/}
    if [ "$folder" = "$parent/$name" ] &&
        [[ $name =~ ^"$prefix"\.[A-Za-z0-9]{6}$ ]] &&
        [ -d "$folder" ] && [ ! -L "$folder" ] && [ -O "$folder" ]; then
        rm -rf -- "$folder"
    else
        printf 'cargo-serial: not removing %q: not a run folder of this code in %q\n' \
            "$folder" "$parent" >&2
    fi
}

if [ "${BASH_SOURCE[0]}" != "$0" ]; then
    return 0
fi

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

# The folders of runs that were killed: see the head of this file.
parent=$(run_folder_parent) || parent=""
while IFS= read -r -d '' ended && IFS= read -r -d '' _; do
    run_folder_remove hani-test-home "$ended" "$parent"
done < <(run_folders_ended hani-test-home)

# What the run's TMPDIR still holds is reported (see the head of this file),
# and the folder is removed only if nothing of the run still holds it: else
# it is left, with its `owner`, for the sweep of a later call. The status is
# cargo's: nothing that fails in here (under `set -e`, a removal refused)
# turns a run that passed into one that failed.
cleanup() {
    local status=$?
    if [ -z "$run_folder" ]; then
        return "$status"
    fi
    if [ -n "${HANI_RUN_LEFT:-}" ] && [ -d "$run_folder/tmp" ]; then
        find "$run_folder/tmp" -mindepth 1 -maxdepth 1 -exec du -sb --null -- {} + 2>/dev/null |
            sed -z 's|\t.*/|\t|' >>"$HANI_RUN_LEFT" || true
    fi
    exec {run_folder_lock}<&- || true
    if run_folder_free "$run_folder"; then
        run_folder_remove hani-test-home "$run_folder" "$parent" || true
    fi
    return "$status"
}
trap cleanup EXIT

case "$subcommand" in
    test | t | nextest | bench)
        run_folder_make hani-test-home "$here"
        mkdir "$run_folder/tmp"
        export TMPDIR="$run_folder/tmp"
        # Redirected already if none of the three is the user's own.
        real_state="${XDG_STATE_HOME:-$HOME/.local/state}"
        real_data="${XDG_DATA_HOME:-$HOME/.local/share}"
        real_config="${XDG_CONFIG_HOME:-$HOME/.config}"
        if [ "$real_state" = "$HOME/.local/state" ] ||
            [ "$real_data" = "$HOME/.local/share" ] ||
            [ "$real_config" = "$HOME/.config" ]; then
            mkdir "$run_folder/state" "$run_folder/data" "$run_folder/config"
            export XDG_STATE_HOME="$run_folder/state"
            export XDG_DATA_HOME="$run_folder/data"
            export XDG_CONFIG_HOME="$run_folder/config"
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

# Whose code is in the build directory: see the head of this file. The lock
# is the directory's own and is taken whatever HANI_CARGO_NO_LOCK says, since
# the gate holds the build lock alone and runs clippy in the check lane's
# directory too. Nothing that holds it waits for either lock above.
target_dir="${CARGO_TARGET_DIR:-$here/target}"
if [ ! -d "$target_dir" ]; then
    mkdir -p "$target_dir"
    # cargo writes this only into a directory it makes itself.
    printf 'Signature: 8a477f597d28d172789f06886806bc55\n# This file is a cache directory tag created by cargo.\n# For information about cache directory tags see https://bford.info/cachedir/\n' \
        >"$target_dir/CACHEDIR.TAG"
fi
exec 8>"$target_dir/.hani-owner.lock"
if ! flock --nonblock 8; then
    echo "cargo-serial: another cargo is using $(basename "$target_dir"); waiting for it" >&2
    flock 8
fi
owner=""
if [ -f "$target_dir/.hani-owner" ]; then
    owner=$(cat "$target_dir/.hani-owner")
fi
if [ "$owner" != "$here" ]; then
    # The names of the workspace's own crates. If cargo cannot say, the
    # owner is left as it was, so the next call asks again.
    names=$(cargo metadata --no-deps --format-version 1 2>/dev/null |
        python3 -I -c 'import json, sys
for package in json.load(sys.stdin)["packages"]:
    print(package["name"])' 2>/dev/null) || names=""
    if [ -n "$names" ]; then
        # <directory>/<profile>/.fingerprint/<crate>-<hash>, and the same
        # under a target's name for a cross build.
        while IFS= read -r -d '' fingerprint; do
            crate=$(basename "$fingerprint")
            crate="${crate%-*}"
            if grep -qxF -- "$crate" <<<"$names"; then
                rm -rf "$fingerprint"
            fi
        done < <(find "$target_dir" -mindepth 3 -maxdepth 4 -type d -path '*/.fingerprint/*' -print0)
        printf '%s\n' "$here" >"$target_dir/.hani-owner"
    fi
fi

status=0
cargo "$@" || status=$?
exit "$status"
