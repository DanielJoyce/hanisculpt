#!/usr/bin/env bash
# SPDX-License-Identifier: AGPL-3.0-only
#
# The gate before a merge (CLAUDE.md, "The gate before a merge"), in order,
# one step at a time, with the counts at the end.
#
#   scripts/gate.sh                 the whole gate
#   scripts/gate.sh fmt clippy      only the steps named
#   scripts/gate.sh --changed       only the steps that the files which differ
#                                   from main can reach
#   scripts/gate.sh --tests NAME... the same less `release`, and of the tests
#                                   only those whose name holds a NAME, with
#                                   nothing built that has none of them
#
# Steps: dashes guides floats instruments reach cost changelog draft fmt clippy wasm platforms docs core gpu app release
#
# The gate before a merge is CI, green on the commit that is merged. Before a
# pull request and on a further commit it is `--tests`, with the modules
# touched for names, and `--changed` for a change to how things are built or
# to the gate itself (docs/AGENT-WORKFLOW.md says what runs when). Which steps a
# change reaches is answered by `scripts/gate_reach.py`, which run by itself
# prints the answer and runs nothing; what it does not know runs everything.
# The gate says on a line of its own, at its start and its end, which gate
# this was, what it was compared with and what was left out.
#
# Which test binaries have a test of a NAME is answered by
# `scripts/gate_names.py`, which reads the names from the sources (issue 642).
# With `--tests` each NAME must have run a test, in whichever crate it is, or
# the gate fails, and in every gate a step that ran a test which that script did
# not read fails. One wrong answer passes: where a NAME is in a test that the
# script reads and in one that it does not, in a binary left out, the second is
# not run and nothing here says so. CI, which runs every test, fails for a test
# that the script does not read.
#
# `--changed` and `--tests` fail if the files at the end are not those at the
# start, or if one was written or moved between, or a folder of them moved
# (their change times say so), put back or not: some of the steps ran on other
# files. Not seen are a file that was made and taken away again while they ran,
# a folder moved and then written in, and a file that git was told not to look
# at (`assume-unchanged`, `skip-worktree`, `.git/info/exclude`).
#
# From its first step that builds to its end, the gate holds one of the
# machine's places (`lane_take` in scripts/cargo-serial.sh), or with
# HANI_CARGO_ALONE=1 all of them, so its steps do not each queue again.
# Other worktrees build and test beside it in the other places. A test
# step that begins with nothing beside it is not held to a share. The dashes,
# guides, floats, instruments, reach, cost, changelog, draft and fmt steps
# build nothing and take none, so `scripts/gate.sh dashes guides reach fmt` never waits
# behind another worktree's build.
# Each step's output is kept in a folder printed at the start
# (`hani-gate.XXXXXX` in the temporary directory). The folder of a
# checkout's last gate is kept, passed or failed: the next gate of the same
# checkout removes it, and any gate removes those of checkouts that are
# gone, once their gate has ended (`run_folder_make` in cargo-serial.sh
# says how that is known). The whole gate took 7 min 21 s on the maintainer's
# laptop with nothing beside it and the tree built before, and 11 min 20 s
# held to a share all through (2026-12-22, one run each). A step that fails
# does not stop the ones after it: the summary says which failed, and the exit
# status is the number of steps that did.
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
#   gate took its place, in `temporary-seen`. Another worktree's run or any
#   other process may have made them, so this is what was seen during the
#   gate, not what the gate left, and a note only. A gate that takes no place
#   (no step of it builds) does not count it.
#
# Every test runs with HANI_REQUIRE_ADAPTER=1, as on CI
# (`.github/workflows/ci.yml`): a test that needs a graphics adapter and
# finds none fails, saying so, where on a machine without the variable it
# skips (`hani_gpu::testing::no_adapter`, issue 483). Until then the gpu step
# ran with `--nocapture` and failed when a test printed "skipping the ...
# test", which covered the renderer's tests and not the application's. A
# test step (core, gpu, app) also fails when no test of a crate it runs
# passed. And the gpu step fails when no test of `tests/offscreen.rs` passed:
# the library's tests passing say nothing of the render tests, which could be
# gone or all ignored.
#
# The test steps run `cargo nextest run` (.config/nextest.toml), a process
# for each test, as CI does. Which tests a log says ran, and how each ended,
# is read by `scripts/gate_names.py --ran`, the one reader of nextest's lines;
# the counts are its summary line's. The app step runs `hani-evdev` with the
# application, which alone uses it: three tests, and no gate ran them until
# issue 619. `crates_of` below says which crates a step tests, and the reach
# step fails for a crate of the workspace that is in none.
#
# A step that uses cargo fails when cargo does not say that it finished, and
# the gate fails when a step it was to run has no result: that a step gave no
# error says nothing if it did not run (issue 634).
#
# The guides step is `.claude/hooks/guide-on-read.py --check`: each guide
# under docs/guidelines/ is short enough to be shown whole, has paths that
# something falls under, and names only files that are there. It needs no
# cargo and takes well under a second.
#
# The dashes step is `scripts/no-dashes.sh`: no text file of the checkout
# outside `assets/` holds an em-dash or an en-dash, or an HTML entity that
# draws one (issue 530). It needs no cargo either.
#
# The floats step is `scripts/float_ranges_test.py`: no property test draws a
# float from a range that proptest's own sampler fails on (issue 550), and the
# scan that says so sees each way such a range is written.
#
# The instruments step is `scripts/instruments_test.py`: each ignored test and
# each bench is named in a document (issue 465).
#
# The platforms step is `scripts/clippy-platforms.sh`: clippy for Windows and
# for macOS, whose code Linux's own clippy never sees (issue 192). It checks
# types and lints, and links and runs nothing.
#
# The docs step builds the documents of every crate, private items and all, and
# a warning fails it: a link to a thing that was renamed or taken away, most of
# all (issue 545). A comment in a test module is not in them.
# RUSTFLAGS is clippy's, or every dependency would be checked over again.
#
# The reach step is `scripts/gate_reach_test.py`: the rule of `--changed`
# answers a table of cases as it should, and its rows name the files outside
# a crate whose paths are written in the crate's sources (the head of that
# script says which ways of reading a file it does not see). It builds
# nothing. The cost step is the test of `scripts/test_cost.py`, by which CI
# holds the tests' processor time to its caps. The changelog step is the test
# of `scripts/changelog.py`, and its check of the entries in `changelog.d/`
# (issue 720): that a change a user can see has one is for its author to say.
# The draft step is the test of `scripts/draft_release.py`, and that nothing in
# `release.yml` lets a release branch reach the beta (issue 728).

