#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Fails when a change silently undoes commits that already landed.

A commit made on a stale working tree (files from before a newer dev) puts the old content back:
its diff removes what recent dev commits added and adds back what they removed, and every other
check stays green. This check compares the change (`<base>..<head>`, default the merge base with
origin/dev, else origin/main, up to HEAD) with the non-merge commits of the last
REVERT_GUARD_WINDOW (default 200) commits before the base that touched the same files:

- A hunk of the change is revert-like when nearly all its added lines are lines those commits
  removed from that file (old content put back) and it removes at least one line. A hunk that
  writes new code is never counted.
- In revert-like hunks, a line a commit added that the change removes counts as undone, and so
  does a line the commit removed that the change adds back; a line the change only moves to
  another file does not count.
- A commit is reported when at least REVERT_GUARD_RATIO (default 0.8) of its lines (trimmed,
  without lines of fewer than 3 letters or digits) and at least 3 lines are undone, some of them
  in a file the change keeps: deleting a whole file is deliberate (a divergence entry whose
  divergence was fixed, tools moved elsewhere).

An intended revert names the commit in a commit message of the change, as `git revert` writes
it ("This reverts commit <sha>.") or as a line "Reverts: <sha> [<sha>...]" (a feature removed on
purpose); such a commit is not reported.

Usage: revert-guard.py [<base> [<head>]]. Exit 0 when clean, 1 when commits are undone.
"""

import os
import re
import subprocess
import sys
from collections import Counter, defaultdict

WINDOW = int(os.environ.get("REVERT_GUARD_WINDOW", "200"))
RATIO = float(os.environ.get("REVERT_GUARD_RATIO", "0.8"))
MIN_LINES = 3
WORD = re.compile(r"[A-Za-z0-9]")


def git(*args):
    return subprocess.run(["git", *args], check=True, capture_output=True).stdout.decode("utf-8", "replace")


def significant(line):
    line = line.strip()
    return line if len(WORD.findall(line)) >= 3 else None


def parse(text):
    """Diffs (`-U0 --no-renames`) to {commit: [(path, [(removed, added)] per hunk)]} and the
    deleted files; the commit is the text after a line `@@@` (empty for a single diff)."""
    commits = defaultdict(lambda: defaultdict(list))
    deleted = set()
    commit, path, hunk = "", None, None
    for line in text.split("\n"):
        if line.startswith("@@@"):
            commit, path, hunk = line[3:], None, None
        elif line.startswith("diff --git "):
            path, hunk = None, None
        elif line.startswith("--- ") and hunk is None:
            if line != "--- /dev/null":
                path = line[6:] if line.startswith("--- a/") else line[4:]
        elif line.startswith("+++ ") and hunk is None:
            if line != "+++ /dev/null":
                path = line[6:] if line.startswith("+++ b/") else line[4:]
            elif path is not None:
                deleted.add(path)
        elif line.startswith("@@ ") and path is not None:
            hunk = (Counter(), Counter())
            commits[commit][path].append(hunk)
        elif hunk is not None and line[:1] in "-+":
            text_ = significant(line[1:])
            if text_:
                hunk[0 if line[0] == "-" else 1][text_] += 1
    return commits, deleted


def totals(hunks_by_path):
    removed, added = defaultdict(Counter), defaultdict(Counter)
    for path, hunks in hunks_by_path.items():
        for rem, add in hunks:
            removed[path].update(rem)
            added[path].update(add)
    return removed, added


def main():
    base = sys.argv[1] if len(sys.argv) > 1 else None
    head = sys.argv[2] if len(sys.argv) > 2 else "HEAD"
    if not base:
        for upstream in ("origin/dev", "origin/main"):
            try:
                base = git("merge-base", head, upstream).strip()
                break
            except subprocess.CalledProcessError:
                pass
        else:
            print("revert guard: no merge base with origin/dev or origin/main, nothing to compare")
            return 0
    change, deleted = parse(git("diff", "--no-renames", "--no-ext-diff", "-U0", base, head))
    change = change[""]
    if not change:
        return 0
    messages = git("log", "--format=%B", f"{base}..{head}")
    intended = set(re.findall(r"reverts commit ([0-9a-f]{7,40})", messages, re.I))
    for line in re.findall(r"^Reverts:(.*)$", messages, re.M):
        intended.update(re.findall(r"\b[0-9a-f]{7,40}\b", line))
    # The recent commits before the base that touched a file of the change.
    paths = set(change)
    candidates, current = [], None
    for line in git("log", f"-n{WINDOW}", "--no-merges", "--no-renames", "--format=@@@%H", "--name-only", base).split("\n"):
        if line.startswith("@@@"):
            current = line[3:]
        elif line and current and line in paths:
            candidates.append(current)
            current = None
    if not candidates:
        return 0
    history, _ = parse(git("show", "--no-renames", "--no-ext-diff", "-U0", "--format=@@@%H", *candidates))
    # Lines the recent commits removed, per file: what a stale working tree would put back.
    old = defaultdict(Counter)
    for hunks_by_path in history.values():
        for path, removed in totals(hunks_by_path)[0].items():
            old[path].update(removed)
    # The change's lines in revert-like hunks, and all its lines (for moves).
    rev_removed, rev_added = defaultdict(Counter), defaultdict(Counter)
    for path, hunks in change.items():
        for rem, add in hunks:
            new = sum((add - old[path]).values())
            if rem and new <= max(1, sum(add.values()) // 10):
                rev_removed[path].update(rem)
                rev_added[path].update(add)
    all_removed, all_added = totals(change)
    found = []
    for sha in candidates:
        if any(sha.startswith(i) for i in intended):
            continue
        c_removed, c_added = totals(history[sha])
        total = sum(sum(c.values()) for c in c_removed.values()) + sum(sum(c.values()) for c in c_added.values())
        undone = kept = 0
        for mine, theirs, other_side, moved_to in (
            (c_added, rev_removed, c_removed, all_added),
            (c_removed, rev_added, c_added, all_removed),
        ):
            for path, lines in mine.items():
                for text_, n in lines.items():
                    hit = min(n, theirs[path][text_])
                    if hit:
                        # The same line on the other side of the change in a file the commit did
                        # not touch it in: moved code, not undone.
                        moved = sum(c[text_] for p, c in moved_to.items() if p != path and not other_side[p][text_])
                        undone += max(0, hit - moved)
                        kept += max(0, hit - moved) if path not in deleted else 0
        if kept and undone >= MIN_LINES and undone >= RATIO * total:
            found.append((sha, undone, total))
    if not found:
        return 0
    print(f"!! revert guard: {base[:9]}..{head} undoes commits that already landed (a stale working tree?):")
    for sha, undone, total in found:
        subject = git("log", "-1", "--format=%h %s", sha).strip()
        files = sorted(p for p in totals(history[sha])[1].keys() | totals(history[sha])[0].keys() if p in change)
        print(f"!!   {subject}  ({undone} of its {total} lines undone; {', '.join(files[:4])}{' …' if len(files) > 4 else ''})")
    print("!! Rebase onto origin/dev and redo the change on the current files (git checkout origin/dev -- <file>,")
    print("!! then apply only your own edits). An intended revert names the commits in a commit message")
    print('!! of the branch: "This reverts commit <sha>." (git revert) or a line "Reverts: <sha> <sha>...".')
    return 1


if __name__ == "__main__":
    sys.exit(main())
