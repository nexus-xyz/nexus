#!/usr/bin/env python3
"""A ratchet for the session engine: some counts may only go down.

    python3 .github/scripts/architecture_check.py            # compare with architecture_baseline.json
    python3 .github/scripts/architecture_check.py --update   # rewrite the baseline (after a count went down)

Counts of the session engine, taken from crates/nexus-workbench/src outside test files:

  engine_live_state_fields fields of `struct LiveState`, the state of one agent run
  engine_inner_fields      fields of `struct Inner` in lib.rs, what every session shares
  engine_impl_files        files with an `impl Workbench` block
  engine_lib_lines         lines of lib.rs, comments and tests included

Many pull requests change the engine at once, so its baselines are limits with a little room (ENGINE_ROOM). `--update`
lowers them to today's count plus that room, and never raises them. Raise one by hand, and say why in the PR body.

A count above its baseline fails the check. A count below it only prints a note: the ratchet blocks growth, never
cleanup.

When a count grows, the check also lists what is new, with `path:line` and where the code should go. It compares
against the merge base with origin/main (`git merge-base HEAD origin/main`, else `HEAD~1`). With no git history it
prints only the counts. Standard library only.
"""

from __future__ import annotations

import argparse
import io
import json
import re
import shutil
import subprocess
import sys
import tarfile
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
ENGINE_SRC = "crates/nexus-workbench/src"
BASELINE = Path(__file__).resolve().parent / "architecture_baseline.json"

# Where the code should go instead, printed when a count grows.
ADVICE = {
    "engine_live_state_fields": "Group a feature's run state in its own struct, and hold that struct as one field.",
    "engine_inner_fields": "Group a feature's shared state in its own struct, and hold that struct as one field.",
    "engine_impl_files": "Write a plain function or a method on the feature's own type. Call it from a file that already has an `impl Workbench`.",
    "engine_lib_lines": "Put new code in the module of its feature, not in crates/nexus-workbench/src/lib.rs.",
}

# How far above today's count `--update` sets an engine limit. A count further below its limit than this gets the note
# that asks for a lower one.
ENGINE_ROOM = {
    "engine_live_state_fields": 2,
    "engine_inner_fields": 4,
    "engine_impl_files": 10,
    "engine_lib_lines": 250,
}

# One line per new item: what to do about it. `{name}` is the item's name.
FIX = {
    "engine_live_state_fields": "new field `{name}` in LiveState: put it in its feature's own state struct, "
    "e.g. SteeredNotices in steered_notices.rs, and hold that struct as one field.",
    "engine_inner_fields": "new field `{name}` in Inner: put it in its feature's own state struct, "
    "e.g. Terminals in terminal/mod.rs, and hold that struct as one field.",
    "engine_impl_files": "new `impl Workbench` file: write plain functions, or methods on the feature's own type.",
}


def strip_comment(line: str) -> str:
    """Cut a `//` comment off a line, leaving `//` inside a string literal alone."""
    if "//" not in line:
        return line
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


def struct_fields(lines: list[str], struct: str) -> list[tuple[str, int]]:
    """Field starts at brace depth 1 inside `struct <struct> { ... }` as (name, line); attributes and wrapped types are skipped."""
    text = "\n".join(lines)
    m = re.search(r"\bstruct\s+%s\b[^{;]*\{" % struct, text)
    if not m:
        return []
    depth, i, body = 1, m.end(), []
    while i < len(text) and depth:
        depth += {"{": 1, "}": -1}.get(text[i], 0)
        body.append(text[i])
        i += 1
    first = text.count("\n", 0, m.end()) + 1
    body = re.sub(r"#\[[^\]]*\]", lambda a: "\n" * a.group(0).count("\n"), "".join(body)[:-1])
    found, nest = [], 0
    for n, line in enumerate(body.splitlines()):
        f = re.match(r"\s*(?:pub(?:\([^)]*\))?\s+)?([A-Za-z_]\w*)\s*:(?!:)", line)
        if nest == 0 and f:
            found.append((f.group(1), first + n))
        nest += sum(line.count(c) for c in "({[") - sum(line.count(c) for c in ")}]")
    return found


def is_test_file(rel: Path) -> bool:
    return rel.name == "tests.rs" or rel.stem.endswith(("_tests", "_test")) or "tests" in rel.parts[:-1]


Item = tuple[str, str, int]  # (name, path relative to the repository root, line)


