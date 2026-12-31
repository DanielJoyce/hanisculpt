#!/usr/bin/env bash
# SPDX-License-Identifier: AGPL-3.0-only
#
# cargo, a few builds at a time on this machine, each with a share of it, and
# one check beside them.
#
#   scripts/cargo-serial.sh test -p hani-core
#   scripts/cargo-serial.sh check -p hani-core --tests
#   RUSTFLAGS="-D warnings" scripts/cargo-serial.sh clippy --workspace --all-targets
#   HANI_CARGO_ALONE=1 scripts/cargo-serial.sh test --release ... what_a_stroke_costs
#
# Every argument goes to cargo as it is. What this adds:
#
# * A place for each build, test or bench, on the main checkout and every
#   worktree of it together. The maintainer, 2026-11-30, after four builds at
#   once, each with every processor, took the laptop to a load of 57: "serial
#   1 at a time for anything implementing/compiling". And on 2026-12-22, after
#   agents had waited hours for one another: "the build lock could be a mutex
#   where number of builds allowed = num cores / num jobs?" (issue 627). So a
#   run gets `run_jobs` processors, there are as many places as the machine
#   has room for such runs (`places_for`), and a run waits for one
#   (`lane_take`).
# * A run whose result is a time has the machine to itself, every place of it:
#   `bench`, and any with HANI_CARGO_ALONE=1. (But for a check, which has its
#   own lane.)
# * A lane for `check`, `clippy` and `doc` alone, one at a time. They generate no
#   code, link nothing and run nothing, and until 2026-12-15 one of them
#   waited behind another worktree's whole test run. The maintainer, that day:
#   "Now is that a full build lock or on checks too? Because they only need
#   full builds on tests."
# * No lane for a call that builds nothing: `fmt`, `--version`, `test --help`.
# * What keeps a run to its share, each unless already set: `run_jobs` as
#   CARGO_BUILD_JOBS and as test threads, and one fewer rayon threads, which
#   were measured at 4 (docs/PERFORMANCE.md, "A few builds at once"). A run
#   that has the machine to itself, or that no other had a place beside when
#   it got its own (`lane_is_lone`), gets 8 jobs and 8 tests at a time, or as
#   many as there are processors if those are fewer (`wide_threads`), and as
#   many rayon threads as rayon likes, as test runs had when the times in that
#   document were taken. It keeps them when others join it: a run's threads
#   are fixed at its start. A gate asks anew at each of its steps.
# * In a worktree, build folders of the worktree's own: `target/`, and
#   `target/check/` for a check, clippy or doc, which may run beside a build and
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
# * A line for each lane taken, in `hani-cargo.log` beside the locks:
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
# Set HANI_CARGO_NO_LOCK=1 to take no lane (the gate takes a place once, before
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
# A folder in it that a killed test had shut is opened first. What cannot be
# removed all the same is said and left, and the caller goes on. Its `owner`
# goes, so no later call tries it again, unless the folder itself cannot be
# written in: that one is said by every call. (`rm` used to end the call that
# met one before it came to cargo, issue 599.)
#
#   run_folder_remove PREFIX FOLDER PARENT
run_folder_remove() {
    local LC_ALL=C
    local prefix=$1 folder=$2 parent=$3 name
    name=${folder##*/}
    if [ "$folder" = "$parent/$name" ] &&
        [[ $name =~ ^"$prefix"\.[A-Za-z0-9]{6}$ ]] &&
        [ -d "$folder" ] && [ ! -L "$folder" ] && [ -O "$folder" ]; then
        find "$folder" -type d ! -perm -700 -exec chmod u+rwx {} \; 2>/dev/null || true
        if ! rm -rf -- "$folder"; then
            rm -f -- "$folder/owner" 2>/dev/null || true
            printf 'cargo-serial: %q cannot be removed, and is left for you\n' "$folder" >&2
        fi
    else
        printf 'cargo-serial: not removing %q: not a run folder of this code in %q\n' \
            "$folder" "$parent" >&2
    fi
}

# The share of the machine that one run gets, in processors: the one number
# that is set. HANI_CARGO_JOBS is another for a trial, and counts for the run
# that is given it and not for those beside it.
run_jobs=${HANI_CARGO_JOBS:-4}
if ! [[ $run_jobs =~ ^[1-9][0-9]{0,3}$ ]]; then
    echo "cargo-serial: HANI_CARGO_JOBS is a number of processors, not '$run_jobs'" >&2
    exit 64
fi
# The most memory a run held to its share was seen to take, in GiB, rounded
# up: measured, docs/PERFORMANCE.md, "A few builds at once". One that is not
# (`lane_is_lone`) took 5.9, and there is never more than one of those.
run_peak=5

# How many runs a machine has places for: the lesser of what its processors
# and its memory give, and never none.
#
#   places_for PROCESSORS GIB JOBS
places_for() {
    local by_processors=$(($1 / $3)) by_memory=$(($2 / run_peak)) places
    places=$((by_processors < by_memory ? by_processors : by_memory))
    echo $((places > 0 ? places : 1))
}

# The places of this machine, one if it does not say how many processors or
# how much memory it has. Both are the whole machine's: neither what `taskset`
# leaves a process nor the memory limit of a container is seen.
machine_places() {
    local processors pages page
    processors=$(getconf _NPROCESSORS_ONLN) || true
    pages=$(getconf _PHYS_PAGES) || true
    page=$(getconf PAGESIZE) || true
    if [[ "$processors $pages $page" =~ ^[1-9][0-9]*\ [1-9][0-9]*\ [1-9][0-9]*$ ]]; then
        places_for "$processors" $((pages * page / 1024 / 1024 / 1024)) "$run_jobs"
    else
        echo 1
    fi
}

# The jobs, and the tests at a time, of a run that need not keep to a share: 8,
# or the processors if they are fewer, or a share if the machine does not say.
wide_threads() {
    local processors
    processors=$(getconf _NPROCESSORS_ONLN) || true
    [[ $processors =~ ^[1-9][0-9]*$ ]] || processors=$run_jobs
    echo $((processors < 8 ? processors : 8))
}

# The lane of a run of SUBCOMMAND (`gate` for a whole gate): see the head of
# this file.
#
#   lane_for SUBCOMMAND
lane_for() {
    case "$1" in
        check | c | clippy | doc | d) echo check ;;
        bench) echo alone ;;
        *) if [ -n "${HANI_CARGO_ALONE:-}" ]; then echo alone; else echo build; fi ;;
    esac
}

