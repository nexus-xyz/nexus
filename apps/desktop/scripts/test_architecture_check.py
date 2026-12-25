"""Tests for architecture_check.py, on tiny temp trees. Run: python3 -m unittest apps/desktop/scripts/test_architecture_check.py"""

import contextlib
import io
import json
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import architecture_check as ac
import web_guard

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


def make_engine(files):
    root = Path(tempfile.mkdtemp())
    for rel, text in files.items():
        p = root / ac.ENGINE_SRC / rel
        p.parent.mkdir(parents=True, exist_ok=True)
        p.write_text(text)
    return root


def run(root, baseline, *args, engine=None):
    path = root / "baseline.json"
    if baseline is not None:
        path.write_text(json.dumps(baseline))
    out = io.StringIO()
    with contextlib.redirect_stdout(out):
        code = ac.main(list(args), desktop=root, baseline_path=path, root=engine or root)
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

    def test_view_assignments_count_only_workspace_files(self):
        root = make({
            "workspace/mod.rs": STRUCT,
            "workspace/nav.rs": "impl Workspace { fn set_view(&mut self) { self.view = 1; } }",
            "pages/assistant.rs": "impl Page { fn show(&mut self) { self.view = 2; } }",
        })
        counts, _ = ac.count(root)
        self.assertEqual(counts["direct_view_assignments"], 1)

    def test_env_names_skip_config_and_tests(self):
        root = make({
            "services/config.rs": 'const A: &str = "NEXUS_IN_CONFIG";',
            "workspace/a.rs": 'x("NEXUS_ONE"); y("NEXUS_ONE"); z("NEXUS_IN_CONFIG");',
            "workspace/b.rs": 'x("NEXUS_TWO");',
            "workspace/b_tests.rs": 'x("NEXUS_ONLY_TESTED");',
            "workspace/tests.rs": 'x("NEXUS_ALSO_TESTED");',
        })
        counts, _ = ac.count(root)
        self.assertEqual(counts["nexus_env_names"], 3)  # NEXUS_ONE, NEXUS_IN_CONFIG (read outside config), NEXUS_TWO

    def test_moving_a_read_into_config_lowers_the_count(self):
        before = make({"workspace/a.rs": 'x("NEXUS_ONE");'})
        after = make({"workspace/a.rs": "x(config::one());", "services/config.rs": 'const A: &str = "NEXUS_ONE";'})
        self.assertEqual(ac.count(before)[0]["nexus_env_names"], 1)
        self.assertEqual(ac.count(after)[0]["nexus_env_names"], 0)

    def test_new_items_ignore_line_shifts(self):
        old = {"v1_path_literals": [("/v1/a", "p.rs", 3)], "nexus_env_names": [("NEXUS_A", "p.rs", 1)]}
        now = {"v1_path_literals": [("/v1/a", "p.rs", 9), ("/v1/b", "p.rs", 10)], "nexus_env_names": [("NEXUS_A", "q.rs", 2)]}
        self.assertEqual(ac.new_items("v1_path_literals", now["v1_path_literals"], old), [("/v1/b", "p.rs", 10)])
        self.assertEqual(ac.new_items("nexus_env_names", now["nexus_env_names"], old), [])
        self.assertEqual(ac.new_items("v1_path_literals", now["v1_path_literals"], None), [])

    def test_growth_names_what_is_new(self):
        root = make({"workspace/mod.rs": STRUCT})
        counts, _ = ac.count(root)
        old = {k: [] for k in counts}
        old["workspace_fields"] = [("a", "apps/desktop/src/workspace/mod.rs", 5), ("b", "apps/desktop/src/workspace/mod.rs", 8)]
        orig = ac.base_items
        ac.base_items = lambda desktop, build: (old, {})
        try:
            code, out = run(root, {**counts, "workspace_fields": 2})
        finally:
            ac.base_items = orig
        self.assertEqual(code, 1)
        self.assertIn("mod.rs:", out)
        self.assertIn("new field `c` in Workspace", out)
        self.assertIn("raise the baseline in this PR", out)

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
        code, out = run(make({}), {**base, "engine_live_state_fields": 1, "engine_lib_lines": 3}, engine=engine)
        self.assertEqual((code, "went down" in out), (0, False), out)
        code, out = run(make({}), {**base, "engine_live_state_fields": 1, "engine_lib_lines": 2}, engine=engine)
        self.assertEqual(code, 1)
        self.assertIn("FAIL engine_lib_lines: 3, baseline 2", out)

    def test_update_leaves_the_engine_room_and_never_raises_its_limit(self):
        room = ac.ENGINE_ROOM["engine_lib_lines"]
        now = {"engine_lib_lines": 1000, "sync_calls": 5}
        self.assertEqual(ac.lowered(now, {}), {"engine_lib_lines": 1000 + room, "sync_calls": 5})
        self.assertEqual(ac.lowered(now, {"engine_lib_lines": 1001, "sync_calls": 4})["engine_lib_lines"], 1001)
        self.assertEqual(ac.lowered(now, {"engine_lib_lines": 9000})["engine_lib_lines"], 1000 + room)

    def test_split_readiness(self):
        root = make({
            "main.rs": "use gpui_kit::*;\npub(crate) use ui::{palette, tokens};\npub(crate) use services::paths;\n"
            "mod ui;\nmod services;\nmod frost;\nmod code;\nmod code_run;",
            "ui/a.rs": "fn f() { crate::paths::zoom(); crate::paths::zoom(); crate::palette::x(); crate::ui::b::y(); }",
            "ui/b.rs": "// crate::frost in a comment\nfn g() { crate::workspace::W::h(); crate::frost::shown(); }",
            "services/c.rs": "fn h() { crate::paths::x(); crate::tokens::y(); crate::gpui::App; crate::code_run::z(); }",
            "models/d.rs": "impl Workspace { fn i(&self) {} }\nfn j() { crate::paths::x(); crate::ui::z(); crate::code::k(); }",
        })
        report = ac.split_readiness(root)
        self.assertEqual(report["ui"]["imports"], {"frost": 1, "paths": 2})
        self.assertEqual(report["ui"]["workspace_uses"], 1)
        # ui's re-exported tokens is a lower layer, and `gpui` comes from a glob import, not an app module.
        self.assertEqual(report["services"]["imports"], {"code_run": 1})
        self.assertEqual(report["models"]["impl_workspace"], ["apps/desktop/src/models/d.rs"])
        # A lower layer (services' paths, ui) is allowed; the app's top level (code) is not.
        self.assertEqual(report["models"]["imports"], {"code": 1})

    def test_split_reads_a_feature_against_the_base_layers_not_other_features(self):
        root = make({
            "main.rs": "mod models;\nmod pages;\nmod side;\nmod code;",
            "side/a.rs": "fn f() { crate::models::m(); crate::side::b(); crate::pages::p(); crate::code::c(); }",
        })
        report = ac.split_readiness(root)
        self.assertEqual(report["side"]["imports"], {"code": 1, "pages": 1})
        self.assertNotIn("pages", report)

    def test_split_prints_and_passes_without_a_baseline(self):
        root = make({
            "main.rs": "mod ui;\nmod services;\nmod code_run;",
            "ui/a.rs": "fn f() {}",
            "services/b.rs": "fn g() { crate::code_run::x(); }",
        })
        code, out = run(root, None, "--split")
        self.assertEqual(code, 0)
        self.assertIn("src/ui: ready to move", out)
        self.assertIn("src/services: not ready", out)
        self.assertIn("code_run (1)", out)


