#!/usr/bin/env python3
"""Whether a change touches code that only macOS or only Windows compiles. A pull request then runs that system's tests.

  platform_changed.py BASE   writes macos=true or false, and windows=true or false, to $GITHUB_OUTPUT

desktop.yml and cli.yml run it on a pull request. The merge queue runs the tests of every system on every change, so a
miss here shows in the queue. Only the files in $CI_PATHS and $CI_CARGO_CLOSURE count, as in ci_changed.py.

There is no list of files to maintain. A changed line of Rust touches a system when a `cfg` that is true there and
false on Linux is

- on the line,
- on an item or a block around it, `if cfg!(windows) {` included, or
- on the `mod` line of its file, or of a module above that file.

Removed lines are read in BASE, added lines in HEAD. A line of a Cargo.toml counts under `[target.'cfg(..)'...]`.
PLATFORM_PATHS has the folders that belong to one system with no `cfg` that says so.

So `cfg(unix)` and `cfg(not(windows))` do not count: Linux compiles that code and tests it. The blocks are found by
their indentation, which `cargo fmt` keeps. Both branches of an `if cfg!(..)` count, and code after an early return
under one does not. When the change cannot be read, both systems run. Standard library only.
"""

from __future__ import annotations

import functools
import os
import posixpath
import re
import subprocess
import sys

from ci_changed import changed_files, closure_patterns, matching

SYSTEMS = ("macos", "windows")
PLATFORM_PATHS = {
    "macos": ["apps/desktop/packaging/macos/**", "vendor/gpui_platform_apple/**", "vendor/gpui_platform_macos/**"],
    "windows": ["apps/desktop/packaging/windows/**", "vendor/gpui/resources/windows/**",
                "vendor/gpui_platform_windows/**", "vendor/gpui_renderer_d3d11/**"],
}
# What `cfg` says on each system. A name that is not here, such as `test` or a feature, can be true or false.
TARGETS = {
    "linux": {"unix", 'target_os="linux"', 'target_family="unix"'},
    "macos": {"unix", 'target_os="macos"', 'target_family="unix"', 'target_vendor="apple"'},
    "windows": {"windows", 'target_os="windows"', 'target_family="windows"'},
}
TARGET_NAME = re.compile(r"(unix|windows)$|target_(os|family|vendor)=")
CFG = re.compile(r"\bcfg(_attr|!)?\s*\(")
# The end of a block's head that began on an earlier line: `} else {`, `) -> T {`, `where`, `{`.
CONTINUES = re.compile(r"[})\]{]|where\b")
PATH_ATTRIBUTE = re.compile(r'^\s*#\[path = "([^"]+)"\]')


def git(*args: str) -> subprocess.CompletedProcess[str]:
    # The sources are UTF-8. Python's default on a Windows runner is not.
    return subprocess.run(["git", *args], capture_output=True, encoding="utf-8", errors="replace", timeout=60)


NEVER, MAYBE, ALWAYS = 0, 1, 2


def holds(cfg: str, target: str) -> int:
    """Whether a `cfg` predicate is true on a target. A name that is not a target's, such as a feature, is MAYBE."""
    tokens = re.findall(r'\w+="[^"]*"|\w+|[(),]', re.sub(r"\s", "", cfg))

    def predicate(at: int) -> tuple[int, int]:
        name, at = tokens[at], at + 1
        if name not in ("all", "any", "not") or tokens[at:at + 1] != ["("]:
            return (ALWAYS if name in TARGETS[target] else NEVER) if TARGET_NAME.match(name) else MAYBE, at
        values, at = [], at + 1
        while tokens[at] != ")":
            value, at = predicate(at)
            values.append(value)
            at += tokens[at] == ","
        if name == "not":
            return ALWAYS - values[0], at + 1
        return min(values, default=ALWAYS) if name == "all" else max(values, default=NEVER), at + 1

    return predicate(0)[0]


