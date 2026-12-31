"""A project with several repositories on a machine of cloud-image-check.sh, with nobody signed in: standin.py
(cloud-image-check-standin.py) plays Nexus and the model, and passes three small public repositories on to the real
GitHub.

    python3 cloud-image-check-later.py FOLDER SECONDS new|again

`new`: the same project twice each way, in turn: cloned whole at the start (a machine with no push grant), then with
the first repository alone (a machine with one). It says when each setup ended and when the agent first answered. Then
the agent fetches a second repository, whose install runs apart from it, and is refused one the grant does not give.
On one more machine, a first message that names the second repository with "@" brings it with no call, and the host is
killed while that one installs: the install must run once more.
`again`, after a sleep: the same session fetches that one. SECONDS is how long each setup may take.
"""

import json
import os
import shutil
import statistics
import subprocess
import sys
import time

import session
from session import FOLDER, GRACE, HOME, HOST, SECONDS, App, call, check, ends, failed, say, uptime, wait_for

# The primary first. The second has a lock file, so the default setup installs for it.
REPOS = ["octocat/Hello-World", "actions/hello-world-javascript-action", "octocat/Spoon-Knife"]
FOLDERS = [repo.split("/")[1] for repo in REPOS]
ROUNDS = 2
SAVED = FOLDER + "/later.json"


def shell(*args):
    done = subprocess.run(args, capture_output=True, text=True, check=False)
    return done.returncode == 0, (done.stdout + done.stderr).strip()


def standin_log():
    with open(FOLDER + "/standin.log") as file:
        return file.read().splitlines()


def state():
    try:
        return call("wb_cloud_setup", {})["state"]
    except (OSError, KeyError, TypeError, session.Refused):
        return ""


def here(folder):
    return [name for name in FOLDERS if os.path.exists(f"{folder}/{name}/.git")]


def machine(name, later):
    """A new machine's files for the project, and the host started on them. Seconds until its setup was ready."""
    shell("systemctl", "--user", "stop", "nexus-host.service")
    if os.path.exists(HOST + "/setup.json"):
        os.remove(HOST + "/setup.json")
    # Each round installs from the registry, not from what the round before kept.
    shutil.rmtree(HOME + "/.npm", ignore_errors=True)
    cloud = {
        "machineId": "cm_check", "gatewayUrl": "http://127.0.0.1:47800",
        "setup": {"repo": REPOS[0], "grant": "made-up", "repos": [{"repo": repo, "grant": "made-up"} for repo in REPOS]},
        "project": {"projectId": "prj_check", "version": 1, "folder": name},
    }  # fmt: skip
    # The one difference: without a push grant the machine clones every repository at the start.
    if later:
        cloud["push"] = {"grant": "made-up"}
    with open(HOST + "/cloud.json", "w") as file:
        json.dump(cloud, file)
    began = uptime()
    good, said = shell("systemctl", "--user", "start", "nexus-host.service")
    check(good, f"the host starts for {name} {said}")
    ready = wait_for(f"the setup of {name}", SECONDS, lambda: state() in ("ready", "failed"))
    check(ready and state() == "ready", f"{name}: the setup is ready ({state()})")
    return began, uptime() - began


def say_to(thread, text):
    """A message to the session, and the end of the agent's turn."""
    before = len(ends(thread))
    call("wb_send", {"threadId": thread, "text": text, "images": []})
    check(wait_for("the end of the turn", 300, lambda: len(ends(thread)) > before), f"the turn ended: {text}")


def session_in(folder, text="Say hello."):
    project = call("wb_project_add", {"path": folder})["id"]
    return call("wb_thread_create", {
        "projectId": project, "agent": "claude", "model": "anthropic/claude-haiku-5-5",
        "permissionMode": "bypassPermissions", "effort": None, "via": "nexus", "text": text, "images": [],
        "worktree": None,
    })["id"]  # fmt: skip


def round_(name, later):
    """Seconds from the host's start to the setup's end and to the agent's first answer."""
    began, ready = machine(name, later)
    folder = f"{HOME}/{name}"
    told = len(standin_log())
    thread = session_in(folder)
    check(wait_for("the first answer", 180, lambda: ends(thread)), f"{name}: the agent answered")
    answered = uptime() - began
    wanted = FOLDERS[:1] if later else FOLDERS
    check(here(folder) == wanted, f"{name}: on the machine at the first answer: {here(folder)}")
    offered = any("get_repository is offered" in line for line in standin_log()[told:])
    check(offered == later, f"{name}: the agent {'has' if offered else 'does not have'} get_repository")
    say(f"{name}: setup ready {ready:.1f} s and first answer {answered:.1f} s after the host was started")
    return thread, ready, answered


def fetch(thread, repo):
    """Has the agent call get_repository, and gives what it answered."""
    told = len(standin_log())
    began = uptime()
    say_to(thread, f"fetch: `{repo}`")
    answers = [line for line in standin_log()[told:] if " fetch answered: " in line]
    check(bool(answers), f"the tool answered for {repo}")
    answer = json.loads(answers[-1].partition(" fetch answered: ")[2]) if answers else {"text": "", "error": True}
    say(f"get_repository {repo} after {uptime() - began:.1f} s ({'an error' if answer['error'] else 'ok'}): {answer['text'][:600]}")
    return answer


def clean(at):
    return shell("git", "-C", at, "status", "--porcelain") == (True, "")


