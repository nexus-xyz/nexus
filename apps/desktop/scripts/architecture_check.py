#!/usr/bin/env python3
"""A ratchet for the desktop app's architecture: some counts may only go down, and some imports are not allowed.

    python3 apps/desktop/scripts/architecture_check.py            # compare with architecture_baseline.json
    python3 apps/desktop/scripts/architecture_check.py --update   # rewrite the baseline (after a count went down)

Counts, taken from the `.rs` files under `apps/desktop/src` (comments are stripped first, `target/` is skipped):

  workspace_fields         fields of `pub struct Workspace` in src/workspace/mod.rs
  impl_workspace_files     files with an `impl Workspace` block
  v1_path_literals         `"/v1/` string literals (HTTP paths spelled out in place)
  nexus_env_names          distinct `NEXUS_*` names anywhere in the code (read, set or listed)
  sync_calls               `self.sync_*(` calls
  direct_view_assignments  `self.view = ` assignments
  top_level_modules        `.rs` files directly in src/

A count above its baseline fails the check. A count below it only prints a note: the ratchet blocks growth, never
cleanup. Layer rules apply to the folders that exist (`src/ui`, `src/services`, `src/models`) and print `path:line`.
Standard library only.
"""

from __future__ import annotations

import argparse
import json
import re
import sys
from pathlib import Path

DESKTOP = Path(__file__).resolve().parent.parent
BASELINE = Path(__file__).resolve().parent / "architecture_baseline.json"

# Where the code should go instead, printed when a count grows.
ADVICE = {
    "workspace_fields": "Add state to its own model or view, not to Workspace. See apps/desktop/ARCHITECTURE.md.",
    "impl_workspace_files": "Put the behavior on the model or view that owns it, not in another `impl Workspace` file. See apps/desktop/ARCHITECTURE.md.",
    "v1_path_literals": "Keep HTTP paths in the backend client, not spelled out at the call site. See apps/desktop/ARCHITECTURE.md.",
    "nexus_env_names": "Read environment settings in one place (the settings module) and pass values in. See apps/desktop/ARCHITECTURE.md.",
    "sync_calls": "Let the model that owns the data update its views itself, rather than Workspace calling sync_*. See apps/desktop/ARCHITECTURE.md.",
    "direct_view_assignments": "Change the view through the model or view that owns it, not by assigning `self.view`. See apps/desktop/ARCHITECTURE.md.",
    "top_level_modules": "Put new code in the folder of the feature it belongs to, not next to main.rs. See apps/desktop/ARCHITECTURE.md.",
}

# folder under src/ -> `crate::` paths its files must not reach into.
LAYERS = {
    "ui": ["workspace", "pages", "side", "services", "models", "features"],
    "services": ["workspace", "features", "pages", "side"],
    "models": ["workspace", "features", "pages", "side"],
}


def strip_comment(line: str) -> str:
    """Cut a `//` comment off a line, leaving `//` inside a string literal alone."""
    in_str = False
    i = 0
    while i < len(line):
        c = line[i]
        if in_str and c == "\\":
            i += 2
            continue
        if c == '"':
            in_str = not in_str
        elif not in_str and line.startswith("//", i):
            return line[:i]
        i += 1
    return line


def code_lines(path: Path) -> list[str]:
    return [strip_comment(line) for line in path.read_text(encoding="utf-8", errors="replace").splitlines()]


def rust_files(src: Path) -> list[Path]:
    return sorted(p for p in src.rglob("*.rs") if "target" not in p.relative_to(src).parts)


def workspace_fields(lines: list[str]) -> int:
    """Count field starts at brace depth 1 inside `pub struct Workspace { ... }`; attributes and wrapped types are skipped."""
    text = "\n".join(lines)
    m = re.search(r"\bpub\s+struct\s+Workspace\b[^{;]*\{", text)
    if not m:
        return 0
    depth, i, body = 1, m.end(), []
    while i < len(text) and depth:
        depth += {"{": 1, "}": -1}.get(text[i], 0)
        body.append(text[i])
        i += 1
    body = re.sub(r"#\[[^\]]*\]", "", "".join(body)[:-1])
    count, nest = 0, 0
    for line in body.splitlines():
        if nest == 0 and re.match(r"\s*(pub(\([^)]*\))?\s+)?[A-Za-z_]\w*\s*:(?!:)", line):
            count += 1
        nest += sum(line.count(c) for c in "({[") - sum(line.count(c) for c in ")}]")
    return count


def layer_violations(src: Path, files: list[Path]) -> list[str]:
    found = []
    for path in files:
        parts = path.relative_to(src).parts
        banned = LAYERS.get(parts[0]) if len(parts) > 1 else None
        if not banned:
            continue
        pattern = re.compile(r"\bcrate::(%s)\b" % "|".join(banned))
        for n, line in enumerate(code_lines(path), 1):
            if pattern.search(line):
                found.append(f"apps/desktop/src/{path.relative_to(src).as_posix()}:{n}")
    return found


def count(desktop: Path) -> tuple[dict[str, int], list[str]]:
    src = desktop / "src"
    files = rust_files(src)
    lines = {p: code_lines(p) for p in files}
    every = [(p, line) for p in files for line in lines[p]]
    mod = src / "workspace" / "mod.rs"
    counts = {
        "workspace_fields": workspace_fields(lines.get(mod, [])),
        "impl_workspace_files": sum(any(re.search(r"\bimpl\s+Workspace\b", l) for l in ls) for ls in lines.values()),
        "v1_path_literals": sum(l.count('"/v1/') for _, l in every),
        "nexus_env_names": len({n for _, l in every for n in re.findall(r"\bNEXUS_[A-Z0-9_]+", l)}),
        "sync_calls": sum(len(re.findall(r"\bself\.sync_[a-z_]+\(", l)) for _, l in every),
        "direct_view_assignments": sum(len(re.findall(r"\bself\.view\s*=(?!=)", l)) for _, l in every),
        "top_level_modules": sum(1 for p in files if p.parent == src),
    }
    return counts, layer_violations(src, files)


def main(argv: list[str] | None = None, desktop: Path = DESKTOP, baseline_path: Path = BASELINE) -> int:
    parser = argparse.ArgumentParser(description="Architecture ratchet for apps/desktop.")
    parser.add_argument("--update", action="store_true", help="rewrite the baseline with today's counts")
    args = parser.parse_args(argv)
    counts, violations = count(desktop)

    if args.update:
        baseline_path.write_text(json.dumps(counts, indent=2) + "\n")
        print(f"Wrote {baseline_path.name}.")
        baseline = counts
    else:
        baseline = json.loads(baseline_path.read_text())

    width = max(map(len, counts))
    print(f"{'count':<{width}}  now  baseline")
    for name, now in counts.items():
        print(f"{name:<{width}}  {now:>3}  {baseline.get(name, 0):>8}")

    failed = False
    for name, now in counts.items():
        base = baseline.get(name, 0)
        if now > base:
            failed = True
            print(f"\nFAIL {name}: {now}, baseline {base}. {ADVICE[name]}")
            print("  If the growth is truly needed, raise the baseline in this PR and say why in the PR body.")
        elif now < base:
            print(
                f"\nNote: {name} went down ({now}, baseline {base}). Nice. Run "
                "`python3 apps/desktop/scripts/architecture_check.py --update` and commit the new baseline."
            )
    for v in violations:
        failed = True
        print(f"\nFAIL layer rule: {v} reaches into a layer above it. See apps/desktop/ARCHITECTURE.md.")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