@functools.cache
def systems_of(cfg: str) -> frozenset[str]:
    """The systems that compile more of what a `cfg` guards than Linux does. `cfg` starts after its `(`."""
    if not re.search("unix|windows|target_", cfg):
        return frozenset()
    return frozenset(system for system in SYSTEMS if holds(cfg, system) > holds(cfg, "linux"))


def closes(text: str, at: int, brackets: str) -> int:
    """The end of the bracket that opened just before `at`."""
    depth = 1
    while at < len(text) and depth:
        depth += (text[at] == brackets[0]) - (text[at] == brackets[1])
        at += 1
    return at


class Source:
    """One version of a Rust file: which systems the `cfg`s around each line are for."""

    def __init__(self, text: str) -> None:
        self.lines = text.split("\n")
        self.attributes: dict[int, set[str]] = {}  # line -> systems, for each line of a `#[..]`
        self.inline: dict[int, set[str]] = {}  # the same for `cfg!(..)`
        self.file: set[str] = set()  # `#![cfg(..)]`
        for match in re.finditer(r"^[ \t]*#\[", text, re.M):
            first = text.count("\n", 0, match.start())
            for line in range(first, first + text.count("\n", match.start(), closes(text, match.end(), "[]")) + 1):
                self.attributes[line] = set()
        for match in CFG.finditer(text):
            end = closes(text, match.end(), "()")
            systems = systems_of(text[match.end():end])
            before = text[text.rfind("\n", 0, match.start()) + 1:match.start()].strip()
            if before.startswith("#![") and not match[1]:
                self.file |= systems
            into = self.attributes if before.startswith("#[") else self.inline
            first = text.count("\n", 0, match.start())
            for line in range(first, first + text.count("\n", match.start(), end) + 1):
                into.setdefault(line, set()).update(systems)

    def around(self, number: int) -> set[str]:
        """The systems of the `cfg`s on line `number` (from 0) and on what encloses it."""
        def indent(line: str) -> int:
            return len(line) - len(line.lstrip())

        line = self.lines[number]
        found = self.file | self.attributes.get(number, set()) | self.inline.get(number, set())
        if not line.strip():
            return found
        while number in self.attributes and not self.lines[number].strip().startswith("#["):
            number -= 1  # to the first line of the attribute, which has the indentation of its item
        line = self.lines[number]
        depth, attached, continues = indent(line), True, bool(CONTINUES.match(line.strip()))
        for above in range(number - 1, -1, -1):
            line = self.lines[above]
            text = line.strip()
            if above in self.attributes or text.startswith(("#![", "//")):
                if attached:
                    found |= self.attributes.get(above, set())
            elif text and (indent(line) < depth or (continues and indent(line) == depth)):
                depth, attached, continues = indent(line), True, bool(CONTINUES.match(text))
                found |= self.inline.get(above, set())
            elif text:
                attached = False
        return found


class Tree:
    """The Rust files of one commit."""

    def __init__(self, commit: str) -> None:
        self.commit = commit

    @functools.cache
    def source(self, path: str) -> Source | None:
        shown = git("show", f"{self.commit}:{path}")
        return Source(shown.stdout) if shown.returncode == 0 else None

    @functools.cached_property
    def path_attributes(self) -> dict[str, tuple[str, int]]:
        """File -> where a `#[path = ".."]` names it, as a file and a line from 0."""
        found = {}
        grep = git("grep", "-n", "-E", r'^\s*#\[path = "', self.commit, "--", "*.rs")
        if grep.returncode > 1:  # 1 is no match
            raise ValueError(grep.stderr)
        for line in grep.stdout.splitlines():
            _, file, number, text = line.split(":", 3)
            if match := PATH_ATTRIBUTE.match(text):
                found[posixpath.normpath(posixpath.join(posixpath.dirname(file), match[1]))] = (file, int(number) - 1)
        return found

    def declared(self, path: str) -> tuple[str, int] | None:
        """The file and line of the `mod` that includes this file. None for a crate's root."""
        if path in self.path_attributes:
            file, number = self.path_attributes[path]
            source = self.source(file)
            while source and number + 1 < len(source.lines) and source.lines[number].strip().startswith("#["):
                number += 1
            return file, number
        folder, name = posixpath.split(path.removesuffix("/mod.rs").removesuffix(".rs"))
        module = re.compile(rf"^\s*(pub(\([^)]*\))?\s+)?mod\s+{re.escape(name)}\s*;")
        for file in (f"{folder}.rs", f"{folder}/mod.rs", f"{folder}/lib.rs", f"{folder}/main.rs"):
            source = self.source(file) if file != path else None
            for number, line in enumerate(source.lines if source else []):
                if module.match(line):
                    return file, number
        return None

    @functools.cache
    def module(self, path: str) -> set[str]:
        """The systems of the `cfg`s on the `mod` lines above this file."""
        found: set[str] = set()
        seen = {path}
        while (at := self.declared(path)) and (source := self.source(at[0])):
            found |= source.around(at[1])
            path = at[0]
            if path in seen:
                break
            seen.add(path)
        return found