set -uo pipefail

# A test that needs a graphics adapter fails without one: see the head.
export HANI_REQUIRE_ADAPTER=1
# A quiet cargo does not say that it finished, which each step is to: the same.
export CARGO_TERM_QUIET=false

cd "$(git rev-parse --show-toplevel)" || exit 70
serial="$(pwd)/scripts/cargo-serial.sh"
common=$(git rev-parse --path-format=absolute --git-common-dir)

# `gate_reach.py` reads these two lines. The first are the steps that build
# nothing: they take no place, and every gate but one of named steps runs them.
free_steps="dashes guides floats instruments reach cost changelog draft fmt"
build_steps="clippy wasm platforms docs core gpu app release"
all_steps="$free_steps $build_steps"
# The crates whose tests each step runs (`gate_reach_test.py` reads these too).
declare -A crates_of=(
    [core]="hani-core"
    [gpu]="hani-gpu"
    [app]="hani-app hani-evdev"
)
# The packages each step asks nextest for; with --tests, those with a test of
# a name alone, and the options that build only the binaries it is in.
declare -A packages=()
for step in "${!crates_of[@]}"; do
    packages[$step]="-p ${crates_of[$step]// / -p }"
done

# What gate_reach.py says of the tree as it stands: sets reach_steps,
# reach_against, reach_why, reach_at, reach_tree and reach_touched. If it
# cannot say, every step runs.
ask_reach() {
    reach_steps=$all_steps
    reach_against="scripts/gate_reach.py gave no answer"
    reach_why="every step"
    reach_at=$(git rev-parse --short HEAD)
    reach_tree=""
    reach_touched=""
    local said key value
    said=$(python3 scripts/gate_reach.py) || return
    while IFS=$'\t' read -r key value; do
        case "$key" in
            steps) reach_steps=$value ;;
            against) reach_against=$value ;;
            why) reach_why=$value ;;
            at) reach_at=$value ;;
            tree) reach_tree=$value ;;
            touched) reach_touched=$value ;;
        esac
    done <<<"$said"
}
ask_reach
tree_at_start=$reach_tree
touched_at_start=$reach_touched
at_start=$reach_at