lane_say() { echo "$(basename "$0" .sh): $*; waiting" >&2; }

# Becomes a flock with ARGUMENTS that ends with the process PARENT, however
# that ends: a run that was killed does not stand in line. The signal is sent
# only when a parent dies after it was asked for, so whether it had died by
# then is looked at after.
#
#   lane_flock PARENT ARGUMENTS...
lane_flock() {
    # shellcheck disable=SC2016 # the dollars are the inner shell's
    exec setpriv --pdeathsig KILL sh -c '[ "$PPID" = "$0" ] && exec flock "$@"' "$@"
}

# Opens FILE, takes its lock (`--shared` for one that others may share), and
# leaves the descriptor in lane_opened. If it must wait it first says WHY.
#
#   lane_lock FILE WHY [--shared]
lane_opened=""
lane_lock() {
    local parent=$BASHPID
    exec {lane_opened}>>"$1" || return
    if ! flock --nonblock ${3:+"$3"} "$lane_opened"; then
        lane_say "$2"
        (lane_flock "$parent" ${3:+"$3"} "$lane_opened")
    fi
}

# Takes the first of the places 1 to PLACES that is free, or that comes free,
# and sets lane_place. flock waits for one file and there is one for each
# place, so when none is free a waiter is started for each, and the first to
# end decides. A lock belongs to the open file and not to the process that
# asked for it, so what a waiter got is held here. The others are stopped and
# their files closed, which gives back a place that was got a moment later.
#
#   lane_take_place COMMON PLACES
lane_take_place() {
    local parent=$BASHPID place opened ended files=() waiters=()
    for ((place = 1; place <= $2; place++)); do
        exec {opened}>>"$1/hani-cargo-place-$place.lock" || return
        files[place]=$opened
        if flock --nonblock "$opened"; then
            lane_place=$place
            break
        fi
    done
    if [ -z "$lane_place" ]; then
        lane_say "every place has a run ($2), and this one is next"
        for place in "${!files[@]}"; do
            lane_flock "$parent" "${files[place]}" &
            waiters[place]=$!
        done
        wait -n -p ended "${waiters[@]}" || return
        for place in "${!waiters[@]}"; do
            [ "${waiters[place]}" != "$ended" ] || lane_place=$place
        done
        kill "${waiters[@]}" 2>/dev/null || true
        wait "${waiters[@]}" 2>/dev/null || true
    fi
    for place in "${!files[@]}"; do
        opened=${files[place]}
        if [ "$place" = "$lane_place" ]; then
            lane_held+=("$opened")
        else
            exec {opened}>&-
        fi
    done
}

