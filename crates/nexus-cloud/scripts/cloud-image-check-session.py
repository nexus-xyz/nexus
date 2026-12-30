"""A person's session on a machine of cloud-image-check.sh, with nobody signed in: standin.py (cloud-image-check-standin.py) plays
Nexus and GitHub on the machine itself.

    python3 cloud-image-check-session.py FOLDER SECONDS new|again

It speaks to nexus-host on the host's own socket, with the calls and arguments of the stable desktop app (0.15.1,
protocol 1). `new` opens a project, starts a session and a terminal, and pushes with git over and over while boat
changes what is mounted at the home folder; after the change the agent and the terminal each commit and push. `again`,
after a sleep, goes on in the same session. Exit 0 when everything a person would miss worked.
"""

import base64
import json
import os
import re
import socket
import struct
import subprocess
import sys
import threading
import time

FOLDER, SECONDS, WHICH = os.path.abspath(sys.argv[1]), int(sys.argv[2]), "".join(sys.argv[3:4])
HOME = os.path.expanduser("~")
HOST = os.environ.get("NEXUS_HOST_DIR") or HOME + "/.nexus/host"
PROJECT = HOME + "/nexus-image-check-session"
STATE = FOLDER + "/session.json"
RELEASE = FOLDER + "/release"
STAND_IN = "nexus-image-check-standin.service"
# The name that the stand-in for the model gives a session.
NAMED = "Check how a session gets its name"
GRACE = int(os.environ.get("CHECK_GRACE_S") or 60)
# A command boat runs may not have it, and systemctl needs it.
os.environ.setdefault("XDG_RUNTIME_DIR", f"/run/user/{os.getuid()}")
failed = []


def uptime():
    with open("/proc/uptime") as file:
        return float(file.read().split()[0])


def say(*words):
    print(f"up {uptime():.1f}s", *words, flush=True)


def check(good, what):
    say("ok:" if good else "FAILED:", what)
    if not good:
        failed.append(what)
    return good


class Refused(Exception):
    pass


class App:
    """One connection of the app: a WebSocket on the host's socket. Pushed events are skipped."""

    def __init__(self):
        self.socket = socket.socket(socket.AF_UNIX)
        self.socket.settimeout(15)
        self.socket.connect(HOST + "/run/host.sock")
        key = base64.b64encode(os.urandom(16)).decode()
        self.socket.sendall(
            f"GET / HTTP/1.1\r\nHost: localhost\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n"
            f"Sec-WebSocket-Key: {key}\r\nSec-WebSocket-Version: 13\r\n\r\n".encode()
        )
        head = b""
        while b"\r\n\r\n" not in head:
            head += self.take(1)
        with open(HOST + "/token") as file:
            self.send({"hello": {"token": file.read().strip(), "protocol": 1, "clientFeatures": []}})
        self.hello = self.until(lambda frame: "hello" in frame or "error" in frame)
        self.last = 0

    def take(self, count):
        out = b""
        while len(out) < count:
            if not (part := self.socket.recv(count - len(out))):
                raise OSError("the host closed the connection")
            out += part
        return out

    def send(self, value):
        data, mask = json.dumps(value).encode(), os.urandom(4)
        size = bytes([0x80 | len(data)]) if len(data) < 126 else bytes([0x80 | 126]) + struct.pack(">H", len(data))
        self.socket.sendall(b"\x81" + size + mask + bytes(c ^ mask[i % 4] for i, c in enumerate(data)))

    def until(self, wanted):
        while True:
            first, size = self.take(2)
            size &= 127
            if size == 126:
                size = struct.unpack(">H", self.take(2))[0]
            elif size == 127:
                size = struct.unpack(">Q", self.take(8))[0]
            data = self.take(size)
            if first & 15 == 8:
                raise OSError("the host ended the connection")
            if first & 15 == 1 and wanted(frame := json.loads(data)):
                return frame

    def call(self, name, args):
        self.last += 1
        self.send({"id": self.last, "call": name, "args": args})
        answer = self.until(lambda frame: frame.get("id") == self.last)
        if "error" in answer:
            raise Refused(f"{name}: {str(answer['error'])[:200]}")
        return answer.get("ok")


def call(name, args):
    """A connection of its own each time, as an app that comes and goes."""
    app = App()
    try:
        return app.call(name, args)
    finally:
        app.socket.close()


