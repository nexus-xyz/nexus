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
# On a machine that slept: what it kept.
project="$HOME/$mark-project"
work="$HOME/$mark-work"
if [ -d "$work" ]; then
  echo "kept through the sleep: $(wc -l < "$work/lines") lines, commits: $(git -C "$project" log --format=%s 2>&1 | tr '\n' ';')"
fi

# `run` and `back` are for a host that nothing ends, so the home watch goes, for good.
case "${CHECK_TRY:-}" in run|back) systemctl --user disable --now nexus-host-home.service >/dev/null 2>&1 ;; esac
# `run`: the host's sockets and locks in the person's runtime folder, which is in memory and never replaced, and a link
# at their old place. A unit of its own makes both before any other user unit starts, whichever unit runs the host.
# Only on the first watch: after a sleep the machine has to do it by itself.
units="$HOME/.config/systemd/user"
if [ "${CHECK_TRY:-}" = run ] && [ ! -f "$units/nexus-host-run.service" ]; then
  mkdir -p "$units"
  cat > "$units/nexus-host-run.service" <<'UNIT'
[Unit]
Description=Nexus: the host's sockets and locks outside the home folder
DefaultDependencies=no
Before=basic.target

[Service]
Type=oneshot
RemainAfterExit=yes
WorkingDirectory=/
ExecStart=/bin/sh -c 'at="$XDG_RUNTIME_DIR/nexus-host/run"; run="$HOME/.nexus/host/run"; mkdir -p "$at" "$HOME/.nexus/host" && chmod 700 "$at" && { [ -L "$run" ] || rm -rf "$run"; } && ln -sfn "$at" "$run"'

[Install]
WantedBy=basic.target
UNIT
  systemctl --user daemon-reload
  systemctl --user stop nexus-host.service
  systemctl --user enable --now nexus-host-run.service 2>&1
  systemctl --user start nexus-host.service
  echo "up $(cut -d ' ' -f 1 /proc/uptime)s the host's run folder is outside the home folder"
fi
echo "the host's run folder: $(readlink "$dir/run" || echo "in the home folder")"

# What a person has open while the folder is replaced (cloud-image-check-programs.py).
programs="$here/programs.py"
mkdir -p "$work"
rm -f "$work/go" "$work/quiet" "$work/hold" "$work/tried" "$work/stop"
if [ ! -d "$project" ]; then
  git init -q "$project" && git -C "$project" -c user.name=check -c user.email=check@localhost commit -q --allow-empty -m "before the folder is replaced"
fi
( cd / && exec python3 "$programs" files "$work" "${CHECK_EVERY_S:-1}" ) > "$here/files.log" 2>&1 &
( cd / && exec python3 "$programs" terminal "$project" "$work/stop" ) > "$here/terminal.log" 2>&1 &
( cd / && exec python3 "$programs" socket "$dir/run/git.sock" "$work/stop" ) > "$here/socket.log" 2>&1 &
programs_end() {
  ( cd / && exec python3 "$programs" after "$work" "$dir/workbench.sqlite3" ) > "$here/after.log" 2>&1
  touch "$work/stop"
  sleep 4
  for name in socket files terminal after; do
    case "$name" in
      socket) echo "the socket a push asks, five times a second:" ;;
      files) echo "a program from before the folder was replaced:" ;;
      terminal) echo "a terminal from before the folder was replaced:" ;;
      after) echo "a new program at the home folder's path:" ;;
    esac
    sed 's/^/  /' "$here/$name.log"
  done
  echo "commits at the path: $(git -C "$project" log --format=%s 2>&1 | tr '\n' ';')"
  echo "the host's processes, one after the other:$pids"
}

case "${CHECK_TRY:-}" in
  read) { find "$HOME" -xdev -type f -exec cat {} + > /dev/null 2>&1; echo "up $(cut -d ' ' -f 1 /proc/uptime)s every file read"; } & ;;
  mount) sudo -n mount --bind "$HOME" "$HOME" && echo "the home folder is a mount of its own" ;;
esac

good=0
looks=0
pids=""
homes=""
before=""
watch() {
  write_marks
  look
  looks=$((looks + 1))
  case "$pids " in *" ${unit%% *} "*) ;; *) pids="$pids ${unit%% *}" ;; esac
  echo "$looks" >&3
  home="$(stat -L -c '%d:%i' "$HOME" 2>/dev/null)"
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
programs_end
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
