#!/usr/bin/env bash
# SPDX-License-Identifier: AGPL-3.0-only
#
# The worktrees of this repository: what each is, and which can go.
#
#   scripts/trees.sh                  a table of every worktree but the main one
#   scripts/trees.sh --brief          one or two lines, and nothing when all is tidy
#   scripts/trees.sh --prune          remove the ones that are finished
#   scripts/trees.sh --remove PATH    remove one, if it is finished
#   scripts/trees.sh --stale-days N   how old unmerged work is before it is called stale (3)
#   scripts/trees.sh --no-fetch       do not ask origin first (for a hook, or with no network)
#
# A worktree is FINISHED when its commit is in origin/main, it has no
# uncommitted or untracked files, and nothing has touched it for an hour (a
# worktree just made for an agent has no commits of its own yet, and would
# otherwise read as merged). --remove leaves the hour out: the caller names
# the tree and knows its work is done.
#
# A worktree is PARKED when its commit is on origin under its own branch but
# not in origin/main: its work is safe, and only its folder would go. It is
# never removed by --prune; --remove takes it.
#
# Nothing here ever removes a worktree with uncommitted files or with
# commits that are not on origin, and nothing touches the main checkout or a
# branch on origin. A local branch is deleted only when its worktree was
# removed and all of it is in origin/main.
#
# 2026-12-05: thirty-one worktrees, each with a build directory of its own,
# had taken 390 GB and the disk to 96 in a hundred before anyone looked.

set -euo pipefail

mode=table
stale_days=3
target=""
fetch=yes
while [ $# -gt 0 ]; do
    case "$1" in
        --brief) mode=brief ;;
        --no-fetch) fetch=no ;;
        --prune) mode=prune ;;
        --remove)
            mode=remove
            target=${2:?--remove wants a path}
            shift
            ;;
        --stale-days)
            stale_days=${2:?--stale-days wants a number}
            shift
            ;;
        -h | --help)
            awk 'NR >= 3 && /^#/ { sub(/^# ?/, ""); print; next } NR >= 3 { exit }' "$0"
            exit 0
            ;;
        *)
            echo "trees: no option '$1'" >&2
            exit 64
            ;;
    esac
    shift
done

common=$(git rev-parse --path-format=absolute --git-common-dir)
main=$(dirname "$common")
if [ "$fetch" = yes ]; then
    git -C "$main" fetch origin --quiet --prune 2>/dev/null || echo "trees: could not fetch origin; working from what is known" >&2
fi
now=$(date +%s)

# path, head and branch of every worktree but the main one, tab separated.
list() {
    git -C "$main" worktree list --porcelain | awk -v main="$main" '
        /^worktree / { path = substr($0, 10); head = ""; branch = "(detached)" }
        /^HEAD /     { head = $2 }
        /^branch /   { branch = $2; sub("refs/heads/", "", branch) }
        /^$/         { if (path != "" && path != main) print path "\t" head "\t" branch; path = "" }
        END          { if (path != "" && path != main) print path "\t" head "\t" branch }'
}

# When a worktree was last touched: the newest of its folder and its own
# HEAD, index and log in the repository.
touched() {
    local path=$1 newest=0 stamp file
    local admin
    admin=$(git -C "$path" rev-parse --path-format=absolute --git-dir 2>/dev/null || true)
    for file in "$path" "$admin/HEAD" "$admin/index" "$admin/logs/HEAD"; do
        [ -e "$file" ] || continue
        stamp=$(stat -c %Y "$file")
        [ "$stamp" -gt "$newest" ] && newest=$stamp
    done
    echo "$newest"
}

# One word for a worktree: finished, fresh, parked, dirty or unpushed.
state_of() {
    local path=$1 head=$2
    if [ -n "$(git -C "$path" status --porcelain 2>/dev/null)" ]; then
        echo dirty
    elif git -C "$main" merge-base --is-ancestor "$head" origin/main 2>/dev/null; then
        if [ $((now - $(touched "$path"))) -lt 3600 ]; then echo fresh; else echo finished; fi
    elif [ -n "$(git -C "$main" branch -r --contains "$head" 2>/dev/null)" ]; then
        echo parked
    else
        echo unpushed
    fi
}

days_since_commit() {
    local stamp
    stamp=$(git -C "$main" log -1 --format=%ct "$1" 2>/dev/null || echo "$now")
    echo $(((now - stamp) / 86400))
}

remove() {
    local path=$1 branch=$2 head=$3
    git -C "$main" worktree unlock "$path" 2>/dev/null || true
    git -C "$main" worktree remove "$path"
    echo "removed $(basename "$path") ($branch)"
    if [ "$branch" != "(detached)" ] && git -C "$main" merge-base --is-ancestor "$head" origin/main 2>/dev/null; then
        # -D, because -d asks that it be merged into the branch checked out
        # here, which need not be main; that it is in origin/main was asked
        # on the line above.
        git -C "$main" branch -D "$branch" >/dev/null 2>&1 && echo "  and its local branch, all of which is in origin/main"
    fi
}

