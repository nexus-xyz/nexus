"""Tests for architecture_check.py, on tiny temp trees. Run: python3 -m unittest discover -s .github/scripts -p 'test_architecture_check.py'"""

import contextlib
import io
import json
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import architecture_check as ac


def make(files):
    root = Path(tempfile.mkdtemp())
    for rel, text in files.items():
        p = root / "src" / rel
        p.parent.mkdir(parents=True, exist_ok=True)
        p.write_text(text)
    return root


def make_engine(files):
    root = Path(tempfile.mkdtemp())
    for rel, text in files.items():
        p = root / ac.ENGINE_SRC / rel
        p.parent.mkdir(parents=True, exist_ok=True)
        p.write_text(text)
    return root


def run(root, baseline, *args):
    path = root / "baseline.json"
    if baseline is not None:
        path.write_text(json.dumps(baseline))
    out = io.StringIO()
    with contextlib.redirect_stdout(out):
        code = ac.main(list(args), root=root, baseline_path=path)
    return code, out.getvalue()


class Tests(unittest.TestCase):
    def test_new_items_ignore_line_shifts(self):
        old = {"engine_live_state_fields": [("a", "p.rs", 3)]}
        now = {"engine_live_state_fields": [("a", "p.rs", 9), ("b", "p.rs", 10)]}
        self.assertEqual(
            ac.new_items("engine_live_state_fields", now["engine_live_state_fields"], old),
            [("b", "p.rs", 10)],
        )
        self.assertEqual(ac.new_items("engine_live_state_fields", now["engine_live_state_fields"], None), [])

    def test_growth_names_what_is_new(self):
        root = make_engine({"lib.rs": "struct LiveState {\n    a: u8,\n    b: u8,\n    c: u8,\n}\n"})
        items = ac.engine_items(root)
        counts = {k: len(v) for k, v in items.items()} | {"engine_lib_lines": ac.engine_lib_lines(root)}
        old = {k: [] for k in counts}
        old["engine_live_state_fields"] = [
            ("a", "crates/nexus-workbench/src/lib.rs", 2),
            ("b", "crates/nexus-workbench/src/lib.rs", 3),
        ]
        orig = ac.base_items
        ac.base_items = lambda root: old
        try:
            code, out = run(root, {**counts, "engine_live_state_fields": 2})
        finally:
            ac.base_items = orig
        self.assertEqual(code, 1)
        self.assertIn("lib.rs:", out)
        self.assertIn("new field `c` in LiveState", out)
        self.assertIn("raise the baseline in this PR", out)

    def test_ratchet_up_fails_down_passes(self):
        root = make_engine({"lib.rs": "struct LiveState {\n    a: u8,\n}\n"})
        items = ac.engine_items(root)
        counts = {k: len(v) for k, v in items.items()} | {"engine_lib_lines": ac.engine_lib_lines(root)}
        code, out = run(root, {**counts, "engine_live_state_fields": 0})
        self.assertEqual(code, 1)
        self.assertIn("Group a feature's run state in its own struct", out)
        code, out = run(root, {**counts, "engine_live_state_fields": 4})
        self.assertEqual(code, 0)
        self.assertIn("--update", out)

    def test_update_writes_baseline(self):
        root = make_engine({"lib.rs": "struct LiveState {\n    a: u8,\n}\n"})
        code, _ = run(root, None, "--update")
        self.assertEqual(code, 0)
        baseline = json.loads((root / "baseline.json").read_text())
        self.assertEqual(baseline["engine_live_state_fields"], 1 + ac.ENGINE_ROOM["engine_live_state_fields"])
        self.assertEqual(baseline["engine_inner_fields"], ac.ENGINE_ROOM["engine_inner_fields"])
        self.assertEqual(baseline["engine_impl_files"], ac.ENGINE_ROOM["engine_impl_files"])
        self.assertEqual(baseline["engine_lib_lines"], 3 + ac.ENGINE_ROOM["engine_lib_lines"])

    def test_engine_counts(self):
        root = make_engine({
            "lib.rs": "struct LiveState {\n    /// a: b\n    a: u8,\n    b: Vec<(u8, u8)>,\n}\n"
            "struct Inner {\n    #[cfg(test)]\n    c: u8,\n}\nimpl Workbench {}\nimpl Workbench {}\n",
            "cloud.rs": "struct Inner {\n    d: u8,\n}\nimpl crate::Workbench {}\n",
            "ledger.rs": "impl Ledger for Workbench {}\n",
            "queue_tests.rs": "impl Workbench {}\n",
            "core_test.rs": "impl Workbench {}\n",
            "queue/tests/a.rs": "impl Workbench {}\n",
        })
        items = ac.engine_items(root)
        self.assertEqual([i[0] for i in items["engine_live_state_fields"]], ["a", "b"])
        self.assertEqual([i[0] for i in items["engine_inner_fields"]], ["c"])
        self.assertEqual([i[0] for i in items["engine_impl_files"]], ["cloud.rs", "lib.rs"])
        self.assertEqual(ac.engine_lib_lines(root), 11)

    def test_engine_growth_past_its_limit_fails(self):
        engine = make_engine({"lib.rs": "struct LiveState {\n    a: u8,\n}\n"})
        base = dict.fromkeys(ac.ADVICE, 0)
        code, out = run(engine, {**base, "engine_live_state_fields": 1, "engine_lib_lines": 3})
        self.assertEqual((code, "went down" in out), (0, False), out)
        code, out = run(engine, {**base, "engine_live_state_fields": 1, "engine_lib_lines": 2})
        self.assertEqual(code, 1)
        self.assertIn("FAIL engine_lib_lines: 3, baseline 2", out)

    def test_update_leaves_the_engine_room_and_never_raises_its_limit(self):
        room = ac.ENGINE_ROOM["engine_lib_lines"]
        now = {"engine_lib_lines": 1000, "engine_live_state_fields": 5}
        self.assertEqual(
            ac.lowered(now, {}),
            {
                "engine_lib_lines": 1000 + room,
                "engine_live_state_fields": 5 + ac.ENGINE_ROOM["engine_live_state_fields"],
            },
        )
        self.assertEqual(
            ac.lowered(now, {"engine_lib_lines": 1001, "engine_live_state_fields": 6}),
            {"engine_lib_lines": 1001, "engine_live_state_fields": 6},
        )
        self.assertEqual(
            ac.lowered(now, {"engine_lib_lines": 9000, "engine_live_state_fields": 9000}),
            {
                "engine_lib_lines": 1000 + room,
                "engine_live_state_fields": 5 + ac.ENGINE_ROOM["engine_live_state_fields"],
            },
        )

    def test_desktop_tree_is_ignored(self):
        root = make({
            "main.rs": 'const A: &str = "NEXUS_FOO"; let _ = "/v1/a";',
            "ui/button.rs": "use crate::workspace::Workspace;\n",
            "workspace/mod.rs": "pub struct Workspace { a: u8 }\nimpl Workspace { fn f(&mut self) { self.view = 1; } }\n",
        })
        base = dict.fromkeys(ac.ADVICE, 0)
        code, out = run(root, base)
        self.assertEqual(code, 0, out)
        self.assertNotIn("workspace_fields", out)
        self.assertNotIn("layer rule", out)


if __name__ == "__main__":
    unittest.main()
