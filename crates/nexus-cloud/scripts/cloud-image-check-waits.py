"""What the programs under one process, nexus-host in most cases, wait on, seen from outside them, until the standard input ends.

    sudo -n unshare -m --propagation slave python3 cloud-image-check-waits.py PID HOME

As root, with mounts of its own: it looks at the folder below the home folder there. Says `ready` before it looks. Twice a
second it reads from /proc where each thread waits, and at the end it says for how long each wait was seen, what came
over the network, what was read, and how much of the agent's program was there. A file is told as `program` (the one
that runs, or the agent's), `home folder` or `outside`, never by name. It opens nothing in the home folder, so it fetches
nothing there by itself.
"""

import collections
import ctypes
import os
import re
import subprocess
import sys
import tempfile
import threading
import time

EVERY, MOST, LINES = 0.5, 180, 24
CALLS = {
    -1: "a page of a file or of memory", 0: "read", 1: "write", 4: "stat", 6: "stat", 7: "poll", 9: "mmap", 17: "pread", 18: "pwrite", 19: "readv", 20: "writev",
    21: "access", 42: "connect", 43: "accept", 44: "sendto", 45: "recvfrom", 47: "recvmsg", 59: "execve", 61: "wait4", 72: "fcntl", 83: "mkdir", 73: "flock", 74: "fsync",
    75: "fdatasync", 82: "rename", 87: "unlink", 89: "readlink", 202: "futex", 217: "getdents", 232: "epoll", 247: "waitid", 257: "open",
    262: "stat", 263: "unlink", 264: "rename", 267: "readlink", 270: "select", 230: "sleep", 288: "accept", 441: "epoll", 281: "epoll", 316: "rename", 332: "stat", 437: "open", 439: "access",
}  # fmt: skip
BY_FILE = {0, 1, 17, 18, 19, 20, 45, 47, 72, 73, 74, 75, 217}
BY_PATH = {4: 0, 6: 0, 83: 0, 21: 0, 59: 0, 82: 0, 87: 0, 89: 0, 257: 1, 262: 1, 263: 1, 264: 1, 267: 1, 316: 1, 332: 1, 437: 1, 439: 1}
# Where a thread with nothing to do waits. Such threads count only when they are all a program has.
IDLE = re.compile(r"futex|epoll|ep_poll|poll_schedule|nanosleep|do_wait|sigtimedwait|sigsuspend|skb_wait|pipe_read|unix_stream|do_select|inet_csk_accept|wait_woken")


def text(path):
    try:
        with open(path, errors="replace") as file:
            return file.read()
    except OSError:
        return ""


def link(path):
    try:
        return os.readlink(path)
    except OSError:
        return ""


def processes():
    """Each process: its parent."""
    parents = {}
    for pid in filter(str.isdigit, os.listdir("/proc")):
        told = text(f"/proc/{pid}/stat").rpartition(")")[2].split()
        if told:
            parents[int(pid)] = int(told[1])
    return parents


def under(host, parents):
    """That process and all that came from it, without this program and what started it."""
    own, pid = set(), os.getpid()
    while pid and pid != host:
        own.add(pid)
        pid = parents.get(pid, 0)
    found, more = [host], [host]
    while more:
        more = [pid for pid, parent in parents.items() if parent in more and pid not in own]
        found += more
    return found


def label(pid):
    """A program's own name and its first word: `claude --version`."""
    words = text(f"/proc/{pid}/cmdline").split("\0")
    name = re.sub(r"[^\w.-]", "", text(f"/proc/{pid}/comm").strip())
    first = words[1] if len(words) > 1 and re.fullmatch(r"-{0,2}[a-z][a-z-]{1,18}", words[1]) else ""
    return f"{name} {first}".strip()


class Kinds:
    def __init__(self, home, program):
        self.home, self.program = home, program

    def of(self, path, pid):
        if not path.startswith("/"):
            if re.match(r"(socket|pipe|anon_inode):", path):
                return path.partition(":")[0]
            path = os.path.join(link(f"/proc/{pid}/cwd"), path)
        if path in (self.program, link(f"/proc/{pid}/exe")):
            return "program"
        return "home folder" if (path + "/").startswith(self.home + "/") else "outside"


def said_path(pid, at):
    """The path a system call was given. Only its kind is told."""
    try:
        with open(f"/proc/{pid}/mem", "rb", buffering=0) as file:
            file.seek(at)
            return file.read(min(512, 4096 - at % 4096)).partition(b"\0")[0].decode(errors="replace")
    except (OSError, ValueError, OverflowError):
        return ""


