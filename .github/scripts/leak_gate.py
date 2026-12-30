#!/usr/bin/env python3
"""The leak gate (see .github/oss-leak-gate/README.md). Standard library only.

  leak_gate.py tree [--summary FILE]               scan every tracked file: gitleaks, semgrep, trufflehog, blocklist,
                                                   and the permissive-default rules (permissive.yml)
    [--semgrep-base SHA]                          limit only semgrep to files changed since this commit
  leak_gate.py commits BASE HEAD [--summary FILE]  gitleaks and the blocklist on the lines each commit in BASE..HEAD adds,
                                                   and on each commit's message, author, committer and trailers
  leak_gate.py text LABEL [--summary FILE]         gitleaks and the blocklist on stdin (a pull request's title and body)
  leak_gate.py staged                              gitleaks on the staged changes only (the pre-commit hook)

Exit 0 when clean, 1 on a finding that fails, 2 when a tool is missing or fails. Values are never printed.
In commit metadata and in text, an email address only warns: a contributor's own address is theirs to publish.
"""

from __future__ import annotations

import argparse
import json
import re
import shutil
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
CONFIG = ROOT / ".github" / "oss-leak-gate"
# The gate's own config and the semgrep rules' test cases (synthetic secrets, permissive defaults): the only files the
# scan skips. Named one by one, so a file someone adds to the folder is scanned like any other.
OWN_FILES = {f".github/oss-leak-gate/{name}" for name in
             ("blocklist.toml", "gitleaks.toml", "semgrep.yml", "semgrep.rs", "semgrep.ts", "permissive.yml",
              "permissive.rs", "permissive.ts")}
# Blocklist rules that only warn when they match commit metadata or text (see the module docstring).
WARN_RULES = {"staff-email", "personal-email"}
# The rules of permissive.yml, which the summary lists apart from the secrets.
PERMISSIVE = set(re.findall(r"^\s*- id: (\S+)", (CONFIG / "permissive.yml").read_text(encoding="utf-8"), re.MULTILINE))


def need(*tools: str) -> None:
    missing = [t for t in tools if shutil.which(t) is None]
    if missing:
        print(f"leak gate: install {', '.join(missing)} first (README.md lists the versions)", file=sys.stderr)
        sys.exit(2)


def snapshot(dest: Path) -> None:
    """Copy the tracked files, minus the gate's own config and test cases, into dest."""
    out = subprocess.run(["git", "-C", str(ROOT), "ls-files", "-z"], capture_output=True, check=True).stdout
    for rel in filter(None, out.decode().split("\0")):
        if rel in OWN_FILES:
            continue
        src = ROOT / rel
        if src.is_file() and not src.is_symlink():
            target = dest / rel
            target.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(src, target)


def run(cmd: list[str], ok: tuple[int, ...] = (0,)) -> str:
    """Runs a scanner. A tool that fails reports its exit code and stderr's last line, never stdout (findings)."""
    proc = subprocess.run(cmd, capture_output=True, text=True, check=False)
    if proc.returncode not in ok:
        last = (proc.stderr.strip().splitlines() or ["(no stderr)"])[-1][:300]
        print(f"leak gate: {cmd[0]} exited {proc.returncode}: {last}", file=sys.stderr)
        sys.exit(2)
    return proc.stdout


def gitleaks(source: Path, config: Path, report: Path) -> list[dict]:
    run(["gitleaks", "dir", str(source), "--config", str(config), "--redact", "--no-banner", "--exit-code", "0",
         "--report-format", "json", "--report-path", str(report)])
    return [{"tool": "gitleaks", "rule": f["RuleID"], "file": f["File"], "line": f["StartLine"]}
            for f in json.loads(report.read_text() or "[]")]


def semgrep(source: Path) -> list[dict]:
    """Both rule files in one run: most of the time goes into parsing the tree, which each run does again."""
    out = run(["semgrep", "scan", "--config", str(CONFIG / "semgrep.yml"), "--config", str(CONFIG / "permissive.yml"),
               "--json", "--quiet", "--metrics=off", "--disable-version-check", "--no-git-ignore", str(source)],
              ok=(0, 1))
    data = json.loads(out or "{}")
    # An error-level problem (a rule that does not load, a config semgrep refuses) means the scan did not happen: fail.
    # Warnings (a file it parsed in part, a rule that timed out on one file) are reported and do not fail.
    problems = data.get("errors", [])
    fatal = [e for e in problems if e.get("level") == "error"]
    if fatal:
        print(f"leak gate: semgrep reported {len(fatal)} errors: {fatal[0].get('type')}", file=sys.stderr)
        sys.exit(2)
    if problems:
        print(f"leak gate: semgrep reported {len(problems)} warnings (partial parses or timeouts)", file=sys.stderr)
    return [{"tool": "semgrep", "rule": r["check_id"].rsplit(".", 1)[-1], "file": r["path"], "line": r["start"]["line"]}
            for r in data.get("results", [])]


