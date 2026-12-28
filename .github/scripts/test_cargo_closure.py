"""Tests for cargo_closure.py. Run: python3 -m unittest discover -s .github/scripts -p 'test_*.py'"""

from __future__ import annotations

import fnmatch
import os
import re
import tempfile
import unittest
from pathlib import Path

import cargo_closure

REPO = Path(__file__).resolve().parents[2]


def write(root: Path, files: dict[str, str]) -> None:
    for name, text in files.items():
        path = root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text)


def crate(name: str, deps: str = "") -> str:
    return f'[package]\nname = "{name}"\nversion = "0.1.0"\n\n{deps}\n'


ROOT = """[workspace]
members = ["apps/cli", "crates/*"]

[workspace.dependencies]
inherited = { path = "crates/inherited" }
unused = { path = "crates/unused" }
"""


class ClosureTest(unittest.TestCase):
    """Builds a workspace in a temporary folder and computes the closure there, as ci_changed.py does in a checkout."""

    def setUp(self) -> None:
        self.tmp = tempfile.TemporaryDirectory()
        self.root = Path(self.tmp.name)
        self.cwd = os.getcwd()
        os.chdir(self.root)

    def tearDown(self) -> None:
        os.chdir(self.cwd)
        self.tmp.cleanup()

    def test_it_follows_every_dependency_kind_and_table(self) -> None:
        write(self.root, {
            "Cargo.toml": ROOT,
            "apps/cli/Cargo.toml": crate("cli", """
[dependencies]
inherited.workspace = true
optional = { path = "../../crates/optional", optional = true }
serde = "1"

[dev-dependencies]
dev = { path = "../../crates/dev" }

[build-dependencies]
build = { path = "../../crates/build" }

[target.'cfg(unix)'.dependencies]
unix = { path = "../../crates/unix" }
"""),
            "crates/inherited/Cargo.toml": crate("inherited", '[dependencies]\ndeep = { path = "../deep" }'),
            "crates/deep/Cargo.toml": crate("deep", '[dev-dependencies]\ndeep-dev = { path = "../deep-dev" }'),
            "crates/deep-dev/Cargo.toml": crate("deep-dev"),
            "crates/optional/Cargo.toml": crate("optional"),
            "crates/dev/Cargo.toml": crate("dev"),
            "crates/build/Cargo.toml": crate("build"),
            "crates/unix/Cargo.toml": crate("unix"),
            "crates/unused/Cargo.toml": crate("unused"),
        })
        self.assertEqual(cargo_closure.closure("apps/cli"), [
            "apps/cli", "crates/build", "crates/deep", "crates/deep-dev", "crates/dev", "crates/inherited",
            "crates/optional", "crates/unix",
        ])

    def test_a_patch_is_in_only_when_the_lock_reaches_it(self) -> None:
        write(self.root, {
            "Cargo.toml": ROOT + """
[patch.crates-io]
renamed = { package = "reached", path = "vendor/reached" }
other = { path = "vendor/other" }

[replace]
"replaced:1.0.0" = { path = "vendor/replaced" }
""",
            "apps/cli/Cargo.toml": crate("cli", '[dependencies]\nhttp = "1"'),
            "vendor/reached/Cargo.toml": crate("reached", '[dependencies]\nhelper = { path = "../helper" }'),
            "vendor/helper/Cargo.toml": crate("helper"),
            "vendor/other/Cargo.toml": crate("other"),
            "vendor/replaced/Cargo.toml": crate("replaced"),
            "Cargo.lock": """
[[package]]
name = "cli"
dependencies = ["http"]

[[package]]
name = "http"
source = "registry+https://github.com/rust-lang/crates.io-index"
dependencies = ["reached 0.1.0", "replaced"]

[[package]]
name = "reached"

[[package]]
name = "replaced"
""",
        })
        self.assertEqual(cargo_closure.closure("apps/cli"),
                         ["apps/cli", "vendor/helper", "vendor/reached", "vendor/replaced"])

    def test_a_dependency_without_a_manifest_raises(self) -> None:
        write(self.root, {
            "Cargo.toml": ROOT,
            "apps/cli/Cargo.toml": crate("cli", '[dependencies]\ngone = { path = "../../crates/gone" }'),
        })
        with self.assertRaises(OSError):
            cargo_closure.closure("apps/cli")


def push_paths() -> list[str]:
    """The push `paths:` of cli.yml, one flow list on one line."""
    line = next(line for line in (REPO / ".github/workflows/cli.yml").read_text().splitlines()
                if line.strip().startswith("paths: ["))
    return re.findall(r'"([^"]+)"', line)


def cli_paths() -> list[str]:
    """CI_PATHS in cli.yml: the folded lines under `CI_PATHS: >-`."""
    lines = (REPO / ".github/workflows/cli.yml").read_text().splitlines()
    start = next(i for i, line in enumerate(lines) if line.strip() == "CI_PATHS: >-")
    indent = len(lines[start]) - len(lines[start].lstrip())
    paths: list[str] = []
    for line in lines[start + 1:]:
        if len(line) - len(line.lstrip()) <= indent:
            break
        paths += line.split()
    return paths


def cli_closure() -> list[str]:
    cwd = os.getcwd()
    os.chdir(REPO)
    try:
        return cargo_closure.closure("apps/cli")
    finally:
        os.chdir(cwd)


class RealTreeTest(unittest.TestCase):
    """cli.yml against the real tree."""

    # A push to main starts `cli` only on its `paths:`, so they must cover every path the decision step runs on.
    def test_the_push_paths_cover_the_decision(self) -> None:
        push = push_paths()
        decided = cli_paths() + [f"{folder}/Cargo.toml" for folder in cli_closure()]
        self.assertEqual([p for p in decided if not any(fnmatch.fnmatchcase(p, q) for q in push)], [],
                         "add these to the push paths in cli.yml")

    # The CLI's crates read some files outside their folders (include_str!, fixtures, build.rs). A change to one of
    # them must run `cli`, so each must match CI_PATHS.
    def test_each_file_the_cli_crates_name_outside_the_closure_runs_cli(self) -> None:
        folders = cli_closure()
        patterns = cli_paths() + [f"{folder}/**" for folder in folders]
        literal = re.compile(r'"((?:\.\./)+[^"\s]+)"')
        missed = set()
        for folder in folders:
            for source in (REPO / folder).rglob("*.rs"):
                for name in literal.findall(source.read_text(errors="replace")):
                    # include_str! is relative to the source file, a CARGO_MANIFEST_DIR join to the crate.
                    for base in (source.parent, REPO / folder):
                        target = (base / name).resolve()
                        if target.is_file() and REPO in target.parents:
                            path = target.relative_to(REPO).as_posix()
                            if not any(fnmatch.fnmatchcase(path, p) for p in patterns):
                                missed.add(f"{path} (named in {source.relative_to(REPO)})")
        self.assertEqual(sorted(missed), [], "add these to CI_PATHS in cli.yml and its push paths")


if __name__ == "__main__":
    unittest.main()
