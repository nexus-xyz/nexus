#!/usr/bin/env bash
# Prints the tag a release's notes start from: the newest tag of the same app that is older than TAG.
# Reads the repository's tags on stdin, one per line. Prints nothing when there is none, and the caller then
# lets GitHub pick.
#
#   previous-release-tag.sh <tag> [prefix]     prefix defaults to `v` (the desktop app); `mobile-v` for mobile.
#
# A stable tag (<prefix>X.Y.Z) starts from the previous stable tag. A beta (<prefix>X.Y.Z-beta.N) starts from the
# previous stable or beta tag. Other tags never count: rehearsals (v0.0.0-test.N), the kit's kit-<sha> and other apps'.
# Order is semver: 0.12.0-beta.1 < 0.12.0-beta.2 < 0.12.0.
set -euo pipefail

tag="${1:?usage: previous-release-tag.sh <tag> [prefix]}"
prefix="${2:-v}"

# One sortable line per tag: major minor patch kind number tag. kind is 0 for a beta and 1 for stable, so a beta
# sorts before its stable.
key() {
  local rest="${1#"$prefix"}"
  if [[ "$1" == "$prefix"* && "$rest" =~ ^([0-9]+)\.([0-9]+)\.([0-9]+)$ ]]; then
    echo "${BASH_REMATCH[1]} ${BASH_REMATCH[2]} ${BASH_REMATCH[3]} 1 0 $1"
  elif [[ "$1" == "$prefix"* && "$rest" =~ ^([0-9]+)\.([0-9]+)\.([0-9]+)-beta\.([0-9]+)$ ]]; then
    echo "${BASH_REMATCH[1]} ${BASH_REMATCH[2]} ${BASH_REMATCH[3]} 0 ${BASH_REMATCH[4]} $1"
  fi
}

current="$(key "$tag")"
if [[ -z "$current" ]]; then
  echo "previous-release-tag.sh: $tag is not a ${prefix}X.Y.Z or ${prefix}X.Y.Z-beta.N tag" >&2
  exit 2
fi
read -r _ _ _ current_kind _ _ <<<"$current"

while IFS= read -r line; do
  [[ -n "$line" ]] && key "$line"
done |
  # A stable release skips betas: its notes cover everything since the last stable.
  awk -v kind="$current_kind" 'kind == 0 || $4 == 1' |
  { cat; echo "$current"; } |
  sort -k1,1n -k2,2n -k3,3n -k4,4n -k5,5n -u |
  awk -v tag="$tag" '$6 == tag { print prev; exit } { prev = $6 }'