chosen=""
wanted=()
case "${1:-}" in
    --changed)
        if [ $# -ne 1 ]; then
            echo "gate: --changed takes nothing after it" >&2
            exit 64
        fi
        chosen=yes
        steps=$reach_steps
        which="--changed, $reach_against: $reach_why"
        ;;
    --tests)
        shift
        wanted=("$@")
        # An empty name is in every test's, and one that begins with a dash
        # is an option to the test binary.
        for name in "${wanted[@]:-}"; do
            case "$name" in
                "" | -*)
                    echo "gate: --tests wants names of tests, or parts of them" >&2
                    exit 64
                    ;;
            esac
        done
        chosen=yes
        # Without an answer, all of what is reached is built.
        if named=$(python3 scripts/gate_names.py "${wanted[@]}"); then
            packages=()
            while IFS=$'\t' read -r crate options; do
                for step in "${!crates_of[@]}"; do
                    case " ${crates_of[$step]} " in
                        *" $crate "*) packages[$step]="${packages[$step]:+${packages[$step]} }-p $crate $options" ;;
                    esac
                done
            done <<<"$named"
        fi
        steps=""
        nameless=""
        binaries=""
        for step in ${reach_steps% release}; do
            case "$step" in
                core | gpu | app)
                    if [ -z "${packages[$step]:-}" ]; then
                        nameless="$nameless $step"
                        continue
                    fi
                    binaries="$binaries ${packages[$step]}"
                    ;;
            esac
            steps="$steps $step"
        done
        unreached=""
        for step in $build_steps; do
            case " $reach_steps release " in
                *" $step "*) ;;
                *) unreached="$unreached $step" ;;
            esac
        done
        which="--tests ${wanted[*]}, CI runs the rest before a merge, $reach_against: of the tests only those named"
        # Each crate with its binaries: that a step ran does not say that each
        # of its crates did.
        binaries=${binaries# -p }
        which="$which${binaries:+, in ${binaries// -p /, }}"
        which="$which; left out release${unreached:+, and what nothing that differs reaches:$unreached}${nameless:+, and what has no test of those names:$nameless}"
        ;;
    "")
        steps=$all_steps
        which="the whole gate"
        ;;
    *)
        steps="$*"
        which="only the steps named: $steps"
        ;;
esac
if [[ $steps != *[![:space:]]* ]]; then
    echo "gate: no step was named (steps: $all_steps)" >&2
    exit 64
fi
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
# head of this file. Sourced, cargo-serial.sh defines the run_folder_* and
# lane_* functions and runs nothing. A folder whose checkout reads as empty is
# left.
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
echo "gate: $reach_at on $(git branch --show-current), output in $logs"
echo "gate: $which"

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

# One place for the rest of the gate, taken before its first step that builds.
placed=""
take_a_place() {
    [ -n "$placed" ] && return
    if ! lane_take "$common" "$(lane_for gate)" "$here" gate; then
        echo "gate: no place to build in could be taken" >&2
        exit 70
    fi
    trap lane_let_go EXIT
    export HANI_CARGO_NO_LOCK=1
    placed=yes
    # Counted from here: what appeared while this gate waited is not its own.
    tests_folders >"$logs/temporary-before"
}

# Tells the next step whether it need keep to a share, which a step with no
# lane of its own cannot see. Asked at each, for other runs come and go while a
# gate goes on (issue 637).
share_or_all() {
    # shellcheck disable=SC2154 # set by lane_take
    [ "$lane_place" != all ] || return 0
    if lane_is_lone "$common" "$(machine_places)"; then
        export HANI_CARGO_ALONE=1
    else
        unset HANI_CARGO_ALONE
    fi
}

summary=()
failed=0
# The steps that have run to their end, and whether a signal ended one, which
# may have left something running.
finished=""
signalled=""