def git(*args, wait=40):
    try:
        done = subprocess.run(["git", "-C", PROJECT, *args], capture_output=True, text=True, timeout=wait, check=False,
                              env={**os.environ, "GIT_TERMINAL_PROMPT": "0"})  # fmt: skip
    except subprocess.TimeoutExpired:
        return False, f"no end after {wait}s"
    lines = [line for line in (done.stdout + done.stderr).strip().splitlines() if line.strip()]
    return done.returncode == 0, lines[0][:200] if lines else ""


def arrived(branch):
    """The commit's message on that branch of the stand-in GitHub, if any."""
    out = subprocess.run(["git", "-C", FOLDER + "/repo.git", "log", "-1", "--format=%s", branch, "--"], capture_output=True, text=True, check=False)
    return out.stdout.strip()


def home():
    try:
        now = os.stat(HOME)
        return f"{now.st_dev}:{now.st_ino}"
    except OSError as error:
        return type(error).__name__


class Change(threading.Thread):
    """Sees when the home folder becomes another one."""

    def __init__(self):
        super().__init__(daemon=True)
        self.first, self.at = home(), None

    def run(self):
        while home() == self.first:
            time.sleep(0.1)
        self.at = uptime()


def disk():
    """What the machine's disks did so far, and for how long something waited for them."""
    now = {"MB read": 0.0, "MB written": 0.0, "s busy": 0.0}
    with open("/proc/diskstats") as file:
        for line in file:
            _, _, name, *told = line.split()
            if os.path.exists("/sys/block/" + name) and not name.startswith(("loop", "ram", "zram", "dm-", "md")):
                for what, value in zip(now, (int(told[2]) / 2048, int(told[6]) / 2048, int(told[9]) / 1000)):
                    now[what] += value
    try:
        with open("/proc/pressure/io") as file:
            for line in file:
                now[f"s {line.split()[0]} waited"] = int(line.rpartition("total=")[2]) / 1e6
    except OSError:
        pass
    return now


def disk_since(before):
    return ", ".join(f"{value - before.get(what, 0):.1f} {what}" for what, value in disk().items())


class Waits:
    """Says what the programs under the host, or under `root`, waited on while the body ran (waits.py). Never a reason to fail. When the
    body gave up waiting, it looks on until `end` is true, for a minute at most."""

    def __init__(self, what, end=None, root=None):
        self.what, self.end, self.root, self.program = what, end, root, None

    def __enter__(self):
        look = ["sudo", "-n", "unshare", "-m", "--propagation", "slave", "python3", os.path.dirname(os.path.abspath(__file__)) + "/waits.py", str(self.root or host_process()), HOME]
        try:
            self.program = subprocess.Popen(look, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, cwd="/")
            first = self.program.stdout.readline().strip()
            if first != "ready":
                say(f"note: nothing looks at what {self.what} waits on: {first[:200]}")
        except OSError as error:
            say(f"note: nothing looks at what {self.what} waits on: {error}")
        return self

    def __exit__(self, kind, error, trace):
        if kind and issubclass(kind, TimeoutError) and self.end:
            began = uptime()
            done = wait_for(f"the end of {self.what}", 60, self.end)
            say(f"{self.what} {'ended' if done else 'did not end'} {uptime() - began:.1f} s after the app gave up")
        if self.program:
            try:
                told = self.program.communicate(timeout=30)[0]
            except (OSError, subprocess.TimeoutExpired):
                self.program.kill()
                told = "it did not end"
            for line in told.splitlines():
                say(f"{self.what}:", line[:400])


class Pushes(threading.Thread):
    """`git push` of a new branch, one after the other, from a plain shell of the machine."""

    def __init__(self, name):
        super().__init__(daemon=True)
        self.branches, self.all, self.over = name, [], False

    def run(self):
        was = ""
        while not self.over:
            began, n = uptime(), len(self.all)
            good, said = git("push", "origin", f"main:refs/heads/{self.branches}-{n}")
            self.all.append((began, uptime(), good, said))
            if not good and said != was:
                say(f"push {n} failed: {said}")
            was = "" if good else said
            time.sleep(0.5)

    def tell(self, changed):
        parts = {"before": [], "during": [], "after": []}
        for began, ended, good, _ in self.all:
            # The change is seen on a look every quarter of a second, so a push near it counts as during it.
            part = "before" if changed is None or ended < changed - 0.5 else "after" if began > changed + 0.5 else "during"
            parts[part].append((good, ended - began))
        for part, all_ in parts.items():
            if all_:
                say(f"pushes {part} the change: {sum(good for good, _ in all_)} of {len(all_)}, the slowest {max(took for _, took in all_):.1f} s")
        return parts


