#!/usr/bin/env bash
# SPDX-License-Identifier: AGPL-3.0-only
#
# What was waited for cargo's lanes on this machine and how long they were
# held, by worktree and lane, the longest waiting first, with a line for each
# lane's whole and for each place of the builds. A run waits for whichever
# place is free first, so what a place's line says was waited is by the runs
# that got it. From the log `scripts/cargo-serial.sh` keeps (`lane_let_go`
# there says what a line holds, and which runs write none). A build's line
# with no place is from a script of before there were places (issue 627), whose
# runs had the machine to themselves: `all`. A line that is not whole (a disk
# that was full) is passed over.
#
#   scripts/lock-log.sh

set -euo pipefail

log="$(git rev-parse --path-format=absolute --git-common-dir)/hani-cargo.log"
if [ ! -s "$log" ]; then
    echo "lock-log: nothing logged yet"
    exit 0
fi
lines=$(awk -F'\t' '(NF == 6 || NF == 7) && $1 $2 $3 ~ /^[0-9]+$/' "$log")
if [ -z "$lines" ]; then
    echo "lock-log: nothing whole in the log"
    exit 0
fi
printf 'from %(%F %H:%M)T to %(%F %H:%M)T\n' \
    "$(head -n 1 <<<"$lines" | cut -f1)" "$(tail -n 1 <<<"$lines" | cut -f3)"
printf '%-24s %-6s %5s %10s %10s %10s %10s\n' WORKTREE LANE RUNS WAITED LONGEST HELD LONGEST
awk -F'\t' '
    function add(key, waited, held) {
        runs[key]++
        wait[key] += waited; if (waited > wait_most[key]) wait_most[key] = waited
        hold[key] += held; if (held > hold_most[key]) hold_most[key] = held
    }
    { add($5 "\t" $4, $2 - $1, $3 - $2); add("(all)\t" $4, $2 - $1, $3 - $2) }
    $4 == "build" { add("(place " (NF == 7 ? $7 : "all") ")\t" $4, $2 - $1, $3 - $2) }
    END {
        for (key in runs)
            printf "%d\t%d\t%s\t%d\t%d\t%d\t%d\t%d\n", key ~ /^\(all\)/ ? 1 : key ~ /^\(place/ ? 2 : 0, wait[key], key,
                runs[key], wait[key], wait_most[key], hold[key], hold_most[key]
    }' <<<"$lines" | sort -t$'\t' -k1,1n -k2,2nr -k3,4 |
    awk -F'\t' '
        function clock(s) { return sprintf("%d:%02d:%02d", s / 3600, s % 3600 / 60, s % 60) }
        { printf "%-24s %-6s %5d %10s %10s %10s %10s\n", $3, $4, $5, clock($6), clock($7), clock($8), clock($9) }'
