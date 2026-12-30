#!/usr/bin/env bash
# From the packed, unsigned app to what people get: signed, known to Apple, as a disk image (to install, and what today's
# app updates to) and as a .zip (what the new app updates to). Nothing from npm runs here.
#
#   pack.sh <Nexus.app> <version> <arm64 or x86_64> <out folder>
#
#   SIGN_AS                           the identity
#   SIGN_KEYCHAIN                     where it is, else the usual ones
#   APPLE_API_KEY_PATH, APPLE_API_KEY, APPLE_API_ISSUER   the key that asks Apple. Without them nothing is asked
#   MAKE_DMG                          a program that makes the image: <folder> <out>. Without it, a plain one
#   NAME                              the start of the files' names: nexus-desktop
set -euo pipefail
app="$1" version="$2" arch="$3" out="$4"
here="$(cd "$(dirname "$0")" && pwd)"
name="${NAME:-nexus-desktop}-$version-macos-$arch"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
# The workflow prints each chip's log only after packing finishes.
mark() { printf '%s %s: %s\n' "$(date -u +%FT%TZ)" "$arch" "$1"; }
known() { # <file to send> <what gets the answer> <label>
  [[ -n "${APPLE_API_KEY_PATH:-}" ]] || { echo "Not sent to Apple: $2"; return 0; }
  mark "Submit $3 to Apple"
  xcrun notarytool submit "$1" --key "$APPLE_API_KEY_PATH" --key-id "$APPLE_API_KEY" --issuer "$APPLE_API_ISSUER" --wait --timeout 45m
  mark "Staple $3"
  xcrun stapler staple "$2"
}

[[ "$(plutil -extract CFBundleShortVersionString raw "$app/Contents/Info.plist")" == "$version" ]] || { echo "The app is not $version" >&2; exit 1; }
mark 'Sign app'
"$here/sign.sh" "$app" "$SIGN_AS" "${SIGN_KEYCHAIN:-}"
mark 'Zip app for Apple'
ditto -c -k --sequesterRsrc --keepParent "$app" "$work/app.zip"
known "$work/app.zip" "$app" app
mark 'Zip app for updates'
ditto -c -k --sequesterRsrc --keepParent "$app" "$out/$name.zip"

mark 'Build disk image'
mkdir "$work/disk"
ditto "$app" "$work/disk/$(basename "$app")"
ln -s /Applications "$work/disk/Applications"
if [[ -n "${MAKE_DMG:-}" ]]; then "$MAKE_DMG" "$work/disk" "$out/$name.dmg"
else "$here/image.sh" "$work/disk" UDZO "$out/$name.dmg"; fi
if [[ "$SIGN_AS" == 'Developer ID'* ]]; then
  mark 'Sign disk image'
  codesign --force --sign "$SIGN_AS" ${SIGN_KEYCHAIN:+--keychain "$SIGN_KEYCHAIN"} --timestamp "$out/$name.dmg"
  known "$out/$name.dmg" "$out/$name.dmg" 'disk image'
fi
mark 'Finished packing'