WEB_YML = """on:
  push:
    paths: [{push}]
env:
  # A comment.
  CI_PATHS: >-
    {ci}
  OTHER: 1
"""
CRATES = ["apps/web", "crates/nexus-desktop-ui", "crates/nexus-rules", "crates/nexus-fake"]


def make_web(files=(), push=CRATES, ci=CRATES):
    """A repository with a browser app that draws one shared crate, which has a native half for Desktop."""
    root = Path(tempfile.mkdtemp())
    tree = {
        "Cargo.toml": '[workspace.dependencies]\nnexus-rules = { path = "crates/nexus-rules" }\n',
        "apps/web/Cargo.toml": """
[dependencies]
nexus-desktop-ui = { path = "../../crates/nexus-desktop-ui", default-features = false }
serde = "1"
[dev-dependencies]
nexus-fake = { path = "../../crates/nexus-fake" }
""",
        "apps/web/src/lib.rs": "fn start() {}\n",
        "apps/web/src/chat.rs": "// A comment.\n\nfn chat() {}\n#[cfg(test)]\nmod tests {\n    fn t() {}\n}\n",
        "apps/web/src/chat_tests.rs": "fn t() {}\n",
        "crates/nexus-desktop-ui/Cargo.toml": """
[features]
default = ["native"]
native = ["dep:nexus-workbench"]
[dependencies]
nexus-rules.workspace = true
nexus-workbench = { path = "../nexus-workbench", optional = true }
[target.'cfg(not(target_family = "wasm"))'.dependencies]
nexus-host = { path = "../nexus-host" }
""",
        "crates/nexus-desktop-ui/src/lib.rs": "fn draw() {}\n",
        "crates/nexus-desktop-ui/src/platform.rs": '#[cfg(target_family = "wasm")]\nfn open() {}\n',
        ".github/workflows/web.yml": WEB_YML.format(
            push=", ".join(f'"{c}/**"' for c in push), ci=" ".join(f"{c}/**" for c in ci)
        ),
    }
    tree |= {f"crates/{c}/Cargo.toml": "" for c in ["nexus-rules", "nexus-fake", "nexus-workbench", "nexus-host"]}
    for rel, text in (tree | dict(files)).items():
        p = root / rel
        p.parent.mkdir(parents=True, exist_ok=True)
        p.write_text(text)
    return root


