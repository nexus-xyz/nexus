#!/bin/bash
# cloud-image-check-home.sh [SECONDS]: what a setup can rely on while the provider's home folder is still a FUSE mount over the real
# disk, and when it changes in the middle. Run it as the machine's user, with sudo, as early as it can: before the change.
# It uses one public repository, prints no address and no content, and removes what it made. SECONDS: how long to wait
# for the change (default 300). For a machine of cloud-image-check.sh that is deleted afterwards (CHECK_CLONES=home), not
# for a computer that somebody uses.
wait_s="${1:-300}"; H="$HOME"; T="$(mktemp -d /var/tmp/home-probe.XXXXXX)"; P="$H/.home-probe"; R=/var/lib/ascii-lazy/retired/home
say() { echo "probe up=$(cut -d ' ' -f 1 /proc/uptime) $*"; }
ms() { local s e r; s=$(date +%s%N); "${@:2}" >"$T/out" 2>&1; r=$?; e=$(date +%s%N); say "time $1: $(( (e - s) / 1000000 )) ms, exit $r$([ $r = 0 ] || echo ", $(tail -1 "$T/out" | cut -c1-160)")"; return $r; }
kind() { stat -f -c %T "$1" 2>/dev/null; }
id_of() { stat -L -c '%d:%i' "$1" 2>/dev/null; }
root() { sudo -n "$@"; }
clean() { root umount -l "$T/view" "$T/below" "$T/seen" "$T/fseen" 2>/dev/null; rm -rf "$P" 2>/dev/null
  # Never through a mount that stayed: below it is the home folder.
  findmnt -n -o TARGET | grep -qF "$T" || root rm -rf "$T"; }
