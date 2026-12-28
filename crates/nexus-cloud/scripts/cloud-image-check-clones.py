"""How long the repositories of a project take to clone, on a machine of cloud-image-check.sh, with nobody signed in:
standin.py (cloud-image-check-standin.py) plays Nexus, and passes public repositories on to the real GitHub.

    python3 cloud-image-check-clones.py FOLDER SECONDS [small|one|five]

With a last word, the host sets up a project at once, as on a person's new machine, where the change of the home folder
comes in the middle or later: `small` is one small repository in a project with no script of its own, `one` the primary,
`five` all of REPOS. It says when each step ended and when the folder changed. Then the same setup once more, on the
folder that came, says what the first one cost by coming early.

Without it, once boat changed what is mounted at the home folder (at most SECONDS), the host sets up a project ROUNDS times with the
primary alone and ROUNDS times with all of REPOS, in turn, each time as on a new machine. The host's own log lines say
when each clone began, how long its token and the clone took. A clone by git itself, past the stand-in and through it,
says what the stand-in costs. Exit 0 when every clone was made and at most four ran at once.
"""

import base64
import glob
import json
import os
import re
import statistics
import subprocess
import sys
import threading
import time

import session
from session import FOLDER, GRACE, HOME, HOST, SECONDS, App, call, check, failed, home, say, uptime, wait_for

# Public ones, the primary first. The fifth waits for a free place.
REPOS = ["nexus-xyz/nexus", "rust-lang/cargo", "vitejs/vite", "astral-sh/uv", "withastro/astro"]
# Small, public, and with no lock file: a setup has nothing to install.
SMALL = ["octocat/Hello-World"]
SCRIPT = "#!/bin/sh\ntrue\n"
FIRST = {"small": (SMALL, None), "one": (REPOS[:1], SCRIPT), "five": (REPOS, SCRIPT)}
AT_ONCE = 4
ROUNDS = 3
# As the host clones on a cloud machine.
CLONE = ["clone", "-q", "--filter=blob:none", "--depth=1", "--single-branch", "--no-tags"]
LINE = re.compile(r"setup: clone (\d+) of (\d+): began at (\d+) ms(?:, token (\d+) ms)?, clone (\d+) ms(, not done)?")


def shell(*args):
    done = subprocess.run(args, capture_output=True, text=True, check=False)
    return done.returncode == 0, (done.stdout + done.stderr).strip()


def by_git(name, *config):
    """Seconds of one clone of the primary by git itself."""
    began = uptime()
    good, said = shell("git", *config, *CLONE, f"https://github.com/{REPOS[0]}.git", f"{HOME}/image-check-{name}")
    check(good, f"git clones the primary {name} {said[-200:]}")
    return uptime() - began


def round_(name, repos, script=SCRIPT, steps=False):
    """One setup of a project with `repos`: what the host logged for each clone. With `steps`, also says when each state
    began and what else the host logged, by the clock of the other lines."""
    shell("systemctl", "--user", "stop", "nexus-host.service")
    # What the host knows of the round before. Each round has a folder of its own.
    if os.path.exists(HOST + "/setup.json"):
        os.remove(HOST + "/setup.json")
    cloud = {
        "machineId": "cm_check", "gatewayUrl": "http://127.0.0.1:47800", "push": {"grant": "made-up"},
        "setup": {"repo": repos[0], "grant": "made-up", "repos": [{"repo": repo, "grant": "made-up"} for repo in repos]},
        "project": {"projectId": "prj_check", "version": 1, "folder": f"image-check-{name}"},
    }  # fmt: skip
    if script:
        cloud["project"]["script"] = script
    with open(HOST + "/cloud.json", "w") as file:
        json.dump(cloud, file)
    _, cursor = shell("journalctl", "--user", "-u", "nexus-host.service", "-n", "0", "--show-cursor", "--no-pager")
    cursor = cursor.rpartition("-- cursor: ")[2].strip()
    began = uptime()
    good, said = shell("systemctl", "--user", "start", "nexus-host.service")
    check(good, f"the host starts for {name} {said}")

    def log():
        return shell("journalctl", "--user", "-u", "nexus-host.service", "--after-cursor", cursor, "--no-pager", "-o", "short-monotonic")[1]

    def state():
        try:
            return call("wb_cloud_setup", {})["state"]
        except (OSError, KeyError, TypeError, session.Refused):
            return ""

    seen, end = [], time.time() + 240
    while time.time() < end and not (seen and seen[-1][0] in ("ready", "failed")):
        now = state() or "no answer"
        if not seen or seen[-1][0] != now:
            seen.append((now, uptime()))
        time.sleep(0.1)
    if steps:
        say(f"{name}: {seen[-1][0]} {seen[-1][1] - began:.1f} s after the host was started at up {began:.1f} s:", ", ".join(f"{what} at {at:.1f}" for what, at in seen))
        for line in log().splitlines():
            if "nexus-workbench: setup:" in line and not LINE.search(line):
                say("the host said:", line[:400])
    clones = [
        {"number": int(n), "began": int(began), "token": int(token or 0), "clone": int(took), "done": not cut}
        for n, _, began, token, took, cut in LINE.findall(log())
    ]
    clones.sort(key=lambda one: one["number"])
    for one in clones:
        say(f"{name}: clone {one['number']} ({repos[one['number'] - 1]}) began at {one['began']} ms, token {one['token']} ms, clone {one['clone']} ms")
    made = state() == "ready" and [one["number"] for one in clones] == list(range(1, len(repos) + 1)) and all(one["done"] for one in clones)
    if not check(made, f"{name}: all {len(repos)} repositories are there ({state()}, {len(clones)} clones)"):
        say("the host said:", log()[-3000:])
    return clones


