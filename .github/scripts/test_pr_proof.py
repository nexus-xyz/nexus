"""Tests for pr_proof.py: when a later push to a ready pull request leaves the tests to the merge queue."""

from __future__ import annotations

import unittest
import urllib.parse
from typing import Any

import pr_proof

PROOF = "cli :: cargo nextest\nwindows :: cargo nextest"
PASSED = {"cli": {"cargo nextest": "success"}, "windows": {"cargo nextest": "success"}}
FAILED = {"cli": {"cargo nextest": "success"}, "windows": {"cargo nextest": "failure"}}
CANCELLED = {"cli": {"cargo nextest": "success"}, "windows": {"cargo nextest": "cancelled"}}
LINT = {"cli": {"cargo nextest": "skipped"}, "windows": {"cargo nextest": "skipped"}}
DEFERRED = {"cli": {"cargo nextest": "skipped", pr_proof.DEFERRED_STEP: "success"}, "windows": {}}
OURS, FORK = 1, 2


def payload(action: str = "synchronize", *labels: str) -> dict[str, Any]:
    return {"action": action, "pull_request": {
        "number": 7,
        "created_at": "2026-12-29T10:00:00Z", "labels": [{"name": name} for name in labels],
        "head": {"ref": "a/branch", "repo": {"id": OURS, "owner": {"login": "o"}}}}}


class DecisionTest(unittest.TestCase):
    def deferred(self, *runs: dict[str, dict[str, str]], event: str = "pull_request", body: Any = None,
                 repo: int = OURS, failed: str = "", rerun: int = 0, other: Any = None) -> bool:
        """Whether run 100 defers the tests. `runs` are the earlier ones, newest first, with ids 99, 98 and so on.
        The job `failed` of each run failed after its steps. Run `rerun` started again last. `other` is one more pull
        request with this head branch."""
        self.reads: list[str] = []

        def api(path: str) -> Any:
            self.reads.append(path)
            if "/pulls?" in path:
                return [{"number": 7, "closed_at": None}, *([other] if other else [])]
            if "/workflows/" in path:
                # The run that asks, and one that started after it, are in the list too.
                ids = [101, 100, *(99 - nth for nth in range(len(runs)))]
                return {"workflow_runs": [{"id": run, "head_repository": {"id": repo},
                                           "run_started_at": f"2026-12-29T{'12' if run == rerun else '11'}:00:00Z"}
                                          for run in ids]}
            jobs = runs[99 - int(path.split("/runs/")[1].split("/")[0])]
            def end(job: str, steps: dict[str, str]) -> str:
                ends = set(steps.values())
                return "failure" if job == failed or "failure" in ends else "cancelled" if "cancelled" in ends else "success"
            return {"jobs": [{"name": job, "conclusion": end(job, steps),
                              "steps": [{"name": name, "conclusion": conclusion}
                                        for name, conclusion in steps.items()]}
                             for job, steps in jobs.items()]}
        return pr_proof.decision(event, body or payload(), PROOF, "o/r", ".github/workflows/cli.yml", "100", api)[0]

    def test_a_push_after_the_tests_passed_defers_them(self) -> None:
        self.assertTrue(self.deferred(PASSED))
        query = urllib.parse.parse_qs(urllib.parse.urlsplit(self.reads[1]).query)
        self.assertEqual((query["branch"], query["created"]), (["a/branch"], [">=2026-12-29T10:00:00Z"]))

    def test_the_first_push_runs_them(self) -> None:
        self.assertFalse(self.deferred())

    # Opened ready, then a push 30 seconds later: the full run never ended.
    def test_a_push_after_a_cancelled_run_runs_them(self) -> None:
        self.assertFalse(self.deferred(CANCELLED))
        self.assertFalse(self.deferred(CANCELLED, LINT))

    def test_the_newest_run_that_says_something_decides(self) -> None:
        self.assertTrue(self.deferred(CANCELLED, LINT, PASSED, FAILED))
        self.assertFalse(self.deferred(CANCELLED, FAILED, PASSED))

    def test_a_run_that_deferred_them_is_proof_and_ends_the_search(self) -> None:
        self.assertTrue(self.deferred(DEFERRED, FAILED))
        self.assertEqual(len(self.reads), 3)

    def test_a_job_that_failed_after_the_step_failed_its_tests(self) -> None:
        self.assertFalse(self.deferred(PASSED, PASSED, failed="windows"))
        # Clippy failed in a run that deferred the tests: the proof it had still holds.
        self.assertTrue(self.deferred(DEFERRED, failed="cli"))

    def test_a_test_that_fails_in_a_rerun_is_not_hidden_by_a_newer_run(self) -> None:
        self.assertFalse(self.deferred(DEFERRED, FAILED, rerun=98))

    def test_another_pull_request_with_the_branch_takes_the_proof_away(self) -> None:
        self.assertFalse(self.deferred(PASSED, other={"number": 8, "closed_at": None}))
        self.assertFalse(self.deferred(PASSED, other={"number": 6, "closed_at": "2026-12-29T10:30:00Z"}))
        self.assertTrue(self.deferred(PASSED, other={"number": 6, "closed_at": "2026-12-29T09:00:00Z"}))

    def test_only_a_later_push_defers_them(self) -> None:
        for action in ("opened", "reopened", "ready_for_review", "labeled"):
            self.assertFalse(self.deferred(PASSED, body=payload(action)))
        self.assertFalse(self.deferred(PASSED, event="merge_group", body={"action": "checks_requested"}))
        self.assertEqual(self.reads, [])

    def test_the_label_runs_them(self) -> None:
        self.assertFalse(self.deferred(PASSED, body=payload("synchronize", "bug", "full-ci")))

    def test_a_branch_of_the_same_name_in_a_fork_is_no_proof(self) -> None:
        self.assertFalse(self.deferred(PASSED, repo=FORK))

    def test_a_long_search_ends(self) -> None:
        self.assertFalse(self.deferred(*[LINT] * pr_proof.MAX_RUNS, PASSED))

    def test_an_answer_it_cannot_read_runs_them(self) -> None:
        def broken(path: str) -> Any:
            return {"message": "Not Found"}
        self.assertFalse(pr_proof.decision("pull_request", payload(), PROOF, "o/r", "w/cli.yml", "100", broken)[0])
        self.assertFalse(pr_proof.decision("pull_request", payload(), PROOF, "o/r", "w/cli.yml", "100", None)[0])


if __name__ == "__main__":
    unittest.main()