def engine_items(root: Path) -> dict[str, list[Item]]:
    """Every occurrence behind each engine count but `engine_lib_lines`, under the repository root `root`."""
    src = root / ENGINE_SRC
    items: dict[str, list[Item]] = {k: [] for k in ENGINE_ROOM if k != "engine_lib_lines"}
    for p in rust_files(src):
        rel = p.relative_to(src)
        if is_test_file(rel):
            continue
        shown, lines = f"{ENGINE_SRC}/{rel.as_posix()}", code_lines(p)
        items["engine_live_state_fields"] += [(n, shown, ln) for n, ln in struct_fields(lines, "LiveState")]
        if rel.as_posix() == "lib.rs":
            items["engine_inner_fields"] = [(n, shown, ln) for n, ln in struct_fields(lines, "Inner")]
        at = next((n for n, line in enumerate(lines, 1) if re.search(r"\bimpl\s+(?:\w+::)*Workbench\b", line)), None)
        if at:
            items["engine_impl_files"].append((rel.name, shown, at))
    return items


def engine_lib_lines(root: Path) -> int:
    lib = root / ENGINE_SRC / "lib.rs"
    return len(lib.read_text(encoding="utf-8", errors="replace").splitlines()) if lib.exists() else 0


def git(*args: str, cwd: Path) -> bytes | None:
    try:
        r = subprocess.run(["git", *args], cwd=cwd, capture_output=True, timeout=30)
    except (OSError, subprocess.SubprocessError):
        return None
    return r.stdout if r.returncode == 0 else None


def base_items(root: Path) -> dict[str, list[Item]] | None:
    """Items at the merge base with origin/main (else HEAD~1), or None when git cannot say."""
    head = git("rev-parse", "HEAD", cwd=root)
    if head is None:
        return None
    base = git("merge-base", "HEAD", "origin/main", cwd=root)
    if base is None or base.strip() == head.strip():  # no origin/main, or we are on it: compare with the parent
        base = git("rev-parse", "HEAD~1", cwd=root)
    if base is None:
        return None
    tar = git("archive", base.decode().strip(), ENGINE_SRC, cwd=root)
    if not tar:
        return None
    tmp = Path(tempfile.mkdtemp(prefix="arch-base-"))
    try:
        with tarfile.open(fileobj=io.BytesIO(tar)) as t:
            t.extractall(tmp, filter="data") if hasattr(tarfile, "data_filter") else t.extractall(tmp)
        return engine_items(tmp)
    except (tarfile.TarError, OSError):
        return None
    finally:
        shutil.rmtree(tmp, ignore_errors=True)


def new_items(name: str, now: list[Item], before: dict[str, list[Item]] | None) -> list[Item]:
    """Items in `now` that the base does not have. Lines are ignored, so code that only moved is not new."""
    if before is None:
        return []
    have: dict[tuple[str, str], int] = {}
    for n, path, _ in before.get(name, []):
        key = (n, path)
        have[key] = have.get(key, 0) + 1
    fresh = []
    for item in now:
        key = (item[0], item[1])
        if have.get(key, 0) > 0:
            have[key] -= 1
        else:
            fresh.append(item)
    return fresh


def lowered(counts: dict[str, int], baseline: dict[str, int]) -> dict[str, int]:
    """The baseline `--update` writes: today's counts, and for the engine today's count plus its room, never raised."""
    return {k: min(n + ENGINE_ROOM[k], baseline.get(k, n + ENGINE_ROOM[k])) if k in ENGINE_ROOM else n for k, n in counts.items()}


def main(
    argv: list[str] | None = None, root: Path = ROOT, baseline_path: Path = BASELINE
) -> int:
    parser = argparse.ArgumentParser(description="Architecture ratchet for the session engine.")
    parser.add_argument("--update", action="store_true", help="rewrite the baseline with today's counts")
    args = parser.parse_args(argv)
    items = engine_items(root)
    counts = {k: len(v) for k, v in items.items()} | {"engine_lib_lines": engine_lib_lines(root)}

    baseline = json.loads(baseline_path.read_text()) if baseline_path.exists() else {}
    if args.update:
        baseline = lowered(counts, baseline)
        baseline_path.write_text(json.dumps(baseline, indent=2) + "\n")
        print(f"Wrote {baseline_path.name}.")

    width = max(map(len, counts))
    print(f"{'count':<{width}}  {'now':>6}  baseline")
    for name, now in counts.items():
        print(f"{name:<{width}}  {now:>6}  {baseline.get(name, 0):>8}")

    failed = False
    before = None
    for name, now in counts.items():
        base = baseline.get(name, 0)
        if now > base:
            failed = True
            print(f"\nFAIL {name}: {now}, baseline {base}. {ADVICE[name]}")
            if before is None:
                before = base_items(root) or {}
            for n, path, line in new_items(name, items.get(name, []), before or None)[:20]:
                print(f"  {path}:{line}: {FIX[name].format(name=n)}")
            print("  If the growth is truly needed, raise the baseline in this PR and say why in the PR body.")
        elif now + ENGINE_ROOM.get(name, 0) < base:
            print(
                f"\nNote: {name} went down ({now}, baseline {base}). Nice. Run "
                "`python3 .github/scripts/architecture_check.py --update` and commit the new baseline."
            )
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