# Whether no other of the places 1 to PLACES is taken. The caller has
# lane_place, so no other run is told yes meanwhile. The answer holds for as
# long as the caller is at the head of the line too; the gate, which asks at
# each step, is not, and has how it was at that moment. A run that looks for a
# place just then may find one held by the asking, and waits for it that long.
# A run given its processors by HANI_CARGO_JOBS is to have those.
#
#   lane_is_lone COMMON PLACES
lane_is_lone() {
    local place
    [ -z "${HANI_CARGO_JOBS:-}" ] || return
    for ((place = 1; place <= $2; place++)); do
        [ "$place" = "$lane_place" ] || flock --nonblock "$1/hani-cargo-place-$place.lock" true || return
    done
}

# Takes a lane, waiting for it if it must, and holds it until `lane_let_go` or
# the end of the process and of all that it started. LANE is `check`, `build`
# for a run with a share of the machine, or `alone` for one that has it to
# itself. COMMON is the repository's own folder (`.git` of the main checkout);
# CHECKOUT and COMMAND are for the log, and CHECKOUT for whose turn it is.
#
#   lane_take COMMON LANE CHECKOUT COMMAND
#
# `check` is one lock. The others take, in this order, each a file:
#
# * `hani-cargo-turn.lock` in the checkout's own git folder: two runs of one
#   checkout share its `target/`, and take turns before either is in the line.
# * `hani-cargo-line.lock`, the line: only the run at its head asks for what
#   follows, and lets go of the line when it has it. So a run that wants the
#   whole machine is not passed by the short ones that come after it, and two
#   of them never hold half each. The kernel wakes those who wait in the order
#   they came (640 of 640 tried on Linux 7.3; flock(2) does not promise it).
# * `hani-cargo.lock`, the house: shared by every run that has a place, and
#   held by one alone for `alone`, which is every place at once, however many
#   the others count. Until issue 627 this file was the one build lock, and a
#   checkout from before still takes it so: such a run waits until no run has
#   a place and then has the machine to itself. It does not stand in the line,
#   so while places are taken one after another it may wait long. Merging
#   `main` into its branch ends that.
# * `hani-cargo-place-N.lock`, a place.
#
# lane_wide is then `yes` if the run need not keep to a share.
#
# There is no count to go wrong: the kernel lets go of each lock when the last
# process that holds it has ended, however it ended.
lane_log=""
lane_times=""
lane_whose=""
lane_place=""
lane_wide=""
lane_held=()
lane_take() {
    local asked got name command line places
    printf -v asked '%(%s)T' -1
    lane_place=""
    lane_wide=""
    if [ "$2" = check ]; then
        lane_lock "$1/hani-cargo-check.lock" "another check, clippy or doc is running here or in a worktree" || return
        lane_held+=("$lane_opened")
    else
        name=$(git -C "$3" rev-parse --absolute-git-dir) || return
        lane_lock "$name/hani-cargo-turn.lock" "another run of this checkout has not ended" || return
        lane_held+=("$lane_opened")
        lane_lock "$1/hani-cargo-line.lock" "other runs are in line for a place" || return
        line=$lane_opened
        if [ "$2" = alone ]; then
            lane_lock "$1/hani-cargo.lock" "this run has the machine to itself, and others have not ended" || return
            lane_place=all
            lane_wide=yes
        else
            lane_lock "$1/hani-cargo.lock" "a run that has the machine to itself has not ended" --shared || return
        fi
        lane_held+=("$lane_opened")
        if [ -z "$lane_place" ]; then
            places=$(machine_places)
            lane_take_place "$1" "$places" || return
            if lane_is_lone "$1" "$places"; then lane_wide=yes; fi
        fi
        exec {line}>&-
    fi
    printf -v got '%(%s)T' -1
    # The worktree's name and not its path, and of the command one plain word:
    # the first argument that is no flag may be a flag's value, and a path.
    name=${3##*/}
    command=$4
    [[ $command =~ ^[a-z][a-z-]*$ ]] || command="?"
    lane_log="$1/hani-cargo.log"
    lane_times="$asked"$'\t'"$got"
    lane_whose="${2/alone/build}"$'\t'"${name//[[:cntrl:]]/?}"$'\t'"$command${lane_place:+$'\t'$lane_place}"
}

# Lets go of what this process took, if it took a lane, and writes its line in
# the log: when it asked for the lane, when it got it and when it let go
# (seconds since 1970), `build` or `check`, the worktree's name, cargo's
# subcommand (`gate` for a whole gate) and, for a build, its place, a number
# or `all`, with tabs between. The log is cut to its last 2,000 lines when it
# passes 256 KiB, some 3,500 lines (arithmetic). A run killed with SIGKILL
# writes no line, and one whose cargo outlives it writes when it ended itself,
# though that cargo still holds the lane.
#
# With `over`, all that the run was for has returned by itself, and the locks
# are taken off, though a process it left behind has them open too (a compiler
# cache's daemon would). Without, as when this process alone is told to end,
# only its own descriptors are closed, and what still runs keeps the lane.
#
#   lane_let_go [over]
lane_let_go() {
    [ -n "$lane_log" ] || return 0
    local let_go kept held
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
    for held in "${lane_held[@]}"; do
        [ "${1:-}" != over ] || flock --unlock "$held" || true
        exec {held}>&-
    done
    lane_held=()
}

if [ "${BASH_SOURCE[0]}" != "$0" ]; then
    return 0
fi

set -euo pipefail

# What builds nothing takes no lane and makes nothing: a cargo with no
# subcommand or with one that only reads or formats the sources, and one asked
# for help or its version straight after its subcommand. Further on, such a
# word may be for the program that is run.
words=("$@")
[[ ${words[0]:-} != +* ]] || words=("${words[@]:1}")
case "${words[0]:-}" in
    "" | help | version | --list | -h | --help | -V | --version | fmt | metadata | tree) exec cargo "$@" ;;
