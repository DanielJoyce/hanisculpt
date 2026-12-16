#!/usr/bin/env python3
# SPDX-License-Identifier: AGPL-3.0-only
"""When a file is opened: the design guide of the component it belongs to
is put in front of whoever opened it, once.

Asked for by the maintainer on 2026-12-15, after an audit that found five
writers of the sculpt field and eighteen hand-written settings readers:
"cook up some best practices / design guidelines for each major component
and ensure that gets injected via hooks when agents read a file in the
given directory". A rule in a brief is read once, by one agent, and is
gone at the next brief. A guide beside the code is shown to every reader
of that code, the lead and each agent alike, at the moment it matters.

A PostToolUse hook for Read, Edit, Write and NotebookEdit. It reads the
tool call as JSON on its standard input, works out which checkout the file
is in (the main one or a worktree) and its path inside it, and finds the
guides of `docs/guidelines/` whose `paths` it falls under. Those not yet
shown to this agent in this session are answered as `additionalContext`,
most particular first. What is shown is remembered in a folder under the
runtime directory, a file for each agent of each session.

The guides are those of the checkout the file is in, since a guide's
`paths` are the layout of the tree beside it: on 2026-12-15 modules were
moved into groups, and a worktree cut before that has the old layout and
the old paths together. A worktree cut before there were any guides is
shown the session's own.

A hook's context is capped at 10,000 characters, so a guide is kept under
`LONGEST` and at most `BUDGET` characters are sent at once; a guide that
does not fit is named and shown at the next file opened there.

After a compaction what was shown is gone from the reader's context, so
the PostCompact hook calls this with `--forget` and the session's record
is cleared: each guide is shown once more when next it applies.

Three other ways to call it, for a person or the gate:

    guide-on-read.py --check          every guide is well formed, short
                                      enough, and names files that exist
    guide-on-read.py --which <path>   which guides a path falls under
    guide-on-read.py --forget         (the PostCompact hook)

If anything here goes wrong, nothing is said and the tool call stands: a
broken guide must not stop all work.
"""

import fnmatch
import json
import os
import re
import subprocess
import sys
import tempfile
import time

# The longest a guide may be, and the most sent in answer to one tool call.
LONGEST = 4500
BUDGET = 9400
# A session's record of what was shown is dropped after this long unused.
STALE_SECONDS = 7 * 24 * 3600

TOOLS = {"Read", "Edit", "Write", "NotebookEdit"}


def project_dir() -> str:
    """The checkout this hook was started from: the session's own."""
    given = os.environ.get("CLAUDE_PROJECT_DIR")
    if given:
        return os.path.realpath(given)
    return os.path.realpath(os.path.join(os.path.dirname(__file__), "..", ".."))


def guides_dir(root: str | None = None) -> str:
    """The guides of a checkout if it has any, and the session's if not."""
    if root:
        own = os.path.join(root, "docs", "guidelines")
        if os.path.isdir(own):
            return own
    return os.path.join(project_dir(), "docs", "guidelines")


def checkout_of(path: str) -> str | None:
    """The root of the git checkout a path is in, by walking up to `.git`.

    The path need not exist yet (a Write makes it): the walk starts at the
    nearest folder that does.
    """
    folder = os.path.dirname(path)
    while folder and not os.path.isdir(folder):
        parent = os.path.dirname(folder)
        if parent == folder:
            return None
        folder = parent
    while True:
        if os.path.exists(os.path.join(folder, ".git")):
            return folder
        parent = os.path.dirname(folder)
        if parent == folder:
            return None
        folder = parent


def same_repository(root: str) -> bool:
    """Whether a checkout is this project's: the main one, or a worktree
    whose `.git` file points into the main one's."""
    main = project_dir()
    if root == main:
        return True
    marker = os.path.join(root, ".git")
    if os.path.isfile(marker):
        try:
            with open(marker, encoding="utf-8") as file:
                line = file.read().strip()
        except OSError:
            return False
        if line.startswith("gitdir:"):
            gitdir = os.path.realpath(os.path.join(root, line[len("gitdir:") :].strip()))
            return gitdir.startswith(os.path.join(main, ".git") + os.sep)
    # The session was started in a worktree: the main checkout is one of ours.
    main_marker = os.path.join(main, ".git")
    if os.path.isfile(main_marker) and os.path.isdir(marker):
        try:
            with open(main_marker, encoding="utf-8") as file:
                line = file.read().strip()
        except OSError:
            return False
        if line.startswith("gitdir:"):
            gitdir = os.path.realpath(os.path.join(main, line[len("gitdir:") :].strip()))
            return gitdir.startswith(os.path.join(root, ".git") + os.sep)
    return False


class Guide:
    def __init__(self, name: str, title: str, paths: list[str], body: str):
        self.name = name
        self.title = title
        self.paths = paths
        self.body = body

    def reach(self, relative: str) -> int:
        """How particular this guide is to a path: the length of the
        longest of its patterns the path falls under, or 0 for none."""
        best = 0
        for pattern in self.paths:
            if matches(pattern, relative):
                best = max(best, len(pattern))
        return best


