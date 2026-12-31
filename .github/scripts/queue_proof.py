"""Whether a push to main can skip checks the merge queue already ran on the same commit. ci_changed.py calls it.

The merge queue tests a commit and then lands that exact commit on main, so the push run repeats the queue's run on
the same SHA. A push skips only with positive proof, and runs on anything else:

- The push changes none of the files the Rust cache key reads (CACHE_KEY_PATHS), nor the workflow's own file. The
  push run is the only run that saves the cache, and Swatinem/rust-cache saves only when its key changes, so a push
  that keeps the key would not have saved anyway.
- Every cache of CI_CACHES (the start of its key, one per word) is there on main. GitHub drops caches when the
  repository passes its limit, and without this check nothing would save a dropped one until its key changes.
- A successful merge_group run of the same workflow on the same SHA has every entry of CI_QUEUE_PROOF passed. An entry
  is a job name, or `job :: step`. A job name needs that job's conclusion to be success. A step also needs that step's
  conclusion to be success: a job whose path decision skipped its steps still concludes success, so only a step proves
  that the checks ran.

One push can carry several commits. The queue tests each on its own run, against the commit before it. When the last
ones touch none of the workflow's paths, their runs are green but skipped the checks. The proof is then on an earlier
commit, and push_ran walks back to it. Every commit on the way needs a green queue run and a diff outside the paths.

The GitHub API is read with the token in CI_QUEUE_TOKEN. No token, an API error, a timeout, a missing field or an
unexpected value: the checks run. Standard library only.
"""

from __future__ import annotations

import fnmatch
import json
import time
import urllib.parse
import urllib.request
from collections.abc import Callable
from typing import Any, NamedTuple

# What the pinned Swatinem/rust-cache (v2.9.2) hashes into its key from the tree: every workspace member's Cargo.toml,
# Cargo.lock, and any rust-toolchain, rust-toolchain.toml or .cargo/config.toml. fnmatch's `*` also crosses `/`, so
# `*/Cargo.toml` is every manifest below the root. The key's other parts (job id, runner OS, installed rustc versions,
# CARGO*/RUST*/CC* variables) come from the workflow file, which also runs the push, or from the runner.
CACHE_KEY_PATHS = (
    "Cargo.lock", "Cargo.toml", "*/Cargo.toml", "rust-toolchain", "rust-toolchain.toml", "*/rust-toolchain",
    "*/rust-toolchain.toml", ".cargo/**", "*/.cargo/config.toml",
)

Api = Callable[[str], Any]


class Answer(NamedTuple):
    ran: bool  # a green queue run ran and passed every entry
    why: str
    green: bool = False  # the queue has a green run on the commit, whether or not it ran the checks


def cache_or_workflow_files(files: list[str], workflow_path: str) -> list[str]:
    """The changed files a push must run for: the cache key's inputs and the workflow file."""
    patterns = (*CACHE_KEY_PATHS, workflow_path)
    return [f for f in files if any(fnmatch.fnmatchcase(f, p) for p in patterns)]


def parse_proof(text: str) -> list[tuple[str, str | None]]:
    """CI_QUEUE_PROOF, one `job` or `job :: step` per line."""
    entries: list[tuple[str, str | None]] = []
    for line in text.splitlines():
        if not line.strip():
            continue
        job, sep, step = line.partition("::")
        entries.append((job.strip(), step.strip() if sep else None))
    return entries


def unmet(entries: list[tuple[str, str | None]], jobs: list[dict[str, Any]]) -> list[str]:
    """The entries no job of the run satisfies."""
    missing = []
    for job_name, step_name in entries:
        passed = [j for j in jobs if j.get("name") == job_name and j.get("conclusion") == "success"]
        if step_name is not None:
            passed = [j for j in passed if any(s.get("name") == step_name and s.get("conclusion") == "success"
                                               for s in j.get("steps") or [])]
        if not passed:
            missing.append(job_name if step_name is None else f"{job_name} :: {step_name}")
    return missing


