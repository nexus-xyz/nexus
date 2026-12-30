"""The Electron app (apps/desktop-next) in a sandbox: what it takes from the person, how it starts, how it is driven.

The Electron app keeps everything under its own names (apps/desktop-next/src/host/paths.ts), so a sandbox gives it
its own XDG folders, its own Electron folder (`NEXUS_ELECTRON_USER_DATA`) and its own engine home
(`NEXUS_DESKTOP_DATA_DIR`). HOME stays the person's: agents find their Claude Code and Codex logins and the
repositories where they are. From the person a sandbox takes, by copy, never by writing to theirs:

- the Nexus sign-in: the entry for the Gateway in the Electron app's `vault.json`, else in the GPUI app's (the Electron
  app takes a GPUI token as its own, as `src/host/carry/takeOver.ts` does), and the device key beside it
  (`<gateway>#e2e-device`), so Gateway sees the same computer and asks for no new device approval;
- the list of connected plans (`plans.json`: accounts and plan names, never a token);
- the app's settings (`desktop.json`) and the engine's (`engine/settings.json`), the Gateway address included;
- the `nexus` CLI's config.

The tokens of connected Claude plans are in the system keyring, which the sandbox's own D-Bus cannot reach. With
`--share-keyring` the app runs on the person's D-Bus session instead and reads them there: then a Disconnect in the
sandbox removes the person's real token.

Driving goes through Chromium's remote debugging port with Playwright (electron_driver.mjs).
"""

import json
import os
import re
import shutil
import stat
import subprocess

from sandbox_profile import Fail, import_cli, read_json, write_json

DEFAULT_GATEWAY = "https://api.nexus.inc"

ELECTRON_ID = "xyz.nexus.desktop-electron"
GPUI_ID = "xyz.nexus.desktop"
GPUI_OWN_ID = "nexus-desktop-gpui"
# The folder of the app's own settings beside the installed app (`NAMES.folder` in src/main/names.ts).
PREFS_FOLDER = "Nexus Electron"
LEGACY = {"https://api.nexus.xyz": "https://api.nexus.inc"}
DEVICE_SUFFIX = "#e2e-device"
DEVTOOLS_LINE = re.compile(r"DevTools listening on ws://127\.0\.0\.1:(\d+)/")
DRIVER = os.path.join(os.path.dirname(os.path.realpath(__file__)), "electron_driver.mjs")
# This checkout: the skill lives in <repo>/.agent/skills/desktop-sandbox/scripts.
REPO = os.path.realpath(os.path.join(os.path.dirname(os.path.realpath(__file__)), "..", "..", "..", ".."))
DEFAULT_APP = os.path.join(REPO, "apps", "desktop-next")


class ElectronSource:
    """The person's Electron and GPUI apps: where the sandbox copies from. Read only."""

    def __init__(self, home=None, env=None):
        env = os.environ if env is None else env
        home = home or os.path.expanduser("~")
        self.env = env
        self.config = env.get("XDG_CONFIG_HOME") or os.path.join(home, ".config")
        self.cli_config = env.get("NEXUS_CONFIG") or os.path.join(home, ".nexus", "factory", "config.json")

    def own(self, *parts):
        return os.path.join(self.config, ELECTRON_ID, *parts)

    def gpui_vault(self):
        return os.path.join(self.config, GPUI_ID, "vault.json")

    def gpui_settings(self):
        return os.path.join(self.config, GPUI_OWN_ID, "settings.json")

    def prefs(self):
        return os.path.join(self.config, PREFS_FOLDER, "desktop.json")


def normal_gateway(url):
    trimmed = (url or "").rstrip("/")
    return LEGACY.get(trimmed, trimmed)


def gateway(source):
    """The Gateway the person's app signs in to, as the Electron app picks it (src/host/settings.ts `gatewayUrl`):
    its engine's settings, its own settings, the GPUI app's, `NEXUS_URL`, else Nexus's own."""
    for path in (source.own("engine", "settings.json"), source.own("settings.json"), source.gpui_settings()):
        url = (read_json(path) or {}).get("gatewayUrl")
        if isinstance(url, str) and url.strip():
            return normal_gateway(url)
    return normal_gateway(source.env.get("NEXUS_URL") or DEFAULT_GATEWAY)


