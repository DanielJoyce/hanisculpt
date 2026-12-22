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
# * In a worktree, build folders of the worktree's own: `target/`, and
#   `target/check/` for a check or clippy, which may run beside a build and
#   would wait in one folder for as long as the build compiles (cargo locks a
#   folder while it writes there). The main checkout has `target/` for both.
#   Nothing is shared, so nothing is built again because another worktree
#   built something else, and no worktree can run another's code: cargo names
#   what it builds of a workspace after the crate's place in it, not after
#   where the workspace is, and calls it fresh when no source file is newer.
#   Until 2026-12-22 all worktrees shared one folder, and each change of
#   checkout built the workspace's crates again: 151 s for a worktree in
#   which nothing had changed (issue 610, measured there). A new folder is
#   given the main checkout's dependencies as clones: `seed-target.sh`.
# * With CARGO_TARGET_DIR set, that folder in their place, not seeded, for one
#   checkout: the first to be given it is written in it, and any other is
#   refused (`given_folder` below). `--target-dir` is not looked at.
# * A line for each lock taken, in `hani-cargo.log` beside the locks:
#   `lane_let_go` below. `scripts/lock-log.sh` reads it back.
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
# defines the run_folder_* and lane_* functions and does nothing else.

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

# Takes the lock of a lane, `build` or `check`, waiting for it if it must,
# and holds it on descriptor 9 until `lane_let_go` or the end of the process
# and of all that it started. COMMON is the repository's own folder (`.git` of
# the main checkout); CHECKOUT and COMMAND are for the log.
#
#   lane_take COMMON LANE CHECKOUT COMMAND
lane_log=""
lane_times=""
lane_whose=""
lane_take() {
    local file waiting asked got name command
    case "$2" in
        check)
            file="$1/hani-cargo-check.lock"
            waiting="another check or clippy"
            ;;
        *)
            file="$1/hani-cargo.lock"
            waiting="another cargo"
            ;;
    esac
    printf -v asked '%(%s)T' -1
    exec 9>"$file"
    if ! flock --nonblock 9; then
        echo "$(basename "$0" .sh): $waiting is running here or in a worktree; waiting for it" >&2
        flock 9
    fi
    printf -v got '%(%s)T' -1
    # The worktree's name and not its path, and of the command one plain word:
    # the first argument that is no flag may be a flag's value, and a path.
    name=${3##*/}
    command=$4
    [[ $command =~ ^[a-z][a-z-]*$ ]] || command="?"
    lane_log="$1/hani-cargo.log"
    lane_times="$asked"$'\t'"$got"
    lane_whose="$2"$'\t'"${name//[[:cntrl:]]/?}"$'\t'"$command"
}

# Lets the lane's lock go, if this process took one, and writes its line in
# the log: when it asked for the lock, when it got it and when it let go
# (seconds since 1970), the lane, the worktree's name and cargo's subcommand
# (`gate` for a whole gate), with tabs between. The log is cut to its last
# 2,000 lines when it passes 256 KiB, some 3,500 lines (arithmetic). A run
# killed with SIGKILL writes no line, and one whose cargo outlives it writes
# when it ended itself, though that cargo still holds the lock.
lane_let_go() {
    [ -n "$lane_log" ] || return 0
    local let_go kept
    printf -v let_go '%(%s)T' -1
    (
        flock 7
        printf '%s\t%s\t%s\n' "$lane_times" "$let_go" "$lane_whose" >&7
        if [ "$(stat -c %s "$lane_log")" -gt 262144 ]; then
            kept=$(tail -n 2000 "$lane_log")
            printf '%s\n' "$kept" >"$lane_log"
        fi
    ) 2>/dev/null 7>>"$lane_log" || true
    lane_log=""
    exec 9>&-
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

# Which lock, and which build folder: see the head of this file.
lane="build"
case "$subcommand" in
    check | c | clippy) lane="check" ;;
esac

if [ "$lane" = check ] && [ -z "${HANI_CARGO_NO_LOCK:-}" ]; then
    export CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-4}"
fi
export CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-8}"
export RUST_TEST_THREADS="${RUST_TEST_THREADS:-8}"

# Refuses a CARGO_TARGET_DIR that is another checkout's: cargo would call that
# one's crates fresh and run its code (see the head of this file). A folder is
# a checkout's if it is in its `target/`, or if `.hani-checkout` in it names
# it. That file is linked into place whole, so of two that come at once one is
# written and both read it. A folder that cargo has built in and that names
# nobody may be anyone's.
given_folder() {
    local folder=$1 tree whose="" mark
    folder=$(realpath -m -- "$folder")
    while IFS= read -r -d '' tree; do
        case "$tree" in "worktree "*) tree=$(realpath -m -- "${tree#worktree }") ;; *) continue ;; esac
        case "$folder/" in "$tree/target/"*) whose=$tree ;; esac
    done < <(git worktree list --porcelain -z)
    if [ -z "$whose" ]; then
        if [ ! -e "$folder/.hani-checkout" ] && [ -e "$folder/.rustc_info.json" ]; then
            whose="a checkout it does not name"
        else
            mkdir -p "$folder"
            mark=$(mktemp "$folder/.hani-checkout.XXXXXX")
            printf '%s\n' "$here" >"$mark"
            ln -T "$mark" "$folder/.hani-checkout" 2>/dev/null || true
            rm -f "$mark"
            whose=$(cat "$folder/.hani-checkout")
        fi
    fi
    if [ "$whose" != "$here" ]; then
        echo "cargo-serial: CARGO_TARGET_DIR is the build folder of $whose, whose code cargo would run here; give another" >&2
        return 1
    fi
}

seed=""
if [ -n "${CARGO_TARGET_DIR:-}" ]; then
    given_folder "$CARGO_TARGET_DIR"
elif [ "$here" != "$main" ]; then
    if [ "$lane" = check ]; then
        export CARGO_TARGET_DIR="$here/target/check"
    else
        export CARGO_TARGET_DIR="$here/target"
    fi
    seed=yes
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
    lane_let_go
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
    lane_take "$common" "$lane" "$here" "$subcommand"
fi

# A build that starts without the dependencies is slow and right, so nothing
# that fails in there stops the run.
if [ -n "$seed" ]; then
    "$(dirname "${BASH_SOURCE[0]}")/seed-target.sh" "$main" "$here" "$CARGO_TARGET_DIR" || true
fi

status=0
cargo "$@" || status=$?
exit "$status"
