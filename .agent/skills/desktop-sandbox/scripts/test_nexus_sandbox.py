"""Tests for the sandbox's profile. From this folder: python3 -m unittest test_nexus_sandbox"""

import os
import sys
import tempfile
import unittest

sys.path.insert(0, os.path.dirname(os.path.realpath(__file__)))

from sandbox_profile import Fail, Profile, check_name, marks, parse_env, started_by


class ProfileTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.profile = Profile("demo", base=os.path.join(self.temp.name, "sandboxes"))

    def tearDown(self):
        self.temp.cleanup()

    def test_names_are_short_lowercase_words(self):
        self.assertEqual(check_name("inbox-e2e"), "inbox-e2e")
        for bad in ("", "-x", "Inbox", "a/b", "../x", "x" * 41):
            with self.assertRaises(Fail):
                check_name(bad)

    def test_env_pairs_become_a_map(self):
        self.assertEqual(parse_env(["NEXUS_HOST_BINARY=/path/to/engine", "A=x=y", "A=z", "EMPTY="]),
                         {"NEXUS_HOST_BINARY": "/path/to/engine", "A": "z", "EMPTY": ""})
        for bad in ("NOVALUE", "=x", "1A=x", "A B=x"):
            with self.assertRaises(Fail):
                parse_env([bad])

    def test_the_cli_aims_at_the_sandbox(self):
        env = self.profile.cli_env()
        self.assertEqual(env["NEXUS_DESKTOP_SOCKET"], self.profile.path("run", "sessions.sock"))
        self.assertEqual(env["NEXUS_CONFIG"], self.profile.path("cli", "config.json"))

    def test_only_processes_with_the_sandbox_folders_are_its_own(self):
        profile_marks = marks(self.profile)
        own = f"HOME=/h\0XDG_RUNTIME_DIR={self.profile.path('run')}\0".encode()
        data_only = f"XDG_DATA_HOME={self.profile.path('data')}".encode()
        other = Profile("demo-2", base=os.path.dirname(self.profile.dir))
        self.assertTrue(started_by(own, profile_marks))
        self.assertTrue(started_by(data_only, profile_marks))
        self.assertFalse(started_by(f"XDG_RUNTIME_DIR={other.path('run')}".encode(), profile_marks))
        self.assertFalse(started_by(f"PWD={self.profile.dir}".encode(), profile_marks))
        self.assertFalse(started_by(b"XDG_RUNTIME_DIR=/run/user/1000", profile_marks))


if __name__ == "__main__":
    unittest.main()
