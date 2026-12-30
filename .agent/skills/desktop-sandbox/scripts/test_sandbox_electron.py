"""Tests for the Electron app in a sandbox. From this folder: python3 -m unittest test_sandbox_electron"""

import json
import os
import stat
import sys
import tempfile
import unittest
from unittest import mock

sys.path.insert(0, os.path.dirname(os.path.realpath(__file__)))

import sandbox_electron as electron
from sandbox_profile import Fail, Profile, read_json

GATEWAY = "https://gw.example"


def write(path, value, mode=None):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w", encoding="utf-8") as file:
        file.write(value if isinstance(value, str) else json.dumps(value))
    if mode is not None:
        os.chmod(path, mode)


class Person:
    """A fake home: the Electron app signed in to GATEWAY, its plans and settings, and the GPUI app beside it."""

    def __init__(self, home, electron_signed_in=True, gpui_signed_in=True):
        self.home = home
        self.config = os.path.join(home, ".config")
        own = os.path.join(self.config, electron.ELECTRON_ID)
        write(os.path.join(own, "settings.json"), {"gatewayUrl": GATEWAY + "/"})
        if electron_signed_in:
            write(os.path.join(own, "vault.json"), {GATEWAY: "nx_electron", GATEWAY + "#e2e-device": "dev_secret",
                                                    "https://other.example": "nx_other"}, mode=0o600)
        write(os.path.join(own, "plans.json"), {"owner": "abc", "approvals": []})
        write(os.path.join(own, "engine", "settings.json"), {"gatewayUrl": GATEWAY, "org": "org_1"})
        write(os.path.join(own, "engine", "vault.json"), {"mcp": "secret"})
        write(os.path.join(self.config, electron.PREFS_FOLDER, "desktop.json"),
              {"theme": "dark", "shortcut": "Alt+Space", "openAtLogin": True, "onboarding": None})
        if gpui_signed_in:
            write(os.path.join(self.config, electron.GPUI_ID, "vault.json"), {GATEWAY: "nx_gpui"}, mode=0o600)
        self.source = electron.ElectronSource(home=home, env={})
        write(self.source.cli_config, {"apiKey": "nx_cli"}, mode=0o600)


class ElectronProfileTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.home = os.path.join(self.temp.name, "home")
        self.profile = Profile("demo", base=os.path.join(self.temp.name, "sandboxes"))

    def tearDown(self):
        self.temp.cleanup()

    def vault(self):
        return self.profile.path("config", electron.ELECTRON_ID, "vault.json")

    def test_the_sign_in_and_device_key_come_from_the_electron_app_privately(self):
        summary = electron.prepare(self.profile, Person(self.home).source)
        self.assertEqual(summary, {"signedIn": True, "signIn": {"from": "electron", "gateway": GATEWAY,
                                                                "device": True}})
        # Only this Gateway's token and device key: another Gateway's token stays with the person.
        self.assertEqual(read_json(self.vault()), {GATEWAY: "nx_electron", GATEWAY + "#e2e-device": "dev_secret"})
        self.assertEqual(stat.S_IMODE(os.stat(self.vault()).st_mode), 0o600)
        for private in (os.path.join("config", electron.ELECTRON_ID), os.path.join("data", electron.ELECTRON_ID),
                        os.path.join("config", electron.PREFS_FOLDER), "run", "cli"):
            self.assertEqual(stat.S_IMODE(os.stat(self.profile.path(private)).st_mode), 0o700)

    def test_the_cli_config_is_private_and_copied_only_once(self):
        source = Person(self.home).source
        electron.prepare(self.profile, source)
        self.assertEqual(stat.S_IMODE(os.stat(self.profile.cli_config()).st_mode), 0o600)
        write(source.cli_config, {"apiKey": "changed"})
        electron.prepare(self.profile, source)
        self.assertEqual(read_json(self.profile.cli_config()), {"apiKey": "nx_cli"})

    def test_the_gpui_apps_token_serves_when_the_electron_app_has_none(self):
        summary = electron.prepare(self.profile, Person(self.home, electron_signed_in=False).source)
        self.assertEqual(summary["signIn"], {"from": "gpui", "gateway": GATEWAY, "device": False})
        self.assertEqual(read_json(self.vault()), {GATEWAY: "nx_gpui"})

    def test_signed_in_nowhere_leaves_the_sandbox_signed_out(self):
        summary = electron.prepare(self.profile, Person(self.home, False, False).source)
        self.assertEqual(summary, {"signedIn": False, "signIn": None})
        self.assertFalse(os.path.exists(self.vault()))

    def test_no_sign_in_takes_nothing_of_the_persons_but_still_quiets_the_app(self):
        electron.prepare(self.profile, Person(self.home).source, sign_in=False)
        own = self.profile.path("config", electron.ELECTRON_ID)
        self.assertEqual(sorted(os.listdir(own)), [])
        self.assertFalse(os.path.exists(self.profile.cli_config()))
        self.assertEqual(read_json(electron.profile_prefs(self.profile))["onboarding"], "done")

    def test_settings_and_plans_come_once_and_never_the_engines_secrets(self):
        person = Person(self.home)
        electron.prepare(self.profile, person.source)
        own = self.profile.path("config", electron.ELECTRON_ID)
        self.assertEqual(read_json(os.path.join(own, "plans.json")), {"owner": "abc", "approvals": []})
        self.assertEqual(read_json(os.path.join(own, "engine", "settings.json"))["org"], "org_1")
        self.assertEqual(stat.S_IMODE(os.stat(os.path.join(own, "plans.json")).st_mode), 0o600)
        self.assertFalse(os.path.exists(os.path.join(own, "engine", "vault.json")))
        self.assertEqual(read_json(os.path.join(own, "settings.json")), {"gatewayUrl": GATEWAY})
        # What the sandbox changed since stays on the next `up`.
        write(os.path.join(own, "plans.json"), {"owner": "changed here"})
        electron.prepare(self.profile, person.source)
        self.assertEqual(read_json(os.path.join(own, "plans.json")), {"owner": "changed here"})

    def test_the_persons_prefs_come_without_shortcut_login_start_or_first_steps(self):
        person = Person(self.home)
        electron.prepare(self.profile, person.source)
        prefs = read_json(electron.profile_prefs(self.profile))
        self.assertEqual(prefs, {"theme": "dark", "shortcut": None, "openAtLogin": False, "onboarding": "done",
                                 "keepAgents": True})
        # A choice made in the sandbox survives the next `up`; the four rules hold again.
        write(electron.profile_prefs(self.profile), dict(prefs, theme="light", shortcut="Alt+X"))
        electron.prepare(self.profile, person.source)
        again = read_json(electron.profile_prefs(self.profile))
        self.assertEqual((again["theme"], again["shortcut"]), ("light", None))