class Change(threading.Thread):
    """Sees when the home folder becomes another one."""

    def __init__(self):
        super().__init__(daemon=True)
        self.first, self.at = home(), None

    def run(self):
        while home() == self.first:
            time.sleep(0.1)
        self.at = uptime()


def kept(name, repos):
    """Whether git finds every repository of the round whole, with nothing changed in it."""
    folder = f"{HOME}/image-check-{name}"
    found = [os.path.dirname(at) for at in glob.glob(folder + "/.git") + glob.glob(folder + "/*/.git")]
    whole = [shell("git", "-C", at, "status", "--porcelain") == (True, "") for at in found]
    return check(len(whole) == len(repos) and all(whole), f"{name}: git finds {sum(whole)} of {len(repos)} repositories whole")


def at_once(kind):
    """The setup of a new machine: nothing waits for the change of the home folder."""
    repos, script = FIRST[kind]
    change = Change()
    change.start()
    # Written as the machine was made.
    made = time.time() - os.stat(HOST + "/cloud.json").st_mtime
    kind_of = lambda: shell("stat", "-f", "-c", "%T", HOME)[1]
    say(f"{made:.0f} s after the machine got its files the home folder is on {kind_of()}")
    use_stand_in()
    if not check(change.at is None, "the home folder is still the one the machine started with"):
        return
    clones = round_(f"{kind}-first", repos, script, steps=True)
    ended = uptime()
    kept(f"{kind}-first", repos)
    if kind == "five":
        most = most_at_once(clones)
        check(1 < most <= AT_ONCE, f"at most {AT_ONCE} clones at once ({most})")
    if not wait_for("the home folder to change", SECONDS, lambda: change.at is not None):
        return
    say(f"the home folder changed at up {change.at:.1f} s, {abs(change.at - ended):.1f} s {'before' if change.at < ended else 'after'} the setup ended; it is on {kind_of()} now")
    kept(f"{kind}-first", repos)
    round_(f"{kind}-again", repos, script, steps=True)
    kept(f"{kind}-again", repos)


def use_stand_in():
    shell("git", "config", "--global", "http.proxy", "http://127.0.0.1:47801")
    shell("git", "config", "--global", "http.sslCAInfo", FOLDER + "/cert.pem")


def most_at_once(clones):
    """The most clones that ran at the same time. One that ends as another begins does not count with it."""
    # A clone's start is told once it has its token.
    spans = [(one["began"], one["began"] + one["clone"]) for one in clones]
    return max((sum(a <= at < b for a, b in spans) for at, _ in spans), default=0)


def main():
    first = home()
    with open(FOLDER + "/public", "w") as file:
        file.write("\n".join(REPOS + SMALL))
    session.stand_in()
    if not check(wait_for("the stand-in", GRACE, lambda: os.path.exists(FOLDER + "/ports")), "the stand-in is up"):
        return 1
    if len(sys.argv) > 3:
        at_once(sys.argv[3])
        return verdict()
    # Before anything runs: this check is about the clones, not about the change.
    changed = wait_for("the home folder to change", SECONDS, lambda: home() != first)
    say("the home folder", "is another one now" if changed else "did not change")
    if not check(wait_for("the host", GRACE, App), "the host answers"):
        return 1
    session.machine_has()
    with open(FOLDER + "/credential") as file:
        given = base64.b64encode(f"x-access-token:{file.read()}".encode()).decode()
    proxy = ["-c", "http.proxy=http://127.0.0.1:47801", "-c", f"http.sslCAInfo={FOLDER}/cert.pem"]
    proxy += ["-c", f"http.https://github.com/.extraheader=Authorization: Basic {given}"]
    direct, through = [], []
    for n in range(ROUNDS):
        direct.append(by_git(f"direct-{n + 1}"))
        through.append(by_git(f"stand-in-{n + 1}", *proxy))
    say(f"git itself: direct {[f'{s:.1f}' for s in direct]} s, through the stand-in {[f'{s:.1f}' for s in through]} s")

    use_stand_in()
    alone, together = [], []
    for n in range(ROUNDS):
        alone.append(round_(f"alone-{n + 1}", REPOS[:1]))
        together.append(round_(f"together-{n + 1}", REPOS))
    if failed:
        return 1
    most = max(most_at_once(clones) for clones in together)
    check(1 < most <= AT_ONCE, f"at most {AT_ONCE} clones at once ({most})")

    def middle(rounds, value):
        return statistics.median(value(clones) for clones in rounds) / 1000

    say(f"the primary alone: {middle(alone, lambda c: c[0]['clone']):.1f} s, with the others beside it: {middle(together, lambda c: c[0]['clone']):.1f} s")
    whole = middle(together, lambda c: max(one["began"] + one["clone"] for one in c))
    one_by_one = middle(together, lambda c: sum(one["token"] + one["clone"] for one in c))
    say(f"all {len(REPOS)} together: {whole:.1f} s; their times added up: {one_by_one:.1f} s")
    return verdict()


def verdict():
    say("all worked" if not failed else f"{len(failed)} failed: " + "; ".join(failed))
    return 1 if failed else 0


if __name__ == "__main__":
    try:
        code = main()
    except Exception as error:  # what failed is a result too
        say(f"FAILED: {type(error).__name__}: {error}")
        code = 1
    sys.exit(code)