trap clean EXIT
chmod o+x "$H" # as the host does before a setup
mkdir -p "$P" "$T"/{below,seen,fseen,view,fview,up,work,fup,fwork}
first="$(id_of "$H")"
say "kernel $(uname -r), home is $(kind "$H"), var/tmp is $(kind /var/tmp)"
findmnt -n -o TARGET,FSTYPE,OPTIONS,PROPAGATION | grep -E "home|ascii|^/ " | sed 's/^/probe mount /'
[ "$(kind "$H")" = fuseblk ] || [ "$(kind "$H")" = fuse ] || say "NOTE the home folder is not on fuse: started too late"
# A. The folder under the mount: the parent's mount bound without what is mounted in it.
top="$(findmnt -n -o TARGET -T "$(dirname "$H")")"
root mount --bind "$top" "$T/below" || say "A FAIL no bind of $top"
B="$T/below/${H#"$top"}"; B="${B//\/\//\/}"
say "A below: $(kind "$B") $(id_of "$B"), home: $first, entries $(root ls -A "$B" | wc -l) and $(ls -A "$H" | wc -l)"
# What the home folder has and the folder below does not: kinds and times, no names.
boot="$(awk '$1 == "btime" { print $2 }' /proc/stat)"
against_boot() { if [ "${1:-0}" -le 0 ]; then echo unknown; elif [ "$1" -lt "$boot" ]; then echo "before the boot"; else echo "after the boot"; fi; }
ls -A "$H" | while IFS= read -r e; do root test -e "$B/$e" || root test -L "$B/$e" || printf '%s\n' "$e"; done > "$T/only"
n=0; while IFS= read -r e; do n=$((n + 1)); say "A entry $n is only in the home: $(stat -c %F "$H/$e"), a mount of its own: $(mountpoint -q "$H/$e" && echo yes || echo no), made $(against_boot "$(stat -c %W "$H/$e")"), last changed $(against_boot "$(stat -c %Z "$H/$e")")"; done < "$T/only"
still_only() { local n=0 e; while IFS= read -r e; do n=$((n + 1)); say "$1: entry $n is below: $({ root test -e "$B/$e" || root test -L "$B/$e"; } && echo yes || echo NO), in the home: $([ -e "$H/$e" ] || [ -L "$H/$e" ] && echo yes || echo NO)"; done < "$T/only"; }
# B. Is what is written through the home there at once?
echo one > "$P/file"; mkdir "$P/dir"
say "B a new file is below at once: $([ "$(root cat "$B/.home-probe/file" 2>/dev/null)" = one ] && echo yes || echo NO)"
ms "git clone, home" git clone -q --depth 1 "${PROBE_REPO:-https://github.com/nexus-xyz/nexus}" "$P/repo"
C="$P/repo"; D="$B/.home-probe/repo"
list() { (cd "$1" && find . -path ./.git/index -prune -o -printf '%P %y %m %U %s %T@ %l\n' | LC_ALL=C sort | sha256sum); }
ms "list, home" list "$C"; a="$(cat "$T/out")"; ms "list, below" list "$D"; b="$(cat "$T/out")"
say "B the clone has the same names, sizes, times and rights below: $([ "$a" = "$b" ] && echo yes || echo NO)"
sums() { (cd "$1" && find . -type f -print0 | LC_ALL=C sort -z | xargs -0 sha256sum | sha256sum); }
ms "read all, home" sums "$C"; a="$(cat "$T/out")"; ms "read all, below" sums "$D"; b="$(cat "$T/out")"
say "B the clone has the same content below: $([ "$a" = "$b" ] && echo yes || echo NO)"
# C. Is what is written below there through the home, and can it be moved through the home?
mkdir "$P/made" "$P/seenbefore"; ls "$P/seenbefore" >/dev/null; ls "$P/seenbefore/late" 2>/dev/null
mkdir -p "$B/.home-probe/made/nm/deep"; echo two > "$B/.home-probe/made/nm/deep/f"; echo late > "$B/.home-probe/seenbefore/late"
say "C a file made below is seen through the home: $([ "$(cat "$P/made/nm/deep/f" 2>/dev/null)" = two ] && echo yes || echo NO), one that was looked for before: $(for i in 0 1 2 3 4 5; do [ -e "$P/seenbefore/late" ] && { echo "yes, after $i s"; exit; }; sleep 1; done; echo "NO, not in 5 s")"
mv -T "$P/made/nm" "$C/nm-moved" 2>"$T/out"; say "C moved through the home: home $([ "$(cat "$C/nm-moved/deep/f" 2>/dev/null)" = two ] && echo yes || echo "NO $(tail -1 "$T/out")"), below $([ "$(cat "$D/nm-moved/deep/f" 2>/dev/null)" = two ] && echo yes || echo NO)"
rm -rf "$C/nm-moved"
# The host moves with "never replace" (renameat2, RENAME_NOREPLACE), which a FUSE file system may not have.
noreplace() { python3 -I -c 'import ctypes, os, sys
c = ctypes.CDLL(None, use_errno=True)
r = c.renameat2(-100, os.fsencode(sys.argv[1]), -100, os.fsencode(sys.argv[2]), 1)
print("yes" if r == 0 else "NO " + os.strerror(ctypes.get_errno()))' "$1" "$2"; }
mkdir "$P/n1" "$P/n3"; say "C a move that never replaces works, home: $(noreplace "$P/n1" "$P/n2"), below: $(noreplace "$B/.home-probe/n3" "$B/.home-probe/n4")"
still_only "C later"
# D. Speed of the home, for each way.
many() { mkdir "$1" && cd "$1" && for d in $(seq 100); do mkdir "$d"; for f in $(seq 50); do echo x > "$d/$f"; done; done; }
ms "copy the clone, home to home" cp -a "$C" "$P/copy"; rm -rf "$P/copy"
ms "copy the clone, home to var/tmp" cp -a "$C" "$T/copy"; rm -rf "$T/copy"
ms "own the clone (chown), home" root chown -hR "$(id -u):$(id -g)" "$C"
ms "5000 small files, home" many "$P/many"; cd /; ms "5000 small files, below" many "$B/.home-probe/many2"; cd /
rm -rf "$P/many" "$P/many2"
ms "git status, home" git -C "$C" status --porcelain
# E. Layers. uid 65534 stands for the script's user.
U=65534; idmap="X-mount.idmap=u:$(id -u):$U:1 g:$(id -g):$U:1"; opts=index=off,metacopy=off,redirect_dir=off,xino=off
ms "E a mapped view of the home's clone" root mount --bind -o "$idmap" "$C" "$T/fseen" && root umount "$T/fseen"
ms "E a layer over the home's clone" root unshare -m mount -t overlay -o "lowerdir=$C,upperdir=$T/fup,workdir=$T/fwork,$opts" overlay "$T/fview"
root chown $U:$U "$T/up"; mkdir -p "$P/up" "$P/work"; root chown $U:$U "$B/.home-probe/up"
cat > "$T/run.sh" <<'S'
set -e; B="$1"; C="$2"; T="$3"; U="$4"; m="$5"; o="$6"
mount --bind -o "$m" "$B/repo" "$T/seen"
mount -t overlay -o "lowerdir=$T/seen,upperdir=$B/up,workdir=$B/work,$o" overlay "$C"
exec setpriv --reuid=$U --regid=$U --clear-groups --no-new-privs sh -c 'cd "$1"; mkdir nm; cp README.md r; echo x >> README.md; i=0; while [ ! -e "$2/stop" ]; do i=$((i+1)); echo $i > nm/$i || echo "write failed $i"; cat r >/dev/null || echo "read failed $i"; ls . >/dev/null || echo "list failed $i"; sleep 1; done; echo "script: $i rounds"' sh "$C" "$T"
S
chmod 755 "$T"; root unshare --mount --propagation private sh "$T/run.sh" "$B/.home-probe" "$C" "$T" $U "$idmap" $opts > "$T/script.log" 2>&1 &
sleep 2; say "E a layer over the clone below, at the clone's path: $(root test -e "$B/.home-probe/up/nm/1" && echo works || echo "NO $(tail -1 "$T/script.log")"), the clone itself changed: $(git -C "$C" status --porcelain | wc -l) files"
touch "$T/running"
# F. The change of the home folder, with that script still running.
exec 5>>"$P/open"; end=$((SECONDS + wait_s)); while [ "$(id_of "$H")" = "$first" ] && [ $SECONDS -lt $end ]; do sleep 1; done
if [ "$(id_of "$H")" = "$first" ]; then say "F NOTE the home folder did not change in $wait_s s"; else
  say "F changed: home $(kind "$H") $(id_of "$H"), it is the folder that was below: $([ "$(id_of "$H")" = "$(id_of "$B")" ] && echo yes || echo NO), the clone too: $([ "$(id_of "$C")" = "$(id_of "$D")" ] && echo yes || echo NO)"
  still_only "F after the change"
  for i in ${PROBE_LOOKS:-1 15 45}; do sleep $i; say "F the old folder is mounted: $(root findmnt -n "$R" >/dev/null && echo yes || echo no), usable: $(root timeout 5 ls "$R" >/dev/null 2>&1 && echo yes || echo no), its daemon mounts: $(findmnt -n -t fuse,fuseblk -o TARGET | wc -l), script: $(root grep -c failed "$T/script.log") failures"; done
fi
echo late >&5 && say "F a file open since before gets its lines: $(grep -c late "$P/open")"; exec 5>&-
root touch "$T/stop"; wait; say "$(tail -1 "$T/script.log")"
n="$(root ls "$B/.home-probe/up/nm" | wc -l)"; root chown -hR "$(id -u):$(id -g)" "$B/.home-probe/up"
mv -T "$P/up/nm" "$C/nm" 2>"$T/out"; say "F delivered at the path: $(ls "$C/nm" 2>/dev/null | wc -l) of $n files; the clone's other files changed: $(git -C "$C" status --porcelain | grep -vc ' nm/')"
say "F mounts left of the old folder: $(findmnt -n -o TARGET | grep -c retired)"
say done
