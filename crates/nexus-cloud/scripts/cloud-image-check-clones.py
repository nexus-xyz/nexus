"""How long the repositories of a project take to clone, on a machine of cloud-image-check.sh, with nobody signed in:
standin.py (cloud-image-check-standin.py) plays Nexus, and passes public repositories on to the real GitHub.

    python3 cloud-image-check-clones.py FOLDER SECONDS

Once boat changed what is mounted at the home folder (at most SECONDS), the host sets up a project ROUNDS times with the
primary alone and ROUNDS times with all of REPOS, in turn, each time as on a new machine. The host's own log lines say
when each clone began, how long its token and the clone took. A clone by git itself, past the stand-in and through it,
says what the stand-in costs. Exit 0 when every clone was made and at most four ran at once.
"""

import base64
import json
import os
import re
import statistics
import subprocess
import sys

import session
from session import FOLDER, GRACE, HOME, HOST, SECONDS, App, call, check, failed, home, say, uptime, wait_for

# Public ones, the primary first. The fifth waits for a free place.
REPOS = ["nexus-xyz/nexus", "rust-lang/cargo", "vitejs/vite", "astral-sh/uv", "withastro/astro"]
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


def round_(name, repos):
    """One setup of a project with `repos`: what the host logged for each clone."""
    shell("systemctl", "--user", "stop", "nexus-host.service")
    # What the host knows of the round before. Each round has a folder of its own.
    if os.path.exists(HOST + "/setup.json"):
        os.remove(HOST + "/setup.json")
    cloud = {
        "machineId": "cm_check", "gatewayUrl": "http://127.0.0.1:47800", "push": {"grant": "made-up"},
        "setup": {"repo": repos[0], "grant": "made-up", "repos": [{"repo": repo, "grant": "made-up"} for repo in repos]},
        "project": {"projectId": "prj_check", "version": 1, "script": "#!/bin/sh\ntrue\n", "folder": f"image-check-{name}"},
    }  # fmt: skip
    with open(HOST + "/cloud.json", "w") as file:
        json.dump(cloud, file)
    _, cursor = shell("journalctl", "--user", "-u", "nexus-host.service", "-n", "0", "--show-cursor", "--no-pager")
    cursor = cursor.rpartition("-- cursor: ")[2].strip()
    good, said = shell("systemctl", "--user", "start", "nexus-host.service")
    check(good, f"the host starts for {name} {said}")

    def log():
        return shell("journalctl", "--user", "-u", "nexus-host.service", "--after-cursor", cursor, "--no-pager", "-o", "cat")[1]

    def state():
        try:
            return call("wb_cloud_setup", {})["state"]
        except (OSError, KeyError, TypeError, session.Refused):
            return ""

    wait_for(f"the setup of {name}", 240, lambda: state() in ("ready", "failed"))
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


def most_at_once(clones):
    """The most clones that ran at the same time. One that ends as another begins does not count with it."""
    # A clone's start is told once it has its token.
    spans = [(one["began"], one["began"] + one["clone"]) for one in clones]
    return max((sum(a <= at < b for a, b in spans) for at, _ in spans), default=0)


def main():
    first = home()
    with open(FOLDER + "/public", "w") as file:
        file.write("\n".join(REPOS))
    session.stand_in()
    if not check(wait_for("the stand-in", GRACE, lambda: os.path.exists(FOLDER + "/ports")), "the stand-in is up"):
        return 1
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

    shell("git", "config", "--global", "http.proxy", "http://127.0.0.1:47801")
    shell("git", "config", "--global", "http.sslCAInfo", FOLDER + "/cert.pem")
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
    say("all worked" if not failed else f"{len(failed)} failed: " + "; ".join(failed))
    return 1 if failed else 0


if __name__ == "__main__":
    try:
        code = main()
    except Exception as error:  # what failed is a result too
        say(f"FAILED: {type(error).__name__}: {error}")
        code = 1
    sys.exit(code)
