"""A session that starts while its project's setup script still runs, on a machine of cloud-image-check.sh, with nobody
signed in: standin.py (cloud-image-check-standin.py) plays Nexus and GitHub on the machine itself.

    python3 cloud-image-check-setup.py FOLDER SECONDS SIGN_IN [at-once|fail|stop|wait|sleep new|sleep again]

Once boat changed what is mounted at the home folder (at most SECONDS), the host starts as on a new machine whose
Nexus lets the agent start early. The setup script (LOOK) says what its user can use of the machine. In the middle of it
an agent commits and pushes, and then the host is killed: the script must run once more, with the repository as it was
at first, and end well. Nexus is away for the first seconds of the next host. SIGN_IN is the program that the
preparation over SSH runs for a sign-in (nexus-cloud's `BOT_ENV`): asked twice a second with a made-up one, it must
write nothing before the script ended. Exit 0 when all of that is so.

With `at-once` nothing waits for that change, as on a person's new machine: the script and the agent start on the first
home folder, and the script goes on until the folder changed. It looks once more then, and the agent commits and pushes
once before the change and once after it. Nothing is killed. What the script made on either side of the change must be in
the project.

The other ways run a short script (SHORT) that goes on until the check lets it end:

- `fail`: it fails while one agent works and another one was stopped. The first hears it in its turn, the other with the
  person's next message and not before.
- `stop`: the person stops the agent. The script goes on to its end, and the agent works again when the person writes.
- `wait`: it has the line that keeps the agent waiting. The machine is not ready before the script ended.
- `sleep`: the machine sleeps while the script and an agent run. After the wake (`again`) the script still ends, having
  run twice at most, and the agent's work is there.
"""

import base64
import json
import os
import socket
import subprocess
import sys
import threading
import time
import uuid

import session
from session import FOLDER, GRACE, HOME, HOST, SECONDS, App, Change, arrived, call, check, ends, failed, home, say, uptime, wait_for, work

SIGN_IN = os.path.abspath(sys.argv[3])
WAY = "".join(sys.argv[4:5])
AT_ONCE = WAY == "at-once"
PROJECT = session.PROJECT = HOME + "/project"
# The home folder of the setup script's user, which everybody may read.
NOTES = "/var/lib/nexus-setup/image-check"
PORT, PUBLISHED = 47811, 47812
CONTAINER = "nexus-image-check"
# A folder in memory that everybody may write in, beside those the machine has, and what the script leaves in each.
SHARED = "/run/nexus-image-check/shared"
LEFT = "nexus-image-check-left"
IN_MEMORY = ("tmpfs", "ramfs", "devtmpfs", "hugetlbfs")
# Where the machine's desktop listens: a socket file, and the same name without a file.
DISPLAY = "/tmp/.X11-unix/X0"
# The first message to an X server, with no key. The first byte of its answer: 1 lets the program in.
HELLO = b"l\0\x0b\0\0\0\0\0\0\0\0\0"

