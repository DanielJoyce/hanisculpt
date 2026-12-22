#!/usr/bin/env bash
# SPDX-License-Identifier: AGPL-3.0-only
#
# Fills a worktree's new build folder with the dependencies the main checkout
# has built, as copy-on-write clones, so that its first build compiles the
# workspace's own crates and nothing else.
#
#   scripts/seed-target.sh MAIN HERE FOLDER
#
# MAIN is the main checkout, HERE the worktree, FOLDER its build folder.
# `scripts/cargo-serial.sh` calls it before each cargo of a worktree. It acts
# once for a folder: `.hani-seeded` in it says that is settled, one way or the
# other, and from then on this returns at once.
#
# * What is cloned: `.fingerprint`, `build` and `deps` of every profile and
#   target of MAIN's `target/` that FOLDER has not got, and of those only what
#   belongs to a package that has a `source` in HERE's Cargo.lock (a registry, a
#   repository). A package without one is a crate of ours. cargo calls such a
#   crate fresh when no source file is newer than what was built, so MAIN's
#   build of it could pass here for this worktree's. The list is of what may
#   be taken, not of what may not: a crate that MAIN built from a branch and
#   this worktree has never heard of is not taken either.
# * It is taken under cargo's own lock on each of MAIN's profiles, shared, so
#   never from one that a cargo is writing, the maintainer's or an editor's
#   among them, which hold none of our locks. cargo has let go of it by the
#   time it runs a test or the application (seen with cargo 1.98), so the wait
#   is for compiling only.
# * Each profile is made whole in `.hani-seed` and renamed into place. A run
#   that is killed half way leaves that folder and no `.hani-seeded`; the next
#   removes the one and starts again.
# * Without clones (another filesystem than btrfs, XFS and their like, or a
#   worktree on another disk than MAIN) nothing is copied: it would be
#   gigabytes for each worktree, unasked. The worktree builds its dependencies
#   itself, once, and this says so.

set -euo pipefail

main=$1
here=$2
folder=$3

[ -e "$folder/.hani-seeded" ] && exit 0
[ -d "$main/target" ] || exit 0

# The caller's own standard error, kept for where a step's is in a file.
exec 5>&2
say() { echo "seed-target: $*" >&5; }

if [ ! -d "$folder" ]; then
    mkdir -p "$folder"
    # cargo writes this only into a folder it makes itself.
    printf 'Signature: 8a477f597d28d172789f06886806bc55\n# This file is a cache directory tag created by cargo.\n# For information about cache directory tags see https://bford.info/cachedir/\n' \
        >"$folder/CACHEDIR.TAG"
fi

# A clone still running after its script was killed holds this too.
exec 8>"$folder/.hani-seed.lock"
flock 8
[ -e "$folder/.hani-seeded" ] && exit 0
work="$folder/.hani-seed"
rm -rf "$work"
mkdir "$work"

# What of the profile in the current folder came from a dependency, each path
# ended by a NUL. cargo names all that one unit builds after the unit's hash.
dependencies() {
    python3 -I -c '
import os, re, sys, tomllib

ours, others = set(), set()
with open(sys.argv[1], "rb") as lock:
    for package in tomllib.load(lock)["package"]:
        (others if "source" in package else ours).add(package["name"])

def show(folder, name):
    sys.stdout.buffer.write(os.fsencode(os.path.join(folder, name)) + b"\0")

hashes = set()
for unit in os.listdir(".fingerprint"):
    package, _, hash = unit.rpartition("-")
    if package in others - ours:
        hashes.add(hash)
        show(".fingerprint", unit)
        if os.path.isdir(os.path.join("build", unit)):
            show("build", unit)
for name in os.listdir("deps"):
    found = re.search(r"-([0-9a-f]{16})(\.|$)", name)
    if found and found[1] in hashes:
        show("deps", name)
' "$here/Cargo.lock"
}

# In a subshell for each: cargo's locks are let go when it ends.
clone() (
    profile=$1
    cd "$main/target/$profile"
    for lock in .cargo-lock .cargo-build-lock; do
        [ -e "$lock" ] || continue
        exec {held}<"$lock"
        if ! flock --shared --nonblock "$held"; then
            say "a cargo is writing the main checkout's $profile; waiting for it"
            flock --shared "$held"
        fi
    done
    mkdir -p "$work/$profile"
    dependencies >"$work/list"
    xargs -0 -r cp -a --reflink=always --parents -t "$work/$profile" <"$work/list"
)

taken=()
while IFS= read -r -d '' profile; do
    [ -e "$folder/$profile" ] && continue
    # Not `if clone`: bash would then run on after a failure inside it.
    set +e
    (set -e; clone "$profile") 2>"$work/errors"
    status=$?
    set -e
    if [ "$status" -ne 0 ]; then
        say "could not clone the main checkout's dependencies ($(head -n 1 "$work/errors")); the rest are built here"
        break
    fi
    mkdir -p "$(dirname "$folder/$profile")"
    # Refused if a cargo has made the folder meanwhile: then that one is it.
    mv -T "$work/$profile" "$folder/$profile" 2>/dev/null && taken+=("$profile")
done < <(cd "$main/target" && find . -mindepth 2 -maxdepth 3 -type d -name .fingerprint -printf '%P\0' | sed -z 's|/\.fingerprint$||' | sort -z)

if [ "${#taken[@]}" -gt 0 ]; then
    say "took the main checkout's dependencies for ${taken[*]}"
fi
: >"$folder/.hani-seeded"
rm -rf "$work"
