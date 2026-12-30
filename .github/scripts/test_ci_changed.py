"""Tests for ci_changed.py. Run: python3 -m unittest discover -s .github/scripts -p 'test_*.py'"""

from __future__ import annotations

import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from typing import Any
from unittest import mock

SCRIPT = Path(__file__).resolve().parent / "ci_changed.py"
sys.path.insert(0, str(SCRIPT.parent))
import ci_changed  # noqa: E402
PATTERNS = "apps/cli/** crates/** Cargo.lock"


def git(repo: Path, *args: str) -> str:
    return subprocess.run(["git", "-C", str(repo), *args], capture_output=True, text=True, check=True).stdout.strip()


class Repo(unittest.TestCase):
    """Runs the script as the workflows do: in a checkout, with BASE as its argument and the output file in the env."""

    def setUp(self) -> None:
        self.tmp = tempfile.TemporaryDirectory()
        self.repo = Path(self.tmp.name) / "repo"
        self.repo.mkdir()
        git(self.repo, "init", "-q", "-b", "main")
        git(self.repo, "config", "user.email", "ci@example.com")
        git(self.repo, "config", "user.name", "ci")
        self.commit("README.md")
        self.base = git(self.repo, "rev-parse", "HEAD")

    def tearDown(self) -> None:
        self.tmp.cleanup()

    def commit(self, *files: str) -> None:
        for name in files:
            path = self.repo / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(f"{name} {len(list(self.repo.rglob('*')))}\n")
        git(self.repo, "add", "-A")
        git(self.repo, "commit", "-q", "-m", "change")

    def write(self, files: dict[str, str]) -> None:
        for name, text in files.items():
            path = self.repo / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(text)
        git(self.repo, "add", "-A")
        git(self.repo, "commit", "-q", "-m", "write")

    def run_script(self, event: str, base: str | None = None, patterns: str = PATTERNS,
                   settings: dict[str, str] | None = None) -> tuple[str, str]:
        out = Path(self.tmp.name) / "output"
        out.write_text("")
        env = {k: v for k, v in os.environ.items() if not k.startswith(("CI_", "GITHUB_"))}
        env.update({"GITHUB_EVENT_NAME": event, "CI_PATHS": patterns, "GITHUB_OUTPUT": str(out), **(settings or {})})
        proc = subprocess.run([sys.executable, str(SCRIPT), base or self.base], cwd=self.repo, env=env,
                              capture_output=True, text=True, timeout=60)
        self.assertEqual(proc.returncode, 0, proc.stderr)
        run, _, rest = out.read_text().partition("\n")
        self.assertEqual(rest, "draft=false\n")  # none of these events is a draft
        return f"{run}\n", proc.stdout


class CiChangedTest(Repo):
    def test_a_change_outside_the_paths_skips(self) -> None:
        self.commit("docs/guide.md")
        self.assertEqual(self.run_script("pull_request")[0], "run=false\n")

    def test_a_change_inside_the_paths_runs(self) -> None:
        self.commit("docs/guide.md", "crates/nexus-protocol/src/lib.rs")
        output, stdout = self.run_script("merge_group")
        self.assertEqual(output, "run=true\n")
        self.assertIn("crates/nexus-protocol/src/lib.rs", stdout)

    def test_a_push_runs_without_a_diff(self) -> None:
        self.commit("docs/guide.md")
        self.assertEqual(self.run_script("push")[0], "run=true\n")

    # The checks must never be skipped on a decision that could not be made.
    def test_a_base_git_cannot_find_runs(self) -> None:
        self.commit("docs/guide.md")
        self.assertEqual(self.run_script("pull_request", base="0" * 40)[0], "run=true\n")

    def test_empty_patterns_run(self) -> None:
        self.commit("docs/guide.md")
        self.assertEqual(self.run_script("pull_request", patterns="")[0], "run=true\n")


class TouchesTest(unittest.TestCase):
    def test_a_commit_git_cannot_diff_touches(self) -> None:
        failed = subprocess.CompletedProcess([], 128, "", "bad revision")
        not_utf8 = UnicodeDecodeError("utf-8", b"\xff", 0, 1, "invalid start byte")
        for answer in ({"return_value": failed}, {"side_effect": subprocess.TimeoutExpired("git", 120)},
                       {"side_effect": not_utf8}):
            with mock.patch.object(ci_changed, "git", **answer):
                self.assertTrue(ci_changed.touches("a" * 40, ["crates/**"]))


# A workspace where the CLI builds `used` (and `shared` through it), not `unused`.
WORKSPACE = {
    "Cargo.toml": '[workspace]\nmembers = ["apps/cli", "crates/*"]\n',
    "apps/cli/Cargo.toml": '[package]\nname = "cli"\n[dependencies]\nused = { path = "../../crates/used" }\n',
    "crates/used/Cargo.toml": '[package]\nname = "used"\n[dependencies]\nshared = { path = "../shared" }\n',
    "crates/shared/Cargo.toml": '[package]\nname = "shared"\n',
    "crates/unused/Cargo.toml": '[package]\nname = "unused"\n',
}
# As cli.yml sets them: root files and manifests in CI_PATHS, the CLI's folder in CI_CARGO_CLOSURE.
CLI_PATHS = "Cargo.toml Cargo.lock crates/*/Cargo.toml"
CLOSURE = {"CI_CARGO_CLOSURE": "apps/cli"}
PUSH_DIFFS = {**CLOSURE, "CI_PUSH_DIFFS": "true"}


