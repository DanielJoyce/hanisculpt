#!/usr/bin/env bash
# SPDX-License-Identifier: AGPL-3.0-only
#
# The rules of cargo-serial.sh, seed-target.sh, lock-log.sh, the removal in
# trees.sh, and of gate.sh its place and that no step passes without a run,
# tried on a toy: a repository of two crates and one dependency with a build
# script, and worktrees of it, in `.claude/scratch/` of this checkout. It has
# locks, a log and a CARGO_HOME of its own, needs no network, and takes about
# fifteen seconds.
#
#   scripts/test-cargo-serial.sh
#
# Run by hand after a change to any of the five: the gate does not run it. It
# wants a filesystem with copy-on-write clones, and fails without one.

set -euo pipefail

scripts=$(cd "$(dirname "$0")" && pwd)
scratch="$(dirname "$scripts")/.claude/scratch"
mkdir -p "$scratch"
toy=$(mktemp -d "$scratch/toy.XXXXXX")
# What still runs is ended first: when a rule fails, stand-ins wait for a word
# that will not come. Each has the toy's path in its environment (this process
# has not: what it exports later is not shown there). A second look, for one
# that was just being started.
tidy() {
    local environ left
    for _ in 1 2; do
        mapfile -t left < <(grep -lsF "$toy" /proc/[0-9]*/environ)
        for environ in "${left[@]}"; do
            kill -KILL "$(basename "${environ%/environ}")" 2>/dev/null || true
        done
    done
    rm -rf "$toy"
}
trap tidy EXIT

echo x >"$toy/one"
if ! cp --reflink=always "$toy/one" "$toy/two" 2>/dev/null; then
    echo "test-cargo-serial: no copy-on-write clones in $scratch: the seeding cannot be tried here" >&2
    exit 1
fi

# A caller's own settings are not the toy's.
unset CARGO_TARGET_DIR HANI_CARGO_NO_LOCK HANI_CARGO_ALONE HANI_CARGO_JOBS HANI_RUN_LEFT RUSTFLAGS
unset CARGO_BUILD_JOBS RUST_TEST_THREADS NEXTEST_TEST_THREADS RAYON_NUM_THREADS
export CARGO_HOME="$toy/cargo-home"
export GIT_CONFIG_GLOBAL=/dev/null GIT_AUTHOR_NAME=toy GIT_AUTHOR_EMAIL=toy@localhost
export GIT_COMMITTER_NAME=toy GIT_COMMITTER_EMAIL=toy@localhost

failed=0
rule() { # NAME COMMAND...: the rule holds when the command succeeds
    local name=$1
    shift
    if "$@"; then
        echo "ok      $name"
    else
        echo "FAILED  $name"
        failed=$((failed + 1))
    fi
}
not() { ! "$@"; }

# cargo through the wrapper in worktree $1; standard output in $out, standard
# error in the file $err.
err="$toy/err"
serial() {
    local tree=$1
    shift
    out=$(cd "$tree" && scripts/cargo-serial.sh "$@" 2>"$err") || out="exit $?: $(cat "$err")"
}
compiled() { grep -qE "^ *(Compiling|Checking) $1 " "$err"; }
prints() { [ "$out" = "$1" ]; }

crate() { # FOLDER NAME DEPENDENCIES
    mkdir -p "$1/src"
    printf '[package]\nname = "%s"\nversion = "0.1.0"\nedition = "2024"\n[dependencies]\n%b' "$2" "$3" >"$1/Cargo.toml"
}
speaks() { printf 'pub fn says() -> &%sstatic str { "%s" }\n' "'" "$2" >"$1/src/lib.rs"; }

# The dependency: from a repository, so that Cargo.lock gives it a source.
crate "$toy/dep" some-dep ''
printf 'include!(concat!(env!("OUT_DIR"), "/made.rs"));\n' >"$toy/dep/src/lib.rs"
cat >"$toy/dep/build.rs" <<'EOF'
fn main() {
    let out = std::env::var("OUT_DIR").unwrap();
    std::fs::write(format!("{out}/made.rs"), "pub fn dep() -> u32 { 1 }").unwrap();
}
EOF
git -C "$toy/dep" init -q -b main
git -C "$toy/dep" add .
git -C "$toy/dep" commit -qm dep

# The main checkout, with an origin for trees.sh.
main="$toy/main"
mkdir -p "$main/scripts"
printf '[workspace]\nresolver = "3"\nmembers = ["crates/*"]\n' >"$main/Cargo.toml"
crate "$main/crates/engine" engine "some-dep = { git = \"file://$toy/dep\" }\n"
speaks "$main/crates/engine" main
crate "$main/crates/app" app 'engine = { path = "../engine" }\n'
printf 'fn main() { println!("{}", engine::says()); }\n#[test]\nfn passes() {}\n' >"$main/crates/app/src/main.rs"
cp "$scripts"/{cargo-serial,seed-target,lock-log,trees,gate}.sh "$main/scripts/"
# It has read every test there is, and one of each crate passed.
cat >"$main/scripts/gate_names.py" <<'EOF'
import sys
for crate in ("hani-core", "hani-app", "hani-evdev") if sys.argv[1] == "--ran" else ():
    print("PASS", crate, "passes", sep="\t")
EOF
printf '/target\n' >"$main/.gitignore"
git init -q --bare -b main "$toy/origin"
git -C "$main" init -q -b main
git -C "$main" remote add origin "$toy/origin"
(cd "$main" && cargo generate-lockfile -q)
git -C "$main" add .
git -C "$main" commit -qm toy
git -C "$main" push -q origin main

# What the main checkout's `target/` holds: this checkout's build, and that of
# a crate that was on a branch once and that Cargo.lock no longer names, in one
# profile without the file that says what it was compiled from.
crate "$main/crates/extra" extra ''
speaks "$main/crates/extra" "main's extra"
serial "$main" test
serial "$main" check
serial "$main" build --release
rm "$main"/target/release/deps/extra-*.d
rm -rf "$main/crates/extra"
git -C "$main" checkout -q .
serial "$main" run
rule "the main checkout builds in its own target/" prints main
rule "and is not seeded" not test -e "$main/target/.hani-seeded"

