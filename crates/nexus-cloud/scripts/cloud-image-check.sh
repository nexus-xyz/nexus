#!/bin/sh
# Starts one machine from a saved cloud image, as a person's new session does, and watches it for its first minutes:
# does nexus-host run, and does its socket still answer at its path after boat replaced the home folder under it
# (see host_run in cloud-image-install.sh)? Prints what changed and when. Fails when the host does not answer at the
# end; a home folder that was not replaced in that time is only printed. Deletes the machine at the end (boat's time
# limit is the fallback), saves nothing.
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
#   CHECK_SESSION          1: a person's session on the machine instead of the watch, with nobody signed in. A stand-in on
#                          the machine itself plays Nexus, the model and GitHub; Claude Code, git and the host are the
#                          image's own (cloud-image-check-session.py). Fails when anything a person would miss failed
#   CHECK_SETUP            1: a session that starts while its project's setup script runs, with the same stand-in, and the
#                          host killed in the middle of that script (cloud-image-check-setup.py). It needs an image
#                          whose host may start the agent early. Only `sleep` sleeps.
#                          at-once: nothing waits for the home folder to change, so it does in the middle of the script.
#                          fail: the script fails. stop: the person stops the agent while it runs. wait: the script asks
#                          that the agent waits for it. sleep: the machine sleeps while it runs (with CHECK_WAKES=1)
#   CHECK_CLONES           1: how long a project's repositories take to clone, one alone and several together: public ones
#                          from the real GitHub, with nobody signed in (cloud-image-check-clones.py). It never sleeps.
#                          small, one or five: that many repositories at once, as on a person's new machine, where
#                          the home folder may change in the middle, then an agent's first answer.
#                          place: how fast the agent's program is, from the home folder and from outside it.
#                          start: a session without a project on a machine that just came, as a person's first message
#                          starts it: each step to the agent's first answer, then what a first look at each large program
#                          of the image takes
#                          home: what a setup can rely on while the home folder changes (cloud-image-check-home.sh)
#   CHECK_LATER            1: a project of three small public repositories, cloned whole at the start and then with the
#                          first one alone, with the time to the agent's first answer each way. The agent then fetches a
#                          second one and, after a wake, the third (cloud-image-check-later.py)
#   CHECK_WAKES            how many times to stop the machine, start it again and watch it once more (default 0)
#   CHECK_ASLEEP_S         how long it sleeps each time (default 720): boat usually gives the same machine back, with
#                          its memory, within ten minutes, and that says nothing about a wake after a longer
#                          sleep. After each wake the check starts the host as Gateway does
#   CHECK_GRACE_S          how much longer to watch a host that does not answer at the end (default 60): the home folder
#                          may have been replaced a moment before, and the host needs some seconds to start again
#   CLOUD_IMAGE_POLL_S     as in cloud-image.sh
# The machine gets no environment, no secret and no session of anyone's. boat stops it after 15 minutes should this script die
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
session="${CHECK_SESSION:-}"
case "$session" in ""|1) ;; *) echo "cloud-image-check: CHECK_SESSION is 1 or nothing" >&2; exit 1 ;; esac
setup="${CHECK_SETUP:-}"
case "$setup" in ""|1|at-once|fail|stop|wait|sleep) ;; *) echo "cloud-image-check: CHECK_SETUP is 1, at-once, fail, stop, wait, sleep or nothing" >&2; exit 1 ;; esac
[ -z "$setup" ] || [ -z "$session$try" ] || { echo "cloud-image-check: CHECK_SETUP goes alone" >&2; exit 1; }
case "$setup" in
  "") ;;
  sleep) [ "$wakes" -eq 1 ] || { echo "cloud-image-check: CHECK_SETUP=sleep has one wake" >&2; exit 1; } ;;
  *) [ "$wakes" -eq 0 ] || { echo "cloud-image-check: CHECK_SETUP has no wakes, but for sleep" >&2; exit 1; } ;;
