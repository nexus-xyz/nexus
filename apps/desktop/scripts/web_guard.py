"""What keeps the browser app and Desktop one app. `architecture_check.py` runs it and holds its limits.

Both apps draw the same screens, from crates that also build for the browser. Three things let them drift apart:

  web_screen_lines          lines of code in apps/web/src, without tests, comments and the files in BROWSER_ONLY
  screen_platform_branches  lines that ask for the target (`cfg(target_arch)`, `cfg(target_family)`) in the
                            `nexus-desktop-*` crates the browser app is built from, without tests and `src/platform.rs`
  the browser build         holds no crate of NATIVE_CRATES, and web.yml runs when one of its crates changes

The browser build is read from the Cargo manifests: the path crates apps/web reaches for wasm32, with the features it
turns on, and the ones its own tests use. Standard library only (tomllib, Python 3.11 or newer).
"""

from __future__ import annotations

import fnmatch
import json
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[3] / ".github" / "scripts"))
try:
    import tomllib

    from cargo_closure import norm
except ModuleNotFoundError:  # Python 3.10 or older has no tomllib
    tomllib = None

WEB = "apps/web"
WEB_WORKFLOW = ".github/workflows/web.yml"

# The parts only a browser has, by their path under apps/web/src. They may grow, but they may not draw: a file here
# that builds an element counts as screen code again (DRAWS).
BROWSER_ONLY = {
    "lib.rs": "start-up",
    "gateway.rs": "`fetch`, and the token from nexus.inc's sign-in",
    "route.rs": "addresses",
    "browser.rs": "the address bar and the history",
    "platform.rs": "what this place can do",
    "saved.rs": "settings in the page's storage",
    "a11y.rs": "the text copy for screen readers",
    "push_browser.rs": "the browser's own push notifications",
}
DRAWS = re.compile(r"\bdiv\(\)|\bIntoElement\b|\bimpl\s+Render(?:Once)?\b|\bAnyElement\b")

# Crates that need a real computer: processes, files, a local agent, the session engine.
NATIVE_CRATES = {
    "nexus-client",
    "nexus-desktop-agents",
    "nexus-desktop-core",
    "nexus-desktop-gateway",
    "nexus-desktop-models",
    "nexus-desktop-services",
    "nexus-desktop-sessions",
    "nexus-host",
    "nexus-local-agents",
    "nexus-remote",
    "nexus-workbench",
}

# The limit of web_screen_lines, one line per file of apps/web/src, so pull requests that change different files change
# different lines here. Only the sum counts: code may move between files. A `#` line holds room for a pull request that
# was open when the limit was set. When it lands, rename the line to the path of its new file: the sum stays the same.
LINES_FILE = "web_screen_lines.json"
# Lines the web app may be above that sum: a new agent or event in a shared type makes its `match` a line longer.
SPARE = 20

# How far above today's count `architecture_check.py --update` sets a limit of its own baseline; it never raises one.
ROOM = {"screen_platform_branches": 0}

ADVICE = {
    "web_screen_lines": "Desktop and the web app draw the same screens. Put the screen in a shared crate "
    "(crates/nexus-desktop-*) that both apps draw, and delete the web copy in the same PR. If Desktop has the screen "
    "already, move Desktop's. Only what a browser alone has (an address, `fetch`, its storage) stays in apps/web, in "
    "a file of BROWSER_ONLY in apps/desktop/scripts/web_guard.py.",
    "screen_platform_branches": "A screen does not ask where it runs. The app that starts it gives it a value that "
    "says what this place can do (local files, a microphone), and the screen leaves out what is not there. Code that "
    "really differs by target goes in the crate's src/platform.rs.",
}

Item = tuple[str, str, int]  # (name, path relative to the repository root, line)


def cfg_holds(cfg: str) -> bool:
    """Whether the `[target.<cfg>]` table applies to wasm32-unknown-unknown."""
    if not cfg.startswith("cfg("):
        return cfg == "wasm32-unknown-unknown"
    here = {"target_family": "wasm", "target_arch": "wasm32", "target_os": "unknown", "target_pointer_width": "32"}
    tokens = re.findall(r'"[^"]*"|\w+|[(),=]', cfg)
    at = 0

    def expression() -> bool:
        nonlocal at
        name = tokens[at]
        at += 1
        if at < len(tokens) and tokens[at] == "=":
            value = tokens[at + 1].strip('"')
            at += 2
            return here.get(name) == value
        if at < len(tokens) and tokens[at] == "(":
            at += 1
            inner = []
            while tokens[at] != ")":
                inner.append(expression())
                at += tokens[at] == ","
            at += 1
            return {"all": all, "any": any, "not": lambda i: not i[0], "cfg": all}[name](inner)
        return False  # `unix`, `windows`

    return expression()