worktree() { # NAME: a worktree whose files are older than any build
    git -C "$main" worktree add -q -b "$1" "$toy/$1" main
    speaks "$toy/$1/crates/engine" "$1"
    find "$toy/$1" -type f -not -path '*/.git' -exec touch -d 2001-01-01 {} +
}

worktree a
serial "$toy/a" run
rule "a seeded worktree runs its own code, though its files are older" prints a
rule "and builds its own crates" compiled engine
rule "and not the dependency" not compiled some-dep
rule "every profile is seeded" test -n "$(find "$toy/a/target/release/deps" -name '*some_dep*' -print -quit)"
rule "nothing of ours was cloned" not test -n "$(find "$toy/a/target" \( -name '*extra*' -o -path '*release*engine*' \) -print -quit)"

worktree b
serial "$toy/b" run
rule "a second worktree runs its own code" prints b
serial "$toy/a" run
rule "the first runs its own again after it" prints a
rule "and compiles nothing" not compiled '.*'

mkdir -p "$toy/a/crates"
crate "$toy/a/crates/extra" extra ''
speaks "$toy/a/crates/extra" "a's extra"
printf 'extra = { path = "../extra" }\n' >>"$toy/a/crates/app/Cargo.toml"
printf 'fn main() { println!("{}", extra::says()); }\n' >"$toy/a/crates/app/src/main.rs"
find "$toy/a/crates" -type f -exec touch -d 2001-01-01 {} +
serial "$toy/a" run
rule "a crate it gains later is not taken from the main checkout's old build" prints "a's extra"

serial "$toy/b" check
rule "a check has a folder of its own" test -d "$toy/b/target/check/debug/deps"
rule "and does not check the dependency again" not compiled some-dep
rule "but does check the worktree's crates" compiled engine
serial "$toy/b" doc --no-deps
rule "the documents go in the checks' folder" test -d "$toy/b/target/check/doc"
rule "and are written from what a check made of the dependency" not compiled some-dep
printf 'broken' >"$toy/b/crates/engine/src/lib.rs"
touch -d 2001-01-01 "$toy/b/crates/engine/src/lib.rs"
worktree c
printf 'broken' >"$toy/c/crates/engine/src/lib.rs"
touch -d 2001-01-01 "$toy/c/crates/engine/src/lib.rs"
serial "$toy/c" check
rule "code that does not compile fails its first check" grep -q 'could not compile' "$err"

worktree given
out=$(cd "$toy/given" && CARGO_TARGET_DIR="$toy/elsewhere" scripts/cargo-serial.sh run 2>"$err")
rule "a CARGO_TARGET_DIR that is given is used" test -d "$toy/elsewhere/debug"
rule "and nothing else is made" not test -e "$toy/given/target"
given() { # TREE FOLDER: runs in the worktree with that CARGO_TARGET_DIR
    out=$(cd "$toy/$1" && CARGO_TARGET_DIR="$2" scripts/cargo-serial.sh run 2>"$err") || out="exit $?"
}
given b "$toy/elsewhere"
rule "a second checkout is refused it" prints "exit 1"
rule "and told whose it is" grep -q "build folder of $toy/given," "$err"
given given "$toy/elsewhere"
rule "and the first goes on using it" prints given
given given "$main/target"
rule "the main checkout's own is refused" prints "exit 1"
given given "$toy/b/target/check"
rule "and another worktree's" prints "exit 1"
given given "$toy/c/target/later"
rule "though nothing is built there yet" prints "exit 1"
given b "$toy/b/target"
rule "but its own is not" prints b
rm "$toy/elsewhere/.hani-checkout"
given given "$toy/elsewhere"
rule "and one that was built in and names nobody" prints "exit 1"
mkdir "$toy/disk"
mv "$toy/b/target" "$toy/disk/target"
ln -s "$toy/disk/target" "$toy/b/target"
given b "$toy/b/target"
rule "nor is its own refused when its target is a link to another disk" prints b
given given "$toy/disk/target"
rule "though another's is, by whichever name" prints "exit 1"
rm "$toy/b/target"
mv "$toy/disk/target" "$toy/b/target"
# The one with the link is listed after the other here, and then before it.
ln -s "$main/target" "$toy/given/target"
given given "$toy/given/target"
rule "nor is another's its own when its target is a link to that" prints "exit 1"
rule "and it is told whose it is" grep -q "build folder of $main," "$err"
given main "$main/target"
rule "while the one it is goes on using it" prints main
rm "$toy/given/target"
mv "$toy/a/target" "$toy/disk/target"
ln -s "$toy/b/target" "$toy/a/target"
given a "$toy/b/target"
rule "whichever of the two git lists first" prints "exit 1"
given b "$toy/b/target"
rule "and there too it is still the other's" prints b
rm "$toy/a/target"
mv "$toy/disk/target" "$toy/a/target"

# A cargo is writing the main checkout's folder, here a lock held as cargo
# holds it. The worktree waits, saying so, and has taken nothing until then.
worktree waits
mkfifo "$toy/said"
exec {writing}<"$main/target/debug/.cargo-build-lock"
flock "$writing"
(cd "$toy/waits" && exec {writing}<&- && exec scripts/cargo-serial.sh run >"$toy/ran" 2>"$toy/said") &
exec {said}<"$toy/said"
heard=""
while IFS= read -r line <&"$said"; do
    case "$line" in *"a cargo is writing the main checkout's debug"*) heard=yes && break ;; esac
done
rule "a seed waits for a cargo that is writing the main checkout's folder" test -n "$heard"
rule "and has taken nothing by then" not test -e "$toy/waits/target/debug"
exec {writing}<&-
cat <&"$said" >"$err"
exec {said}<&-
wait
rule "then it is taken" not compiled some-dep
rule "and the code is the worktree's" test "$(cat "$toy/ran")" = waits

