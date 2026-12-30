"""Tests for queue_proof.py. Run: python3 -m unittest discover -s .github/scripts -p 'test_*.py'"""

from __future__ import annotations

import json
import os
import subprocess
import sys
import tempfile
import threading
import unittest
from http.server import BaseHTTPRequestHandler, HTTPServer
from pathlib import Path
from typing import Any
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent))
import ci_changed
import queue_proof

REPO = "acme/app"
SHA = "a" * 40
WORKFLOW = ".github/workflows/crates.yml"
PROOF = queue_proof.parse_proof("crates :: cargo nextest\n")
DESKTOP = queue_proof.parse_proof("desktop (ubuntu-latest)\ndesktop (macos-latest)\ndesktop (windows-latest)\n")


def run(run_id: int = 7, conclusion: str = "success", sha: str = SHA, path: str = WORKFLOW) -> dict[str, Any]:
    return {"id": run_id, "head_sha": sha, "event": "merge_group", "conclusion": conclusion, "path": path}


def job(name: str, conclusion: str = "success", run_id: int = 7, sha: str = SHA) -> dict[str, Any]:
    return {"name": name, "conclusion": conclusion, "run_id": run_id, "head_sha": sha, "steps": []}


def crates_job(step: str = "success", conclusion: str = "success", run_id: int = 7) -> dict[str, Any]:
    return {"name": "crates", "conclusion": conclusion, "run_id": run_id, "head_sha": SHA,
            "steps": [{"name": "paths", "conclusion": "success"}, {"name": "cargo nextest", "conclusion": step}]}


class FakeApi:
    """Answers the two calls queue_proof makes, and records them."""

    def __init__(self, runs: list[dict[str, Any]], jobs: dict[int, list[dict[str, Any]]]) -> None:
        self.runs, self.jobs, self.calls = runs, jobs, []

    def __call__(self, path: str) -> Any:
        self.calls.append(path)
        if "/actions/workflows/" in path:
            return {"workflow_runs": self.runs}
        run_id = int(path.split("/actions/runs/")[1].split("/")[0])
        return {"jobs": self.jobs[run_id]}


def ran(api: Any, entries: list[tuple[str, str | None]] = PROOF) -> queue_proof.Answer:
    return queue_proof.queue_ran(api, REPO, WORKFLOW, SHA, entries)


