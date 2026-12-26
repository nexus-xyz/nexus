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
set -u
platform=${1:?android or ios} app=${2:?application id} out=${3:?report folder}
flows=apps/mobile/.maestro
mkdir -p "$out"
failed=0

# run <report name> <flow folder or file> [more maestro options]
run() {
  local name=$1 target=$2
  shift 2
  echo "::group::maestro $name ($platform)"
  maestro test -e APP_ID="$app" "$@" --format junit --output "$out/$name.xml" --test-output-dir "$out/$name" "$target" || failed=1
  echo "::endgroup::"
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

suite signed-out "$flows"
suite test-gateway "$flows/test-gateway" -e GATEWAY_URL=http://127.0.0.1:8787 -e API_KEY=nxk_aaaaaaaaaa
if [ "$platform" = android ]; then
  # With Chrome off, nothing on the emulator can show the sign-in sheet.
  adb shell pm disable-user --user 0 com.android.chrome
  run no-browser "$flows/no-browser"
  adb shell pm enable com.android.chrome
fi
exit "$failed"
