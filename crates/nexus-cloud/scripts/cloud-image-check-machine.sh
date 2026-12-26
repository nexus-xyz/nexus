#!/bin/sh
# Runs on a machine started from the cloud image (cloud-image-check.sh). Every CHECK_EVERY_S for CHECK_SECONDS it looks
# at the home folder and nexus-host, and prints a line whenever something but the clock and the disk's use changed, and
# the last one. Then it writes to `result` beside this script: 0 when the host's socket answered on the last five
# looks, else 1. A host that does not answer at the end gets CHECK_GRACE_S more.
set -u
here="$(cd "$(dirname "$0")" && pwd)"
seconds="${CHECK_SECONDS:-180}"
dir="${NEXUS_HOST_DIR:-$HOME/.nexus/host}"
retired="${RETIRED_HOME:-/var/lib/ascii-lazy/retired/home}"
XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}"
export XDG_RUNTIME_DIR

# Whether something accepts a connection on the socket a git push asks for its credential.
answers() {
  python3 -c 'import socket, sys
s = socket.socket(socket.AF_UNIX); s.settimeout(1); s.connect(sys.argv[1])' "$dir/run/git.sock" 2>/dev/null
}
look() {
  if answers; then socket=yes; good=$((good + 1)); else socket=no; good=0; fi
  if sudo -n test -e "$retired" 2>/dev/null; then old=yes; else old=no; fi
  unit="$(systemctl --user show nexus-host.service -p MainPID -p NRestarts --value 2>/dev/null | tr '\n' ' ')"
  # The mount's kind and place only: its source could name a private address.
  state="home=$(stat -L -c '%d:%i' "$HOME" 2>/dev/null) mount=$(findmnt -n -o TARGET,FSTYPE -T "$HOME" 2>/dev/null | tr -s ' ' ':') retired=$old socket=$socket pid,restarts=$unit"
}
say() { echo "up $(cut -d ' ' -f 1 /proc/uptime)s disk=$(df -kP "$HOME" 2>/dev/null | awk 'NR == 2 { print $3 }')K $state"; }

# What a person's early work goes through. Files written at once, 5, 20 and 40 seconds later, one that stays open the
# whole time, and `created`, which boat wrote when it made the machine (cloud-image-check.sh). At the end: which of them
# are in the home folder, and which only in the retired one.
mark="nexus-image-check"
mkdir -p "$dir"
exec 3> "$dir/$mark.open"
# A small folder, as a clone would be.
mkdir -p "$HOME/$mark.folder/a/b" && echo x > "$HOME/$mark.folder/one" && echo x > "$HOME/$mark.folder/a/b/two"
# Everything written from here on, or by nexus-host since the boot, is newer than this moment.
booted="$(sed -n 's/^btime //p' /proc/stat 2>/dev/null)"
# Places outside the home folder where the host's data could live instead: are they replaced too?
outside="/opt /srv /var/lib /usr/local"
places() { for place in $outside; do printf '%s=%s ' "$place" "$(stat -L -c '%d:%i' "$place" 2>/dev/null)"; done; }
places_before="$(places)"
sudo -n sh -c "echo x > /srv/$mark.0" 2>/dev/null
# written ROOT WHERE: the files under ROOT's .nexus and small folder that were written since the boot, one per line:
# path, WHERE, size, time. Names only.
written() {
  for top in .nexus "$mark.folder"; do
    sudo -n find "$1/$top" -xdev -path "$1/.nexus/browsers" -prune -o ! -type d -newermt "@${booted:-0}" \
      -printf "$top/%P\t$2\t%s bytes\t%TT\n" 2>/dev/null
  done
}
# A program from before the folder is replaced, as an open terminal or a running agent is: it works in the small folder by
# relative paths, adds a line and a database row on every look, and ends when it sees the file `stop`, which is made at the
# home folder's path at the end. So it tells whether each side still sees what the other wrote.
cat > "$here/before.py" <<'BEFORE'
import os, sqlite3, sys, time
os.chdir(sys.argv[1])
db = sqlite3.connect("rows.sqlite3", isolation_level=None)
db.execute("pragma journal_mode=wal"); db.execute("create table if not exists rows (n)")
n = 0; was = ""; end = time.time() + 1800
while time.time() < end and not os.path.exists("stop"):
    n += 1
    with open("lines", "a") as lines: lines.write("x\n")
    db.execute("insert into rows values (?)", (n,))
    at = os.getcwd()
    now = at + (" (it can open that path)" if os.access(at, os.R_OK) else " (it cannot open that path)")
    if now != was: print("works in", now, "from line", n, flush=True)
    was = now
    time.sleep(float(sys.argv[2]))