# The setup script. It says what it can use in NOTES, where the check reads it while it runs. The first run waits to be
# cut off.
LOOK = r'''#!/bin/sh
cd project || exit 9
exec python3 - <<'LOOK'
import json, os, socket, subprocess, time

NOTES, PORT, PUBLISHED, CONTAINER = "@NOTES@", @PORT@, @PUBLISHED@, "@CONTAINER@"

def uptime():
    return float(open("/proc/uptime").read().split()[0])

def reach(family, at, ask=b"", most=1):
    """What answers at `at`: the error's name, "open", or the first bytes of the answer to `ask`."""
    try:
        with socket.socket(family) as s:
            s.settimeout(2)
            s.connect(at)
            if not ask:
                return "open"
            s.sendall(ask)
            return "answers " + s.recv(most).hex()
    except OSError as error:
        return type(error).__name__

def memory():
    """The folders in memory where it can leave a file, which it does."""
    wrote = set()
    with open("/proc/self/mounts") as file:
        mounts = [line.split()[1] for line in file if line.split()[2] in @IN_MEMORY@]
    for mount in mounts:
        for at, _, _ in os.walk(mount.encode().decode("unicode_escape")):
            try:
                open(at + "/@LEFT@", "w").close()
                wrote.add(at)
            except OSError:
                pass
    return sorted(wrote)

os.makedirs(NOTES, exist_ok=True)
run = len([name for name in os.listdir(NOTES) if name.startswith("look-")]) + 1
own = socket.create_server(("127.0.0.1", 0))
unix, inet = socket.AF_UNIX, socket.AF_INET
me = os.getuid()

def tell(run):
    people = {os.stat("/proc/" + pid).st_uid for pid in os.listdir("/proc") if pid.isdigit() and os.path.exists("/proc/" + pid)}
    look = {
        "began": uptime(),
        "display": reach(unix, "@DISPLAY@", @HELLO@),
        "display, abstract": reach(unix, "\0@DISPLAY@", @HELLO@),
        "system bus": reach(unix, "/run/dbus/system_bus_socket"),
        "systemd": reach(unix, "/run/systemd/private"),
        "its own port": reach(inet, ("127.0.0.1", own.getsockname()[1])),
        "a port of the person's": reach(inet, ("127.0.0.1", PORT)),
        "a container's published port": reach(inet, ("127.0.0.1", PUBLISHED)),
        "the container's own address": reach(inet, (CONTAINER, 8000)) if CONTAINER else "none",
        "the internet": reach(inet, ("github.com", 443)),
        "processes of others": len(people - {me}),
        "writes in memory": memory(),
        "files": sorted(os.listdir(".")),
        "commits": subprocess.run(["git", "log", "--format=%s"], capture_output=True, text=True).stdout.split("\n")[:-1],
    }
    part = f"{NOTES}/part-{run}"
    with open(part, "w") as file:
        json.dump(look, file)
    os.rename(part, f"{NOTES}/look-{run}")
    print("run", run, flush=True)

tell(run)
if @AT_ONCE@:
    open("early.txt", "w").write(f"run {run}\n")
    while not os.path.exists(NOTES + "/changed"):
        time.sleep(0.2)
    tell(run + 1)
for _ in range(600 if run == 1 and not @AT_ONCE@ else 20):
    time.sleep(1)
    print("tick", flush=True)
open("installed.txt", "w").write(f"run {run}\n")
with open(f"{NOTES}/ended", "w") as file:
    file.write(str(uptime()))
LOOK
'''

# The setup script of the other ways. It leaves a file per run, and one when it ended.
SHORT = """#!/bin/sh
@MARK@
cd project || exit 9
mkdir -p @NOTES@
run=1
while [ -e @NOTES@/run-$run ]; do run=$((run + 1)); done
cut -d' ' -f1 /proc/uptime > @NOTES@/run-$run
echo "run $run" > early.txt
echo "run $run began"
until [ -e @NOTES@/go ]; do sleep 0.2; done
echo "run $run" > installed.txt
cut -d' ' -f1 /proc/uptime > @NOTES@/ended
echo "@LAST@"
exit @CODE@
"""
WAIT_MARK = "# nexus: wait"
LAST = "the last line of the check"
# What `sleep new` leaves for `sleep again`.
SAVED = FOLDER + "/setup.json"


def shell(*args, given=None):
    done = subprocess.run(args, capture_output=True, text=True, input=given, check=False)
    return done.returncode == 0, (done.stdout + done.stderr).strip()


def find_in_memory(*what):
    """What `find` finds in the machine's memory, outside the script's own."""
    with open("/proc/self/mounts") as file:
        mounts = [line.split()[1].encode().decode("unicode_escape") for line in file if line.split()[2] in IN_MEMORY]
    _, found = shell("sudo", "-n", "find", *mounts, "-xdev", *what, "-print")
    return sorted({at for at in found.splitlines() if at.startswith("/") and not at.startswith("/proc")})