class ClosureTest(Repo):
    """With CI_CARGO_CLOSURE the paths follow the CLI's dependencies, read from the changed tree."""

    def setUp(self) -> None:
        super().setUp()
        self.write(WORKSPACE)
        self.base = git(self.repo, "rev-parse", "HEAD")

    def decide(self, event: str = "pull_request", base: str | None = None,
               settings: dict[str, str] = CLOSURE) -> tuple[str, str]:
        return self.run_script(event, base=base, patterns=CLI_PATHS, settings=settings)

    def test_a_crate_the_cli_builds_runs(self) -> None:
        self.commit("crates/shared/src/lib.rs")
        self.assertEqual(self.decide()[0], "run=true\n")

    def test_a_crate_the_cli_does_not_build_skips(self) -> None:
        self.commit("crates/unused/src/lib.rs")
        self.assertEqual(self.decide()[0], "run=false\n")

    def test_a_change_only_in_the_second_closure_runs(self) -> None:
        self.commit("crates/unused/src/lib.rs")
        output, stdout = self.decide(settings={"CI_CARGO_CLOSURE": "apps/cli\tcrates/unused"})
        self.assertEqual(output, "run=true\n")
        self.assertIn("changed files match: crates/unused/src/lib.rs", stdout)

    def test_a_manifest_runs(self) -> None:
        self.write({"crates/unused/Cargo.toml": WORKSPACE["crates/unused/Cargo.toml"] + 'version = "0.2.0"\n'})
        self.assertEqual(self.decide()[0], "run=true\n")

    # The closure is the changed tree's: a crate the change makes the CLI build is in it.
    def test_a_new_dependency_runs_its_crate(self) -> None:
        cli = WORKSPACE["apps/cli/Cargo.toml"] + 'unused = { path = "../../crates/unused" }\n'
        self.write({"apps/cli/Cargo.toml": cli, "crates/unused/src/lib.rs": "// built by the cli now\n"})
        output, stdout = self.run_script("merge_group", patterns="", settings=CLOSURE)
        self.assertEqual(output, "run=true\n")
        self.assertIn("crates/unused/src/lib.rs", stdout)

    def test_a_closure_it_cannot_read_runs(self) -> None:
        self.commit("crates/unused/src/lib.rs")
        self.assertEqual(self.decide(settings={"CI_CARGO_CLOSURE": "apps/cli apps/gone"})[0], "run=true\n")

    def test_a_push_that_diffs_skips_outside_the_closure(self) -> None:
        self.commit("crates/unused/src/lib.rs")
        self.assertEqual(self.decide("push", settings=PUSH_DIFFS)[0], "run=false\n")

    # A push that creates a branch has `before` all zeros; after a force push it may name a commit no one can fetch.
    def test_a_push_without_a_before_runs(self) -> None:
        self.commit("crates/unused/src/lib.rs")
        self.assertEqual(self.decide("push", base="0" * 40, settings=PUSH_DIFFS)[0], "run=true\n")


def pull(draft: bool, *labels: str) -> dict[str, Any]:
    return {"number": 7, "draft": draft, "labels": [{"name": name} for name in labels]}


class DraftTest(unittest.TestCase):
    """Whether the tests are deferred: only when the event and the API both say so."""

    def deferred(self, event_pull: Any, live: Any, event: str = "pull_request") -> bool:
        self.reads: list[int] = []

        def api(number: int) -> Any:
            self.reads.append(number)
            if isinstance(live, Exception):
                raise live
            return live
        return ci_changed.draft_decision(event, {"pull_request": event_pull}, api)[0]

    def test_a_draft_defers_the_tests(self) -> None:
        self.assertTrue(self.deferred(pull(True, "bug"), pull(True, "bug")))
        self.assertEqual(self.reads, [7])

    def test_a_ready_pull_request_or_the_label_runs_them(self) -> None:
        for ready in (pull(False), pull(True, "bug", "full-ci")):
            self.assertFalse(self.deferred(ready, pull(True)))
            self.assertEqual(self.reads, [])

    # A re-run, or a late event, still calls the pull request a draft.
    def test_an_event_that_is_out_of_date_runs_them(self) -> None:
        self.assertFalse(self.deferred(pull(True), pull(False)))
        self.assertFalse(self.deferred(pull(True), pull(True, "full-ci")))

    def test_a_pull_request_it_cannot_read_runs_them(self) -> None:
        self.assertFalse(self.deferred(pull(True), OSError("no answer")))
        self.assertFalse(self.deferred(pull(True), {"message": "Not Found"}))

    def test_the_merge_queue_and_a_push_run_them(self) -> None:
        self.assertFalse(self.deferred(pull(True), pull(True), event="merge_group"))
        self.assertFalse(self.deferred(pull(True), pull(True), event="push"))


if __name__ == "__main__":
    unittest.main()