def matches(pattern: str, relative: str) -> bool:
    """A pattern ending in `/` is everything under that folder; any other
    is a file, by name or by glob. `*` crosses folders, and a leading
    `**/` also matches at the root."""
    if pattern.endswith("/"):
        pattern += "*"
    if fnmatch.fnmatchcase(relative, pattern):
        return True
    return pattern.startswith("**/") and fnmatch.fnmatchcase(relative, pattern[3:])


def parse(name: str, text: str) -> Guide:
    """A guide: `---`, a `title:` line and a `paths:` list, `---`, the body.

    Only as much of YAML as that: the standard library has no reader.
    """
    if not text.startswith("---\n"):
        raise ValueError("no front matter")
    head, rule, body = text[4:].partition("\n---\n")
    if not rule:
        raise ValueError("front matter is not closed")
    title = ""
    paths: list[str] = []
    in_paths = False
    for line in head.split("\n"):
        if not line.strip():
            continue
        item = re.fullmatch(r"\s+-\s+(.*)", line)
        if in_paths and item:
            paths.append(item.group(1).strip().strip("\"'"))
            continue
        in_paths = False
        key, colon, value = line.partition(":")
        if not colon:
            raise ValueError(f"not a key: {line!r}")
        if key.strip() == "title":
            title = value.strip()
        elif key.strip() == "paths":
            in_paths = True
        else:
            raise ValueError(f"unknown key: {key.strip()!r}")
    if not title:
        raise ValueError("no title")
    if not paths:
        raise ValueError("no paths")
    return Guide(name, title, paths, body.strip() + "\n")


def guides(root: str | None = None) -> list[Guide]:
    """Every guide that can be read; one that cannot is passed over here
    and reported by `--check`."""
    found = []
    folder = guides_dir(root)
    try:
        names = sorted(os.listdir(folder))
    except OSError:
        return found
    for name in names:
        if not name.endswith(".md") or name == "README.md":
            continue
        try:
            with open(os.path.join(folder, name), encoding="utf-8") as file:
                found.append(parse(name, file.read()))
        except (OSError, ValueError):
            continue
    return found


def applying(relative: str, root: str | None = None) -> list[Guide]:
    """The guides a path falls under, the most particular first."""
    reached = [(guide.reach(relative), guide) for guide in guides(root)]
    reached = [(reach, guide) for reach, guide in reached if reach]
    reached.sort(key=lambda pair: (-pair[0], pair[1].name))
    return [guide for _, guide in reached]


def state_root() -> str:
    base = os.environ.get("XDG_RUNTIME_DIR") or tempfile.gettempdir()
    return os.path.join(base, f"hani-guides-{os.getuid()}")


def safe(text: str) -> str:
    return re.sub(r"[^A-Za-z0-9_.-]", "_", text)[:120] or "none"


def record_path(event: dict) -> str:
    session = safe(str(event.get("session_id") or "no-session"))
    agent = safe(str(event.get("agent_id") or "lead"))
    return os.path.join(state_root(), session, agent)


def sweep() -> None:
    """Drop the records of sessions long finished."""
    root = state_root()
    now = time.time()
    try:
        sessions = os.listdir(root)
    except OSError:
        return
    for session in sessions:
        folder = os.path.join(root, session)
        try:
            if now - os.stat(folder).st_mtime < STALE_SECONDS:
                continue
            for name in os.listdir(folder):
                os.unlink(os.path.join(folder, name))
            os.rmdir(folder)
        except OSError:
            continue


def shown_already(record: str) -> set[str]:
    try:
        with open(record, encoding="utf-8") as file:
            return set(file.read().split())
    except OSError:
        return set()


def remember(record: str, names: list[str]) -> None:
    folder = os.path.dirname(record)
    if not os.path.isdir(folder):
        os.makedirs(folder, mode=0o700, exist_ok=True)
        sweep()
    with open(record, "a", encoding="utf-8") as file:
        for name in names:
            file.write(name + "\n")
    os.utime(folder)


def on_tool(event: dict) -> None:
    if event.get("tool_name") not in TOOLS:
        return
    given = event.get("tool_input") or {}
    path = given.get("file_path") or given.get("notebook_path")
    if not path:
        return
    if not os.path.isabs(path):
        path = os.path.join(event.get("cwd") or os.getcwd(), path)
    path = os.path.realpath(path)
    root = checkout_of(path)
    if root is None or not same_repository(root):
        return
    relative = os.path.relpath(path, root).replace(os.sep, "/")
    if relative.startswith(("target", ".git/", ".claude/worktrees/", ".claude/scratch/")):
        return
    apply = applying(relative, root)
    if not apply:
        return
    record = record_path(event)
    shown = shown_already(record)
    fresh = [guide for guide in apply if guide.name not in shown]
    if not fresh:
        return

    parts = []
    sent = []
    waiting = []
    used = 0
    for guide in fresh:
        block = (
            f"Design guide for {guide.title} (docs/guidelines/{guide.name}), shown once "
            f"because {relative} was opened. It says what is so in this component, what is "
            "already there to use, and which ticket holds what is not yet so.\n\n" + guide.body
        )
        if sent and used + len(block) > BUDGET:
            waiting.append(guide)
            continue
        parts.append(block[:BUDGET])
        sent.append(guide.name)
        used += len(block)
    tail = "The principles that hold in every component are under \"Design principles\" in CLAUDE.md."
    if waiting:
        names = ", ".join(f"docs/guidelines/{guide.name}" for guide in waiting)
        tail += f" Also applying here and shown at the next file opened: {names}."
    parts.append(tail)

    remember(record, sent)
    json.dump(
        {
            "hookSpecificOutput": {
                "hookEventName": event.get("hook_event_name") or "PostToolUse",
                "additionalContext": "\n\n".join(parts),
            }
        },
        sys.stdout,
    )


