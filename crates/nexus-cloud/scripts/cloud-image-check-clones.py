"""How long the repositories of a project take to clone, on a machine of cloud-image-check.sh, with nobody signed in:
standin.py (cloud-image-check-standin.py) plays Nexus, and passes public repositories on to the real GitHub.

    python3 cloud-image-check-clones.py FOLDER SECONDS [small|one|five|place|start|home]

With a last word, the host sets up a project at once, as on a person's new machine, where the change of the home folder
comes in the middle or later: `small` is one small repository in a project with no script of its own, `one` the primary,
`five` all of REPOS. Then an agent starts and gives its first answer. It says when each step ended and when the folder
changed. Then the same setup once more, on the folder that came, says what the first one cost by coming early.

`place` sets nothing up: how fast the agent's program is read and starts from the home folder and from outside it, as
the machine starts and again once the folder changed. `start` sets nothing up either: a session without a project, asked for
as soon as the host answers, whose agent has to launch within COLD_LAUNCH seconds, and then the first look at each large
program that nothing opened yet. `home` runs cloud-image-check-home.sh in place of all this.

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
import shutil
import statistics
import subprocess
import sys
import time

import session
from session import FOLDER, GRACE, HOME, HOST, RELEASE, SECONDS, App, Change, Waits, begin, call, check, disk, disk_since, ends, failed, home, say, steps, uptime, wait_for

# Public ones, the primary first. The fifth waits for a free place.
REPOS = ["nexus-xyz/nexus", "rust-lang/cargo", "vitejs/vite", "astral-sh/uv", "withastro/astro"]
# Small, public, and with no lock file: a setup has nothing to install.
SMALL = ["octocat/Hello-World"]
# Makes one file that the primary ignores, as an install does.
MADE = "node_modules/image-check"
SCRIPT = f"#!/bin/sh\ncd nexus 2>/dev/null\nmkdir -p node_modules && echo made > {MADE}\n"
FIRST = {"small": (SMALL, None), "one": (REPOS[:1], SCRIPT), "five": (REPOS, SCRIPT)}
AT_ONCE = 4
ROUNDS = 3
# Seconds an agent may take to launch on a machine that just came, where nothing opened its program before.
COLD_LAUNCH = 5
LAUNCH = re.compile(r"\blaunch ([\d.]+) (ms|s)\b")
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


def round_(name, repos, script=SCRIPT, all_steps=False):
    """One setup of a project with `repos`: what the host logged for each clone. With `all_steps`, also says when each state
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
    # A new machine's log may still be empty: then all of it is of this round.
    after = ["--after-cursor", cursor.rpartition("-- cursor: ")[2].strip()] if "-- cursor: " in cursor else []
    began = uptime()
    good, said = shell("systemctl", "--user", "start", "nexus-host.service")
    check(good, f"the host starts for {name} {said}")

    def log():
        return shell("journalctl", "--user", "-u", "nexus-host.service", *after, "--no-pager", "-o", "short-monotonic")[1]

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
    if all_steps:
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


def first_answer(ready, limit=None):
    """Starts an agent and waits for its first step. A start that the app would not wait for fails, and is timed on.
    With a limit, so does an agent that took more seconds than that to launch."""
    thread = None
    with Waits("the start"):
        began, asked, busy = uptime(), time.time(), disk()
        try:
            thread = begin()[1]
            say(f"the session was made in {uptime() - began:.1f} s")
        except TimeoutError:
            check(False, "the session was made before the app gave up")
        good = check(wait_for("the agent's first step", 120, lambda: steps("agent-new")), "the agent works")
        first = uptime()
        say("the disk until then:", disk_since(busy))
    if good:
        say(f"the agent's first step came {first - began:.1f} s after the session was asked for, {first - ready:.1f} s after the setup")
    # What the wait was spent on: what the host logged meanwhile, and when the agent called the model. Long numbers and
    # addresses are cut out.
    meanwhile = []
    for part in (f"journalctl --user -u nexus-host.service --since=@{asked:.0f} --no-pager -o short-unix", f"cat {FOLDER}/standin.log"):
        for line in shell("sh", "-c", part)[1].splitlines():
            at, _, said = line.partition(" ")
            if re.fullmatch(r"\d+\.\d+", at) and float(at) >= asked - 0.1:
                meanwhile.append((float(at) - asked, re.sub(r"^\S+ (?=\S+\[\d+\]: )", "", said)))
    launch = next((found for _, said in meanwhile if (found := LAUNCH.search(said))), None)
    for at, said in sorted(meanwhile)[:60]:
        say(f"{at:.1f} s after the session was asked for:", re.sub(r"([0-9]{1,3}\.){3}[0-9]{1,3}|[0-9a-f]{12,}", "*", said)[:300])
    if limit and check(launch is not None, "the host said how long the agent took to launch"):
        took = float(launch[1]) / (1000 if launch[2] == "ms" else 1)
        check(took <= limit, f"the agent launched within {limit} s ({took:.2f} s)")
    open(RELEASE, "w").close()
    if thread:
        wait_for("the end of the turn", 60, lambda: ends(thread))


