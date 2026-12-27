#!/usr/bin/env bash
# Is everything in a Mac release signed by us, notarized and stapled? Of the final files, as a person gets them.
#
#   verify-mac.sh <folder with one .dmg and one .zip> <the signing identity: "Developer ID Application: … (TEAM)">
set -euo pipefail
folder="$1"
team="$(sed -nE 's/.*\(([A-Z0-9]{10})\)$/\1/p' <<< "$2")"
[[ -n "$team" ]] || { echo "::error::The signing identity ends in no team id."; exit 1; }
work="$(mktemp -d)"
trap 'hdiutil detach -quiet "$work/dmg" 2> /dev/null || true; rm -rf "$work"' EXIT
stop() { echo "::error::$1"; exit 1; }

# <path> <what it is>
signed() {
  local says
  says="$(codesign --display --verbose=4 "$1" 2>&1)"
  grep -q "^TeamIdentifier=$team$" <<< "$says" || stop "$2 is not of our team."
  grep -q '^Authority=Developer ID Application: ' <<< "$says" || stop "$2 is not signed with a Developer ID."
  grep -q '^Timestamp=' <<< "$says" || stop "$2 has no time in its signature, so it ends with the certificate."
}
app() {
  local app="$1" engine="$1/Contents/Resources/bin/nexus-host" one
  codesign --verify --deep --strict --verbose=2 "$app"
  spctl --assess --type execute --verbose=2 "$app"
  xcrun stapler validate "$app"
  # Every program in it, the engine too: the system refuses one that is not hardened.
  while IFS= read -r one; do
    signed "$one" "${one#"$app/"}"
    codesign --display --verbose=2 "$one" 2>&1 | grep -qE 'flags=0x[0-9a-f]+\([a-z,-]*runtime' || stop "${one#"$app/"} is without the hardened runtime."
  done < <(find "$app" -type f -perm +111 -exec sh -c 'file -b "$1" | grep -q "Mach-O.*executable" && echo "$1"' _ {} \;)
  # Agents run in the engine. As in today's app they may ask to control other apps, and nothing more.
  codesign --verify --strict "$engine"
  one="$(codesign --display --entitlements - --xml "$engine" 2> /dev/null | plutil -convert json -o - - | jq -c keys)"
  [[ "$one" == '["com.apple.security.automation.apple-events"]' ]] || stop "The engine may do something else: $one"
  "$engine" --version
}

dmg=("$folder"/*.dmg) zip=("$folder"/*.zip)
[[ ${#dmg[@]} = 1 && ${#zip[@]} = 1 ]] || stop "One .dmg and one .zip are needed."
signed "${dmg[0]}" 'The disk image'
xcrun stapler validate "${dmg[0]}"
spctl --assess --type open --context context:primary-signature --verbose=2 "${dmg[0]}"
hdiutil attach -quiet -nobrowse -readonly -mountpoint "$work/dmg" "${dmg[0]}"
app "$work/dmg/Nexus (Electron).app"
ditto -x -k "${zip[0]}" "$work/zip"
app "$work/zip/Nexus (Electron).app"
echo "✓ The app, its engine, the disk image and the update are signed by $team, notarized and stapled."
