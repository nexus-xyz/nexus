#!/usr/bin/env python3
"""Whether a change touches a workflow's paths. The checks run only when it says true.

  ci_changed.py BASE   writes run=true or run=false to $GITHUB_OUTPUT (stdout without it)

cli.yml and crates.yml run it as the first step of their one job, and desktop.yml in its `changes` job. It is the one
place that decides, so a new rule goes here and every workflow gets it.

A push (GITHUB_EVENT_NAME=push) runs, since push keeps its `paths:` filter and the workflow started only because a
path matched. With CI_PUSH_DIFFS=true a push diffs BASE (the push's `before`) against HEAD instead, as every other
event does. A push that would run then skips when the merge queue already ran the same checks on the same commit and
the push changes neither the Rust cache key's inputs nor the workflow file (queue_proof.py); BASE is then the push's
`before`. The patterns come from $CI_PATHS, one or more per line, as fnmatch globs: `*` also crosses `/`, so
`apps/desktop/**` matches every file under apps/desktop. $CI_CARGO_CLOSURE names a Cargo package's folder: its folder
and those of the local crates it builds (cargo_closure.py) join the patterns. BASE is fetched when the checkout lacks
it.

The required checks report on every pull request and every merge group, so a workflow cannot use `paths:` on those
events: a check that never starts keeps the pull request waiting. This decides instead, and the skipped steps or jobs
count as passed. When git cannot say what changed, or the closure cannot be read, the checks run. Standard library only.
"""

from __future__ import annotations

import fnmatch
import os
import subprocess
import sys

import queue_proof


def git(*args: str) -> subprocess.CompletedProcess[str]:
    return subprocess.run(["git", *args], capture_output=True, text=True, timeout=120)


def changed_files(base: str) -> list[str] | None:
    if git("cat-file", "-e", f"{base}^{{commit}}").returncode != 0:
        git("fetch", "--no-tags", "--depth=1", "origin", base)
    # -z: git quotes a path with a non-ASCII byte otherwise, and a quoted path matches no pattern.
    diff = git("diff", "--name-only", "--no-renames", "-z", base, "HEAD")
    if diff.returncode != 0:
        print(diff.stderr, file=sys.stderr)
        return None
    return [name for name in diff.stdout.split("\0") if name]


def closure_patterns(package_dir: str) -> list[str] | None:
    """`<folder>/**` for each folder of the package's closure, [] with no package, None when it cannot be read."""
    if not package_dir:
        return []
    try:
        import cargo_closure  # here, so a workflow without a closure never needs tomllib

        folders = cargo_closure.closure(package_dir)
        print(f"the closure of {package_dir}: {' '.join(folders)}")
        return [f"{folder}/**" for folder in folders]
    except Exception as error:  # noqa: BLE001 - any failure runs the checks
        print(f"the closure of {package_dir} cannot be read: {error!r}", file=sys.stderr)
        return None


def decide(event: str, patterns: list[str] | None, files: list[str] | None, push_diffs: bool = False) -> tuple[bool, str]:
    """Whether the checks run, and why. `files` is None when git could not diff the change, `patterns` when the
    closure could not be read. A push runs unless `push_diffs`."""
    if event == "push" and not push_diffs:
        return True, "a push runs the checks"
    if files is None:
        return True, "git could not diff the change, so the checks run"
    if patterns is None:
        return True, "the Cargo closure could not be read, so the checks run"
    hits = [f for f in files if any(fnmatch.fnmatchcase(f, p) for p in patterns)]
    if hits:
        return True, f"{len(hits)} of {len(files)} changed files match: {', '.join(hits[:10])}"
    if not patterns:
        return True, "CI_PATHS is empty, so the checks run"
    return False, f"none of {len(files)} changed files match, so the checks are skipped"


def push_after_queue(files: list[str] | None) -> tuple[bool, str]:
    """A push that would run, unless the merge queue already ran its checks on this commit (queue_proof.py)."""
    repo = os.environ.get("GITHUB_REPOSITORY", "")
    workflow = queue_proof.workflow_path_of(os.environ.get("GITHUB_WORKFLOW_REF", ""), repo)
    token = os.environ.get("CI_QUEUE_TOKEN", "")

    def ran() -> tuple[bool, str]:
        if not token:
            return False, "CI_QUEUE_TOKEN is empty, so the checks run"
        api = queue_proof.github_api(token, os.environ.get("GITHUB_API_URL", "https://api.github.com"))
        entries = queue_proof.parse_proof(os.environ.get("CI_QUEUE_PROOF", ""))
        return queue_proof.queue_ran(api, repo, workflow, os.environ.get("GITHUB_SHA", ""), entries)

    return queue_proof.push_decision(files, workflow, ran)


def main() -> int:
    if len(sys.argv) != 2:
        print(__doc__, file=sys.stderr)
        return 2
    files = changed_files(sys.argv[1])
    closure = closure_patterns(os.environ.get("CI_CARGO_CLOSURE", ""))
    patterns = None if closure is None else os.environ.get("CI_PATHS", "").split() + closure
    push_diffs = os.environ.get("CI_PUSH_DIFFS", "") == "true"
    event = os.environ.get("GITHUB_EVENT_NAME", "")
    run, why = decide(event, patterns, files, push_diffs)
    if event == "push" and run:
        run, why = push_after_queue(files)
    print(f"run={str(run).lower()}: {why}")
    out = os.environ.get("GITHUB_OUTPUT")
    if out:
        with open(out, "a", encoding="utf-8") as f:
            f.write(f"run={str(run).lower()}\n")
    return 0


if __name__ == "__main__":
    sys.exit(main())
