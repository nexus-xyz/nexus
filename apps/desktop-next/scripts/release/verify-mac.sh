#!/usr/bin/env bash
# Is the app in a Mac release signed by us, notarized and stapled, in the disk image and in the .zip? Of the final files,
# as a person gets them. The disk image itself is not signed (packaging/mac/pack.sh).
#
#   verify-mac.sh <folder with one .dmg and one .zip> <the signing identity: "Developer ID Application: … (TEAM)">
set -euo pipefail
folder="$1"
team="$(sed -nE 's/.*\(([A-Z0-9]{10})\)$/\1/p' <<< "$2")"
[[ -n "$team" ]] || { echo "::error::The signing identity ends in no team id."; exit 1; }
work="$(mktemp -d)"
here="$(cd "$(dirname "$0")" && pwd)" disk=''
# What the checks said stands, also when the image cannot be let go of. It then stays until the computer is gone.
tidy() { if [[ -z "$disk" ]] || "$here/detach.sh" "$disk"; then rm -rf "$work" || true; fi; }
trap tidy EXIT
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
    # Read all of the output. With grep -q, codesign can get SIGPIPE after a match.
    codesign --display --verbose=2 "$one" 2>&1 | grep -E 'flags=0x[0-9a-f]+\([a-z,-]*runtime' > /dev/null || stop "${one#"$app/"} is without the hardened runtime."
  done < <(find "$app" -type f -perm +111 -exec sh -c 'file -b "$1" | grep -q "Mach-O.*executable" && echo "$1"' _ {} \;)
  # The one that takes the place of today's app reads what that app kept in the keychain. A Mac asks for no password only
  # when the program meets the rule that today's app wrote on each entry: its id, and our team.
  if [[ "$(plutil -extract CFBundleIdentifier raw "$app/Contents/Info.plist")" == xyz.nexus.desktop-gpui ]]; then
    codesign --verify --strict -R "=identifier \"xyz.nexus.desktop-gpui\" and anchor apple generic and certificate 1[field.1.2.840.113635.100.6.2.6] exists and certificate leaf[field.1.2.840.113635.100.6.1.13] exists and certificate leaf[subject.OU] = \"$team\"" "$app" \
      || stop "This build could not read the older app's sign-in without a question."
  fi
  # Agents run in the engine. As in today's app they may ask to control other apps, and nothing more.
  codesign --verify --strict "$engine"
  one="$(codesign --display --entitlements - --xml "$engine" 2> /dev/null | plutil -convert json -o - - | jq -c keys)"
  [[ "$one" == '["com.apple.security.automation.apple-events"]' ]] || stop "The engine may do something else: $one"
  "$engine" --version
}

dmg=("$folder"/*.dmg) zip=("$folder"/*.zip)
[[ ${#dmg[@]} = 1 && ${#zip[@]} = 1 ]] || stop "One .dmg and one .zip are needed."
# Signed, but not known to Apple, is the one state that a Mac could refuse.
says="$(codesign --display "${dmg[0]}" 2>&1)" && stop 'The disk image is signed. Only the app in it is.'
grep -q 'not signed at all' <<< "$says" || stop "The disk image could not be read: $says"
disk="$(hdiutil attach -nobrowse -readonly -mountpoint "$work/dmg" "${dmg[0]}" | awk '/^\/dev\// && !one { one = $1 } END { print one }')"
[[ -n "$disk" ]] || stop "The disk image names no device."
app "$work/dmg"/*.app
ditto -x -k "${zip[0]}" "$work/zip"
app "$work/zip"/*.app
echo "✓ The app and its engine are signed by $team, notarized and stapled, in the disk image and in the update."
