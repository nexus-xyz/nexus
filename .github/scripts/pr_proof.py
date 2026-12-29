"""Whether a later push to a ready pull request can leave the tests to the merge queue. ci_changed.py calls it.

The tests run on a pull request until they passed on it once. A later push then runs only lint checks, and the merge
queue runs everything on the code that lands. Only positive proof defers the tests:

- The event is `synchronize`. Opening, reopening and marking ready always run the tests.
- The pull request does not have the `full-ci` label.
- No other pull request had the same head branch meanwhile. A run does not say for which of the two it was.
- The newest earlier run of this workflow on the pull request that says something about the tests says that they
  passed: every entry of CI_PR_PROOF (`job :: step`) passed, and so did the rest of its job. A run that deferred them
  itself (DEFERRED_STEP) had such a proof, so it counts too.

A run that was cancelled before the tests ended, a draft's run and a run whose path decision skipped the steps say
nothing, so the search goes on to the run before. A run with a failed test ends it: the tests run again. A re-run
counts from when it started, so a test that fails in one is not hidden by a newer run that deferred the tests.

The GitHub API is read with the token in CI_TESTED_TOKEN. No token, an API error or an unexpected value: the tests run.
Standard library only.
"""

from __future__ import annotations

import urllib.parse
from typing import Any

from queue_proof import Api, parse_proof

FULL_CI_LABEL = "full-ci"
# The step with which a run says that it left the tests to the merge queue.
DEFERRED_STEP = "Tests deferred: merge queue"
# The most runs whose jobs one decision reads. Past them, the tests run.
MAX_RUNS = 10


def verdict(entries: list[tuple[str, str | None]], jobs: list[dict[str, Any]]) -> bool | None:
    """Whether the tests passed in a run with these jobs. None when the run does not say."""
    steps = {(job["name"], step["name"]): step["conclusion"] for job in jobs for step in job.get("steps") or []}
    ends = {job["name"]: job["conclusion"] for job in jobs}
    results = [(steps.get((job, step)), ends.get(job)) for job, step in entries]
    # A job can have more tests after the step, so a job that failed later says that they failed.
    if any(step == "failure" or (step, job) == ("success", "failure") for step, job in results):
        return False
    if all(result == ("success", "success") for result in results):
        return True
    if any(name == DEFERRED_STEP and result == "success" for (_, name), result in steps.items()):
        return True
    return None


def tested(api: Api, repo: str, workflow_path: str, run_id: int, pull: Any,
           entries: list[tuple[str, str | None]]) -> tuple[bool, str]:
    """Whether the newest verdict on the tests, before run `run_id`, is that they passed. And why."""
    head = pull["head"]
    query = urllib.parse.urlencode({"state": "all", "head": f"{head['repo']['owner']['login']}:{head['ref']}",
                                    "per_page": 100})
    # ISO 8601 times in UTC, so text order is time order.
    others = [other["number"] for other in api(f"repos/{repo}/pulls?{query}")
              if other["number"] != pull["number"] and (other["closed_at"] or "9") > pull["created_at"]]
    if others:
        return False, f"pull request {others[0]} has the same head branch"
    query = urllib.parse.urlencode({"event": "pull_request", "branch": head["ref"], "per_page": 100,
                                    "created": f">={pull['created_at']}"})
    workflow = urllib.parse.quote(workflow_path.rsplit("/", 1)[-1])
    runs = api(f"repos/{repo}/actions/workflows/{workflow}/runs?{query}")["workflow_runs"]
    # A fork can have a branch of the same name. A run's id grows with time, and a re-run keeps it.
    earlier = sorted(((run["run_started_at"], run["id"]) for run in runs
                      if run["id"] < run_id and (run.get("head_repository") or {}).get("id") == head["repo"]["id"]),
                     reverse=True)
    for _, earlier_id in earlier[:MAX_RUNS]:
        passed = verdict(entries, api(f"repos/{repo}/actions/runs/{earlier_id}/jobs?per_page=100")["jobs"])
        if passed is not None:
            return passed, f"the tests {'passed' if passed else 'failed'} on this pull request in run {earlier_id}"
    return False, f"none of {min(len(earlier), MAX_RUNS)} earlier runs on this pull request finished the tests"


def decision(event: str, payload: Any, proof: str, repo: str, workflow_path: str, run_id: str,
             api: Api | None) -> tuple[bool, str]:
    """Whether the tests are left to the merge queue, and why. `api` is None without a token."""
    if event != "pull_request" or payload.get("action") != "synchronize":
        return False, "not a later push to a pull request, so the tests run"
    try:
        pull = payload["pull_request"]
        if any(label["name"].lower() == FULL_CI_LABEL for label in pull["labels"]):
            return False, "the pull request has the full-ci label, so the tests run"
        entries = parse_proof(proof)
        if api is None or not entries or not workflow_path:
            return False, "no CI_TESTED_TOKEN, CI_PR_PROOF or workflow, so the tests run"
        passed, why = tested(api, repo, workflow_path, int(run_id), pull, entries)
    except Exception as error:  # noqa: BLE001 - any failure runs the tests
        return False, f"the earlier runs cannot be read ({error!r}), so the tests run"
    return passed, f"{why}, so {'the merge queue runs them next' if passed else 'they run'}"