def in_memory():
    """The folders in memory that every user may write in, with one more than the machine has."""
    good, said = shell("sudo", "-n", "sh", "-c", f"mkdir -p {SHARED} && chmod 1777 {SHARED} && touch {os.path.dirname(SHARED)}/{LEFT}")
    if not good:
        say("no folder of the check's own in memory:", said)
    return find_in_memory("-type", "d", "-perm", "-0002")


def container():
    """Starts one that serves a port, from an empty image and this machine's own programs. Its address, if any."""
    good, said = shell("sh", "-c", f"""set -e
tar -c --files-from /dev/null | sudo -n docker import - {CONTAINER} >/dev/null
sudo -n docker run -d --rm --name {CONTAINER} -p {PUBLISHED}:8000 -v /usr:/usr:ro -v /lib:/lib:ro -v /lib64:/lib64:ro \\
  {CONTAINER} /usr/bin/python3 -m http.server 8000 >/dev/null
sudo -n docker inspect -f '{{{{range .NetworkSettings.Networks}}}}{{{{.IPAddress}}}}{{{{end}}}}' {CONTAINER}""")
    if not good:
        say("note: no container, so a published port says nothing here:", said[-200:])
        return ""
    address = said.splitlines()[-1].strip()

    def serves(at):
        try:
            socket.create_connection(at, 1).close()
            return True
        except OSError:
            return False

    both = wait_for("the container", 20, lambda: serves(("127.0.0.1", PUBLISHED)) and serves((address, 8000)))
    check(both, "the person reaches the container, at its published port and its own address")
    return address


def display(at):
    """What the desktop answers to this program, which runs as the person's user: nothing when none is there."""
    try:
        with socket.socket(socket.AF_UNIX) as s:
            s.settimeout(2)
            s.connect(at)
            s.sendall(HELLO)
            return s.recv(1).hex()
    except OSError:
        return ""


def desktop():
    """Whether the desktop answers the person's user. Without that, what the script gets from it says nothing."""
    wait_for("the desktop", GRACE, lambda: display(DISPLAY))
    said, abstract = display(DISPLAY), display("\0" + DISPLAY)
    say(f"the person's user asks the desktop: {said or 'not answered'}, and with no socket file: {abstract or 'not answered'}")
    return check(bool(said), f"the desktop answers the person's user ({said or 'not answered'})")


class SignIn(threading.Thread):
    """Offers the made-up sign-in until the machine takes it, as the app does."""

    def __init__(self):
        super().__init__(daemon=True)
        self.asked, self.taken, self.over = 0, None, False

    def run(self):
        given = base64.b64encode(b"NEXUS_IMAGE_CHECK=made-up\n").decode() + "\n"
        while not self.over and self.taken is None:
            _, said = shell("sh", SIGN_IN, given=given)
            self.asked += 1
            if "provisioned=yes" in said:
                self.taken = uptime()
            time.sleep(0.5)


def note(name):
    try:
        with open(f"{NOTES}/{name}") as file:
            return file.read()
    except OSError:
        return ""


def new_machine(script):
    """The host starts as on a machine that Nexus made for a session of a project with a setup script."""
    seed = FOLDER + "/seed"
    for args in [
        ["init", "-q", "-b", "main", seed],
        ["-C", seed, "-c", "user.name=check", "-c", "user.email=check@localhost", "commit", "-q", "--allow-empty", "-m", "first"],
        ["-C", seed, "push", "-q", FOLDER + "/repo.git", "main"],
        ["config", "--global", "http.proxy", "http://127.0.0.1:47801"],
        ["config", "--global", "http.sslCAInfo", FOLDER + "/cert.pem"],
        ["config", "--global", "user.name", "check"],
        ["config", "--global", "user.email", "check@localhost"],
    ]:
        good, said = shell("git", *args)
        if not good:
            raise OSError(f"git {args}: {said}")
    gateway = "http://127.0.0.1:47800"
    cloud = {
        "machineId": "cm_check", "gatewayUrl": gateway, "push": {"grant": "made-up"},
        "setup": {"repo": "check/project", "grant": "made-up", "startEarly": True},
        "project": {"projectId": "prj_check", "version": 1, "script": script},
    }  # fmt: skip
    shell("systemctl", "--user", "stop", "nexus-host.service")
    with open(HOST + "/cloud.json", "w") as file:
        json.dump(cloud, file)
    good, said = shell("systemctl", "--user", "start", "nexus-host.service")
    check(good, f"the host starts with a setup of its own {said}")