# Stand-ins for cp, first on the PATH.
mkdir "$toy/killed" "$toy/refuses"
cat >"$toy/killed/cp" <<EOF
#!/bin/bash
$(command -v cp) "\$@"
find "\${@: -2:1}" "$toy/cut/target/.hani-seed" -path '*/deps/*' -delete 2>/dev/null
kill -9 0
EOF
# As cp is on a filesystem without clones: it copies, unless told to clone.
cat >"$toy/refuses/cp" <<EOF
#!/bin/bash
case " \$* " in *" --reflink=always "*)
    echo "cp: failed to clone: Operation not supported" >&2
    exit 1 ;;
esac
exec $(command -v cp) "\$@"
EOF
# One that notes a seed under way without a lock of its own.
mkdir "$toy/looks" "$toy/old-python"
cat >"$toy/looks/cp" <<EOF
#!/bin/bash
touch "$toy/looked"
flock --nonblock "$toy/looks-on/target/.hani-seed.lock" touch "$toy/unlocked"
exec $(command -v cp) "\$@"
EOF
cat >"$toy/old-python/python3" <<'EOF'
#!/bin/bash
printf '%s\n' "Traceback (most recent call last):" "SyntaxError: invalid syntax" >&2
exit 1
EOF
chmod +x "$toy"/{killed,refuses,looks}/cp "$toy/old-python/python3"

worktree cut
(cd "$toy/cut" && PATH="$toy/killed:$PATH" setsid --wait scripts/cargo-serial.sh run >/dev/null 2>&1) || true
rule "a run killed in the middle of its seed leaves it aside" test -d "$toy/cut/target/.hani-seed/debug"
rule "and not in place" not test -e "$toy/cut/target/debug"
serial "$toy/cut" run
rule "the next run takes a whole one" not compiled some-dep
rule "and runs the worktree's code" prints cut
rule "and clears the half" not test -e "$toy/cut/target/.hani-seed"

worktree plain
out=$(cd "$toy/plain" && PATH="$toy/refuses:$PATH" scripts/cargo-serial.sh run 2>"$err")
rule "without clones nothing is copied and the dependency is built" compiled some-dep
rule "and that is said" grep -q 'could not clone' "$err"
rule "and the code is right" prints plain
out=$(cd "$toy/plain" && PATH="$toy/refuses:$PATH" scripts/cargo-serial.sh run 2>"$err")
rule "and it is said once" not grep -q 'could not clone' "$err"

worktree looks-on
(cd "$toy/looks-on" && PATH="$toy/looks:$PATH" scripts/cargo-serial.sh run >/dev/null 2>&1)
rule "a seed keeps a second one of the same folder out" test -e "$toy/looked" -a ! -e "$toy/unlocked"

worktree unchosen
out=$(cd "$toy/unchosen" && PATH="$toy/old-python:$PATH" scripts/cargo-serial.sh run 2>"$err")
rule "when the choosing fails, the reason is given" grep -q "seed-target: .*SyntaxError: invalid syntax" "$err"
rule "and the code is right all the same" prints unchosen

worktree tagged
mkdir "$toy/tagged/target"
serial "$toy/tagged" check
rule "a build folder is tagged as a cache, though it was there" test -e "$toy/tagged/target/CACHEDIR.TAG"
rule "and so is the one for checks" test -e "$toy/tagged/target/check/CACHEDIR.TAG"

# As a later cargo might, whose locks have other names.
for lock in "$main"/target/debug/.cargo-{lock,build-lock}; do mv "$lock" "$lock.away"; done
worktree no-locks
serial "$toy/no-locks" run
rule "a profile with none of cargo's locks is not taken" compiled some-dep
rule "and that is said" grep -q "seed-target: nothing says whether a cargo is writing the main checkout's debug" "$err"
rule "and the others are" test -d "$toy/no-locks/target/release/deps"
for lock in "$main"/target/debug/.cargo-{lock,build-lock}; do mv "$lock.away" "$lock"; done

# The places. cargo here is a stand-in that says it has begun and runs until
# it is told to end, and the machine is what the stand-in for getconf says.
# What the runs do and what the wrapper says to them comes in one stream, in
# the order it happened, so that a rule is an order of events and no time is
# read. The 20 s is for an event that never comes: then the rule fails, and
# as all that follows would be out of step, the test ends there.
mkdir "$toy/stands" "$toy/at" "$toy/tmp"
export TMPDIR="$toy/tmp"
mkfifo "$toy/events"
exec {events}<>"$toy/events"
cat >"$toy/stands/cargo" <<EOF
#!/bin/bash
env >"$toy/at/\$RUN.env"
echo \$\$ >"$toy/at/\$RUN.pid"
if [ -n "\${TOY_LEAVES:-}" ]; then read -r -t 120 _ <>"$toy/at/left" & fi
echo "begun \$RUN" >"$toy/events"
read -r -t 120 _ <>"$toy/at/\$RUN"
echo "ended \$RUN" >"$toy/events"
EOF
cat >"$toy/stands/getconf" <<'EOF'
#!/bin/bash
case "$1" in
    _NPROCESSORS_ONLN) echo "${TOY_PROCESSORS-12}" ;;
    _PHYS_PAGES) echo "${TOY_PAGES-$((64 * 1024 * 256))}" ;;
    PAGESIZE) echo 4096 ;;
esac
EOF
# With TOY_LATE a waiter is held back before it asks for its signal.
cat >"$toy/stands/setpriv" <<EOF
#!/bin/bash
if [ -n "\${TOY_LATE:-}" ]; then
    echo "late \$RUN" >"$toy/events"
    read -r -t 120 _ <>"$toy/at/late"