class Terminal:
    """A terminal the app opens in the session."""

    def __init__(self, thread):
        self.id = call("wb_shell_open", {"threadId": thread, "cols": 90, "rows": 24})["id"]
        self.text, self.after, self.unread, self.longest, self.last = "", 0, 0, 0.0, None

    def type(self, line):
        call("wb_shell_input", {"id": self.id, "data": base64.b64encode((line + "\n").encode()).decode()})

    def look(self):
        now = uptime()
        try:
            answer = call("wb_shell_read", {"id": self.id, "after": self.after, "waitMs": 0})
        except (OSError, Refused) as error:
            self.unread += 1
            if self.unread == 1:
                say("the terminal cannot be read:", error)
            return
        got = base64.b64decode(answer["data"]).decode(errors="replace")
        self.after = answer["next"]
        self.text += got
        if "tick" in got:
            self.longest = max(self.longest, now - (self.last or now))
            self.last = now

    def until(self, wanted, wait):
        end = time.time() + wait
        while time.time() < end:
            self.look()
            if found := re.search(wanted, self.text):
                return found
            time.sleep(0.3)
        return None


def events(thread):
    return [row.get("event", row) for row in call("wb_thread_events", {"threadId": thread, "afterSeq": 0})]


def ends(thread):
    return [event.get("status") for event in events(thread) if event["kind"] == "turnEnd"]


def machine_has():
    """Says what this machine has that a container of its image may not have: what is mounted under /run and /dev, the
    folders outside the home folder that every user may write in, the services that run, and the kinds of file system of
    the home folder and of the folders for temporary files. Long numbers are cut out, so no name says which machine this
    is."""

    def told(what, *args):
        done = subprocess.run(args, capture_output=True, text=True, check=False)
        lines = {re.sub(r"[0-9a-f]{8,}|\d{5,}", "*", line.strip()) for line in done.stdout.splitlines() if line.strip()}
        say(f"this machine has: {what} ({len(lines)}):", "; ".join(sorted(lines)[:80]) or "none")

    told("mounts", "sh", "-c", "awk '$2 ~ \"^/(run|dev|tmp|var/tmp)(/|$)\" { print $2, $3 }' /proc/self/mounts")
    told("folders that all may write in", "sh", "-c",
        "sudo -n find / \\( -path /proc -o -path /sys -o -path /home -o -path /var/lib/docker -o -path /var/lib/containerd "
        "\\) -prune -o -type d -perm -0002 -printf '%p %m %F\\n' 2>/dev/null")  # fmt: skip
    # As a setup that runs beside an agent asks it.
    told("file systems", "sh", "-c", "for at in ~ /tmp /var/tmp; do echo \"$at $(stat -f -c %T $at)\"; done")
    told("services", "sh", "-c", "systemctl list-units --type=service,socket --state=active --plain --no-legend | cut -d' ' -f1")


def wait_for(what, wait, true):
    end = time.time() + wait
    while time.time() < end:
        try:
            if true():
                return True
        except (OSError, Refused):
            pass
        time.sleep(0.5)
    say("gave up waiting for", what)
    return False


def work(name):
    """The agent's work: a step every few seconds until the check lets it end, then a commit and a push."""
    with open(FOLDER + "/work.sh", "w") as file:
        file.write(f"""echo "$(date +%s) $1 $2" >> '{FOLDER}/steps'
if [ ! -e '{RELEASE}' ]; then sleep 2; echo "step $2"; exit 0; fi
echo "$1" > "by-$1" && git add "by-$1" && git commit -qm "$1" && git push origin "HEAD:refs/heads/$1" 2>&1
echo "WORK DONE, git $?"
""")
    if os.path.exists(RELEASE):
        os.remove(RELEASE)
    return f"run: `bash {FOLDER}/work.sh {name}`"