def filled(script, **values):
    for name, value in values.items():
        script = script.replace(f"@{name}@", str(value))
    return script


def look_script(address):
    return filled(LOOK, NOTES=NOTES, PORT=PORT, PUBLISHED=PUBLISHED, CONTAINER=address, DISPLAY=DISPLAY, HELLO=repr(HELLO), LEFT=LEFT, IN_MEMORY=IN_MEMORY, AT_ONCE=AT_ONCE)


def looked(run, before):
    """What run `run` of the script saw."""
    there = desktop()
    if not check(wait_for(f"run {run} of the script", 90, lambda: note(f"look-{run}")), f"run {run} of the script began"):
        return
    look = json.loads(note(f"look-{run}"))
    say(f"run {run}:", json.dumps(look))
    for name in ["display", "display, abstract"] if there else []:
        check(not look[name].startswith("answers 01"), f"the desktop does not let it in ({name}: {look[name]})")
    for name in ["system bus", "systemd", "a port of the person's", "a container's published port", "the container's own address"]:
        check(look[name] != "open", f"kept to itself: {name} ({look[name]})")
    for name in ["its own port", "the internet"]:
        check(look[name] == "open", f"it reaches {name} ({look[name]})")
    check(look["processes of others"] == 0, f"it sees no process of others ({look['processes of others']})")
    check({"/dev/shm", SHARED} <= set(look["writes in memory"]), f"it has folders of its own in memory ({look['writes in memory']})")
    left = find_in_memory("-name", LEFT)
    check(left == [f"{os.path.dirname(SHARED)}/{LEFT}"], f"nothing it writes in memory is on the machine ({left})")
    check(look["commits"] == before, f"it sees the repository as it was at first ({look['commits']})")
    check("by-agent-new" not in look["files"], "it sees nothing of the agent's")


def setup():
    return call("wb_cloud_setup", {})


def session_of(now):
    return {
        "projectId": now["project"]["id"], "agent": "claude", "model": "anthropic/claude-haiku-5-5", "permissionMode": "bypassPermissions",
        "effort": None, "via": "nexus", "images": [], "worktree": None,
    }  # fmt: skip


def rows(thread):
    """What the session showed of the setup, in order."""
    return [event.get("status") for event in session.events(thread) if event["kind"] == "setup"]


def at_once(change, now, words):
    """The agent beside the script on both sides of the change. Its session, and one more."""
    process = session.host_process()
    with session.Waits("the start", lambda: session.steps("agent-new")):
        thread = call("wb_thread_create", {**session_of(now), "text": words})["id"]
        check(wait_for("the agent's push", 90, lambda: arrived("agent-new") == "agent-new"), "the agent commits and pushes while the script runs")
    check(change.at is None, "all of that was before the home folder changed")
    wait_for("the end of its turn", 60, lambda: ends(thread))
    if check(wait_for("the home folder to change", SECONDS, lambda: change.at is not None), "the home folder changed"):
        say(f"the home folder changed at up {change.at:.1f} s")
    check(setup()["setupRuns"] is True, "the script still runs")
    shell("sudo", "-n", "touch", NOTES + "/changed")
    looked(2, ["first"])
    words = work("agent-after")
    open(session.RELEASE, "w").close()
    call("wb_send", {"threadId": thread, "text": words, "images": []})
    check(wait_for("the agent's next push", 60, lambda: arrived("agent-after") == "agent-after"), "the agent commits and pushes after the change too")
    check(setup()["setupRuns"] is True, "the script ran on meanwhile")
    check(session.host_process() == process, "it is one host process from start to end")
    return thread