def turned_on(manifest: dict, asked: set[str]) -> tuple[set[str], dict[str, set[str]]]:
    """What the features `asked` of a crate turn on: its optional dependencies, and features of its dependencies."""
    table = manifest.get("features", {})
    optional: set[str] = set()
    passed: dict[str, set[str]] = {}
    seen: set[str] = set()
    todo = list(asked)
    while todo:
        feature = todo.pop()
        if feature in seen:
            continue
        seen.add(feature)
        if feature.startswith("dep:"):
            optional.add(feature[4:])
        elif "/" in feature:
            dep, theirs = feature.split("/", 1)
            if not dep.endswith("?"):
                optional.add(dep)
            passed.setdefault(dep.rstrip("?"), set()).add(theirs)
        elif feature in table:
            todo.extend(table[feature])
        else:
            optional.add(feature)  # an optional dependency is a feature of its own name
    return optional, passed


def dependencies(manifest: dict, own_tests: bool) -> list[tuple[str, dict]]:
    """The dependencies of a build for the browser. `own_tests`: also what the crate's tests use, on every target."""
    found: list[tuple[str, dict]] = []
    for cfg, table in [("", manifest), *manifest.get("target", {}).items()]:
        kinds = ["dependencies", "build-dependencies"] if not cfg or cfg_holds(cfg) else []
        for kind in kinds + ["dev-dependencies"] * own_tests:
            found += [(key, spec) for key, spec in table.get(kind, {}).items() if isinstance(spec, dict)]
    return found


def is_native(folder: str) -> bool:
    return folder.rsplit("/", 1)[-1] in NATIVE_CRATES


def browser_build(root: Path) -> dict[str, str]:
    """The folder of every path crate in the browser app's build, and the folder of the crate that brings it in. It
    stops at a crate of NATIVE_CRATES: that one is the mistake, not what it uses."""
    manifests: dict[str, dict] = {}

    def manifest(folder: str) -> dict:
        if folder not in manifests:
            manifests[folder] = tomllib.loads((root / folder / "Cargo.toml").read_text(encoding="utf-8"))
        return manifests[folder]

    shared = tomllib.loads((root / "Cargo.toml").read_text(encoding="utf-8")).get("workspace", {}).get("dependencies", {})
    came_from = {WEB: ""}
    features: dict[str, set[str]] = {WEB: {"default"}}
    todo = [WEB]
    while todo:
        folder = todo.pop()
        if is_native(folder):
            continue
        crate = manifest(folder)
        asked = features[folder] if "default" in crate.get("features", {}) else features[folder] - {"default"}
        optional, passed = turned_on(crate, asked)
        for key, spec in dependencies(crate, own_tests=folder == WEB):
            common = shared.get(key, {}) if spec.get("workspace") else spec
            if not isinstance(common, dict) or "path" not in common or (spec.get("optional") and key not in optional):
                continue
            to = norm(common["path"] if spec.get("workspace") else f"{folder}/{common['path']}")
            wants = set(common.get("features", [])) | set(spec.get("features", [])) | passed.get(key, set())
            if common.get("default-features", True) or spec.get("default-features", False):
                wants.add("default")
            if to not in came_from or not wants <= features[to]:
                came_from.setdefault(to, folder)
                features.setdefault(to, set()).update(wants)
                todo.append(to)
    return came_from


def chain(build: dict[str, str], folder: str) -> str:
    """`nexus-workbench < nexus-desktop-ui < apps/web`: how a crate got into the build."""
    names = []
    while folder:
        names.append(folder if folder == WEB else folder.rsplit("/", 1)[-1])
        folder = build[folder]
    return " < ".join(names)


def native_crates(build: dict[str, str]) -> list[str]:
    return [
        f"FAIL browser build: {chain(build, folder)}. {folder.rsplit('/', 1)[-1]} needs a real computer, so a screen "
        "that uses it can't be drawn in the browser.\n"
        "  Move the types and pure rules the screen needs to a crate that builds for the browser: nexus-session-types, "
        "nexus-view-models or nexus-client-core.\n"
        "  What only Desktop does goes behind the crate's `native` feature, or comes from the app through a small trait.\n"
        "  If the crate builds for the browser now, take it out of NATIVE_CRATES in apps/desktop/scripts/web_guard.py."
        for folder in sorted(build)
        if is_native(folder)
    ]


