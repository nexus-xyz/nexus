#!/usr/bin/env python3
"""The folders of a Cargo package and of every local crate it builds, read from the manifests.

  cargo_closure.py PACKAGE_DIR   prints one folder per line, relative to the workspace root (the current directory)

ci_changed.py uses it for $CI_CARGO_CLOSURE, so a workflow's paths follow the package's dependencies and a new one
widens them with no list to edit. It errs wide: a crate that builds more than needed costs one run, a crate it misses
lets a change go untested.

- It follows path dependencies of every kind (normal, dev, build), in every `[target.*]` table, optional or not, in
  every crate it reaches, and `workspace = true` through the root's `[workspace.dependencies]`.
- A `[patch]` or `[replace]` path is in when Cargo.lock reaches its crate from the package: the manifests do not
  show crates.io dependencies, the lock does.
- A manifest it cannot read, or a path dependency with no manifest, raises: the caller then runs the checks.

Standard library only (tomllib, Python 3.11 or newer): the workflows run it before they install Rust.
"""

from __future__ import annotations

import sys
import tomllib
from pathlib import PurePosixPath

KINDS = ("dependencies", "dev-dependencies", "build-dependencies")


def norm(path: str) -> str:
    """`a/b/../c` as `a/c`: a lexical join, as Cargo resolves a manifest's path."""
    parts: list[str] = []
    for part in PurePosixPath(path).parts:
        if part == "..":
            if not parts:
                raise ValueError(f"{path} leaves the workspace")
            parts.pop()
        elif part != ".":
            parts.append(part)
    return "/".join(parts)


def load(path: str) -> dict:
    with open(path, "rb") as f:
        return tomllib.load(f)


def path_deps(folder: str, manifest: dict, workspace: dict[str, str]) -> set[str]:
    """The folders of `manifest`'s path dependencies. `workspace` maps a `[workspace.dependencies]` key to its folder."""
    tables = [manifest, *manifest.get("target", {}).values()]
    found: set[str] = set()
    for table in tables:
        for kind in KINDS:
            for key, spec in table.get(kind, {}).items():
                if not isinstance(spec, dict):
                    continue
                if "path" in spec:
                    found.add(norm(f"{folder}/{spec['path']}"))
                elif spec.get("workspace") and key in workspace:
                    found.add(workspace[key])
    return found


def lock_reaches(lock: dict, root: str) -> set[str]:
    """The names of every package Cargo.lock reaches from `root`, by name only: two versions of a name count as one."""
    deps: dict[str, set[str]] = {}
    for package in lock.get("package", []):
        deps.setdefault(package["name"], set()).update(d.split()[0] for d in package.get("dependencies", []))
    seen: set[str] = set()
    todo = [root]
    while todo:
        name = todo.pop()
        if name not in seen:
            seen.add(name)
            todo.extend(deps.get(name, ()))
    return seen


def closure(package_dir: str) -> list[str]:
    """`package_dir` and the folder of every local crate it builds, sorted."""
    root = load("Cargo.toml")
    workspace = {
        key: norm(spec["path"])
        for key, spec in root.get("workspace", {}).get("dependencies", {}).items()
        if isinstance(spec, dict) and "path" in spec
    }
    seen: set[str] = set()

    def walk(todo: list[str]) -> None:
        while todo:
            folder = todo.pop()
            if folder not in seen:
                seen.add(folder)
                todo.extend(path_deps(folder, load(f"{folder}/Cargo.toml"), workspace) - seen)

    start = norm(package_dir)
    walk([start])
    # A crate's name: `package =` when the key renames it, the part before `:` for a `[replace]` key `name:version`.
    tables = [*root.get("patch", {}).values(), root.get("replace", {})]
    patches = [
        (spec.get("package", key.split(":")[0]), norm(spec["path"]))
        for table in tables
        for key, spec in table.items()
        if isinstance(spec, dict) and "path" in spec
    ]
    if patches:
        reached = lock_reaches(load("Cargo.lock"), load(f"{start}/Cargo.toml")["package"]["name"])
        walk([folder for name, folder in patches if name in reached])
    return sorted(seen)


def main() -> int:
    if len(sys.argv) != 2:
        print(__doc__, file=sys.stderr)
        return 2
    print("\n".join(closure(sys.argv[1])))
    return 0


if __name__ == "__main__":
    sys.exit(main())