def changed_lines(base: str, path: str) -> tuple[list[int], list[int]]:
    """The removed lines in BASE and the added lines in HEAD, from 0."""
    diff = git("diff", "--no-renames", "--no-ext-diff", "--unified=0", base, "HEAD", "--", path)
    if diff.returncode != 0:
        raise ValueError(diff.stderr)
    removed: list[int] = []
    added: list[int] = []
    for start, count, new_start, new_count in re.findall(r"^@@ -(\d+)(?:,(\d+))? \+(\d+)(?:,(\d+))? @@", diff.stdout, re.M):
        removed += range(int(start) - 1, int(start) - 1 + int(count or 1))
        added += range(int(new_start) - 1, int(new_start) - 1 + int(new_count or 1))
    return removed, added


def manifest_systems(lines: list[str], number: int) -> set[str]:
    table = next((line for line in reversed(lines[:number + 1]) if line.startswith("[")), "")
    return set(systems_of(table.split("cfg(", 1)[1])) if "cfg(" in table else set()


def touched(base: str, files: list[str]) -> dict[str, str]:
    """System -> the first place in the change that touches it."""
    found: dict[str, str] = {}
    for system in SYSTEMS:
        for path in matching(files, PLATFORM_PATHS[system]):
            found.setdefault(system, path)
    trees = (Tree(base), Tree("HEAD"))
    for path in files:
        if len(found) == len(SYSTEMS):
            break
        if not path.endswith((".rs", "Cargo.toml")):
            continue
        for tree, numbers in zip(trees, changed_lines(base, path)):
            if not numbers:
                continue
            source = tree.source(path)
            if source is None:
                raise ValueError(f"{path} cannot be read in {tree.commit}")
            if path.endswith(".rs"):
                for system in tree.module(path):
                    found.setdefault(system, f"{path} (its module)")
            for number in numbers:
                around = source.around(number) if path.endswith(".rs") else manifest_systems(source.lines, number)
                for system in around:
                    found.setdefault(system, f"{path}:{number + 1}")
    return found


def main() -> int:
    if len(sys.argv) != 2:
        print(__doc__, file=sys.stderr)
        return 2
    try:
        files = changed_files(sys.argv[1])
        closure = closure_patterns(os.environ.get("CI_CARGO_CLOSURE", ""))
        if files is None or closure is None:
            raise ValueError("no diff or no Cargo closure")
        patterns = os.environ.get("CI_PATHS", "").split() + closure
        found = touched(sys.argv[1], matching(files, patterns) if patterns else files)
    except Exception as error:  # noqa: BLE001 - any failure runs the tests
        print(f"the change cannot be read, so the tests of both systems run: {error!r}", file=sys.stderr)
        found = dict.fromkeys(SYSTEMS, "the change cannot be read")
    for system in SYSTEMS:
        print(f"{system}={str(system in found).lower()}: {found.get(system, 'no changed line is code of this system')}")
    if out := os.environ.get("GITHUB_OUTPUT"):
        with open(out, "a", encoding="utf-8") as f:
            f.writelines(f"{system}={str(system in found).lower()}\n" for system in SYSTEMS)
    return 0


if __name__ == "__main__":
    sys.exit(main())
