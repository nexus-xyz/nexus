"""Tests for architecture_check.py, on tiny temp trees. Run: python3 -m unittest apps/desktop/scripts/test_architecture_check.py"""

import contextlib
import io
import json
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import architecture_check as ac

STRUCT = """
// pub struct Workspace { not_this: u8 }
#[derive(Default)]
pub struct Workspace {
    /// A doc comment.
    #[cfg(test)]
    a: Option<u8>,
    pub(crate) b: HashMap<
        String,
        Vec<u8>,
    >,
    c: (u8,
        u8),
}
impl Workspace {}
"""


def make(files):
    root = Path(tempfile.mkdtemp())
    for rel, text in files.items():
        p = root / "src" / rel
        p.parent.mkdir(parents=True, exist_ok=True)
        p.write_text(text)
    return root


def run(root, baseline, *args):
    path = root / "baseline.json"
    if baseline is not None:
        path.write_text(json.dumps(baseline))
    out = io.StringIO()
    with contextlib.redirect_stdout(out):
        code = ac.main(list(args), desktop=root, baseline_path=path)
    return code, out.getvalue()


class Tests(unittest.TestCase):
    def test_counts(self):
        root = make({
            "workspace/mod.rs": STRUCT,
            "workspace/other.rs": 'impl Workspace { fn f(&mut self) { self.sync_x(); self.view = 1; if self.view == 2 {} let _ = "/v1/a"; } }',
            "main.rs": 'const A: &str = "NEXUS_FOO"; // NEXUS_BAR\nlet u = "https://x/v1/y";',
        })
        counts, violations = ac.count(root)
        self.assertEqual(counts["workspace_fields"], 3)
        self.assertEqual(counts["impl_workspace_files"], 2)
        self.assertEqual(counts["sync_calls"], 1)
        self.assertEqual(counts["direct_view_assignments"], 1)
        self.assertEqual(counts["v1_path_literals"], 1)
        self.assertEqual(counts["nexus_env_names"], 1)
        self.assertEqual(counts["top_level_modules"], 1)
        self.assertEqual(violations, [])

    def test_layer_violation(self):
        root = make({"ui/button.rs": "use std::fmt;\nuse crate::workspace::Workspace;\n", "models/m.rs": "use crate::ui::X;"})
        _, violations = ac.count(root)
        self.assertEqual(len(violations), 1)
        self.assertTrue(violations[0].endswith("ui/button.rs:2"), violations)

    def test_ratchet_up_fails_down_passes(self):
        root = make({"workspace/mod.rs": STRUCT})
        counts, _ = ac.count(root)
        code, out = run(root, {**counts, "workspace_fields": 2})
        self.assertEqual(code, 1)
        self.assertIn("ARCHITECTURE.md", out)
        code, out = run(root, {**counts, "workspace_fields": 4})
        self.assertEqual(code, 0)
        self.assertIn("--update", out)

    def test_update_writes_baseline(self):
        root = make({"workspace/mod.rs": STRUCT})
        code, _ = run(root, None, "--update")
        self.assertEqual(code, 0)
        self.assertEqual(json.loads((root / "baseline.json").read_text())["workspace_fields"], 3)


if __name__ == "__main__":
    unittest.main()
