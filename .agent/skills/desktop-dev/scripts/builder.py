"""One dev build: merge the includes onto main in the builder's worktree, build, and install. Only the process that
holds the builder lock runs this; requests that come during a build go into the next one."""
import contextlib
import logging
import os
import shutil
import subprocess
import time

import electron
import resolve
import slots
import stamp
from common import (
    LAST,
    LOGS,
    TICKETS,
    WORKTREE,
    Fail,
    config,
    git,
    locked,
    now,
    read_includes,
    read_json,
    remote,
    requested,
    run,
    same_target,
    write_includes,
    write_json,
)

BASE = "refs/desktop-dev/main"
MAX_BUILDS = 8
RERERE = ["-c", "rerere.enabled=true", "-c", "rerere.autoupdate=true"]


def log(*parts):
    print(time.strftime("%H:%M:%S"), *parts, flush=True)


def serve():
    """Build until no request is left. Returns at once when another builder runs."""
    while True:
        with locked("builder", block=False) as got:
            if not got:
                return
            while requested() > (read_json(LAST) or {}).get("ticket", 0):
                build_once(requested())
        # A request that came after the last check and before the unlock: take it.
        if requested() <= (read_json(LAST) or {}).get("ticket", 0):
            return


def build_once(ticket):
    os.makedirs(LOGS, exist_ok=True)
    with open(log_path(ticket), "a") as out, contextlib.redirect_stdout(out), contextlib.redirect_stderr(out):
        _build_once(ticket)


def _build_once(ticket):
    cfg = config()
    profile = (read_json(os.path.join(TICKETS, f"{ticket}.json")) or {}).get("profile") or cfg.get("profile", "release")
    result = {"ticket": ticket, "at": now(), "profile": profile, "ok": False, "log": log_path(ticket)}
    cands = []
    try:
        result.update(build(cfg, profile, cands))
    except Fail as error:
        log("failed:", error)
        result["error"] = str(error)
    except Exception as error:  # Each failure ends in last.json, so `wait` returns.
        logging.getLogger(__name__).exception("build failed")
        result["error"] = str(error)
    previous = read_json(LAST) or {}
    if not result["ok"]:
        # What this build learned about each include, even when it installed nothing.
        result["includes"] = [public(c) for c in cands] or previous.get("includes", [])
        result["slot"] = previous.get("slot")
        result["stamp"] = previous.get("stamp")
    write_json(LAST, result)
    notify(result)


def log_path(ticket):
    return os.path.join(LOGS, f"build-{ticket}.log")


def ensure_worktree(cfg):
    if not os.path.isdir(WORKTREE):
        repo = cfg["repo"]
        run(["git", "fetch", "--quiet", remote(), f"+refs/heads/main:{BASE}"], cwd=repo)
        run(["git", "worktree", "add", "--detach", WORKTREE, BASE], cwd=repo)


def build(cfg, profile, cands):
    """Fills `cands` as it learns, so a failed build still reports each include."""
    ensure_worktree(cfg)
    items = read_includes()
    log(f"{len(items)} includes, Electron")
    cands.extend(resolve.candidates(items))
    resolve.fetch(cands)
    resolve.pin_shas(cands)
    main_sha = git("rev-parse", BASE)
    reset()
    meta = stamp.metadata(WORKTREE)
    paths = stamp.electron_paths(meta, WORKTREE)
    for c in cands:
        if "state" in c:
            continue
        if is_ancestor(c["sha"], BASE):
            c.update(state="in main", reason="its commits are on main")
            continue
        files = git("diff", "--name-only", f"{BASE}...{c['sha']}").split()
        if not stamp.touches(files, paths):
            c.update(state="not relevant", reason="changes nothing the app builds from")
    drop_landed(cands)
    todo = resolve.order([c for c in cands if "state" not in c])
    merged = merge_all(todo, record=True)

    salt = cfg.get("service_salt", "")
    builds, active = 0, merged
    while True:
        svc, built = attempt(active, profile, salt)
        builds += 1
        if built is True:
            break
        if builds >= MAX_BUILDS:
            raise Fail(f"gave up after {builds} builds; the dev build stays as it was")
        k, green_svc, builds = find_culprit(active, profile, builds, salt)
        active[k].update(state="broken", reason=built)
        if k == len(active) - 1:
            # The green build without it is exactly what is left, and the worktree holds it.
            active, svc = active[:k], green_svc
            break
        active = active[:k] + active[k + 1:]
    for c in active:
        c.setdefault("state", "in")
    head = git("rev-parse", "HEAD")
    stage = electron.stage()
    previous = read_json(LAST) or {}
    manifest = {
        "built_at": now(), "app": "electron", "main_sha": main_sha, "head_sha": head, "profile": profile,
        "stamp": svc, "service_changed": bool(previous.get("stamp")) and previous.get("stamp") != svc,
        "includes": [public(c) for c in cands],
    }
    slot = slots.install(stage, manifest)
    removed = slots.collect()
    log(f"installed build {slot}; removed {removed or 'none'}")
    return {**manifest, "ok": True, "slot": slot}


