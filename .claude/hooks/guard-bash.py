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
  which is what keeps it to a few builds at once on this machine.
* A bare `git stash` or `git stash pop`: the stash is shared by every
  worktree, and a pop takes whatever is on top, whoever put it there.
* `spectacle` taking the whole screen: the screen is the maintainer's.
* A push while the formatting, the dashes or the guides are at fault, which
  takes about three seconds to ask. Of 21 failed runs of CI by 2026-12-23,
  14 were that, the 12 of formatting all commits of work in progress pushed
  with nothing run on them. The files are looked at as they stand before the
  command, so one that writes files and pushes them is not seen through; one
  that runs `cargo fmt` itself is let by.

Put to the person: a forced push, a push to `main`, and deleting a branch
on origin, which CLAUDE.md says still want asking; and merging a pull
request whose checks are not green. On 2026-12-05 pull request 300 was
merged on a red check, because the lead read the exit status of a pipeline
that ended in `tail` and took it for the checks'. The merge is asked of
`gh pr checks` itself now, by this hook, every time.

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


def checks_of(number: str, cwd: str):
    """Whether a pull request's checks are green, and what `gh` said if not.

    `gh pr checks` ends with 0 when every check has passed, 8 while one is
    still running and 1 when one has failed. None when it could not be
    asked (no network, no `gh`): the merge is then not held by this.
    """
    try:
        asked = subprocess.run(
            ["gh", "pr", "checks", *([number] if number else [])],
            capture_output=True,
            text=True,
            timeout=20,
            cwd=cwd or None,
        )
    except Exception:
        return None
    if asked.returncode == 0:
        return (True, "")
    if asked.returncode not in (1, 8):
        return None
    lines = [line.split("\t") for line in asked.stdout.splitlines()]
    not_green = [f"{line[0]}: {line[1]}" for line in lines if len(line) > 1 and line[1] not in ("pass", "skipping")]
    return (False, "; ".join(not_green) or asked.stdout.strip()[:200])


def cheap_faults(folder: str) -> str:
    """What CI's three cheapest steps would refuse in the checkout at
    `folder`, or nothing. One that cannot be run holds nothing up."""

    def run(*words):
        try:
            return subprocess.run(words, capture_output=True, text=True, timeout=10, cwd=top, env=here)
        except Exception:
            return None

    # A hook is told the session's own checkout, and the guides' check would
    # look there and not in the worktree that is pushed.
    here = {name: value for name, value in os.environ.items() if name != "CLAUDE_PROJECT_DIR"}
    top = folder or None
    asked = run("git", "rev-parse", "--show-toplevel")
    if asked is None or asked.returncode != 0:
        return ""
    top = asked.stdout.strip()
    if not os.path.exists(os.path.join(top, "scripts", "gate.sh")):
        return ""
    faults = []
    asked = run("cargo", "fmt", "--all", "--", "--check")
    if asked is not None and asked.returncode != 0 and "Diff in" in asked.stdout:
        where = [line.split("Diff in ")[1].replace(top + "/", "") for line in asked.stdout.splitlines() if "Diff in " in line]
        faults.append("not formatted, run `cargo fmt --all`: " + " ".join(where[:5]))
    for words in (["scripts/no-dashes.sh"], ["python3", ".claude/hooks/guide-on-read.py", "--check"]):
        asked = run(*words)
        if asked is not None and asked.returncode == 1:
            faults.append(" ".join(words) + " says: " + (asked.stdout + asked.stderr).strip()[:400])
    return "\n".join(faults)


def verdict(command: str, cwd: str = ""):
    """("deny" | "ask", reason), or None to let the command through."""
    text = bare(command)

    merge = re.search(r"\bgh\s+pr\s+merge\b([^\n;&|]*)", text)
    if merge:
        numbers = [word for word in merge.group(1).split() if word.isdigit()]
        number = numbers[0] if numbers else ""
        checks = checks_of(number, cwd)
        if checks is not None and not checks[0]:
            return (
                "ask",
                "The checks of pull request "
                + (number or "(this branch's)")
                + " are not green ("
                + checks[1]
                + "). A merge wants the gate passed (CLAUDE.md). If a check failed, "
                "read why (gh run view <id> --log-failed) before anything else; a "
                "failure in a test the pull request does not touch may be run once "
                "more. Say yes here only if the maintainer has said to merge over it.",
            )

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
            "before it as usual). It keeps this machine to a few builds at once, "
            "gives each worktree a build folder of its own, and gives tests state "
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
        # What is on origin already (`origin/main:refs/heads/pages`) has been
        # through CI.
        if refs and all(ref.startswith("origin/") for ref in refs):
            continue
        if re.search(r"\bcargo\s+fmt\b(?![^\n;&|]*--check)", text[: push.start()]):
            continue
        named = re.match(r"git\s+-C\s+(\S+)", push.group(0))
        entered = re.findall(r"(?:^|[;&|\n])\s*cd\s+([^\s;&|]+)", text[: push.start()])
        folder = cwd
        for step in ([entered[-1]] if entered else []) + ([named.group(1)] if named else []):
            folder = os.path.join(folder, os.path.expanduser(step))
        faults = cheap_faults(folder)
        if faults:
            return ("deny", "Nothing was pushed: CI would refuse this in its first minute. Mend it, commit, and push again.\n" + faults)

    return None


def main() -> None:
    try:
        call = json.load(sys.stdin)
        command = call.get("tool_input", {}).get("command", "")
        if not isinstance(command, str) or not command:
            return
        found = verdict(command, call.get("cwd") or "")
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
