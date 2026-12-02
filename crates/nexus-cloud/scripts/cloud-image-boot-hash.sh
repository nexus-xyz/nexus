#!/bin/sh
# Prints IMAGE_HOST_BOOT for cloud-image.sh: a SHA-256 over the git blob ids, at HEAD, of the nexus-host sources that
# run at a cloud machine's boot (cloud-image-boot-sources says which, and why).
#
# Sources, not the binary: the binary changes on every internal build (its version carries the build number and the
# commit), so its checksum would rebuild the image every night. A blob id changes only when that file's content does.
# It reads git's trees only, so it works in a shallow, sparse checkout.
#
#   scripts/cloud-image-boot-hash.sh [ROOT [LIST]]
#
#   ROOT  the folder the listed paths are relative to (default: the repository root, three folders up from here); in
#         a git checkout, read at its HEAD
#   LIST  the list of paths (default cloud-image-boot-sources beside this script); `#` lines and blank lines skipped
#
# Fails, and prints nothing, when a listed path is not a file at HEAD or the list names none.
set -eu

here="$(cd "$(dirname "$0")" && pwd)"
root="${1:-$here/../../..}"
list="${2:-$here/cloud-image-boot-sources}"
[ -f "$list" ] || { echo "cloud-image-boot-hash: no list at $list" >&2; exit 1; }
cd "$root"

lines=""
count=0
while IFS= read -r path || [ -n "$path" ]; do
  case "$path" in ''|'#'*) continue ;; esac
  # ls-tree reads the path relative to this folder from HEAD's trees: `<mode> <type> <id>\t<path>`. A folder is a
  # `tree`, a missing path prints nothing; both fail.
  entry="$(git ls-tree HEAD -- "$path")" || entry=""
  blob="$(printf '%s\n' "$entry" | awk -F '[ \t]' 'NF >= 4 && $2 == "blob" { print $3 }')"
  if [ -z "$blob" ] || [ "$(printf '%s\n' "$entry" | wc -l)" -ne 1 ]; then
    echo "cloud-image-boot-hash: $path is not a file at HEAD in $root (moved? update $list)" >&2
    exit 1
  fi
  lines="$lines$path $blob
"
  count=$((count + 1))
done < "$list"
[ "$count" -gt 0 ] || { echo "cloud-image-boot-hash: $list names no path" >&2; exit 1; }
printf '%s' "$lines" | sha256sum | cut -d ' ' -f 1
