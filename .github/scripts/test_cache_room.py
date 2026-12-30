"""Tests for cache_room.py. Run: python3 -m unittest discover -s .github/scripts -p 'test_*.py'"""

from __future__ import annotations

import sys
import unittest
from pathlib import Path
from typing import Any

sys.path.insert(0, str(Path(__file__).resolve().parent))
import cache_room


def cache(key: str, at: int, ref: str = "refs/heads/main") -> dict[str, Any]:
    return {"id": at, "key": key, "ref": ref, "created_at": f"2026-12-30T{at:02}:00:00Z", "size_in_bytes": 1}


def overlay(language: str, at: int, **more: str) -> dict[str, Any]:
    return cache(f"codeql-overlay-base-database-2-c801913f1ee29663-{language}-2.27.7-{at:040x}", at, **more)


class OldTest(unittest.TestCase):
    def test_keeps_the_two_newest_of_each_language(self) -> None:
        caches = [overlay("javascript", at) for at in (3, 1, 4, 2)] + [overlay("python", 1), overlay("python", 2)]
        self.assertEqual(sorted(c["id"] for c in cache_room.old(caches)), [1, 2])

    def test_touches_no_other_cache(self) -> None:
        caches = [cache(key, at) for at in range(5) for key in (
            "v0-rust-desktop-Darwin-arm64-d2b594c2-c7a6791d", "node-cache-Linux-x64-npm-597db45cc120",
            "desktop-next-engine-mac-x64-be2fbf23b8c1", "codeql-overlay-base-database-other")]
        self.assertEqual(cache_room.old(caches), [])

    def test_leaves_the_caches_of_other_refs(self) -> None:
        self.assertEqual(cache_room.old([overlay("javascript", at, ref="refs/pull/7/merge") for at in range(5)]), [])


if __name__ == "__main__":
    unittest.main()