def queue_ran(api: Api, repo: str, workflow_path: str, sha: str, entries: list[tuple[str, str | None]]) -> Answer:
    """Whether a successful merge_group run of this workflow on `sha` ran and passed every entry, and why."""
    if not entries:
        return Answer(False, "CI_QUEUE_PROOF is empty, so the checks run")
    if not (repo and workflow_path and sha):
        return Answer(False, "the repository, workflow or commit is unknown, so the checks run")
    workflow = urllib.parse.quote(workflow_path.rsplit("/", 1)[-1])
    try:
        runs = api(f"repos/{repo}/actions/workflows/{workflow}/runs"
                   f"?head_sha={sha}&event=merge_group&status=success&per_page=10")["workflow_runs"]
        seen = []
        for run in runs:
            if (run.get("head_sha"), run.get("event"), run.get("conclusion"), run.get("path")) != (
                    sha, "merge_group", "success", workflow_path):
                continue
            run_id = run.get("id")
            if type(run_id) is not int:
                continue
            jobs = [j for j in api(f"repos/{repo}/actions/runs/{run_id}/jobs?per_page=100")["jobs"]
                    if j.get("run_id") == run_id and j.get("head_sha") == sha]
            if not jobs:
                continue
            missing = unmet(entries, jobs)
            if not missing:
                return Answer(True, f"merge queue run {run_id} ran and passed {len(entries)} checks on {sha[:9]}", True)
            seen.append(f"run {run_id} lacks {', '.join(missing)}")
    except Exception as error:  # noqa: BLE001 - any failure runs the checks
        return Answer(False, f"the merge queue's runs cannot be read ({error!r}), so the checks run")
    if not seen:
        return Answer(False, f"no successful merge queue run of this workflow on {sha[:9]}, so the checks run")
    return Answer(False, f"no merge queue run passed every check ({'; '.join(seen)}), so the checks run", True)


def lost_caches(api: Api, repo: str, prefixes: list[str]) -> list[str]:
    """The prefixes that no cache of main starts with. A list that cannot be read counts as nothing lost: the checks
    themselves are proven, and a cache only saves time."""
    try:
        return [p for p in prefixes if not api(
            f"repos/{repo}/actions/caches?key={urllib.parse.quote(p)}&ref=refs/heads/main&per_page=1")["actions_caches"]]
    except Exception:  # noqa: BLE001
        return []


def push_ran(answer: Callable[[str], Answer], commits: list[str], touches: Callable[[str], bool]) -> tuple[bool, str]:
    """Whether the queue ran the checks on the files this push lands. `commits` are the push's, newest first, and
    `touches` says whether a commit's own diff matches the workflow's paths."""
    for commit in commits:
        found = answer(commit)
        if found.ran:
            return True, found.why if commit == commits[0] else f"{found.why}, and no later commit touches the paths"
        if not found.green or touches(commit):
            return False, found.why
    return False, "the merge queue ran the checks on no commit of this push, so the checks run"


def github_api(token: str, base: str = "https://api.github.com", seconds: float = 90) -> Api:
    """Reads the API. All reads together take about `seconds` at most, below the 5 minutes the decision has."""
    deadline = time.monotonic() + seconds

    def get(path: str) -> Any:
        if time.monotonic() > deadline:
            raise TimeoutError(f"the GitHub API took more than {seconds} s")
        request = urllib.request.Request(f"{base}/{path}", headers={
            "Authorization": f"Bearer {token}",
            "Accept": "application/vnd.github+json",
            "X-GitHub-Api-Version": "2022-11-28",
        })
        with urllib.request.urlopen(request, timeout=15) as response:
            return json.load(response)
    return get


def workflow_path_of(workflow_ref: str, repo: str) -> str:
    """`.github/workflows/x.yml` from GITHUB_WORKFLOW_REF (`owner/repo/.github/workflows/x.yml@refs/heads/main`)."""
    path = workflow_ref.split("@", 1)[0]
    prefix = f"{repo}/"
    return path[len(prefix):] if repo and path.startswith(prefix) else ""


def push_decision(files: list[str] | None, workflow_path: str, ran: Callable[[], tuple[bool, str]]) -> tuple[bool, str]:
    """Whether a push that would run its checks still runs them. `files` is the push's diff, `before` to head, and
    None when git could not make it. `ran` asks the API, and only when the diff allows a skip."""
    if files is None:
        return True, "git could not diff the push, so the checks run"
    if not workflow_path:
        return True, "the workflow file is unknown, so the checks run"
    touched = cache_or_workflow_files(files, workflow_path)
    if touched:
        return True, f"the push changes the Rust cache key's inputs or the workflow: {', '.join(touched[:10])}"
    skip, why = ran()
    return not skip, why