def trufflehog(source: Path) -> list[dict]:
    # 183 is trufflehog's "found results" exit code.
    out = run(["trufflehog", "filesystem", str(source), "--only-verified", "--json", "--no-update"], ok=(0, 183))
    found = []
    for line in out.splitlines():
        try:
            f = json.loads(line)
        except json.JSONDecodeError:
            continue
        meta = f.get("SourceMetadata", {}).get("Data", {}).get("Filesystem", {})
        found.append({"tool": "trufflehog", "rule": f.get("DetectorName", "?"), "file": meta.get("file", "?"),
                      "line": meta.get("line", 0)})
    return found


def relative(found: list[dict], source: Path) -> list[dict]:
    for f in found:
        f["file"] = str(Path(f["file"]).resolve().relative_to(source.resolve())) if f["file"] != "?" else "?"
    return found


def table(title: str, found: list[dict]) -> str:
    rows = "".join(f"| {f['tool']} | {f['rule']} | `{f['file']}` | {f['line']} |\n" for f in found)
    return f"### {title}: {len(found)}\n\n" + ("| Tool | Rule | File | Line |\n| --- | --- | --- | --- |\n" + rows if found else "")


def semgrep_source(source: Path, base: str | None) -> Path:
    """Scan whole changed files, not just added lines. All current Semgrep rules are file-local."""
    if not base or not re.fullmatch(r"[0-9a-f]{40}", base):
        return source
    git = ["git", "-C", str(ROOT)]
    try:
        subprocess.run([*git, "merge-base", "--is-ancestor", base, "HEAD"], capture_output=True, check=True)
        # HEAD is the checked-out merge, not the branch tip. See both sides of a rename, including deleted rules.
        diff = subprocess.run(
            [*git, "diff", "--name-only", "--no-renames", "-z", base, "HEAD", "--"],
            capture_output=True,
            check=True,
        )
        changed = set(diff.stdout.decode().split("\0")) - {""}
    except (subprocess.CalledProcessError, UnicodeDecodeError):
        return source

    # The workflow pins the Semgrep version. Changes to scan inputs invalidate results for unchanged files.
    if changed & {".github/workflows/leak-gate.yml", ".github/scripts/leak_gate.py", ".gitattributes"}:
        return source
    if any(p.startswith(".github/oss-leak-gate/") or Path(p).name == ".semgrepignore" for p in changed):
        return source
    if (source / ".semgrepignore").exists():
        return source

    # Mirror the snapshot's paths so rule exclusions and reported filenames stay the same.
    subset = source.parent / "changed"
    subset.mkdir()
    for rel in changed:
        if (source / rel).is_file():
            target = subset / rel
            target.parent.mkdir(parents=True, exist_ok=True)
            target.hardlink_to(source / rel)
    return subset


def tree(summary: str | None, semgrep_base: str | None = None) -> int:
    need("git", "gitleaks", "semgrep", "trufflehog")
    with tempfile.TemporaryDirectory() as tmp:
        source = Path(tmp) / "tree"
        snapshot(source)
        targets = semgrep_source(source, semgrep_base)
        print("Semgrep:", "full tree" if targets == source else "changed files")
        # Side by side. `result()` raises what a scanner raised, so one that fails still ends the gate with exit 2.
        with ThreadPoolExecutor() as pool:
            secrets = pool.submit(gitleaks, source, CONFIG / "gitleaks.toml", Path(tmp) / "g.json")
            blocked = pool.submit(gitleaks, source, CONFIG / "blocklist.toml", Path(tmp) / "b.json")
            rules = pool.submit(semgrep, targets)
            verified = pool.submit(trufflehog, source)
            coded = relative(rules.result(), targets)
            leaks = relative(secrets.result() + verified.result(), source)
            leaks.extend(f for f in coded if f["rule"] not in PERMISSIVE)
            refs = relative(blocked.result(), source)
        permissive = [f for f in coded if f["rule"] in PERMISSIVE]
    return report(leaks, refs, summary, permissive)


def report(leaks: list[dict], refs: list[dict], summary: str | None, permissive: list[dict] | None = None,
           warns: list[dict] | None = None) -> int:
    text = table("Secrets (fail)", leaks) + "\n" + table("Internal references (fail)", refs)
    if permissive is not None:
        text += "\n" + table("Permissive defaults (fail)", permissive)
    if warns:
        text += "\n" + table("Email addresses (warning)", warns)
    print(text)
    if summary:
        with open(summary, "a", encoding="utf-8") as out:
            out.write(text + "\n")
    if refs:
        print(f"::error::{len(refs)} internal references (see the summary)")
    if permissive:
        print(f"::error::{len(permissive)} permissive defaults (see the summary and permissive.yml)")
    if warns:
        print(f"::warning::{len(warns)} email addresses in commit metadata or text (see the summary)")
    return 1 if leaks or refs or permissive else 0


