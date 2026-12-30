#!/usr/bin/env bash
# Makes a disk image of a folder. `hdiutil create` mounts it for a moment, and on a Mac that is busy with it (Spotlight, a
# virus check) it says "Resource busy" now and then. That is asked again, for about a minute. Any other answer fails at
# once, and hdiutil's own words are always shown.
#
#   image.sh <folder> <format: UDZO, UDRW> <out.dmg>
set -euo pipefail
folder="$1" format="$2" out="$3"
for wait in 2 4 8 16 30 0; do
  if says="$(hdiutil create -ov -fs HFS+ -volname Nexus -srcfolder "$folder" -format "$format" "$out" 2>&1)"; then exit 0; fi
  echo "$says" >&2
  [[ "$says" == *'Resource busy'* && "$wait" != 0 ]] || exit 1
  sleep "$wait"
done
