#!/usr/bin/env bash
# SPDX-License-Identifier: AGPL-3.0-only
#
# The house writes no em-dash (U+2014) and no en-dash (U+2013): in prose,
# comments, documents, strings a person reads, shaders and scripts alike
# (CLAUDE.md, "House style"; issue 530). This refuses either character in
# every text file of the checkout that git tracks or would track (an
# untracked file that is not ignored counts, so a new file is refused before
# it is added), and prints each line that holds one.
#
#   scripts/no-dashes.sh
#
# The ground is the whole checkout less `assets/`, which is data and not
# prose: the paint index carries the vendors' own names, some with an
# en-dash, and the icons are generated from `icon.rs`, which is read here.
# Where a test or a fixture needs the character as data, it writes the escape
# (`\u{2014}` in Rust) and says why, so nothing here keeps a list of files
# let off. The characters are written below as their bytes for the same
# reason: this file is in the ground too.
#
# The gate's first step (`scripts/gate.sh dashes`) and the first step of CI's
# check job (`.github/workflows/ci.yml`) are this script. It needs no cargo
# and takes well under a second.

set -euo pipefail

cd "$(git rev-parse --show-toplevel)"

em=$(printf '\342\200\224')
en=$(printf '\342\200\223')
ground=(-- . ':(exclude)assets/')

# A check that reads nothing passes by doing nothing: count what it reads.
files=$(git ls-files --cached --others --exclude-standard "${ground[@]}" | wc -l)
if [ "$files" -eq 0 ]; then
    echo "no-dashes: no file to read" >&2
    exit 1
fi

# git grep exits 0 on a match, 1 on none and higher when it failed. The C
# locale makes it compare bytes whatever the caller's locale is.
status=0
LC_ALL=C git grep --line-number -I --untracked --fixed-strings -e "$em" -e "$en" "${ground[@]}" ||
    status=$?
case "$status" in
    0)
        echo "no-dashes: the lines above hold an em-dash or an en-dash. Reword each with a" >&2
        echo "colon, a full stop, \"and\" or brackets, and a range as \"15 to 20\"; where the" >&2
        echo "character is data, write its escape and say why." >&2
        exit 1
        ;;
    1)
        echo "no-dashes: $files files read, none holds an em-dash or an en-dash"
        ;;
    *)
        echo "no-dashes: git grep failed with status $status" >&2
        exit "$status"
        ;;
esac
