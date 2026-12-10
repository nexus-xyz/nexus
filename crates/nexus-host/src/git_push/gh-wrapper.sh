#!/bin/sh
# Managed by nexus-host.
root="${NEXUS_HOST_DIR:-$HOME/.nexus/host}"
IFS= read -r gh < "$root/gh-binary" || exit 1

# The provisioning probes and interactive account management use the actual gh config.
case "${1-} ${2-}" in
  'auth login'|'auth logout'|'auth setup-git'|'auth switch'|'auth token') exec "$gh" "$@" ;;
esac

if [ -f "$root/gh-credential" ] &&
   [ -z "${GH_TOKEN:-}${GITHUB_TOKEN:-}${GH_CONFIG_DIR:-}" ] &&
   ! "$gh" auth token --hostname github.com >/dev/null 2>&1; then
  host=""
  pid="$(cat "$root/run/host.lock" 2>/dev/null)" || pid=""
  if [ -n "$pid" ]; then host="$(readlink "/proc/$pid/exe" 2>/dev/null)" || host=""; fi
  if [ -z "$host" ] || [ ! -x "$host" ]; then
    host="$(ls -1t "$root"/*/nexus-host 2>/dev/null | head -n 1)"
  fi
  if [ -n "$host" ] && [ -x "$host" ]; then
    token="$("$host" gh-token)" || exit 1
    if [ -n "$token" ]; then GH_TOKEN="$token" exec "$gh" "$@"; fi
  fi
fi
exec "$gh" "$@"
