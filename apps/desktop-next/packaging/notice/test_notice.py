"""Tests for notice.py. Run: python3 -m unittest apps/desktop-next/packaging/notice/test_notice.py"""

import json
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
import notice  # noqa: E402

CASES = json.loads((Path(__file__).parent / "testdata" / "notice-cases.json").read_text())["cases"]


class NoticeTest(unittest.TestCase):
    def test_the_script_agrees_with_the_app_on_every_shared_case(self):
        for case in CASES:
            with self.subTest(file=case["file"]):
                self.assertEqual(notice.problems(case["file"]) == [], case["show"])

    def test_build_writes_only_the_given_fields(self):
        text = notice.build("  Update Nexus.  ", url="https://nexus.inc/download", min_version="0.11.4",
                            channels="internal, stable")
        self.assertEqual(json.loads(text), {
            "message": "Update Nexus.",
            "url": "https://nexus.inc/download",
            "min_version": "0.11.4",
            "channels": ["internal", "stable"],
        })
        self.assertEqual(json.loads(notice.build("Hi")), {"message": "Hi"})

    def test_build_refuses_what_the_app_would_not_show(self):
        for args in [("",), ("Hi", "https://evil.example/"), ("Hi", None, "soon"), ("Hi", None, None, "nightly"),
                     ("a" * 281,)]:
            with self.subTest(args=args), self.assertRaises(SystemExit):
                notice.build(*args)


if __name__ == "__main__":
    unittest.main()
