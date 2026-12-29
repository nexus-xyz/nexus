"""Tests for platform_changed.py: which system's tests a pull request runs."""

from __future__ import annotations

import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

SCRIPT = Path(__file__).resolve().parent / "platform_changed.py"

LIB = """\
#![cfg_attr(windows, windows_subsystem = "windows")]
#[cfg(windows)]
fn before() {
    work();
}
#[cfg(any(
    target_os = "macos",
    target_os = "ios"
))]
mod apple;
#[cfg(windows)]
#[path = "shell/conpty.rs"]
mod pty;
mod plain;

/// Opens it.
#[cfg(target_os = "windows")]
#[must_use]
pub fn open(
    name: &str,
) -> bool {
    let shared = 1;

    name.is_empty()
}

pub fn close() -> u32 {
    let first = 1;
    #[cfg(windows)]
    let second = 2;
    let third = 3;
    if cfg!(target_os = "macos") {
        let fourth = 4;
    } else {
        let fifth = 5;
    }
    #[cfg(unix)]
    let sixth = 6;
    #[cfg(not(any(target_os = "macos", windows)))]
    let seventh = 7;
    #[cfg(any(test, not(target_os = "linux")))]
    #[allow(
        dead_code,
        reason = "read on some systems"
    )]
    let eighth = 8;
    first
}
"""
FILES = {
    "crates/a/src/lib.rs": LIB,
    "crates/a/src/apple.rs": "mod window;\n",
    "crates/a/src/apple/window.rs": "fn draw() {}\n",
    "crates/a/src/shell/conpty.rs": "fn spawn() {}\n",
    "crates/a/src/plain.rs": "fn plain() {}\n",
    "crates/a/Cargo.toml": '[dependencies]\nserde = "1"\n\n[target.\'cfg(windows)\'.dependencies]\nwinapi = "0.3"\n',
    "vendor/gpui_platform_macos/src/window.rs": "fn window() {}\n",
    "apps/web/src/lib.rs": "#[cfg(windows)]\nfn web() {}\n",
}


class PlatformTest(unittest.TestCase):
    def setUp(self) -> None:
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.repo = Path(tmp.name)
        self.git("init", "-q", "-b", "main")
        self.git("config", "user.email", "ci@example.com")
        self.git("config", "user.name", "ci")
        for name, text in FILES.items():
            path = self.repo / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(text)
        self.commit()

    def git(self, *args: str) -> None:
        subprocess.run(["git", "-C", str(self.repo), *args], check=True, capture_output=True)

    def commit(self) -> None:
        self.git("add", "-A")
        self.git("commit", "-q", "-m", "change")

    def systems(self, base: str = "HEAD^1") -> set[str]:
        out = self.repo / ".git" / "output"
        out.write_text("")
        env = {k: v for k, v in os.environ.items() if not k.startswith(("CI_", "GITHUB_"))}
        env.update({"CI_PATHS": "crates/** vendor/**", "GITHUB_OUTPUT": str(out)})
        proc = subprocess.run([sys.executable, str(SCRIPT), base], cwd=self.repo, env=env, capture_output=True,
                              text=True, timeout=60)
        self.assertEqual(proc.returncode, 0, proc.stderr)
        self.unread = "cannot be read" in proc.stderr
        answers = dict(line.split("=") for line in out.read_text().splitlines())
        self.assertEqual(set(answers), {"macos", "windows"})
        return {system for system, answer in answers.items() if answer == "true"}

    def edit(self, old: str, new: str, file: str = "crates/a/src/lib.rs") -> set[str]:
        path = self.repo / file
        text = path.read_text()
        self.assertEqual(text.count(old), 1)
        path.write_text(text.replace(old, new))
        self.commit()
        systems = self.systems()
        self.assertFalse(self.unread)
        return systems

    def test_code_with_no_cfg_around_it_runs_no_system(self) -> None:
        self.assertEqual(self.edit("let third = 3", "let third = 33"), set())
        self.assertEqual(self.edit("plain()", "plainer()", "crates/a/src/plain.rs"), set())

    def test_code_that_linux_compiles_too_runs_no_system(self) -> None:
        self.assertEqual(self.edit("let sixth = 6", "let sixth = 66"), set())
        self.assertEqual(self.edit("let seventh = 7", "let seventh = 77"), set())

    def test_code_that_linux_does_not_compile_runs_every_other_system(self) -> None:
        self.assertEqual(self.edit("let eighth = 8", "let eighth = 88"), {"macos", "windows"})

    def test_the_line_below_a_cfg(self) -> None:
        self.assertEqual(self.edit("let second = 2", "let second = 22"), {"windows"})

    # The body, after a head of several lines and a blank line.
    def test_a_line_inside_an_item_with_a_cfg(self) -> None:
        self.assertEqual(self.edit("name.is_empty()", "!name.is_empty()"), {"windows"})

    def test_both_branches_of_a_cfg_condition(self) -> None:
        self.assertEqual(self.edit("let fourth = 4", "let fourth = 44"), {"macos"})
        self.assertEqual(self.edit("let fifth = 5", "let fifth = 55"), {"macos"})

    def test_a_cfg_of_several_lines(self) -> None:
        self.assertEqual(self.edit('"ios"', '"tvos"'), {"macos"})

    def test_a_cfg_with_features(self) -> None:
        self.assertEqual(self.edit("let third = 3;", '#[cfg(all(windows, feature = "a", not(feature = "b")))]\n    let third = 3;'),
                         {"windows"})

    def test_a_removed_line_below_a_cfg_that_stays(self) -> None:
        self.assertEqual(self.edit("    let shared = 1;\n", ""), {"windows"})

    def test_removed_code_is_read_in_the_base(self) -> None:
        self.assertEqual(self.edit("    #[cfg(windows)]\n    let second = 2;\n", ""), {"windows"})

    def test_a_file_whose_module_has_a_cfg(self) -> None:
        self.assertEqual(self.edit("draw()", "paint()", "crates/a/src/apple/window.rs"), {"macos"})

    def test_a_module_that_a_path_attribute_names(self) -> None:
        self.assertEqual(self.edit("spawn()", "start()", "crates/a/src/shell/conpty.rs"), {"windows"})

    def test_a_file_that_is_all_behind_a_cfg(self) -> None:
        self.assertEqual(self.edit("fn plain", "#![cfg(windows)]\n\nfn plain", "crates/a/src/plain.rs"), {"windows"})
        self.assertEqual(self.edit("plain()", "plainer()", "crates/a/src/plain.rs"), {"windows"})

    def test_a_dependency_of_one_system(self) -> None:
        self.assertEqual(self.edit('serde = "1"', 'serde = "2"', "crates/a/Cargo.toml"), set())
        self.assertEqual(self.edit('"0.3"', '"0.4"', "crates/a/Cargo.toml"), {"windows"})

    def test_a_platform_folder(self) -> None:
        self.assertEqual(self.edit("window()", "view()", "vendor/gpui_platform_macos/src/window.rs"), {"macos"})

    def test_a_file_outside_the_workflow_does_not_count(self) -> None:
        self.assertEqual(self.edit("web()", "page()", "apps/web/src/lib.rs"), set())

    # The tests must never be deferred on a decision that could not be made.
    def test_a_base_git_cannot_find_runs_both(self) -> None:
        self.assertEqual(self.systems(base="0" * 40), {"macos", "windows"})
        self.assertTrue(self.unread)


if __name__ == "__main__":
    unittest.main()