esac
case "${words[1]:-}" in
    -h | --help | -V | --version) exec cargo "$@" ;;
esac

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

# Which lane, and which build folder: see the head of this file.
lane=$(lane_for "$subcommand")

# Refuses a CARGO_TARGET_DIR that is another checkout's: cargo would call that
# one's crates fresh and run its code (see the head of this file). A folder is
# a checkout's if it is in its `target/`, which may be a link to another disk,
# or if `.hani-checkout` in it names it. Where the `target` of one is a link to
# another's, it is the one's whose `target` is no link. That file is linked into
# place whole, so of two that come at once one is written and both read it. A
# folder that cargo has built in and that names nobody may be anyone's.
given_folder() {
    local folder=$1 tree whose="" mark
    folder=$(realpath -m -- "$folder")
    while IFS= read -r -d '' tree; do
        case "$tree" in "worktree "*) tree=$(realpath -m -- "${tree#worktree }") ;; *) continue ;; esac
        case "$folder/" in
            "$(realpath -m -- "$tree/target")/"*)
                if [ -z "$whose" ] || [ ! -L "$tree/target" ]; then whose=$tree; fi
                ;;
        esac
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
elif [ "$lane" = alone ]; then
    lane_wide=yes
fi

# nextest gives each test a process, and so a rayon pool of its own: tests at
# a time and rayon's threads multiply there.
if [ "$subcommand" = nextest ]; then
    export RAYON_NUM_THREADS="${RAYON_NUM_THREADS:-1}"
fi
if [ -n "$lane_wide" ]; then
    threads=$(wide_threads)
else
    threads=$run_jobs
    export RAYON_NUM_THREADS="${RAYON_NUM_THREADS:-$((run_jobs > 1 ? run_jobs - 1 : 1))}"
fi
export CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-$threads}"
export RUST_TEST_THREADS="${RUST_TEST_THREADS:-$threads}"
export NEXTEST_TEST_THREADS="${NEXTEST_TEST_THREADS:-$threads}"

# A build that starts without the dependencies is slow and right, so nothing
# that fails in there stops the run.
if [ -n "$seed" ]; then
    "$(dirname "${BASH_SOURCE[0]}")/seed-target.sh" "$main" "$here" "$CARGO_TARGET_DIR" || true
fi

status=0
cargo "$@" || status=$?
# From 128 it was ended by a signal, and what it had started may still run.
[ "$status" -ge 128 ] || lane_let_go over
exit "$status"
