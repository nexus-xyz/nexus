"""Exercise leak_gate.tree with a Git checkout and file-local stand-ins for the scanners."""

import io
import subprocess
import tempfile
import unittest
from contextlib import redirect_stdout
from pathlib import Path
from unittest import mock

import leak_gate as gate


class Tree(unittest.TestCase):
    def setUp(self) -> None:
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.repo = Path(tmp.name) / "repo"
        self.repo.mkdir()
        self.enterContext(mock.patch.object(gate, "ROOT", self.repo))
        self.git("init", "-q")
        self.git("config", "user.name", "ci")
        self.git("config", "user.email", "ci@example.com")
        self.base = self.commit("unchanged.rs", "edited.rs", "old.txt", "deleted.ts")

    def git(self, *args: str) -> str:
        return subprocess.run(["git", *args], cwd=self.repo, capture_output=True, text=True, check=True).stdout.strip()

    def commit(self, *files: str) -> str:
        for name in files:
            path = self.repo / name
            path.parent.mkdir(parents=True, exist_ok=True)
            with path.open("a") as out:
                out.write(f"{name}\n")
        self.git("add", "-A")
        self.git("commit", "-qm", "change")
        return self.git("rev-parse", "HEAD")

    def test_only_semgrep_uses_changed_files(self) -> None:
        (self.repo / "old.txt").rename(self.repo / "renamed file.ts")
        (self.repo / "deleted.ts").unlink()
        self.commit("edited.rs", "src/new.ts")
        seen = {}

        def scan(source, config, *_):
            seen[config.name] = {p.relative_to(source).as_posix() for p in source.rglob("*") if p.is_file()}
            return []

        def semgrep(source):
            scan(source, Path("semgrep"))
            return [
                {"tool": "semgrep", "rule": "rust-permissive-default", "file": str(source / "edited.rs"), "line": 1}
            ]

        with (
            mock.patch.object(gate, "need"),
            mock.patch.object(gate, "semgrep", semgrep),
            mock.patch.object(gate, "gitleaks", scan),
            mock.patch.object(gate, "trufflehog", lambda source: scan(source, Path("trufflehog"))),
        ):
            with redirect_stdout(io.StringIO()) as summary:
                self.assertEqual(gate.tree(None, self.base), 1)
            self.assertIn("`edited.rs`", summary.getvalue())
        changed = {"edited.rs", "renamed file.ts", "src/new.ts"}
        self.assertEqual(seen["semgrep"], changed)
        for tool in ("gitleaks.toml", "blocklist.toml", "trufflehog"):
            self.assertEqual(seen[tool], changed | {"unchanged.rs"})

    def test_unknown_base_scans_everything(self) -> None:
        for base in (None, "", "invalid", "0" * 40):
            with self.subTest(base=base):
                self.assertEqual(gate.semgrep_source(self.repo, base), self.repo)

    def test_scan_inputs_force_full_tree_even_on_deletion(self) -> None:
        for name in (
            ".github/oss-leak-gate/semgrep.yml",
            ".github/workflows/leak-gate.yml",
            ".github/scripts/leak_gate.py",
        ):
            with self.subTest(name=name):
                base = self.git("rev-parse", "HEAD")
                added = self.commit(name)
                self.assertEqual(gate.semgrep_source(self.repo, base), self.repo)
                (self.repo / name).unlink()
                self.commit()
                self.assertEqual(gate.semgrep_source(self.repo, added), self.repo)
