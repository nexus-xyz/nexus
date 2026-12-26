#!/bin/sh
# Builds the saved machine image ("golden image") that new Nexus cloud machines start from: a builder
# machine on boat, the install (cloud-image-install.sh) over boat's /commands, a check that no secret got in, then
# the saved snapshot `nexus-cloud-<version>-<hash>`, a machine started from it to see that its host runs and stays
# reachable (cloud-image-check.sh), and then `nexus-cloud` (the alias the Gateway creates machines from). It always
# deletes its machines, also when a step fails.
#
# Which versioned snapshots it deletes:
#   - after a good build, those older than the three newest, never one KEEP_NAMES lists. Without KEEP_NAMES it deletes
#     none: it cannot know which ones an environment starts machines from;
#   - after a failed or stopped build, only the one this run saved.
# It never saves over a versioned snapshot that exists: a second build of the same version and inputs gets a number.
#
# It costs money (a builder machine and saved snapshots), so it builds only when an input changed: <hash> is the first 8
# characters of a SHA-256 over the host's release version (the app's, without its pre-release: the host updates itself
# on connect, so a new internal build of the same release does not need a new image), the host's boot sources when
# IMAGE_HOST_BOOT is set, the pinned Claude Code, Codex, Playwright MCP, uv and Nexus CLI versions, and
# cloud-image-install.sh itself. When the newest versioned snapshot already has this hash, and the alias came from the
# same builder, it prints "unchanged" and calls boat for nothing but the two reads. FORCE=1 builds anyway.
#
# "Updates itself on connect" does not cover the boot: a new machine boots the image's host, and its boot setup
# (cloud.json, the clone, the setup script as its own OS user) runs before any app connects. A change there on the same
# release line must still make a new image, so CI passes IMAGE_HOST_BOOT from cloud-image-boot-hash.sh: a hash of
# those sources (cloud-image-boot-sources lists them), not of the binary, which changes on every build. Without it the
# hash is what it was before, so a run by hand keeps working.
#
#   BOAT_API_KEY=boat_... NEXUS_HOST_URL=https://.../nexus-host_<v>_linux-x86_64.gz VERSION=<v> scripts/cloud-image.sh
#
# Environment:
#   BOAT_API_KEY      required. A boat key that may create machines, run commands, save snapshots and delete its own.
#   BOAT_API_BASE     default https://boat.dev/api/v1 (https, or http on localhost for a test)
#   BOAT_ORG          optional organization (sent as X-Boat-Org)
#   NEXUS_HOST_URL    where the builder downloads nexus-host (x86_64, the gzipped release file or a plain binary), or
#   NEXUS_HOST_PATH   a file on this computer (uploaded to the builder through boat)
#   NEXUS_HOST_SHA256 checksum of that file: required with NEXUS_HOST_URL, optional with NEXUS_HOST_PATH
#   VERSION           the desktop version the host is built from; names the snapshot (default: the app's version in
#                     desktop-gpui/Cargo.toml)
#   IMAGE_HOST_VERSION  the host's part of the hash (default: VERSION's release version, without its pre-release)
#   IMAGE_HOST_BOOT   optional: the host's boot sources' part of the hash, `scripts/cloud-image-boot-hash.sh`'s output
#                     for the commit the host was built from. Unset or empty: not part of the hash
#   FORCE             1: build even when nothing changed
#   IMAGE_NAME        the alias and the versioned snapshots' prefix (default nexus-cloud). Give a test image its own name,
#                     one that does not start with "nexus-cloud-": this script deletes old snapshots by that prefix.
#   CLAUDE_CODE_VERSION, CODEX_VERSION, OPENCODE_VERSION, UV_VERSION   the pinned tools (defaults below; raise them here in a PR). The
#                     desktop app pins none of them; the defaults were the latest on npm and PyPI on 2026-11-04.
#   NEXUS_CLI_VERSION, NEXUS_CLI_SHA256   the pinned native Nexus CLI (linux-x64) and its download's checksum, as
#                     `GET https://api.nexus.inc/cli/version?target=linux-x64` answers them. Raise both together.
#   KEEP              versioned snapshots to keep (default 3)
#   KEEP_NAMES        snapshots never to delete, separated by spaces: the ones an environment's settings name now, and
#                     the ones they named before, which are the way back. Unset or empty: no old snapshot is deleted
#   CLOUD_IMAGE_TIMEOUT_S   how long to wait for each boat state (default 600); CLOUD_IMAGE_POLL_S the pause between asks (3)
#   CLOUD_IMAGE_DEADLINE_S  the whole build's limit (default 1200); past it the build stops and the builder is deleted
# Needs curl and jq. Nothing here prints the API key.
set -eu

