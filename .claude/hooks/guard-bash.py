#!/usr/bin/env python3
# SPDX-License-Identifier: AGPL-3.0-only
"""Before a shell command runs: the few rules of this repository that were
broken by habit, held by a hook instead of by a sentence in a brief.

A PreToolUse hook for the Bash tool. It reads the tool call as JSON on its
standard input and answers on its standard output: nothing to let the
command through, or a decision to refuse it ("deny") or to put it to the
person at the keyboard ("ask"), with the reason.

Refused:

* A loop that waits by sleeping or by `pgrep`. `pgrep -f "cargo test"`
  matches the shell running the loop, so such a loop never ends: on
  2026-11-30 over twenty were found, some eleven hours old.
* cargo building or testing other than through `scripts/cargo-serial.sh`,
  which is what keeps it to one build at a time on this machine.
* A bare `git stash` or `git stash pop`: the stash is shared by every
  worktree, and a pop takes whatever is on top, whoever put it there.
* `spectacle` taking the whole screen: the screen is the maintainer's.

Put to the person: a forced push, a push to `main`, and deleting a branch
on origin, which CLAUDE.md says still want asking.

What is looked at is the command with its quoted text and its here
documents taken out, so that a commit message or a ticket that speaks of
`cargo test` is not taken for one. It is a guard against habit, not against
intent: `bash -c "cargo test"` goes through. If anything here goes wrong the
command is let through, since a broken guard must not stop all work.
"""

import json
import os
import re
import subprocess
import sys


def bare(command: str) -> str:
    """The command without here documents, quoted text and comments."""
    lines = command.split("\n")
    kept = []
    ends = []
    for line in lines:
        if ends:
            if line.strip() == ends[0]:
                ends.pop(0)
            continue
        for mark in re.finditer(r"<<-?\s*(['\"]?)([A-Za-z_][A-Za-z0-9_]*)\1", line):
            ends.append(mark.group(2))
        kept.append(line)
    text = "\n".join(kept)
    text = re.sub(r"'[^']*'", "''", text)
    text = re.sub(r'"(?:\\.|[^"\\])*"', '""', text)
    text = re.sub(r"(^|\s)#[^\n]*", r"\1", text)
    return text


def serial_script() -> str:
    """Where the serial cargo is, as a path that works from here."""
    if os.path.exists("scripts/cargo-serial.sh"):
        return "scripts/cargo-serial.sh"
    try:
        common = subprocess.run(
            ["git", "rev-parse", "--path-format=absolute", "--git-common-dir"],
            capture_output=True,
            text=True,
            timeout=5,
            check=True,
        ).stdout.strip()
        return os.path.join(os.path.dirname(common), "scripts", "cargo-serial.sh")
    except Exception:
        return "scripts/cargo-serial.sh"


BUILDS = r"build|b|check|c|clippy|test|t|run|r|bench|doc|d|rustc|nextest|miri|install"


def verdict(command: str):
    """("deny" | "ask", reason), or None to let the command through."""
    text = bare(command)

    for loop in re.finditer(r"\b(?:until|while)\b.*?\bdo\b.*?\bdone\b", text, flags=re.S):
        if re.search(r"\b(?:sleep|pgrep)\b", loop.group(0)):
            return (
                "deny",
                "A loop that waits by sleep or pgrep is not run here: "
                "`pgrep -f` matches the loop's own shell, so it never ends, and such "
                "loops have been found hours old. Run the long command in the "
                "foreground with a long timeout, or with run_in_background and wait "
                "for its notification.",
            )

    if re.search(r"(?<![\w.-])cargo\s+(?:\+\S+\s+)?(?:" + BUILDS + r")\b", text):
        return (
            "deny",
            "Run cargo through "
            + serial_script()
            + " with the same arguments (environment such as RUSTFLAGS goes "
            "before it as usual). It keeps this machine to one build at a time, "
            "gives worktrees one shared build directory, and gives tests state "
            "folders of their own. scripts/gate.sh runs the whole gate. "
            "(cargo fmt, cargo metadata and the like are not held.)",
        )

    if re.search(r"\bgit\s+(?:-C\s+\S+\s+)?stash\s*(?:$|[;&|\n]|pop\b|save\b)", text):
        return (
            "deny",
            "The stash is shared by every worktree: a bare `git stash` or "
            "`git stash pop` can take another session's work. Use a temporary "
            "commit, or `git stash push -u -m <tag>` and `git stash apply <sha>`.",
        )

    if re.search(r"\bspectacle\b[^\n;&|]*(?:\s-[a-zA-Z]*f|\s--fullscreen)\b", text):
        return (
            "deny",
            "The whole screen is not captured: it is the maintainer's. "
            "scripts/shot.sh takes the application's own window.",
        )

    for push in re.finditer(r"\bgit\s+(?:-C\s+\S+\s+)?push\b([^\n;&|]*)", text):
        words = push.group(1).split()
        if any(word in ("-f", "--force", "--delete", "-d") or word.startswith("--force-with-lease") for word in words):
            return ("ask", "A forced push, or deleting a branch on origin, wants the maintainer's word (CLAUDE.md).")
        refs = [word for word in words if not word.startswith("-")][1:]
        for ref in refs:
            destination = ref.split(":")[-1]
            if ref.startswith(":") and len(ref) > 1:
                return ("ask", "Deleting a branch on origin wants the maintainer's word (CLAUDE.md).")
            if destination in ("main", "refs/heads/main"):
                return ("ask", "A push to main itself wants the maintainer's word: work goes in by pull request (CLAUDE.md).")

    return None


def main() -> None:
    try:
        call = json.load(sys.stdin)
        command = call.get("tool_input", {}).get("command", "")
        if not isinstance(command, str) or not command:
            return
        found = verdict(command)
    except Exception:
        return
    if found is None:
        return
    decision, reason = found
    json.dump(
        {
            "hookSpecificOutput": {
                "hookEventName": "PreToolUse",
                "permissionDecision": decision,
                "permissionDecisionReason": reason,
            }
        },
        sys.stdout,
    )


if __name__ == "__main__":
    main()