print("saw the stop file" if os.path.exists("stop") else "never saw the stop file", "after", n, "lines", flush=True)
os._exit(0)  # as a killed program: the database's log stays as it is
BEFORE
rm -f "$HOME/$mark.folder/stop" "$HOME/$mark.folder/lines" "$HOME/$mark.folder"/rows.sqlite3*
python3 "$here/before.py" "$HOME/$mark.folder" "${CHECK_EVERY_S:-1}" > "$here/before.log" 2>&1 &
program=$!
program_ends() {
  echo "a program from before the folder was replaced:"
  if kill -0 "$program" 2>/dev/null; then echo "  was still running"; else echo "  had ended by itself"; fi
  touch "$HOME/$mark.folder/stop"
  sleep 3
  kill -KILL "$program" 2>/dev/null && echo "  did not see a file made at the path within 3 s"
  sed 's/^/  /' "$here/before.log"
  echo "  at the path: $(wc -l < "$HOME/$mark.folder/lines") lines, $(python3 -c 'import sqlite3, sys
db = sqlite3.connect(sys.argv[1])
print(db.execute("select count(*) from rows").fetchone()[0], "rows, database", db.execute("pragma integrity_check").fetchone()[0])' "$HOME/$mark.folder/rows.sqlite3" 2>&1 | tail -n 1)"
}
marks="0 5 20 40"
began="$(date +%s)"
write_marks() {
  # shellcheck disable=SC2086 # a list of numbers
  set -- $marks
  [ "$#" -gt 0 ] && [ $(( $(date +%s) - began )) -ge "$1" ] || return 0
  echo x > "$HOME/$mark.$1" && echo x > "$dir/$mark.$1"
  echo "up $(cut -d ' ' -f 1 /proc/uptime)s wrote the files of second $1"
  shift
  marks="$*"
}
# where NAME: whether that file, by its path under the home folder, is there and in the retired one.
where() {
  here_now=no; before_now=no
  [ -e "$HOME/$1" ] && here_now=yes
  sudo -n test -e "$retired/$1" 2>/dev/null && before_now=yes
  echo "  $1: home=$here_now retired=$before_now"
}
case "${CHECK_TRY:-}" in
  read) { find "$HOME" -xdev -type f -exec cat {} + > /dev/null 2>&1; echo "up $(cut -d ' ' -f 1 /proc/uptime)s every file read"; } & ;;
  sleep)
    # A project with a commit from before the folder is replaced; `watch` makes the one after it.
    commit() { git -C "$HOME/$mark-project" -c user.name=check -c user.email=check@localhost commit -q --allow-empty -m "$1"; }
    if [ ! -d "$HOME/$mark-project" ]; then git init -q "$HOME/$mark-project" && commit "before the folder is replaced"; first=yes; fi ;;
  mount) sudo -n mount --bind "$HOME" "$HOME" && echo "the home folder is a mount of its own" ;;
esac

good=0
looks=0
homes=""
before=""
watch() {
  write_marks
  look
  looks=$((looks + 1))
  echo "$looks" >&3
  home="$(stat -L -c '%d:%i' "$HOME" 2>/dev/null)"
  if [ -n "${first:-}" ] && [ -n "$homes" ] && [ "$home" != "${homes# }" ]; then
    first=""
    [ -d "$HOME/$mark-project" ] || git init -q "$HOME/$mark-project"
    commit "after the folder was replaced"
  fi
  # Before the home watch looks twice and ends the host.
  if [ "${CHECK_TRY:-}" = back ] && [ -n "$homes" ] && [ "$home" != "${homes# }" ] && [ "$old" = yes ] && [ -z "${back:-}" ]; then
    back=done
    sudo -n mount --bind "$retired" "$HOME" && echo "up $(cut -d ' ' -f 1 /proc/uptime)s the retired folder is mounted at the home's path"
  fi
  case " $homes " in *" $home "*) ;; *) homes="$homes $home" ;; esac
  [ "$state" = "$before" ] || say
  before="$state"
  sleep "${CHECK_EVERY_S:-1}"
}
end=$(( $(date +%s) + seconds ))
while [ "$(date +%s)" -lt "$end" ]; do watch; done
# The home folder may have been replaced a moment ago: give the host the time to start again.
end=$((end + ${CHECK_GRACE_S:-60}))
while [ "$good" -lt 5 ] && [ "$(date +%s)" -lt "$end" ]; do watch; done
say
set -- $homes
if [ "$#" -gt 1 ]; then echo "the home folder was replaced $(($# - 1)) time(s)"; else echo "the home folder was not replaced while this ran"; fi
program_ends
echo "home folder: $(du -skx "$HOME" 2>/dev/null | cut -f 1)K, $(find "$HOME" -xdev 2>/dev/null | wc -l) entries"
echo "early files:"
under="${dir#"$HOME"/}"
for n in 0 5 20 40; do where "$mark.$n"; where "$under/$mark.$n"; done
where "$under/$mark.created"
echo "  the file kept open: $(cat "$dir/$mark.open" 2>/dev/null | wc -l) of $looks lines at its path"
echo "outside the home folder, at first: $places_before"
echo "outside the home folder, at last:  $(places)"
if [ -e "/srv/$mark.0" ]; then echo "  the early file in /srv is still there"; else echo "  the early file in /srv is gone"; fi
sudo -n rm -f "/srv/$mark.0"
if sudo -n ls "$retired" >/dev/null 2>&1; then echo "the retired folder is there and readable"; else echo "no readable retired folder at the end"; fi
echo "written since the boot (path, folder, size, time):"
{ written "$HOME" home; written "$retired" retired; } | sort | head -n 200 | sed 's/^/  /'
rm -rf "$HOME/$mark".* "$dir/$mark".*
echo "the home watch's log:"
journalctl --user -b -u nexus-host-home.service -o short-monotonic --no-pager 2>/dev/null | tail -n 40
if [ "$good" -ge 5 ]; then verdict=0; else verdict=1; fi
echo "$verdict" > "$here/result.part" && mv "$here/result.part" "$here/result"
