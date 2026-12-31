#!/bin/sh
# The installer moved to apps/desktop-next/packaging/install/install.sh. This path stays for published links.
set -eu
url="https://raw.githubusercontent.com/nexus-xyz/nexus/main/apps/desktop-next/packaging/install/install.sh"
command -v curl > /dev/null 2>&1 || { printf 'error: curl is required.\n' >&2; exit 1; }
tmp="$(mktemp -d 2> /dev/null || mktemp -d -t nexus-install)"
trap 'rm -rf "$tmp"' EXIT
curl -fsSL --retry 3 --connect-timeout 15 "$url" -o "$tmp/install.sh" || {
  printf 'error: could not download %s\n' "$url" >&2
  exit 1
}
sh "$tmp/install.sh" "$@"