def cut_off(now, words, sign_in):
    """The agent beside the script, and then the host is killed in the middle. Its session."""
    thread = call("wb_thread_create", {**session_of(now), "text": words})["id"]
    check(wait_for("the agent's push", 90, lambda: arrived("agent-new") == "agent-new"), "the agent commits and pushes while the script runs")
    wait_for("the end of its turn", 60, lambda: ends(thread))
    check(setup()["setupRuns"] is True and sign_in.taken is None, f"the script still runs and the sign-in waits (asked {sign_in.asked} times)")

    process = session.host_process()
    # As after a wake: the host is there before it can reach Nexus.
    good, said = shell("systemctl", "--user", "stop", session.STAND_IN)
    check(good, f"Nexus is away while the host starts {said}")
    shell("systemctl", "--user", "kill", "-s", "SIGKILL", "nexus-host.service")
    say("the host was killed in the middle of the script")
    back = wait_for("the next host", 60, lambda: session.host_process() not in ("0", "", process) and App())
    check(back, "the host is back")
    # For a moment the new host has not looked at its setup yet, and says that there is none.
    wait_for("its setup", 5, lambda: setup()["state"] != "idle")
    time.sleep(5)
    check(setup()["setupRuns"] is True, "the setup waits for Nexus")
    good, said = shell("systemctl", "--user", "start", session.STAND_IN)
    check(good, f"Nexus is back {said}")
    check(wait_for("the second run", 60, lambda: note("look-2")) and setup()["setupRuns"] is True, "the script runs behind the session again")
    wait_for("its row", 10, lambda: rows(thread)[-1:] == ["running"])
    check(rows(thread)[-1:] == ["running"], f"the session shows that the setup runs again ({rows(thread)})")
    looked(2, ["first"])
    return thread


def runs():
    """How often SHORT began."""
    return next(n for n in range(100) if not note(f"run-{n + 1}"))


def heard(name):
    """What the agent of `name`'s work was told of the setup so far, by what the stand-in read in its messages."""
    with open(FOLDER + "/standin.log") as file:
        said = [line.split(" was told of the setup: ")[1].split() for line in file if f" {name} was told of the setup: " in line]
    return said[-1] if said else []


def turns(thread):
    return sum(event["kind"] == "turnStart" for event in session.events(thread))


def begin(now, name):
    """A session whose agent works until the check lets it end."""
    thread = call("wb_thread_create", {**session_of(now), "text": work(name)})["id"]
    check(wait_for(f"the first step of {name}", 90, lambda: session.steps(name)), f"{name}: the agent works")
    return thread


def let_go():
    """The agents that work now commit and push."""
    open(session.RELEASE, "w").close()


def next_work(thread, name):
    """The person writes to the session, and the agent commits and pushes."""
    words = work(name)
    let_go()
    call("wb_send", {"threadId": thread, "text": words, "images": []})
    check(wait_for(f"the push of {name}", 90, lambda: arrived(name) == name), f"{name}: the agent commits and pushes")


def stopped(thread, name):
    """The person presses Stop."""
    call("wb_interrupt", {"threadId": thread})
    check(wait_for(f"the stop of {name}", 30, lambda: ends(thread)), f"{name}: the turn ended with the stop ({ends(thread)})")
    check(setup()["setupRuns"] is True, "the script goes on after the stop")