def scan_texts(texts: dict[str, str], tmp: Path) -> tuple[list[dict], list[dict], list[dict]]:
    """gitleaks and the blocklist on free text, one file per name. Returns (leaks, refs, warns)."""
    source = tmp / "text"
    source.mkdir()
    for name, body in texts.items():
        (source / name).write_text(body, encoding="utf-8")
    leaks = relative(gitleaks(source, CONFIG / "gitleaks.toml", tmp / "tg.json"), source)
    found = relative(gitleaks(source, CONFIG / "blocklist.toml", tmp / "tb.json"), source)
    return (leaks, [f for f in found if f["rule"] not in WARN_RULES], [f for f in found if f["rule"] in WARN_RULES])


def metadata(base: str, head: str) -> dict[str, str]:
    """Each commit's author, committer and full message (trailers included), keyed commit-<sha>.txt."""
    out = subprocess.run(["git", "-C", str(ROOT), "log", "-z", "--format=%H%n%an <%ae>%n%cn <%ce>%n%B",
                          f"{base}..{head}"], capture_output=True, text=True, encoding="utf-8", check=True).stdout
    texts = {}
    for entry in filter(None, out.split("\0")):
        sha, author, committer, message = (entry.lstrip("\n").split("\n", 3) + [""])[:4]
        texts[f"commit-{sha[:12]}.txt"] = f"author: {author}\ncommitter: {committer}\n\n{message}"
    return texts


def history(config: Path, log_opts: str, report_path: Path) -> list[dict]:
    """gitleaks on the lines the commits in log_opts add, minus the gate's own files, which hold its patterns."""
    run(["gitleaks", "git", str(ROOT), "--log-opts", log_opts, "--config", str(config), "--redact", "--no-banner",
         "--exit-code", "0", "--report-format", "json", "--report-path", str(report_path)])
    return [{"tool": "gitleaks", "rule": f["RuleID"], "file": f"{f['File']} @ {f['Commit'][:7]}",
             "line": f["StartLine"]}
            for f in json.loads(report_path.read_text() or "[]") if f["File"] not in OWN_FILES]


def commits(base: str, head: str, summary: str | None) -> int:
    """A secret one commit adds and a later one removes is gone from the tree, not from the history."""
    need("git", "gitleaks")
    if not all(re.fullmatch(r"[0-9a-f]{40}", sha) for sha in (base, head)):
        print("leak gate: BASE and HEAD must be full commit shas", file=sys.stderr)
        return 2
    with tempfile.TemporaryDirectory() as tmp:
        leaks = history(CONFIG / "gitleaks.toml", f"{base}..{head}", Path(tmp) / "g.json")
        refs = history(CONFIG / "blocklist.toml", f"{base}..{head}", Path(tmp) / "b.json")
        meta_leaks, meta_refs, warns = scan_texts(metadata(base, head), Path(tmp))
    return report(leaks + meta_leaks, refs + meta_refs, summary, warns=warns)


def text(label: str, summary: str | None) -> int:
    """The pull request's title and body: a ticket id or session link there is as public as one in a file."""
    need("gitleaks")
    if not re.fullmatch(r"[a-z0-9-]+", label):
        print("leak gate: LABEL must be lowercase letters, digits and dashes", file=sys.stderr)
        return 2
    with tempfile.TemporaryDirectory() as tmp:
        leaks, refs, warns = scan_texts({f"{label}.txt": sys.stdin.read()}, Path(tmp))
    return report(leaks, refs, summary, warns=warns)


def staged() -> int:
    need("git", "gitleaks")
    run = subprocess.run(
        ["gitleaks", "git", str(ROOT), "--staged", "--pre-commit", "--config", str(CONFIG / "gitleaks.toml"),
         "--redact", "--no-banner"],
        check=False,
    )
    return 1 if run.returncode else 0


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = parser.add_subparsers(dest="mode", required=True)
    scan = sub.add_parser("tree")
    scan.add_argument("--summary", help="append the markdown tables to this file")
    scan.add_argument("--semgrep-base", help="scan changed files with Semgrep when the base is known")
    log = sub.add_parser("commits")
    log.add_argument("base")
    log.add_argument("head")
    log.add_argument("--summary", help="append the markdown tables to this file")
    txt = sub.add_parser("text")
    txt.add_argument("label")
    txt.add_argument("--summary", help="append the markdown tables to this file")
    sub.add_parser("staged")
    args = parser.parse_args()
    if args.mode == "tree":
        return tree(args.summary, args.semgrep_base)
    if args.mode == "commits":
        return commits(args.base, args.head, args.summary)
    if args.mode == "text":
        return text(args.label, args.summary)
    return staged()


if __name__ == "__main__":
    sys.exit(main())