# Build output in the shared directory that no worktree has used for a
# week: the incremental caches and the workspace's own crates, which are
# built once for each worktree's path. What comes from the registry is
# shared by all of them and is left.
sweep_shared_target() {
    local shared
    # The builds' directory, and the one checks and clippy have to themselves.
    for shared in "$main/target-agents" "$main/target-agents-check"; do
        [ -d "$shared" ] || continue
        local before after
        before=$(du -sm "$shared" | cut -f1)
        find "$shared" -type d -path '*/incremental/*' -prune -mtime +7 -exec rm -rf {} + 2>/dev/null || true
        find "$shared" -type f -path '*/deps/*' \( -name '*hani_*' -o -name '*hanisculpt*' \) -mtime +7 -delete 2>/dev/null || true
        after=$(du -sm "$shared" | cut -f1)
        if [ "$before" -ne "$after" ]; then
            echo "swept $(((before - after) / 1024)) GB of build output a week old from $(basename "$shared")"
        fi
    done
}

free_gb() { df -BG --output=avail "$main" | tail -1 | tr -dc '0-9'; }
used_percent() { df --output=pcent "$main" | tail -1 | tr -dc '0-9'; }

case "$mode" in
    table)
        printf '%-9s %-34s %-8s %5s %6s  %s\n' STATE BRANCH HEAD DAYS SIZE WORKTREE
        while IFS=$'\t' read -r path head branch; do
            [ -n "$path" ] || continue
            printf '%-9s %-34s %-8s %5s %6s  %s\n' \
                "$(state_of "$path" "$head")" "$branch" "${head:0:7}" \
                "$(days_since_commit "$head")" "$(du -sh "$path" 2>/dev/null | cut -f1)" "$(basename "$path")"
        done < <(list)
        if [ -d "$main/target-agents" ]; then
            echo "shared build directory: $(du -sh "$main/target-agents" | cut -f1)"
        fi
        if [ -d "$main/target-agents-check" ]; then
            echo "shared check directory: $(du -sh "$main/target-agents-check" | cut -f1)"
        fi
        echo "disk: $(free_gb) GB free, $(used_percent) in a hundred used"
        ;;
    brief)
        finished=0 parked_stale=0 others=0
        while IFS=$'\t' read -r path head branch; do
            [ -n "$path" ] || continue
            case "$(state_of "$path" "$head")" in
                finished) finished=$((finished + 1)) ;;
                parked) if [ "$(days_since_commit "$head")" -ge "$stale_days" ]; then parked_stale=$((parked_stale + 1)); else others=$((others + 1)); fi ;;
                *) others=$((others + 1)) ;;
            esac
        done < <(list)
        if [ "$finished" -gt 0 ]; then
            echo "worktrees: $finished finished and still on disk (scripts/trees.sh --prune removes them)"
        fi
        if [ "$parked_stale" -gt 0 ]; then
            echo "worktrees: $parked_stale with unmerged work untouched for $stale_days days or more (scripts/trees.sh lists them)"
        fi
        if [ "$(used_percent)" -ge 85 ]; then
            echo "disk: $(free_gb) GB free, $(used_percent) in a hundred used"
        fi
        ;;
    prune)
        removed=0
        while IFS=$'\t' read -r path head branch; do
            [ -n "$path" ] || continue
            state=$(state_of "$path" "$head")
            if [ "$state" = finished ]; then
                remove "$path" "$branch" "$head"
                removed=$((removed + 1))
            else
                note=""
                if [ "$state" = parked ] && [ "$(days_since_commit "$head")" -ge "$stale_days" ]; then
                    note=", stale: $(days_since_commit "$head") days since its last commit"
                fi
                echo "kept    $(basename "$path") ($branch): $state$note"
            fi
        done < <(list)
        git -C "$main" worktree prune
        sweep_shared_target
        echo "removed $removed; disk: $(free_gb) GB free, $(used_percent) in a hundred used"
        ;;
    remove)
        target=$(realpath "$target")
        found=""
        while IFS=$'\t' read -r path head branch; do
            [ "$path" = "$target" ] || continue
            found=yes
            state=$(state_of "$path" "$head")
            case "$state" in
                finished | fresh | parked) remove "$path" "$branch" "$head" ;;
                *)
                    echo "trees: $(basename "$path") is $state and stays" >&2
                    exit 1
                    ;;
            esac
        done < <(list)
        if [ -z "$found" ]; then
            echo "trees: $target is not a worktree of this repository" >&2
            exit 1
        fi
        git -C "$main" worktree prune
        ;;
esac
