"""A sandbox's private folders, CLI config and process markers. See sandbox_electron.py for the app's files."""

import json
import os
import re

NAME = re.compile(r"^[a-z0-9][a-z0-9-]{0,39}$")


class Fail(Exception):
    """A refusal the command line prints as is."""


def root():
    """Where sandboxes live: `$NEXUS_SANDBOX_HOME`, else `~/.local/share/nexus-sandboxes`."""
    return os.environ.get("NEXUS_SANDBOX_HOME") or os.path.expanduser("~/.local/share/nexus-sandboxes")


def check_name(name):
    if not NAME.match(name or ""):
        raise Fail(f"{name!r} is not a sandbox name: 1 to 40 of a-z, 0-9 and -, starting with a letter or digit.")
    return name


class Profile:
    """One sandbox's folders under `<root>/<name>`."""

    def __init__(self, name, base=None):
        self.name = check_name(name)
        self.dir = os.path.join(base or root(), name)

    def path(self, *parts):
        return os.path.join(self.dir, *parts)

    @property
    def xdg(self):
        return {
            "XDG_DATA_HOME": self.path("data"),
            "XDG_CONFIG_HOME": self.path("config"),
            "XDG_CACHE_HOME": self.path("cache"),
            "XDG_STATE_HOME": self.path("state"),
            "XDG_RUNTIME_DIR": self.path("run"),
        }

    def cli_config(self):
        return self.path("cli", "config.json")

    def log(self):
        return self.path("logs", "session.log")

    def meta(self):
        return read_json(self.path("meta.json")) or {}

    def save_meta(self, meta):
        write_json(self.path("meta.json"), meta)

    def exists(self):
        return os.path.isdir(self.dir)

    def make(self):
        for folder in ("data", "config", "cache", "state", "cli", "logs", "shots"):
            os.makedirs(self.path(folder), exist_ok=True)
        for private in ("run", "cli"):
            os.makedirs(self.path(private), exist_ok=True)
            os.chmod(self.path(private), 0o700)

    def cli_env(self):
        """Use the sandbox's CLI config. Never let sessions fall back to the person's desktop or CLI engine."""
        return {"NEXUS_CONFIG": self.cli_config(), "NEXUS_DESKTOP_SOCKET": self.path("run", "sessions.sock"),
                "NEXUS_SANDBOX": self.name}


def read_json(path):
    try:
        with open(path, encoding="utf-8") as file:
            return json.load(file)
    except (OSError, ValueError):
        return None


def write_json(path, value, private=False):
    """Writes through a temporary file and a rename; `private` makes it 0600 from the start."""
    os.makedirs(os.path.dirname(path), exist_ok=True)
    temporary = f"{path}.{os.getpid()}.tmp"
    descriptor = os.open(temporary, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600 if private else 0o644)
    with os.fdopen(descriptor, "w", encoding="utf-8") as file:
        json.dump(value, file, indent=2)
    os.replace(temporary, path)


def import_cli(profile, source):
    """The CLI's own config (its Gateway sign-in), so `nexus` in the sandbox works without a login."""
    if os.path.exists(source.cli_config) and not os.path.exists(profile.cli_config()):
        config = read_json(source.cli_config)
        if config is not None:
            write_json(profile.cli_config(), config, private=True)


ENV_KEY = re.compile(r"^[A-Za-z_][A-Za-z0-9_]*$")


def parse_env(pairs):
    """`KEY=VALUE` texts from `up --env` as a map. A later pair for the same key wins."""
    env = {}
    for pair in pairs:
        key, sep, value = pair.partition("=")
        if not sep or not ENV_KEY.match(key):
            raise Fail(f"--env {pair}: give KEY=VALUE, such as NEXUS_HOST_BINARY=/path/to/engine.")
        env[key] = value
    return env


def marks(profile):
    """What the environment of every process the sandbox started holds: its own runtime and data folders."""
    return {f"XDG_RUNTIME_DIR={profile.path('run')}".encode(), f"XDG_DATA_HOME={profile.path('data')}".encode()}


def started_by(environ, profile_marks):
    """Whether a process's environment (`/proc/<pid>/environ`) shows the sandbox started it."""
    return any(entry in profile_marks for entry in environ.split(b"\0"))
