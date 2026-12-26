#!/bin/sh
# Starts one machine from a saved cloud image, as a person's new session does, and watches it for its first minutes:
# does nexus-host run, and does its socket still answer at its path after boat replaced the home folder under it
# (see home_watch in cloud-image-install.sh)? Prints what changed and when. Fails when the host does not answer at the
# end; a home folder that was not replaced in that time is only printed. Always deletes the machine, saves nothing.
#
#   BOAT_API_KEY=boat_... CHECK_IMAGE=dev-nexus-cloud scripts/cloud-image-check.sh
#
# Environment:
#   BOAT_API_KEY, BOAT_API_BASE, BOAT_ORG   as in cloud-image.sh
#   CHECK_IMAGE            the saved snapshot to start from
#   CHECK_SECONDS          how long to watch (default 180); CHECK_EVERY_S the pause between looks (default 1)
#   CHECK_TRY              what to try against the replaced folder, to measure it: nothing (default), `read` (read every
#                          file of the home folder at once), `mount` (mount the home folder on itself) or `back` (once
#                          the home folder was replaced, mount the retired one at its path again)
#   CHECK_GRACE_S          how much longer to watch a host that does not answer at the end (default 60): the home folder
#                          may have been replaced a moment before, and the host needs some seconds to start again
#   CLOUD_IMAGE_POLL_S     as in cloud-image.sh
# The machine gets no environment, no secret and no session. boat stops it after 15 minutes should this script die
# before its trap; the script itself never needs more than eight.
set -eu

here="$(cd "$(dirname "$0")" && pwd)"
base="${BOAT_API_BASE:-https://boat.dev/api/v1}"
base="${base%/}"
case "$base" in
  https://*|http://127.0.0.1:*|http://localhost:*) ;;
  *) echo "cloud-image-check: BOAT_API_BASE must be https (the API key goes in every request)" >&2; exit 1 ;;
esac
: "${BOAT_API_KEY:?BOAT_API_KEY is required}"
: "${CHECK_IMAGE:?CHECK_IMAGE is required}"
seconds="${CHECK_SECONDS:-180}"
try="${CHECK_TRY:-}"
case "$try" in ""|read|mount|back) ;; *) echo "cloud-image-check: CHECK_TRY is read, mount, back or nothing" >&2; exit 1 ;; esac
grace="${CHECK_GRACE_S:-60}"
poll_s="${CLOUD_IMAGE_POLL_S:-3}"
log_name="cloud-image-check${try:+ ($try)}"
. "$here/cloud-image-boat.sh"

machine=""
cleanup() {
  status=$?
  [ -z "$machine" ] || delete_machine "$machine"
  rm -f "$auth"
  exit "$status"
}
trap cleanup EXIT
trap 'exit 130' INT TERM

say "starting a machine from $CHECK_IMAGE"
# Checks may start in the same second on alike computers. With one key boat would answer them all the same machine, and
# the first to end would delete it under the others.
one="${try:-plain}-$(od -An -N8 -tx1 /dev/urandom | tr -d ' \n')"
idem="cloud-image-check-$one"
created="$(api POST /sandboxes "$(jq -n --arg from "$CHECK_IMAGE" --arg n "nexus-cloud-image-check-$one" \
  '{name: $n, from: $from, type: "small", noEnv: true, ttlSeconds: 900, labels: {purpose: "nexus-cloud-image"},
    files: [{path: "/home/user/.nexus/host/nexus-image-check.created", content: "x", encoding: "utf8"}]}')")" || exit 1
idem=""
machine="$(printf '%s' "$created" | jq -r '.sandbox.id // empty')"
[ -n "$machine" ] || fail "boat did not answer a machine id"
end=$(( $(date +%s) + 120 ))
until machine_up "$machine"; do
  [ "$(date +%s)" -lt "$end" ] || fail "timed out waiting for the machine to be ready"
  sleep "$poll_s"
done

# The watch runs on the machine by itself: a command that waits for it would outlive one request to boat.
say "watching it for ${seconds}s"
script="$(base64 < "$here/cloud-image-check-machine.sh" | tr -d '\n')"
run_on "$machine" "cd / && d=\$(mktemp -d /tmp/nexus-image-check.XXXXXX) && printf %s '$script' | base64 -d > \"\$d/watch.sh\" \
  && { CHECK_SECONDS=$seconds CHECK_EVERY_S=${CHECK_EVERY_S:-1} CHECK_GRACE_S=$grace CHECK_TRY=$try setsid nohup sh \"\$d/watch.sh\" > \"\$d/log\" 2>&1 < /dev/null & } && echo \"\$d\"" 60 > "$auth.dir" \
  || { rm -f "$auth.dir"; fail "could not start the watch"; }
dir="$(sed -n 1p "$auth.dir")"
rm -f "$auth.dir"
case "$dir" in /tmp/nexus-image-check.*) ;; *) fail "the watch did not say where it writes" ;; esac

# Meanwhile, what boat itself says about its background restore, when it changes.
began="$(date +%s)"
before=""
while [ $(( $(date +%s) - began )) -lt "$seconds" ]; do
  now="$(api GET "/sandboxes/$machine" | jq -r '.sandbox | "hydrated=\(.hydrated) step=\(.hydration.step) files=\(.hydration.entriesTotal)"')" || now="$before"
  if [ "$now" != "$before" ]; then say "+$(( $(date +%s) - began ))s boat: $now"; before="$now"; fi
  sleep "$poll_s"
done
end=$(( $(date +%s) + grace + 60 ))
until run_on "$machine" "test -f '$dir/result'" 30 >/dev/null 2>&1; do
  [ "$(date +%s)" -lt "$end" ] || fail "the watch did not end"
  sleep "$poll_s"
done
run_on "$machine" "cat '$dir/log'; verdict=\$(cat '$dir/result'); rm -rf '$dir'; exit \"\$verdict\"" 60 >&2 || fail "nexus-host does not answer on a machine from $CHECK_IMAGE"
say "nexus-host answers on a machine from $CHECK_IMAGE"