here="$(cd "$(dirname "$0")" && pwd)"
base="${BOAT_API_BASE:-https://boat.dev/api/v1}"
base="${base%/}"
case "$base" in
  https://*|http://127.0.0.1:*|http://localhost:*) ;;
  *) echo "cloud-image: BOAT_API_BASE must be https (the API key goes in every request)" >&2; exit 1 ;;
esac
: "${BOAT_API_KEY:?BOAT_API_KEY is required}"
# The app's `[package]` version (desktop-gpui/Cargo.toml), three folders up from this crate's scripts/.
app_version="$(sed -n '/^\[package\]/,/^\[/s/^version = "\(.*\)"/\1/p' "$here/../../../Cargo.toml" | head -1)"
version="${VERSION:-$app_version}"
claude_version="${CLAUDE_CODE_VERSION:-2.1.334}"
codex_version="${CODEX_VERSION:-0.177.4}"
opencode_version="${OPENCODE_VERSION:-2.4.3}"
uv_version="${UV_VERSION:-0.13.7}"
nexus_cli_version="${NEXUS_CLI_VERSION:-0.45.0}"
nexus_cli_sha256="${NEXUS_CLI_SHA256:-e993aa2de5b9f664aa257bdf9090526d26f659c01624dac1d25c0878179f7762}"
keep="${KEEP:-3}"
wait_s="${CLOUD_IMAGE_TIMEOUT_S:-600}"
deadline_s="${CLOUD_IMAGE_DEADLINE_S:-1200}"
started_at="$(date +%s)"
poll_s="${CLOUD_IMAGE_POLL_S:-3}"
# link.rs's PLAYWRIGHT_MCP is the one source: read it, so the image and the app never name two versions.
playwright="$(sed -n 's/^pub const PLAYWRIGHT_MCP: &str = "\(.*\)";/\1/p' "$here/../src/link.rs")"
[ -n "$playwright" ] || { echo "cloud-image: could not read PLAYWRIGHT_MCP from link.rs" >&2; exit 1; }
if [ -z "${NEXUS_HOST_URL:-}" ] && [ ! -f "${NEXUS_HOST_PATH:-/nonexistent}" ]; then
  echo "cloud-image: set NEXUS_HOST_URL or NEXUS_HOST_PATH (an existing file)" >&2
  exit 1
fi
if [ -n "${NEXUS_HOST_URL:-}" ] && [ -z "${NEXUS_HOST_SHA256:-}" ]; then
  echo "cloud-image: NEXUS_HOST_SHA256 is required with NEXUS_HOST_URL (the builder runs the file it downloads)" >&2
  exit 1
fi
command -v jq >/dev/null && command -v curl >/dev/null || { echo "cloud-image: curl and jq are required" >&2; exit 1; }

# boat's saved-snapshot names: lowercase letters, digits and dashes.
slug="$(printf '%s' "$version" | tr 'A-Z' 'a-z' | sed 's/[^a-z0-9]/-/g')"
host_release="${IMAGE_HOST_VERSION:-${version%%-*}}"
# The boot line only when IMAGE_HOST_BOOT is set: without it the hashed text, so the hash, is byte for byte the one
# without boot sources, and an existing image stays "unchanged".
boot_line=""
[ -z "${IMAGE_HOST_BOOT:-}" ] || boot_line="boot=$IMAGE_HOST_BOOT
"
hash="$({ printf 'host=%s\n%sclaude=%s\ncodex=%s\nopencode=%s\nplaywright=%s\nuv=%s\nnexus=%s\ninstall=%s\n' "$host_release" "$boot_line" \
  "$claude_version" "$codex_version" "$opencode_version" "$playwright" "$uv_version" "$nexus_cli_version" \
  "$(sha256sum < "$here/cloud-image-install.sh" | cut -d ' ' -f 1)"; } | sha256sum | cut -c1-8)"
image_name="${IMAGE_NAME:-nexus-cloud}"
name="$image_name-$slug-$hash"
alias_name="$image_name"

. "$here/cloud-image-boat.sh"

builder=""
# The versioned snapshot this run saved, until the alias is saved too: a build that ends before that leaves none.
own=""
cleanup() {
  status=$?
  if [ -n "$own" ]; then
    if api DELETE "/saved-snapshots/$own" >/dev/null; then say "deleted $own, which this run saved"
    else say "could not delete $own, which this run may have saved: look, and delete it by hand"; fi
  fi
  if [ -n "$builder" ]; then
    delete_machine "$builder"
  fi
  rm -f "$auth"
  exit "$status"
}
trap cleanup EXIT
trap 'exit 130' INT TERM

past_deadline() { [ $(( $(date +%s) - started_at )) -lt "$deadline_s" ] || fail "past the ${deadline_s}s limit for the whole build"; }