def user_data(profile):
    """The sandbox's Electron folder: Chromium's storage, `desktop.json`, logs."""
    return profile.path("config", PREFS_FOLDER)


def data_dir(profile):
    """The sandbox's engine home: its store, token, sockets."""
    return profile.path("data", ELECTRON_ID)


def import_sign_in(profile, source):
    """Copies the token and device key for the person's Gateway. Answers where it came from, or None."""
    url = gateway(source)
    for origin, path in (("electron", source.own("vault.json")), ("gpui", source.gpui_vault())):
        vault = read_json(path) or {}
        token = vault.get(url)
        if not isinstance(token, str) or not token:
            continue
        kept = {url: token}
        device = vault.get(url + DEVICE_SUFFIX)
        if isinstance(device, str) and device:
            kept[url + DEVICE_SUFFIX] = device
        write_json(profile.path("config", ELECTRON_ID, "vault.json"), kept, private=True)
        return {"from": origin, "gateway": url, "device": len(kept) == 2}
    return None


def import_settings(profile, source):
    """The engine's settings and the list of plans, once; the Gateway in the app's own settings, so the sandbox signs
    in where the person does."""
    for parts in (("engine", "settings.json"), ("plans.json",)):
        mine, here = source.own(*parts), profile.path("config", ELECTRON_ID, *parts)
        if os.path.exists(mine) and not os.path.exists(here):
            os.makedirs(os.path.dirname(here), exist_ok=True)
            shutil.copyfile(mine, here)
            os.chmod(here, 0o600)
    url = gateway(source)
    own_path = profile.path("config", ELECTRON_ID, "settings.json")
    own = read_json(own_path) or {}
    if url != DEFAULT_GATEWAY:
        own["gatewayUrl"] = url
    write_json(own_path, own)


def write_prefs(profile, source):
    """The person's app settings, with what a sandbox must not do: grab a global shortcut on the person's desktop,
    start at login, show the first steps, or ask about agents when it closes."""
    prefs = read_json(profile_prefs(profile))
    if prefs is None:
        prefs = read_json(source.prefs()) or {}
    prefs.update(shortcut=None, openAtLogin=False, onboarding="done", keepAgents=True)
    write_json(profile_prefs(profile), prefs)


def profile_prefs(profile):
    return os.path.join(user_data(profile), "desktop.json")


def prepare(profile, source, sign_in=True):
    """Makes the Electron app's folders and imports what it takes from the person. Answers a summary."""
    profile.make()
    for private in (os.path.join("config", ELECTRON_ID), os.path.join("config", PREFS_FOLDER),
                    os.path.join("data", ELECTRON_ID)):
        os.makedirs(profile.path(private), exist_ok=True)
        os.chmod(profile.path(private), 0o700)
    summary = {"signedIn": False, "signIn": None}
    if sign_in:
        found = import_sign_in(profile, source)
        summary.update(signedIn=found is not None, signIn=found)
        import_settings(profile, source)
        import_cli(profile, source)
    write_prefs(profile, source)
    return summary


# ---------------------------------------------------------------------------------------------------- the build


def resolve_app(given):
    """What `--app` names: an apps/desktop-next folder (built with `npm run build`), or a packaged app's program (the
    AppImage, or `nexus-electron` in linux-unpacked). Answers {"kind", "path"}."""
    path = os.path.realpath(os.path.expanduser(given or DEFAULT_APP))
    if os.path.isdir(path):
        if not os.path.exists(os.path.join(path, "package.json")):
            raise Fail(f"{path} is no apps/desktop-next folder: it has no package.json.")
        if not os.path.exists(os.path.join(path, "out", "main", "index.js")):
            raise Fail(f"{path} is not built: run `npm ci && npm run build` there.")
        if not os.access(electron_binary(path), os.X_OK):
            raise Fail(f"{path} has no Electron program: run `node node_modules/electron/install.js` there "
                       "(npm skips Electron's own install step when install scripts are off).")
        return {"kind": "dir", "path": path}
    if os.path.isfile(path) and os.access(path, os.X_OK):
        return {"kind": "binary", "path": path}
    raise Fail(f"{path} is neither an apps/desktop-next folder nor a program. Pass --app with one, or build this "
               f"checkout's: cd {DEFAULT_APP} && npm ci && npm run build.")