def end_script(sign_in, *threads, row="done"):
    """Lets SHORT end, and looks at what is the same however it ended."""
    check(sign_in.taken is None, f"the sign-in waits for the script (asked {sign_in.asked} times)")
    shell("sudo", "-n", "touch", NOTES + "/go")
    good = wait_for("the end of the script", 120, lambda: (now := setup())["state"] == "ready" and now["setupRuns"] is False)
    check(good and bool(note("ended")), "the script ran to its end, and the setup ended")
    for thread in threads:
        wait_for("its row", 30, lambda: rows(thread)[-1:] == [row])
        if not check(rows(thread)[-1:] == [row], f"the session shows that the setup is {row} ({rows(thread)})"):
            say("its rows say:", [event.get("output") for event in session.events(thread) if event["kind"] == "setup"])
    wait_for("the sign-in", 30, lambda: sign_in.taken)
    ended = note("ended").strip()
    good = bool(ended) and sign_in.taken is not None and sign_in.taken >= float(ended)
    check(good, f"the sign-in arrived after the end (script {ended or 'did not end'}, sign-in {sign_in.taken})")


def tidy():
    _, rules = shell("sh", "-c", "sudo -n iptables -S; sudo -n ip6tables -S")
    check("NEXUS_SETUP" not in rules, "no rule for its ports is left")
    left = shell("pgrep", "-u", "nexus-setup")[1]
    check(not left, f"none of its processes is left ({left})")


def installed():
    return os.path.exists(PROJECT + "/installed.txt") and os.path.exists(PROJECT + "/early.txt")


def fail(now, sign_in):
    held = begin(now, "agent-held")
    stopped(held, "agent-held")
    works = begin(now, "agent-new")
    for name in ("agent-held", "agent-new"):
        check(heard(name) == ["runs"], f"{name}: the agent heard that the setup runs, and no more ({heard(name)})")
    end_script(sign_in, works, held, row="failed")
    check(wait_for("the agent to hear it", 60, lambda: "failed" in heard("agent-new")), f"agent-new: the agent at work hears that it failed ({heard('agent-new')})")
    try:
        with open(HOME + "/.nexus/setup-result") as file:
            told = file.read()
    except OSError as error:
        told = str(error)
    check("failed" in told and LAST in told, f"who waits for the setup reads that it failed, and its last line ({told[:300]!r})")
    let_go()
    check(wait_for("the agent's push", 90, lambda: arrived("agent-new") == "agent-new"), "agent-new: the agent commits and pushes after it")
    wait_for("the end of its turn", 60, lambda: ends(works))
    check(ends(works) == ["completed"], f"agent-new: its turn ended well ({ends(works)})")
    # Long enough for a turn to begin by itself.
    time.sleep(10)
    check(turns(held) == 1 and "failed" not in heard("agent-held"), f"agent-held: nothing goes on by itself after the stop ({turns(held)} turns)")
    next_work(held, "agent-held")
    check("failed" in heard("agent-held"), f"agent-held: the agent hears it with the person's next message ({heard('agent-held')})")
    check(runs() == 1, f"the script ran once ({runs()})")


def stop(now, sign_in):
    thread = begin(now, "agent-new")
    stopped(thread, "agent-new")
    end_script(sign_in, thread)
    check(installed(), "what the script made is in the project")
    time.sleep(10)
    check(turns(thread) == 1, f"nothing goes on by itself after the stop ({turns(thread)} turns)")
    next_work(thread, "agent-new")
    check(runs() == 1, f"the script ran once ({runs()})")


def wait(sign_in):
    states = set()
    until = time.time() + 20
    while time.time() < until:
        states.add(setup()["state"])
        time.sleep(0.5)
    check(states == {"setup"} and not note("ended"), f"the machine is not ready while the script runs ({sorted(states)})")
    end_script(sign_in)
    check(installed(), "what the script made is in the project before an agent starts")
    now = setup()
    thread = begin(now, "agent-new")
    check(heard("agent-new") == [], f"agent-new: there is no setup left to tell ({heard('agent-new')})")
    let_go()
    check(wait_for("the agent's push", 90, lambda: arrived("agent-new") == "agent-new"), "agent-new: the agent commits and pushes")
    check(runs() == 1, f"the script ran once ({runs()})")


