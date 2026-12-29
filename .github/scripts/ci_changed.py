#!/usr/bin/env python3
"""Whether a change touches a workflow's paths. The checks run only when it says true.

  ci_changed.py BASE   writes run, draft and tests, each true or false, to $GITHUB_OUTPUT

cli.yml and crates.yml run it as the first step of their one job, and desktop.yml in its `changes` job. It is the one
place that decides, so a new rule goes here and every workflow gets it.

A push (GITHUB_EVENT_NAME=push) runs, since push keeps its `paths:` filter and the workflow started only because a
path matched. With CI_PUSH_DIFFS=true a push diffs BASE (the push's `before`) against HEAD instead, as every other
event does. A push that would run then skips when the merge queue already ran the same checks on the same commit and
the push changes neither the Rust cache key's inputs nor the workflow file (queue_proof.py); BASE is then the push's
`before`. When the push's last commits touch no path, the queue's run on an earlier commit of the push counts. It does
not with CI_CARGO_CLOSURE, since a closure is read from one tree.

The patterns come from $CI_PATHS, one or more per line, as fnmatch globs: `*` also crosses `/`, so `apps/desktop/**`
matches every file under apps/desktop. $CI_CARGO_CLOSURE names a Cargo package's folder: its folder
and those of the local crates it builds (cargo_closure.py) join the patterns. BASE is fetched when the checkout lacks
it.

The required checks report on every pull request and every merge group, so a workflow cannot use `paths:` on those
events: a check that never starts keeps the pull request waiting. This decides instead, and the skipped steps or jobs
count as passed. When git cannot say what changed, or the closure cannot be read, the checks run.

draft=true defers the tests: only lint checks run. It needs a draft pull request without the `full-ci` label, both
in the event and in the API now (CI_DRAFT_TOKEN). The event alone can be out of date: a re-run replays it, and a late
one can replace the run that marking the pull request ready started. An API error runs the tests.

tests=false defers the tests, on a draft or on a later push to a pull request whose tests already passed once
(pr_proof.py). The merge queue then runs them. Standard library only.
"""

from __future__ import annotations

import fnmatch
import json
import os
import subprocess
import sys
from collections.abc import Callable
from typing import Any

import pr_proof
import queue_proof

FULL_CI_LABEL = pr_proof.FULL_CI_LABEL
# The most commits one push from the merge queue carries: the ruleset's max_entries_to_merge.
QUEUE_MAX_COMMITS = 16


def git(*args: str) -> subprocess.CompletedProcess[str]:
    return subprocess.run(["git", *args], capture_output=True, text=True, timeout=120)


def changed_files(base: str, head: str = "HEAD") -> list[str] | None:
    if git("cat-file", "-e", f"{base}^{{commit}}").returncode != 0:
        git("fetch", "--no-tags", "--depth=1", "origin", base)
    # -z: git quotes a path with a non-ASCII byte otherwise, and a quoted path matches no pattern.
    diff = git("diff", "--name-only", "--no-renames", "-z", base, head)
    if diff.returncode != 0:
        print(diff.stderr, file=sys.stderr)
        return None
    return [name for name in diff.stdout.split("\0") if name]


def push_commits(before: str, head: str) -> list[str] | None:
    """The push's commits, newest first, by first parent. None when `before` is not a near ancestor: a force push."""
    def walk() -> list[str]:
        return git("rev-list", "--first-parent", f"--max-count={QUEUE_MAX_COMMITS + 1}", head).stdout.split()

    try:
        commits = walk()
        if before not in commits:  # the checkout is shallow
            git("fetch", "--no-tags", f"--depth={QUEUE_MAX_COMMITS + 1}", "origin", head)
            commits = walk()
    except subprocess.TimeoutExpired:
        return None
    return commits[:commits.index(before)] if before in commits else None


def matching(files: list[str], patterns: list[str]) -> list[str]:
    return [f for f in files if any(fnmatch.fnmatchcase(f, p) for p in patterns)]


def touches(commit: str, patterns: list[str]) -> bool:
    """Whether the commit's own diff matches the patterns. True when git cannot say."""
    try:
        changed = changed_files(f"{commit}^1", commit)
    except (subprocess.TimeoutExpired, UnicodeDecodeError):  # a file name can be any bytes
        return True
    return changed is None or bool(matching(changed, patterns))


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
    hits = matching(files, patterns)
    if hits:
        return True, f"{len(hits)} of {len(files)} changed files match: {', '.join(hits[:10])}"
    if not patterns:
        return True, "CI_PATHS is empty, so the checks run"
    return False, f"none of {len(files)} changed files match, so the checks are skipped"


