"""The Electron app (apps/desktop-next) as the dev build.

The builder builds the engine (`nexus-host`) from the merged worktree, then packs the app as the next version of the
installed app (`NEXUS_PLACE=installed`), unsigned (`NEXUS_SIGNING=none`). So the dev build has the installed app's
names, takes its sign-in, settings and sessions on its first start (docs/ARCHITECTURE.md, "Taking the older app's
place"), and never updates itself. The packed folder holds `nexus-desktop-gpui` on Linux and `Nexus.app` on macOS,
the installed app's names, so slots.py installs it in the same way.
"""
import hashlib
import json
import os
import platform
import shutil
import subprocess
import sys

import slots
from common import ELECTRON_APP, WORKTREE, Fail

LOCK_MARK = os.path.join("node_modules", ".desktop-dev-lock")
ENGINE = "nexus-host"


def folder(root=WORKTREE):
    return os.path.join(root, ELECTRON_APP)


def version(package):
    """The version of the installed app that this build stands for (`versionInstalled` in package.json)."""
    found = package.get("versionInstalled") or package.get("version")
    if not found:
        raise Fail(f"{ELECTRON_APP}/package.json has no versionInstalled")
    return found


def unpacked(dist, system=sys.platform, machine=None):
    """The folder that `electron-builder --dir` writes."""
    if system == "darwin":
        machine = machine or platform.machine()
        return os.path.join(dist, "mac-arm64" if machine == "arm64" else "mac")
    return os.path.join(dist, "linux-unpacked")


def pack_env(base, package):
    """Nothing of Nexus, npm or Electron from the caller's shell: a key in NEXUS_API_KEY would reach the build."""
    env = {k: v for k, v in base.items() if not k.upper().startswith(("NEXUS_", "NPM_", "ELECTRON_"))}
    env.update(NEXUS_PLACE="installed", NEXUS_SIGNING="none", NEXUS_BUILD_VERSION=version(package),
               CSC_IDENTITY_AUTO_DISCOVERY="false")
    return env


def build(profile, cargo, log):
    """Install the packages, build the engine and pack the app. Returns True, or the error's last lines."""
    app = folder()
    with open(os.path.join(app, "package.json")) as f:
        package = json.load(f)
    env = pack_env(os.environ, package)
    steps = [("packages", packages), ("engine", lambda a, e: engine(a, e, profile, cargo)), ("app", pack)]
    for name, step in steps:
        log(f"electron: {name}")
        error = step(app, env)
        if error:
            return f"{name}: {error}"
    return True


def packages(app, env):
    """`npm ci`, only when package-lock.json changed since the last one."""
    with open(os.path.join(app, "package-lock.json"), "rb") as f:
        want = hashlib.sha256(f.read()).hexdigest()
    mark = os.path.join(app, LOCK_MARK)
    if os.path.exists(mark):
        with open(mark) as f:
            if f.read() == want:
                return None
    error = quiet(["npm", "ci", "--no-audit", "--no-fund", "--loglevel=error"], app, env)
    if not error:
        with open(mark, "w") as f:
            f.write(want)
    return error


def engine(app, env, profile, cargo):
    """`nexus-host` from the merged worktree, into resources/bin, where the packer takes it."""
    jobs = str(max(1, (os.cpu_count() or 2) // 2))
    error = quiet(cargo + ["build", "-p", ENGINE, "--profile", profile, "-j", jobs], WORKTREE,
                  {**env, "CARGO_PROFILE_RELEASE_DEBUG": "0"})
    if error:
        return error
    built = os.path.join(WORKTREE, "target", "release" if profile == "release" else profile, ENGINE)
    if not os.path.isfile(built):
        return f"no {built}"
    bindir = os.path.join(app, "resources", "bin")
    os.makedirs(bindir, exist_ok=True)
    # Without the mark of a fetched engine, the app's scripts count it as built here.
    mark = os.path.join(bindir, ENGINE + ".version")
    if os.path.exists(mark):
        os.remove(mark)
    shutil.copy2(built, os.path.join(bindir, ENGINE))
    return None


def pack(app, env):
    shutil.rmtree(os.path.join(app, "dist"), ignore_errors=True)
    return (quiet(["npm", "run", "build"], app, env)
            or quiet(["npx", "--no-install", "electron-builder", "--config", "electron-builder.release.cjs", "--dir"],
                     app, env))


def stage(root=WORKTREE):
    """The packed folder, ready for slots.install. On Linux the launcher's icon goes beside the program."""
    app = folder(root)
    out = unpacked(os.path.join(app, "dist"))
    if not os.path.isfile(slots.executable(out)):
        raise Fail(f"electron-builder made {out}, and it holds no {slots.BINARY}")
    if not slots.MAC:
        shutil.copyfile(os.path.join(app, "build", "icon.png"), os.path.join(out, slots.BINARY + ".png"))
    return out


def quiet(cmd, cwd, env):
    """Run at low priority. Returns None, or the output's last lines."""
    low = ["nice", "-n", "19"] + (["ionice", "-c", "3"] if shutil.which("ionice") else [])
    done = subprocess.run(low + cmd, cwd=cwd, env=env, capture_output=True, text=True, check=False)
    print((done.stdout + done.stderr)[-20000:], flush=True)
    if done.returncode == 0:
        return None
    errors = [line for line in done.stderr.splitlines() if line.lstrip().lower().startswith("error")]
    return "; ".join(errors[:3]) or (done.stderr.strip() or done.stdout.strip() or "failed").splitlines()[-1]