def wait_of(pid, thread, kinds):
    """The state of one thread and what it waits on, or None for one that is gone."""
    at = f"/proc/{pid}/task/{thread}"
    state = text(at + "/stat").rpartition(")")[2].split()[:1]
    if not state:
        return None
    if state[0] == "R":
        return "R", "", "runs or waits for a processor"
    place, call = text(at + "/wchan").strip("0\n"), text(at + "/syscall").split()
    what = ""
    if call and re.fullmatch(r"-?\d+", call[0]):
        number, given = int(call[0]), [int(word, 16) for word in call[1:7]]
        what = CALLS.get(number, f"system call {number}")
        if number in BY_FILE:
            what += " of " + kinds.of(link(f"/proc/{pid}/fd/{given[0]}"), pid)
        elif number in BY_PATH:
            path = said_path(pid, given[BY_PATH[number]])
            what += " of " + kinds.of(path, pid) if path else ""
    # Who called the kernel's wait: a file system's name shows there.
    calls = [found[1] for line in text(at + "/stack").splitlines() if (found := re.match(r"\[<\w*>\] (\w+)", line))]
    calls = [name for name in calls if not re.match(r"(__)?(io_)?schedule|entry_|do_syscall|x64_sys|asm_|exc_", name)][:4]
    return state[0], place, f"{what} ({' < '.join(calls) or place or 'nowhere'})"


def look(host, kinds):
    """What every thread that does something waits on now, and the wait of an idle program."""
    seen = set()
    for pid in under(host, processes()):
        name = label(pid)
        try:
            threads = sorted(map(int, os.listdir(f"/proc/{pid}/task")))
        except OSError:
            continue
        waits = [(thread == pid, one) for thread in threads if (one := wait_of(pid, thread, kinds))]
        busy = {one[2] for _, one in waits if one[0] in "RD" or not IDLE.search(one[1])}
        if not busy and pid != host:
            busy = {"idle: " + one[2] for first, one in waits if first}
        seen |= {(name, what) for what in busy}
    return seen


def network():
    """Bytes the machine received: by its real network devices, or by all but its own."""
    got = {}
    for line in text("/proc/net/dev").splitlines()[2:]:
        name, _, told = line.partition(":")
        got[name.strip()] = int(told.split()[0])
    real = [name for name in got if os.path.exists(f"/sys/class/net/{name}/device")]
    return sum(got[name] for name in real or got if name != "lo")


def sockets():
    """Bytes received by each process over TCP, to other machines or to this one."""
    got, owners = collections.Counter(), []
    told = subprocess.run(["ss", "-tinpH"], capture_output=True, text=True, check=False).stdout if any(
        os.path.exists(at) for at in ("/usr/bin/ss", "/bin/ss", "/usr/sbin/ss")) else ""  # fmt: skip
    for line in told.splitlines():
        if not line[:1].isspace():
            owners = [int(pid) for pid in re.findall(r"pid=(\d+)", line)][:1]
        if (found := re.search(r"bytes_received:(\d+)", line)) and owners:
            got[owners[0]] += int(found[1])
    return got


def disk():
    """MB read from the machine's disks."""
    read = 0
    for line in text("/proc/diskstats").splitlines():
        words = line.split()
        if os.path.exists("/sys/block/" + words[2]) and not re.match(r"loop|ram|zram|dm-|md", words[2]):
            read += int(words[5]) * 512
    return read


def pressure():
    now = {}
    for what in ("io", "cpu", "memory"):
        for line in text("/proc/pressure/" + what).splitlines():
            now[f"{what} {line.split()[0]}"] = int(line.rpartition("total=")[2]) / 1e6
    return now


def servers():
    """The processes that serve a file system of their own, as the home folder's is at first."""
    found = []
    for pid in map(int, filter(str.isdigit, os.listdir("/proc"))):
        try:
            if any(link(f"/proc/{pid}/fd/{fd}") == "/dev/fuse" for fd in os.listdir(f"/proc/{pid}/fd")):
                found.append(pid)
        except OSError:
            pass
    return found


def moved(pid):
    """What a process read and wrote, of files and of sockets alike, and its time on a processor."""
    told = dict(line.split(": ") for line in text(f"/proc/{pid}/io").splitlines() if ": " in line)
    times = text(f"/proc/{pid}/stat").rpartition(")")[2].split()[11:13]
    return {
        "MB read by calls": int(told.get("rchar", 0)) / 1e6, "MB read from a disk": int(told.get("read_bytes", 0)) / 1e6,
        "MB written to a disk": int(told.get("write_bytes", 0)) / 1e6, "s on a processor": sum(map(int, times)) / os.sysconf("SC_CLK_TCK"),
    }  # fmt: skip