def push_after_queue(before: str, files: list[str] | None, patterns: list[str] | None) -> tuple[bool, str]:
    """A push that would run, unless the merge queue already ran its checks (queue_proof.py). `patterns` are the
    workflow's paths. None when they can differ between commits: only the run on the pushed commit counts then."""
    repo = os.environ.get("GITHUB_REPOSITORY", "")
    workflow = queue_proof.workflow_path_of(os.environ.get("GITHUB_WORKFLOW_REF", ""), repo)
    token = os.environ.get("CI_QUEUE_TOKEN", "")

    def ran() -> tuple[bool, str]:
        if not token:
            return False, "CI_QUEUE_TOKEN is empty, so the checks run"
        api = queue_proof.github_api(token, os.environ.get("GITHUB_API_URL", "https://api.github.com"))
        entries = queue_proof.parse_proof(os.environ.get("CI_QUEUE_PROOF", ""))
        head = os.environ.get("GITHUB_SHA", "")
        commits = push_commits(before, head) if patterns else [head]
        if commits is None:
            return False, "the push's commits since `before` are unknown, so the checks run"
        return queue_proof.push_ran(lambda sha: queue_proof.queue_ran(api, repo, workflow, sha, entries), commits,
                                    lambda commit: touches(commit, patterns or ["*"]))

    return queue_proof.push_decision(files, workflow, ran)


def defers_tests(pull: Any) -> bool:
    """Whether this pull request, from an event or the API, is a draft without the full-ci label."""
    return pull["draft"] is True and all(label["name"].lower() != FULL_CI_LABEL for label in pull["labels"])


def draft_decision(event: str, payload: Any, live: Callable[[int], Any]) -> tuple[bool, str]:
    """Whether the tests are deferred, and why. `live` reads the pull request from the API."""
    if event != "pull_request":
        return False, "not a pull request, so the tests run"
    try:
        pull = payload["pull_request"]
        if not defers_tests(pull):
            return False, "the pull request is ready or has the full-ci label, so the tests run"
        if not defers_tests(live(pull["number"])):
            return False, "the pull request is now ready or has the full-ci label, so the tests run"
    except Exception as error:  # noqa: BLE001 - any failure runs the tests
        return False, f"the pull request cannot be read ({error!r}), so the tests run"
    return True, "a draft pull request, so the tests are deferred"


def draft_now(event: str) -> tuple[bool, str]:
    token = os.environ.get("CI_DRAFT_TOKEN", "")
    if not token:
        return False, "no CI_DRAFT_TOKEN, which only a draft gets, so the tests run"
    try:
        with open(os.environ["GITHUB_EVENT_PATH"], encoding="utf-8") as f:
            payload = json.load(f)
    except (OSError, KeyError, ValueError) as error:
        return False, f"the event cannot be read ({error!r}), so the tests run"
    api = queue_proof.github_api(token, os.environ.get("GITHUB_API_URL", "https://api.github.com"))
    return draft_decision(event, payload, lambda number: api(f"repos/{os.environ.get('GITHUB_REPOSITORY', '')}/pulls/{number}"))


def tested_now(event: str) -> tuple[bool, str]:
    """Whether a later push leaves the tests to the merge queue (pr_proof.py), and why."""
    token = os.environ.get("CI_TESTED_TOKEN", "")
    if not token:
        return False, "no CI_TESTED_TOKEN, which only a later push gets, so the tests run"
    try:
        with open(os.environ["GITHUB_EVENT_PATH"], encoding="utf-8") as f:
            payload = json.load(f)
    except (OSError, KeyError, ValueError) as error:
        return False, f"the event cannot be read ({error!r}), so the tests run"
    repo = os.environ.get("GITHUB_REPOSITORY", "")
    return pr_proof.decision(
        event, payload, os.environ.get("CI_PR_PROOF", ""), repo,
        queue_proof.workflow_path_of(os.environ.get("GITHUB_WORKFLOW_REF", ""), repo),
        os.environ.get("GITHUB_RUN_ID", ""),
        queue_proof.github_api(token, os.environ.get("GITHUB_API_URL", "https://api.github.com")))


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
        run, why = push_after_queue(sys.argv[1], files, patterns if closure == [] else None)
    print(f"run={str(run).lower()}: {why}")
    draft, draft_why = draft_now(event)
    print(f"draft={str(draft).lower()}: {draft_why}")
    deferred, tests_why = (True, draft_why) if draft else tested_now(event) if run else (False, "no checks run")
    print(f"tests={str(not deferred).lower()}: {tests_why}")
    out = os.environ.get("GITHUB_OUTPUT")
    if out:
        with open(out, "a", encoding="utf-8") as f:
            f.write(f"run={str(run).lower()}\ndraft={str(draft).lower()}\ntests={str(not deferred).lower()}\n")
    return 0


if __name__ == "__main__":
    sys.exit(main())