def steps(name):
    try:
        with open(FOLDER + "/steps") as file:
            return [int(line.split()[0]) for line in file if line.split()[1] == name]
    except OSError:
        return []


def app_calls(thread, project):
    """What the stable app asks to show this session."""
    for name, args, wanted in [
        ("wb_overview", {}, "nexus-image-check-session"),
        ("wb_threads", {}, thread),
        ("wb_thread_page", {"threadId": thread, "beforeSeq": None, "limit": 50}, "turnEnd"),
        ("wb_thread_stream", {"threadId": thread, "afterSeq": 0}, ""),
        ("wb_files", {"threadId": thread}, "by-agent"),
        ("wb_file_read", {"threadId": thread, "path": "by-agent-new"}, "agent-new"),
        ("wb_file_search", {"threadId": thread, "query": "agent-new"}, "by-agent"),
        ("wb_git_state", {"threadId": thread}, "main"),
        ("wb_changes", {"threadId": thread, "turn": None}, ""),
        ("wb_diff_targets", {"threadId": thread}, ""),
        ("wb_worktree_bases", {"projectId": project}, "main"),
        ("wb_agent_models", {"agent": "claude"}, ""),
        ("wb_connection", {"threadId": thread}, ""),
    ]:
        try:
            if name == "wb_overview":
                with Waits("the overview", lambda: call(name, args)):
                    answer = json.dumps(call(name, args))
            else:
                answer = json.dumps(call(name, args))
            check(wanted in answer, f"the app's {name}" + ("" if wanted in answer else f" has no {wanted}: {answer[:200]}"))
        except (OSError, Refused) as error:
            check(False, f"the app's {name}: {error}")


def begin():
    os.makedirs(PROJECT)
    git("init", "-q", "-b", "main")
    for key, value in [("http.proxy", "http://127.0.0.1:47801"), ("http.sslCAInfo", FOLDER + "/cert.pem"),
                       ("user.name", "check"), ("user.email", "check@localhost")]:  # fmt: skip
        git("config", key, value)
    git("remote", "add", "origin", "https://github.com/check/project.git")
    git("commit", "-q", "--allow-empty", "-m", "first")
    project = call("wb_project_add", {"path": PROJECT})["id"]
    thread = call("wb_thread_create", {
        "projectId": project, "agent": "claude", "model": "anthropic/claude-haiku-5-5", "permissionMode": "bypassPermissions",
        "effort": None, "via": "nexus", "text": work("agent-new"), "images": [], "worktree": None,
    })["id"]  # fmt: skip
    with open(STATE, "w") as file:
        json.dump({"project": project, "thread": thread}, file)
    return project, thread


def host_process():
    show = ["systemctl", "--user", "show", "nexus-host.service", "-p", "MainPID", "--value"]
    return subprocess.run(show, capture_output=True, text=True, check=False).stdout.strip()


def stand_in():
    """Starts the stand-in and leaves it to start with the machine, before the host."""
    units = HOME + "/.config/systemd/user"
    os.makedirs(units, exist_ok=True)
    with open(f"{units}/{STAND_IN}", "w") as file:
        program = os.path.dirname(os.path.abspath(__file__)) + "/standin.py"
        file.write(f"[Unit]\nBefore=nexus-host.service\n[Service]\nWorkingDirectory=/\nExecStart=/usr/bin/python3 {program} {FOLDER}\n[Install]\nWantedBy=default.target\n")
    subprocess.run(["systemctl", "--user", "daemon-reload"], check=True)
    subprocess.run(["systemctl", "--user", "enable", "--now", STAND_IN], check=True, capture_output=True)