fi
exec $(command -v setpriv) "\$@"
EOF
# With TOY_GOT a waiter for a place says that it has it, and is slow to end.
cat >"$toy/stands/flock" <<EOF
#!/bin/bash
if [ -z "\${TOY_GOT:-}" ] || [ "\$1" = --nonblock ] || [ "\$1" = --unlock ] || [ "\$1" = 7 ]; then exec $(command -v flock) "\$@"; fi
$(command -v setpriv) --pdeathsig KILL $(command -v flock) "\$@"
echo "got \$RUN" >"$toy/events"
read -r -t 120 _ <>"$toy/at/late"
EOF
chmod +x "$toy"/stands/*
mkfifo "$toy/at/late" "$toy/at/left"
for tree in 1 2 3 4 5 6; do
    git -C "$main" worktree add -q --detach "$toy/at-$tree" main
    mkdir -p "$toy/at-$tree/target/check"
    touch "$toy/at-$tree/target/.hani-seeded" "$toy/at-$tree/target/check/.hani-seeded"
done
log="$main/.git/hani-cargo.log"
tab=$'\t'
declare -A runs=()
begin() { # NAME TREE [VARIABLE=VALUE...] -- ARGUMENTS
    local name=$1 tree=$2 variables=() keep
    shift 2
    while [ "$1" != -- ]; do variables+=("$1") && shift; done
    shift
    [ -p "$toy/at/$name" ] || mkfifo "$toy/at/$name"
    (cd "$toy/at-$tree" && exec env RUN="$name" PATH="$toy/stands:$PATH" "${variables[@]}" scripts/cargo-serial.sh "$@") \
        >/dev/null 2> >(while IFS= read -r line; do echo "$name: ${line#cargo-serial: }" >"$toy/events"; done) &
    runs[$name]=$!
    # Held open, so that `end` does not wait for the run to be reading.
    # shellcheck disable=SC2034 # it is the opening that counts
    exec {keep}<>"$toy/at/$name"
}
end() { echo >"$toy/at/$1"; }
let_go() { # NAME...: ended, and their wrappers too, so that their lines are written
    local name
    for name in "$@"; do end "$name"; done
    for name in "$@"; do wait "${runs[$name]}" || true; done
}
killed() { # NAME: SIGKILL to the wrapper alone
    kill -KILL "${runs[$1]}"
    wait "${runs[$1]}" 2>/dev/null || true
}
stopped() { # after a FAILED line
    echo "test-cargo-serial: stopped there"
    kill -KILL "${runs[@]}" 2>/dev/null
    exit 1
}
next() { # RULE PATTERN...: these are the next events, in this order
    local rule=$1 wanted event
    shift
    for wanted in "$@"; do
        IFS= read -r -t 20 -u "$events" event || event="nothing for 20 s"
        # shellcheck disable=SC2053 # a pattern
        if [[ $event != $wanted ]]; then
            printf 'FAILED  %s\n        wanted: %s\n        it was: %s\n' "$rule" "$wanted" "$event"
            stopped
        fi
    done
    echo "ok      $rule"
}
next_in_any_order() { # RULE EVENT...
    local rule=$1 count event got=()
    shift
    for ((count = $#; count > 0; count--)); do
        IFS= read -r -t 20 -u "$events" event || break
        got+=("$event")
    done
    if ! diff <(printf '%s\n' "$@" | sort) <(printf '%s\n' "${got[@]}" | sort); then
        echo "FAILED  $rule"
        stopped
    fi
    echo "ok      $rule"
}
had() { # NAME: what the run was given to keep it to its share
    grep -E '^(CARGO_BUILD_JOBS|NEXTEST_TEST_THREADS|RAYON_NUM_THREADS|RUST_TEST_THREADS)=' "$toy/at/$1.env" | sort | paste -sd' '
}
held() { # how many of the three places are
    local place count=0
    for place in 1 2 3; do
        flock --nonblock "$main/.git/hani-cargo-place-$place.lock" true || count=$((count + 1))
    done
    echo "$count"
}
place_of() { grep "${tab}at-$1${tab}" "$log" | tail -n 1 | cut -f7; } # TREE
full="every place has a run (3), and this one is next; waiting"
behind="other runs are in line for a place; waiting"
alone="this run has the machine to itself, and others have not ended; waiting"

begin one 1 -- test
next "a run begins" "begun one"
begin two 2 -- build
next "a second beside it" "begun two"
begin three 3 -- run
next "and a third: four jobs each, on twelve processors" "begun three"
begin four 4 -- test
next "a fourth waits, and is told why" "four: $full"
begin five 5 -- test
next "and a fifth stands in line behind it" "five: $behind"
begin six 6 -- check
next "a check runs beside a full house" "begun six"
let_go six
next "and ends" "ended six"
let_go two
next_in_any_order "the fourth begins when any of the three has ended, and the fifth is next" \
    "ended two" "begun four" "five: $full"
let_go one
next "and then the fifth" "ended one" "begun five"
let_go four five three
next_in_any_order "and all end" "ended four" "ended five" "ended three"
rule "the log says which place each had" test "$(tail -n 6 "$log" | cut -f7 | sort | paste -sd' ')" = " 1 1 2 2 3"
rule "the fourth the one that came free" test "$(place_of 4)" = "$(place_of 2)"
share="CARGO_BUILD_JOBS=4 NEXTEST_TEST_THREADS=4 RAYON_NUM_THREADS=3 RUST_TEST_THREADS=4"
wide() { echo "CARGO_BUILD_JOBS=$1 NEXTEST_TEST_THREADS=$1 RUST_TEST_THREADS=$1"; } # THREADS
rule "each run is held to its share" test "$(had two)/$(had three)/$(had four)/$(had five)" = "$share/$share/$share/$share"
rule "but the first, which nothing was beside" test "$(had one)" = "$(wide 8)"
rule "and the check is held to it" test "$(had six)" = "$share"

begin one 1 -- test
next "a run begins" "begun one"
begin again 1 -- test
next "a second of the same checkout waits for the first" "again: another run of this checkout has not ended; waiting"
begin two 2 -- test
next "and meanwhile is not in the line" "begun two"
begin three 3 -- test
next "and has no place" "begun three"
let_go one
next "then it begins" "ended one" "begun again"

begin bench 4 -- bench
next "a bench waits for every place" "bench: $alone"
begin timed 5 HANI_CARGO_ALONE=1 -- test
next "another run that wants the machine to itself stands behind it" "timed: $behind"
begin short 6 -- test
next "and so does a short run that came later" "short: $behind"
let_go again
let_go two
let_go three
next_in_any_order "the bench begins when the last has ended, before either" \
    "ended again" "ended two" "ended three" "begun bench" "timed: $alone"
let_go bench
next_in_any_order "then the second, by itself" \
    "ended bench" "begun timed" "short: a run that has the machine to itself has not ended; waiting"
let_go timed
next "and then the short one" "ended timed" "begun short"
let_go short
next "which ends" "ended short"
rule "the log says that they had every place" test "$(tail -n 3 "$log" | cut -f7 | paste -sd' ')" = "all all 1"
rule "a run alone is not held to a share" test "$(had bench)" = "$(wide 8)"

# Killed outright, at each step.
for run in "one 1" "two 2" "three 3"; do
    # shellcheck disable=SC2086 # a name and a number
    begin $run -- test
    next "a run begins" "begun ${run% *}"
done
killed one
begin four 4 -- test
next "a wrapper that is killed keeps its place while its cargo runs" "four: $full"
begin five 5 -- test
next "one more waits" "five: $behind"
begin six 6 -- test
next "and another" "six: $behind"
killed four
next "when the head of the line is killed the next is at its head" "five: $full"
killed six
end one
next "a cargo that ends gives its place back, whatever became of its wrapper" "ended one" "begun five"
begin bench 4 -- bench
next "a bench waits" "bench: $alone"
begin again 6 -- test
next "and one behind it" "again: $behind"
killed bench
next "a bench that is killed while it waits lets the next come up" "again: $full"
let_go two
next "which gets a place" "ended two" "begun again"
begin bench 4 TOY_LATE=yes -- bench
next "a bench is about to wait" "bench: $alone" "late bench"
begin short 1 -- test
next "and one behind it" "short: $behind"
killed bench
end late
next "when it is killed just then, its waiter does not wait on in the line" "short: $full"
let_go three
next "and the next gets a place" "ended three" "begun short"
let_go five again short
next_in_any_order "and all end" "ended five" "ended again" "ended short"

# Two places come free at once, and the run at the head has both.
for run in "one 1" "two 2" "three 3"; do
    # shellcheck disable=SC2086 # a name and a number
    begin $run -- test
    next "a run begins" "begun ${run% *}"
done
begin four 4 TOY_GOT=yes -- test
next "a fourth waits" "four: $full"
let_go one two
next_in_any_order "two places come free, and it has both" "ended one" "ended two" "got four" "got four"
end late
next "it begins" "begun four"
rule "and gave the other back" test "$(held)" -eq 2
let_go three four
next_in_any_order "and both end" "ended three" "ended four"

# A process that a run leaves behind, as a compiler cache's daemon would be.
begin one 1 TOY_LEAVES=yes -- test
next "a run begins that will leave a process" "begun one"
let_go one
next "and ends" "ended one"
rule "it has no place though what it left still runs" test "$(held)" -eq 0
begin bench 1 -- bench
next "nor the turn, nor the house" "begun bench"
let_go bench
next "    which end" "ended bench"
begin one 1 -- test
next "a run begins" "begun one"
kill -TERM "${runs[one]}"
wait "${runs[one]}" 2>/dev/null || true
begin again 1 -- test
next "a wrapper that is told to end keeps its lane while its cargo runs" \
    "again: another run of this checkout has not ended; waiting"
end one
next "    and no longer" "ended one" "begun again"
let_go again
next "    and ends" "ended again"
begin one 1 TOY_LEAVES=yes -- test
next "a run begins that will leave a process" "begun one"
kill -PIPE "$(cat "$toy/at/one.pid")" # the one that bash says nothing of
wait "${runs[one]}" 2>/dev/null || true
rule "when a signal ended its cargo, what is left keeps the place" test "$(held)" -eq 1
begin one 1 -- nextest run
next "and the checkout's turn" "one: another run of this checkout has not ended; waiting"
echo >"$toy/at/left"
echo >"$toy/at/left"
next "until that ends too" "begun one"
let_go one
next "    and ends" "ended one"
rule "nextest, a process for each test, has one rayon thread in each" test "$(had one)" = "CARGO_BUILD_JOBS=8 NEXTEST_TEST_THREADS=8 RAYON_NUM_THREADS=1 RUST_TEST_THREADS=8"

begin one 1 -- test
next "a run begins" "begun one"
own="CARGO_BUILD_JOBS=1 NEXTEST_TEST_THREADS=2 RAYON_NUM_THREADS=5 RUST_TEST_THREADS=3"
# shellcheck disable=SC2086 # four settings
begin two 2 $own -- nextest run
next "and one beside it with settings of its own" "begun two"
let_go one two
next_in_any_order "which end" "ended one" "ended two"
rule "it keeps each of them" test "$(had two)" = "$own"

# A checkout from before there were places takes the house as its one lock.
mkfifo "$toy/at/older"
RUN=older flock "$main/.git/hani-cargo.lock" "$toy/stands/cargo" &
runs[older]=$!
next "a run of an older script begins" "begun older"
begin one 1 -- test
next "while it goes, none of these does" \
    "one: a run that has the machine to itself has not ended; waiting"
let_go older
next "then they do" "ended older" "begun one"
rule "and while one of these goes, none of an older script's does" not flock --nonblock "$main/.git/hani-cargo.lock" true

for asked in "--version" "test --help" "bench -h" "help test" "+toy clippy --version" "fmt --all"; do
    # shellcheck disable=SC2086 # words
    begin nothing 1 -- $asked
    next "a call that builds nothing waits for nothing: $asked" "begun nothing"
    let_go nothing
    next "    and ends" "ended nothing"
done
begin asks 1 -- run it --help
next "but a program that is run and asked for help is a run" "asks: another run of this checkout has not ended; waiting"
let_go one
next "    which begins in its turn" "ended one" "begun asks"
let_go asks
next "    and ends" "ended asks"

begin one 1 TOY_PROCESSORS=2 -- test
next "with fewer processors than a run gets there is a place" "begun one"
begin two 2 TOY_PROCESSORS=2 -- test
next "and one only" "two: every place has a run (1), and this one is next; waiting"
rule "a run alone there has as many threads as processors" test "$(had one)" = "$(wide 2)"
let_go one
next "which the second gets" "ended one" "begun two"
let_go two
next "and ends" "ended two"
for unsaid in TOY_PROCESSORS= TOY_PROCESSORS=undefined TOY_PAGES= TOY_PAGES=undefined; do
    begin one 1 "$unsaid" -- test
    next "a machine that does not say what it has, $unsaid, has a place" "begun one"
    begin two 2 "$unsaid" -- test
    next "    and one only" "two: every place has a run (1), and this one is next; waiting"
    case "$unsaid" in
        TOY_PROCESSORS*) rule "    and a share's threads" test "$(had one)" = "$(wide 4)" ;;
    esac
    let_go one
    next "    which the second gets" "ended one" "begun two"
    let_go two
    next "    and ends" "ended two"
done
begin one 1 HANI_CARGO_JOBS=6 -- test
next "a trial of six jobs" "begun one"
let_go one
next "ends" "ended one"
rule "and was given six" grep -qx CARGO_BUILD_JOBS=6 "$toy/at/one.env"
begin one 1 HANI_CARGO_JOBS=none -- test
next "a number of jobs that is none is refused" "one: HANI_CARGO_JOBS is a number of processors, not 'none'"
rule "with an exit status" not wait "${runs[one]}"

places() { # PROCESSORS GIB JOBS WANTED, were the peak of a run 5 GiB
    # shellcheck source=/dev/null disable=SC2034 # places_for reads it
    [ "$(. "$scripts/cargo-serial.sh" && run_peak=5 && places_for "$1" "$2" "$3")" = "$4" ]
}
rule "places are processors by jobs" places 12 31 4 3
rule "or fewer, where memory gives fewer" places 64 31 4 6
rule "and never none, for want of processors" places 2 31 4 1
rule "or of memory" places 12 3 4 1

# Six worktrees race for two places, eight times each. cargo here notes how
# many run beside it.
mkdir "$toy/races" "$toy/racing"
cat >"$toy/races/cargo" <<EOF
#!/bin/bash
touch "$toy/racing/\$\$"
for _ in 1 2 3 4 5; do most="\$most \$(find "$toy/racing" -type f | wc -l)"; done
printf '%s\n' \$most | sort -n | tail -n 1 >>"$toy/beside"
rm "$toy/racing/\$\$"
EOF
chmod +x "$toy/races/cargo"
racers=()
for tree in 1 2 3 4 5 6; do
    (
        cd "$toy/at-$tree"
        for ((i = 0; i < 8; i++)); do
            TOY_PROCESSORS=8 PATH="$toy/races:$toy/stands:$PATH" scripts/cargo-serial.sh run
        done
    ) >/dev/null 2>&1 &
    racers+=($!)
done
wait "${racers[@]}" || true
rule "of many that race for two places, all run" test "$(wc -l <"$toy/beside")" -eq 48
rule "two at once, and never three" test "$(sort -n "$toy/beside" | tail -n 1)" -eq 2

# The gate. cargo here says what a cargo says that has tested something, but
# with TOY_SILENT, or told to be quiet, not that it finished. With TOY_STEPS it
# says when a test begins, and waits for a word. With TOY_LEAVES a test leaves
# a process, and with TOY_ENDED a signal then ends it.
mkdir "$toy/gates"
cat >"$toy/gates/cargo" <<EOF
#!/bin/bash
echo "\$1 \$CARGO_BUILD_JOBS \$RUST_TEST_THREADS" >>"$toy/gated"
[ -n "\${TOY_SILENT:-}" ] || [ "\${CARGO_TERM_QUIET:-}" = true ] || echo "    Finished in no time"
[ "\$1" = nextest ] || exit 0
if [ -n "\${TOY_STEPS:-}" ]; then echo "begun a test" >"$toy/events" && read -r -t 120 _ <>"$toy/at/gate"; fi
if [ -n "\${TOY_LEAVES:-}" ]; then read -r -t 120 _ <>"$toy/at/left" & fi
[ -z "\${TOY_ENDED:-}" ] || kill -PIPE \$\$
EOF
chmod +x "$toy/gates/cargo"
steps="clippy core release"
gate() { # [VARIABLE=VALUE...]: $steps of it in the first worktree
    : >"$toy/gated"
    # shellcheck disable=SC2086 # words
    (cd "$toy/at-1" && env PATH="$toy/gates:$toy/stands:$PATH" "$@" scripts/gate.sh $steps >"$toy/gate" 2>&1)
}
gated() { paste -sd, "$toy/gated"; }
begin two 2 -- test
next "a run begins" "begun two"
rule "a gate beside it, whose steps pass, has passed" gate
let_go two
next "    which ends" "ended two"
rule "each step ran, with a share" test "$(gated)" = "clippy 4 4,nextest 4 4,check 4 4"
rule "in one place" test "$(tail -n 2 "$log" | head -n 1 | cut -f4-)" = "build${tab}at-1${tab}gate${tab}2"
rule "a gate with nothing beside it passes" gate
rule "its tests are not held to a share" test "$(gated)" = "clippy 4 4,nextest 8 8,check 4 4"
rule "and it has one place" test "$(tail -n 1 "$log" | cut -f4-)" = "build${tab}at-1${tab}gate${tab}1"
rule "a gate with the machine to itself passes" gate HANI_CARGO_ALONE=1
rule "its tests have the settings of a run alone" test "$(gated)" = "clippy 4 4,nextest 8 8,check 4 4"
rule "and it has every place" test "$(tail -n 1 "$log" | cut -f4-)" = "build${tab}at-1${tab}gate${tab}all"
mkfifo "$toy/at/gate"
exec {gate_word}<>"$toy/at/gate"
begin two 2 -- test
next "a run begins" "begun two"
steps="core app core"
gate TOY_STEPS=yes &
runs[gate]=$!
next "and a gate beside it" "begun a test"
let_go two
next "the run ends" "ended two"
end gate
next "and the gate's second step begins" "begun a test"
begin three 3 -- test
next "another run joins it" "begun three"
end gate
next "and its third begins" "begun a test"
end gate
rule "it passes" wait "${runs[gate]}"
let_go three
next "the other ends" "ended three"
exec {gate_word}>&-
steps="clippy core release"
rule "only the step that nothing was beside had no share" test "$(gated)" = "nextest 4 4,nextest 8 8,nextest 4 4"
left_ends() { # what a gate left ends, and its place is free
    echo >"$toy/at/left"
    flock --timeout 20 "$main/.git/hani-cargo-place-1.lock" true
}
rule "a gate that leaves a process passes" gate TOY_LEAVES=yes
rule "and has no place though that still runs" test "$(held)" -eq 0
rule "    which ends" left_ends
rule "one whose cargo a signal ended fails" not gate TOY_LEAVES=yes TOY_ENDED=yes
rule "and what is left keeps the place" test "$(held)" -eq 1
rule "    until it ends" left_ends
rule "a gate told to be quiet passes" gate CARGO_TERM_QUIET=true
printf '#!/bin/bash\n/usr/bin/env -S PATH=/usr/bin:/bin find "$@"\nexit 1\n' >"$toy/gates/find"
chmod +x "$toy/gates/find"
steps="core release"
rule "a gate that cannot look through a temporary folder passes" gate
rule "and asks at its first step too whether it is alone" test "$(gated)" = "nextest 8 8,check 4 4"
rm "$toy/gates/find"
steps="clippy core release"
rule "a gate on a machine that does not say what it has passes" gate TOY_PAGES=
rule "and ran each step" test "$(wc -l <"$toy/gated")" -eq 3
rule "a gate whose cargo does nothing fails" not gate TOY_SILENT=yes
rule "at each step" test "$(grep -c '^  FAILED .*(cargo did not finish)' "$toy/gate")" -eq 3
# An error in arithmetic makes bash drop the whole command it is in: here the
# loop over the steps, and with it what looks at a step's status.
# shellcheck disable=SC2016 # it is the script that is to say so
sed -i 's/^lane_say() {/lane_take() { echo $((1 1)); }\n&/; s/^lane_take() {$/lane_was() {/' "$toy/at-1/scripts/cargo-serial.sh"
rule "a gate that never came to its steps fails" not gate
rule "and says so of each" test "$(grep -c '^  FAILED .* did not run$' "$toy/gate")" -eq 3
git -C "$toy/at-1" checkout -q scripts

# The log of the lanes.
before=$(wc -l <"$log")
serial "$toy/a" check
serial "$toy/a" --config "$toy/cargo-home" run
(cd "$toy/a" && HANI_CARGO_NO_LOCK=1 scripts/cargo-serial.sh run >/dev/null 2>&1)
rule "each run that takes a lane writes one line, and no other does" test "$(($(wc -l <"$log") - before))" -eq 2
rule "of six fields, and a build's place, with no path" not grep -qvE "^([0-9]+${tab}){3}(check${tab}[^/${tab}]+${tab}([a-z-]+|\?)|build${tab}[^/${tab}]+${tab}([a-z-]+|\?)${tab}([0-9]+|all))$" "$log"
# shellcheck disable=SC2016 # the dollars are awk's
rule "asked, got and let go in that order" awk -F'\t' '$1 > $2 || $2 > $3 { bad = 1 } END { exit bad }' "$log"
rule "with the lane and the worktree" grep -qE "${tab}check${tab}a${tab}check$" "$log"
for ((i = 0; i < 6000; i++)); do printf '1\t2\t3\tbuild\tolder-worktree-with-a-name\ttest\n'; done >>"$log"
serial "$toy/b" check
rule "it is cut to its last lines" test "$(wc -l <"$log")" -eq 2000
rule "and the newest is among them" grep -qE "${tab}check${tab}b${tab}check$" "$log"

printf '%s\n' "0${tab}60${tab}100${tab}build${tab}x${tab}test" "100${tab}100${tab}4000${tab}build${tab}x${tab}gate${tab}2" \
    "10${tab}15${tab}20${tab}check${tab}y${tab}clippy" >"$log"
cp "$log" "$toy/whole"
cat >"$toy/expected" <<'EOF'
from 1970-01-01 00:00 to 1970-01-01 00:00
WORKTREE                 LANE    RUNS     WAITED    LONGEST       HELD    LONGEST
x                        build      2    0:01:00    0:01:00    1:05:40    1:05:00
y                        check      1    0:00:05    0:00:05    0:00:05    0:00:05
(all)                    build      2    0:01:00    0:01:00    1:05:40    1:05:00
(all)                    check      1    0:00:05    0:00:05    0:00:05    0:00:05
(place all)              build      1    0:01:00    0:01:00    0:00:40    0:00:40
(place 2)                build      1    0:00:00    0:00:00    1:05:00    1:05:00
EOF
rule "lock-log.sh adds it up" diff "$toy/expected" <(cd "$main" && TZ=UTC scripts/lock-log.sh)

{ printf '%s\n' "5${tab}ld${tab}test"; cat "$toy/whole"; printf %s "17${tab}18"; } >"$log"
rule "and passes over a line cut short, first or last" diff "$toy/expected" <(cd "$main" && TZ=UTC scripts/lock-log.sh)
printf %s "17${tab}18" >"$log"
rule "and says so when there is no other" grep -q 'nothing whole' <(cd "$main" && scripts/lock-log.sh)

# A dependency that Cargo.lock gives a source, but that the main checkout built from
# a path when it was on some branch. The worktree has it from a path too, with
# other code, and files older than the main checkout's build. From here on the
# main checkout's build of it is no dependency's, so this comes last.
patched() { # TREE WORD: a vendored copy in place of the repository's
    crate "$1/vendor/some-dep" some-dep ''
    printf '[workspace]\n' >>"$1/vendor/some-dep/Cargo.toml"
    printf 'fn main() { println!("cargo::rerun-if-changed=build.rs"); }\n' >"$1/vendor/some-dep/build.rs"
    printf 'pub fn dep() -> &%sstatic str { "%s" }\n' "'" "$2" >"$1/vendor/some-dep/src/lib.rs"
    printf '[patch."file://%s"]\nsome-dep = { path = "vendor/some-dep" }\n' "$toy/dep" >>"$1/Cargo.toml"
    printf 'pub fn says() -> String { some_dep::dep().to_string() }\n' >"$1/crates/engine/src/lib.rs"
}
named() { # TREE WORD: a crate of ours with the dependency's name, beside it
    crate "$1/crates/some-dep" some-dep ''
    sed -i 's/0\.1\.0/0.2.0/' "$1/crates/some-dep/Cargo.toml"
    speaks "$1/crates/some-dep" "$2"
    printf 'ours = { path = "../some-dep", package = "some-dep" }\n' >>"$1/crates/app/Cargo.toml"
    printf 'fn main() { println!("{}", ours::says()); }\n' >"$1/crates/app/src/main.rs"
}
built_from_a_path() { # HOW: then a worktree called HOW does the same
    "$1" "$main" "main's $1"
    serial "$main" run
    cp "$main/Cargo.lock" "$toy/lock"
    git -C "$main" checkout -q .
    git -C "$main" clean -qfd
    worktree "$1"
    "$1" "$toy/$1" "$1"
    [ "$1" = patched ] || cp "$toy/lock" "$toy/$1/Cargo.lock"
    find "$toy/$1" -type f -not -path '*/.git' -exec touch -d 2001-01-01 {} +
    serial "$toy/$1" run
}
built_from_a_path named
rule "a crate of ours with a dependency's name is not taken" prints named
rm -rf "$main/target"
serial "$main" run
built_from_a_path patched
rule "nor a dependency that the main checkout built from a path" prints patched
"$main/scripts/seed-target.sh" "$main" "$toy/b" "$toy/bare" 2>"$err"
rule "and nothing of it is, its build script's work among it" not test -n "$(find "$toy/bare" -name '*some[-_]dep*' -print -quit)"
rule "and one line names it, and why, and none of our own" \
    grep -qx "seed-target: left out, and so built here: some-dep (built there from a path)" "$err"