def fetched(thread, folder, repo):
    name = repo.split("/")[1]
    at = f"{folder}/{name}"
    answer = fetch(thread, repo)
    check(not answer["error"] and os.path.exists(at + "/.git"), f"{name} arrived")
    good, branch = shell("git", "-C", at, "rev-parse", "--abbrev-ref", "HEAD")
    check(good and branch != "HEAD", f"{name} is on a branch ({branch})")
    return at


def owed():
    """How often the script of each install that did not end yet began, as the host saved it."""
    with open(HOST + "/setup.json") as file:
        return [each.get("starts", 0) for each in json.load(file).get("installs", [])]


def cut_off(name):
    """The host is killed while the script of an install runs. Whether it was in time."""
    end = time.time() + 60
    while time.time() < end and owed() != [1]:
        time.sleep(0.05)
    process = session.host_process()
    shell("systemctl", "--user", "kill", "-s", "SIGKILL", "nexus-host.service")
    in_time = owed() == [1]
    check(in_time, f"{name}: the host was killed while the install ran")
    back = wait_for("the next host", GRACE, lambda: session.host_process() not in ("0", "", process) and App())
    check(back, f"{name}: the host is back")
    return in_time


def named():
    """A first message that names a repository: it arrives with no call from the agent, and no other one does."""
    name = "image-check-named"
    machine(name, True)
    folder = f"{HOME}/{name}"
    began = uptime()
    thread = session_in(folder, f"Read @{FOLDERS[1]}/README.md")
    arrived = wait_for("the named repository", 120, lambda: os.path.exists(f"{folder}/{FOLDERS[1]}/.git"))
    check(arrived, f"{name}: {FOLDERS[1]} arrived with no call")
    say(f"{name}: {FOLDERS[1]} was there {uptime() - began:.1f} s after the session was asked for")
    cut = cut_off(name)
    check(wait_for("the first answer", 180, lambda: ends(thread)), f"{name}: the agent answered")
    check(here(folder) == FOLDERS[:2], f"{name}: only the named one was fetched: {here(folder)}")
    # Waits for its install, which the next machine's start would cut off.
    waited = fetch(thread, REPOS[1])
    if cut:
        check("install has run" in waited["text"], f"{name}: the install that was cut off ran again")
        check(os.path.isdir(f"{folder}/{FOLDERS[1]}/node_modules") and clean(f"{folder}/{FOLDERS[1]}"), f"{name}: what it installed is there, and git finds no change")
        check(owed() == [], f"{name}: no install is owed any more")


def new():
    with open(FOLDER + "/public", "w") as file:
        file.write("\n".join(REPOS))
    session.stand_in()
    if not check(wait_for("the stand-in", GRACE, lambda: os.path.exists(FOLDER + "/ports")), "the stand-in is up"):
        return
    shell("git", "config", "--global", "http.proxy", "http://127.0.0.1:47801")
    shell("git", "config", "--global", "http.sslCAInfo", FOLDER + "/cert.pem")
    # The agent's program starts slowly once on a new machine. Neither way pays for that.
    round_("image-check-first", False)
    named()
    times = {False: [], True: []}
    for n in range(ROUNDS):
        for later in (False, True):
            name = f"image-check-{'later' if later else 'all'}-{n + 1}"
            thread, ready, answered = round_(name, later)
            times[later].append((ready, answered))
    for later, label in ((False, "all cloned at the start"), (True, "the first repository alone")):
        ready, answered = (statistics.median(each) for each in zip(*times[later]))
        say(f"TIMES {label}: setup ready {ready:.1f} s, first answer {answered:.1f} s (median of {ROUNDS})")

    folder = f"{HOME}/{name}"
    second = fetched(thread, folder, REPOS[1])
    waited = fetch(thread, REPOS[1])
    check("install has run" in waited["text"], "the install of the second repository ran apart from the agent")
    check(os.path.isdir(second + "/node_modules") and clean(second), "what it installed is there, and git finds no change")

    with open(FOLDER + "/refused", "w") as file:
        file.write(REPOS[2])
    refused = fetch(thread, REPOS[2])
    check(refused["error"] and not os.path.exists(f"{folder}/{FOLDERS[2]}"), "a repository the grant refuses leaves nothing")
    check("no access" in refused["text"], "the agent is told that access is missing")
    os.remove(FOLDER + "/refused")
    outside = fetch(thread, "nexus-xyz/nexus")
    check(outside["error"] and not os.path.exists(folder + "/nexus"), "a repository outside the project is refused")
    with open(SAVED, "w") as file:
        json.dump({"thread": thread, "folder": folder}, file)


def again():
    with open(SAVED) as file:
        saved = json.load(file)
    thread, folder = saved["thread"], saved["folder"]
    if not check(wait_for("the host", GRACE, App), "the host answers after the sleep"):
        return
    check(here(folder) == FOLDERS[:2], f"after the sleep the machine has {here(folder)}")
    third = fetched(thread, folder, REPOS[2])
    check(clean(third) and clean(f"{folder}/{FOLDERS[1]}"), "git finds no change in what was fetched")


def main():
    again() if session.WHICH == "again" else new()
    say("all worked" if not failed else f"{len(failed)} failed: " + "; ".join(failed))
    return 1 if failed else 0


if __name__ == "__main__":
    try:
        code = main()
    except Exception as error:  # what failed is a result too
        say(f"FAILED: {type(error).__name__}: {error}")
        code = 1
    sys.exit(code)
