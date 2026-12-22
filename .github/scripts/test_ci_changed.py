"""Tests for ci_changed.py. Run: python3 -m unittest discover -s .github/scripts -p 'test_*.py'"""

from __future__ import annotations

import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

SCRIPT = Path(__file__).resolve().parent / "ci_changed.py"
PATTERNS = "apps/cli/** crates/** Cargo.lock"


def git(repo: Path, *args: str) -> str:
    return subprocess.run(["git", "-C", str(repo), *args], capture_output=True, text=True, check=True).stdout.strip()


class CiChangedTest(unittest.TestCase):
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

    def run_script(self, event: str, base: str | None = None, patterns: str = PATTERNS) -> tuple[str, str]:
        out = Path(self.tmp.name) / "output"
        out.write_text("")
        env = {**os.environ, "GITHUB_EVENT_NAME": event, "CI_PATHS": patterns, "GITHUB_OUTPUT": str(out)}
        proc = subprocess.run([sys.executable, str(SCRIPT), base or self.base], cwd=self.repo, env=env,
                              capture_output=True, text=True, timeout=60)
        self.assertEqual(proc.returncode, 0, proc.stderr)
        return out.read_text(), proc.stdout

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


if __name__ == "__main__":
    unittest.main()