unfinished="$main/target/debug/.fingerprint/half-built-0123456789abcdef"
mkdir "$unfinished"
rm -rf "$toy/bare"
"$main/scripts/seed-target.sh" "$main" "$toy/b" "$toy/bare" 2>"$err"
rmdir "$unfinished"
rule "one that was not finished is named as that" \
    grep -qx "seed-target: left out, and so built here: half-built (not finished there), some-dep (built there from a path)" "$err"

# The folders of runs that were killed (`run_folder_remove`), each with a
# folder in it that nobody may write in, and a stand-in for an `rm` that takes
# no folder. Each has a temporary directory of its own.
dead_run() { # NAME: what a killed run left in $toy/dead/NAME
    mkdir -p "$toy/dead/$1/hani-test-home.abcdef/tmp/shut/in"
    printf '1\t/gone\n' >"$toy/dead/$1/hani-test-home.abcdef/owner"
    chmod 500 "$toy/dead/$1/hani-test-home.abcdef/tmp/shut"
}
mkdir "$toy/no-rm"
cat >"$toy/no-rm/rm" <<EOF
#!/bin/bash
case "\$1" in -rf)
    echo "rm: cannot remove: Permission denied" >&2
    exit 1 ;;
esac
exec $(command -v rm) "\$@"
EOF
chmod +x "$toy/no-rm/rm"
dead_run shut
TMPDIR="$toy/dead/shut" serial "$toy/a" run
[ "$(id -u)" != 0 ] || echo "note    the next rule holds for root whether the folder is opened or not"
rule "a killed run's folder goes, though a test had shut one in it" not test -e "$toy/dead/shut/hani-test-home.abcdef"
dead_run stays
TMPDIR="$toy/dead/stays" PATH="$toy/no-rm:$PATH" serial "$toy/a" run
rule "one that cannot be removed does not stop the run" test "${out#exit }" = "$out"
rule "and is said" grep -q 'cannot be removed' "$err"
TMPDIR="$toy/dead/stays" PATH="$toy/no-rm:$PATH" serial "$toy/a" run
rule "once" not grep -q 'removed' "$err"
rule "and is left" test -d "$toy/dead/stays/hani-test-home.abcdef/tmp"

# trees.sh: the build folder is no untracked file, and goes with the worktree.
git -C "$toy/plain" checkout -q .
(cd "$main" && scripts/trees.sh --remove "$toy/plain" >/dev/null) || true
rule "trees.sh removes a worktree with its build folder" not test -e "$toy/plain"
(cd "$main" && scripts/trees.sh --remove "$toy/a" >/dev/null 2>&1) || true
rule "and not one with work in it" test -d "$toy/a/target"

if [ "$failed" -ne 0 ]; then
    echo "test-cargo-serial: $failed FAILED"
    exit 1
fi
echo "test-cargo-serial: passed"