# wait_for DESCRIPTION COMMAND...: runs the command every $poll_s seconds until it succeeds, or fails after $wait_s.
wait_for() {
  what="$1"; shift
  end=$(( $(date +%s) + wait_s ))
  until "$@"; do
    [ "$(date +%s)" -lt "$end" ] || fail "timed out waiting for $what"
    past_deadline
    sleep "$poll_s"
  done
}
sandbox_is() { [ "$(api GET "/sandboxes/$builder" | jq -r '.sandbox.state')" = "$1" ]; }
snapshot_ready() {
  case "$(api GET "/saved-snapshots/$1" | jq -r '.status // .snapshot.status')" in
    ready) return 0 ;;
    failed) fail "saving $1 failed" ;;
    *) return 1 ;;
  esac
}

# run_on_builder COMMAND [SECONDS]: the command on the builder; prints its output, fails on a non-zero exit. No
# command may run past the whole build's limit: the script must still be there to delete the builder.
run_on_builder() {
  seconds="${2:-60}"
  left=$(( deadline_s - $(date +%s) + started_at ))
  [ "$left" -gt 0 ] || fail "past the ${deadline_s}s limit for the whole build"
  [ "$seconds" -le "$left" ] || seconds="$left"
  run_on "$builder" "$1" "$seconds" >&2
}

# Unchanged? The newest versioned snapshot carries this hash, and the alias was saved from the same builder.
if [ "${FORCE:-}" != 1 ]; then
  newest="$(api GET /saved-snapshots | jq -r --arg prefix "$image_name-" '(.snapshots // .savedSnapshots // [])
    | map(select(.name | startswith($prefix))) | sort_by(.createdAt) | last | .name // empty')" || exit 1
  if [ -n "$newest" ] && [ "${newest##*-}" = "$hash" ]; then
    source_of() { api GET "/saved-snapshots/$1" | jq -r '.snapshot.sourceSandboxId // .sourceSandboxId // empty'; }
    from_newest="$(source_of "$newest")" || exit 1
    from_alias="$(source_of "$alias_name" 2>/dev/null || true)"
    if [ -n "$from_newest" ] && [ "$from_newest" = "$from_alias" ]; then
      say "unchanged: $alias_name is already $newest (inputs hash $hash); nothing built"
      exit 0
    fi
  fi
fi

# A versioned name that exists stays as it is: an environment may start machines from it.
saved="$(api GET /saved-snapshots)" || exit 1
taken="$(printf '%s' "$saved" | jq -r '(.snapshots // .savedSnapshots) | .[].name')" || fail "could not read which snapshots exist"
n=1
while printf '%s\n' "$taken" | grep -qxF "$name"; do
  n=$((n + 1))
  name="$image_name-$slug-$n-$hash"
done

say "creating the builder (no environment, small)"
idem="cloud-image-$$-$(date +%s)"
created="$(api POST /sandboxes "$(jq -n --arg n "nexus-cloud-image-builder-$slug" \
  '{name: $n, type: "small", noEnv: true, ttlSeconds: 1800, labels: {purpose: "nexus-cloud-image"}}')")" || exit 1
idem=""
builder="$(printf '%s' "$created" | jq -r '.sandbox.id')"
[ -n "$builder" ] && [ "$builder" != null ] || fail "boat did not answer a machine id"
wait_for "the builder to be ready" machine_up "$builder"

# nexus-host: a download on the builder, or a file uploaded through boat's upload URL.
host_env="HOST_DIR=$(sq "$slug")"
if [ -n "${NEXUS_HOST_URL:-}" ]; then
  host_env="$host_env HOST_URL=$(sq "$NEXUS_HOST_URL")"
else
  target=".nexus-image/nexus-host.upload"
  url="$(api POST "/sandboxes/$builder/files/upload-url" "$(jq -n --arg p "$target" '{path: $p, ttlSeconds: 900}')" | jq -r '.url')"
  # The pre-signed URL goes in on stdin too: it grants the upload until it expires.
  printf 'url = "%s"\n' "$url" | curl -fsS -m 600 -X PUT --data-binary "@$NEXUS_HOST_PATH" -K - >/dev/null \
    || fail "could not upload nexus-host"
  host_env="$host_env HOST_FILE=\"\$HOME/$target\""
fi
[ -z "${NEXUS_HOST_SHA256:-}" ] || host_env="$host_env HOST_SHA256=$(sq "$NEXUS_HOST_SHA256")"