def timed(*args):
    """Seconds a program took, or why it did not work."""
    began = uptime()
    try:
        done = subprocess.run(args, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, check=False, timeout=180)
    except (OSError, subprocess.TimeoutExpired) as error:
        return type(error).__name__
    return f"{uptime() - began:.2f} s" if done.returncode == 0 else f"failed after {uptime() - began:.2f} s"


def forget():
    """Empties the machine's memory of files, so the next read goes to where they are."""
    return shell("sudo", "-n", "sh", "-c", "sync; echo 3 > /proc/sys/vm/drop_caches")[0]


def on(path):
    return shell("stat", "-f", "-c", "%T", path)[1]


def read(what, path):
    size = os.stat(path).st_size / 1e6
    say(f"{what} is on {on(path)}: {size:.0f} MB read in {timed('cat', path)}")


def place():
    """Where the agent's program is fast."""
    change = Change()
    change.start()
    claude = os.path.realpath(HOME + "/.local/bin/claude")
    outside = "/var/tmp/nexus-image-check-claude"
    found = "find /usr /opt -xdev -type f -size +30M -printf '%s %p\\n' 2>/dev/null | sort -rn | head -n 4"
    others = None
    # Before the memory is emptied: that waits until the disk has written everything, and the busy time is over then.
    busy = disk()
    say(f"claude from the home folder ({on(claude)}), as the machine came, says its version in {timed(claude, '--version')}")
    say("the disk meanwhile:", disk_since(busy))
    # That start read a part of it. This is the first read of the rest: from the disk, or from elsewhere?
    busy = disk()
    with Waits("the first read of all of it", root=os.getpid()):
        read("claude in the home folder, as the machine came,", claude)
    say("the disk meanwhile:", disk_since(busy))
    for when in ("as the machine starts", "once the home folder changed"):
        say(f"{when}:", "nothing is in memory" if forget() else "what is in memory could not be dropped")
        say(f"claude from the home folder ({on(claude)}) says its version in {timed(claude, '--version')}, again in {timed(claude, '--version')}")
        # Next, as the folder can change within the minute. The copy reads all of the program from the home folder.
        shutil.copy2(claude, outside)
        forget()
        say(f"a copy outside ({on(outside)}) says its version in {timed(outside, '--version')}, again in {timed(outside, '--version')}")
        forget()
        read("the copy outside", outside)
        forget()
        say(f"claude from the home folder says its version in {timed(claude, '--version')}, read before")
        forget()
        read("claude in the home folder, read before,", claude)
        os.remove(outside)
        if others is None:
            say("the home folder", "is still the first one" if change.at is None else f"changed meanwhile, at up {change.at:.1f} s")
            # Programs of the image outside the home folder that nothing read yet, the largest first.
            others = [line.partition(" ")[2] for line in shell("sh", "-c", found)[1].splitlines()]
            say(f"found {len(others)} large programs outside it")
        for other in others:
            read(other, other)
        if when.startswith("as"):
            if not wait_for("the home folder to change", SECONDS, lambda: change.at is not None):
                return
            say(f"the home folder changed at up {change.at:.1f} s")


def received():
    """MB that came over the network so far, but for what the machine says to itself."""
    with open("/proc/net/dev") as file:
        told = [line.partition(":") for line in file if ":" in line]
    return sum(int(rest.split()[0]) for name, _, rest in told if name.strip() != "lo") / 1e6


def looked(what, path):
    """The first look at a file. While the home folder is the first one, its content comes over the network, and a look
    waits until all of it is there."""
    began, came = uptime(), received()
    try:
        path = os.path.realpath(path)
        size = os.stat(path).st_size / 1e6
    except OSError as error:
        say(f"{what}: {type(error).__name__}")
        return
    say(f"the first look at {what}: {uptime() - began:.2f} s, {size:.0f} MB on {on(path)}, the machine received {received() - came:.0f} MB meanwhile")


def first_files():
    """What boat fetches first on a machine of this image: how long its list is, and where the start's programs are in it."""
    try:
        with open(HOME + "/.ascii/playbook.json") as file:
            text = file.read()
    except OSError as error:
        say(f"the list of first files: {type(error).__name__}")
        return
    try:
        told = json.loads(text)
    except ValueError:
        told = None
    say(f"the list of first files: {len(text)} bytes, {type(told).__name__}")
    # Only the image's own programs are named here, and everything else is counted.
    paths = re.findall(r'"([^"]*/[^"]*)"', text)
    ours = [place for place, path in enumerate(paths) if re.search(r"(^|/)(\.nexus|\.local|\.ascii|usr|opt|etc|lib)/", path)]
    say(f"the list of first files has {len(paths)} paths, {len(ours)} of them in the image's own folders")
    for name, own in (("nexus-host", r"\.nexus/host/[^/]+/nexus-host$"), ("claude", r"\.local/(bin|lib)/.*claude[^/]*$"), ("codex", r"\.local/(bin|lib)/.*codex[^/]*$")):
        at = [place for place, path in enumerate(paths) if re.search(own, path)]
        say(f"the list of first files: {name}", f"at {at[:5]}" if at else "is not in it")