def workflow_paths(text: str) -> dict[str, list[str]]:
    """web.yml's two lists: `paths:` of a push, and CI_PATHS. An empty one: it could not be read."""
    push = re.search(r"^    paths: \[(.*?)\]", text, re.M | re.S)
    env = re.search(r"^  CI_PATHS: >-\n((?:    .*\n)+)", text, re.M)
    return {
        "`paths:` of `push`": re.findall(r'"([^"]+)"', push.group(1)) if push else [],
        "`CI_PATHS`": env.group(1).split() if env else [],
    }


def missing_paths(root: Path, build: dict[str, str]) -> list[str]:
    found = []
    for name, patterns in workflow_paths((root / WEB_WORKFLOW).read_text(encoding="utf-8")).items():
        missing = [f for f in sorted(build) if not is_native(f) and not any(fnmatch.fnmatchcase(f"{f}/src/lib.rs", p) for p in patterns)]
        if missing:
            quote = '"' if name.startswith("`paths") else ""
            found.append(
                f"FAIL web.yml: {name} misses {len(missing)} crate(s) the browser app is built from, so a change there "
                f"can break the web app with no check. Add to that list in {WEB_WORKFLOW}:\n"
                + "\n".join(f"  {quote}{folder}/**{quote}    ({chain(build, folder)})" for folder in missing)
            )
    return found


def untested(path: Path, strip) -> list[str]:
    """A file's lines with comments cut (`strip`) and the lines of `#[cfg(test)] mod x { ... }` blocks left empty."""
    lines = [strip(line) for line in path.read_text(encoding="utf-8", errors="replace").splitlines()]
    inside = False
    for n, line in enumerate(lines):
        if not inside and line.rstrip() == "#[cfg(test)]" and re.match(r"mod \w+ \{\s*$", "".join(lines[n + 1 : n + 2])):
            inside = True
        if inside:
            inside = line.rstrip() != "}"
            lines[n] = ""
    return lines


def web_lines(root: Path, sources, strip) -> dict[str, int]:
    """Lines of screen code per file of the web app. `sources(src)`: a crate's `.rs` files that hold no tests."""
    src = root / WEB / "src"
    counts = {}
    for path in sources(src):
        lines = [line for line in untested(path, strip) if line.strip()]
        if path.relative_to(src).as_posix() not in BROWSER_ONLY or any(DRAWS.search(line) for line in lines):
            counts[path.relative_to(root).as_posix()] = len(lines)
    return counts


def platform_branches(root: Path, build: dict[str, str], sources, strip) -> list[Item]:
    items = []
    for folder in sorted(build):
        if not folder.startswith("crates/nexus-desktop-"):
            continue
        src = root / folder / "src"
        for path in sources(src):
            if path == src / "platform.rs":
                continue
            for n, line in enumerate(untested(path, strip), 1):
                if re.search(r"\btarget_(?:arch|family)\s*=", line):
                    items.append((line.strip(), path.relative_to(root).as_posix(), n))
    return items


def grown(now: dict[str, int], before: dict[str, int]) -> list[str]:
    """The files that hold more screen code than before, the most first."""
    more = sorted(((n - before.get(path, 0), path) for path, n in now.items()), reverse=True)
    return [f"{path}: {n} more lines" for n, path in more if n > 0]


def read_limits(path: Path) -> dict[str, int]:
    return json.loads(path.read_text(encoding="utf-8")) if path.exists() else {}


def held_open(limits: dict[str, int]) -> dict[str, int]:
    """The lines that hold room for an open pull request."""
    return {name: n for name, n in limits.items() if name.startswith("#")}


def lowered_limits(lines: dict[str, int], limits: dict[str, int]) -> dict[str, int]:
    """What `--update` writes: today's lines per file, or `limits` as they are when the sum would rise."""
    held = held_open(limits)
    if limits and sum(lines.values()) + sum(held.values()) > sum(limits.values()):
        return limits
    return held | {path.removeprefix(f"{WEB}/src/"): n for path, n in sorted(lines.items())}


def write_limits(path: Path, limits: dict[str, int]) -> None:
    """An empty line between two files: git can't merge two changes to neighboring lines."""
    rows = ",\n\n".join(f"  {json.dumps(name)}: {n}" for name, n in limits.items())
    path.write_text(f"{{\n{rows}\n}}\n", encoding="utf-8")