def is_ancestor(sha, of):
    return subprocess.run(["git", "merge-base", "--is-ancestor", sha, of], cwd=WORKTREE, check=False).returncode == 0


def public(c):
    keys = ("ref", "label", "kind", "number", "sha", "state", "reason", "draft", "files")
    return {k: c[k] for k in keys if c.get(k) is not None}


def drop_landed(cands):
    """An explicit include whose commits are on main leaves the list."""
    landed = [c["ref"] for c in cands if c.get("state") == "in main" and not c["ref"].startswith("search:")]
    if not landed:
        return
    with locked("list"):
        items = [i for i in read_includes() if not any(same_target(i["ref"], r) for r in landed)]
        write_includes(items)
    log("dropped, now on main:", ", ".join(landed))


def reset():
    git("merge", "--abort", check=False)
    git("reset", "--quiet", "--hard", BASE)
    git("clean", "-fdq", "-e", "target")


def merge_all(cands, record):
    """Reset to main and merge each candidate. With `record`, a conflict marks the candidate and skips it."""
    reset()
    merged = []
    for c in cands:
        if merge_one(c):
            merged.append(c)
        elif record:
            c.update(state="conflict", reason=conflict_reason(c, merged))
            log("conflict:", c["label"], "-", c["reason"])
        else:
            raise Fail(f"{c['label']} merged before and conflicts now")
    return merged


def merge_one(c):
    run(["git", *RERERE, "merge", "--no-ff", "--no-edit", "-m", f"desktop-dev: include {c['label']}", c["sha"]],
        cwd=WORKTREE, check=False)
    unresolved = git("diff", "--name-only", "--diff-filter=U").split()
    if unresolved:
        c["files"] = unresolved
        git("merge", "--abort")
        return False
    if os.path.exists(os.path.join(WORKTREE, git("rev-parse", "--git-dir"), "MERGE_HEAD")):
        git(*RERERE, "commit", "--no-edit")  # rerere resolved every conflict with a recorded fix
    return is_ancestor(c["sha"], "HEAD")


def conflict_reason(c, merged):
    files = ", ".join(c.get("files", [])[:5])
    with_main = subprocess.run(["git", "merge-tree", "--write-tree", "--quiet", BASE, c["sha"]],
                               cwd=WORKTREE, check=False)
    if with_main.returncode == 1:
        return f"conflicts with main in {files}: merge main into it"
    for other in merged:
        pair = subprocess.run(["git", "merge-tree", "--write-tree", "--quiet", other["sha"], c["sha"]],
                              cwd=WORKTREE, check=False)
        if pair.returncode == 1:
            return f"conflicts with {other['label']} in {files}: run `desktop-dev resolve {c['ref']}`"
    return f"conflicts with the includes before it in {files}: run `desktop-dev resolve {c['ref']}`"


def attempt(active, profile, salt):
    """Merge `active` onto main and build. Returns (stamp, True) or (stamp, the error's last lines)."""
    merge_all(active, record=False)
    meta = stamp.metadata(WORKTREE)
    svc = stamp.engine_stamp(WORKTREE, meta, salt)
    log(f"building {len(active)} includes, Electron, profile {profile}, engine {svc}")
    return svc, electron.build(profile, cargo(), log)


def find_culprit(active, profile, builds, salt):
    """Drop includes from the newest until the build passes: the last one dropped breaks it.
    Returns (its index, the green build's stamp, builds so far)."""
    for k in range(len(active) - 1, -1, -1):
        svc, built = attempt(active[:k], profile, salt)
        builds += 1
        if built is True:
            log("breaks the build:", active[k]["label"])
            return k, svc, builds
        if builds >= MAX_BUILDS:
            break
    raise Fail("main does not build here without any include; the dev build stays as it was")


def cargo():
    if shutil.which("rustup") and "1.100" in run(["rustup", "toolchain", "list"], check=False):
        return ["cargo", "+1.100"]
    return ["cargo"]


def notify(result):
    if result["ok"]:
        body = f"Build {result['slot']} is ready. Quit and reopen Nexus (dev)."
        if result.get("service_changed"):
            body += " Its engine changed too."
    else:
        body = f"The dev build failed: {result.get('error', 'see desktop-dev status')}"
    if shutil.which("notify-send"):
        subprocess.run(["notify-send", "-a", "desktop-dev", "Nexus (dev)", body], check=False)
    elif shutil.which("osascript"):
        # The body goes in as an argument, so no quote in it can break the script.
        script = ["on run argv", 'display notification (item 1 of argv) with title "Nexus (dev)"', "end run"]
        subprocess.run(["osascript", *[x for line in script for x in ("-e", line)], body], check=False)