def as_sent():
    """A first message without a project, on a machine that just came."""
    change = Change()
    change.start()
    files = time.time() - os.stat(HOST + "/cloud.json").st_mtime
    at = uptime() - files
    began = shell("systemctl", "--user", "show", "nexus-host.service", "-p", "ExecMainStartTimestampMonotonic", "--value")[1]
    say(f"the check began {files:.1f} s after the machine got its files, the host {int(began) / 1e6 - at:.1f} s after" if began.isdigit() else f"the host did not begin: {began}")
    first_files()
    if not check(wait_for("the host", GRACE, App), "the host answers"):
        return
    asked = uptime()
    say(f"the session is asked for {asked - at:.1f} s after the machine got its files, which received {received():.0f} MB until then")
    first_answer(asked, COLD_LAUNCH)
    unit = shell("systemctl", "--user", "show", "nexus-agent-read.service", "-p", "LoadState,ActiveState,Result,ExecMainStartTimestampMonotonic,ExecMainExitTimestampMonotonic")[1]
    say("the early read of the agent's program:", " ".join(unit.split()))
    say(f"the first answer was there {uptime() - at:.1f} s after the machine got its files")
    say("the home folder", "is still the first one" if change.at is None else f"changed at up {change.at:.1f} s")
    for what in ("codex", "opencode", "uv"):
        looked(what, f"{HOME}/.local/bin/{what}")
    looked("the Nexus CLI", HOME + "/.nexus/lib/nexus")
    looked("claude, again", HOME + "/.local/bin/claude")
    packed()


def packed():
    """The same version of the agent's program from where its maker publishes it, to compare with the machine's own."""
    good, said = shell(HOME + "/.local/bin/claude", "--version")
    version = said.split(" ")[0]
    if not good or not re.fullmatch(r"[0-9.]+", version):
        say(f"claude does not say its version: {said[:100]}")
        return
    name, folder = "claude-code-linux-x64", "/var/tmp/nexus-image-check-packed"
    os.makedirs(folder, exist_ok=True)
    url = f"https://registry.npmjs.org/@anthropic-ai/{name}/-/{name}-{version}.tgz"
    took = timed("curl", "-fsSL", "-o", folder + "/packed", url)
    size = os.stat(folder + "/packed").st_size / 1e6 if os.path.exists(folder + "/packed") else 0
    say(f"claude {version} as published: {size:.0f} MB came in {took}, unpacked in {timed('tar', '-xzf', folder + '/packed', '-C', folder)}")
    shutil.rmtree(folder)


def kept(name, repos):
    """Whether git finds every repository of the round whole, with nothing changed in it, and what the script made there."""
    folder = f"{HOME}/image-check-{name}"
    found = [os.path.dirname(at) for at in glob.glob(folder + "/.git") + glob.glob(folder + "/*/.git")]
    whole = [shell("git", "-C", at, "status", "--porcelain") == (True, "") for at in found]
    if repos[0] == REPOS[0]:
        check(any(os.path.exists(f"{at}/{MADE}") for at in found), f"{name}: what the setup script made is in the clone")
    check(len(whole) == len(repos) and all(whole), f"{name}: git finds {sum(whole)} of {len(repos)} repositories whole")


def at_once(kind):
    """The setup of a new machine: nothing waits for the change of the home folder."""
    repos, script = FIRST[kind]
    change = Change()
    change.start()
    # Written as the machine was made.
    made = time.time() - os.stat(HOST + "/cloud.json").st_mtime
    say(f"{made:.0f} s after the machine got its files the home folder is on {on(HOME)}")
    use_stand_in()
    if not check(change.at is None, "the home folder is still the one the machine started with"):
        return
    clones = round_(f"{kind}-first", repos, script, all_steps=True)
    ended = uptime()
    first_answer(ended)
    kept(f"{kind}-first", repos)
    if kind == "five":
        most = most_at_once(clones)
        check(1 < most <= AT_ONCE, f"at most {AT_ONCE} clones at once ({most})")
    if not wait_for("the home folder to change", SECONDS, lambda: change.at is not None):
        return
    say(f"the home folder changed at up {change.at:.1f} s, {abs(change.at - ended):.1f} s {'before' if change.at < ended else 'after'} the setup ended; it is on {on(HOME)} now")
    kept(f"{kind}-first", repos)
    round_(f"{kind}-again", repos, script, all_steps=True)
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
    if sys.argv[3:] == ["home"]:
        # As early as it can, so without the stand-in.
        return subprocess.run(["bash", FOLDER + "/home.sh", str(SECONDS)], stderr=subprocess.STDOUT, check=False).returncode
    first = home()
    with open(FOLDER + "/public", "w") as file:
        file.write("\n".join(REPOS + SMALL))
    session.stand_in()
    if not check(wait_for("the stand-in", GRACE, lambda: os.path.exists(FOLDER + "/ports")), "the stand-in is up"):
        return 1
    if len(sys.argv) > 3:
        {"place": place, "start": as_sent}.get(sys.argv[3], lambda: at_once(sys.argv[3]))()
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