def forget(event: dict) -> None:
    """After a compaction: nothing has been shown to anyone in this
    session, as far as their context goes."""
    folder = os.path.dirname(record_path(event))
    try:
        for name in os.listdir(folder):
            os.unlink(os.path.join(folder, name))
    except OSError:
        pass


def tracked_files(root: str) -> list[str]:
    listed = subprocess.run(
        ["git", "-C", root, "ls-files", "--cached", "--others", "--exclude-standard"],
        capture_output=True,
        text=True,
        timeout=20,
        check=True,
    ).stdout
    return [line for line in listed.split("\n") if line]


# Where a guide's short names are looked for: `app/coats.rs` is the
# application's, `paint/touch.rs` the engine's, `tests/offscreen.rs` a crate's.
ROOTS = ["", "crates/hani-app/src/", "crates/hani-core/src/", "crates/hani-gpu/src/"]
CRATES = ["crates/hani-app/", "crates/hani-core/", "crates/hani-gpu/", "crates/hani-evdev/"]
A_PATH = re.compile(r"^[A-Za-z0-9_.*-]+(/[A-Za-z0-9_.*-]+)*/?$")
ENDINGS = (".rs", ".md", ".py", ".sh", ".yml", ".json", ".wgsl", ".toml", ".conf", "/")
# Named in a guide and not in the repository: files the application writes
# on the user's machine.
NOT_OURS = (".conf",)


def exists_somewhere(name: str, files: list[str], folders: set[str]) -> bool:
    for root in ROOTS + CRATES:
        whole = root + name
        if "*" in whole:
            if any(fnmatch.fnmatchcase(file, whole) for file in files):
                return True
        elif whole.endswith("/"):
            if whole.rstrip("/") in folders:
                return True
        elif whole in files or whole in folders:
            return True
    return False


def check() -> int:
    root = project_dir()
    folder = guides_dir()
    files = tracked_files(root)
    known = set(files)
    folders = set()
    for file in files:
        parts = file.split("/")
        for depth in range(1, len(parts)):
            folders.add("/".join(parts[:depth]))
    faults = []
    count = 0
    for name in sorted(os.listdir(folder)):
        if not name.endswith(".md") or name == "README.md":
            continue
        count += 1
        with open(os.path.join(folder, name), encoding="utf-8") as file:
            text = file.read()
        try:
            guide = parse(name, text)
        except ValueError as fault:
            faults.append(f"{name}: {fault}")
            continue
        if len(guide.body) > LONGEST:
            faults.append(f"{name}: {len(guide.body)} characters, over the {LONGEST} shown whole")
        if chr(0x2014) in text:
            faults.append(f"{name}: an em-dash")
        for pattern in guide.paths:
            if not any(matches(pattern, file) for file in files):
                faults.append(f"{name}: no file falls under the path {pattern}")
        for quoted in re.findall(r"`([^`\n]+)`", guide.body):
            if not A_PATH.match(quoted) or not quoted.endswith(ENDINGS):
                continue
            if "/" not in quoted.rstrip("/") and not quoted.endswith((".rs", ".md")):
                continue
            if quoted.endswith(NOT_OURS):
                continue
            if not exists_somewhere(quoted, files, folders | known):
                faults.append(f"{name}: names {quoted}, which is not in the repository")
    for fault in faults:
        print(fault)
    print(f"{count} guides, {len(faults)} faults")
    return 1 if faults else 0


def which(path: str) -> int:
    path = os.path.realpath(path)
    root = checkout_of(path) or project_dir()
    relative = os.path.relpath(path, root).replace(os.sep, "/")
    for guide in applying(relative, root):
        print(f"docs/guidelines/{guide.name}  ({guide.title})")
    return 0


def main() -> int:
    arguments = sys.argv[1:]
    if arguments[:1] == ["--check"]:
        return check()
    if arguments[:1] == ["--which"] and len(arguments) == 2:
        return which(arguments[1])
    try:
        event = json.load(sys.stdin)
        if arguments[:1] == ["--forget"]:
            forget(event)
        else:
            on_tool(event)
    except Exception:
        return 0
    return 0


if __name__ == "__main__":
    sys.exit(main())