esac
clones="${CHECK_CLONES:-}"
case "$clones" in ""|1|small|one|five|place|start|home) ;; *) echo "cloud-image-check: CHECK_CLONES is 1, small, one, five, place, start, home or nothing" >&2; exit 1 ;; esac
[ -z "$clones" ] || [ -z "$session$setup$try" ] || { echo "cloud-image-check: CHECK_CLONES goes alone" >&2; exit 1; }
[ -z "$clones" ] || [ "$wakes" -eq 0 ] || { echo "cloud-image-check: CHECK_CLONES has no wakes" >&2; exit 1; }
later="${CHECK_LATER:-}"
case "$later" in ""|1) ;; *) echo "cloud-image-check: CHECK_LATER is 1 or nothing" >&2; exit 1 ;; esac
[ -z "$later" ] || [ -z "$session$setup$clones$try" ] || { echo "cloud-image-check: CHECK_LATER goes alone" >&2; exit 1; }
[ -z "$session" ] || [ -z "$try" ] || { echo "cloud-image-check: CHECK_SESSION and CHECK_TRY do not go together" >&2; exit 1; }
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
life=$((720 + ${setup:+420} + ${clones:+900} + ${later:+900} + seconds + wakes * (720 + seconds + asleep)))
one="${try:-plain}-$(od -An -N8 -tx1 /dev/urandom | tr -d ' \n')"
idem="cloud-image-check-$one"
files='[{"path": "/home/user/.nexus/host/nexus-image-check.created", "content": "x", "encoding": "utf8"}]'
if [ -n "$session$setup$clones$later" ]; then
  # What Gateway writes when it makes a machine for a session that may push, here for the stand-in on the machine.
  files="$(jq -n '
    {machineId: "cm_check", gatewayUrl: "http://127.0.0.1:47800", push: {grant: "made-up"}} as $cloud |
    {gateway: "http://127.0.0.1:47800", token: "made-up", org: "check", label: "Cloud machine cm_check"} as $credentials |
    [{path: "/home/user/.nexus/host/cloud.json", content: ($cloud | tojson), encoding: "utf8"},
     {path: "/home/user/.nexus/host/credentials", content: ($credentials | tojson), encoding: "utf8"}]')"
fi
created="$(api POST /sandboxes "$(jq -n --argjson life "$life" --argjson files "$files" --arg from "$CHECK_IMAGE" --arg n "nexus-cloud-image-check-$one" \
  '{name: $n, from: $from, type: "small", noEnv: true, ttlSeconds: $life, labels: {purpose: "nexus-cloud-image"},
    files: $files}')")" || exit 1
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
  ended "$dir" $((grace + 60)) || fail "nexus-host does not answer on a machine from $CHECK_IMAGE"
  run_on "$machine" "rm -rf '$dir'" 30 >/dev/null || true
}

# ended DIR SECONDS: waits for the programs in DIR to write their result, prints their log, and says whether it is good.
ended() {
  dir="$1"
  end=$(( $(date +%s) + $2 ))
  until run_on "$machine" "test -f '$dir/result'" 30 >/dev/null 2>&1; do
    if [ "$(date +%s)" -ge "$end" ]; then
      # What it saw so far says where it stopped.
      run_on "$machine" "cat '$dir/log'" 30 >&2 || say "its log could not be read either"
      fail "the watch did not end"
    fi
    sleep "$poll_s"
  done
  run_on "$machine" "cat '$dir/log'; exit \"\$(cat '$dir/result')\"" 60 >&2
}

