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
#                          file of the home folder at once), `mount` (mount the home folder on itself), `back` (once
#                          the home folder was replaced, mount the retired one at its path again) or `run` (the host's
#                          sockets and locks outside the home folder). `back` and `run` switch the home watch off
#   CHECK_WAKES            how many times to stop the machine, start it again and watch it once more (default 0)
#   CHECK_ASLEEP_S         how long it sleeps each time (default 720): boat usually gives the same machine back, with
#                          its memory, within ten minutes, and that says nothing about a real wake
#   CHECK_GRACE_S          how much longer to watch a host that does not answer at the end (default 60): the home folder
#                          may have been replaced a moment before, and the host needs some seconds to start again
#   CLOUD_IMAGE_POLL_S     as in cloud-image.sh
# The machine gets no environment, no secret and no session. boat stops it after 15 minutes should this script die
# before its trap; the script itself never needs more than eight. Longer watches and each wake add their own time.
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
asleep="${CHECK_ASLEEP_S:-720}"
wakes="${CHECK_WAKES:-0}"
try="${CHECK_TRY:-}"
case "$try" in ""|read|mount|back|run) ;; *) echo "cloud-image-check: CHECK_TRY is read, mount, back, run or nothing" >&2; exit 1 ;; esac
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
life=$((720 + seconds + wakes * (720 + seconds + asleep)))
one="${try:-plain}-$(od -An -N8 -tx1 /dev/urandom | tr -d ' \n')"
idem="cloud-image-check-$one"
created="$(api POST /sandboxes "$(jq -n --argjson life "$life" --arg from "$CHECK_IMAGE" --arg n "nexus-cloud-image-check-$one" \
  '{name: $n, from: $from, type: "small", noEnv: true, ttlSeconds: $life, labels: {purpose: "nexus-cloud-image"},
    files: [{path: "/home/user/.nexus/host/nexus-image-check.created", content: "x", encoding: "utf8"}]}')")" || exit 1
idem=""
machine="$(printf '%s' "$created" | jq -r '.sandbox.id // empty')"
[ -n "$machine" ] || fail "boat did not answer a machine id"
is_up() {
  end=$(( $(date +%s) + 120 ))
  until machine_up "$machine"; do
    [ "$(date +%s)" -lt "$end" ] || fail "timed out waiting for the machine to be ready"
    sleep "$poll_s"
  done
}
is_up

# watch: one watch of the machine, from start to verdict.
# The watch runs on the machine by itself: a command that waits for it would outlive one request to boat.
watch() {
  say "watching it for ${seconds}s"
  script="$(base64 < "$here/cloud-image-check-machine.sh" | tr -d '\n')"
  programs="$(base64 < "$here/cloud-image-check-programs.py" | tr -d '\n')"
  run_on "$machine" "cd / && d=\$(mktemp -d /tmp/nexus-image-check.XXXXXX) && printf %s '$script' | base64 -d > \"\$d/watch.sh\" \
    && printf %s '$programs' | base64 -d > \"\$d/programs.py\" \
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
    if [ "$(date +%s)" -ge "$end" ]; then
      # What it saw so far says where it stopped.
      run_on "$machine" "cat '$dir/log'" 30 >&2 || say "its log could not be read either"
      fail "the watch did not end"
    fi
    sleep "$poll_s"
  done
  run_on "$machine" "cat '$dir/log'; verdict=\$(cat '$dir/result'); rm -rf '$dir'; exit \"\$verdict\"" 60 >&2 || fail "nexus-host does not answer on a machine from $CHECK_IMAGE"
}
watch

# look WHEN: the home folder and every retired one, the test commits in each, and where the host works.
look() {
  say "$1:"
  # As root: the retired folders are not the person's to list.
  run_on "$machine" 'sudo -n sh -s <<"LOOK"
date -u
for d in /home/user /var/lib/ascii-lazy/retired/*; do
  stat -c "%i %w %n" "$d"
  git -c safe.directory="*" -C "$d/nexus-image-check-project" log --format="  %ci %s" 2>&1
done
for p in $(pgrep -f "nexus-host serve"); do readlink "/proc/$p/cwd"; done
cat /proc/sys/kernel/random/boot_id
LOOK' 60 >&2 || true
}
wake=0
while [ "$wake" -lt "$wakes" ]; do
  wake=$((wake + 1))
  look "before sleep $wake"
  api POST "/sandboxes/$machine/stop" '{}' >/dev/null || exit 1
  end=$(( $(date +%s) + 300 ))
  until [ "$(api GET "/sandboxes/$machine" | jq -r '.sandbox.state')" = archived ]; do
    [ "$(date +%s)" -lt "$end" ] || fail "timed out waiting for the machine to sleep"
    sleep "$poll_s"
  done
  say "asleep for ${asleep}s"
  sleep "$asleep"
  api POST "/sandboxes/$machine/resume" '{}' >/dev/null || exit 1
  is_up
  look "right after wake $wake"
  watch
done
say "nexus-host answers on a machine from $CHECK_IMAGE"