# The passed, failed and skipped counts of nextest's summary lines in a log.
counts() {
    awk '{ gsub(/\033\[[0-9;]*m/, "") }
         /^ *Summary \[.* tests? run:/ {
            runs += 1
            if (match($0, /[0-9]+ passed/)) passed += substr($0, RSTART, RLENGTH) + 0
            if (match($0, /[0-9]+ failed/)) failed += substr($0, RSTART, RLENGTH) + 0
            if (match($0, /[0-9]+ timed out/)) failed += substr($0, RSTART, RLENGTH) + 0
            if (match($0, /[0-9]+ skipped/)) skipped += substr($0, RSTART, RLENGTH) + 0
         }
         END { if (runs) printf "%d passed, %d failed, %d skipped in %d runs", passed, failed, skipped, runs }' "$1"
}

# Each test the logs say ran: how it ended, its binary and its name, with
# tabs between. `scripts/gate_names.py` reads the lines; see the head.
ran_in() {
    python3 scripts/gate_names.py --ran "$@"
}

# Whether a log says a test passed of a binary, or of any of a crate.
passed_in() {
    ran_in "$1" | of=$2 awk -F'\t' '$1 == "PASS" && ($2 == ENVIRON["of"] || index($2, ENVIRON["of"] "::") == 1) { ran = 1 }
        END { exit !ran }'
}

# How many tests whose name holds NAME ran, in the logs of the test steps.
ran_by_name() {
    local found=()
    for log in "$logs"/{core,gpu,app}.log; do
        [ -e "$log" ] && found+=("$log")
    done
    [ ${#found[@]} -gt 0 ] || { echo 0; return; }
    ran_in "${found[@]}" | name=$1 awk -F'\t' 'index($3, ENVIRON["name"]) { ran += 1 } END { print ran + 0 }'
}

run() {
    local step=$1
    shift
    local log="$logs/$step.log"
    local started=$SECONDS
    echo "gate: $step"
    local status=0
    "$@" >"$log" 2>&1 || status=$?
    [ "$status" -lt 128 ] || signalled=yes
    local note=""
    if [ "$step" = gpu ] && [ ${#wanted[@]} -eq 0 ] && [ "$status" -eq 0 ] && ! passed_in "$log" hani-gpu::offscreen; then
        status=1
        note="$note (no test of tests/offscreen.rs passed)"
    fi
    case " $build_steps " in
        *" $step "*)
            if [ "$status" -eq 0 ] && ! grep -q '  Finished' "$log"; then
                status=1
                note="$note (cargo did not finish)"
            fi
            ;;
    esac
    case "$step" in
        core | gpu | app)
            local crate
            for crate in ${crates_of[$step]}; do
                if [ ${#wanted[@]} -eq 0 ] && [ "$status" -eq 0 ] && ! passed_in "$log" "$crate"; then
                    status=1
                    note="$note (no test of $crate passed)"
                fi
            done
            local unread
            unread=$(python3 scripts/gate_names.py --unread "$log" | paste -sd' ') || unread="its log"
            if [ -n "$unread" ]; then
                status=1
                note="$note (scripts/gate_names.py did not read $unread)"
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
    finished="$finished $step"
}

# With the flags the page is built with, and not at all without them.
clippy_for_the_browser() {
    local flags
    flags=$(scripts/web-flags.sh) || return
    RUSTFLAGS="-D warnings $flags" "$serial" clippy --workspace --target wasm32-unknown-unknown
}

for step in $steps; do
    case " $free_steps " in
        *" $step "*) ;;
        *) take_a_place; share_or_all ;;
    esac
    # shellcheck disable=SC2086 # the packages and their options are words
    case "$step" in
        dashes) run dashes scripts/no-dashes.sh ;;
        guides) run guides python3 .claude/hooks/guide-on-read.py --check ;;
        floats) run floats python3 scripts/float_ranges_test.py ;;
        instruments) run instruments python3 scripts/instruments_test.py ;;
        reach) run reach python3 scripts/gate_reach_test.py ;;
        cost) run cost python3 scripts/test_cost_test.py ;;
        changelog) run changelog python3 scripts/changelog_test.py ;;
        draft) run draft python3 scripts/draft_release_test.py ;;
        fmt) run fmt cargo fmt --all -- --check ;;
        clippy) RUSTFLAGS="-D warnings" run clippy "$serial" clippy --workspace --all-targets ;;
        wasm) run wasm clippy_for_the_browser ;;
        platforms) RUSTFLAGS="-D warnings" run platforms scripts/clippy-platforms.sh "$serial" ;;
        docs) RUSTFLAGS="-D warnings" RUSTDOCFLAGS="-D warnings" run docs "$serial" doc --workspace --no-deps --document-private-items --keep-going ;;
        core | gpu | app) run "$step" "$serial" nextest run ${packages[$step]} ${wanted[@]+-- "${wanted[@]}"} ;;
        release) RUSTFLAGS="-D warnings" run release "$serial" check --release --workspace --tests ;;
    esac
