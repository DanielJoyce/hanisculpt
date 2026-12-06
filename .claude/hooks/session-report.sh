#!/usr/bin/env bash
# SPDX-License-Identifier: AGPL-3.0-only
#
# At the start of a session: a line or two if finished worktrees are still
# on disk, if unmerged work has gone stale, or if the disk is filling, and
# nothing at all when everything is tidy. What it prints is given to the
# session as context, so it is kept to what the session should act on.
#
# A SessionStart hook. It asks nothing of the network and changes nothing.

cd "${CLAUDE_PROJECT_DIR:-.}" 2>/dev/null || exit 0
[ -x scripts/trees.sh ] || exit 0
report=$(scripts/trees.sh --no-fetch --brief 2>/dev/null) || exit 0
if [ -n "$report" ]; then
    echo "From scripts/trees.sh (the tidy skill deals with it):"
    echo "$report"
fi
exit 0