# person new|again: a person's session on the machine, or after a sleep the same one again. Its programs stay in the home
# folder, so the stand-in starts with the machine. A failure is said and kept in $bad: what a sleep does is still to see.
bad=""
person() {
  say "a person's session ($1), up to ${seconds}s until the home folder changes"
  programs="$(base64 < "$here/cloud-image-check-session.py" | tr -d '\n')"
  standin="$(base64 < "$here/cloud-image-check-standin.py" | tr -d '\n')"
  waits="$(base64 < "$here/cloud-image-check-waits.py" | tr -d '\n')"
  run_on "$machine" "cd / && d=\"\$HOME/.nexus-image-check\" && mkdir -p -m 700 \"\$d\" && rm -f \"\$d/result\" \
    && printf %s '$programs' | base64 -d > \"\$d/session.py\" && printf %s '$standin' | base64 -d > \"\$d/standin.py\" \
    && printf %s '$waits' | base64 -d > \"\$d/waits.py\" \
    && { CHECK_GRACE_S=$grace setsid nohup sh -c 'python3 \"\$0/session.py\" \"\$0\" $seconds $1; echo \$? > \"\$0/result.part\"; mv \"\$0/result.part\" \"\$0/result\"' \"\$d\" > \"\$d/log\" 2>&1 < /dev/null & } && echo \"\$d\"" 60 > "$auth.dir" \
    || { rm -f "$auth.dir"; fail "could not start the session"; }
  dir="$(sed -n 1p "$auth.dir")"
  rm -f "$auth.dir"
  case "$dir" in /*/.nexus-image-check) ;; *) fail "the session did not say where it writes" ;; esac
  # Beyond the wait for the change: the agent, the terminal and the pushes end their work.
  ended "$dir" $((seconds + grace * 2 + 240)) || { bad="$bad $1"; say "the session ($1) did not go well"; }
}
# engine_log: how the host started since the machine's last boot, by the clock that the checks print as `up`. A host that
# ends and starts again shows here. Nobody is signed in here, and long numbers and addresses are cut out anyway.
engine_log() {
  say "the host's log since the boot:"
  run_on "$machine" 'sudo -n journalctl -b -o short-monotonic --no-pager _UID="$(id -u)" | grep -E "nexus-host| sh\[[0-9]+\]: |systemd\[[0-9]+\]: (Queued|Reached target (basic|default)|Startup|Reload)" \
    | sed -E "s/([0-9]{1,3}\.){3}[0-9]{1,3}|[0-9a-f]{12,}/*/g" | cut -c1-400 | head -n 120' 60 >&2 || say "it could not be read"
}
# beside NAME ARGUMENTS SECONDS FAILURE: runs cloud-image-check-NAME.py on the machine, with the session's helpers, the
# stand-in and waits.py beside it. $sign_in, when set, goes along as `sign-in`, and $program as itself.
sign_in=""
program=""
beside() {
  made='d="$HOME/.nexus-image-check" && mkdir -p -m 700 "$d" && rm -f "$d/result"'
  for name in session.py standin.py waits.py "$1.py" ${sign_in:+sign-in} $program; do
    case "$name" in
      sign-in) content="$(printf '%s\n' "$sign_in" | base64 | tr -d '\n')" ;;
      *) content="$(base64 < "$here/cloud-image-check-$name" | tr -d '\n')" ;;
    esac
    run_on "$machine" "cd / && $made && printf %s '$content' | base64 -d > \"\$d/$name\"" 60 >/dev/null || fail "could not send $name"
  done
  run_on "$machine" "cd / && $made \
    && { CHECK_GRACE_S=$grace setsid nohup sh -c 'python3 \"\$0/$1.py\" \"\$0\" $2; echo \$? > \"\$0/result.part\"; mv \"\$0/result.part\" \"\$0/result\"' \"\$d\" > \"\$d/log\" 2>&1 < /dev/null & } && echo \"\$d\"" 60 > "$auth.dir" \
    || { rm -f "$auth.dir"; fail "could not start the check"; }
  dir="$(sed -n 1p "$auth.dir")"
  rm -f "$auth.dir"
  case "$dir" in /*/.nexus-image-check) ;; *) fail "the check did not say where it writes" ;; esac
  # What the host said tells why, and the machine is gone after this.
  ended "$dir" "$3" || { engine_log; fail "$4"; }
}

# early new|again: a session that starts while the setup script runs, and after a sleep the same one again. The program
# for the sign-in is the app's own.
early() {
  case "$setup" in
    1) at_once="" && say "a session beside its setup script, once the home folder changed (up to ${seconds}s)" ;;
    at-once) at_once=" at-once" && say "a session beside its setup script, at once: the home folder changes in the middle" ;;
    sleep) at_once=" sleep $1" && say "a session beside its setup script, with a sleep in the middle ($1)" ;;
    *) at_once=" $setup" && say "a session beside its setup script: $setup" ;;
  esac
  sign_in="$(sed -n '/^const BOT_ENV: /,/^"##;$/p' "$here/../src/link.rs" | sed -e '1s/^[^"]*"//' -e '$d')"
  [ -n "$sign_in" ] || fail "the program for a sign-in was not found"
  # Beyond the wait for the change: the start, two runs of the script and the agent's turn.
  beside setup "$seconds \"\$0/sign-in\"$at_once" $((seconds + grace * 2 + 700)) "a session beside its setup script on a machine from $CHECK_IMAGE failed"
}

# together: a project's repositories, cloned from the real GitHub.
together() {
  case "$clones" in
    1) at_once="" && say "a project's repositories, once the home folder changed (up to ${seconds}s)" ;;
    home) at_once=home && program=home.sh && say "a home folder that changes in the middle" ;;
    *) at_once="$clones" && say "at once: $clones" ;;
  esac
  # Beyond the wait for the change: twelve clones of the primary, and the others beside it.
  beside clones "$seconds $at_once" $((seconds + grace * 2 + 1200)) "the clones on a machine from $CHECK_IMAGE failed"
}
# fetched new|again: a project's repositories, fetched as the agent needs them, and after a sleep the same session.
fetched() {
  say "a project whose other repositories are fetched later ($1)"
  beside later "$seconds $1" $((seconds + grace * 2 + 1500)) "fetching repositories later failed on a machine from $CHECK_IMAGE"
}
if [ -n "$later" ]; then fetched new; elif [ -n "$setup" ]; then early new; elif [ -n "$clones" ]; then together; elif [ -n "$session" ]; then person new; else watch; fi

# look WHEN: the home folder and every retired one, the test commits in each, and where the host works.
look() {
  say "$1:"
  # As root: the retired folders are not the person's to list.
  run_on "$machine" 'sudo -n sh -s <<"LOOK"
date -u
for d in /home/user /var/lib/ascii-lazy/retired/*; do
  stat -c "%i %w %n" "$d"
  for project in "$d/nexus-image-check-project" "$d/nexus-image-check-session"; do
    [ ! -d "$project" ] || git -c safe.directory="*" -C "$project" log --format="  %ci %s" 2>&1
  done
done
for p in $(pgrep -f "nexus-host serve"); do readlink "/proc/$p/cwd"; done
cat /proc/sys/kernel/random/boot_id
# What a layer over a clone needs.
echo "kernel $(uname -r), $(mount --version), overlay: $(grep -c overlay /proc/filesystems)"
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
  # What Gateway runs on a machine it wakes. boat stops the host for the sleep, and a machine that came back with its
  # memory does not boot, so nothing else starts it.
  run_on "$machine" 'export XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}"
setsid nohup sh -c '\''for try in 1 2 3 4 5 6; do pgrep -u "$(id -u)" -f "[n]exus-host serve$" || systemctl --user start nexus-host.service; sleep 5; done'\'' >/dev/null 2>&1 </dev/null &' 30 >/dev/null \
    || fail "could not start the host after the wake"
  look "right after wake $wake"
  if [ -n "$later" ]; then fetched again; elif [ -n "$setup" ]; then early again; elif [ -n "$session" ]; then person again; else watch; fi
  engine_log
done
[ -z "$bad" ] || fail "a person's session on a machine from $CHECK_IMAGE failed:$bad"
say "nexus-host answers on a machine from $CHECK_IMAGE"
