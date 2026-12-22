#!/usr/bin/env python3
"""Whether a change touches a workflow's paths. The checks run only when it says true.

  ci_changed.py BASE   writes run=true or run=false to $GITHUB_OUTPUT (stdout without it)

cli.yml and crates.yml run it as the first step of their one job, and desktop.yml in its `changes` job. It is the one
place that decides, so a new rule goes here and every workflow gets it.

A push (GITHUB_EVENT_NAME=push) always runs: push keeps its `paths:` filter, so the workflow started only because a
path matched. Any other event diffs BASE against HEAD. The patterns come from $CI_PATHS, one or more per line, as
fnmatch globs: `*` also crosses `/`, so `apps/desktop/**` matches every file under apps/desktop. BASE is fetched when
the checkout lacks it.

The required checks report on every pull request and every merge group, so a workflow cannot use `paths:` on those
events: a check that never starts keeps the pull request waiting. This decides instead, and the skipped steps or jobs
count as passed. When git cannot say what changed, the checks run. Standard library only.
"""

from __future__ import annotations

import fnmatch
import os
import subprocess
import sys


def git(*args: str) -> subprocess.CompletedProcess[str]:
    return subprocess.run(["git", *args], capture_output=True, text=True, timeout=120)


def changed_files(base: str) -> list[str] | None:
    if git("cat-file", "-e", f"{base}^{{commit}}").returncode != 0:
        git("fetch", "--no-tags", "--depth=1", "origin", base)
    diff = git("diff", "--name-only", "--no-renames", base, "HEAD")
    if diff.returncode != 0:
        print(diff.stderr, file=sys.stderr)
        return None
    return [line for line in diff.stdout.splitlines() if line]


def decide(event: str, patterns: list[str], files: list[str] | None) -> tuple[bool, str]:
    """Whether the checks run, and why. `files` is None when git could not diff the change."""
    if event == "push":
        return True, "a push runs the checks"
    if files is None:
        return True, "git could not diff the change, so the checks run"
    hits = [f for f in files if any(fnmatch.fnmatchcase(f, p) for p in patterns)]
    if hits:
        return True, f"{len(hits)} of {len(files)} changed files match: {', '.join(hits[:10])}"
    if not patterns:
        return True, "CI_PATHS is empty, so the checks run"
    return False, f"none of {len(files)} changed files match, so the checks are skipped"


def main() -> int:
    if len(sys.argv) != 2:
        print(__doc__, file=sys.stderr)
        return 2
    files = changed_files(sys.argv[1])
    run, why = decide(os.environ.get("GITHUB_EVENT_NAME", ""), os.environ.get("CI_PATHS", "").split(), files)
    print(f"run={str(run).lower()}: {why}")
    out = os.environ.get("GITHUB_OUTPUT")
    if out:
        with open(out, "a", encoding="utf-8") as f:
            f.write(f"run={str(run).lower()}\n")
    return 0


if __name__ == "__main__":
    sys.exit(main())