done

# Every step ran, whatever kept one from it.
for step in $steps; do
    case " $finished " in
        *" $step "*) ;;
        *)
            failed=$((failed + 1))
            summary+=("FAILED  $step  did not run")
            ;;
    esac
done

# Each name given to --tests ran a test, in one crate or another.
for name in ${wanted[@]+"${wanted[@]}"}; do
    ran=$(ran_by_name "$name")
    if [ "$ran" -gt 0 ]; then
        summary+=("ok      tests  $name: $ran ran")
    else
        failed=$((failed + 1))
        summary+=("FAILED  tests  $name: no test of that name ran")
    fi
done

# What was left in the temporary directory: see the head of this file. An
# entry of `temporary-left` is ended by a NUL; a newline in a name is shown
# as `?`.
left=$(tr '\n\0' '?\n' <"$logs/temporary-left")
entries=$(printf '%s' "$left" | grep -c '^' || true)
bytes=$(printf '%s\n' "$left" | awk -F'\t' '{ bytes += $1 } END { print bytes + 0 }')
names=$(printf '%s\n' "$left" | sort -t$'\t' -k1,1nr | cut -f2- | head -10 | paste -sd' ')
if [ -n "$placed" ]; then
    tests_folders | comm -13 "$logs/temporary-before" - >"$logs/temporary-seen"
    seen="; $(wc -l <"$logs/temporary-seen") seen beside them during the gate (a note)"
else
    seen="; nothing counted beside them (no step builds)"
fi
if [ "$entries" -eq 0 ]; then
    summary+=("ok      temporary  nothing left by its tests$seen")
else
    failed=$((failed + 1))
    noun=entries
    [ "$entries" -eq 1 ] && noun=entry
    summary+=("FAILED  temporary  left by its tests: $entries $noun, $(numfmt --to=iec "$bytes"): $names$seen  see $logs/temporary-*")
fi

# Whether the files are those the gate began with, and were all along. No step
# writes to one. A commit made while the gate ran changes none, and the gate
# is then that commit's.
ask_reach
moved=""
if [ -z "$tree_at_start" ] || [ "$reach_tree" != "$tree_at_start" ]; then
    reach_at=$at_start
    moved="the files changed while the gate ran, or git could not say"
elif [ "${reach_touched%% *}" -gt "${touched_at_start%% *}" ]; then
    moved="written or moved while the gate ran, though now as it was: ${reach_touched#* }"
fi
if [ -n "$moved" ] && [ -n "$chosen" ]; then
    failed=$((failed + 1))
    summary+=("FAILED  tree  $moved")
elif [ -n "$moved" ]; then
    summary+=("note    tree  $moved")
fi

echo
echo "gate: $reach_at, load average $(cut -d' ' -f1-3 /proc/loadavg)"
echo "gate: $which"
printf '  %s\n' "${summary[@]}"
if [ "$failed" -eq 0 ]; then
    echo "gate: passed"
else
    echo "gate: $failed step(s) FAILED"
    sed 's/\x1b\[[0-9;]*m//g' "$logs"/*.log | grep -E "^ +(FAIL|SIG[A-Z]+|TIMEOUT|ABORT) \[|panicked at|^error" | sort -u | head -20
fi
[ -n "$signalled" ] || lane_let_go over
exit "$failed"