def run_web(root, *args, screen=1, branches=0):
    """`screen`: the most lines of screen code the web app may have."""
    old, ac.base_items = ac.base_items, lambda desktop, build: None
    try:
        web_guard.write_limits(root / web_guard.LINES_FILE, {"chat.rs": screen - web_guard.SPARE})
        return run(root, BASELINE | {"screen_platform_branches": branches}, *args)
    finally:
        ac.base_items = old


BASELINE = dict.fromkeys([k for k in ac.ADVICE if k not in web_guard.ADVICE], 0)


@unittest.skipUnless(web_guard.tomllib, "needs Python 3.11 or newer")
class WebTests(unittest.TestCase):
    def test_a_shared_screen_passes(self):
        code, out = run_web(make_web())
        self.assertEqual((code, "FAIL" in out), (0, False), out)

    def test_a_new_web_screen_fails(self):
        code, out = run_web(make_web({"apps/web/src/inbox.rs": "fn inbox() {}\n"}))
        self.assertEqual(code, 1)
        self.assertIn("FAIL web_screen_lines: 2, baseline 1", out)
        self.assertIn("Put the screen in a shared crate", out)

    def test_browser_only_files_are_free_until_they_draw(self):
        self.assertEqual(run_web(make_web({"apps/web/src/gateway.rs": "fn fetch() {}\n" * 50}))[0], 0)
        self.assertEqual(run_web(make_web({"apps/web/src/gateway.rs": "fn f() { div() }\n"}))[0], 1)
        # Only at the top of src: a screen's own `platform.rs` is not the browser's.
        self.assertEqual(run_web(make_web({"apps/web/src/chat/platform.rs": "fn f() {}\n"}))[0], 1)

    def test_a_native_crate_in_the_browser_build_fails_with_the_way_in(self):
        for name, files in {
            "direct": {"crates/nexus-rules/Cargo.toml": '[dependencies]\nnexus-workbench = { path = "../nexus-workbench" }\n'},
            "wasm table": {
                "crates/nexus-rules/Cargo.toml": "[target.'cfg(any(unix, all(target_arch = \"wasm32\", not(windows))))'.dependencies]\n"
                'nexus-workbench = { path = "../nexus-workbench" }\n'
            },
        }.items():
            with self.subTest(name):
                code, out = run_web(make_web(files))
                self.assertEqual(code, 1)
                self.assertIn("nexus-workbench < nexus-rules < nexus-desktop-ui < apps/web", out)
                self.assertIn("builds for the browser", out)
                self.assertNotIn("FAIL web.yml", out)  # the way out is to move code, not to list the crate

    def test_a_feature_that_brings_a_native_crate_fails(self):
        web = '[dependencies]\nnexus-desktop-ui = { path = "../../crates/nexus-desktop-ui" }\n'
        self.assertIn("nexus-workbench < nexus-desktop-ui < apps/web", run_web(make_web({"apps/web/Cargo.toml": web}))[1])

    def test_a_feature_passed_on_later_is_followed(self):
        root = make_web({
            "apps/web/Cargo.toml": """
[features]
default = ["more"]
more = ["nexus-desktop-ui/native"]
[dependencies]
nexus-desktop-ui = { path = "../../crates/nexus-desktop-ui", default-features = false }
"""
        })
        self.assertIn("crates/nexus-workbench", web_guard.browser_build(root))

    def test_a_target_branch_in_a_shared_screen_fails(self):
        for line in ['#[cfg(target_arch = "wasm32")]', 'if cfg!(not(target_family = "wasm")) {}']:
            with self.subTest(line):
                code, out = run_web(make_web({"crates/nexus-desktop-ui/src/list.rs": f"fn a() {{}}\n{line}\n"}))
                self.assertEqual(code, 1)
                self.assertIn("FAIL screen_platform_branches: 1, baseline 0", out)
                self.assertIn("src/platform.rs", out)

    def test_a_crate_missing_from_either_list_fails(self):
        less = [c for c in CRATES if c != "crates/nexus-rules"]
        code, out = run_web(make_web(push=less))
        self.assertEqual(code, 1)
        self.assertIn('"crates/nexus-rules/**"', out)
        self.assertNotIn("`CI_PATHS` misses", out)
        code, out = run_web(make_web(ci=less))
        self.assertEqual(code, 1)
        self.assertIn("`CI_PATHS` misses 1 crate(s)", out)
        self.assertNotIn("`push` misses", out)

    def test_lists_that_cannot_be_read_fail(self):
        code, out = run_web(make_web({".github/workflows/web.yml": "on: push\n"}))
        self.assertEqual((code, out.count("misses 4 crate(s)")), (1, 2))

    def test_update_lowers_the_web_limits_and_never_raises_the_sum(self):
        was = {"#7, a new screen": 30, "chat.rs": 9, "old.rs": 4}
        now = {"apps/web/src/chat.rs": 10, "apps/web/src/new.rs": 2}
        self.assertEqual(web_guard.lowered_limits(now, was), {"#7, a new screen": 30, "chat.rs": 10, "new.rs": 2})
        self.assertEqual(web_guard.lowered_limits(now | {"apps/web/src/new.rs": 4}, was), was)

    def test_a_screen_that_left_the_web_app_asks_for_a_lower_limit(self):
        self.assertIn("Note: web_screen_lines went down", run_web(make_web(), screen=100)[1])
        self.assertNotIn("Note:", run_web(make_web(), screen=30)[1])
        root = make_web()
        self.assertEqual(run_web(root, "--update", screen=100)[0], 0)
        self.assertEqual(web_guard.read_limits(root / web_guard.LINES_FILE), {"chat.rs": 1})

    def test_two_pull_requests_change_neighboring_files_without_a_conflict(self):
        folder = Path(tempfile.mkdtemp())
        base = {"a.rs": 10, "b.rs": 10, "c.rs": 10}
        for name, change in {"base": {}, "ours": {"a.rs": 5}, "theirs": {"b.rs": 3}}.items():
            web_guard.write_limits(folder / name, base | change)
        done = subprocess.run(["git", "merge-file", "ours", "base", "theirs"], cwd=folder)
        self.assertEqual(done.returncode, 0)
        self.assertEqual(web_guard.read_limits(folder / "ours"), {"a.rs": 5, "b.rs": 3, "c.rs": 10})


if __name__ == "__main__":
    unittest.main()