class Below:
    """The agent's program in the folder below the home folder's mount, or in the home folder once nothing is over it."""

    def __init__(self, home):
        self.home, self.top = home, tempfile.mkdtemp(prefix="nexus-image-check-", dir="/run")
        done = subprocess.run(["mount", "--bind", os.path.dirname(home), self.top], capture_output=True, check=False)
        self.there = done.returncode == 0
        self.program = home + "/.local/bin/claude"
        for _ in range(8):
            to = link(self.at()) if self.there else ""
            if not to:
                break
            self.program = os.path.normpath(os.path.join(os.path.dirname(self.program), to))

    def at(self):
        inside = os.path.relpath(self.program, os.path.dirname(self.home))
        return self.program if inside.startswith("..") else os.path.join(self.top, inside)

    def tells(self):
        """How much of the program is on the disk and in memory. To open the file below asks nothing of the mount."""
        if not self.there:
            return "the folder below could not be seen"
        try:
            with open(self.at(), "rb") as file:
                size, blocks = (it := os.fstat(file.fileno())).st_size, it.st_blocks * 512
                span, held = (ctypes.c_uint64 * 2)(0, 0), (ctypes.c_uint64 * 5)()
                good = ctypes.CDLL(None, use_errno=True).syscall(451, file.fileno(), span, held, 0) == 0
        except OSError as error:
            return "the program is not there below: " + type(error).__name__
        memory = f"{held[0] * os.sysconf('SC_PAGE_SIZE') / 1e6:.0f} MB" if good else "an unknown part"
        return f"the agent's program below: {size / 1e6:.0f} MB, {blocks / 1e6:.0f} MB of it on the disk, {memory} in memory"

    def close(self):
        if self.there:
            subprocess.run(["umount", self.top], capture_output=True, check=False)
        try:
            os.rmdir(self.top)
        except OSError:
            pass


def mapped(host, program):
    """The most of the agent's program that one of its processes has mapped in memory."""
    most = 0
    for pid in under(host, processes()):
        if link(f"/proc/{pid}/exe") == program:
            held = 0
            ours = False
            for line in text(f"/proc/{pid}/smaps").splitlines():
                if re.match(r"[0-9a-f]+-[0-9a-f]+ ", line):
                    ours = line.endswith(program)
                elif ours and line.startswith("Rss:"):
                    held += int(line.split()[1]) * 1024
            most = max(most, held)
    return most


def spans(times):
    """Moments that follow each other, as `0.5-3.0`."""
    joined = []
    for at in times:
        if joined and at - joined[-1][1] < EVERY * 1.9:
            joined[-1][1] = at
        else:
            joined.append([at, at])
    told = ", ".join(f"{a:.1f}" if a == b else f"{a:.1f}-{b:.1f}" for a, b in joined[:6])
    return told + (", ..." if len(joined) > 6 else "")


def main():
    host, home = int(sys.argv[1]), sys.argv[2]
    below = Below(home)
    kinds = Kinds(home, below.program)
    print("ready", flush=True)
    ended = threading.Event()
    threading.Thread(target=lambda: (sys.stdin.read(), ended.set()), daemon=True).start()
    before, whose = below.tells(), servers()
    first = {"network": network(), "disk": disk(), "pressure": pressure(), "sockets": sockets(), "moved": {pid: moved(pid) for pid in whose}}
    began, waits, steps, most = time.monotonic(), collections.OrderedDict(), [], 0
    while (at := time.monotonic() - began) < MOST:
        for one in sorted(look(host, kinds)):
            waits.setdefault(one, []).append(at)
        steps.append((at, network(), disk()))
        most = max(most, mapped(host, below.program))
        if ended.wait(EVERY):
            break
    took = time.monotonic() - began
    print(f"{took:.1f} s seen, {len(steps)} looks; before: {before}")
    print(f"after: {below.tells()}; a process of it had {most / 1e6:.0f} MB of it mapped")
    below.close()
    now = pressure()
    print("something waited, s:", ", ".join(f"{what} {value - first['pressure'].get(what, 0):.1f}" for what, value in now.items()) or "unknown")
    print(f"the machine received {(network() - first['network']) / 1e6:.1f} MB and read {(disk() - first['disk']) / 1e6:.1f} MB from its disks")
    # For each 2 s: the network's MB / the disks' MB.
    chosen = [steps[0], *(b for a, b in zip(steps, steps[1:]) if int(b[0] / 2) != int(a[0] / 2))][:40] if steps else []
    print("received / read from the disks, MB, each 2 s:", ", ".join(f"{(b[1] - a[1]) / 1e6:.1f}/{(b[2] - a[2]) / 1e6:.1f}" for a, b in zip(chosen, chosen[1:])) or "too short")
    received = sockets()
    received.subtract(first["sockets"])
    print("received over TCP, by process:", ", ".join(f"{label(pid) or 'one that ended'} {count / 1e6:.1f} MB" for pid, count in received.most_common(4) if count > 50000) or "nothing much")
    for pid in whose:
        now = moved(pid)
        print(f"{label(pid) or 'a process that ended'}, which serves a file system:", ", ".join(f"{value - first['moved'][pid][what]:.1f} {what}" for what, value in now.items()),
              f"and {received[pid] / 1e6:.1f} MB received")  # fmt: skip
    for (name, what), times in sorted(waits.items(), key=lambda one: -len(one[1]))[:LINES]:
        print(f"{len(times) * EVERY:.1f} s {name}: {what}, at {spans(times)}")
    if len(waits) > LINES:
        print(f"and {len(waits) - LINES} other waits")


if __name__ == "__main__":
    main()