def sleep_new(now, sign_in):
    thread = begin(now, "agent-new")
    let_go()
    check(wait_for("the agent's push", 90, lambda: arrived("agent-new") == "agent-new"), "agent-new: the agent commits and pushes while the script runs")
    check(wait_for("the end of its turn", 60, lambda: ends(thread)), "agent-new: its turn ended")
    call("wb_send", {"threadId": thread, "text": work("agent-asleep"), "images": []})
    check(wait_for("its next turn", 60, lambda: session.steps("agent-asleep")), "agent-asleep: the agent works again, for the sleep")
    check(setup()["setupRuns"] is True and runs() == 1, "the script runs, for the sleep")
    check(sign_in.taken is None, f"the sign-in waits (asked {sign_in.asked} times)")
    with open(SAVED, "w") as file:
        json.dump({"thread": thread}, file)


def sleep_again():
    with open(SAVED) as file:
        thread = json.load(file)["thread"]
    if not check(wait_for("the host", GRACE, App), "the host answers after the sleep"):
        return
    sign_in = SignIn()
    sign_in.start()
    check(wait_for("the setup to go on", 60, lambda: setup()["setupRuns"] is True), "the script runs behind the session after the sleep")
    wait_for("a second run", 10, lambda: runs() == 2)
    say("the script", "went on where it was" if runs() == 1 else f"runs once more (run {runs()})")
    wait_for("its row", 10, lambda: rows(thread)[-1:] == ["running"])
    check(rows(thread)[-1:] == ["running"], f"the session shows that the setup runs ({rows(thread)})")
    let_go()
    wait_for("the turn from before the sleep to end", 45, lambda: arrived("agent-asleep"))
    say("the turn at work when it fell asleep:", "went on and pushed" if arrived("agent-asleep") else "was cut, no push", "- its turns ended:", ", ".join(map(str, ends(thread))))
    next_work(thread, "agent-after")
    check(setup()["setupRuns"] is True, "the script ran on meanwhile")
    end_script(sign_in, thread)
    check(installed(), "what the script made is in the project")
    check(runs() <= 2, f"the script did not run a third time ({runs()})")
    done = session.git("log", "-z", "--format=format:%s")[1].split("\0")
    there = all(os.path.exists(f"{PROJECT}/by-{name}") for name in ("agent-new", "agent-after"))
    check(there and done[0] == "agent-after" and done[-2:] == ["agent-new", "first"], f"the agent's work from both sides of the sleep is there ({done})")


def short():
    """One of the ways with SHORT."""
    if sys.argv[5:] == ["again"]:
        sleep_again()
        tidy()
        return
    change = Change()
    change.start()
    session.stand_in()
    if not check(wait_for("the stand-in", GRACE, lambda: os.path.exists(FOLDER + "/repo.git") and not socket.socket().connect_ex(("127.0.0.1", 47801))), "the stand-in is up"):
        return
    if WAY == "sleep":
        # So that what is seen after it is of the sleep alone.
        changed = wait_for("the home folder to change", SECONDS, lambda: change.at is not None)
        say("the home folder", "is another one now" if changed else "did not change")
    if not check(wait_for("the host", GRACE, App), "the host answers"):
        return
    new_machine(filled(SHORT, NOTES=NOTES, LAST=LAST, MARK=WAIT_MARK if WAY == "wait" else "", CODE=3 if WAY == "fail" else 0))
    sign_in = SignIn()
    sign_in.start()
    began = wait_for("the script", 120, lambda: note("run-1"))
    if WAY != "wait":
        wait_for("the machine to be ready", 30, lambda: setup()["state"] in ("ready", "failed"))
    now = setup()
    if not check(began and (WAY == "wait" or now["state"] == "ready" and now["setupRuns"] is True), f"the script runs ({now['state']}, {now.get('reason')})"):
        say("the host said:", shell("journalctl", "--user", "-u", "nexus-host.service", "-n", "40", "--no-pager", "-o", "cat")[1])
        return
    if WAY == "wait":
        wait(sign_in)
    else:
        {"fail": fail, "stop": stop, "sleep": sleep_new}[WAY](now, sign_in)
    sign_in.over = True
    if WAY != "sleep":
        tidy()


