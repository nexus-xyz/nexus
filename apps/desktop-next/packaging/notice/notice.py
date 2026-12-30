#!/usr/bin/env python3
"""Write Nexus's notice for desktop users: `desktop/stable/notice.json` on downloads.nexus.inc.

    notice.py --message "…" [--url https://nexus.inc/download] [--min-version 0.11.4] [--channels internal,stable] \
        --out notice.json

The app reads the file apart from its updater (crates/nexus-desktop-updates, `notice`), so it reaches a build whose
updates are stuck. It shows `message` at the foot of each window, with Download. With `min_version`, it shows only to
builds below that version, and says that they must be updated. `channels` limits it to stable, internal or beta.

The app shows nothing for a file that breaks a rule, so this script refuses one: the same rules as the app's, checked
against the same cases (testdata/notice-cases.json).
"""

import argparse
import json
import re
import sys

MAX_MESSAGE = 280
MAX_BYTES = 16 * 1024
CHANNELS = ("stable", "internal", "beta")
VERSION = re.compile(r"^v?(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)(-[0-9A-Za-z-]+(\.[0-9A-Za-z-]+)*)?$")
HOST = re.compile(r"^[a-z0-9.-]+$")


def allowed(url):
    """Whether Download may open `url`: https, no user name or port, on nexus.inc or this repository's GitHub pages."""
    if not isinstance(url, str) or not url.startswith("https://"):
        return False
    if any(c.isspace() or ord(c) < 32 or c == "\\" for c in url):
        return False
    rest = url[len("https://"):]
    end = min([i for i in (rest.find("/"), rest.find("?"), rest.find("#")) if i >= 0] or [len(rest)])
    host, path = rest[:end], rest[end:]
    if not host or not HOST.match(host):
        return False
    return (
        host == "nexus.inc"
        or host.endswith(".nexus.inc")
        or (host == "github.com" and (path == "/nexus-xyz/nexus" or path.startswith("/nexus-xyz/nexus/")))
    )


def problems(notice):
    """What makes `notice` (the parsed file) one the app would not show. Empty when it shows."""
    if not isinstance(notice, dict):
        return ["the file is not a JSON object"]
    found = []
    message = notice.get("message")
    if not isinstance(message, str) or not message.strip():
        found.append("message is missing or empty")
    elif len(message.strip()) > MAX_MESSAGE:
        found.append(f"message is longer than {MAX_MESSAGE} characters")
    elif any(ord(c) < 32 or 127 <= ord(c) < 160 for c in message.strip()):
        found.append("message must be one line, with no control characters")
    url = notice.get("url")
    if url is not None and not allowed(url):
        found.append("url must be https on nexus.inc, a subdomain of it, or github.com/nexus-xyz/nexus")
    version = notice.get("min_version")
    if version is not None and not (isinstance(version, str) and VERSION.match(version)):
        found.append("min_version must be a version, such as 0.11.4")
    channels = notice.get("channels")
    if channels is not None and not (isinstance(channels, list) and all(c in CHANNELS for c in channels)):
        found.append(f"channels must be a list of {', '.join(CHANNELS)}")
    return found


def build(message, url=None, min_version=None, channels=None):
    """The notice's text, or SystemExit with what is wrong."""
    notice = {"message": message.strip()}
    if url:
        notice["url"] = url
    if min_version:
        notice["min_version"] = min_version
    if channels:
        notice["channels"] = [c.strip() for c in channels.split(",") if c.strip()]
    found = problems(notice)
    text = json.dumps(notice, ensure_ascii=False, indent=2) + "\n"
    if len(text.encode()) > MAX_BYTES:
        found.append(f"the file is larger than {MAX_BYTES} bytes")
    if found:
        raise SystemExit("The app would not show this notice: " + "; ".join(found) + ".")
    return text


def main(argv):
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--message", required=True)
    parser.add_argument("--url", default="")
    parser.add_argument("--min-version", default="")
    parser.add_argument("--channels", default="", help="comma-separated: stable, internal, beta. Empty for all.")
    parser.add_argument("--out", required=True)
    args = parser.parse_args(argv)
    text = build(args.message, args.url, args.min_version, args.channels)
    with open(args.out, "w", encoding="utf-8") as out:
        out.write(text)
    print(text, end="")


if __name__ == "__main__":
    main(sys.argv[1:])
