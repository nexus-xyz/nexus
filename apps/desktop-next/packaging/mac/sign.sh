#!/usr/bin/env bash
# Signs the packed app, from the inside out. It is a script and not the packager, so that the job that holds the
# certificate runs nothing from npm. Two programs get other rights than the rest: the app itself, and the engine, in
# which agents run and not Chromium (scripts/sign-mac.cjs does the same in a trial).
#
#   sign.sh <Nexus.app> <signing identity> [keychain]
set -euo pipefail
app="$1" who="$2" keychain="${3:-}"
build="$(cd "$(dirname "$0")/../../build" && pwd)"
flags=(--force --sign "$who")
[[ -z "$keychain" ]] || flags+=(--keychain "$keychain")
# The hardened runtime loads only what one Apple team signed. A made-up certificate has no team.
[[ "$who" != 'Developer ID'* ]] || flags+=(--options runtime --timestamp)
# <entitlements> <path>
sign() { codesign "${flags[@]}" --entitlements "$build/entitlements.mac$1.plist" "$2"; }

engine="$app/Contents/Resources/bin/nexus-host"
[[ -f "$engine" ]] || { echo "The engine is not in $app" >&2; exit 1; }
# Deepest first: a signature covers the ones inside.
while IFS= read -r file; do
  [[ "$file" != "$engine" ]] || continue
  if file -b "$file" | grep -q 'Mach-O'; then sign .inherit "$file"; fi
done < <(find "$app/Contents" -type f \( -perm +111 -o -name '*.dylib' -o -name '*.node' -o -name '*.so' \) ! -path "$app/Contents/MacOS/*" | awk '{ print gsub("/", "/"), $0 }' | sort -rn | cut -d' ' -f2-)
while IFS= read -r bundle; do sign .inherit "$bundle"; done < <(find "$app/Contents" -type d \( -name '*.framework' -o -name '*.app' -o -name '*.xpc' \) | awk '{ print gsub("/", "/"), $0 }' | sort -rn | cut -d' ' -f2-)
sign .engine "$engine"
sign '' "$app"
codesign --verify --deep --strict "$app"