class QueueRanTest(unittest.TestCase):
    def test_a_green_queue_run_whose_checks_ran_proves(self) -> None:
        api = FakeApi([run()], {7: [crates_job()]})
        self.assertTrue(ran(api)[0])
        self.assertIn("workflows/crates.yml/runs?head_sha=" + SHA + "&event=merge_group&status=success", api.calls[0])

    # The job concludes success when its path decision skipped every check: the step is the proof.
    def test_a_green_queue_run_that_skipped_its_checks_runs(self) -> None:
        self.assertFalse(ran(FakeApi([run()], {7: [crates_job(step="skipped")]}))[0])

    def test_no_queue_run_runs(self) -> None:
        self.assertFalse(ran(FakeApi([], {}))[0])

    # The query asks for successful runs only; a run that answers otherwise is not trusted.
    def test_a_failed_or_cancelled_queue_run_runs(self) -> None:
        for conclusion in ("failure", "cancelled", None):
            with self.subTest(conclusion=conclusion):
                self.assertFalse(ran(FakeApi([run(conclusion=conclusion)], {7: [crates_job()]}))[0])

    def test_a_run_of_another_commit_or_workflow_runs(self) -> None:
        self.assertFalse(ran(FakeApi([run(sha="b" * 40)], {7: [crates_job()]}))[0])
        self.assertFalse(ran(FakeApi([run(path=".github/workflows/cli.yml")], {7: [crates_job()]}))[0])

    def test_a_failed_job_runs(self) -> None:
        self.assertFalse(ran(FakeApi([run()], {7: [crates_job(conclusion="failure")]}))[0])

    def test_a_later_run_can_prove_when_an_earlier_one_does_not(self) -> None:
        api = FakeApi([run(1), run(2)], {1: [crates_job(step="skipped", run_id=1)], 2: [crates_job(run_id=2)]})
        self.assertTrue(ran(api)[0])

    def test_desktop_needs_all_three_systems(self) -> None:
        systems = [job("desktop (ubuntu-latest)"), job("desktop (macos-latest)"), job("desktop (windows-latest)")]
        self.assertTrue(ran(FakeApi([run()], {7: systems}), DESKTOP)[0])
        skipped = [*systems[:2], job("desktop (windows-latest)", conclusion="skipped")]
        self.assertFalse(ran(FakeApi([run()], {7: skipped}), DESKTOP)[0])

    # Jobs prove only the run and commit they belong to; an id that is not an integer is not trusted.
    def test_jobs_of_another_run_or_commit_and_odd_ids_run(self) -> None:
        systems = [job("desktop (ubuntu-latest)"), job("desktop (macos-latest)"), job("desktop (windows-latest)")]
        self.assertFalse(ran(FakeApi([run()], {7: [{**j, "run_id": 8} for j in systems]}), DESKTOP)[0])
        self.assertFalse(ran(FakeApi([run()], {7: [{**j, "head_sha": "b" * 40} for j in systems]}), DESKTOP)[0])
        self.assertFalse(ran(FakeApi([{**run(), "id": 7.5}], {7: systems}), DESKTOP)[0])

    def test_an_api_error_or_an_odd_answer_runs(self) -> None:
        def broken(path: str) -> Any:
            raise OSError("timed out")

        self.assertFalse(ran(broken)[0])
        self.assertFalse(ran(lambda path: {"message": "Resource not accessible by integration"})[0])

    # Without its jobs, a green run says nothing about the commit, so the walk stops there.
    def test_a_green_run_without_jobs_is_not_green(self) -> None:
        self.assertFalse(ran(FakeApi([run()], {7: []})).green)
        self.assertTrue(ran(FakeApi([run()], {7: [crates_job(step="skipped")]})).green)

    def test_empty_proof_runs_without_asking(self) -> None:
        api = FakeApi([run()], {7: [crates_job()]})
        self.assertFalse(ran(api, [])[0])
        self.assertEqual(api.calls, [])


    def test_a_reader_past_its_deadline_asks_no_more(self) -> None:
        with self.assertRaises(TimeoutError):
            queue_proof.github_api("secret", "http://127.0.0.1:1", seconds=-1)("repos")


class WindowsCliTest(unittest.TestCase):
    """The CLI's two jobs share a workflow, not their proof. The Cargo closure limits proof to the push head."""

    workflow = ".github/workflows/cli.yml"
    step = "cargo nextest, phone control"

    def should_run(self, windows: dict[str, Any] | None = None, changed: str = "apps/cli/src/lib.rs") -> bool:
        linux = {**job("cli"), "steps": [{"name": "cargo nextest", "conclusion": "success"}]}
        jobs = [linux] if windows is None else [linux, windows]
        api = FakeApi([run(path=self.workflow)], {7: jobs})
        env = {
            "GITHUB_REPOSITORY": REPO, "GITHUB_SHA": SHA,
            "GITHUB_WORKFLOW_REF": f"{REPO}/{self.workflow}@refs/heads/main",
            "CI_QUEUE_TOKEN": "secret", "CI_QUEUE_PROOF": f"windows :: {self.step}",
        }
        with (
            mock.patch.dict(os.environ, env),
            mock.patch.object(queue_proof, "github_api", return_value=api),
            mock.patch.object(ci_changed, "changed_files", return_value=[changed]),
        ):
            return ci_changed.push_after_queue("before", [changed], None)[0]

    def test_linux_alone_or_a_skipped_windows_step_does_not_prove_phone_control(self) -> None:
        self.assertTrue(self.should_run())
        for result in ("skipped", "failure", "cancelled"):
            with self.subTest(result=result):
                self.assertTrue(self.should_run({**job("windows"), "steps": [{"name": self.step, "conclusion": result}]}))

    def test_only_a_matching_windows_run_skips_and_cache_or_workflow_changes_still_run(self) -> None:
        windows = {**job("windows"), "steps": [{"name": self.step, "conclusion": "success"}]}
        self.assertFalse(self.should_run(windows))
        self.assertTrue(self.should_run({**windows, "head_sha": "b" * 40}))
        self.assertTrue(self.should_run({**windows, "conclusion": "failure"}))
        for changed in ("Cargo.lock", "apps/cli/Cargo.toml", "rust-toolchain.toml", ".cargo/config.toml", self.workflow):
            with self.subTest(changed=changed):
                self.assertTrue(self.should_run(windows, changed))