def main():
    first = home()
    if WHICH == "new":
        stand_in()
    up = check(wait_for("the stand-in", GRACE, lambda: os.path.exists(FOLDER + "/repo.git") and not socket.socket().connect_ex(("127.0.0.1", 47801))), "the stand-in is up")
    if not up:
        return 1
    if not check(wait_for("the host", GRACE, App), "the host answers"):
        return 1
    hello = App().hello.get("hello", {})
    check(hello.get("protocol") == 1, f"the host {hello.get('version')} takes the app's hello")
    process = host_process()
    name = "agent-new"
    if WHICH == "new":
        with Waits("the start", lambda: steps("agent-new")):
            project, thread = begin()
    else:
        with open(STATE) as file:
            project, thread = (state := json.load(file))["project"], state["thread"]
        name = f"agent-{int(time.time())}"
        check(any(event["kind"] == "turnEnd" for event in events(thread)), "the session kept its history")
        # The turn that was at work when the machine went to sleep. The host may go on with it by itself.
        old = state["asleep"]
        open(RELEASE, "w").close()
        wait_for("the turn from before the sleep to end", 45, lambda: arrived(old) == old)
        say("the turn at work when it fell asleep:", "went on and pushed" if arrived(old) else "was cut, no push", "- its turns ended:", ", ".join(map(str, ends(thread))))
        call("wb_send", {"threadId": thread, "text": work(name), "images": []})
    good, said = git("-c", "credential.https://github.com.helper=", "push", "origin", "main:refs/heads/without")
    unknown = "could not read Username" in said or "Authentication failed" in said
    check(unknown and not good and not arrived("without"), f"a push without the host's credential is refused ({said})")
    pushes = Pushes(name.replace("agent", "plain"))
    pushes.start()
    check(wait_for("the agent's first step", 60, lambda: steps(name)), "the agent works")
    terminal = Terminal(thread)
    terminal.type("while sleep 1; do echo tick; done &")
    before = len(ends(thread))

    began, changed = time.time(), None
    while time.time() - began < SECONDS and (changed is None or uptime() < changed + 15):
        if changed is None and home() != first:
            changed = uptime()
            say(f"the home folder is another one: {first}, now {home()}")
        terminal.look()
        time.sleep(0.25)
    if changed is None:
        (check if WHICH == "new" else lambda _, what: say("note:", what))(False, f"the home folder did not change in {SECONDS} s, so nothing here says what a change does")

    open(RELEASE, "w").close()
    if not check(wait_for("the host", 20, App), "the host still answers"):
        pushes.over = True
        pushes.join(45)
        pushes.tell(changed)
        return 1
    check(wait_for("the end of the turn", 90, lambda: len(ends(thread)) > before), "the agent's turn ended")
    check(ends(thread)[-1:] == ["completed"], f"it ended well ({ends(thread)[-1:]})")
    # Without its name a session silently keeps the first words of its message.
    if WHICH == "new":
        check(wait_for("the name", 30, lambda: NAMED in json.dumps(call("wb_threads", {}))), f"the session has the name that the model gave: {NAMED}")
    done = steps(name)
    say(f"the agent's turn: {len(done)} steps, never more than {max([b - a for a, b in zip(done, done[1:])] or [0])} s apart")
    check(arrived(name) == name, "the agent's push arrived")
    typed = name.replace("agent", "typed")
    terminal.type(f"git commit -q --allow-empty -m {typed} && git push origin HEAD:refs/heads/{typed}; echo ended: $? in $(pwd -P)")
    ended = terminal.until(r"ended: (\d+) in (\S+)", 40)
    check(bool(ended) and ended.group(1) == "0" and arrived(typed) == typed, f"the push typed in the terminal arrived ({ended.group(0) if ended else 'no answer'})")
    check(terminal.unread == 0, f"the terminal could always be read ({terminal.unread} times not), its program never quiet for more than {terminal.longest:.1f} s")
    pushes.over = True
    pushes.join(45)
    parts = pushes.tell(changed)
    check(all(good for all_ in parts.values() for good, _ in all_), "every git push of a plain shell worked")
    if changed is not None:
        check(bool(parts["before"] and parts["during"] and parts["after"]), "there were pushes before, during and after the change")
    check(host_process() == process, "it is one host process from start to end")
    app_calls(thread, project)
    machine_has()
    # Left at work, for what a sleep does to it.
    asleep = f"agent-asleep-{int(time.time())}"
    call("wb_send", {"threadId": thread, "text": work(asleep), "images": []})
    with open(STATE, "w") as file:
        json.dump({"project": project, "thread": thread, "asleep": asleep}, file)
    check(wait_for("the agent's next turn", 40, lambda: steps(asleep)), "the agent works again, for the sleep")
    say("all worked" if not failed else f"{len(failed)} failed: " + "; ".join(failed))
    return 1 if failed else 0


if __name__ == "__main__":
    try:
        code = main()
    except Exception as error:  # what failed is a result too
        say(f"FAILED: {type(error).__name__}: {error}")
        code = 1
    sys.exit(code)
