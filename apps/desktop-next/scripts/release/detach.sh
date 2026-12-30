#!/usr/bin/env bash
# Lets go of a disk image that nobody needs any more. The system itself looks into a fresh one (Spotlight, the check for
# malware) and can hold it for some seconds, also against -force: "Resource busy". Only then it tries again, for half a
# minute. Any other answer fails at once, with hdiutil's own words.
#
#   detach.sh <the device, as `hdiutil attach` names it: /dev/disk7>
#
# Not the folder: a first try can unmount it and still leave the device.
set -euo pipefail
device="$1"
for pause in 1 2 4 8 15 0; do
  if says="$(hdiutil detach "$device" -force 2>&1)"; then exit 0; fi
  if [[ "$says" != *'Resource busy'* || "$pause" = 0 ]]; then break; fi
  echo "$device is busy, once more in $pause s"
  sleep "$pause"
  [[ -e "$device" ]] || exit 0
done
echo "$says" >&2
lsof "$device"* >&2 2> /dev/null || true
exit 1
