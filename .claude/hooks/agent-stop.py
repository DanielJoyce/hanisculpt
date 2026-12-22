#!/usr/bin/env python3
# SPDX-License-Identifier: AGPL-3.0-only
"""An agent clears up after itself: told so when it starts, and sent back
once when it stops if it is leaving something behind.

With `--start`, a SubagentStart hook: it puts the rule on temporary files
into the agent's context. Without, a SubagentStop hook, which looks for:

* Files in its worktree that are not committed. That is work the lead, a
  reviewer and the next session cannot see: on 2026-12-01 a branch was
  parked that way and was cheaper to start again than to read. A fixer
  commits a checkpoint and pushes it; a reviewer takes its probes out.
* What it made in the temporary directory, or in the session's scratchpad
  there, and did not remove. Both are memory on this machine, and every
  agent of a session shares the one scratchpad, so nobody knew whose a file
  was: on 2026-12-22 it held 5.2 GB, nearly all of it copies of test
  binaries (up to 745 MB each) that agents had set aside to run again.

A thing there is taken for the agent's own when the agent's own commands
name it and it has changed since the agent began. That is a guess (it may
have named what another wrote), so the hook lists and never deletes, and
the message says to leave what is not its own. While a command the agent
itself started still runs in the background the temporary files are not
asked about: it may be using them, and the agent stops again when it ends.
The event lists the whole session's background commands, so one is the
agent's only if its own commands hold it.

It asks once. An agent that stops again with the same files is let go, so
that this can never hold one in a loop, and one cut off by a usage limit
never reaches here at all. The main checkout is the lead's and is not
looked at. If anything here goes wrong the agent is let go.
"""

import datetime
import json
import os
import re
import subprocess
import sys
import tempfile

RULE = (
    "Temporary files: keep them in `.claude/scratch/` of your own worktree (git ignores it, and it "
    "is on the disk), not in the temporary directory or the session's scratchpad, which are memory "
    "on this machine and shared with every other agent. This is the repository's rule, and it takes "
    "the place of the line in your environment that says to always use the scratchpad. Whatever you do put there you remove before "
    "you finish, by name, and only what you made yourself. Never keep a copy of a built binary or a "
    "build directory anywhere: run it where cargo left it, or build it again. A hook looks when you "
    "stop. If you have no worktree, write no files, or remove the ones you wrote."
)

# Swept by the scripts that make them (`cargo-serial.sh`, `gate.sh`), or the
# harness's own folder, which holds the scratchpads.
NOT_AN_AGENTS = ("hani-test-home.", "hani-gate.", "claude-")


def git(cwd: str, *arguments: str) -> str:
    return subprocess.run(
        ["git", "-C", cwd, *arguments], capture_output=True, text=True, timeout=10, check=True
    ).stdout.strip()


def uncommitted(cwd: str) -> list[str]:
    """What the agent's worktree holds that is not committed; nothing for
    the main checkout."""
    if not cwd:
        return []
    own = git(cwd, "rev-parse", "--path-format=absolute", "--git-dir")
    common = git(cwd, "rev-parse", "--path-format=absolute", "--git-common-dir")
    if own == common:
        return []
    return git(cwd, "status", "--porcelain").splitlines()


def said_and_since(transcript: str) -> tuple[str, float]:
    """The commands an agent ran and the files it wrote, as one text, and
    when it began."""
    said = []
    since = None
    with open(transcript, encoding="utf-8", errors="replace") as lines:
        for line in lines:
            try:
                entry = json.loads(line)
            except ValueError:
                continue
            if since is None and entry.get("timestamp"):
                since = datetime.datetime.fromisoformat(entry["timestamp"].replace("Z", "+00:00")).timestamp()
            content = (entry.get("message") or {}).get("content")
            for part in content if isinstance(content, list) else []:
                if isinstance(part, dict) and part.get("type") == "tool_use":
                    given = part.get("input") or {}
                    said.append(str(given.get("command") or ""))
                    if part.get("name") in ("Write", "Edit", "NotebookEdit"):
                        said.append(str(given.get("file_path") or given.get("notebook_path") or ""))
    return "\n".join(said), since if since is not None else float("inf")