class PushRanTest(unittest.TestCase):
    """The walk over a push's commits, newest first: c is the pushed commit."""

    def skips(self, touched: str = "", **answers: str) -> bool:
        made = {"ran": queue_proof.Answer(True, "ran", True), "skipped": queue_proof.Answer(False, "skipped", True),
                "none": queue_proof.Answer(False, "no run")}
        return queue_proof.push_ran(lambda c: made[answers[c]], ["c", "b", "a"], lambda c: c in touched)[0]

    def test_an_earlier_commit_proves_when_the_later_ones_touch_no_path(self) -> None:
        self.assertTrue(self.skips(c="skipped", b="ran", a="none"))
        self.assertTrue(self.skips(c="skipped", b="skipped", a="ran"))

    def test_a_later_commit_that_touches_a_path_runs(self) -> None:
        self.assertFalse(self.skips(touched="b", c="skipped", b="skipped", a="ran"))

    # A commit that bypassed the queue has no run, so nothing before it proves anything.
    def test_a_commit_without_a_green_queue_run_runs(self) -> None:
        self.assertFalse(self.skips(c="none", b="ran", a="ran"))
        self.assertFalse(self.skips(c="skipped", b="none", a="ran"))

    def test_a_push_the_queue_ran_nowhere_runs(self) -> None:
        self.assertFalse(self.skips(c="skipped", b="skipped", a="skipped"))


class PushDecisionTest(unittest.TestCase):
    def decide(self, files: list[str] | None) -> bool:
        return queue_proof.push_decision(files, WORKFLOW, lambda: (True, "proved"))[0]

    def test_a_proved_push_outside_the_cache_key_skips(self) -> None:
        self.assertFalse(self.decide(["crates/nexus-protocol/src/lib.rs", "docs/guide.md"]))

    # The push run is the only run that saves the Rust cache.
    def test_a_push_that_changes_the_cache_key_or_the_workflow_runs(self) -> None:
        for changed in ("Cargo.lock", "Cargo.toml", "crates/nexus-protocol/Cargo.toml", "rust-toolchain.toml",
                        ".cargo/config.toml", "crates/x/rust-toolchain", WORKFLOW):
            with self.subTest(changed=changed):
                self.assertTrue(self.decide(["crates/x/src/lib.rs", changed]))

    def test_a_push_git_cannot_diff_runs(self) -> None:
        self.assertTrue(self.decide(None))

    def test_an_unknown_workflow_runs(self) -> None:
        self.assertTrue(queue_proof.push_decision(["docs/guide.md"], "", lambda: (True, "proved"))[0])

    def test_workflow_path_of(self) -> None:
        self.assertEqual(queue_proof.workflow_path_of(f"{REPO}/{WORKFLOW}@refs/heads/main", REPO), WORKFLOW)
        self.assertEqual(queue_proof.workflow_path_of(f"other/repo/{WORKFLOW}@refs/heads/main", REPO), "")


def git(repo: Path, *args: str) -> str:
    return subprocess.run(["git", "-C", str(repo), *args], capture_output=True, text=True, check=True).stdout.strip()


