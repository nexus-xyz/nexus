#!/usr/bin/env bash
# Runs the Maestro flows (apps/mobile/.maestro) on the booted Android emulator or iOS Simulator, as CI does
# (.github/workflows/mobile.yml). Needs the app installed, Metro on :8081, and the fake Gateway on 127.0.0.1:8787 with
# FAKE_GATEWAY_KEY=nxk_aaaaaaaaaa (test-gateway/fake-gateway.mjs). Runs every folder, then fails if any flow failed.
#
#   apps/mobile/scripts/e2e.sh android <application id> <report folder>
#   IOS_APP=<path to the .app> apps/mobile/scripts/e2e.sh ios <bundle id> <report folder>
#
# Android clears the app's data at the start of each flow (common/launch-fresh.yaml). On iOS, Maestro's `clearState`
# loses its driver, so this runs each iOS flow on its own, after reinstalling the app and resetting the Keychain, which
# keeps the sign-in. It also approves the app's URL schemes, so that iOS does not ask "Open in “Nexus”?" for a link.
# Before the first iOS flow it starts Maestro's driver and the sign-in browser once, and says how long each took.
set -u
platform=${1:?android or ios} app=${2:?application id} out=${3:?report folder}
flows=apps/mobile/.maestro
mkdir -p "$out"
failed=0
group=

# alone <seconds> <command...>: runs the command in a process group of its own, for at most that long (0: no limit), then
# ends what it left behind. Maestro can give up on its iOS driver while xcodebuild still starts it. That driver then
# comes up during the next flow and ends the driver in use. Answers as the command does, or 124 at the limit.
alone() {
  local limit=$1 from=$SECONDS status late=
  shift
  set -m
  "$@" < /dev/null &
  group=$!
  set +m
  if [ "$limit" -gt 0 ]; then
    while kill -0 "$group" 2>/dev/null && [ -z "$late" ]; do
      [ $((SECONDS - from)) -lt "$limit" ] || late=1
      sleep 1
    done
    [ -z "$late" ] || end_group
  fi
  wait "$group"
  status=$?
  # What ends by itself gets a moment.
  for _ in 1 2 3 4 5; do kill -0 -- "-$group" 2>/dev/null && sleep 1; done
  if kill -0 -- "-$group" 2>/dev/null; then
    echo "A process was left running, which could disturb the next flow. Ending it:"
    ps -A -o pgid=,pid=,command= | awk -v group="$group" '$1 == group' | cut -c1-160
    end_group
  fi
  group=
  [ -z "$late" ] || return 124
  return "$status"
}

end_group() {
  kill -TERM -- "-$group" 2>/dev/null
  for _ in 1 2 3 4 5; do kill -0 -- "-$group" 2>/dev/null && sleep 1; done
  kill -KILL -- "-$group" 2>/dev/null
}
trap '[ -z "$group" ] || end_group; exit 130' INT TERM

# run <report name> <flow folder or file> [more maestro options]
run() {
  local name=$1 target=$2
  shift 2
  echo "::group::maestro $name ($platform)"
  set -- maestro test -e APP_ID="$app" "$@" --format junit --output "$out/$name.xml" --test-output-dir "$out/$name" "$target"
  if [ "$platform" = ios ]; then alone 0 "$@"; else "$@"; fi || failed=1
  echo "::endgroup::"
}

# warm <what> <seconds> <command...>: starts it once and says how long that took. Without it no flow can pass, so the
# run ends here if it never comes.
warm() {
  local what=$1 limit=$2 from=$SECONDS
  shift 2
  echo "::group::start $what"
  alone "$limit" "$@"
  local status=$? took=$((SECONDS - from))
  echo "::endgroup::"
  if [ "$status" = 0 ]; then
    echo "::notice::$what started in $took s."
    return
  fi
  local why="its command ended with $status"
  [ "$status" != 124 ] || why="it did not come within $limit s"
  echo "::error::$what did not start on the Simulator after $took s: $why. No flow ran, so this says nothing about the app."
  exit 1
}

# approve_links: what the Simulator saves when a person taps Open in "Open in “Nexus”?", for each scheme a flow opens.
approve_links() {
  local scheme
  for scheme in nexus xyz.nexus.app; do
    xcrun simctl spawn booted defaults write com.apple.launchservices.schemeapproval \
      "com.apple.CoreSimulator.CoreSimulatorBridge-->$scheme" -string "$app" || failed=1
  done
}

# suite <report name> <flow folder> [more maestro options]
suite() {
  local name=$1 folder=$2
  shift 2
  if [ "$platform" = android ]; then
    run "$name" "$folder" "$@"
    return
  fi
  local flow
  for flow in "$folder"/*.yaml; do
    xcrun simctl uninstall booted "$app"
    xcrun simctl keychain booted reset
    xcrun simctl install booted "${IOS_APP:?set IOS_APP to the Simulator app}"
    approve_links
    run "$name-$(basename "$flow" .yaml)" "$flow" "$@"
  done
}

if [ "$platform" = android ]; then
  # The device's own log of the whole run. Maestro saves one per flow, so none when its driver dies before a flow starts.
  adb logcat -b main,system,crash,events -v threadtime > "$out/device.log" 2>&1 &
  trap "kill $! 2>/dev/null" EXIT
fi

if [ "$platform" = ios ]; then
  # A slow Simulator took more than 12 minutes for its first driver, and 55 seconds for the browser.
  warm "Maestro's driver" 960 env MAESTRO_DRIVER_STARTUP_TIMEOUT=900000 \
    maestro test --test-output-dir "$out/warm-up" "$flows/warm-up/driver.yaml"
  warm "The sign-in browser" 300 xcrun simctl launch booted com.apple.SafariViewService
fi

suite signed-out "$flows"
suite test-gateway "$flows/test-gateway" -e GATEWAY_URL=http://127.0.0.1:8787 -e API_KEY=nxk_aaaaaaaaaa
if [ "$platform" = android ]; then
  # With Chrome off, nothing on the emulator can show the sign-in sheet.
  adb shell pm disable-user --user 0 com.android.chrome
  run no-browser "$flows/no-browser"
  adb shell pm enable com.android.chrome
fi
exit "$failed"