say "installing over /commands (version $version, claude $claude_version, codex $codex_version, opencode $opencode_version, $playwright, uv $uv_version, nexus $nexus_cli_version)"
script="$(base64 < "$here/cloud-image-install.sh" | tr -d '\n')"
# One command per stage: boat ends a command after 10 minutes.
cli_env="NEXUS_CLI_VERSION=$(sq "$nexus_cli_version") NEXUS_CLI_SHA256=$(sq "$nexus_cli_sha256")"
[ -z "${NEXUS_CLI_URL:-}" ] || cli_env="$cli_env NEXUS_CLI_URL=$(sq "$NEXUS_CLI_URL")"
for stage in host agents browser build finish; do
  past_deadline
  say "stage $stage"
  run_on_builder "printf %s '$script' | base64 -d | STAGE=$stage $host_env $cli_env CLAUDE_CODE_VERSION=$(sq "$claude_version") CODEX_VERSION=$(sq "$codex_version") OPENCODE_VERSION=$(sq "$opencode_version") PLAYWRIGHT_MCP=$(sq "$playwright") UV_VERSION=$(sq "$uv_version") sh -s" 600 \
    || fail "the install failed in stage $stage"
done

say "checking that the image holds no secret and every tool"
# Each of these appears only when something signed in or a host ran here; any one in the image would be copied into
# every person's machine.
run_on_builder '
bad=""
for f in .nexus/host/agent.env .nexus/host/mcp.json .nexus/host/token .nexus/cloud/stop-key.header \
  .config/gh/hosts.yml .config/ascii/boat/config.json .claude/.credentials.json .codex/auth.json \
  .local/share/opencode/auth.json .nexus/factory/config.json .git-credentials .netrc; do
  if [ -e "$HOME/$f" ]; then bad="$bad $f"; fi
done
# Text files only (-I): nexus-host and the Nexus CLI name the token prefix in their own strings.
if [ -n "$(grep -rlsI "sk-ant-" "$HOME/.claude" "$HOME/.claude.json" "$HOME/.codex" "$HOME/.nexus" 2>/dev/null)" ]; then bad="$bad sk-ant-token"; fi
if [ -n "$bad" ]; then echo "secret or state found:$bad" >&2; exit 1; fi
# And the tools the image is for are there.
missing=""
for t in "$HOME/.local/bin/claude" "$HOME/.local/bin/codex" "$HOME/.local/bin/opencode" "$HOME/.local/bin/uv" \
  "$HOME/.local/bin/nexus" "$HOME/.nexus/lib/nexus" "$HOME/.nexus/host/*/nexus-host" "$HOME/.boat/pre-stop" "$HOME/.boatignore"; do
  ls $t >/dev/null 2>&1 || missing="$missing $t"
done
command -v ffmpeg >/dev/null 2>&1 || missing="$missing ffmpeg"
command -v sccache >/dev/null 2>&1 || missing="$missing sccache"
ls -d "$HOME"/.nexus/browsers/chromium-* >/dev/null 2>&1 || missing="$missing chromium"
if [ -n "$missing" ]; then echo "missing:$missing" >&2; exit 1; fi
echo "clean"
' || fail "the image holds a secret or host state, or lacks a tool: it was not saved"

say "stopping the builder so its disk is saved whole"
api POST "/sandboxes/$builder/stop" '{}' >/dev/null || exit 1
wait_for "the builder to be archived" sandbox_is archived

save() {
  say "saving $1"
  api POST /saved-snapshots "$(jq -n --arg s "$builder" --arg n "$1" '{sandboxId: $s, name: $n}')" >/dev/null || exit 1
  wait_for "$1 to be ready" snapshot_ready "$1"
}
# The version first, then a machine started from it, and only then the alias new machines start from: an image whose
# host does not live through its first minutes stays a version nobody uses.
own="$name"
save "$name"
# The check takes about four minutes and seven at most, on top of the build's own limit.
[ $(( $(date +%s) - started_at )) -lt $(( deadline_s - 300 )) ] || fail "too little time left to check $name: $alias_name was not changed"
CHECK_IMAGE="$name" sh "$here/cloud-image-check.sh" || fail "a machine from $name failed its check: $alias_name was not changed"
save "$alias_name"
own=""

if [ -z "${KEEP_NAMES:-}" ]; then
  say "KEEP_NAMES is not set: no old snapshot is deleted"
  say "done: $name and $alias_name"
  exit 0
fi
# Keep the newest $keep versioned snapshots (the alias never matches $image_name-<slug>'s prefix test below).
old="$(api GET /saved-snapshots | jq -r --arg prefix "$image_name-" --argjson keep "$keep" '
  (.snapshots // .savedSnapshots // [])
  | map(select(.name | startswith($prefix)))
  | sort_by(.createdAt) | reverse | .[$keep:] | .[].name')"
keep_names=" $(printf '%s' "$KEEP_NAMES" | tr '\n\t' '  ') "
for stale in $old; do
  case "$keep_names" in
    *" $stale "*) say "keeping $stale: KEEP_NAMES lists it"; continue ;;
  esac
  say "deleting the old snapshot $stale"
  api DELETE "/saved-snapshots/$stale" >/dev/null || say "could not delete $stale"
done

say "done: $name and $alias_name"
