#!/bin/sh
# Puts the short name (`nexus-cloud`) on a versioned image that exists already.
#
# This is a release, and the only way the short name of the image people use moves. A share code (boat: `boat snapshot
# share`) belongs to a name and follows it live: whoever starts machines with that code gets the new image from the
# moment this script ends. So run it with the change that names the same image in the environment's settings, after that
# change is approved, and run it again with the earlier image on the way back. A build never does it (ALIAS=0 of
# cloud-image.sh).
#
# boat has no call that gives a saved image a second name; it saves a machine's disk. So this starts a machine from the
# versioned image, ends its host and removes what that wrote (cloud-image-quiet.sh), makes the build's own check
# (cloud-image-holds.sh), and stops it. It saves the disk under a name for this run, checks a machine from that copy
# (cloud-image-check.sh), and only then saves it under the short name. It deletes its machines and the copy, also when a
# step fails; a failure before the last save leaves the short name as it was. The versioned image is only read.
#
#   BOAT_API_KEY=boat_... RELEASE_IMAGE=nexus-cloud-<version>-<hash> scripts/cloud-image-release.sh
#
# Environment:
#   BOAT_API_KEY, BOAT_API_BASE, BOAT_ORG, CLOUD_IMAGE_TIMEOUT_S, CLOUD_IMAGE_POLL_S   as in cloud-image.sh
#   IMAGE_NAME      the short name (default nexus-cloud)
#   RELEASE_IMAGE   required: the versioned image, one of IMAGE_NAME's
set -eu

here="$(cd "$(dirname "$0")" && pwd)"
base="${BOAT_API_BASE:-https://boat.dev/api/v1}"
base="${base%/}"
case "$base" in
  https://*|http://127.0.0.1:*|http://localhost:*) ;;
  *) echo "cloud-image-release: BOAT_API_BASE must be https (the API key goes in every request)" >&2; exit 1 ;;
esac
: "${BOAT_API_KEY:?BOAT_API_KEY is required}"
: "${RELEASE_IMAGE:?RELEASE_IMAGE is required}"
alias_name="${IMAGE_NAME:-nexus-cloud}"
if ! printf '%s\n' "$RELEASE_IMAGE" | grep -qxE "$alias_name-[0-9a-z-]+-[0-9a-f]{8}"; then
  echo "cloud-image-release: RELEASE_IMAGE must be a versioned image of $alias_name, not \"$RELEASE_IMAGE\"" >&2
  exit 1
fi
wait_s="${CLOUD_IMAGE_TIMEOUT_S:-600}"
poll_s="${CLOUD_IMAGE_POLL_S:-3}"
log_name="cloud-image-release"
. "$here/cloud-image-boat.sh"

machine=""
copy=""
cleanup() {
  status=$?
  if [ -n "$copy" ]; then
    if api DELETE "/saved-snapshots/$copy" >/dev/null; then say "deleted the copy $copy"
    else say "could not delete the copy $copy: look, and delete it by hand"; fi
  fi
  [ -z "$machine" ] || delete_machine "$machine"
  rm -f "$auth"
  exit "$status"
}
trap cleanup EXIT
trap 'exit 130' INT TERM

# wait_for DESCRIPTION COMMAND...
wait_for() {
  what="$1"; shift
  end=$(( $(date +%s) + wait_s ))
  until "$@"; do
    [ "$(date +%s)" -lt "$end" ] || fail "timed out waiting for $what"
    sleep "$poll_s"
  done
}
archived() { [ "$(api GET "/sandboxes/$machine" | jq -r '.sandbox.state')" = archived ]; }
snapshot_ready() {
  case "$(api GET "/saved-snapshots/$1" | jq -r '.status // .snapshot.status')" in
    ready) return 0 ;;
    failed) fail "saving $1 failed" ;;
    *) return 1 ;;
  esac
}
# on_machine FILE SECONDS: one of the scripts beside this one, on the machine.
on_machine() {
  text="$(base64 < "$here/$1" | tr -d '\n')"
  run_on "$machine" "printf %s '$text' | base64 -d | sh" "$2" >&2
}
save() {
  say "saving $1"
  api POST /saved-snapshots "$(jq -n --arg s "$machine" --arg n "$1" '{sandboxId: $s, name: $n}')" >/dev/null || exit 1
  wait_for "$1 to be ready" snapshot_ready "$1"
}

one="$(od -An -N8 -tx1 /dev/urandom | tr -d ' \n')"
say "starting a machine from $RELEASE_IMAGE"
idem="cloud-image-release-$one"
created="$(api POST /sandboxes "$(jq -n --arg from "$RELEASE_IMAGE" --arg n "nexus-cloud-image-release-$one" \
  '{name: $n, from: $from, type: "small", noEnv: true, ttlSeconds: 1800, labels: {purpose: "nexus-cloud-image"}}')")" || exit 1
idem=""
machine="$(printf '%s' "$created" | jq -r '.sandbox.id // empty')"
[ -n "$machine" ] || fail "boat did not answer a machine id"
wait_for "the machine to be ready" machine_up "$machine"

on_machine cloud-image-quiet.sh 480 || fail "the machine's host was not ended: $alias_name was not changed"
on_machine cloud-image-holds.sh 60 || fail "the disk holds a secret or host state, or lacks a tool: $alias_name was not changed"
api POST "/sandboxes/$machine/stop" '{}' >/dev/null || exit 1
wait_for "the machine to be archived" archived

# Not a name with the short name's prefix: cloud-image.sh counts and deletes versions by that prefix.
copy="release-check-$one"
save "$copy"
CHECK_IMAGE="$copy" sh "$here/cloud-image-check.sh" || fail "a machine from the copy failed its check: $alias_name was not changed"
save "$alias_name"
say "done: $alias_name is $RELEASE_IMAGE"
