"""Deletes all but the newest CodeQL overlay databases from the Actions cache. cache-room.yml runs it.

It touches no other cache: a key must have the exact shape CodeQL gives it. Standard library and `gh` only.
"""

from __future__ import annotations

import json
import os
import re
import subprocess
from typing import Any

# codeql-overlay-base-database-<format>-<config hash>-<language>-<CodeQL version>-<commit>...
KEY = re.compile(r"^(codeql-overlay-base-database-\d+-[0-9a-f]+-[a-z-]+)-\d+\.\d+\.\d+-[0-9a-f]{7,}")
MAIN = "refs/heads/main"
# The newest, and the one before it for a scan that is downloading it now.
KEEP = 2


def old(caches: list[dict[str, Any]], keep: int = KEEP) -> list[dict[str, Any]]:
    """The databases of main that `keep` newer ones of the same language replace."""
    kinds: dict[str, list[dict[str, Any]]] = {}
    for cache in caches:
        found = KEY.match(cache["key"])
        if found and cache["ref"] == MAIN:
            kinds.setdefault(found[1], []).append(cache)
    return [cache for kind in kinds.values()
            for cache in sorted(kind, key=lambda c: c["created_at"], reverse=True)[keep:]]


def gh(*args: str) -> subprocess.CompletedProcess[str]:
    return subprocess.run(["gh", "api", *args], capture_output=True, text=True)


def main() -> int:
    repo = os.environ["GITHUB_REPOSITORY"]
    listed = gh("--paginate", f"repos/{repo}/actions/caches?per_page=100&key=codeql-overlay-base-database-",
                "--jq", ".actions_caches[] | {id, key, ref, created_at, size_in_bytes}")
    listed.check_returncode()
    gone = freed = 0
    for cache in old([json.loads(line) for line in listed.stdout.splitlines()]):
        done = gh("--method", "DELETE", f"repos/{repo}/actions/caches/{cache['id']}")
        # GitHub can drop one by itself between the two calls.
        if done.returncode and "404" not in done.stderr:
            print(f"::warning::{cache['key']} stays: {done.stderr.strip()}")
            continue
        gone, freed = gone + 1, freed + cache["size_in_bytes"]
    print(f"Deleted {gone} old CodeQL databases, {freed / 1e6:.0f} MB.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
