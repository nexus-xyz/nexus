#!/bin/sh
# Runs ON a machine started from a saved image, sent by cloud-image-release.sh, before its disk is saved again. A
# started machine runs nexus-host, which writes its own token, keys and databases: machines must not share them. So this
# ends the host, keeps it ended, and removes what it wrote. Gateway does the same before it saves a copy of its own.
set -eu
export XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}"

# The mask is in memory, so the saved disk does not hold it and its machines start their host.
units='nexus-host-home.service nexus-host.service'
masks="$XDG_RUNTIME_DIR/systemd/user.control"
quiet() {
  mkdir -p "$masks" || return 1
  for u in $units; do ln -sfn /dev/null "$masks/$u" || return 1; done
  systemctl --user daemon-reload || return 1
  for u in $units; do
    [ "$(systemctl --user show -p LoadState --value "$u")" = masked ] || return 1
  done
  systemctl --user stop $units
}
end_host() {
  n=0
  until quiet; do
    n=$((n + 1))
    [ "$n" -lt 30 ] || { echo "the host's units were not stopped" >&2; exit 1; }
    sleep 2
  done
  n=0
  while pgrep -u "$(id -u)" -x nexus-host >/dev/null; do
    n=$((n + 1))
    [ "$n" -lt 10 ] || { echo "nexus-host still runs" >&2; exit 1; }
    pkill -KILL -u "$(id -u)" -x nexus-host || true
    sleep 1
  done
}

# The host ends before the wait for the home folder, and once more after it, as Gateway does it. With the wait first, the
# host's database could not be removed on a real machine ("Device or resource busy").
end_host
# After a start the home folder still arrives: boat then changes what is mounted at its path. Wait for that.
began=$(date +%s)
calm=0
while [ "$calm" -lt 3 ] && [ $(( $(date +%s) - began )) -lt 300 ]; do
  case "$(findmnt -n -o FSTYPE -T "$HOME")" in ''|fuse*) calm=0 ;; *) calm=$((calm + 1)) ;; esac
  sleep 1
done
[ "$calm" -ge 3 ] || { echo "the home folder did not settle in 300 s" >&2; exit 1; }
end_host

# Only the folders with the host's program stay in ~/.nexus/host.
host="$HOME/.nexus/host"
[ ! -L "$host" ] || { echo "$host is a link" >&2; exit 1; }
host_state() {
  for p in "$host"/* "$host"/.[!.]* "$host"/..?*; do
    if [ ! -e "$p" ] && [ ! -L "$p" ]; then continue; fi
    if [ ! -L "$p" ] && [ -f "$p/nexus-host" ]; then continue; fi
    "$@" "$p" || return 1
  done
}
n=0
until host_state rm -rf --; do
  n=$((n + 1))
  if [ "$n" -ge 12 ]; then
    findmnt -n -o TARGET,FSTYPE | grep -F "$HOME" >&2 || true
    echo "the host's state cannot be removed" >&2
    exit 1
  fi
  sleep 5
done
[ -z "$(host_state echo)" ] || { echo "the host's state is still there" >&2; exit 1; }
rm -rf "$HOME/.config/ascii" "$HOME/.bash_history" "$HOME/.zsh_history" "$HOME/.sh_history"
# For the log: the names of what else was written in the home folder since this machine started.
echo "written since the start:"
find "$HOME" -xdev -type f -newer /proc/1 2>/dev/null | head -40
echo "quiet"