class GatewayTests(unittest.TestCase):
    def source(self, files, env=None):
        temp = tempfile.mkdtemp()
        self.addCleanup(lambda: __import__("shutil").rmtree(temp))
        for path, value in files.items():
            write(os.path.join(temp, ".config", path), value)
        return electron.ElectronSource(home=temp, env=env or {})

    def test_the_engines_settings_win_then_its_own_then_the_gpui_apps(self):
        own, engine = f"{electron.ELECTRON_ID}/settings.json", f"{electron.ELECTRON_ID}/engine/settings.json"
        gpui = f"{electron.GPUI_OWN_ID}/settings.json"
        self.assertEqual(electron.gateway(self.source({engine: {"gatewayUrl": "https://a"}, own: {"gatewayUrl": "https://b"},
                                                       gpui: {"gatewayUrl": "https://c"}})), "https://a")
        self.assertEqual(electron.gateway(self.source({own: {"gatewayUrl": "https://b/"}, gpui: {"gatewayUrl": "https://c"}})),
                         "https://b")
        self.assertEqual(electron.gateway(self.source({gpui: {"gatewayUrl": "https://c"}})), "https://c")

    def test_then_nexus_url_then_nexus_and_the_old_name_is_the_new_one(self):
        self.assertEqual(electron.gateway(self.source({}, {"NEXUS_URL": "http://127.0.0.1:9/"})), "http://127.0.0.1:9")
        self.assertEqual(electron.gateway(self.source({})), "https://api.nexus.inc")
        own = f"{electron.ELECTRON_ID}/settings.json"
        self.assertEqual(electron.gateway(self.source({own: {"gatewayUrl": "https://api.nexus.xyz"}})),
                         "https://api.nexus.inc")


class BuildTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.app = os.path.join(self.temp.name, "desktop-next")

    def tearDown(self):
        self.temp.cleanup()

    def build(self, built=True, electron_there=True, engine=True):
        write(os.path.join(self.app, "package.json"), "{}")
        if built:
            write(os.path.join(self.app, "out", "main", "index.js"), "")
        if electron_there:
            write(electron.electron_binary(self.app), "", mode=0o755)
            write(os.path.join(os.path.dirname(electron.electron_binary(self.app)), "chrome-sandbox"), "", mode=0o755)
        if engine:
            write(os.path.join(self.app, "resources", "bin", "nexus-host"), "", mode=0o755)

    def test_a_built_folder_runs_in_its_own_electron_with_a_debugging_port(self):
        self.build()
        app = electron.resolve_app(self.app)
        self.assertEqual(app, {"kind": "dir", "path": os.path.realpath(self.app)})
        # Its sandbox helper is not setuid root, as in most checkouts: Chromium runs without its sandbox.
        self.assertEqual(electron.command(app), [electron.electron_binary(app["path"]), "--remote-debugging-port=0",
                                                 "--no-sandbox", app["path"]])
        self.assertIsNone(electron.engine_missing(app, {}))

    def test_unbuilt_folders_say_what_to_run(self):
        self.build(built=False)
        with self.assertRaisesRegex(Fail, "npm run build"):
            electron.resolve_app(self.app)
        self.build(electron_there=False)
        os.remove(electron.electron_binary(self.app))
        with self.assertRaisesRegex(Fail, "electron/install.js"):
            electron.resolve_app(self.app)
        with self.assertRaisesRegex(Fail, "no package.json"):
            electron.resolve_app(self.temp.name)
        with self.assertRaisesRegex(Fail, "neither"):
            electron.resolve_app(os.path.join(self.temp.name, "nothing"))

    def test_a_missing_engine_is_named_unless_one_is_given(self):
        self.build(engine=False)
        app = electron.resolve_app(self.app)
        self.assertIn("npm run get", electron.engine_missing(app, {}))
        self.assertIsNone(electron.engine_missing(app, {"NEXUS_HOST_BINARY": "/x/nexus-host"}))

    def test_a_packaged_program_runs_as_it_is(self):
        program = os.path.join(self.temp.name, "Nexus.AppImage")
        write(program, "", mode=0o755)
        app = electron.resolve_app(program)
        self.assertEqual(app["kind"], "binary")
        # No helper beside it to judge by: its own sandbox stays on.
        self.assertEqual(electron.command(app), [os.path.realpath(program), "--remote-debugging-port=0"])

    def test_the_env_keeps_the_app_in_the_sandbox(self):
        profile = Profile("demo", base=self.temp.name)
        app = {"kind": "binary", "path": "/a/Nexus.AppImage"}
        env = electron.env(profile, app, share_keyring=False)
        self.assertEqual(env["NEXUS_ELECTRON_USER_DATA"], profile.path("config", electron.PREFS_FOLDER))
        self.assertEqual(env["NEXUS_DESKTOP_DATA_DIR"], profile.path("data", electron.ELECTRON_ID))
        self.assertEqual(env["NEXUS_DESKTOP_KEYCHAIN"], "file")
        self.assertEqual(env["APPIMAGE_EXTRACT_AND_RUN"], "1")
        # Shared, the app picks its usual stores: the sign-in still in the sandbox's file, plan tokens in the keyring.
        self.assertNotIn("NEXUS_DESKTOP_KEYCHAIN", electron.env(profile, app, share_keyring=True))

    def test_the_debugging_port_is_the_latest_printed(self):
        log = ("DevTools listening on ws://127.0.0.1:41001/devtools/browser/a\n"
               "[main] started\nDevTools listening on ws://127.0.0.1:41002/devtools/browser/b\n")
        self.assertEqual(electron.debug_port(log), 41002)
        self.assertIsNone(electron.debug_port("[main] started 0.1.0 on linux"))


class DriveTests(unittest.TestCase):
    """`drive` against stand-in drivers: what it makes of an answer, an error and silence."""

    def drive_with(self, script, request=None):
        with tempfile.TemporaryDirectory() as temp:
            driver = os.path.join(temp, "driver.mjs")
            write(driver, script)
            with mock.patch.object(electron, "DRIVER", driver):
                return electron.drive({"electron": {"kind": "dir", "path": temp}}, 1, request or {"cmd": "ready"})

    def test_the_answer_is_the_last_line(self):
        self.assertEqual(self.drive_with("console.log('noise'); console.log(JSON.stringify({ ready: true }))"),
                         {"ready": True})

    def test_an_error_becomes_a_refusal(self):
        with self.assertRaisesRegex(Fail, "nothing on the page matches"):
            self.drive_with("console.log(JSON.stringify({ error: 'nothing on the page matches' })); process.exit(1)")
        with self.assertRaisesRegex(Fail, "boom"):
            self.drive_with("console.error('boom'); process.exit(3)")

    def test_the_request_reaches_the_driver_as_json(self):
        answer = self.drive_with("console.log(process.argv[4])", {"cmd": "click", "role": "button", "name": "Go"})
        self.assertEqual(answer, {"cmd": "click", "role": "button", "name": "Go"})


if __name__ == "__main__":
    unittest.main()