class ScriptTest(unittest.TestCase):
    """ci_changed.py on a push, as the workflows run it, against a local fake of the GitHub API."""

    def setUp(self) -> None:
        self.tmp = tempfile.TemporaryDirectory()
        self.repo = Path(self.tmp.name) / "repo"
        self.repo.mkdir()
        git(self.repo, "init", "-q", "-b", "main")
        git(self.repo, "config", "user.email", "ci@example.com")
        git(self.repo, "config", "user.name", "ci")
        self.queue: dict[str, str] = {}  # commit -> "skipped" or "none"; any other commit's run is self.jobs
        self.commit("README.md")
        self.before = git(self.repo, "rev-parse", "HEAD")
        self.jobs = [crates_job()]
        self.shas: list[str] = []  # a run's id is its commit's place here
        test = self

        class Handler(BaseHTTPRequestHandler):
            def do_GET(self) -> None:
                ok = self.headers.get("Authorization") == "Bearer secret"
                if "/workflows/" in self.path:
                    sha = self.path.split("head_sha=")[1].split("&")[0]
                    test.shas.append(sha)
                    found = [] if test.queue.get(sha) == "none" else [run(len(test.shas) - 1, sha=sha)]
                    body: Any = {"workflow_runs": found}
                else:
                    run_id = int(self.path.split("/runs/")[1].split("/")[0])
                    sha = test.shas[run_id]
                    jobs = [crates_job(step="skipped")] if test.queue.get(sha) == "skipped" else test.jobs
                    body = {"jobs": [{**j, "head_sha": sha, "run_id": run_id} for j in jobs]}
                self.send_response(200 if ok else 401)
                self.end_headers()
                self.wfile.write(json.dumps(body if ok else {"message": "Bad credentials"}).encode())

            def log_message(self, *args: Any) -> None:
                pass

        self.server = HTTPServer(("127.0.0.1", 0), Handler)
        # Check for shutdown every 10 ms instead of waiting up to half a second after each test.
        threading.Thread(target=self.server.serve_forever, kwargs={"poll_interval": 0.01}, daemon=True).start()

    def tearDown(self) -> None:
        self.server.shutdown()
        self.server.server_close()
        self.tmp.cleanup()

    def commit(self, name: str, queue: str = "") -> None:
        (self.repo / name).parent.mkdir(parents=True, exist_ok=True)
        (self.repo / name).write_text(name)
        git(self.repo, "add", "-A")
        git(self.repo, "commit", "-q", "-m", name)
        self.queue[git(self.repo, "rev-parse", "HEAD")] = queue

    def decide(self, token: str = "secret", before: str = "", closure: str = "") -> str:
        """In a checkout as actions/checkout makes it: the pushed commit and its parent."""
        out = Path(self.tmp.name) / "output"
        out.write_text("")
        checkout = tempfile.mkdtemp(dir=self.tmp.name)
        git(self.repo, "config", "uploadpack.allowAnySHA1InWant", "true")  # as GitHub
        git(self.repo, "clone", "-q", "--depth=2", f"file://{self.repo}", checkout)
        env = {k: v for k, v in os.environ.items() if not k.startswith(("CI_", "GITHUB_"))}
        env.update({
            "GITHUB_EVENT_NAME": "push", "GITHUB_OUTPUT": str(out), "GITHUB_REPOSITORY": REPO,
            "GITHUB_WORKFLOW_REF": f"{REPO}/{WORKFLOW}@refs/heads/main", "GITHUB_SHA": git(self.repo, "rev-parse", "HEAD"),
            "GITHUB_API_URL": f"http://127.0.0.1:{self.server.server_port}", "CI_PATHS": "crates/**",
            "CI_QUEUE_PROOF": "crates :: cargo nextest", "CI_QUEUE_TOKEN": token,
            "CI_CARGO_CLOSURE": closure,
        })
        script = Path(__file__).resolve().parent / "ci_changed.py"
        proc = subprocess.run([sys.executable, str(script), before or self.before], cwd=checkout, env=env,
                              capture_output=True, text=True, timeout=60, check=False)
        self.assertEqual(proc.returncode, 0, proc.stderr)
        run, _, rest = out.read_text().partition("\n")
        self.assertEqual(rest, "draft=false\n")
        return f"{run}\n"

    def test_a_push_the_queue_ran_skips(self) -> None:
        self.commit("crates/a/src/lib.rs")
        self.assertEqual(self.decide(), "run=false\n")

    def test_a_push_the_queue_skipped_runs(self) -> None:
        self.commit("crates/a/src/lib.rs")
        self.jobs = [crates_job(step="skipped")]
        self.assertEqual(self.decide(), "run=true\n")

    # One push, two commits: the queue ran the first, and skipped the second by its paths.
    def test_a_push_whose_last_commit_the_queue_skipped_by_paths_skips(self) -> None:
        self.commit("crates/a/src/lib.rs")
        self.commit("docs/guide.md", queue="skipped")
        self.assertEqual(self.decide(), "run=false\n")

    # The most the queue lands in one push. The checkout is shallow, so the script fetches the rest.
    def test_the_largest_queue_push_skips_and_a_larger_one_runs(self) -> None:
        self.commit("crates/a/src/lib.rs")
        for i in range(15):
            self.commit(f"docs/{i}.md", queue="skipped")
        self.assertEqual(self.decide(), "run=false\n")
        self.commit("docs/15.md", queue="skipped")
        self.assertEqual(self.decide(), "run=true\n")

    # The queue ran `before`, but that is not a commit of this push.
    def test_only_the_pushs_own_commits_count(self) -> None:
        self.commit("docs/guide.md", queue="skipped")
        self.assertEqual(self.decide(), "run=true\n")

    def test_a_push_with_a_commit_the_queue_never_ran_runs(self) -> None:
        self.commit("crates/a/src/lib.rs")
        self.commit("docs/guide.md", queue="none")
        self.assertEqual(self.decide(), "run=true\n")
        self.commit("docs/more.md", queue="skipped")
        self.assertEqual(self.decide(), "run=true\n")

    # The queue's run on the last commit is green and skipped, but that commit does touch a path.
    def test_a_later_commit_that_touches_a_path_runs(self) -> None:
        self.commit("crates/a/src/lib.rs")
        self.commit("crates/b/src/lib.rs", queue="skipped")
        self.assertEqual(self.decide(), "run=true\n")

    def test_a_push_that_changes_the_cache_key_or_the_workflow_before_its_last_commit_runs(self) -> None:
        for name in ("crates/a/Cargo.toml", WORKFLOW):
            with self.subTest(name=name):
                self.before = git(self.repo, "rev-parse", "HEAD")
                self.commit(name)
                self.commit(f"docs/{len(name)}.md", queue="skipped")
                self.assertEqual(self.decide(), "run=true\n")

    # A new branch has no `before`, and a force push names a commit that is no ancestor.
    def test_a_push_without_a_before_in_its_history_runs(self) -> None:
        git(self.repo, "checkout", "-q", "-b", "old")
        self.commit("old.md")
        old = git(self.repo, "rev-parse", "HEAD")
        git(self.repo, "checkout", "-q", "main")
        self.commit("crates/a/src/lib.rs")
        self.commit("docs/guide.md", queue="skipped")
        self.assertEqual(self.decide(before="0" * 40), "run=true\n")
        self.assertEqual(self.decide(before=old), "run=true\n")
        self.queue[git(self.repo, "rev-parse", "HEAD")] = ""  # the queue ran the head itself
        self.assertEqual(self.decide(), "run=false\n")
        self.assertEqual(self.decide(before=old), "run=true\n")

    # A Cargo closure is read from one tree, so an earlier commit's run does not count.
    def test_a_workflow_with_a_closure_counts_only_the_pushed_commit(self) -> None:
        (self.repo / "Cargo.toml").write_text('[workspace]\nmembers = ["cli"]\n')
        (self.repo / "cli").mkdir()
        (self.repo / "cli/Cargo.toml").write_text('[package]\nname = "cli"\n')
        self.commit("start.md")
        self.before = git(self.repo, "rev-parse", "HEAD")
        self.commit("crates/a/src/lib.rs")
        self.assertEqual(self.decide(closure="cli"), "run=false\n")
        self.commit("docs/guide.md", queue="skipped")
        self.assertEqual(self.decide(closure="cli"), "run=true\n")
        self.assertEqual(self.decide(), "run=false\n")

    def test_a_push_that_changes_cargo_lock_runs(self) -> None:
        self.commit("Cargo.lock")
        self.assertEqual(self.decide(), "run=true\n")

    def test_a_push_that_adds_a_toolchain_file_under_a_non_ascii_path_runs(self) -> None:
        self.commit("crates/caf\u00e9/rust-toolchain.toml")
        self.assertEqual(self.decide(), "run=true\n")

    def test_a_push_without_a_token_or_with_a_bad_one_runs(self) -> None:
        self.commit("crates/a/src/lib.rs")
        self.assertEqual(self.decide(token=""), "run=true\n")
        self.assertEqual(self.decide(token="wrong"), "run=true\n")



class LostCachesTest(unittest.TestCase):
    def test_names_only_what_main_lacks(self) -> None:
        asked: list[str] = []

        def api(path: str) -> Any:
            asked.append(path)
            return {"actions_caches": [{}] if "Darwin" in path else []}
        self.assertEqual(queue_proof.lost_caches(api, REPO, ["x-Darwin-", "x-Windows_NT-"]), ["x-Windows_NT-"])
        self.assertTrue(all("ref=refs/heads/main" in path for path in asked))

    def test_an_unreadable_list_does_not_run_the_checks(self) -> None:
        def api(path: str) -> Any:
            raise OSError("down")
        self.assertEqual(queue_proof.lost_caches(api, REPO, ["x-"]), [])


if __name__ == "__main__":
    unittest.main()
