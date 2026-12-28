"""The programs a check of the cloud image runs on the machine (cloud-image-check-machine.sh), each in its own process.

boat changes what is mounted at the home folder while they run. `files`, `terminal` and `socket` start before that and
work on through it; `after` looks from a new process at the end and says whether both sides still agree.
"""

import os
import select
import socket
import sqlite3
import sys
import time

LIFE_S = 3600


def uptime():
    with open("/proc/uptime") as file:
        return file.read().split()[0]


def say(*words):
    print(*words, flush=True)


def database(path, wait_s):
    db = sqlite3.connect(path, isolation_level=None, timeout=wait_s)
    db.execute("pragma journal_mode=wal")
    db.execute("create table if not exists rows (n, who)")
    return db


def files(folder, every_s):
    """Relative paths only, as a running agent's. `rows` has this one writer; `both` gets a second one at the end."""
    os.chdir(folder)
    rows, both = database("rows.sqlite3", 5), database("both.sqlite3", 5)
    n = rows.execute("select coalesce(max(n), 0) from rows").fetchone()[0]
    was, shared, busy, tried = "", 0, 0, False
    end = time.time() + LIFE_S
    while time.time() < end and not os.path.exists("stop"):
        n += 1
        with open("lines", "a") as lines:
            lines.write("x\n")
        rows.execute("insert into rows values (?, 'before')", (n,))
        here = os.getcwd()
        now = f"{here} ({'it can' if os.access(here, os.R_OK) else 'it cannot'} open that path)"
        if now != was:
            say(f"up {uptime()}s works in {now} from line {n}")
            was = now
        if os.path.exists("hold") and not tried:
            tried = True
            both.execute("pragma busy_timeout=0")
            try:
                both.execute("insert into rows values (0, 'broke in')")
                say("LOCKS NOT SHARED: it wrote while the other side held the lock")
            except sqlite3.OperationalError as error:
                say("the other side's lock kept it out:", error)
            open("tried", "w").close()
        elif os.path.exists("go") and not os.path.exists("quiet"):
            try:
                both.execute("insert into rows values (?, 'before')", (shared,))
                shared += 1
            except sqlite3.OperationalError:
                busy += 1
        time.sleep(every_s if not os.path.exists("go") else 0.02)
    say("saw the stop file" if os.path.exists("stop") else "never saw the stop file", f"after line {n}")
    say(f"its rows in the shared database: {shared}, {busy} waits given up")
    os._exit(0)  # as a killed program: nothing is tidied up, so the write-ahead logs stay


def terminal(project, stop):
    """An open terminal: a shell in the project with a program running in it, and one more command typed at the end."""
    import pty

    pid, screen = pty.fork()
    if pid == 0:
        os.chdir(project)
        os.execvp("bash", ["bash", "--norc", "--noprofile", "-i"])
    os.write(screen, b"while :; do echo tick; sleep 1; done &\n")
    text, last, longest, ticks, typed = b"", time.time(), 0.0, 0, None
    end = time.time() + LIFE_S
    while time.time() < end and (typed is None or time.time() < typed + 3):
        if typed is None and os.path.exists(stop):
            typed = time.time()
            os.write(
                screen,
                b"git -c user.name=check -c user.email=check@localhost commit -q --allow-empty -m 'typed in the old terminal'"
                b"; echo typed: git $?, in $(pwd -P)\n",
            )
        if select.select([screen], [], [], 0.2)[0]:
            try:
                text += os.read(screen, 65536)
            except OSError:
                say(f"up {uptime()}s the shell ended")
                return
            *whole, text = text.split(b"\n")
            for line in whole:
                line = line.strip().decode(errors="replace")
                if line.endswith("tick") and "echo" not in line:
                    longest, last, ticks = max(longest, time.time() - last), time.time(), ticks + 1
                elif "typed: git " in line and "$?" not in line:
                    say(line[line.index("typed: git ") :])
                elif "fatal" in line or "error" in line:
                    say(line)
    say(f"{ticks} lines from the program in it, never more than {longest:.1f} s apart, the last {time.time() - last:.1f} s ago")


def answer(path):
    """What a git push gets when it hands the host its token: `answers` only when the host itself says yes."""
    try:
        with socket.socket(socket.AF_UNIX) as client:
            client.settimeout(1)
            client.connect(path)
            client.sendall(b"nexus-image-check-not-a-token")
            client.shutdown(socket.SHUT_WR)
            return "answers" if client.recv(1) == b"\x01" else "connects, no answer"
    except OSError as error:
        return f"fails ({type(error).__name__})"


def ask(path, stop):
    counts, was = {}, ""
    end = time.time() + LIFE_S
    while time.time() < end and not os.path.exists(stop):
        now = answer(path)
        counts[now] = counts.get(now, 0) + 1
        if now != was:
            say(f"up {uptime()}s {now}")
            was = now
        time.sleep(0.2)
    say("in all:", ", ".join(f"{count} times {what}" for what, count in counts.items()))


def sound(db):
    return db.execute("pragma integrity_check").fetchone()[0]


def after(folder, engine):
    """A new process at the home folder's path, while `files` still writes by its old one."""

    def path(name):
        return os.path.join(folder, name)

    def touch(name):
        open(path(name), "w").close()

    rows = database(path("rows.sqlite3"), 5)
    first = rows.execute("select count(*) from rows").fetchone()[0]
    time.sleep(3)
    say("sees the other side's new rows:", "yes" if rows.execute("select count(*) from rows").fetchone()[0] > first else "NO")
    say("the database only the old program writes:", sound(rows))
    both = database(path("both.sqlite3"), 5)
    before = both.execute("select count(*) from rows").fetchone()[0]
    touch("go")
    mine, busy, end = 0, 0, time.time() + 5
    while time.time() < end:
        try:
            both.execute("insert into rows values (?, 'after')", (mine,))
            mine += 1
        except sqlite3.OperationalError:
            busy += 1
        time.sleep(0.02)
    # The other side stops writing first, so its one try below meets this lock and nothing else.
    touch("quiet")
    time.sleep(1)
    both.execute("begin immediate")
    touch("hold")
    end = time.time() + 10
    while time.time() < end and not os.path.exists(path("tried")):
        time.sleep(0.1)
    both.execute("rollback")
    if not os.path.exists(path("tried")):
        say("the other side never tried the lock")
    touch("stop")
    time.sleep(2)
    total = both.execute("select count(*) from rows").fetchone()[0]
    say(f"the database both sides write: {sound(both)}, {total - before} new rows, {mine} of them mine, {busy} waits given up")
    last = rows.execute("select count(*), max(n) from rows").fetchone()
    with open(path("lines")) as lines:
        say(f"at the path: {sum(1 for _ in lines)} lines; {last[0]} rows, the last is number {last[1]}")
    for name in ("rows.sqlite3", "both.sqlite3"):
        say(f"opened again, {name}:", sound(sqlite3.connect(path(name))))
    if os.path.exists(engine):
        say("the engine's own database, read at the path:", sound(sqlite3.connect(f"file:{engine}?mode=ro", uri=True, timeout=5)))


if __name__ == "__main__":
    name, *args = sys.argv[1:]
    try:
        if name == "files":
            files(args[0], float(args[1]))
        else:
            {"terminal": terminal, "socket": ask, "after": after}[name](*args)
    except Exception as error:  # what failed is a result too
        say(f"FAILED: {type(error).__name__}: {error}")
