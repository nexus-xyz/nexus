# What cloud-image.sh and cloud-image-check.sh share to talk to boat. Sourced, with $base set; needs BOAT_API_KEY, curl
# and jq. It makes the temporary file "$auth", which the script that sources it removes in its trap. Nothing here
# prints the API key.

say() { echo "${log_name:-cloud-image}: $*" >&2; }
fail() { say "$*"; exit 1; }
# sq VALUE: VALUE as one single-quoted shell word, for the command the builder runs.
sq() { printf "'%s'" "$(printf '%s' "$1" | sed "s/'/'\\\\''/g")"; }

# The key goes to curl in a file, not on its command line, where `ps` would show it. printf is a shell builtin.
auth="$(mktemp)"
printf 'Authorization: Bearer %s\n' "$BOAT_API_KEY" > "$auth"

# api METHOD PATH [JSON]: prints the answer's body; fails (and says boat's message, never the key) on a non-2xx.
api() {
  method="$1"; path="$2"; body="${3:-}"
  out="$(mktemp)"
  set -- -sS -m "${limit:-120}" -o "$out" -w '%{http_code}' -X "$method" -H "@$auth" \
    -H 'Accept: application/json'
  [ -z "${BOAT_ORG:-}" ] || set -- "$@" -H "X-Boat-Org: $BOAT_ORG"
  [ -z "${confirm:-}" ] || set -- "$@" -H "X-Ascii-Confirm-Delete: $confirm"
  [ -z "${idem:-}" ] || set -- "$@" -H "Idempotency-Key: $idem"
  [ -z "$body" ] || set -- "$@" -H 'Content-Type: application/json' -d "$body"
  code="$(curl "$@" "$base$path")" || { rm -f "$out"; say "could not reach boat for $method $path"; return 1; }
  if [ "$code" -lt 200 ] || [ "$code" -ge 300 ]; then
    say "$method $path answered $code: $(jq -r '.error.message // .message // "no message"' < "$out" 2>/dev/null || echo unreadable)"
    rm -f "$out"
    return 1
  fi
  cat "$out"
  rm -f "$out"
}

# machine_up ID: whether it takes commands; ends the script when boat gave up on it.
machine_up() {
  case "$(api GET "/sandboxes/$1" | jq -r '.sandbox.state')" in
    ready|idle|running) return 0 ;;
    failed|error) fail "the machine $1 failed" ;;
    *) return 1 ;;
  esac
}

# run_on ID COMMAND SECONDS: the command on that machine; prints its output, fails on a non-zero exit. The
# request lasts as long as the command, so curl waits a little longer than the command may take.
run_on() {
  answer="$(limit=$(($3 + 30)) && api POST "/sandboxes/$1/commands" "$(jq -n --arg c "$2" --argjson t "$3" '{command: $c, timeoutSeconds: $t}')")" || return 1
  printf '%s\n' "$answer" | jq -r '.stdout, .stderr'
  [ "$(printf '%s' "$answer" | jq -r '.exitCode')" = 0 ] && [ "$(printf '%s' "$answer" | jq -r '.timedOut')" != true ]
}

# delete_machine ID: for a trap; says so when a person has to do it.
delete_machine() {
  if confirm="$1" api DELETE "/sandboxes/$1" >/dev/null; then say "machine $1 deleted"
  else say "could not delete the machine $1: delete it by hand"; fi
}