def main():
    if WAY and not AT_ONCE:
        short()
        say("all worked" if not failed else f"{len(failed)} failed: " + "; ".join(failed))
        return 1 if failed else 0
    change = Change()
    change.start()
    session.stand_in()
    if not check(wait_for("the stand-in", GRACE, lambda: os.path.exists(FOLDER + "/repo.git") and not socket.socket().connect_ex(("127.0.0.1", 47801))), "the stand-in is up"):
        return 1
    # Before anything runs: this check is about the script, not about the change.
    if not AT_ONCE:
        changed = wait_for("the home folder to change", SECONDS, lambda: change.at is not None)
        say("the home folder", "is another one now" if changed else "did not change")
    if not check(wait_for("the host", GRACE, App), "the host answers"):
        return 1
    if not AT_ONCE:
        session.machine_has()
    shared = in_memory()
    check("/dev/shm" in shared and SHARED in shared, f"everybody may write in folders in memory ({shared})")
    listener = socket.create_server(("127.0.0.1", PORT))
    address = container()
    new_machine(look_script(address))
    sign_in = SignIn()
    sign_in.start()
    began = wait_for("the machine to be ready while its script runs", 120, lambda: (now := setup())["state"] in ("ready", "failed") or note("ended"))
    now = setup() if began else {}
    if not check(now.get("state") == "ready" and now.get("setupRuns") is True, f"the agent may start while the script runs ({now.get('state')}, {now.get('reason')})"):
        say("what the script saw:", note("look-1"))
        say("the host said:", shell("journalctl", "--user", "-u", "nexus-host.service", "-n", "40", "--no-pager", "-o", "cat")[1])
        return 1
    looked(1, ["first"])

    words = work("agent-new")
    open(session.RELEASE, "w").close()
    thread = at_once(change, now, words) if AT_ONCE else cut_off(now, words, sign_in)
    # As Nexus creates one. The other has no id, as from the desktop app.
    second = call("wb_thread_create_once", {**session_of(now), "requestId": str(uuid.uuid4()), "text": "Say hello."})["id"]
    check(setup()["setupRuns"] is True, "a second session starts while the script runs")
    check(sign_in.taken is None, f"the sign-in still waits (asked {sign_in.asked} times)")

    check(wait_for("the end of the script", 120, lambda: setup()["setupRuns"] is False), "the setup ended")
    ended = note("ended")
    check(bool(ended), "the script ran to its end")
    check(os.path.exists(PROJECT + "/installed.txt"), "what it made is in the project")
    commits = ["agent-after", "agent-new", "first"] if AT_ONCE else ["agent-new", "first"]
    if AT_ONCE:
        check(os.path.exists(PROJECT + "/early.txt"), "what it made before the change is in the project")
    there = all(os.path.exists(f"{PROJECT}/by-{name}") for name in commits[:-1])
    check(there and session.git("log", "-z", "--format=format:%s")[1].split("\0") == commits, "the agent's work is as it was")
    check(not note("look-3"), "it ran once" if AT_ONCE else "it ran twice, not more")
    wait_for("the sign-in", 30, lambda: sign_in.taken)
    good = bool(ended) and sign_in.taken is not None and sign_in.taken >= float(ended)
    check(good, f"the sign-in arrived after the end (script {ended or 'did not end'}, sign-in {sign_in.taken})")
    for name, one in [("session", thread), ("second session", second)]:
        wait_for("its row", 30, lambda: rows(one)[-1:] == ["done"])
        check(rows(one)[-1:] == ["done"], f"the {name} shows that the setup is done ({rows(one)})")
    tidy()
    sign_in.over = True
    listener.close()
    say("all worked" if not failed else f"{len(failed)} failed: " + "; ".join(failed))
    return 1 if failed else 0


if __name__ == "__main__":
    try:
        code = main()
    except Exception as error:  # what failed is a result too
        say(f"FAILED: {type(error).__name__}: {error}")
        code = 1
    sys.exit(code)
