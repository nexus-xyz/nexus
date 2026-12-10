"""Tests for the sandbox's profile and clients. From this folder: python3 -m unittest test_nexus_sandbox"""

import hashlib
import json
import os
import stat
import sys
import tempfile
import unittest

sys.path.insert(0, os.path.dirname(os.path.realpath(__file__)))

import sandbox_client  # noqa: E402
from sandbox_profile import (APP_ID, CLI_CLIENT, OWN_ID, Fail, Profile, Source, check_name, grant_cli,  # noqa: E402
                             prepare, read_json, saved_token)


def write(path, value):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w", encoding="utf-8") as file:
        file.write(value if isinstance(value, str) else json.dumps(value))


class Person:
    """A fake home with the person's app: a sign-in, two plan accounts, settings and a CLI config."""

    def __init__(self, home):
        self.home = home
        config = os.path.join(home, ".config")
        data = os.path.join(home, ".local", "share")
        write(os.path.join(config, APP_ID, "vault.json"),
              {"https://api.nexus.inc": "nx_secret", "https://api.nexus.inc#other-device": "nx_other"})
        write(os.path.join(config, APP_ID, "settings.json"),
              {"chosenAccounts": {"claude": "a_1"}, "rotateAccounts": True, "machines": [{"id": "cm_1"}]})
        write(os.path.join(config, OWN_ID, "settings.json"), {"gatewayUrl": None, "theme": "dark"})
        write(os.path.join(data, OWN_ID, "projects-mode.json"), {"scope": "gateway"})
        write(os.path.join(data, APP_ID, "accounts", "claude", "a_1.link"), "/home/p/.claude-work\n")
        os.makedirs(os.path.join(data, APP_ID, "accounts", "codex", "a_2"))
        write(os.path.join(data, APP_ID, "accounts", "codex", "notes.txt"), "not an account")
        write(os.path.join(home, ".nexus", "factory", "config.json"), {"apiKey": "nx_cli"})
        self.source = Source(home=home, env={})


class ProfileTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.person = Person(os.path.join(self.temp.name, "home"))
        self.profile = Profile("demo", base=os.path.join(self.temp.name, "sandboxes"))

    def tearDown(self):
        self.temp.cleanup()

    def test_names_are_short_lowercase_words(self):
        self.assertEqual(check_name("inbox-e2e"), "inbox-e2e")
        for bad in ("", "-x", "Inbox", "a/b", "../x", "x" * 41):
            with self.assertRaises(Fail):
                check_name(bad)

    def test_the_sandbox_takes_only_the_gateway_sign_in_privately(self):
        summary = prepare(self.profile, self.person.source)
        self.assertTrue(summary["signedIn"])
        vault = self.profile.path("config", APP_ID, "vault.json")
        self.assertEqual(read_json(vault), {"https://api.nexus.inc": "nx_secret"})
        self.assertEqual(stat.S_IMODE(os.stat(vault).st_mode), 0o600)
        self.assertEqual(stat.S_IMODE(os.stat(self.profile.path("run")).st_mode), 0o700)

    def test_accounts_become_links_to_the_persons_folders(self):
        summary = prepare(self.profile, self.person.source)
        self.assertEqual(summary["accounts"], ["claude/a_1", "codex/a_2"])
        accounts = self.profile.path("data", APP_ID, "accounts")
        with open(os.path.join(accounts, "claude", "a_1.link"), encoding="utf-8") as file:
            self.assertEqual(file.read(), "/home/p/.claude-work")
        with open(os.path.join(accounts, "codex", "a_2.link"), encoding="utf-8") as file:
            self.assertEqual(file.read(), os.path.join(self.person.source.data, APP_ID, "accounts", "codex", "a_2"))
        # No login is copied: the account folders are links, never folders.
        self.assertFalse(os.path.isdir(os.path.join(accounts, "codex", "a_2")))

    def test_settings_keep_the_account_choices_and_turn_outside_access_on(self):
        prepare(self.profile, self.person.source)
        shared = read_json(self.profile.path("config", APP_ID, "settings.json"))
        self.assertEqual(shared, {"chosenAccounts": {"claude": "a_1"}, "rotateAccounts": True, "outsideAccess": True})
        self.assertEqual(read_json(self.profile.path("config", OWN_ID, "settings.json"))["theme"], "dark")
        self.assertEqual(read_json(self.profile.path("data", OWN_ID, "projects-mode.json")), {"scope": "gateway"})

    def test_signed_out_imports_nothing_from_the_person(self):
        summary = prepare(self.profile, self.person.source, sign_in=False)
        self.assertEqual(summary, {"signedIn": False, "accounts": []})
        self.assertFalse(os.path.exists(self.profile.path("config", APP_ID, "vault.json")))
        self.assertFalse(os.path.exists(self.profile.cli_config()))

    def test_the_cli_grant_matches_its_token_and_survives_a_second_prepare(self):
        prepare(self.profile, self.person.source)
        token = saved_token(self.profile)
        grants = read_json(self.profile.path("data", APP_ID, "outside-access.json"))["grants"]
        self.assertEqual(len(grants), 1)
        self.assertEqual(grants[0]["client"], CLI_CLIENT)
        self.assertEqual(grants[0]["scope"], "act")
        self.assertEqual(grants[0]["tokenHash"], hashlib.sha256(token.encode()).hexdigest())
        prepare(self.profile, self.person.source)
        self.assertEqual(saved_token(self.profile), token)
        self.assertEqual(read_json(self.profile.cli_config()), {"apiKey": "nx_cli"})

    def test_a_lost_grant_is_made_again(self):
        self.profile.make()
        first = grant_cli(self.profile, now=1)
        os.remove(self.profile.path("data", APP_ID, "outside-access.json"))
        second = grant_cli(self.profile, now=2)
        self.assertNotEqual(first, second)
        self.assertEqual(saved_token(self.profile), second)

    def test_the_cli_aims_at_the_sandbox(self):
        env = self.profile.cli_env()
        self.assertEqual(env["NEXUS_DESKTOP_SOCKET"], self.profile.path("run", APP_ID, "sessions.sock"))
        self.assertEqual(env["NEXUS_CONFIG"], self.profile.path("cli", "config.json"))


class ClientTests(unittest.TestCase):
    def test_the_driver_port_is_the_latest_logged(self):
        log = ("INFO debug driver listening on 127.0.0.1:40001\n"
               "INFO debug driver listening on 127.0.0.1:40002\n")
        self.assertEqual(sandbox_client.driver_port(log), 40002)
        self.assertIsNone(sandbox_client.driver_port("first frame on screen"))


if __name__ == "__main__":
    unittest.main()
