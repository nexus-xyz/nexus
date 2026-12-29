#!/usr/bin/env bash
# Moves a desktop feed back to an older release: <prefix>/latest.json becomes <prefix>/<version>/latest.json, the
# manifest that version's release wrote. release.yml's `move-back` job runs it.
#
#   move-feed-back.sh <folder URL> <version> <cache-control>
#
# The folder URL is the channel's folder on the downloads bucket, as gcloud names it: gs:// then bucket/folder.
#
# An installed build never installs an older version. So people who already updated stay where they are until a
# newer release, and people who did not update yet stay on <version>.
#
# The feed can also offer the next app (`next`, which desktop-next-release.yml writes with `switch_to`). That offer stays.
# A version that cannot read it is refused until somebody ends the offer, so a move back never ends it unsaid.
#
# It refuses a version whose folder is not complete (no SHA256SUMS), a manifest that names another version, and a feed
# that is not after <version>. It writes only over the generation it read, so a release that moved the feed meanwhile
# wins. Every call reads or writes one named object: the publishers may not list.
set -euo pipefail

[[ $# -eq 3 ]] || { echo "usage: move-feed-back.sh <folder URL> <version> <cache-control>" >&2; exit 2; }
prefix="$1" target="$2" cache="$3"

stop() { echo "::error::$1" >&2; exit 1; }
# generation <object>: the object's generation, or 0 when it does not exist. Any other error stops.
generation() {
  local out
  if out="$(gcloud storage objects describe "$1" --format='value(generation)' 2>&1)"; then
    echo "$out"
  elif grep -qiE 'not found|matched no objects|404' <<< "$out"; then
    echo 0
  else
    stop "Could not read $1: $out"
  fi
}
# version_at <object> <generation>: the `version` of that generation of a manifest.
version_at() { gcloud storage cat "$1#$2" | jq -r '.version // empty'; }
# newer <a> <b>: whether version a is after version b, number by number (one channel's versions only).
newer() {
  python3 -I -c 'import re, sys
key = lambda v: tuple(int(n) for n in re.findall(r"\d+", v))
sys.exit(0 if key(sys.argv[1]) > key(sys.argv[2]) else 1)' "$1" "$2"
}

pointer="$prefix/latest.json"
manifest="$prefix/$target/latest.json"

sums="$(generation "$prefix/$target/SHA256SUMS")"
[[ "$sums" != 0 ]] || stop "$prefix/$target is not a complete release: it has no SHA256SUMS. The feed did not move."
at_manifest="$(generation "$manifest")"
[[ "$at_manifest" != 0 ]] || stop "$manifest does not exist. The feed did not move."
named="$(version_at "$manifest" "$at_manifest")"
[[ "$named" == "$target" ]] || stop "$manifest names version \"$named\", not $target. The feed did not move."

at="$(generation "$pointer")"
[[ "$at" != 0 ]] || stop "$pointer does not exist. There is no feed to move back."
current="$(version_at "$pointer" "$at")"
newer "$current" "$target" ||
  stop "The feed is at $current, which is not after $target. A move back goes to an older version. The feed did not move."

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
gcloud storage cat "$pointer#$at" > "$work/now.json"
gcloud storage cat "$manifest#$at_manifest" > "$work/latest.json"
offer="$(jq -r '(.next // {}) | [.[].version] | unique | join(", ")' "$work/now.json")"
if [[ -n "$offer" ]]; then
  [[ "$(jq -r '.readsNext == true' "$work/latest.json")" == true ]] ||
    stop "The feed offers the next app $offer, and $target cannot read that offer. To end it first, run desktop-next-release with switch_to off. The feed did not move."
  jq --slurpfile now "$work/now.json" '.next = $now[0].next' "$work/latest.json" > "$work/both.json"
  mv "$work/both.json" "$work/latest.json"
fi

gcloud storage cp --if-generation-match="$at" --cache-control="$cache" --content-type=application/json \
  "$work/latest.json" "$pointer"
echo "The feed moved back from $current to $target."
if [[ -n "$offer" ]]; then echo "It still offers the next app $offer. To end that, run desktop-next-release with switch_to off."; fi
