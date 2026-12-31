"""What the app builds from, and the engine's version stamp.

The builder compares the engine's stamp with the previous build's stamp to report changes in the engine.
"""
import hashlib
import json
import os

from common import ELECTRON_APP, run

# Build inputs outside the local crates: the workspace, the version, cargo's settings, and the files packaging copies.
EXTRA_BUILD_PATHS = ["Cargo.toml", "Cargo.lock", "VERSION", "build", ".cargo", "LICENSE", "NOTICE"]
ENGINE_PACKAGE = "nexus-host"


def metadata(root):
    return json.loads(run(["cargo", "metadata", "--format-version", "1"], cwd=root))


def local_dirs(meta, root):
    """Each local crate's folder, relative to the repository root, by package id."""
    real = os.path.realpath(root)
    return {
        p["id"]: os.path.relpath(os.path.dirname(p["manifest_path"]), real)
        for p in meta["packages"]
        if p["source"] is None
    }


def electron_paths(meta, root):
    """What the Electron dev build reads: its own folder, and the engine (`nexus-host`) with its local crates."""
    local = local_dirs(meta, root)
    engine = {local[pkg] for pkg in crate_closure(meta, [ENGINE_PACKAGE], local)}
    return sorted(engine | set(EXTRA_BUILD_PATHS) | {ELECTRON_APP})


def engine_stamp(root, meta, salt=""):
    """The Electron app's service is its engine: the stamp moves only when the engine's code changes."""
    local = local_dirs(meta, root)
    paths = sorted({local[pkg] for pkg in crate_closure(meta, [ENGINE_PACKAGE], local)})
    return stamp(run(["git", "ls-tree", "-r", "HEAD", "--", *paths], cwd=root), salt)


def touches(files, paths):
    return sorted({f for f in files if any(f == p or f.startswith(p + "/") for p in paths)})


def crate_closure(meta, names, local):
    """The local crates that the named crates depend on, themselves included, as package ids."""
    by_name = {meta_pkg["name"]: meta_pkg["id"] for meta_pkg in meta["packages"] if meta_pkg["id"] in local}
    missing = [n for n in names if n not in by_name]
    if missing:
        raise ValueError(f"engine names crates that are not local dependencies: {', '.join(missing)}")
    deps = {node["id"]: [d["pkg"] for d in node["deps"]] for node in meta["resolve"]["nodes"]}
    seen, todo = set(), [by_name[n] for n in names]
    while todo:
        pkg = todo.pop()
        if pkg in seen or pkg not in local:
            continue
        seen.add(pkg)
        todo.extend(deps.get(pkg, []))
    return seen


def stamp(tree_listing, salt=""):
    """`svc-` and 8 hex: NEXUS_BUILD_SHA takes up to 12 letters, digits and hyphens."""
    digest = hashlib.sha256((salt + "\n" + tree_listing).encode()).hexdigest()
    return f"svc-{digest[:8]}"