def electron_binary(folder):
    return os.path.join(folder, "node_modules", "electron", "dist", "electron")


def engine_missing(app, extra_env):
    """Why the app would start with no engine, or None. The built folder takes `resources/bin/nexus-host`."""
    if app["kind"] != "dir" or extra_env.get("NEXUS_HOST_BINARY"):
        return None
    if os.access(os.path.join(app["path"], "resources", "bin", "nexus-host"), os.X_OK):
        return None
    return f"{app['path']} has no engine: run `npm run get` (or `npm run host:build`) there, or pass --env NEXUS_HOST_BINARY=..."


def needs_no_sandbox(app):
    """Chromium's sandbox needs its helper owned by root with the setuid bit. A dev checkout rarely has that, so it
    runs without, as `npm run dev:fake` does. The packaged app has its own."""
    folder = os.path.dirname(electron_binary(app["path"])) if app["kind"] == "dir" else os.path.dirname(app["path"])
    helper = os.path.join(folder, "chrome-sandbox")
    try:
        found = os.stat(helper)
    except OSError:
        return app["kind"] == "dir"
    return not (found.st_uid == 0 and found.st_mode & stat.S_ISUID)


def command(app):
    """The app's command line, with a debugging port Chromium picks and prints."""
    flags = ["--remote-debugging-port=0"] + (["--no-sandbox"] if needs_no_sandbox(app) else [])
    if app["kind"] == "dir":
        return [electron_binary(app["path"]), *flags, app["path"]]
    return [app["path"], *flags]


def env(profile, app, share_keyring):
    """The app's own variables, on top of the sandbox's XDG folders."""
    values = {
        "NEXUS_ELECTRON_USER_DATA": user_data(profile),
        "NEXUS_DESKTOP_DATA_DIR": data_dir(profile),
    }
    if not share_keyring:
        # The sign-in from the sandbox's vault.json, and plan tokens in memory for this run: never the person's keyring.
        values["NEXUS_DESKTOP_KEYCHAIN"] = "file"
    if app["kind"] == "binary" and app["path"].endswith(".AppImage"):
        values["APPIMAGE_EXTRACT_AND_RUN"] = "1"
    return values


def debug_port(log_text):
    """The app's debugging port from its log; None before Chromium printed it."""
    found = DEVTOOLS_LINE.findall(log_text or "")
    return int(found[-1]) if found else None


def driver_folder(meta):
    """Where Playwright is: the app's own folder, else this checkout's apps/desktop-next."""
    app = meta.get("electron") or {}
    if app.get("kind") == "dir":
        return app["path"]
    return DEFAULT_APP


def drive(meta, port, request, timeout=180):
    """One request to the driver. Answers its JSON; raises Fail with its error."""
    node = shutil.which("node")
    if not node:
        raise Fail("driving the Electron app needs Node.js (node on PATH).")
    try:
        done = subprocess.run([node, DRIVER, driver_folder(meta), str(port), json.dumps(request)],
                              capture_output=True, text=True, timeout=timeout, check=False)
    except subprocess.TimeoutExpired as error:
        raise Fail(f"the driver did not answer in {timeout} s.") from error
    lines = [line for line in done.stdout.splitlines() if line.strip()]
    try:
        answer = json.loads(lines[-1]) if lines else {}
    except ValueError:
        answer = {}
    if not lines or "error" in answer or done.returncode != 0:
        why = answer.get("error") or (done.stderr.strip().splitlines() or ["no answer"])[-1]
        raise Fail(why)
    return answer
