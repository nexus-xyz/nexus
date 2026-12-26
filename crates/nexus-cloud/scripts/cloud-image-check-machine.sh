#!/bin/sh
# Runs on a machine started from the cloud image (cloud-image-check.sh). Every CHECK_EVERY_S for CHECK_SECONDS it looks
# at the home folder and nexus-host, and prints a line whenever something but the clock and the disk's use changed, and
# the last one. Then it writes to `result` beside this script: 0 when the host's socket answered on the last five
# looks, else 1.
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

# Two files a program here writes before the folder may be replaced: one it closes at once, one it keeps open. At the
# end their lines tell what a person's early work would have lost.
closed="$HOME/.nexus-image-check.closed"
open="$HOME/.nexus-image-check.open"
echo early > "$closed"
exec 3> "$open"
case "${CHECK_TRY:-}" in
  read) { find "$HOME" -xdev -type f -exec cat {} + > /dev/null 2>&1; echo "up $(cut -d ' ' -f 1 /proc/uptime)s every file read"; } & ;;
  mount) sudo -n mount --bind "$HOME" "$HOME" && echo "the home folder is a mount of its own" ;;
esac

good=0
looks=0
homes=""
before=""
end=$(( $(date +%s) + seconds ))
while [ "$(date +%s)" -lt "$end" ]; do
  look
  looks=$((looks + 1))
  echo "$looks" >&3
  home="$(stat -L -c '%d:%i' "$HOME" 2>/dev/null)"
  case " $homes " in *" $home "*) ;; *) homes="$homes $home" ;; esac
  [ "$state" = "$before" ] || say
  before="$state"
  sleep "${CHECK_EVERY_S:-1}"
done
say
set -- $homes
if [ "$#" -gt 1 ]; then echo "the home folder was replaced $(($# - 1)) time(s)"; else echo "the home folder was not replaced while this ran"; fi
echo "home folder: $(du -skx "$HOME" 2>/dev/null | cut -f 1)K, $(find "$HOME" -xdev 2>/dev/null | wc -l) entries"
echo "early file: $(cat "$closed" 2>/dev/null || echo gone); file kept open: $(cat "$open" 2>/dev/null | wc -l) of $looks lines"
rm -f "$closed" "$open"
echo "the home watch's log:"
journalctl --user -b -u nexus-host-home.service -o short-monotonic --no-pager 2>/dev/null | tail -n 40
if [ "$good" -ge 5 ]; then verdict=0; else verdict=1; fi
echo "$verdict" > "$here/result.part" && mv "$here/result.part" "$here/result"
