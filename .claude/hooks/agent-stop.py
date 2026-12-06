#!/usr/bin/env python3
# SPDX-License-Identifier: AGPL-3.0-only
"""When an agent stops: if it worked in a worktree and is leaving files
there that are not committed, it is sent back once to deal with them.

A SubagentStop hook. Work left uncommitted in a worktree is work that the
lead, a reviewer and the next session cannot see: on 2026-12-01 a branch
was parked that way and was cheaper to start again than to read. A fixer
commits a checkpoint and pushes it; a reviewer takes its probes out.

It asks once. An agent that stops again with the same files is let go, so
that this can never hold one in a loop, and one cut off by a usage limit
never reaches here at all. The main checkout is the lead's and is not
looked at. If anything here goes wrong the agent is let go.
"""

import json
import subprocess
import sys


def git(cwd: str, *arguments: str) -> str:
    return subprocess.run(
        ["git", "-C", cwd, *arguments], capture_output=True, text=True, timeout=10, check=True
    ).stdout.strip()


def main() -> None:
    try:
        event = json.load(sys.stdin)
        if event.get("stop_hook_active"):
            return
        cwd = event.get("cwd") or ""
        if not cwd:
            return
        own = git(cwd, "rev-parse", "--path-format=absolute", "--git-dir")
        common = git(cwd, "rev-parse", "--path-format=absolute", "--git-common-dir")
        if own == common:
            return
        left = git(cwd, "status", "--porcelain").splitlines()
    except Exception:
        return
    if not left:
        return
    shown = "\n".join(left[:12]) + ("\n..." if len(left) > 12 else "")
    json.dump(
        {
            "decision": "block",
            "reason": (
                "Your worktree has files that are not committed:\n"
                + shown
                + "\nBefore you stop: if this is your own work, commit it (a checkpoint "
                "whose first line begins `WIP:` if it is not finished, saying what is done "
                "and what is next) and push it. If these are probes or scratch files, move "
                "them to the main checkout's .claude/scratch/ folder and leave the worktree "
                "clean. Then give your report again."
            ),
        },
        sys.stdout,
    )


if __name__ == "__main__":
    main()
