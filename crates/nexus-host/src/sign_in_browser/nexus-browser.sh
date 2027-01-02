#!/bin/sh
# Managed by nexus-host.
# Opens a web link in the Nexus app, in the browser of the session that ran this command.
set +x
root="${NEXUS_HOST_DIR:-$HOME/.nexus/host}"
host=""
pid="$(cat "$root/run/host.lock" 2>/dev/null)" || pid=""
if [ -n "$pid" ]; then host="$(readlink "/proc/$pid/exe" 2>/dev/null)" || host=""; fi
host_root="$(readlink -f "$root" 2>/dev/null)" || host_root="$root"
case "$host" in
  "$host_root"/*/nexus-host) ;;
  *) host="$(ls -1t "$root"/*/nexus-host 2>/dev/null | head -n 1)" ;;
esac
if [ -n "$host" ] && [ -x "$host" ]; then
  exec "$host" open-url "$@"
fi
printf 'Open this link in your browser:\n  %s\n' "$*" >&2
exit 3