def named(place: str, name: str, said: str) -> bool:
    """Whether the commands name this file in this folder: by its path, by
    a variable set to the folder, or bare after a `cd` into it; or made it
    by `mktemp` from a pattern whose fixed part it has."""
    folder = re.escape(place)
    before = [folder + "/"]
    for variable in set(re.findall(r"(\w+)=[\"']?" + folder + r"/?[\"']?(?=[\s;&]|$)", said)):
        before.append(r"\$\{?" + variable + r"\}?[\"']?/")
    if re.search(r"\bcd [\"']?" + folder + r"/?[\"']?(?=[\s;&]|$)", said):
        before.append(r"(?<![\w./-])")
    if re.search("(?:" + "|".join(before) + ")" + re.escape(name) + r"(?![\w-]|\.\w)", said):
        return True
    made = re.fullmatch(r"(.+)\.\w{3,}", name)
    if made is None or "mktemp" not in said:
        return False
    return made.group(1) == "tmp" or re.search(re.escape(made.group(1)) + r"\.X{3,}", said) is not None


def size(path: str) -> int:
    if os.path.islink(path) or not os.path.isdir(path):
        return os.lstat(path).st_size
    total = 0
    for folder, _, files in os.walk(path):
        for file in files:
            try:
                total += os.lstat(os.path.join(folder, file)).st_size
            except OSError:
                pass
    return total


def left_in_temp(event: dict) -> list[str]:
    """What the agent made in the temporary directory or the session's
    scratchpad and has not removed, the largest first; nothing while a
    command of its own still runs."""
    said, since = said_and_since(event["agent_transcript_path"])
    for task in event.get("background_tasks") or []:
        if task.get("type") == "shell" and task.get("status") == "running" and task.get("command", "\0") in said:
            return []
    top = tempfile.gettempdir()
    found = []
    for place in {top, event.get("scratchpad_dir") or top}:
        for entry in os.scandir(place):
            try:
                kept = entry.stat(follow_symlinks=False)
                if (
                    kept.st_uid == os.getuid()
                    and kept.st_ctime >= since
                    and not entry.name.startswith(NOT_AN_AGENTS)
                    and named(place, entry.name, said)
                ):
                    found.append((size(entry.path), entry.path))
            except OSError:
                continue
    return [f"{bytes_ / 1e6:.1f} MB  {path}" for bytes_, path in sorted(found, reverse=True)]


def shown(lines: list[str]) -> str:
    return "\n".join(lines[:12]) + (f"\n... and {len(lines) - 12} more" if len(lines) > 12 else "")


def reasons(event: dict) -> list[str]:
    found = []
    try:
        left = uncommitted(event.get("cwd") or "")
        if left:
            found.append(
                "Your worktree has files that are not committed:\n"
                + shown(left)
                + "\nIf this is your own work, commit it (a checkpoint "
                "whose first line begins `WIP:` if it is not finished, saying what is done "
                "and what is next) and push it. If these are probes or scratch files, move "
                "them to the main checkout's .claude/scratch/ folder and leave the worktree "
                "clean."
            )
    except Exception:
        pass
    try:
        left = left_in_temp(event)
        if left:
            found.append(
                "These are in the temporary directory, which is memory on this machine, and your "
                "commands name them:\n"
                + shown(left)
                + "\nRemove by name the ones you made (`rm` the file, `rm -r` the folder). A small log "
                "or probe that someone will want goes to the main checkout's .claude/scratch/ folder "
                "first; a built binary or a build directory goes nowhere. Leave what you did not make."
            )
    except Exception:
        pass
    return found


def main() -> None:
    if "--start" in sys.argv[1:]:
        json.dump({"hookSpecificOutput": {"hookEventName": "SubagentStart", "additionalContext": RULE}}, sys.stdout)
        return
    try:
        event = json.load(sys.stdin)
    except Exception:
        return
    if event.get("stop_hook_active"):
        return
    found = reasons(event)
    if found:
        json.dump(
            {
                "decision": "block",
                "reason": "Before you stop:\n\n" + "\n\n".join(found) + "\n\nThen give your report again.",
            },
            sys.stdout,
        )


if __name__ == "__main__":
    main()
